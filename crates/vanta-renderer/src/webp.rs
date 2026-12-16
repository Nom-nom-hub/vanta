//! First-party WebP container parsing, lossy VP8 decoding, and lossless VP8L
//! decoding.
//!
//! RIFF/WEBP chunk bounds, padding, VP8X canvas metadata, and VP8/VP8L header
//! dimensions are validated against [`ImageLimits`]. Lossy VP8 key frames
//! (including extended VP8X files with uncompressed or VP8L-compressed ALPH
//! alpha planes) are decoded in-house with fancy 9/3/3/1 chroma upsampling.
//! Lossless VP8L images decode transforms, LZ77, colour cache, canonical Huffman
//! codes, and meta-Huffman groups in-house.

mod tables;
mod vp8;
mod vp8l;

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

struct ParsedWebp<'a> {
    dimensions: (u32, u32),
    vp8: Option<&'a [u8]>,
    vp8l: Option<&'a [u8]>,
    alph: Option<&'a [u8]>,
    alpha_flag: bool,
}

fn parse_container<'a>(
    bytes: &'a [u8],
    limits: &ImageLimits,
) -> Result<ParsedWebp<'a>, ImageError> {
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
    let mut vp8 = None;
    let mut vp8l = None;
    let mut alph = None;
    let mut alpha_flag = false;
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
            b"VP8X" => {
                if data.len() != 10 {
                    return Err(ImageError::InvalidHeader("WebP VP8X size"));
                }
                alpha_flag = data[0] & 0x10 != 0;
                Some(validate_vp8x(data, limits)?)
            }
            b"VP8L" => Some(validate_vp8l(data, limits)?),
            b"VP8 " => Some(validate_vp8(data, limits)?),
            b"ALPH" => {
                alph = Some(data);
                None
            }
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
        if fourcc == b"VP8 " {
            vp8 = Some(data);
        } else if fourcc == b"VP8L" {
            vp8l = Some(data);
        }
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
    Ok(ParsedWebp {
        dimensions: dims,
        vp8,
        vp8l,
        alph,
        alpha_flag,
    })
}

/// Validates the WebP container and returns the logical canvas dimensions.
///
/// # Errors
/// Returns a typed `ImageError` for malformed/truncated containers, missing
/// image chunks, or configured size/pixel limits.
pub fn webp_dimensions(bytes: &[u8], limits: &ImageLimits) -> Result<(u32, u32), ImageError> {
    parse_container(bytes, limits).map(|parsed| parsed.dimensions)
}

fn decode_alpha(
    data: &[u8],
    width: usize,
    height: usize,
    limits: &ImageLimits,
) -> Result<Vec<u8>, ImageError> {
    let header = *data
        .first()
        .ok_or(ImageError::Truncated("WebP ALPH header"))?;
    let method = header & 0x03;
    let filter = (header >> 2) & 0x03;
    let preprocessing = (header >> 4) & 0x03;
    let reserved = (header >> 6) & 0x03;
    if method > 1 || filter > 3 || preprocessing > 1 || reserved != 0 {
        return Err(ImageError::InvalidHeader("WebP ALPH header"));
    }
    if preprocessing == 1 {
        return Err(ImageError::Unsupported(
            "WebP alpha preprocessing is not implemented",
        ));
    }
    let payload = &data[1..];
    let expected = width
        .checked_mul(height)
        .ok_or(ImageError::InvalidDimensions)?;
    let width_u32 = u32::try_from(width).map_err(|_| ImageError::InvalidDimensions)?;
    let height_u32 = u32::try_from(height).map_err(|_| ImageError::InvalidDimensions)?;
    let deltas = if method == 1 {
        let argb = vp8l::decode_stream(payload, width_u32, height_u32, true, limits)?;
        if argb.len() != expected {
            return Err(ImageError::InvalidHeader("WebP ALPH VP8L size"));
        }
        argb.into_iter()
            .map(|pixel| ((pixel >> 8) & 0xff) as u8)
            .collect()
    } else {
        if payload.len() < expected {
            return Err(ImageError::Truncated("WebP ALPH data"));
        }
        payload[..expected].to_vec()
    };
    let mut out = vec![0u8; expected];
    for y in 0..height {
        for x in 0..width {
            let index = y * width + x;
            let predictor = match filter {
                0 => 0u8,
                1 => {
                    if x == 0 {
                        if y == 0 { 0 } else { out[(y - 1) * width] }
                    } else {
                        out[index - 1]
                    }
                }
                2 => {
                    if y == 0 {
                        if x == 0 { 0 } else { out[index - 1] }
                    } else {
                        out[(y - 1) * width + x]
                    }
                }
                _ => {
                    if y == 0 {
                        if x == 0 { 0 } else { out[index - 1] }
                    } else if x == 0 {
                        out[(y - 1) * width]
                    } else {
                        (i32::from(out[(y - 1) * width + x]) + i32::from(out[index - 1])
                            - i32::from(out[(y - 1) * width + x - 1]))
                        .clamp(0, 255) as u8
                    }
                }
            };
            out[index] = deltas[index].wrapping_add(predictor);
        }
    }
    Ok(out)
}

