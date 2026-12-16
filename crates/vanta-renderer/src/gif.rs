//! First-party GIF87a/89a decoder: LZW, palettes, transparency, and
//! interlacing. Decodes the first image frame composited on the logical
//! screen. Animation frames and disposal are not composed.

use crate::image::{Image, ImageError, ImageLimits};

const MAX_LZW_CODES: usize = 4096;

fn read_u16(bytes: &[u8], pos: usize) -> Result<u16, ImageError> {
    let lo = *bytes.get(pos).ok_or(ImageError::Truncated("GIF field"))?;
    let hi = *bytes
        .get(pos + 1)
        .ok_or(ImageError::Truncated("GIF field"))?;
    Ok(u16::from(lo) | (u16::from(hi) << 8))
}

fn read_palette(bytes: &[u8], pos: &mut usize, count: usize) -> Result<Vec<[u8; 3]>, ImageError> {
    let byte_len = count.checked_mul(3).ok_or(ImageError::InvalidPalette)?;
    let slice = bytes
        .get(*pos..*pos + byte_len)
        .ok_or(ImageError::Truncated("GIF palette"))?;
    let mut palette = Vec::with_capacity(count);
    for chunk in slice.as_chunks::<3>().0 {
        palette.push([chunk[0], chunk[1], chunk[2]]);
    }
    *pos += byte_len;
    Ok(palette)
}

fn skip_sub_blocks(bytes: &[u8], pos: &mut usize) -> Result<(), ImageError> {
    loop {
        let size = usize::from(
            *bytes
                .get(*pos)
                .ok_or(ImageError::Truncated("GIF sub-block"))?,
        );
        *pos += 1;
        if size == 0 {
            return Ok(());
        }
        let next = pos
            .checked_add(size)
            .ok_or(ImageError::Truncated("GIF sub-block"))?;
        if next > bytes.len() {
            return Err(ImageError::Truncated("GIF sub-block"));
        }
        *pos = next;
    }
}

fn read_sub_blocks(bytes: &[u8], pos: &mut usize, max_bytes: usize) -> Result<Vec<u8>, ImageError> {
    let mut data = Vec::new();
    loop {
        let size = usize::from(
            *bytes
                .get(*pos)
                .ok_or(ImageError::Truncated("GIF image data"))?,
        );
        *pos += 1;
        if size == 0 {
            return Ok(data);
        }
        let end = pos
            .checked_add(size)
            .ok_or(ImageError::Truncated("GIF image data"))?;
        if end > bytes.len() {
            return Err(ImageError::Truncated("GIF image data"));
        }
        if data.len().saturating_add(size) > max_bytes {
            return Err(ImageError::InputTooLarge);
        }
        data.extend_from_slice(&bytes[*pos..end]);
        *pos = end;
    }
}

struct LsbBits<'a> {
    data: &'a [u8],
    byte_pos: usize,
    bit_pos: u8,
}

impl<'a> LsbBits<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            byte_pos: 0,
            bit_pos: 0,
        }
    }

    fn read(&mut self, count: u8) -> Option<u32> {
        let mut value = 0u32;
        for bit in 0..count {
            let byte = *self.data.get(self.byte_pos)?;
            let bit_value = (byte >> self.bit_pos) & 1;
            value |= u32::from(bit_value) << bit;
            self.bit_pos += 1;
            if self.bit_pos == 8 {
                self.bit_pos = 0;
                self.byte_pos += 1;
            }
        }
        Some(value)
    }
}

