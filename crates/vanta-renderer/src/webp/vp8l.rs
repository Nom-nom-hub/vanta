//! First-party WebP VP8L lossless bitstream decoder.
//!
//! The decoder implements the container-independent VP8L bitstream: transforms
//! (predictor, cross-colour, subtract-green, colour indexing), LZ77 backward
//! references with the two-dimensional distance map, colour cache, canonical
//! Huffman codes, and meta-Huffman groups. All reads are bounds-checked and all
//! allocations are bounded by [`ImageLimits`].

use crate::image::{ImageError, ImageLimits};

const NUM_LITERAL_CODES: usize = 256;
const NUM_LENGTH_CODES: usize = 24;
const NUM_DISTANCE_CODES: usize = 40;
const NUM_CODE_LENGTH_CODES: usize = 19;
const MAX_CODE_LENGTH: usize = 15;
const MAX_CACHE_BITS: u32 = 11;
const MAX_HUFFMAN_GROUPS: usize = 2600;
const MAX_RECURSION_DEPTH: u32 = 4;

const CODE_LENGTH_ORDER: [usize; NUM_CODE_LENGTH_CODES] = [
    17, 18, 0, 1, 2, 3, 4, 5, 16, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
];

// Distance codes 1..=120 map to a 2D neighbourhood around the current pixel.
// Each byte stores (y_offset << 4) | (8 - x_offset), matching the VP8L
// distance mapping table.
const DISTANCE_MAP: [u8; 120] = [
    0x18, 0x07, 0x17, 0x19, 0x28, 0x06, 0x27, 0x29, 0x16, 0x1a, 0x26, 0x2a, 0x38, 0x05, 0x37, 0x39,
    0x15, 0x1b, 0x36, 0x3a, 0x25, 0x2b, 0x48, 0x04, 0x47, 0x49, 0x14, 0x1c, 0x35, 0x3b, 0x46, 0x4a,
    0x24, 0x2c, 0x58, 0x45, 0x4b, 0x34, 0x3c, 0x03, 0x57, 0x59, 0x13, 0x1d, 0x56, 0x5a, 0x23, 0x2d,
    0x44, 0x4c, 0x55, 0x5b, 0x33, 0x3d, 0x68, 0x02, 0x67, 0x69, 0x12, 0x1e, 0x66, 0x6a, 0x22, 0x2e,
    0x54, 0x5c, 0x43, 0x4d, 0x65, 0x6b, 0x32, 0x3e, 0x78, 0x01, 0x77, 0x79, 0x53, 0x5d, 0x11, 0x1f,
    0x64, 0x6c, 0x42, 0x4e, 0x76, 0x7a, 0x21, 0x2f, 0x75, 0x7b, 0x31, 0x3f, 0x63, 0x6d, 0x52, 0x5e,
    0x00, 0x74, 0x7c, 0x41, 0x4f, 0x10, 0x20, 0x62, 0x6e, 0x30, 0x73, 0x7d, 0x51, 0x5f, 0x40, 0x72,
    0x7e, 0x61, 0x6f, 0x50, 0x71, 0x7f, 0x60, 0x70,
];

struct BitReader<'a> {
    data: &'a [u8],
    next_byte: usize,
    buffer: u64,
    buffered_bits: u32,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            next_byte: 0,
            buffer: 0,
            buffered_bits: 0,
        }
    }

    fn fill(&mut self) {
        while self.buffered_bits <= 56 && self.next_byte < self.data.len() {
            let byte = u64::from(self.data[self.next_byte]);
            self.buffer |= byte << self.buffered_bits;
            self.buffered_bits += 8;
            self.next_byte += 1;
        }
    }

    fn read_bits(&mut self, count: u32) -> Result<u32, ImageError> {
        if count == 0 {
            return Ok(0);
        }
        let count = count as usize;
        if count > 32 {
            return Err(ImageError::InvalidHeader("WebP VP8L bit count"));
        }
        self.fill();
        if (self.buffered_bits as usize) < count {
            return Err(ImageError::Truncated("WebP VP8L bitstream"));
        }
        let mask = if count == 32 {
            u64::from(u32::MAX)
        } else {
            (1u64 << count) - 1
        };
        let value = (self.buffer & mask) as u32;
        self.buffer >>= count;
        self.buffered_bits -= count as u32;
        Ok(value)
    }

    fn read_bit(&mut self) -> Result<u32, ImageError> {
        self.read_bits(1)
    }
}

