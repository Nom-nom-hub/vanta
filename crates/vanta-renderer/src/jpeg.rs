//! First-party baseline JPEG decoder (SOF0/SOF1, 8-bit, Huffman).
//!
//! Supports single-scan baseline sequential images with grayscale or YCbCr
//! components, 1x1 through 4x4 sampling, restart intervals, and the common
//! 4:4:4, 4:2:2, and 4:2:0 layouts. Progressive, arithmetic, lossless, 12-bit,
//! and multi-scan images return typed `ImageError::Unsupported` errors.

use crate::image::{Image, ImageError, ImageLimits};

const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

fn read_u16(bytes: &[u8], pos: usize) -> Result<u16, ImageError> {
    let hi = *bytes
        .get(pos)
        .ok_or(ImageError::Truncated("JPEG segment length"))?;
    let lo = *bytes
        .get(pos + 1)
        .ok_or(ImageError::Truncated("JPEG segment length"))?;
    Ok(u16::from(hi) << 8 | u16::from(lo))
}

fn checked_usize(value: u64) -> Result<usize, ImageError> {
    usize::try_from(value).map_err(|_| ImageError::PixelLimitExceeded)
}

fn checked_plane(width: u32, height: u32) -> Result<Vec<u8>, ImageError> {
    let len = checked_usize(u64::from(width) * u64::from(height))?;
    let mut buffer = Vec::new();
    buffer
        .try_reserve_exact(len)
        .map_err(|_| ImageError::PixelLimitExceeded)?;
    buffer.resize(len, 0);
    Ok(buffer)
}

/// Huffman table with canonical code decoding.
struct Huffman {
    counts: [u8; 17],
    values: Vec<u8>,
    min_code: [i32; 17],
    max_code: [i32; 17],
    val_ptr: [usize; 17],
}

impl Huffman {
    fn from_definition(counts: [u8; 16], values: Vec<u8>) -> Result<Self, ImageError> {
        let mut c = [0u8; 17];
        c[1..].copy_from_slice(&counts);
        let mut min_code = [-1i32; 17];
        let mut max_code = [-1i32; 17];
        let mut val_ptr = [0usize; 17];
        let mut code = 0i32;
        let mut k = 0usize;
        for len in 1..=16 {
            let count = i32::from(counts[len - 1]);
            if count == 0 {
                code <<= 1;
                continue;
            }
            if code + count > (1 << len) {
                return Err(ImageError::InvalidHeader(
                    "oversubscribed JPEG Huffman table",
                ));
            }
            min_code[len] = code;
            max_code[len] = code + count - 1;
            val_ptr[len] = k;
            k += count as usize;
            code = (code + count) << 1;
        }
        if k != values.len() {
            return Err(ImageError::InvalidHeader("JPEG Huffman symbol count"));
        }
        Ok(Self {
            counts: c,
            values,
            min_code,
            max_code,
            val_ptr,
        })
    }

    fn decode(&self, reader: &mut BitReader<'_>) -> Result<u8, DecodeError> {
        let mut code = 0i32;
        for len in 1..=16 {
            code = (code << 1) | i32::from(reader.read_bit()?);
            if self.counts[len] == 0 {
                continue;
            }
            if code >= self.min_code[len] && code <= self.max_code[len] {
                let index = self.val_ptr[len] + (code - self.min_code[len]) as usize;
                return self.values.get(index).copied().ok_or(DecodeError::Invalid);
            }
        }
        Err(DecodeError::Invalid)
    }
}

#[derive(Debug, Clone, Copy)]
enum DecodeError {
    Truncated,
    Marker,
    Invalid,
}

impl From<DecodeError> for ImageError {
    fn from(error: DecodeError) -> Self {
        match error {
            DecodeError::Truncated => ImageError::Truncated("JPEG entropy data"),
            DecodeError::Marker => ImageError::InvalidHeader("unexpected JPEG marker in scan"),
            DecodeError::Invalid => ImageError::InvalidHeader("invalid JPEG Huffman code"),
        }
    }
}

struct BitReader<'a> {
    bytes: &'a [u8],
    pos: usize,
    buffer: u32,
    bits: u8,
    pending_marker: Option<u8>,
}

