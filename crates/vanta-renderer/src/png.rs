//! Minimal in-house PNG decoder for untrusted input.
//!
//! Supported: 8-bit grayscale (0), 8-bit RGB (2), indexed 1/2/4/8-bit (3),
//! 8-bit grayscale+alpha (4), 8-bit RGBA (6), non-interlaced, filter methods
//! 0-4, tRNS for indexed/grayscale/RGB. 16-bit depths, interlacing, and other
//! color/bit-depth combinations return `ImageError::Unsupported` instead of
//! wrong pixels. Every chunk CRC and the zlib Adler-32 checksum are verified;
//! dimensions and total pixels are limited before allocation.

use crate::image::{Image, ImageError, ImageLimits};
use crate::inflate::zlib_decompress;

const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, ImageError> {
    let slice = bytes
        .get(offset..offset + 4)
        .ok_or(ImageError::Truncated("u32 field"))?;
    Ok(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

struct Header {
    width: u32,
    height: u32,
    bit_depth: u8,
    color_type: u8,
    interlaced: bool,
}

fn parse_ihdr(data: &[u8], limits: &ImageLimits) -> Result<Header, ImageError> {
    if data.len() != 13 {
        return Err(ImageError::InvalidHeader("IHDR length must be 13"));
    }
    let width = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
    let height = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);
    let bit_depth = data[8];
    let color_type = data[9];
    let compression = data[10];
    let filter = data[11];
    let interlace = data[12];
    if width == 0 || height == 0 {
        return Err(ImageError::InvalidDimensions);
    }
    if width > limits.max_width || height > limits.max_height {
        return Err(ImageError::InvalidDimensions);
    }
    if u64::from(width) * u64::from(height) > limits.max_pixels {
        return Err(ImageError::PixelLimitExceeded);
    }
    if compression != 0 {
        return Err(ImageError::Unsupported("compression method"));
    }
    if filter != 0 {
        return Err(ImageError::Unsupported("filter method"));
    }
    if interlace > 1 {
        return Err(ImageError::InvalidHeader("interlace method"));
    }
    let supported = match color_type {
        0 => bit_depth == 8,
        2 => bit_depth == 8,
        3 => matches!(bit_depth, 1 | 2 | 4 | 8),
        4 => bit_depth == 8,
        6 => bit_depth == 8,
        _ => return Err(ImageError::InvalidHeader("color type")),
    };
    if !supported {
        return Err(ImageError::Unsupported("bit depth or color type"));
    }
    if interlace == 1 {
        return Err(ImageError::Unsupported("Adam7 interlacing"));
    }
    Ok(Header {
        width,
        height,
        bit_depth,
        color_type,
        interlaced: interlace == 1,
    })
}

fn channels(color_type: u8) -> Result<usize, ImageError> {
    match color_type {
        0 => Ok(1),
        2 => Ok(3),
        3 => Ok(1),
        4 => Ok(2),
        6 => Ok(4),
        _ => Err(ImageError::InvalidHeader("color type")),
    }
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let a = i32::from(a);
    let b = i32::from(b);
    let c = i32::from(c);
    let p = a + b - c;
    let pa = (p - a).abs();
    let pb = (p - b).abs();
    let pc = (p - c).abs();
    if pa <= pb && pa <= pc {
        a as u8
    } else if pb <= pc {
        b as u8
    } else {
        c as u8
    }
}

fn unfilter(
    raw: &[u8],
    height: usize,
    row_bytes: usize,
    bpp: usize,
) -> Result<Vec<u8>, ImageError> {
    let mut output = vec![0u8; height * row_bytes];
    for row in 0..height {
        let source_row = raw
            .get(row * (row_bytes + 1)..(row + 1) * (row_bytes + 1))
            .ok_or(ImageError::SizeMismatch)?;
        let filter = source_row[0];
        let in_row = &source_row[1..];
        let out_start = row * row_bytes;
        for index in 0..row_bytes {
            let left = if index >= bpp {
                output[out_start + index - bpp]
            } else {
                0
            };
            let up = if row > 0 {
                output[out_start - row_bytes + index]
            } else {
                0
            };
            let up_left = if row > 0 && index >= bpp {
                output[out_start - row_bytes + index - bpp]
            } else {
                0
            };
            let value = match filter {
                0 => in_row[index],
                1 => in_row[index].wrapping_add(left),
                2 => in_row[index].wrapping_add(up),
                3 => in_row[index].wrapping_add(((u16::from(left) + u16::from(up)) / 2) as u8),
                4 => in_row[index].wrapping_add(paeth(left, up, up_left)),
                _ => return Err(ImageError::InvalidFilter),
            };
            output[out_start + index] = value;
        }
    }
    Ok(output)
}

/// Decodes one PNG image under `limits`.
pub fn decode_png(bytes: &[u8], limits: &ImageLimits) -> Result<Image, ImageError> {
    if bytes.len() > limits.max_encoded_bytes {
        return Err(ImageError::InputTooLarge);
    }
    if bytes.get(..8) != Some(&SIGNATURE) {
        return Err(ImageError::BadSignature);
    }
    let mut offset = 8usize;
    let mut header: Option<Header> = None;
    let mut palette: Option<Vec<[u8; 3]>> = None;
    let mut transparency: Option<Vec<u8>> = None;
    let mut idat: Vec<u8> = Vec::new();
    let mut saw_iend = false;
    let mut seen_idat = false;
    let mut expected_data: Option<usize> = None;

    while offset < bytes.len() {
        let length = read_u32(bytes, offset)? as usize;
        let kind_slice = bytes
            .get(offset + 4..offset + 8)
            .ok_or(ImageError::Truncated("chunk type"))?;
        let kind: [u8; 4] = [kind_slice[0], kind_slice[1], kind_slice[2], kind_slice[3]];
        let data_start = offset + 8;
        let crc_start = data_start
            .checked_add(length)
            .ok_or(ImageError::ChunkError("chunk length overflow"))?;
        let data = bytes
            .get(data_start..crc_start)
            .ok_or(ImageError::Truncated("chunk data"))?;
        let stored_crc = read_u32(bytes, crc_start)?;
        let computed_crc = crc32(&bytes[offset + 4..crc_start]);
        if stored_crc != computed_crc {
            return Err(ImageError::ChunkError("CRC mismatch"));
        }
        offset = crc_start + 4;
        match &kind {
            b"IHDR" => {
                if header.is_some() {
                    return Err(ImageError::ChunkError("duplicate IHDR"));
                }
                let parsed = parse_ihdr(data, limits)?;
                let row_bytes = (u64::from(parsed.width)
                    * channels(parsed.color_type)? as u64
                    * u64::from(parsed.bit_depth))
                .div_ceil(8);
                let total = (row_bytes + 1)
                    .checked_mul(u64::from(parsed.height))
                    .ok_or(ImageError::PixelLimitExceeded)?;
                expected_data =
                    Some(usize::try_from(total).map_err(|_| ImageError::PixelLimitExceeded)?);
                header = Some(parsed);
            }
            b"PLTE" => {
                if data.is_empty() || data.len() % 3 != 0 || data.len() / 3 > 256 {
                    return Err(ImageError::InvalidPalette);
                }
                let mut entries = Vec::with_capacity(data.len() / 3);
                for chunk in data.as_chunks::<3>().0 {
                    entries.push([chunk[0], chunk[1], chunk[2]]);
                }
                palette = Some(entries);
            }
            b"IDAT" => {
                if header.is_none() {
                    return Err(ImageError::ChunkError("IDAT before IHDR"));
                }
                seen_idat = true;
                if idat.len() + data.len() > limits.max_encoded_bytes {
                    return Err(ImageError::InputTooLarge);
                }
                idat.extend_from_slice(data);
            }
            b"IEND" => {
                if !data.is_empty() {
                    return Err(ImageError::ChunkError("non-empty IEND"));
                }
                saw_iend = true;
                break;
            }
            b"tRNS" => match header.as_ref().map(|value| value.color_type) {
                Some(3) => transparency = Some(data.to_vec()),
                Some(0) => {
                    if data.len() != 2 {
                        return Err(ImageError::ChunkError("invalid tRNS"));
                    }
                    transparency = Some(data.to_vec());
                }
                Some(2) => {
                    if data.len() != 6 {
                        return Err(ImageError::ChunkError("invalid tRNS"));
                    }
                    transparency = Some(data.to_vec());
                }
                _ => {
                    return Err(ImageError::ChunkError("unexpected tRNS"));
                }
            },
            _ => {
                // Unknown critical chunks (uppercase first letter) must be
                // rejected; ancillary chunks are skipped.
                if kind[0].is_ascii_uppercase() {
                    return Err(ImageError::UnknownCriticalChunk(kind));
                }
            }
        }
    }

    let header = header.ok_or(ImageError::InvalidHeader("missing IHDR"))?;
    if header.interlaced {
        return Err(ImageError::Unsupported("Adam7 interlacing"));
    }
    if !seen_idat {
        return Err(ImageError::InvalidHeader("missing IDAT"));
    }
    if !saw_iend {
        return Err(ImageError::Truncated("IEND"));
    }
    if offset != bytes.len() {
        return Err(ImageError::ChunkError("trailing bytes after IEND"));
    }
    let expected = expected_data.ok_or(ImageError::InvalidHeader("missing IHDR"))?;
    let raw = zlib_decompress(&idat, expected).map_err(ImageError::Inflate)?;
    if raw.len() != expected {
        return Err(ImageError::SizeMismatch);
    }
    let channel_count = channels(header.color_type)?;
    let width = header.width as usize;
    let height = header.height as usize;
    let row_bytes = (width * channel_count * usize::from(header.bit_depth)).div_ceil(8);
    let bpp = (channel_count * usize::from(header.bit_depth)).div_ceil(8);
    let pixels_unfiltered = unfilter(&raw, height, row_bytes, bpp.max(1))?;
    let pixel_count = width * height;
    let mut rgba = vec![0u8; pixel_count * 4];

    match header.color_type {
        0 => {
            let transparent = transparency.and_then(|data| {
                if data.len() == 2 {
                    Some(u16::from_be_bytes([data[0], data[1]]))
                } else {
                    None
                }
            });
            for (index, &gray) in pixels_unfiltered.iter().take(pixel_count).enumerate() {
                let alpha = if transparent == Some(u16::from(gray)) {
                    0
                } else {
                    255
                };
                let out = index * 4;
                rgba[out] = gray;
                rgba[out + 1] = gray;
                rgba[out + 2] = gray;
                rgba[out + 3] = alpha;
            }
        }
        2 => {
            let transparent = transparency.and_then(|data| {
                if data.len() == 6 {
                    Some([
                        u16::from_be_bytes([data[0], data[1]]),
                        u16::from_be_bytes([data[2], data[3]]),
                        u16::from_be_bytes([data[4], data[5]]),
                    ])
                } else {
                    None
                }
            });
            for index in 0..pixel_count {
                let src = index * 3;
                let out = index * 4;
                let r = pixels_unfiltered[src];
                let g = pixels_unfiltered[src + 1];
                let b = pixels_unfiltered[src + 2];
                let alpha = if transparent == Some([u16::from(r), u16::from(g), u16::from(b)]) {
                    0
                } else {
                    255
                };
                rgba[out] = r;
                rgba[out + 1] = g;
                rgba[out + 2] = b;
                rgba[out + 3] = alpha;
            }
        }
        3 => {
            let palette = palette.as_ref().ok_or(ImageError::InvalidPalette)?;
            let alpha_table = transparency.as_deref();
            let depth = usize::from(header.bit_depth);
            let per_byte = 8 / depth;
            let mask = (1u8 << depth) - 1;
            for y in 0..height {
                for x in 0..width {
                    let byte = pixels_unfiltered[y * row_bytes + x / per_byte];
                    let shift = 8 - depth * (x % per_byte + 1);
                    let palette_index = usize::from((byte >> shift) & mask);
                    let entry = palette
                        .get(palette_index)
                        .ok_or(ImageError::InvalidPalette)?;
                    let out = (y * width + x) * 4;
                    rgba[out] = entry[0];
                    rgba[out + 1] = entry[1];
                    rgba[out + 2] = entry[2];
                    rgba[out + 3] = alpha_table
                        .and_then(|table| table.get(palette_index))
                        .copied()
                        .unwrap_or(255);
                }
            }
        }
        4 => {
            for index in 0..pixel_count {
                let src = index * 2;
                let out = index * 4;
                let gray = pixels_unfiltered[src];
                rgba[out] = gray;
                rgba[out + 1] = gray;
                rgba[out + 2] = gray;
                rgba[out + 3] = pixels_unfiltered[src + 1];
            }
        }
        6 => {
            rgba.copy_from_slice(&pixels_unfiltered[..pixel_count * 4]);
        }
        _ => return Err(ImageError::InvalidHeader("color type")),
    }

    Image::from_rgba8(header.width, header.height, rgba)
}