#[derive(Clone)]
struct Huffman {
    single: Option<u16>,
    counts: [u16; MAX_CODE_LENGTH + 1],
    symbols: Vec<u16>,
}

impl Huffman {
    fn single(symbol: u16) -> Self {
        Self {
            single: Some(symbol),
            counts: [0; MAX_CODE_LENGTH + 1],
            symbols: Vec::new(),
        }
    }

    fn from_code_lengths(lengths: &[u8]) -> Result<Self, ImageError> {
        let mut nonzero = 0usize;
        let mut last_symbol = 0usize;
        for (symbol, &length) in lengths.iter().enumerate() {
            if length > MAX_CODE_LENGTH as u8 {
                return Err(ImageError::InvalidHeader("WebP VP8L prefix code length"));
            }
            if length != 0 {
                nonzero += 1;
                last_symbol = symbol;
            }
        }
        if nonzero == 0 {
            return Err(ImageError::InvalidHeader("WebP VP8L empty prefix code"));
        }
        if nonzero == 1 {
            return Ok(Self::single(last_symbol as u16));
        }
        let mut kraft = 0u64;
        for &length in lengths {
            if length != 0 {
                kraft += 1u64 << (MAX_CODE_LENGTH - usize::from(length));
            }
        }
        if kraft != (1u64 << MAX_CODE_LENGTH) {
            return Err(ImageError::InvalidHeader(
                "WebP VP8L incomplete prefix code",
            ));
        }
        let mut counts = [0u16; MAX_CODE_LENGTH + 1];
        for &length in lengths {
            if length != 0 {
                counts[usize::from(length)] += 1;
            }
        }
        let mut next_code = [0u32; MAX_CODE_LENGTH + 1];
        let mut code = 0u32;
        for length in 1..=MAX_CODE_LENGTH {
            code = (code + u32::from(counts[length - 1])) << 1;
            next_code[length] = code;
        }
        let mut symbols = Vec::with_capacity(nonzero);
        for (length, next) in next_code.iter_mut().enumerate().skip(1) {
            for (symbol, &symbol_length) in lengths.iter().enumerate() {
                if usize::from(symbol_length) == length {
                    symbols.push(symbol as u16);
                    *next = next
                        .checked_add(1)
                        .ok_or(ImageError::InvalidHeader("WebP VP8L prefix code overflow"))?;
                }
            }
        }
        Ok(Self {
            single: None,
            counts,
            symbols,
        })
    }

    fn decode(&self, reader: &mut BitReader<'_>) -> Result<u16, ImageError> {
        if let Some(symbol) = self.single {
            return Ok(symbol);
        }
        let mut code = 0u32;
        let mut first = 0u32;
        let mut index = 0usize;
        for length in 1..=MAX_CODE_LENGTH {
            let bit = reader.read_bit()?;
            code = (code << 1) | bit;
            let count = u32::from(self.counts[length]);
            if count != 0 && code >= first && code - first < count {
                let offset = (code - first) as usize;
                return self
                    .symbols
                    .get(index + offset)
                    .copied()
                    .ok_or(ImageError::InvalidHeader("WebP VP8L prefix symbol"));
            }
            index += count as usize;
            first = (first + count) << 1;
        }
        Err(ImageError::InvalidHeader("WebP VP8L invalid prefix code"))
    }
}

struct PrefixGroup {
    green: Huffman,
    red: Huffman,
    blue: Huffman,
    alpha: Huffman,
    distance: Huffman,
}

struct MetaHuffman {
    bits: u32,
    width: usize,
    map: Vec<usize>,
}

struct Transform {
    kind: TransformKind,
    old_width: u32,
    bits: u32,
    data: Vec<u32>,
}

enum TransformKind {
    Predictor,
    CrossColor,
    SubtractGreen,
    ColorIndexing,
}