impl<'a> BitReader<'a> {
    fn new(bytes: &'a [u8], pos: usize) -> Self {
        Self {
            bytes,
            pos,
            buffer: 0,
            bits: 0,
            pending_marker: None,
        }
    }

    fn next_data_byte(&mut self) -> Result<u8, DecodeError> {
        let byte = *self.bytes.get(self.pos).ok_or(DecodeError::Truncated)?;
        self.pos += 1;
        if byte != 0xFF {
            return Ok(byte);
        }
        while *self.bytes.get(self.pos).unwrap_or(&0) == 0xFF {
            self.pos += 1;
        }
        let next = *self.bytes.get(self.pos).ok_or(DecodeError::Truncated)?;
        if next == 0x00 {
            self.pos += 1;
            return Ok(0xFF);
        }
        self.pos += 1;
        self.pending_marker = Some(next);
        Err(DecodeError::Marker)
    }

    fn read_bit(&mut self) -> Result<u8, DecodeError> {
        if self.bits == 0 {
            self.buffer = u32::from(self.next_data_byte()?);
            self.bits = 8;
        }
        self.bits -= 1;
        Ok(((self.buffer >> self.bits) & 1) as u8)
    }

    fn read_bits(&mut self, count: u8) -> Result<u32, DecodeError> {
        if count > 16 {
            return Err(DecodeError::Invalid);
        }
        let mut value = 0u32;
        for _ in 0..count {
            value = (value << 1) | u32::from(self.read_bit()?);
        }
        Ok(value)
    }

    fn align(&mut self) {
        self.buffer = 0;
        self.bits = 0;
    }

    fn take_marker(&mut self) -> Result<u8, ImageError> {
        self.align();
        if let Some(marker) = self.pending_marker.take() {
            return Ok(marker);
        }
        if self.pos >= self.bytes.len() {
            return Err(ImageError::Truncated("JPEG marker"));
        }
        while *self.bytes.get(self.pos).unwrap_or(&0) == 0xFF {
            self.pos += 1;
        }
        if self.pos >= self.bytes.len() {
            return Err(ImageError::Truncated("JPEG marker"));
        }
        if self.pos > 0 && self.bytes.get(self.pos - 1) != Some(&0xFF) {
            return Err(ImageError::InvalidHeader("expected JPEG marker"));
        }
        let marker = *self
            .bytes
            .get(self.pos)
            .ok_or(ImageError::Truncated("JPEG marker"))?;
        self.pos += 1;
        Ok(marker)
    }

    fn read_restart(&mut self, expected: u8) -> Result<(), ImageError> {
        self.align();
        let marker = if let Some(marker) = self.pending_marker.take() {
            marker
        } else {
            while self.pos < self.bytes.len() && self.bytes[self.pos] == 0xFF {
                self.pos += 1;
            }
            let marker = *self
                .bytes
                .get(self.pos)
                .ok_or(ImageError::Truncated("JPEG restart marker"))?;
            self.pos += 1;
            marker
        };
        if marker != 0xD0 + (expected & 7) {
            return Err(ImageError::InvalidHeader("invalid JPEG restart marker"));
        }
        Ok(())
    }
}

struct Component {
    id: u8,
    h: u8,
    v: u8,
    quant_table: u8,
    plane_width: usize,
    plane_height: usize,
    plane: Vec<u8>,
}

struct Frame {
    width: u32,
    height: u32,
    components: Vec<Component>,
    max_h: u8,
    max_v: u8,
    mcus_x: usize,
    mcus_y: usize,
}

fn parse_dqt(data: &[u8], quant: &mut [Option<[u16; 64]>; 4]) -> Result<(), ImageError> {
    let mut pos = 0usize;
    while pos < data.len() {
        let info = data[pos];
        pos += 1;
        let precision = info >> 4;
        let id = (info & 0x0F) as usize;
        if precision > 1 || id >= 4 {
            return Err(ImageError::InvalidHeader("JPEG quantization table"));
        }
        let mut table = [0u16; 64];
        for slot in &mut table {
            if precision == 0 {
                let value = *data
                    .get(pos)
                    .ok_or(ImageError::Truncated("JPEG quantization table"))?;
                *slot = u16::from(value);
                pos += 1;
            } else {
                *slot = read_u16(data, pos)?;
                pos += 2;
            }
        }
        quant[id] = Some(table);
    }
    Ok(())
}