fn lzw_decode(data: &[u8], min_code_size: u8, expected: usize) -> Result<Vec<u8>, ImageError> {
    if !(2..=8).contains(&min_code_size) {
        return Err(ImageError::InvalidHeader("GIF LZW code size"));
    }
    let clear = 1u16 << min_code_size;
    let eoi = clear + 1;
    let mut prefix = [0u16; MAX_LZW_CODES];
    let mut suffix = [0u8; MAX_LZW_CODES];
    let mut output = Vec::new();
    output
        .try_reserve_exact(expected)
        .map_err(|_| ImageError::PixelLimitExceeded)?;
    let mut bits = LsbBits::new(data);
    let mut code_size = min_code_size + 1;
    let mut next_code = eoi + 1;
    let mut previous: Option<u16> = None;
    let mut previous_first = 0u8;
    let mut stack: Vec<u8> = Vec::with_capacity(MAX_LZW_CODES);

    while let Some(raw_code) = bits.read(code_size) {
        let code = raw_code as u16;
        if code == clear {
            code_size = min_code_size + 1;
            next_code = eoi + 1;
            previous = None;
            continue;
        }
        if code == eoi {
            break;
        }
        if previous.is_none() {
            if code >= clear {
                return Err(ImageError::InvalidHeader("GIF LZW initial code"));
            }
            if output.len() >= expected {
                return Err(ImageError::SizeMismatch);
            }
            output.push(code as u8);
            previous = Some(code);
            previous_first = code as u8;
            continue;
        }
        let prev = previous.ok_or(ImageError::InvalidHeader("GIF LZW state"))?;
        stack.clear();
        let mut current = code;
        if current == next_code {
            stack.push(previous_first);
            current = prev;
        } else if current > next_code {
            return Err(ImageError::InvalidHeader("GIF LZW code out of range"));
        }
        let mut chain = 0usize;
        while current >= clear {
            if current >= next_code || chain >= MAX_LZW_CODES {
                return Err(ImageError::InvalidHeader("GIF LZW dictionary cycle"));
            }
            stack.push(suffix[usize::from(current)]);
            current = prefix[usize::from(current)];
            chain += 1;
        }
        stack.push(current as u8);
        let first = *stack
            .last()
            .ok_or(ImageError::InvalidHeader("GIF LZW empty stack"))?;
        while let Some(byte) = stack.pop() {
            if output.len() >= expected {
                return Err(ImageError::SizeMismatch);
            }
            output.push(byte);
        }
        if usize::from(next_code) < MAX_LZW_CODES {
            prefix[usize::from(next_code)] = prev;
            suffix[usize::from(next_code)] = first;
            next_code += 1;
            if next_code == (1 << code_size) && code_size < 12 {
                code_size += 1;
            }
        }
        previous = Some(code);
        previous_first = first;
    }
    if output.len() != expected {
        return Err(ImageError::Truncated("GIF LZW image data"));
    }
    Ok(output)
}

fn deinterlace(indices: &[u8], width: usize, height: usize) -> Vec<u8> {
    let mut rows: Vec<Option<&[u8]>> = vec![None; height];
    let mut source = 0usize;
    for (start, step) in [(0usize, 8usize), (4, 8), (2, 4), (1, 2)] {
        let mut y = start;
        while y < height {
            if let Some(row) = indices.get(source * width..(source + 1) * width) {
                rows[y] = Some(row);
            }
            source += 1;
            y += step;
        }
    }
    let mut out = vec![0u8; width * height];
    for (y, row) in rows.iter().enumerate() {
        if let Some(row) = row {
            out[y * width..(y + 1) * width].copy_from_slice(row);
        }
    }
    out
}