fn div_ceil(value: u32, divisor: u32) -> u32 {
    value.div_ceil(divisor)
}

fn read_huffman_code(
    reader: &mut BitReader<'_>,
    alphabet_size: usize,
) -> Result<Huffman, ImageError> {
    let simple = reader.read_bit()? != 0;
    if simple {
        let num_symbols = reader.read_bit()? as usize + 1;
        let first_is_8bits = reader.read_bit()? != 0;
        let first = reader.read_bits(if first_is_8bits { 8 } else { 1 })? as usize;
        if first >= alphabet_size {
            return Err(ImageError::InvalidHeader(
                "WebP VP8L simple prefix symbol out of range",
            ));
        }
        if num_symbols == 1 {
            return Ok(Huffman::single(first as u16));
        }
        let second = reader.read_bits(8)? as usize;
        if second >= alphabet_size {
            return Err(ImageError::InvalidHeader(
                "WebP VP8L simple prefix symbol out of range",
            ));
        }
        if first == second {
            return Ok(Huffman::single(first as u16));
        }
        let mut lengths = vec![0u8; alphabet_size];
        lengths[first] = 1;
        lengths[second] = 1;
        return Huffman::from_code_lengths(&lengths);
    }

    let num_codes = reader.read_bits(4)? as usize + 4;
    if num_codes > NUM_CODE_LENGTH_CODES {
        return Err(ImageError::InvalidHeader("WebP VP8L code length count"));
    }
    let mut code_length_code_lengths = [0u8; NUM_CODE_LENGTH_CODES];
    for &symbol in &CODE_LENGTH_ORDER[..num_codes] {
        code_length_code_lengths[symbol] = reader.read_bits(3)? as u8;
    }
    let code_length_tree = Huffman::from_code_lengths(&code_length_code_lengths)?;

    let max_symbol = if reader.read_bit()? != 0 {
        let length_nbits = 2 + 2 * reader.read_bits(3)?;
        let max_symbol = 2 + reader.read_bits(length_nbits)?;
        if max_symbol as usize > alphabet_size {
            return Err(ImageError::InvalidHeader("WebP VP8L max prefix symbol"));
        }
        max_symbol as usize
    } else {
        alphabet_size
    };

    let mut lengths = vec![0u8; alphabet_size];
    let mut symbol = 0usize;
    let mut remaining = max_symbol;
    let mut previous = 8u8;
    while symbol < alphabet_size && remaining > 0 {
        remaining -= 1;
        let code = code_length_tree.decode(reader)?;
        if code < 16 {
            lengths[symbol] = code as u8;
            symbol += 1;
            if code != 0 {
                previous = code as u8;
            }
            continue;
        }
        let repeat_index = usize::from(code - 16);
        let (extra_bits, offset) = match repeat_index {
            0 => (2u32, 3usize),
            1 => (3, 3),
            2 => (7, 11),
            _ => return Err(ImageError::InvalidHeader("WebP VP8L repeat code")),
        };
        let repeat = reader.read_bits(extra_bits)? as usize + offset;
        if symbol + repeat > alphabet_size {
            return Err(ImageError::InvalidHeader(
                "WebP VP8L code length repeat overrun",
            ));
        }
        let value = if repeat_index == 0 { previous } else { 0 };
        for _ in 0..repeat {
            lengths[symbol] = value;
            symbol += 1;
        }
    }
    Huffman::from_code_lengths(&lengths)
}

