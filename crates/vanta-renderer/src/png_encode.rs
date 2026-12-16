//! Minimal first-party PNG encoder for RGBA8 canvases.
//!
//! Encoded output is a valid non-interlaced 8-bit RGBA PNG (color type 6,
//! filter type 0) using stored DEFLATE blocks. The output is intentionally
//! simple and dependency-free; file size is larger than a compressed encoder
//! but deterministic and easy to verify with the in-house decoder.

use std::fmt;

/// Error returned when RGBA8 pixels cannot be encoded as a PNG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PngEncodeError {
    /// Width or height is zero.
    InvalidDimensions,
    /// Pixel buffer length does not equal `width * height * 4`.
    PixelDataMismatch,
    /// Width or height exceeds the 31-bit PNG limit.
    DimensionTooLarge,
    /// Encoded size or row buffer size overflowed `usize`.
    SizeOverflow,
}

impl fmt::Display for PngEncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDimensions => write!(f, "PNG dimensions must be non-zero"),
            Self::PixelDataMismatch => write!(f, "pixel buffer length does not match dimensions"),
            Self::DimensionTooLarge => write!(f, "PNG dimensions exceed the format limit"),
            Self::SizeOverflow => write!(f, "PNG encoded size overflowed address space"),
        }
    }
}

impl std::error::Error for PngEncodeError {}

const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
const MAX_DIMENSION: u32 = 0x7FFF_FFFF;
const MAX_STORED_BLOCK: usize = 65_535;

/// Encodes non-premultiplied RGBA8 pixels as a PNG file.
///
/// # Errors
/// Returns an error for invalid dimensions, mismatched pixel length, or size
/// overflow.
pub fn encode_png_rgba8(width: u32, height: u32, pixels: &[u8]) -> Result<Vec<u8>, PngEncodeError> {
    if width == 0 || height == 0 {
        return Err(PngEncodeError::InvalidDimensions);
    }
    if width > MAX_DIMENSION || height > MAX_DIMENSION {
        return Err(PngEncodeError::DimensionTooLarge);
    }
    let expected = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|count| count.checked_mul(4))
        .and_then(|bytes| usize::try_from(bytes).ok())
        .ok_or(PngEncodeError::SizeOverflow)?;
    if pixels.len() != expected {
        return Err(PngEncodeError::PixelDataMismatch);
    }

    // Raw scanlines: one filter byte (0 = None) plus four bytes per pixel.
    let row_bytes =
        usize::try_from(u64::from(width) * 4).map_err(|_| PngEncodeError::SizeOverflow)?;
    let raw_len = row_bytes
        .checked_add(1)
        .and_then(|row| row.checked_mul(usize::try_from(height).ok()?))
        .ok_or(PngEncodeError::SizeOverflow)?;
    let mut raw = Vec::with_capacity(raw_len);
    for row in pixels.chunks_exact(row_bytes) {
        raw.push(0u8);
        raw.extend_from_slice(row);
    }

    let mut out = Vec::new();
    out.extend_from_slice(&SIGNATURE);

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(6); // color type: RGBA
    ihdr.push(0); // compression method: DEFLATE
    ihdr.push(0); // filter method: adaptive
    ihdr.push(0); // interlace method: none
    write_chunk(&mut out, b"IHDR", &ihdr)?;

    let zlib = zlib_stored(&raw)?;
    write_chunk(&mut out, b"IDAT", &zlib)?;
    write_chunk(&mut out, b"IEND", &[])?;
    Ok(out)
}

fn zlib_stored(data: &[u8]) -> Result<Vec<u8>, PngEncodeError> {
    let block_count = data.len().div_ceil(MAX_STORED_BLOCK);
    let extra = block_count
        .checked_mul(5)
        .ok_or(PngEncodeError::SizeOverflow)?;
    let capacity = data
        .len()
        .checked_add(extra)
        .and_then(|len| len.checked_add(6))
        .ok_or(PngEncodeError::SizeOverflow)?;
    let mut out = Vec::with_capacity(capacity);
    out.push(0x78); // CMF: DEFLATE, 32 KiB window
    out.push(0x01); // FLG: no dictionary, fastest compression, valid check
    if data.is_empty() {
        // A single empty stored final block.
        out.push(0x01);
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&u16::MAX.to_le_bytes());
    } else {
        for (index, chunk) in data.chunks(MAX_STORED_BLOCK).enumerate() {
            let last = (index + 1) * MAX_STORED_BLOCK >= data.len();
            out.push(if last { 0x01 } else { 0x00 });
            let len = u16::try_from(chunk.len()).map_err(|_| PngEncodeError::SizeOverflow)?;
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&(!len).to_le_bytes());
            out.extend_from_slice(chunk);
        }
    }
    out.extend_from_slice(&adler32(data).to_be_bytes());
    Ok(out)
}

fn write_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) -> Result<(), PngEncodeError> {
    let length = u32::try_from(data.len()).map_err(|_| PngEncodeError::SizeOverflow)?;
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc_input = Vec::with_capacity(kind.len() + data.len());
    crc_input.extend_from_slice(kind);
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
    Ok(())
}

fn adler32(data: &[u8]) -> u32 {
    const MOD_ADLER: u32 = 65_521;
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in data {
        a = (a + u32::from(byte)) % MOD_ADLER;
        b = (b + a) % MOD_ADLER;
    }
    (b << 16) | a
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::ImageLimits;
    use crate::png::decode_png;

    #[test]
    fn should_round_trip_rgba_png_through_decoder() {
        let width = 3u32;
        let height = 2u32;
        let pixels = vec![
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 128, 10, 20, 30, 255, 200, 100, 50, 0, 1, 2,
            3, 4,
        ];
        let encoded = encode_png_rgba8(width, height, &pixels).expect("encode");
        assert_eq!(&encoded[..8], &SIGNATURE);
        let decoded = decode_png(&encoded, &ImageLimits::default()).expect("decode");
        assert_eq!(decoded.width(), width);
        assert_eq!(decoded.height(), height);
        assert_eq!(decoded.pixels(), pixels.as_slice());
    }

    #[test]
    fn should_encode_png_larger_than_one_stored_block() {
        // 200x200 RGBA raw scanlines exceed the 65,535-byte stored block limit.
        let width = 200u32;
        let height = 200u32;
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        for (index, chunk) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let value = u8::try_from(index % 251).unwrap_or(0);
            chunk.copy_from_slice(&[value, value.wrapping_add(1), 255 - value, 255]);
        }
        let encoded = encode_png_rgba8(width, height, &pixels).expect("encode");
        let decoded = decode_png(&encoded, &ImageLimits::default()).expect("decode");
        assert_eq!(decoded.width(), width);
        assert_eq!(decoded.height(), height);
        assert_eq!(decoded.pixels(), pixels.as_slice());
    }

    #[test]
    fn should_reject_invalid_dimensions_and_lengths() {
        assert_eq!(
            encode_png_rgba8(0, 1, &[]),
            Err(PngEncodeError::InvalidDimensions)
        );
        assert_eq!(
            encode_png_rgba8(1, 1, &[0, 0, 0]),
            Err(PngEncodeError::PixelDataMismatch)
        );
    }
}