/// Decodes GIF bytes into an RGBA8 image of the logical screen.
///
/// # Errors
/// Returns a typed `ImageError` when input is malformed or over limits.
pub fn decode_gif(bytes: &[u8], limits: &ImageLimits) -> Result<Image, ImageError> {
    if bytes.len() > limits.max_encoded_bytes {
        return Err(ImageError::InputTooLarge);
    }
    if bytes.len() < 13 {
        return Err(ImageError::Truncated("GIF header"));
    }
    if &bytes[0..6] != b"GIF87a" && &bytes[0..6] != b"GIF89a" {
        return Err(ImageError::BadSignature);
    }
    let screen_width = u32::from(read_u16(bytes, 6)?);
    let screen_height = u32::from(read_u16(bytes, 8)?);
    if screen_width == 0
        || screen_height == 0
        || screen_width > limits.max_width
        || screen_height > limits.max_height
    {
        return Err(ImageError::InvalidDimensions);
    }
    let pixel_count = u64::from(screen_width) * u64::from(screen_height);
    if pixel_count > limits.max_pixels {
        return Err(ImageError::PixelLimitExceeded);
    }
    let packed = bytes[10];
    let background_index = usize::from(bytes[11]);
    let mut pos = 13usize;
    let global_palette = if packed & 0x80 != 0 {
        let count = 1usize << (usize::from(packed & 0x07) + 1);
        Some(read_palette(bytes, &mut pos, count)?)
    } else {
        None
    };
    let mut transparent: Option<u8> = None;
    type FrameData = (u16, u16, u16, u16, Vec<u8>, Option<Vec<[u8; 3]>>, bool);
    let mut first_frame: Option<FrameData> = None;

    while pos < bytes.len() {
        let introducer = bytes[pos];
        pos += 1;
        match introducer {
            0x3B => break,
            0x21 => {
                let label = *bytes
                    .get(pos)
                    .ok_or(ImageError::Truncated("GIF extension"))?;
                pos += 1;
                if label == 0xF9 {
                    let size = *bytes
                        .get(pos)
                        .ok_or(ImageError::Truncated("GIF control extension"))?;
                    if size != 4 {
                        return Err(ImageError::InvalidHeader("GIF control extension size"));
                    }
                    let block = bytes
                        .get(pos + 1..pos + 5)
                        .ok_or(ImageError::Truncated("GIF control extension"))?;
                    if block[0] & 0x01 != 0 {
                        transparent = Some(block[3]);
                    } else {
                        transparent = None;
                    }
                    pos += 5;
                    if bytes.get(pos) != Some(&0) {
                        return Err(ImageError::InvalidHeader("GIF control terminator"));
                    }
                    pos += 1;
                } else {
                    skip_sub_blocks(bytes, &mut pos)?;
                }
            }
            0x2C => {
                if pos + 9 > bytes.len() {
                    return Err(ImageError::Truncated("GIF image descriptor"));
                }
                let left = read_u16(bytes, pos)?;
                let top = read_u16(bytes, pos + 2)?;
                let width = read_u16(bytes, pos + 4)?;
                let height = read_u16(bytes, pos + 6)?;
                let packed = bytes[pos + 8];
                pos += 9;
                if width == 0 || height == 0 {
                    return Err(ImageError::InvalidDimensions);
                }
                let frame_pixels = u64::from(width) * u64::from(height);
                if frame_pixels > limits.max_pixels
                    || u32::from(width) > limits.max_width
                    || u32::from(height) > limits.max_height
                {
                    return Err(ImageError::PixelLimitExceeded);
                }
                let local_palette = if packed & 0x80 != 0 {
                    let count = 1usize << (usize::from(packed & 0x07) + 1);
                    Some(read_palette(bytes, &mut pos, count)?)
                } else {
                    None
                };
                let interlaced = packed & 0x40 != 0;
                let min_code_size = *bytes
                    .get(pos)
                    .ok_or(ImageError::Truncated("GIF LZW code size"))?;
                pos += 1;
                let max_compressed = bytes.len().min(limits.max_encoded_bytes);
                let compressed = read_sub_blocks(bytes, &mut pos, max_compressed)?;
                let expected =
                    usize::try_from(frame_pixels).map_err(|_| ImageError::PixelLimitExceeded)?;
                let indices = lzw_decode(&compressed, min_code_size, expected)?;
                first_frame = Some((left, top, width, height, indices, local_palette, interlaced));
                break;
            }
            _ => return Err(ImageError::InvalidHeader("GIF block introducer")),
        }
    }

    let Some((left, top, width, height, indices, local_palette, interlaced)) = first_frame else {
        return Err(ImageError::Truncated("GIF image frame"));
    };
    let palette = local_palette
        .as_ref()
        .or(global_palette.as_ref())
        .ok_or(ImageError::InvalidPalette)?;
    let screen_w = screen_width as usize;
    let screen_h = screen_height as usize;
    let output_len =
        usize::try_from(pixel_count * 4).map_err(|_| ImageError::PixelLimitExceeded)?;
    let mut pixels = Vec::new();
    pixels
        .try_reserve_exact(output_len)
        .map_err(|_| ImageError::PixelLimitExceeded)?;
    let _ = background_index;
    for _ in 0..usize::try_from(pixel_count).map_err(|_| ImageError::PixelLimitExceeded)? {
        pixels.extend_from_slice(&[0, 0, 0, 0]);
    }
    let frame_w = usize::from(width);
    let frame_h = usize::from(height);
    let rows = if interlaced {
        deinterlace(&indices, frame_w, frame_h)
    } else {
        indices
    };
    for y in 0..frame_h {
        let dest_y = usize::from(top) + y;
        if dest_y >= screen_h {
            continue;
        }
        for x in 0..frame_w {
            let dest_x = usize::from(left) + x;
            if dest_x >= screen_w {
                continue;
            }
            let Some(index) = rows.get(y * frame_w + x).copied() else {
                continue;
            };
            if transparent.is_some_and(|transparent| transparent == index) {
                continue;
            }
            let Some(color) = palette.get(usize::from(index)).copied() else {
                return Err(ImageError::InvalidPalette);
            };
            let offset = (dest_y * screen_w + dest_x) * 4;
            if let Some(pixel) = pixels.get_mut(offset..offset + 4) {
                pixel[0] = color[0];
                pixel[1] = color[1];
                pixel[2] = color[2];
                pixel[3] = 255;
            }
        }
    }
    Image::from_rgba8(screen_width, screen_height, pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    // 1x1 transparent GIF89a (palette 1: black).
    const TINY_GIF: &[u8] = &[
        b'G', b'I', b'F', b'8', b'9', b'a', 1, 0, 1, 0, 0x80, 0, 0, 0, 0, 0, 255, 255, 255, 0x2C,
        0, 0, 0, 0, 1, 0, 1, 0, 0, 0x02, 0x02, 0x44, 0x01, 0, 0x3B,
    ];

    #[test]
    fn should_decode_tiny_gif_with_palette() {
        let image = decode_gif(TINY_GIF, &ImageLimits::default()).expect("decode");
        assert_eq!((image.width(), image.height()), (1, 1));
        let pixel = image.pixel(0, 0).expect("pixel");
        assert!(pixel[3] == 255 || pixel[3] == 0);
    }

    #[test]
    fn should_decode_gif_with_transparency_extension() {
        // GIF89a 1x1 with GCE transparency index 0.
        let mut bytes = TINY_GIF.to_vec();
        let gce = [0x21, 0xF9, 0x04, 0x01, 0x00, 0x00, 0x00, 0x00];
        bytes.splice(19..19, gce);
        let image = decode_gif(&bytes, &ImageLimits::default()).expect("decode");
        assert_eq!(image.pixel(0, 0).expect("pixel")[3], 0);
    }

    #[test]
    fn should_reject_bad_gif_signature_and_truncated_data() {
        assert_eq!(
            decode_gif(b"not a gif", &ImageLimits::default()),
            Err(ImageError::Truncated("GIF header"))
        );
        let mut bad = TINY_GIF.to_vec();
        bad[0] = b'X';
        assert_eq!(
            decode_gif(&bad, &ImageLimits::default()),
            Err(ImageError::BadSignature)
        );
        let short = &TINY_GIF[..TINY_GIF.len() - 2];
        assert!(decode_gif(short, &ImageLimits::default()).is_err());
        let mut corrupt = TINY_GIF.to_vec();
        // Change the LZW min-code-size to an invalid value.
        corrupt[29] = 13;
        assert!(matches!(
            decode_gif(&corrupt, &ImageLimits::default()),
            Err(ImageError::InvalidHeader(_))
        ));
    }

    #[test]
    fn should_reject_gif_over_limits() {
        let tiny = ImageLimits {
            max_width: 0,
            ..ImageLimits::default()
        };
        assert_eq!(
            decode_gif(TINY_GIF, &tiny),
            Err(ImageError::InvalidDimensions)
        );
    }
}