fn interpolate_horizontal(row: &[u8], x: usize, width: usize, uv_stride: usize) -> u8 {
    let last = uv_stride.saturating_sub(1);
    let sample = |index: usize| row[index.min(last)];
    if x == 0 {
        return sample(0);
    }
    if width.is_multiple_of(2) && x + 1 == width {
        return sample(uv_stride - 1);
    }
    let k = x.div_ceil(2);
    let left = sample(k - 1);
    let right = sample(k);
    if x % 2 == 1 {
        ((3 * u16::from(left) + u16::from(right) + 2) >> 2) as u8
    } else {
        ((u16::from(left) + 3 * u16::from(right) + 2) >> 2) as u8
    }
}

fn interpolate_pair(
    top: &[u8],
    bottom: &[u8],
    x: usize,
    width: usize,
    top_weighted: bool,
    uv_stride: usize,
) -> u8 {
    let last = uv_stride.saturating_sub(1);
    let top_at = |index: usize| u32::from(top[index.min(last)]);
    let bottom_at = |index: usize| u32::from(bottom[index.min(last)]);
    if x == 0 {
        let t = top_at(0);
        let b = bottom_at(0);
        return if top_weighted {
            ((3 * t + b + 2) >> 2) as u8
        } else {
            ((3 * b + t + 2) >> 2) as u8
        };
    }
    if width.is_multiple_of(2) && x + 1 == width {
        let t = top_at(uv_stride - 1);
        let b = bottom_at(uv_stride - 1);
        return if top_weighted {
            ((3 * t + b + 2) >> 2) as u8
        } else {
            ((3 * b + t + 2) >> 2) as u8
        };
    }
    let k = x.div_ceil(2);
    let tl = top_at(k - 1);
    let t = top_at(k);
    let l = bottom_at(k - 1);
    let uv = bottom_at(k);
    let avg = tl + t + l + uv + 8;
    let diag_12 = (avg + 2 * (t + l)) >> 3;
    let diag_03 = (avg + 2 * (tl + uv)) >> 3;
    let out = match (x % 2 == 1, top_weighted) {
        (true, true) => (diag_12 + tl) >> 1,
        (false, true) => (diag_03 + t) >> 1,
        (true, false) => (diag_03 + l) >> 1,
        (false, false) => (diag_12 + uv) >> 1,
    };
    out.min(255) as u8
}

fn clip_yuv(value: i32) -> u8 {
    (value.clamp(0, 16383) >> 6) as u8
}

fn yuv_to_rgb(y: u8, u: u8, v: u8) -> [u8; 3] {
    let y = i32::from(y);
    let u = i32::from(u);
    let v = i32::from(v);
    let scale = |value: i32, coeff: i32| (value * coeff) >> 8;
    let yy = scale(y, 19077);
    let r = clip_yuv(yy + scale(v, 26149) - 14234);
    let g = clip_yuv(yy - scale(u, 6419) - scale(v, 13320) + 8708);
    let b = clip_yuv(yy + scale(u, 33050) - 17685);
    [r, g, b]
}