fn read_huffman_codes(
    reader: &mut BitReader<'_>,
    width: u32,
    height: u32,
    color_cache_size: usize,
    allow_meta: bool,
    limits: &ImageLimits,
    depth: u32,
) -> Result<(Vec<PrefixGroup>, Option<MetaHuffman>), ImageError> {
    let green_alphabet = NUM_LITERAL_CODES + NUM_LENGTH_CODES + color_cache_size;
    let mut mapping: Vec<usize> = Vec::new();
    let mut meta: Option<MetaHuffman> = None;
    let mut num_used = 1usize;

    if allow_meta && reader.read_bit()? != 0 {
        let bits = reader.read_bits(3)? + 2;
        let huffman_width = div_ceil(width, 1u32 << bits);
        let huffman_height = div_ceil(height, 1u32 << bits);
        let entropy = decode_image_stream(
            reader,
            huffman_width,
            huffman_height,
            false,
            limits,
            depth + 1,
        )?;
        if entropy.len() != huffman_width as usize * huffman_height as usize {
            return Err(ImageError::InvalidHeader(
                "WebP VP8L entropy image size mismatch",
            ));
        }
        let mut raw_groups = Vec::with_capacity(entropy.len());
        let mut max_group = 0usize;
        for pixel in entropy {
            let group = ((pixel >> 8) & 0xffff) as usize;
            max_group = max_group.max(group);
            raw_groups.push(group);
        }
        if max_group >= MAX_HUFFMAN_GROUPS {
            return Err(ImageError::InvalidHeader(
                "WebP VP8L too many Huffman groups",
            ));
        }
        let total_groups = max_group + 1;
        mapping = vec![usize::MAX; total_groups];
        let mut map = Vec::with_capacity(raw_groups.len());
        let mut used = 0usize;
        for group in raw_groups {
            let mapped = if mapping[group] == usize::MAX {
                let next = used;
                mapping[group] = next;
                used += 1;
                next
            } else {
                mapping[group]
            };
            map.push(mapped);
        }
        num_used = used;
        meta = Some(MetaHuffman {
            bits,
            width: huffman_width as usize,
            map,
        });
    }

    let mut slots: Vec<Option<PrefixGroup>> = (0..num_used).map(|_| None).collect();
    let targets = if meta.is_some() {
        mapping.clone()
    } else {
        vec![0usize]
    };
    for target in targets {
        let green = read_huffman_code(reader, green_alphabet)?;
        let red = read_huffman_code(reader, NUM_LITERAL_CODES)?;
        let blue = read_huffman_code(reader, NUM_LITERAL_CODES)?;
        let alpha = read_huffman_code(reader, NUM_LITERAL_CODES)?;
        let distance = read_huffman_code(reader, NUM_DISTANCE_CODES)?;
        if target != usize::MAX {
            slots[target] = Some(PrefixGroup {
                green,
                red,
                blue,
                alpha,
                distance,
            });
        }
    }
    let mut groups = Vec::with_capacity(num_used);
    for slot in slots {
        groups.push(slot.ok_or(ImageError::InvalidHeader("WebP VP8L missing Huffman group"))?);
    }
    Ok((groups, meta))
}

fn read_lz77_param(reader: &mut BitReader<'_>, symbol: u32) -> Result<u32, ImageError> {
    if symbol < 4 {
        return Ok(symbol + 1);
    }
    let extra_bits = (symbol - 2) >> 1;
    let offset = (2 + (symbol & 1)) << extra_bits;
    let extra = reader.read_bits(extra_bits)?;
    offset
        .checked_add(extra)
        .and_then(|value| value.checked_add(1))
        .ok_or(ImageError::InvalidHeader(
            "WebP VP8L LZ77 parameter overflow",
        ))
}

fn distance_to_pixels(width: u32, distance_code: u32) -> u32 {
    if distance_code > DISTANCE_MAP.len() as u32 {
        return distance_code - DISTANCE_MAP.len() as u32;
    }
    let index = (distance_code.saturating_sub(1) as usize).min(DISTANCE_MAP.len() - 1);
    let packed = DISTANCE_MAP[index];
    let y_offset = i64::from(packed >> 4);
    let x_offset = i64::from(8 - (packed & 0x0f));
    let distance = y_offset * i64::from(width) + x_offset;
    if distance >= 1 { distance as u32 } else { 1 }
}

#[inline]
fn cache_insert(cache: &mut [u32], cache_bits: u32, pixel: u32) {
    if cache_bits == 0 {
        return;
    }
    let hash = pixel.wrapping_mul(0x1e35_a7bd) >> (32 - cache_bits);
    if let Some(slot) = cache.get_mut(hash as usize) {
        *slot = pixel;
    }
}

