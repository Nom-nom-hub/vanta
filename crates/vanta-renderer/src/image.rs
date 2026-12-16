//! Decoded RGBA8 image storage and decode errors.

use crate::display_list::ImageId;

/// Decode limits for untrusted image bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageLimits {
    /// Maximum image width in pixels.
    pub max_width: u32,
    /// Maximum image height in pixels.
    pub max_height: u32,
    /// Maximum total pixel count.
    pub max_pixels: u64,
    /// Maximum compressed input bytes accepted by the decoder.
    pub max_encoded_bytes: usize,
}

impl Default for ImageLimits {
    fn default() -> Self {
        Self {
            max_width: 8192,
            max_height: 8192,
            max_pixels: 16_000_000,
            max_encoded_bytes: 64 * 1024 * 1024,
        }
    }
}

/// Decoded image in non-premultiplied RGBA8.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl Image {
    /// Creates an image from RGBA8 pixels. Fails when dimensions are zero or
    /// the pixel buffer length does not match `width * height * 4`.
    pub fn from_rgba8(width: u32, height: u32, pixels: Vec<u8>) -> Result<Self, ImageError> {
        if width == 0 || height == 0 {
            return Err(ImageError::InvalidDimensions);
        }
        let expected = u64::from(width) * u64::from(height) * 4;
        if pixels.len() as u64 != expected {
            return Err(ImageError::InvalidPixelBuffer);
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    /// Image width in pixels.
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// Image height in pixels.
    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// RGBA8 pixel buffer, row-major top-to-bottom.
    #[must_use]
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Returns one RGBA pixel by coordinates.
    #[must_use]
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let index = (y as usize * self.width as usize + x as usize) * 4;
        self.pixels
            .get(index..index + 4)
            .map(|slice| [slice[0], slice[1], slice[2], slice[3]])
    }
}

/// Detected raster/vector image format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ImageFormat {
    /// PNG image.
    Png,
    /// JPEG image.
    Jpeg,
    /// GIF image.
    Gif,
    /// WebP image.
    WebP,
    /// SVG image document.
    Svg,
}

/// Returns the image format implied by magic bytes, if recognized.
#[must_use]
pub fn sniff_image_format(bytes: &[u8]) -> Option<ImageFormat> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some(ImageFormat::Png)
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(ImageFormat::Jpeg)
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some(ImageFormat::Gif)
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some(ImageFormat::WebP)
    } else {
        let head = &bytes[..bytes.len().min(4096)];
        let text = String::from_utf8_lossy(head);
        let trimmed = text.trim_start();
        if trimmed.starts_with("<svg")
            || (trimmed.starts_with("<?xml") && text.to_ascii_lowercase().contains("<svg"))
            || (trimmed.starts_with("<!DOCTYPE svg") || trimmed.starts_with("<!doctype svg"))
        {
            Some(ImageFormat::Svg)
        } else {
            None
        }
    }
}

/// Decodes an image in any supported format into RGBA8.
///
/// This dispatches on magic bytes; SVG is decoded as a standalone image
/// document. Lossy WebP (VP8), lossless WebP (VP8L), and VP8X alpha planes
/// (uncompressed or VP8L-compressed) decode to RGBA8.
///
/// # Errors
/// Returns a typed [`ImageError`] for unknown formats, malformed data,
/// unsupported codecs, or limit violations.
pub fn decode_image(bytes: &[u8], limits: &ImageLimits) -> Result<Image, ImageError> {
    if bytes.len() > limits.max_encoded_bytes {
        return Err(ImageError::InputTooLarge);
    }
    match sniff_image_format(bytes) {
        Some(ImageFormat::Png) => crate::decode_png(bytes, limits),
        Some(ImageFormat::Jpeg) => crate::decode_jpeg(bytes, limits),
        Some(ImageFormat::Gif) => crate::decode_gif(bytes, limits),
        Some(ImageFormat::WebP) => crate::decode_webp(bytes, limits),
        Some(ImageFormat::Svg) => crate::decode_svg(bytes, limits),
        None => Err(ImageError::BadSignature),
    }
}

/// Image decoding error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageError {
    /// Input exceeds the configured encoded byte limit.
    InputTooLarge,
    /// PNG signature is missing or wrong.
    BadSignature,
    /// File ended before required data.
    Truncated(&'static str),
    /// Chunk framing or CRC is invalid.
    ChunkError(&'static str),
    /// Unknown critical chunk.
    UnknownCriticalChunk([u8; 4]),
    /// Header fields are invalid.
    InvalidHeader(&'static str),
    /// Feature is valid PNG but not implemented by this decoder.
    Unsupported(&'static str),
    /// Decompression failed.
    Inflate(crate::inflate::InflateError),
    /// Decompressed data length did not match the expected scanline size.
    SizeMismatch,
    /// Dimensions are zero or exceed limits.
    InvalidDimensions,
    /// Pixel count exceeds the configured limit.
    PixelLimitExceeded,
    /// Palette chunk is missing or invalid.
    InvalidPalette,
    /// Filter byte is invalid.
    InvalidFilter,
    /// Pixel buffer length does not match dimensions.
    InvalidPixelBuffer,
}

impl std::fmt::Display for ImageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InputTooLarge => write!(f, "image input exceeds the encoded size limit"),
            Self::BadSignature => write!(f, "not a PNG file (bad signature)"),
            Self::Truncated(what) => write!(f, "truncated PNG data: {what}"),
            Self::ChunkError(what) => write!(f, "PNG chunk error: {what}"),
            Self::UnknownCriticalChunk(kind) => {
                write!(
                    f,
                    "unknown critical PNG chunk {:?}",
                    String::from_utf8_lossy(kind)
                )
            }
            Self::InvalidHeader(what) => write!(f, "invalid image header: {what}"),
            Self::Unsupported(what) => write!(f, "unsupported image feature: {what}"),
            Self::Inflate(error) => write!(f, "PNG zlib stream error: {error:?}"),
            Self::SizeMismatch => write!(f, "decompressed PNG scanline size mismatch"),
            Self::InvalidDimensions => write!(f, "image dimensions are zero or invalid"),
            Self::PixelLimitExceeded => write!(f, "image pixel count exceeds the limit"),
            Self::InvalidPalette => write!(f, "invalid PNG palette"),
            Self::InvalidFilter => write!(f, "invalid PNG scanline filter"),
            Self::InvalidPixelBuffer => write!(f, "pixel buffer length does not match dimensions"),
        }
    }
}

impl std::error::Error for ImageError {}

/// Owned collection of decoded images addressed by [`ImageId`].
#[derive(Debug, Clone, Default)]
pub struct ImageStore {
    images: Vec<Image>,
}

impl ImageStore {
    /// Creates an empty image store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an image and returns its resource id.
    pub fn insert(&mut self, image: Image) -> ImageId {
        let id = ImageId(self.images.len());
        self.images.push(image);
        id
    }

    /// Returns a decoded image by id.
    #[must_use]
    pub fn get(&self, id: ImageId) -> Option<&Image> {
        self.images.get(id.0)
    }

    /// Number of stored images.
    #[must_use]
    pub fn len(&self) -> usize {
        self.images.len()
    }

    /// Returns true when the store is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.images.is_empty()
    }
}