fn parse_dht(
    data: &[u8],
    dc_tables: &mut [Option<Huffman>; 4],
    ac_tables: &mut [Option<Huffman>; 4],
) -> Result<(), ImageError> {
    let mut pos = 0usize;
    while pos < data.len() {
        let info = *data
            .get(pos)
            .ok_or(ImageError::Truncated("JPEG Huffman table"))?;
        pos += 1;
        let class = info >> 4;
        let id = (info & 0x0F) as usize;
        if class > 1 || id >= 4 {
            return Err(ImageError::InvalidHeader("JPEG Huffman table"));
        }
        let counts_slice = data
            .get(pos..pos + 16)
            .ok_or(ImageError::Truncated("JPEG Huffman table"))?;
        pos += 16;
        let mut counts = [0u8; 16];
        counts.copy_from_slice(counts_slice);
        let total: usize = counts.iter().map(|value| usize::from(*value)).sum();
        if total == 0 || total > 256 {
            return Err(ImageError::InvalidHeader("JPEG Huffman table size"));
        }
        let symbols = data
            .get(pos..pos + total)
            .ok_or(ImageError::Truncated("JPEG Huffman table"))?;
        pos += total;
        let table = Huffman::from_definition(counts, symbols.to_vec())?;
        if class == 0 {
            dc_tables[id] = Some(table);
        } else {
            ac_tables[id] = Some(table);
        }
    }
    Ok(())
}

fn parse_sof(data: &[u8], limits: &ImageLimits) -> Result<Frame, ImageError> {
    if data.len() < 6 {
        return Err(ImageError::Truncated("JPEG SOF"));
    }
    let precision = data[0];
    if precision != 8 {
        return Err(ImageError::Unsupported(
            "JPEG sample precision other than 8-bit",
        ));
    }
    let height = u32::from(u16::from(data[1]) << 8 | u16::from(data[2]));
    let width = u32::from(u16::from(data[3]) << 8 | u16::from(data[4]));
    let count = usize::from(data[5]);
    if width == 0 || height == 0 || width > limits.max_width || height > limits.max_height {
        return Err(ImageError::InvalidDimensions);
    }
    let pixels = u64::from(width) * u64::from(height);
    if pixels > limits.max_pixels {
        return Err(ImageError::PixelLimitExceeded);
    }
    if count != 1 && count != 3 {
        return Err(ImageError::Unsupported(
            "JPEG component count other than 1 or 3",
        ));
    }
    if data.len() != 6 + count * 3 {
        return Err(ImageError::InvalidHeader("JPEG SOF length"));
    }
    let mut raw_components = Vec::with_capacity(count);
    let mut max_h = 1u8;
    let mut max_v = 1u8;
    for index in 0..count {
        let base = 6 + index * 3;
        let id = data[base];
        let h = data[base + 1] >> 4;
        let v = data[base + 1] & 0x0F;
        let quant_table = data[base + 2];
        if h == 0 || h > 4 || v == 0 || v > 4 || quant_table >= 4 {
            return Err(ImageError::InvalidHeader("JPEG SOF component"));
        }
        max_h = max_h.max(h);
        max_v = max_v.max(v);
        raw_components.push((id, h, v, quant_table));
    }
    let mcus_x_u = width.div_ceil(u32::from(max_h) * 8);
    let mcus_y_u = height.div_ceil(u32::from(max_v) * 8);
    let mcus_x = checked_usize(u64::from(mcus_x_u))?;
    let mcus_y = checked_usize(u64::from(mcus_y_u))?;
    let plane_cap = limits.max_pixels.saturating_mul(2).saturating_add(4096);
    let mut total_plane_pixels = 0u64;
    let mut components = Vec::with_capacity(count);
    for (id, h, v, quant_table) in raw_components {
        let plane_width_u = (mcus_x_u as u64)
            .checked_mul(u64::from(h))
            .and_then(|value| value.checked_mul(8))
            .ok_or(ImageError::PixelLimitExceeded)?;
        let plane_height_u = (mcus_y_u as u64)
            .checked_mul(u64::from(v))
            .and_then(|value| value.checked_mul(8))
            .ok_or(ImageError::PixelLimitExceeded)?;
        let plane_width =
            u32::try_from(plane_width_u).map_err(|_| ImageError::PixelLimitExceeded)?;
        let plane_height =
            u32::try_from(plane_height_u).map_err(|_| ImageError::PixelLimitExceeded)?;
        total_plane_pixels = total_plane_pixels
            .checked_add(u64::from(plane_width) * u64::from(plane_height))
            .ok_or(ImageError::PixelLimitExceeded)?;
        if total_plane_pixels > plane_cap {
            return Err(ImageError::PixelLimitExceeded);
        }
        components.push(Component {
            id,
            h,
            v,
            quant_table,
            plane_width: checked_usize(u64::from(plane_width))?,
            plane_height: checked_usize(u64::from(plane_height))?,
            plane: Vec::new(),
        });
    }
    for component in &mut components {
        component.plane =
            checked_plane(component.plane_width as u32, component.plane_height as u32)?;
    }
    Ok(Frame {
        width,
        height,
        components,
        max_h,
        max_v,
        mcus_x,
        mcus_y,
    })
}

