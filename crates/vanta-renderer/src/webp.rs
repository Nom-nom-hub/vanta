//! WebP container validation and honest typed rejection.
//!
//! The RIFF/WEBP container, chunk bounds, padding, VP8X canvas metadata, and
//! VP8/VP8L header dimensions are validated against [`ImageLimits`]. Actual
//! VP8/VP8L pixel decoding is **not implemented** in Phase 10; valid images
//! return [`ImageError::Unsupported`] so callers draw a placeholder instead of
//! pretending that bytes were decoded.

use crate::image::{Image, ImageError, ImageLimits};

fn le_u24(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset + 3)?;
    Some(u32::from(slice[0]) | (u32::from(slice[1]) << 8) | (u32::from(slice[2]) << 16))
}

fn le_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset + 4)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn check_dimensions(width: u32, height: u32, limits: &ImageLimits) -> Result<(), ImageError> {
    if width == 0 || height == 0 {
        return Err(ImageError::InvalidDimensions);
    }
    if width > limits.max_width || height > limits.max_height {
        return Err(ImageError::InvalidDimensions);
    }
    if u64::from(width) * u64::from(height) > limits.max_pixels {
        return Err(ImageError::PixelLimitExceeded);
    }
    Ok(())
}

fn validate_vp8l(data: &[u8], limits: &ImageLimits) -> Result<(u32, u32), ImageError> {
    if data.len() < 5 {
        return Err(ImageError::Truncated("WebP VP8L header"));
    }
    if data[0] != 0x2f {
        return Err(ImageError::InvalidHeader("WebP VP8L signature"));
    }
    let bits = le_u32(data, 1).ok_or(ImageError::Truncated("WebP VP8L dimensions"))?;
    let width = (bits & 0x3fff) + 1;
    let height = ((bits >> 14) & 0x3fff) + 1;
    if (bits >> 28) & 1 != 0 {
        // Alpha hint is accepted; no other bits may be set.
    }
    if (bits >> 29) != 0 {
        return Err(ImageError::InvalidHeader("WebP VP8L reserved bits"));
    }
    check_dimensions(width, height, limits)?;
    Ok((width, height))
}

fn validate_vp8(data: &[u8], limits: &ImageLimits) -> Result<(u32, u32), ImageError> {
    if data.len() < 10 {
        return Err(ImageError::Truncated("WebP VP8 header"));
    }
    let tag = u32::from(data[0]) | (u32::from(data[1]) << 8) | (u32::from(data[2]) << 16);
    let key_frame = (tag & 1) == 0;
    let version = (tag >> 1) & 7;
    if !key_frame || version > 3 || (tag >> 4) & 1 == 0 {
        return Err(ImageError::InvalidHeader("WebP VP8 key frame"));
    }
    if data[3..6] != [0x9d, 0x01, 0x2a] {
        return Err(ImageError::InvalidHeader("WebP VP8 start code"));
    }
    let width = (u32::from(data[6]) | (u32::from(data[7]) << 8)) & 0x3fff;
    let height = (u32::from(data[8]) | (u32::from(data[9]) << 8)) & 0x3fff;
    check_dimensions(width, height, limits)?;
    Ok((width, height))
}

fn validate_vp8x(data: &[u8], limits: &ImageLimits) -> Result<(u32, u32), ImageError> {
    if data.len() != 10 {
        return Err(ImageError::InvalidHeader("WebP VP8X size"));
    }
    let width = le_u24(data, 4).ok_or(ImageError::Truncated("WebP VP8X width"))? + 1;
    let height = le_u24(data, 7).ok_or(ImageError::Truncated("WebP VP8X height"))? + 1;
    check_dimensions(width, height, limits)?;
    Ok((width, height))
}

/// Validates the WebP container and returns the logical canvas dimensions.
///
/// # Errors
/// Returns a typed `ImageError` for malformed/truncated containers, missing
/// image chunks, or configured size/pixel limits.
pub fn webp_dimensions(bytes: &[u8], limits: &ImageLimits) -> Result<(u32, u32), ImageError> {
    if bytes.len() > limits.max_encoded_bytes {
        return Err(ImageError::InputTooLarge);
    }
    if bytes.len() < 12 {
        return Err(ImageError::Truncated("WebP header"));
    }
    if &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
        return Err(ImageError::BadSignature);
    }
    let riff_size = le_u32(bytes, 4).ok_or(ImageError::Truncated("WebP RIFF size"))? as usize;
    if riff_size < 4 {
        return Err(ImageError::InvalidHeader("WebP RIFF size"));
    }
    let end = riff_size
        .checked_add(8)
        .ok_or(ImageError::InvalidHeader("WebP RIFF size overflow"))?;
    if end > bytes.len() {
        return Err(ImageError::Truncated("WebP RIFF payload"));
    }
    let mut offset = 12usize;
    let mut canvas: Option<(u32, u32)> = None;
    let mut first_image: Option<(u32, u32)> = None;
    let mut saw_chunk = false;
    while offset < end {
        if end - offset < 8 {
            return Err(ImageError::Truncated("WebP chunk header"));
        }
        let fourcc = &bytes[offset..offset + 4];
        let chunk_size =
            le_u32(bytes, offset + 4).ok_or(ImageError::Truncated("WebP chunk size"))? as usize;
        let data_start = offset + 8;
        let data_end = data_start
            .checked_add(chunk_size)
            .ok_or(ImageError::InvalidHeader("WebP chunk size overflow"))?;
        if data_end > end {
            return Err(ImageError::Truncated("WebP chunk payload"));
        }
        let data = &bytes[data_start..data_end];
        saw_chunk = true;
        let dims = match fourcc {
            b"VP8X" => Some(validate_vp8x(data, limits)?),
            b"VP8L" => Some(validate_vp8l(data, limits)?),
            b"VP8 " => Some(validate_vp8(data, limits)?),
            b"ANIM" | b"ANMF" => {
                if fourcc == b"ANIM" && data.len() < 6 {
                    return Err(ImageError::Truncated("WebP ANIM chunk"));
                }
                if fourcc == b"ANMF" && data.len() < 16 {
                    return Err(ImageError::Truncated("WebP ANMF chunk"));
                }
                None
            }
            _ => None,
        };
        if let Some(dims) = dims {
            if fourcc == b"VP8X" {
                canvas = Some(dims);
            } else if first_image.is_none() {
                first_image = Some(dims);
            }
        }
        offset = data_end + (chunk_size & 1);
    }
    if !saw_chunk {
        return Err(ImageError::InvalidHeader("WebP has no chunks"));
    }
    let dims = match (canvas, first_image) {
        (Some((cw, ch)), Some((iw, ih))) if iw > cw || ih > ch => {
            return Err(ImageError::InvalidHeader("WebP frame exceeds canvas"));
        }
        (Some(dims), _) => dims,
        (None, Some(dims)) => dims,
        (None, None) => return Err(ImageError::InvalidHeader("WebP missing image chunk")),
    };
    if first_image.is_none() {
        return Err(ImageError::InvalidHeader("WebP missing image chunk"));
    }
    check_dimensions(dims.0, dims.1, limits)?;
    Ok(dims)
}