fn decode_pixels(
    reader: &mut BitReader<'_>,
    width: u32,
    height: u32,
    groups: &[PrefixGroup],
    meta: Option<&MetaHuffman>,
    color_cache_bits: u32,
    color_cache_size: usize,
) -> Result<Vec<u32>, ImageError> {
    let total = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|value| usize::try_from(value).ok())
        .ok_or(ImageError::PixelLimitExceeded)?;
    let mut pixels = Vec::with_capacity(total);
    let mut cache = if color_cache_size > 0 {
        vec![0u32; color_cache_size]
    } else {
        Vec::new()
    };
    let width_usize = width as usize;
    let mut index = 0usize;
    while index < total {
        let group_index = if let Some(meta) = meta {
            let x = index % width_usize;
            let y = index / width_usize;
            let position = (y >> meta.bits) * meta.width + (x >> meta.bits);
            *meta
                .map
                .get(position)
                .ok_or(ImageError::InvalidHeader("WebP VP8L meta tile index"))?
        } else {
            0
        };
        let group = groups
            .get(group_index)
            .ok_or(ImageError::InvalidHeader("WebP VP8L group index"))?;
        let green = usize::from(group.green.decode(reader)?);
        if green < NUM_LITERAL_CODES {
            let red = group.red.decode(reader)?;
            let blue = group.blue.decode(reader)?;
            let alpha = group.alpha.decode(reader)?;
            let pixel = (u32::from(alpha) << 24)
                | (u32::from(red) << 16)
                | ((green as u32) << 8)
                | u32::from(blue);
            pixels.push(pixel);
            cache_insert(&mut cache, color_cache_bits, pixel);
            index += 1;
            continue;
        }
        if green < NUM_LITERAL_CODES + NUM_LENGTH_CODES {
            let length = read_lz77_param(reader, (green - NUM_LITERAL_CODES) as u32)?;
            let distance_symbol = u32::from(group.distance.decode(reader)?);
            let distance_code = read_lz77_param(reader, distance_symbol)?;
            let distance = distance_to_pixels(width, distance_code) as usize;
            let length = length as usize;
            if distance == 0 || distance > index {
                return Err(ImageError::InvalidHeader("WebP VP8L LZ77 distance"));
            }
            let end = index
                .checked_add(length)
                .ok_or(ImageError::InvalidHeader("WebP VP8L LZ77 length"))?;
            if end > total {
                return Err(ImageError::InvalidHeader("WebP VP8L LZ77 overrun"));
            }
            for _ in 0..length {
                let pixel = *pixels
                    .get(index - distance)
                    .ok_or(ImageError::InvalidHeader("WebP VP8L LZ77 source"))?;
                pixels.push(pixel);
                cache_insert(&mut cache, color_cache_bits, pixel);
                index += 1;
            }
            continue;
        }
        if green < NUM_LITERAL_CODES + NUM_LENGTH_CODES + color_cache_size {
            let cache_index = green - NUM_LITERAL_CODES - NUM_LENGTH_CODES;
            let pixel = *cache
                .get(cache_index)
                .ok_or(ImageError::InvalidHeader("WebP VP8L color cache index"))?;
            pixels.push(pixel);
            cache_insert(&mut cache, color_cache_bits, pixel);
            index += 1;
            continue;
        }
        return Err(ImageError::InvalidHeader("WebP VP8L green symbol"));
    }
    Ok(pixels)
}

fn add_pixels(a: u32, b: u32) -> u32 {
    let alpha = ((a >> 24).wrapping_add(b >> 24)) & 0xff;
    let red = (((a >> 16) & 0xff).wrapping_add((b >> 16) & 0xff)) & 0xff;
    let green = (((a >> 8) & 0xff).wrapping_add((b >> 8) & 0xff)) & 0xff;
    let blue = ((a & 0xff).wrapping_add(b & 0xff)) & 0xff;
    (alpha << 24) | (red << 16) | (green << 8) | blue
}

fn average2(a: u32, b: u32) -> u32 {
    let mut out = 0u32;
    for shift in [24u32, 16, 8, 0] {
        let channel = (((a >> shift) & 0xff) + ((b >> shift) & 0xff)) / 2;
        out |= channel << shift;
    }
    out
}