struct ScanComponent {
    frame_index: usize,
    dc_table: usize,
    ac_table: usize,
    dc_predictor: i32,
}

fn receive(reader: &mut BitReader<'_>, count: u8) -> Result<i32, DecodeError> {
    if count == 0 {
        return Ok(0);
    }
    let value = reader.read_bits(count)? as i32;
    let threshold = 1 << (count - 1);
    if value < threshold {
        Ok(value - ((1 << count) - 1))
    } else {
        Ok(value)
    }
}

fn decode_block(
    reader: &mut BitReader<'_>,
    dc: &Huffman,
    ac: &Huffman,
    predictor: &mut i32,
    quant: &[u16; 64],
) -> Result<[f32; 64], DecodeError> {
    let mut coeffs = [0f32; 64];
    let dc_len = dc.decode(reader)?;
    if dc_len > 15 {
        return Err(DecodeError::Invalid);
    }
    let diff = receive(reader, dc_len)?;
    *predictor = predictor
        .checked_add(diff)
        .ok_or(DecodeError::Invalid)?
        .clamp(-1_000_000, 1_000_000);
    coeffs[0] = (*predictor as f32) * f32::from(quant[0]);
    let mut k = 1usize;
    while k < 64 {
        let rs = ac.decode(reader)?;
        let run = usize::from(rs >> 4);
        let size = rs & 0x0F;
        if size == 0 {
            if run == 0 {
                break;
            }
            if run != 15 {
                return Err(DecodeError::Invalid);
            }
            k = k.checked_add(16).ok_or(DecodeError::Invalid)?;
            if k > 64 {
                return Err(DecodeError::Invalid);
            }
            continue;
        }
        if size > 15 {
            return Err(DecodeError::Invalid);
        }
        k = k.checked_add(run).ok_or(DecodeError::Invalid)?;
        if k >= 64 {
            return Err(DecodeError::Invalid);
        }
        let value = receive(reader, size)?;
        coeffs[ZIGZAG[k]] = (value as f32) * f32::from(quant[k]);
        k += 1;
    }
    Ok(coeffs)
}

fn idct_basis() -> [[f32; 8]; 8] {
    let mut basis = [[0f32; 8]; 8];
    let mut freq = 0usize;
    while freq < 8 {
        let scale = if freq == 0 {
            std::f32::consts::FRAC_1_SQRT_2
        } else {
            1.0
        };
        let mut pos = 0usize;
        while pos < 8 {
            let angle = ((2 * pos + 1) as f32) * (freq as f32) * std::f32::consts::PI / 16.0;
            basis[freq][pos] = scale * angle.cos();
            pos += 1;
        }
        freq += 1;
    }
    basis
}