/// Decodes WebP bytes into an RGBA8 image.
///
/// # Errors
/// Returns a typed `ImageError` for malformed containers, invalid VP8/VP8L/ALPH
/// bitstreams, unsupported alpha preprocessing, or limit failures.
pub fn decode_webp(bytes: &[u8], limits: &ImageLimits) -> Result<Image, ImageError> {
    let parsed = parse_container(bytes, limits)?;
    let (canvas_w, canvas_h) = parsed.dimensions;
    if let Some(vp8l) = parsed.vp8l {
        let (frame_w, frame_h) = validate_vp8l(vp8l, limits)?;
        if frame_w != canvas_w || frame_h != canvas_h {
            return Err(ImageError::InvalidHeader("WebP frame/canvas size mismatch"));
        }
        let argb = vp8l::decode_stream(&vp8l[5..], frame_w, frame_h, true, limits)?;
        if argb.len() != frame_w as usize * frame_h as usize {
            return Err(ImageError::InvalidHeader("WebP VP8L pixel count mismatch"));
        }
        let mut pixels = Vec::with_capacity(argb.len() * 4);
        for pixel in argb {
            pixels.push(((pixel >> 16) & 0xff) as u8);
            pixels.push(((pixel >> 8) & 0xff) as u8);
            pixels.push((pixel & 0xff) as u8);
            pixels.push(((pixel >> 24) & 0xff) as u8);
        }
        return Image::from_rgba8(frame_w, frame_h, pixels);
    }
    let vp8 = parsed
        .vp8
        .ok_or(ImageError::InvalidHeader("WebP missing VP8 image chunk"))?;
    let frame = vp8::decode_vp8_frame(vp8, limits)?;
    if frame.width != canvas_w || frame.height != canvas_h {
        return Err(ImageError::InvalidHeader("WebP frame/canvas size mismatch"));
    }
    if parsed.alpha_flag && parsed.alph.is_none() {
        return Err(ImageError::InvalidHeader("WebP missing ALPH chunk"));
    }
    let width = frame.width as usize;
    let height = frame.height as usize;
    let alpha = match parsed.alph {
        Some(data) => Some(decode_alpha(data, width, height, limits)?),
        None => None,
    };
    let mut pixels = vec![0u8; width * height * 4];
    let chroma_rows = height.div_ceil(2);
    let width_is_even = width.is_multiple_of(2);
    for y in 0..height {
        // The 2x2 chroma interpolation follows the "fancy" upsampling filter
        // used by standard WebP decoders: a 9/3/3/1 weighted square of chroma
        // samples, with horizontal-only interpolation on the first and last
        // output rows.
        let (chroma_top, chroma_bottom, top_weighted, horizontal_only) = if y == 0 {
            (0usize, 0usize, true, true)
        } else if width_is_even && y + 1 == height {
            let last = chroma_rows - 1;
            (last, last, true, true)
        } else if y % 2 == 1 {
            let r = (y - 1) / 2;
            (r, (r + 1).min(chroma_rows - 1), true, false)
        } else {
            let r = (y - 2) / 2;
            (r, (r + 1).min(chroma_rows - 1), false, false)
        };
        let top_row = chroma_top * frame.uv_stride;
        let bottom_row = chroma_bottom * frame.uv_stride;
        for x in 0..width {
            let (u_sample, v_sample) = if horizontal_only {
                let sample = interpolate_horizontal(
                    &frame.u[top_row..top_row + frame.uv_stride],
                    x,
                    width,
                    frame.uv_stride,
                );
                let sample_v = interpolate_horizontal(
                    &frame.v[top_row..top_row + frame.uv_stride],
                    x,
                    width,
                    frame.uv_stride,
                );
                (sample, sample_v)
            } else {
                let u_sample = interpolate_pair(
                    &frame.u[top_row..top_row + frame.uv_stride],
                    &frame.u[bottom_row..bottom_row + frame.uv_stride],
                    x,
                    width,
                    top_weighted,
                    frame.uv_stride,
                );
                let v_sample = interpolate_pair(
                    &frame.v[top_row..top_row + frame.uv_stride],
                    &frame.v[bottom_row..bottom_row + frame.uv_stride],
                    x,
                    width,
                    top_weighted,
                    frame.uv_stride,
                );
                (u_sample, v_sample)
            };
            let y_sample = frame.y[y * frame.y_stride + x];
            let rgb = yuv_to_rgb(y_sample, u_sample, v_sample);
            let out = (y * width + x) * 4;
            pixels[out] = rgb[0];
            pixels[out + 1] = rgb[1];
            pixels[out + 2] = rgb[2];
            pixels[out + 3] = alpha.as_ref().map_or(255, |plane| plane[y * width + x]);
        }
    }
    Image::from_rgba8(frame.width, frame.height, pixels)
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
    fn should_validate_vp8l_header_and_reject_empty_bitstream() {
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
            Err(ImageError::Truncated(_))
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
    fn from_hex(text: &str) -> Vec<u8> {
        let bytes = text.as_bytes();
        assert_eq!(bytes.len() % 2, 0);
        bytes
            .chunks(2)
            .map(|pair| {
                let digit = |b: u8| -> u8 {
                    match b {
                        b'0'..=b'9' => b - b'0',
                        b'a'..=b'f' => b - b'a' + 10,
                        b'A'..=b'F' => b - b'A' + 10,
                        _ => panic!("invalid hex digit"),
                    }
                };
                (digit(pair[0]) << 4) | digit(pair[1])
            })
            .collect()
    }

    fn image_chunk<'a>(bytes: &'a [u8], wanted: &[u8; 4]) -> &'a [u8] {
        let end = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize + 8;
        let mut offset = 12;
        while offset + 8 <= end {
            let kind = &bytes[offset..offset + 4];
            let size = u32::from_le_bytes([
                bytes[offset + 4],
                bytes[offset + 5],
                bytes[offset + 6],
                bytes[offset + 7],
            ]) as usize;
            let data = &bytes[offset + 8..offset + 8 + size];
            if kind == wanted {
                return data;
            }
            offset += 8 + size + (size & 1);
        }
        panic!("missing chunk");
    }

    // 64x48 lossy VP8 gradient fixture (254 bytes).
    const GRADIENT_WEBP: &str = "52494646f60000005745425056503820ea0000007009009d012a400030003e31128842a221211bfaac00200304b5005d99bb5f1bc5bf0bff273a82f64bba592efc81643ba2c0c7f91caee40ae74bfdb2b49a48d73aa2711755b51e7ac78ba502d5640a0dcdd88a0000feff2d08a15cfd2586c05e32fffbc00eb61900d9e25da383a7fe858dfab8b9d70ebafef2cfca203868f57b96f100deeddce1db66614c2b0701502f2c8dc6e7262f6f34cda191c1189fe1bec9aaea1fa8ae97bb0ad55586d45cccb9994b522a4e6ea616c11d225a848e7a15faa4104b60bdecddf8416a5701126d5cbef2ad24cba5626a983e8d7e551b7be954e09011a4fb53400000";
    // 64x48 lossy VP8 checker fixture with sharp chroma edges (172 bytes).
    const CHECKER_WEBP: &str = "52494646a4000000574542505650382098000000f006009d012a4000300000c01225a00ec0f3ffcd01f807f00fc009ee9813e01f801b003c03f003f57bfaf73866817603f503fa067fd88fd923beba2c14ffb24000fef55c7e2e3e1c40b9b090587aa336d2691bb521f58a9c293923667e1688afa458a733c787caba2f0d0e008546426f5da7826cce52b96ce4a4b6ecb13e2d8b4d27d1bf9c82b71a235d61aa6f7748f28c95051dcf000000";

    #[test]
    fn should_decode_lossy_vp8_gradient_with_reference_pixels() {
        let bytes = from_hex(GRADIENT_WEBP);
        let image = decode_webp(&bytes, &ImageLimits::default()).expect("decode gradient");
        assert_eq!((image.width(), image.height()), (64, 48));
        for (x, y, expected) in [
            (0, 0, [4, 2, 253, 255]),
            (1, 0, [6, 2, 251, 255]),
            (32, 24, [130, 119, 159, 255]),
            (16, 12, [65, 60, 205, 255]),
            (62, 46, [245, 233, 70, 255]),
            (63, 47, [247, 236, 69, 255]),
        ] {
            assert_eq!(image.pixel(x, y), Some(expected), "pixel ({x},{y})");
        }
    }

    #[test]
    fn should_decode_lossy_vp8_checker_with_fancy_chroma_upsampling() {
        let bytes = from_hex(CHECKER_WEBP);
        let image = decode_webp(&bytes, &ImageLimits::default()).expect("decode checker");
        assert_eq!((image.width(), image.height()), (64, 48));
        for (x, y, expected) in [
            (0, 0, [0, 60, 179, 255]),
            (16, 12, [211, 78, 198, 255]),
            (32, 24, [187, 88, 208, 255]),
            (61, 1, [254, 60, 180, 255]),
            (63, 47, [0, 60, 179, 255]),
        ] {
            assert_eq!(image.pixel(x, y), Some(expected), "pixel ({x},{y})");
        }
    }

    fn extended_alpha_fixture(alpha_header: u8, alpha_bytes: &[u8]) -> Vec<u8> {
        let gradient = from_hex(GRADIENT_WEBP);
        let vp8 = image_chunk(&gradient, b"VP8 ");
        let mut vp8x = vec![0u8; 10];
        vp8x[0] = 0x10; // alpha flag
        vp8x[4] = 63;
        vp8x[7] = 47;
        let mut alph = vec![alpha_header];
        alph.extend_from_slice(alpha_bytes);
        riff(&[(b"VP8X", &vp8x), (b"ALPH", &alph), (b"VP8 ", vp8)])
    }

    #[test]
    fn should_decode_extended_vp8x_with_uncompressed_alpha() {
        let mut alpha = Vec::with_capacity(64 * 48);
        for y in 0..48u32 {
            for x in 0..64u32 {
                alpha.push(((x * 4 + y) & 0xff) as u8);
            }
        }
        let bytes = extended_alpha_fixture(0x00, &alpha);
        assert_eq!(
            webp_dimensions(&bytes, &ImageLimits::default()).expect("dims"),
            (64, 48)
        );
        let image = decode_webp(&bytes, &ImageLimits::default()).expect("decode alpha");
        assert_eq!(image.pixel(0, 0), Some([4, 2, 253, 0]));
        assert_eq!(
            image.pixel(10, 20),
            Some([36, 100, 225, ((40 + 20) & 0xff) as u8])
        );
        assert_eq!(
            image.pixel(63, 47),
            Some([247, 236, 69, ((63 * 4 + 47) & 0xff) as u8])
        );
    }

    #[test]
    fn should_reject_malformed_lossless_alpha_and_bad_alpha_header() {
        let mut alpha = vec![0u8; 64 * 48];
        alpha[0] = 7;
        let malformed_stream = extended_alpha_fixture(0x01, &alpha);
        assert!(matches!(
            decode_webp(&malformed_stream, &ImageLimits::default()),
            Err(ImageError::InvalidHeader(_))
        ));
        let malformed_header = extended_alpha_fixture(0xff, &alpha);
        assert!(matches!(
            decode_webp(&malformed_header, &ImageLimits::default()),
            Err(ImageError::InvalidHeader(_))
        ));
        let fixture = from_hex(LOSSY_VP8L_ALPHA_WEBP);
        let vp8x = image_chunk(&fixture, b"VP8X");
        let alph = image_chunk(&fixture, b"ALPH");
        let vp8 = image_chunk(&fixture, b"VP8 ");
        let truncated = riff(&[(b"VP8X", vp8x), (b"ALPH", &alph[..8]), (b"VP8 ", vp8)]);
        assert!(decode_webp(&truncated, &ImageLimits::default()).is_err());
    }

    #[test]
    fn should_reject_truncated_and_malformed_lossy_vp8_streams() {
        let gradient = from_hex(GRADIENT_WEBP);
        for length in [0usize, 4, 11, 20, 40, 100, gradient.len() - 1] {
            assert!(
                matches!(
                    decode_webp(&gradient[..length], &ImageLimits::default()),
                    Err(ImageError::Truncated(_))
                ),
                "truncation at {length} must fail"
            );
        }
        let mut bad_signature = gradient.clone();
        bad_signature[23] = 0;
        assert!(matches!(
            decode_webp(&bad_signature, &ImageLimits::default()),
            Err(ImageError::InvalidHeader(_))
        ));
        let mut bad_chunk = gradient.clone();
        bad_chunk[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(decode_webp(&bad_chunk, &ImageLimits::default()).is_err());
        // Valid key-frame container header with an empty first partition.
        let empty_vp8 = riff(&[(b"VP8 ", &[0x10, 0x00, 0x00, 0x9d, 0x01, 0x2a, 16, 0, 8, 0])]);
        assert!(matches!(
            decode_webp(&empty_vp8, &ImageLimits::default()),
            Err(ImageError::Truncated(_))
        ));
    }

    // 8x6 lossless RGB fixture produced by an independent WebP lossless
    // encoder (Pillow/libwebp), with exact expected pixels reconstructed from
    // the source pattern.
    const LOSSLESS_RGB_WEBP: &str = "524946463e000000574542505650384c320000002f07400100cd6544ff631711fd0f1069db8c4dd1fc9b3bba02856c2340bb47e5fc414e4a2c9890cc5f2d85be98003bb37b37";
    // 8x6 lossless RGBA fixture (exact alpha preserved).
    const LOSSLESS_RGBA_WEBP: &str = "5249464636000000574542505650384c2a0000002f07400110b98ce87fec220adfff80908030c7ff8d92054321244831cda498340db1085e4e00e0b57b03";
    // 16x12 lossy VP8 + VP8L-compressed ALPH (method 1, filter 1).
    const LOSSY_VP8L_ALPHA_WEBP: &str = "524946468200000057454250565038580a000000100000000f00000b0000414c5048110000000530dab64d69b7f9ffaf8723220200e8bb00565038204a000000f001009d012a10000c0002403825b00274011f51b62adf0000fefc58265661f27a8d52746ee5f1be09897f49110def6a1520d4a0a9c2abfbdde20d1fea8afda7fff1cf0857d4eec00000";

    const TEST_CODE_LENGTH_ORDER: [usize; 19] = [
        17, 18, 0, 1, 2, 3, 4, 5, 16, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
    ];

    struct BitWriter {
        bytes: Vec<u8>,
        bits: usize,
    }

    impl BitWriter {
        fn new() -> Self {
            Self {
                bytes: Vec::new(),
                bits: 0,
            }
        }

        fn write_bits(&mut self, value: u32, count: u32) {
            for index in 0..count {
                let bit = (value >> index) & 1;
                if self.bits.is_multiple_of(8) {
                    self.bytes.push(0);
                }
                if bit != 0 {
                    self.bytes[self.bits / 8] |= 1 << (self.bits % 8);
                }
                self.bits += 1;
            }
        }

        fn write_code(&mut self, code: u32, count: u32) {
            for shift in (0..count).rev() {
                self.write_bits((code >> shift) & 1, 1);
            }
        }

        fn finish(self) -> Vec<u8> {
            self.bytes
        }
    }

    struct TestHuffman {
        symbols: Vec<usize>,
        bits: u32,
    }

    impl TestHuffman {
        fn write_symbol(&self, writer: &mut BitWriter, symbol: usize) {
            if self.bits == 0 {
                return;
            }
            let index = self
                .symbols
                .iter()
                .position(|&candidate| candidate == symbol)
                .expect("symbol in test tree");
            writer.write_code(index as u32, self.bits);
        }
    }

    fn write_uniform_tree(
        writer: &mut BitWriter,
        alphabet_size: usize,
        symbols: &[usize],
    ) -> TestHuffman {
        let mut sorted = symbols.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert!(!sorted.is_empty());
        assert!(sorted.len().is_power_of_two());
        for &symbol in &sorted {
            assert!(symbol < alphabet_size);
        }
        let marker = if sorted.len() == 1 {
            1u8
        } else {
            sorted.len().trailing_zeros() as u8
        };
        writer.write_bits(0, 1); // normal code length code, not simple
        let marker_index = TEST_CODE_LENGTH_ORDER
            .iter()
            .position(|&symbol| symbol == usize::from(marker))
            .expect("marker in code length order");
        let num_codes = marker_index.max(2) + 1;
        writer.write_bits((num_codes - 4) as u32, 4);
        for &symbol in &TEST_CODE_LENGTH_ORDER[..num_codes] {
            let length = if symbol == 0 || symbol == usize::from(marker) {
                1
            } else {
                0
            };
            writer.write_bits(length, 3);
        }
        writer.write_bits(0, 1); // use full alphabet lengths
        for index in 0..alphabet_size {
            let nonzero = sorted.binary_search(&index).is_ok();
            writer.write_bits(u32::from(nonzero), 1);
        }
        let bits = if sorted.len() == 1 {
            0
        } else {
            u32::from(marker)
        };
        TestHuffman {
            symbols: sorted,
            bits,
        }
    }

    fn write_single_tree(writer: &mut BitWriter, alphabet_size: usize, symbol: usize) {
        let _ = write_uniform_tree(writer, alphabet_size, &[symbol]);
    }

    // Writes a literal-only uncompressed subresolution image (no transform or
    // meta-prefix bits, as required for non-level-0 images).
    fn write_subimage_rgba(writer: &mut BitWriter, pixels: &[(u8, u8, u8, u8)]) {
        writer.write_bits(0, 1); // no colour cache
        let greens: Vec<usize> = pixels.iter().map(|pixel| usize::from(pixel.1)).collect();
        let reds: Vec<usize> = pixels.iter().map(|pixel| usize::from(pixel.0)).collect();
        let blues: Vec<usize> = pixels.iter().map(|pixel| usize::from(pixel.2)).collect();
        let alphas: Vec<usize> = pixels.iter().map(|pixel| usize::from(pixel.3)).collect();
        let green_tree = write_uniform_tree(writer, 280, &greens);
        let red_tree = write_uniform_tree(writer, 256, &reds);
        let blue_tree = write_uniform_tree(writer, 256, &blues);
        let alpha_tree = write_uniform_tree(writer, 256, &alphas);
        write_single_tree(writer, 40, 0);
        for &(red, green, blue, alpha) in pixels {
            green_tree.write_symbol(writer, usize::from(green));
            red_tree.write_symbol(writer, usize::from(red));
            blue_tree.write_symbol(writer, usize::from(blue));
            alpha_tree.write_symbol(writer, usize::from(alpha));
        }
    }

    fn vp8l_stream(width: u32, height: u32, alpha_used: bool, body: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(body.len() + 5);
        out.push(0x2f);
        let bits = (width - 1) | ((height - 1) << 14) | (u32::from(alpha_used) << 28);
        out.extend_from_slice(&bits.to_le_bytes());
        out.extend_from_slice(body);
        riff(&[(b"VP8L", &out)])
    }

    #[test]
    fn should_decode_real_vp8l_lossless_rgb_fixture() {
        let bytes = from_hex(LOSSLESS_RGB_WEBP);
        let image = decode_webp(&bytes, &ImageLimits::default()).expect("decode lossless RGB");
        assert_eq!((image.width(), image.height()), (8, 6));
        for y in 0..6u32 {
            for x in 0..8u32 {
                let expected = [
                    ((x * 37 + 11) & 0xff) as u8,
                    ((y * 53 + 7) & 0xff) as u8,
                    ((x + y) * 29) as u8,
                    255,
                ];
                assert_eq!(image.pixel(x, y), Some(expected), "pixel ({x},{y})");
            }
        }
    }

    #[test]
    fn should_decode_real_vp8l_lossless_rgba_fixture() {
        let bytes = from_hex(LOSSLESS_RGBA_WEBP);
        let image = decode_webp(&bytes, &ImageLimits::default()).expect("decode lossless RGBA");
        assert_eq!((image.width(), image.height()), (8, 6));
        for y in 0..6u32 {
            for x in 0..8u32 {
                let expected = [
                    ((x * 20) & 0xff) as u8,
                    ((y * 40) & 0xff) as u8,
                    ((x * 13 + y * 7) & 0xff) as u8,
                    ((x * 17 + y * 23) & 0xff) as u8,
                ];
                assert_eq!(image.pixel(x, y), Some(expected), "pixel ({x},{y})");
            }
        }
    }

    #[test]
    fn should_decode_extended_lossy_with_vp8l_compressed_alpha() {
        let bytes = from_hex(LOSSY_VP8L_ALPHA_WEBP);
        assert_eq!(
            webp_dimensions(&bytes, &ImageLimits::default()).expect("dims"),
            (16, 12)
        );
        let image = decode_webp(&bytes, &ImageLimits::default()).expect("decode lossless alpha");
        assert_eq!((image.width(), image.height()), (16, 12));
        for y in 0..12u32 {
            for x in 0..16u32 {
                let expected_alpha = ((x * 13 + y * 9) & 0xff) as u8;
                let pixel = image.pixel(x, y).expect("pixel");
                assert_eq!(pixel[3], expected_alpha, "alpha at ({x},{y})");
            }
        }
        let first = image.pixel(0, 0).expect("pixel");
        assert!(first[0] != 0 || first[1] != 0 || first[2] != 0);
    }

    #[test]
    fn should_decode_vp8l_subtract_green_transform() {
        let mut writer = BitWriter::new();
        writer.write_bits(1, 1);
        writer.write_bits(2, 2); // subtract green
        writer.write_bits(0, 1); // end transforms
        writer.write_bits(0, 1); // no colour cache
        writer.write_bits(0, 1); // no meta groups
        write_single_tree(&mut writer, 280, 10);
        write_single_tree(&mut writer, 256, 5);
        write_single_tree(&mut writer, 256, 20);
        write_single_tree(&mut writer, 256, 255);
        write_single_tree(&mut writer, 40, 0);
        let bytes = vp8l_stream(2, 2, true, &writer.finish());
        let image = decode_webp(&bytes, &ImageLimits::default()).expect("decode subtract green");
        for y in 0..2u32 {
            for x in 0..2u32 {
                assert_eq!(image.pixel(x, y), Some([15, 10, 30, 255]));
            }
        }
    }

    #[test]
    fn should_decode_vp8l_predictor_transform() {
        let mut writer = BitWriter::new();
        writer.write_bits(1, 1);
        writer.write_bits(0, 2); // predictor transform
        writer.write_bits(0, 3); // size_bits = 2
        write_subimage_rgba(&mut writer, &[(0, 1, 0, 255)]);
        writer.write_bits(0, 1); // end transforms
        writer.write_bits(0, 1); // no colour cache
        writer.write_bits(0, 1); // no meta groups
        write_single_tree(&mut writer, 280, 3);
        write_single_tree(&mut writer, 256, 2);
        write_single_tree(&mut writer, 256, 4);
        write_single_tree(&mut writer, 256, 1);
        write_single_tree(&mut writer, 40, 0);
        let bytes = vp8l_stream(2, 2, true, &writer.finish());
        let image = decode_webp(&bytes, &ImageLimits::default()).expect("decode predictor");
        assert_eq!(image.pixel(0, 0), Some([2, 3, 4, 0]));
        assert_eq!(image.pixel(1, 0), Some([4, 6, 8, 1]));
        assert_eq!(image.pixel(0, 1), Some([4, 6, 8, 1]));
        assert_eq!(image.pixel(1, 1), Some([6, 9, 12, 2]));
    }

    #[test]
    fn should_decode_vp8l_cross_color_transform() {
        let mut writer = BitWriter::new();
        writer.write_bits(1, 1);
        writer.write_bits(1, 2); // cross-colour transform
        writer.write_bits(0, 3);
        write_subimage_rgba(&mut writer, &[(0, 0, 32, 255)]);
        writer.write_bits(0, 1);
        writer.write_bits(0, 1);
        writer.write_bits(0, 1);
        write_single_tree(&mut writer, 280, 10);
        write_single_tree(&mut writer, 256, 0);
        write_single_tree(&mut writer, 256, 0);
        write_single_tree(&mut writer, 256, 255);
        write_single_tree(&mut writer, 40, 0);
        let bytes = vp8l_stream(2, 2, true, &writer.finish());
        let image = decode_webp(&bytes, &ImageLimits::default()).expect("decode cross colour");
        for y in 0..2u32 {
            for x in 0..2u32 {
                assert_eq!(image.pixel(x, y), Some([10, 10, 0, 255]));
            }
        }
    }

    #[test]
    fn should_decode_vp8l_color_indexing_transform() {
        let mut writer = BitWriter::new();
        writer.write_bits(1, 1);
        writer.write_bits(3, 2); // colour indexing transform
        writer.write_bits(1, 8); // 2 palette colours
        write_subimage_rgba(&mut writer, &[(0x10, 0x20, 0x30, 255), (1, 2, 3, 0)]);
        writer.write_bits(0, 1); // end transforms
        writer.write_bits(0, 1); // no colour cache
        writer.write_bits(0, 1); // no meta groups
        write_single_tree(&mut writer, 280, 10);
        write_single_tree(&mut writer, 256, 0);
        write_single_tree(&mut writer, 256, 0);
        write_single_tree(&mut writer, 256, 255);
        write_single_tree(&mut writer, 40, 0);
        let bytes = vp8l_stream(5, 2, true, &writer.finish());
        let image = decode_webp(&bytes, &ImageLimits::default()).expect("decode colour indexing");
        assert_eq!((image.width(), image.height()), (5, 2));
        let palette = [[0x10, 0x20, 0x30, 255], [0x11, 0x22, 0x33, 255]];
        for y in 0..2u32 {
            for x in 0..5u32 {
                let expected = palette[(x % 2) as usize];
                assert_eq!(image.pixel(x, y), Some(expected), "pixel ({x},{y})");
            }
        }
    }

    #[test]
    fn should_decode_vp8l_lz77_and_distance_map() {
        let mut writer = BitWriter::new();
        writer.write_bits(0, 1); // no transforms
        writer.write_bits(0, 1); // no colour cache
        writer.write_bits(0, 1); // no meta groups
        let green_tree = write_uniform_tree(&mut writer, 280, &[65, 66, 67, 258]);
        write_single_tree(&mut writer, 256, 9);
        write_single_tree(&mut writer, 256, 8);
        write_single_tree(&mut writer, 256, 255);
        write_single_tree(&mut writer, 40, 1); // distance value 2
        green_tree.write_symbol(&mut writer, 65);
        green_tree.write_symbol(&mut writer, 66);
        green_tree.write_symbol(&mut writer, 67);
        green_tree.write_symbol(&mut writer, 258); // length 3
        let bytes = vp8l_stream(3, 2, true, &writer.finish());
        let image = decode_webp(&bytes, &ImageLimits::default()).expect("decode LZ77");
        for x in 0..3u32 {
            let green = [65u8, 66, 67][x as usize];
            assert_eq!(image.pixel(x, 0), Some([9, green, 8, 255]));
            assert_eq!(image.pixel(x, 1), Some([9, 67, 8, 255]));
        }
    }

    #[test]
    fn should_decode_vp8l_color_cache() {
        let mut writer = BitWriter::new();
        writer.write_bits(0, 1); // no transforms
        writer.write_bits(1, 1); // colour cache present
        writer.write_bits(2, 4); // cache size 4
        writer.write_bits(0, 1); // no meta groups
        let green_tree = write_uniform_tree(&mut writer, 284, &[10, 281]);
        write_single_tree(&mut writer, 256, 0);
        write_single_tree(&mut writer, 256, 0);
        write_single_tree(&mut writer, 256, 255);
        write_single_tree(&mut writer, 40, 0);
        green_tree.write_symbol(&mut writer, 10);
        green_tree.write_symbol(&mut writer, 281);
        green_tree.write_symbol(&mut writer, 281);
        green_tree.write_symbol(&mut writer, 281);
        let bytes = vp8l_stream(2, 2, true, &writer.finish());
        let image = decode_webp(&bytes, &ImageLimits::default()).expect("decode colour cache");
        for y in 0..2u32 {
            for x in 0..2u32 {
                assert_eq!(image.pixel(x, y), Some([0, 10, 0, 255]));
            }
        }
    }

    #[test]
    fn should_decode_vp8l_meta_huffman_groups() {
        let mut writer = BitWriter::new();
        writer.write_bits(0, 1); // no transforms
        writer.write_bits(0, 1); // no colour cache
        writer.write_bits(1, 1); // meta Huffman groups present
        writer.write_bits(0, 3); // tile bits = 2 (4x4 tiles)
        // Entropy image 2x1: group 0 then group 1 stored in red+green.
        write_subimage_rgba(&mut writer, &[(0, 0, 0, 255), (0, 1, 0, 255)]);
        // Group 0.
        write_single_tree(&mut writer, 280, 10);
        write_single_tree(&mut writer, 256, 1);
        write_single_tree(&mut writer, 256, 0);
        write_single_tree(&mut writer, 256, 255);
        write_single_tree(&mut writer, 40, 0);
        // Group 1.
        write_single_tree(&mut writer, 280, 20);
        write_single_tree(&mut writer, 256, 2);
        write_single_tree(&mut writer, 256, 0);
        write_single_tree(&mut writer, 256, 255);
        write_single_tree(&mut writer, 40, 0);
        let bytes = vp8l_stream(8, 1, true, &writer.finish());
        let image = decode_webp(&bytes, &ImageLimits::default()).expect("decode meta groups");
        for x in 0..8u32 {
            let expected = if x < 4 {
                [1, 10, 0, 255]
            } else {
                [2, 20, 0, 255]
            };
            assert_eq!(image.pixel(x, 0), Some(expected), "pixel ({x},0)");
        }
    }

    #[test]
    fn should_reject_truncated_and_malformed_vp8l_streams() {
        let full = from_hex(LOSSLESS_RGB_WEBP);
        let vp8l = image_chunk(&full, b"VP8L");
        for cut in [0usize, 1, 4, 5, 6, 10, 20, 35] {
            let bytes = riff(&[(b"VP8L", &vp8l[..cut])]);
            assert!(
                decode_webp(&bytes, &ImageLimits::default()).is_err(),
                "truncated VP8L payload at {cut} bytes must fail"
            );
        }

        let mut invalid_cache = BitWriter::new();
        invalid_cache.write_bits(0, 1);
        invalid_cache.write_bits(1, 1);
        invalid_cache.write_bits(0, 4);
        let bytes = vp8l_stream(1, 1, false, &invalid_cache.finish());
        assert!(matches!(
            decode_webp(&bytes, &ImageLimits::default()),
            Err(ImageError::InvalidHeader(_))
        ));

        let mut bad_distance = BitWriter::new();
        bad_distance.write_bits(0, 1);
        bad_distance.write_bits(0, 1);
        bad_distance.write_bits(0, 1);
        write_single_tree(&mut bad_distance, 280, 256);
        write_single_tree(&mut bad_distance, 256, 0);
        write_single_tree(&mut bad_distance, 256, 0);
        write_single_tree(&mut bad_distance, 256, 255);
        write_single_tree(&mut bad_distance, 40, 0);
        let bytes = vp8l_stream(2, 1, false, &bad_distance.finish());
        assert!(matches!(
            decode_webp(&bytes, &ImageLimits::default()),
            Err(ImageError::InvalidHeader(_))
        ));

        let mut too_many_groups = BitWriter::new();
        too_many_groups.write_bits(0, 1);
        too_many_groups.write_bits(0, 1);
        too_many_groups.write_bits(1, 1);
        too_many_groups.write_bits(0, 3);
        // Group 2600 = (red << 8) | green = 0x0a28.
        write_subimage_rgba(&mut too_many_groups, &[(0x0a, 0x28, 0, 255)]);
        let bytes = vp8l_stream(4, 1, false, &too_many_groups.finish());
        assert!(matches!(
            decode_webp(&bytes, &ImageLimits::default()),
            Err(ImageError::InvalidHeader(_))
        ));

        let mut duplicate_transform = BitWriter::new();
        duplicate_transform.write_bits(1, 1);
        duplicate_transform.write_bits(2, 2);
        duplicate_transform.write_bits(1, 1);
        duplicate_transform.write_bits(2, 2);
        let bytes = vp8l_stream(1, 1, false, &duplicate_transform.finish());
        assert!(matches!(
            decode_webp(&bytes, &ImageLimits::default()),
            Err(ImageError::InvalidHeader(_))
        ));

        let mut incomplete_huffman = BitWriter::new();
        incomplete_huffman.write_bits(0, 1);
        incomplete_huffman.write_bits(0, 1);
        incomplete_huffman.write_bits(0, 1);
        incomplete_huffman.write_bits(0, 1); // normal code length code
        incomplete_huffman.write_bits(1, 4); // 5 code length codes
        for length in [0u32, 0, 1, 0, 1] {
            incomplete_huffman.write_bits(length, 3);
        }
        incomplete_huffman.write_bits(0, 1); // full alphabet lengths
        for index in 0..280 {
            incomplete_huffman.write_bits(u32::from(index < 2), 1);
        }
        let bytes = vp8l_stream(1, 1, false, &incomplete_huffman.finish());
        assert!(matches!(
            decode_webp(&bytes, &ImageLimits::default()),
            Err(ImageError::InvalidHeader(_))
        ));

        let mut lz77_overrun = BitWriter::new();
        lz77_overrun.write_bits(0, 1);
        lz77_overrun.write_bits(0, 1);
        lz77_overrun.write_bits(0, 1);
        let green_tree = write_uniform_tree(&mut lz77_overrun, 280, &[65, 259]);
        write_single_tree(&mut lz77_overrun, 256, 9);
        write_single_tree(&mut lz77_overrun, 256, 8);
        write_single_tree(&mut lz77_overrun, 256, 255);
        write_single_tree(&mut lz77_overrun, 40, 1); // distance 1
        green_tree.write_symbol(&mut lz77_overrun, 65);
        green_tree.write_symbol(&mut lz77_overrun, 259); // copy length 4
        let bytes = vp8l_stream(2, 1, false, &lz77_overrun.finish());
        assert!(matches!(
            decode_webp(&bytes, &ImageLimits::default()),
            Err(ImageError::InvalidHeader(_))
        ));
    }
}