fn clamp_channel(value: i32) -> u32 {
    value.clamp(0, 255) as u32
}

fn clamp_add_subtract_full(a: u32, b: u32, c: u32) -> u32 {
    let mut out = 0u32;
    for shift in [24u32, 16, 8, 0] {
        let av = ((a >> shift) & 0xff) as i32;
        let bv = ((b >> shift) & 0xff) as i32;
        let cv = ((c >> shift) & 0xff) as i32;
        out |= clamp_channel(av + bv - cv) << shift;
    }
    out
}

fn clamp_add_subtract_half(a: u32, b: u32) -> u32 {
    let mut out = 0u32;
    for shift in [24u32, 16, 8, 0] {
        let av = ((a >> shift) & 0xff) as i32;
        let bv = ((b >> shift) & 0xff) as i32;
        out |= clamp_channel(av + (av - bv) / 2) << shift;
    }
    out
}

fn select_predictor(left: u32, top: u32, top_left: u32) -> u32 {
    let mut distance_left = 0i32;
    let mut distance_top = 0i32;
    for shift in [24u32, 16, 8, 0] {
        let l = ((left >> shift) & 0xff) as i32;
        let t = ((top >> shift) & 0xff) as i32;
        let tl = ((top_left >> shift) & 0xff) as i32;
        let estimate = l + t - tl;
        distance_left += (estimate - l).abs();
        distance_top += (estimate - t).abs();
    }
    if distance_left < distance_top {
        left
    } else {
        top
    }
}

fn predictor(left: u32, top: u32, top_left: u32, top_right: u32, mode: u32) -> u32 {
    match mode {
        0 => 0xff00_0000,
        1 => left,
        2 => top,
        3 => top_right,
        4 => top_left,
        5 => average2(average2(left, top_right), top),
        6 => average2(left, top_left),
        7 => average2(left, top),
        8 => average2(top_left, top),
        9 => average2(top, top_right),
        10 => average2(average2(left, top_left), average2(top, top_right)),
        11 => select_predictor(left, top, top_left),
        12 => clamp_add_subtract_full(left, top, top_left),
        13 => clamp_add_subtract_half(average2(left, top), top_left),
        _ => 0xff00_0000,
    }
}

fn color_delta(transform: u8, channel: u8) -> i32 {
    let t = i32::from(transform as i8);
    let c = i32::from(channel as i8);
    (t * c) >> 5
}