#[allow(clippy::needless_range_loop)]
fn write_block(plane: &mut [u8], stride: usize, bx: usize, by: usize, coeffs: &[f32; 64]) {
    let basis = idct_basis();
    let mut temp = [[0f32; 8]; 8];
    for u in 0..8 {
        for x in 0..8 {
            let mut sum = 0f32;
            for v in 0..8 {
                sum += basis[v][x] * coeffs[u * 8 + v];
            }
            temp[u][x] = sum;
        }
    }
    for y in 0..8 {
        let row = by + y;
        if row >= plane.len() / stride.max(1) {
            break;
        }
        for x in 0..8 {
            let col = bx + x;
            if col >= stride {
                break;
            }
            let mut sum = 0f32;
            for u in 0..8 {
                sum += basis[u][y] * temp[u][x];
            }
            let value = (sum * 0.25 + 128.0).round().clamp(0.0, 255.0) as u8;
            if let Some(pixel) = plane.get_mut(row * stride + col) {
                *pixel = value;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn decode_scan(
    bytes: &[u8],
    data_pos: usize,
    frame: &mut Frame,
    scan: &mut [ScanComponent],
    quant: &[Option<[u16; 64]>; 4],
    dc_tables: &[Option<Huffman>; 4],
    ac_tables: &[Option<Huffman>; 4],
    restart_interval: u16,
    limits: &ImageLimits,
) -> Result<(), ImageError> {
    for component in scan.iter() {
        let frame_component = &frame.components[component.frame_index];
        if quant[frame_component.quant_table as usize].is_none() {
            return Err(ImageError::InvalidHeader("missing JPEG quantization table"));
        }
        if dc_tables[component.dc_table].is_none() || ac_tables[component.ac_table].is_none() {
            return Err(ImageError::InvalidHeader("missing JPEG Huffman table"));
        }
    }
    let mut reader = BitReader::new(bytes, data_pos);
    let mut decoded_mcus = 0u32;
    let mut expected_restart = 0u8;
    for my in 0..frame.mcus_y {
        for mx in 0..frame.mcus_x {
            for component in scan.iter_mut() {
                let frame_index = component.frame_index;
                let quant_table = frame.components[frame_index].quant_table as usize;
                let h = usize::from(frame.components[frame_index].h);
                let v = usize::from(frame.components[frame_index].v);
                let stride = frame.components[frame_index].plane_width;
                let qt = &quant[quant_table]
                    .ok_or(ImageError::InvalidHeader("missing JPEG quantization table"))?;
                let dc = dc_tables[component.dc_table]
                    .as_ref()
                    .ok_or(ImageError::InvalidHeader("missing JPEG DC table"))?;
                let ac = ac_tables[component.ac_table]
                    .as_ref()
                    .ok_or(ImageError::InvalidHeader("missing JPEG AC table"))?;
                for block_v in 0..v {
                    for block_h in 0..h {
                        let coeffs =
                            decode_block(&mut reader, dc, ac, &mut component.dc_predictor, qt)?;
                        let bx = (mx * h + block_h) * 8;
                        let by = (my * v + block_v) * 8;
                        write_block(
                            &mut frame.components[frame_index].plane,
                            stride,
                            bx,
                            by,
                            &coeffs,
                        );
                    }
                }
            }
            decoded_mcus = decoded_mcus.saturating_add(1);
            let total_mcus = (frame.mcus_x * frame.mcus_y) as u32;
            if restart_interval > 0
                && decoded_mcus.is_multiple_of(u32::from(restart_interval))
                && decoded_mcus < total_mcus
            {
                reader.read_restart(expected_restart)?;
                expected_restart = expected_restart.wrapping_add(1);
                for component in scan.iter_mut() {
                    component.dc_predictor = 0;
                }
            }
        }
    }
    let marker = reader.take_marker()?;
    if marker != 0xD9 {
        return Err(ImageError::Unsupported("multiple JPEG scans"));
    }
    let _ = limits;
    Ok(())
}

/// Decodes JPEG bytes into an RGBA8 image.
///
/// # Errors
/// Returns a typed `ImageError` when input is malformed, unsupported, or over limits.
pub fn decode_jpeg(bytes: &[u8], limits: &ImageLimits) -> Result<Image, ImageError> {
    if bytes.len() > limits.max_encoded_bytes {
        return Err(ImageError::InputTooLarge);
    }
    if bytes.len() < 2 {
        return Err(ImageError::Truncated("JPEG signature"));
    }
    if bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return Err(ImageError::BadSignature);
    }
    let mut quant: [Option<[u16; 64]>; 4] = [None; 4];
    let mut dc_tables: [Option<Huffman>; 4] = [None, None, None, None];
    let mut ac_tables: [Option<Huffman>; 4] = [None, None, None, None];
    let mut frame: Option<Frame> = None;
    let mut restart_interval = 0u16;
    let mut pos = 2usize;
    while pos < bytes.len() {
        if bytes.get(pos) != Some(&0xFF) {
            return Err(ImageError::InvalidHeader("expected JPEG marker"));
        }
        while bytes.get(pos) == Some(&0xFF) {
            pos += 1;
        }
        let marker = *bytes.get(pos).ok_or(ImageError::Truncated("JPEG marker"))?;
        pos += 1;
        match marker {
            0xD9 => break,
            0x01 | 0xD0..=0xD7 | 0xD8 => continue,
            0xC0 | 0xC1 => {
                let length = usize::from(read_u16(bytes, pos)?);
                if length < 2 || pos + length > bytes.len() {
                    return Err(ImageError::Truncated("JPEG SOF segment"));
                }
                let data = &bytes[pos + 2..pos + length];
                frame = Some(parse_sof(data, limits)?);
                pos += length;
            }
            0xC2..=0xC3 | 0xC5..=0xC7 | 0xCA..=0xCB | 0xCD..=0xCF => {
                return Err(ImageError::Unsupported("progressive or arithmetic JPEG"));
            }
            0xC9 | 0xCC => return Err(ImageError::Unsupported("arithmetic JPEG")),
            0xC4 => {
                let length = usize::from(read_u16(bytes, pos)?);
                if length < 2 || pos + length > bytes.len() {
                    return Err(ImageError::Truncated("JPEG DHT segment"));
                }
                let data = &bytes[pos + 2..pos + length];
                parse_dht(data, &mut dc_tables, &mut ac_tables)?;
                pos += length;
            }
            0xDB => {
                let length = usize::from(read_u16(bytes, pos)?);
                if length < 2 || pos + length > bytes.len() {
                    return Err(ImageError::Truncated("JPEG DQT segment"));
                }
                let data = &bytes[pos + 2..pos + length];
                parse_dqt(data, &mut quant)?;
                pos += length;
            }
            0xDD => {
                let length = usize::from(read_u16(bytes, pos)?);
                if length != 4 || pos + length > bytes.len() {
                    return Err(ImageError::InvalidHeader("JPEG DRI segment"));
                }
                restart_interval = read_u16(bytes, pos + 2)?;
                pos += length;
            }
            0xDC..=0xFE => {
                let length = usize::from(read_u16(bytes, pos)?);
                if length < 2 || pos + length > bytes.len() {
                    return Err(ImageError::Truncated("JPEG segment"));
                }
                pos += length;
            }
            0xDA => {
                let length = usize::from(read_u16(bytes, pos)?);
                if length < 2 || pos + length > bytes.len() {
                    return Err(ImageError::Truncated("JPEG SOS segment"));
                }
                let data = &bytes[pos + 2..pos + length];
                let frame_ref = frame
                    .as_mut()
                    .ok_or(ImageError::InvalidHeader("JPEG scan before frame"))?;
                if data.is_empty() {
                    return Err(ImageError::InvalidHeader("JPEG SOS"));
                }
                let ns = usize::from(data[0]);
                if ns == 0 || ns > 4 || data.len() != 1 + ns * 2 + 3 {
                    return Err(ImageError::InvalidHeader("JPEG SOS length"));
                }
                if ns != frame_ref.components.len() {
                    return Err(ImageError::Unsupported("non-interleaved JPEG scan"));
                }
                let mut scan = Vec::with_capacity(ns);
                let mut seen = vec![false; frame_ref.components.len()];
                let mut scan_pos = 1usize;
                for _ in 0..ns {
                    let id = data[scan_pos];
                    let tables = data[scan_pos + 1];
                    scan_pos += 2;
                    let frame_index = frame_ref
                        .components
                        .iter()
                        .position(|component| component.id == id)
                        .ok_or(ImageError::InvalidHeader("unknown JPEG scan component"))?;
                    if seen[frame_index] {
                        return Err(ImageError::InvalidHeader("duplicate JPEG scan component"));
                    }
                    seen[frame_index] = true;
                    let dc_table = usize::from(tables >> 4);
                    let ac_table = usize::from(tables & 0x0F);
                    if dc_table >= 4 || ac_table >= 4 {
                        return Err(ImageError::InvalidHeader("JPEG scan table selector"));
                    }
                    scan.push(ScanComponent {
                        frame_index,
                        dc_table,
                        ac_table,
                        dc_predictor: 0,
                    });
                }
                let ss = data[scan_pos];
                let se = data[scan_pos + 1];
                let ah_al = data[scan_pos + 2];
                if ss != 0 || se != 63 || ah_al != 0 {
                    return Err(ImageError::Unsupported("progressive or spectral JPEG scan"));
                }
                decode_scan(
                    bytes,
                    pos + length,
                    frame_ref,
                    &mut scan,
                    &quant,
                    &dc_tables,
                    &ac_tables,
                    restart_interval,
                    limits,
                )?;
                let frame = frame_ref;
                return render_frame(frame, limits);
            }
            _ => return Err(ImageError::Unsupported("unknown JPEG marker")),
        }
    }
    Err(ImageError::Truncated("JPEG scan"))
}

fn sample_plane(component: &Component, x: usize, y: usize, max_h: u8, max_v: u8) -> u8 {
    let sx = x * usize::from(component.h) / usize::from(max_h);
    let sy = y * usize::from(component.v) / usize::from(max_v);
    let sx = sx.min(component.plane_width.saturating_sub(1));
    let sy = sy.min(component.plane_height.saturating_sub(1));
    component
        .plane
        .get(sy * component.plane_width + sx)
        .copied()
        .unwrap_or(0)
}

fn render_frame(frame: &Frame, limits: &ImageLimits) -> Result<Image, ImageError> {
    let pixel_count = u64::from(frame.width) * u64::from(frame.height);
    if pixel_count > limits.max_pixels {
        return Err(ImageError::PixelLimitExceeded);
    }
    let output_len = checked_usize(pixel_count * 4)?;
    let mut pixels = Vec::new();
    pixels
        .try_reserve_exact(output_len)
        .map_err(|_| ImageError::PixelLimitExceeded)?;
    pixels.resize(output_len, 255);
    let width = frame.width as usize;
    let height = frame.height as usize;
    let y_component = &frame.components[0];
    for y in 0..height {
        for x in 0..width {
            let luma = sample_plane(y_component, x, y, frame.max_h, frame.max_v);
            let (r, g, b) = if frame.components.len() == 3 {
                let cb = sample_plane(&frame.components[1], x, y, frame.max_h, frame.max_v);
                let cr = sample_plane(&frame.components[2], x, y, frame.max_h, frame.max_v);
                ycbcr_to_rgb(luma, cb, cr)
            } else {
                (luma, luma, luma)
            };
            let index = (y * width + x) * 4;
            if let Some(pixel) = pixels.get_mut(index..index + 4) {
                pixel[0] = r;
                pixel[1] = g;
                pixel[2] = b;
                pixel[3] = 255;
            }
        }
    }
    Image::from_rgba8(frame.width, frame.height, pixels)
}

fn ycbcr_to_rgb(y: u8, cb: u8, cr: u8) -> (u8, u8, u8) {
    let y = f32::from(y);
    let cb = f32::from(cb) - 128.0;
    let cr = f32::from(cr) - 128.0;
    let r = y + 1.402 * cr;
    let g = y - 0.344_136 * cb - 0.714_136 * cr;
    let b = y + 1.772 * cb;
    (
        r.round().clamp(0.0, 255.0) as u8,
        g.round().clamp(0.0, 255.0) as u8,
        b.round().clamp(0.0, 255.0) as u8,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // 1x1 baseline grayscale JPEG.
    const TINY_JPEG: &[u8] = &[
        0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x01, 0x00,
        0x48, 0x00, 0x48, 0x00, 0x00, 0xFF, 0xDB, 0x00, 0x43, 0x00, 0x08, 0x06, 0x06, 0x07, 0x06,
        0x05, 0x08, 0x07, 0x07, 0x07, 0x09, 0x09, 0x08, 0x0A, 0x0C, 0x14, 0x0D, 0x0C, 0x0B, 0x0B,
        0x0C, 0x19, 0x12, 0x13, 0x0F, 0x14, 0x1D, 0x1A, 0x1F, 0x1E, 0x1D, 0x1A, 0x1C, 0x1C, 0x20,
        0x24, 0x2E, 0x27, 0x20, 0x22, 0x2C, 0x23, 0x1C, 0x1C, 0x28, 0x37, 0x29, 0x2C, 0x30, 0x31,
        0x34, 0x34, 0x34, 0x1F, 0x27, 0x39, 0x3D, 0x38, 0x32, 0x3C, 0x2E, 0x33, 0x34, 0x32, 0xFF,
        0xC0, 0x00, 0x0B, 0x08, 0x00, 0x01, 0x00, 0x01, 0x01, 0x01, 0x11, 0x00, 0xFF, 0xC4, 0x00,
        0x14, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x09, 0xFF, 0xC4, 0x00, 0x14, 0x10, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0xDA, 0x00, 0x08,
        0x01, 0x01, 0x00, 0x00, 0x3F, 0x00, 0x54, 0xDF, 0xFF, 0xD9,
    ];

    #[test]
    fn should_decode_tiny_baseline_grayscale_jpeg() {
        let image = decode_jpeg(TINY_JPEG, &ImageLimits::default()).expect("decode");
        assert_eq!((image.width(), image.height()), (1, 1));
        let pixel = image.pixel(0, 0).expect("pixel");
        assert_eq!(pixel[3], 255);
        assert_eq!(pixel[0], pixel[1]);
        assert_eq!(pixel[1], pixel[2]);
    }

    #[test]
    fn should_reject_bad_signature_and_truncated_jpeg() {
        assert_eq!(
            decode_jpeg(b"not a jpeg", &ImageLimits::default()),
            Err(ImageError::BadSignature)
        );
        assert!(matches!(
            decode_jpeg(&TINY_JPEG[..TINY_JPEG.len() - 3], &ImageLimits::default()),
            Err(ImageError::Truncated(_))
        ));
    }

    #[test]
    fn should_reject_jpeg_over_input_and_pixel_limits() {
        let tiny = ImageLimits {
            max_encoded_bytes: 4,
            ..ImageLimits::default()
        };
        assert_eq!(
            decode_jpeg(TINY_JPEG, &tiny),
            Err(ImageError::InputTooLarge)
        );
        let zero = ImageLimits {
            max_pixels: 0,
            ..ImageLimits::default()
        };
        assert_eq!(
            decode_jpeg(TINY_JPEG, &zero),
            Err(ImageError::PixelLimitExceeded)
        );
    }

    #[test]
    fn should_decode_real_baseline_420_jpeg() {
        let bytes = include_bytes!("../../../tests/fixtures/photo_250.jpg");
        let image = decode_jpeg(bytes, &ImageLimits::default()).expect("decode real JPEG");
        assert_eq!((image.width(), image.height()), (250, 187));
        assert_eq!(image.pixel(0, 0).expect("pixel")[3], 255);
    }

    #[test]
    fn should_reject_progressive_jpeg() {
        let mut bytes = TINY_JPEG.to_vec();
        if let Some(index) = bytes.windows(2).position(|pair| pair == [0xFF, 0xC0]) {
            bytes[index + 1] = 0xC2;
            assert_eq!(
                decode_jpeg(&bytes, &ImageLimits::default()),
                Err(ImageError::Unsupported("progressive or arithmetic JPEG"))
            );
        }
    }
}