/// Decodes WebP bytes into an RGBA8 image.
///
/// # Errors
/// Always returns a typed `ImageError` for valid WebP input because VP8/VP8L
/// pixel decoding is not implemented. Malformed containers and limit failures
/// report the same specific errors as [`webp_dimensions`].
pub fn decode_webp(bytes: &[u8], limits: &ImageLimits) -> Result<Image, ImageError> {
    let _ = webp_dimensions(bytes, limits)?;
    Err(ImageError::Unsupported(
        "WebP decoding is not implemented (container validated)",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn riff(chunks: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut body = Vec::new();
        for (kind, data) in chunks {
            body.extend_from_slice(*kind);
            body.extend_from_slice(&(data.len() as u32).to_le_bytes());
            body.extend_from_slice(data);
            if data.len() % 2 == 1 {
                body.push(0);
            }
        }
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&((body.len() + 4) as u32).to_le_bytes());
        out.extend_from_slice(b"WEBP");
        out.extend_from_slice(&body);
        out
    }

    #[test]
    fn should_validate_vp8l_header_and_report_unsupported() {
        let mut vp8l = vec![0x2f, 0, 0, 0, 0];
        let bits = (9u32 - 1) | ((4u32 - 1) << 14);
        vp8l[1..5].copy_from_slice(&bits.to_le_bytes());
        let bytes = riff(&[(b"VP8L", &vp8l)]);
        assert_eq!(
            webp_dimensions(&bytes, &ImageLimits::default()).unwrap(),
            (9, 4)
        );
        assert!(matches!(
            decode_webp(&bytes, &ImageLimits::default()),
            Err(ImageError::Unsupported(_))
        ));
    }

    #[test]
    fn should_validate_vp8x_canvas_and_vp8_frame() {
        let mut vp8x = vec![0u8; 10];
        let w = 16u32 - 1;
        let h = 8u32 - 1;
        vp8x[4] = w as u8;
        vp8x[5] = (w >> 8) as u8;
        vp8x[6] = (w >> 16) as u8;
        vp8x[7] = h as u8;
        vp8x[8] = (h >> 8) as u8;
        vp8x[9] = (h >> 16) as u8;
        // Key frame, version 0, show=1, partition size 0, start code 9d 01 2a,
        // width/height 16x8.
        let vp8 = [0x10, 0x00, 0x00, 0x9d, 0x01, 0x2a, 16, 0, 8, 0];
        let bytes = riff(&[(b"VP8X", &vp8x), (b"VP8 ", &vp8)]);
        assert_eq!(
            webp_dimensions(&bytes, &ImageLimits::default()).unwrap(),
            (16, 8)
        );
    }

    #[test]
    fn should_reject_bad_container_bounds() {
        assert!(matches!(
            decode_webp(b"RIFF", &ImageLimits::default()),
            Err(ImageError::Truncated(_))
        ));
        assert!(matches!(
            decode_webp(b"RIFF\x04\x00\x00\x00WEBP", &ImageLimits::default()),
            Err(ImageError::InvalidHeader(_))
        ));
        let mut bytes = riff(&[(b"VP8L", &[0x2f, 0, 0, 0, 0])]);
        bytes[4] = 250;
        assert!(matches!(
            decode_webp(&bytes, &ImageLimits::default()),
            Err(ImageError::Truncated(_))
        ));
    }

    #[test]
    fn should_reject_oversized_webp_dimensions_and_input() {
        let mut vp8l = vec![0x2f, 0, 0, 0, 0];
        let bits = 5000u32 | (5000u32 << 14);
        vp8l[1..5].copy_from_slice(&bits.to_le_bytes());
        let bytes = riff(&[(b"VP8L", &vp8l)]);
        assert!(decode_webp(&bytes, &ImageLimits::default()).is_err());
        let limits = ImageLimits {
            max_encoded_bytes: 4,
            ..ImageLimits::default()
        };
        assert!(matches!(
            decode_webp(&bytes, &limits),
            Err(ImageError::InputTooLarge)
        ));
    }
}