fn apply_inverse_transform(
    transform: &Transform,
    input: &[u32],
    height: u32,
) -> Result<Vec<u32>, ImageError> {
    let height = height as usize;
    let old_width = transform.old_width as usize;
    match transform.kind {
        TransformKind::SubtractGreen => {
            if input.len() != old_width * height {
                return Err(ImageError::InvalidHeader("WebP VP8L subtract green size"));
            }
            let mut out = Vec::with_capacity(input.len());
            for &pixel in input {
                let green = (pixel >> 8) & 0xff;
                let red = (((pixel >> 16) & 0xff) + green) & 0xff;
                let blue = ((pixel & 0xff) + green) & 0xff;
                out.push((pixel & 0xff00_ff00) | (red << 16) | blue);
            }
            Ok(out)
        }
        TransformKind::ColorIndexing => {
            let bits = transform.bits;
            let group_pixels = 1usize << bits;
            let input_width = old_width.div_ceil(group_pixels);
            if input.len() != input_width * height {
                return Err(ImageError::InvalidHeader("WebP VP8L color indexing size"));
            }
            let bits_per_pixel = 8 >> bits;
            let mask = (1u32 << bits_per_pixel) - 1;
            let mut out = vec![0u32; old_width * height];
            for y in 0..height {
                let src_row = &input[y * input_width..(y + 1) * input_width];
                let dst_row = &mut out[y * old_width..(y + 1) * old_width];
                for (x, dst) in dst_row.iter_mut().enumerate() {
                    let packed = (src_row[x >> bits] >> 8) & 0xff;
                    let shift = (x & (group_pixels - 1)) * bits_per_pixel;
                    let palette_index = ((packed >> shift) & mask) as usize;
                    *dst = transform.data.get(palette_index).copied().unwrap_or(0);
                }
            }
            Ok(out)
        }
        TransformKind::Predictor => {
            let bits = transform.bits;
            let tile_width = 1u32 << bits;
            let tiles_w = div_ceil(transform.old_width, tile_width) as usize;
            let tiles_h = div_ceil(height as u32, tile_width) as usize;
            if input.len() != old_width * height || transform.data.len() != tiles_w * tiles_h {
                return Err(ImageError::InvalidHeader("WebP VP8L predictor size"));
            }
            let mut out = vec![0u32; old_width * height];
            for y in 0..height {
                for x in 0..old_width {
                    let residual = input[y * old_width + x];
                    let predicted = if y == 0 {
                        if x == 0 {
                            0xff00_0000
                        } else {
                            out[y * old_width + x - 1]
                        }
                    } else if x == 0 {
                        out[(y - 1) * old_width]
                    } else {
                        let mode_pixel = transform.data[(y >> bits) * tiles_w + (x >> bits)];
                        let mode = (mode_pixel >> 8) & 0xf;
                        if mode > 13 {
                            return Err(ImageError::InvalidHeader("WebP VP8L predictor mode"));
                        }
                        let left = out[y * old_width + x - 1];
                        let top = out[(y - 1) * old_width + x];
                        let top_left = out[(y - 1) * old_width + x - 1];
                        let top_right = if x + 1 < old_width {
                            out[(y - 1) * old_width + x + 1]
                        } else {
                            out[y * old_width]
                        };
                        predictor(left, top, top_left, top_right, mode)
                    };
                    out[y * old_width + x] = add_pixels(residual, predicted);
                }
            }
            Ok(out)
        }
        TransformKind::CrossColor => {
            let bits = transform.bits;
            let tile_width = 1u32 << bits;
            let tiles_w = div_ceil(transform.old_width, tile_width) as usize;
            let tiles_h = div_ceil(height as u32, tile_width) as usize;
            if input.len() != old_width * height || transform.data.len() != tiles_w * tiles_h {
                return Err(ImageError::InvalidHeader("WebP VP8L colour transform size"));
            }
            let mut out = Vec::with_capacity(input.len());
            for y in 0..height {
                for x in 0..old_width {
                    let pixel = input[y * old_width + x];
                    let tile = transform.data[(y >> bits) * tiles_w + (x >> bits)];
                    let green_to_red = (tile & 0xff) as u8;
                    let green_to_blue = ((tile >> 8) & 0xff) as u8;
                    let red_to_blue = ((tile >> 16) & 0xff) as u8;
                    let green = (pixel >> 8) as u8;
                    let red = (pixel >> 16) as u8;
                    let blue = pixel as u8;
                    let new_red = (i32::from(red) + color_delta(green_to_red, green)) & 0xff;
                    let new_blue = (i32::from(blue)
                        + color_delta(green_to_blue, green)
                        + color_delta(red_to_blue, new_red as u8))
                        & 0xff;
                    let out_pixel =
                        (pixel & 0xff00_ff00) | ((new_red as u32) << 16) | new_blue as u32;
                    out.push(out_pixel);
                }
            }
            Ok(out)
        }
    }
}

fn decode_image_stream(
    reader: &mut BitReader<'_>,
    width: u32,
    height: u32,
    is_level0: bool,
    limits: &ImageLimits,
    depth: u32,
) -> Result<Vec<u32>, ImageError> {
    if depth > MAX_RECURSION_DEPTH {
        return Err(ImageError::InvalidHeader("WebP VP8L recursion depth"));
    }
    if width == 0 || height == 0 {
        return Err(ImageError::InvalidDimensions);
    }
    let total = u64::from(width)
        .checked_mul(u64::from(height))
        .ok_or(ImageError::PixelLimitExceeded)?;
    if total > limits.max_pixels {
        return Err(ImageError::PixelLimitExceeded);
    }

    let mut current_width = width;
    let mut transforms = Vec::new();
    if is_level0 {
        let mut seen = 0u8;
        loop {
            if reader.read_bit()? == 0 {
                break;
            }
            let transform_type = reader.read_bits(2)? as u8;
            if seen & (1 << transform_type) != 0 {
                return Err(ImageError::InvalidHeader("WebP VP8L duplicate transform"));
            }
            seen |= 1 << transform_type;
            match transform_type {
                0 | 1 => {
                    let bits = reader.read_bits(3)? + 2;
                    let tile_size = 1u32 << bits;
                    let tile_width = div_ceil(current_width, tile_size);
                    let tile_height = div_ceil(height, tile_size);
                    let data = decode_image_stream(
                        reader,
                        tile_width,
                        tile_height,
                        false,
                        limits,
                        depth + 1,
                    )?;
                    if data.len() != tile_width as usize * tile_height as usize {
                        return Err(ImageError::InvalidHeader("WebP VP8L transform image size"));
                    }
                    transforms.push(Transform {
                        kind: if transform_type == 0 {
                            TransformKind::Predictor
                        } else {
                            TransformKind::CrossColor
                        },
                        old_width: current_width,
                        bits,
                        data,
                    });
                }
                2 => transforms.push(Transform {
                    kind: TransformKind::SubtractGreen,
                    old_width: current_width,
                    bits: 0,
                    data: Vec::new(),
                }),
                3 => {
                    let num_colors = reader.read_bits(8)? + 1;
                    let bits = if num_colors > 16 {
                        0
                    } else if num_colors > 4 {
                        1
                    } else if num_colors > 2 {
                        2
                    } else {
                        3
                    };
                    let old_width = current_width;
                    current_width = div_ceil(old_width, 1u32 << bits);
                    let table =
                        decode_image_stream(reader, num_colors, 1, false, limits, depth + 1)?;
                    if table.len() != num_colors as usize {
                        return Err(ImageError::InvalidHeader("WebP VP8L colour table size"));
                    }
                    let final_colors = 1usize << (8 >> bits);
                    let mut color_map = vec![0u32; final_colors];
                    color_map[0] = table[0];
                    for index in 1..num_colors as usize {
                        color_map[index] = add_pixels(color_map[index - 1], table[index]);
                    }
                    transforms.push(Transform {
                        kind: TransformKind::ColorIndexing,
                        old_width,
                        bits,
                        data: color_map,
                    });
                }
                _ => {
                    return Err(ImageError::InvalidHeader("WebP VP8L transform type"));
                }
            }
        }
    }

    let color_cache_bits = if reader.read_bit()? != 0 {
        let bits = reader.read_bits(4)?;
        if !(1..=MAX_CACHE_BITS).contains(&bits) {
            return Err(ImageError::InvalidHeader("WebP VP8L color cache bits"));
        }
        bits
    } else {
        0
    };
    let color_cache_size = if color_cache_bits > 0 {
        1usize << color_cache_bits
    } else {
        0
    };

    let (groups, meta) = read_huffman_codes(
        reader,
        current_width,
        height,
        color_cache_size,
        is_level0,
        limits,
        depth,
    )?;
    let mut pixels = decode_pixels(
        reader,
        current_width,
        height,
        &groups,
        meta.as_ref(),
        color_cache_bits,
        color_cache_size,
    )?;
    if is_level0 {
        for transform in transforms.iter().rev() {
            pixels = apply_inverse_transform(transform, &pixels, height)?;
        }
    }
    Ok(pixels)
}

/// Decodes a VP8L bitstream body without the 5-byte VP8L header.
///
/// Returns ARGB pixels (`alpha << 24 | red << 16 | green << 8 | blue`).
/// `is_level0` enables transforms and meta-Huffman groups for the top-level
/// image and the compressed alpha stream; subresolution images pass `false`.
pub(super) fn decode_stream(
    data: &[u8],
    width: u32,
    height: u32,
    is_level0: bool,
    limits: &ImageLimits,
) -> Result<Vec<u32>, ImageError> {
    let mut reader = BitReader::new(data);
    decode_image_stream(&mut reader, width, height, is_level0, limits, 0)
}
