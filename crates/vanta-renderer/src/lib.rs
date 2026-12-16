#![forbid(unsafe_code)]
//! VANTA renderer: display lists, CPU reference rasterizer, text and image
//! drawing, clipping, compositing, dirty regions, and the wgpu/winit backends.
//!
//! The renderer consumes a Phase 4 [`vanta_layout::LayoutTree`] and never
//! parses HTML or CSS. The CPU rasterizer is the reference path used by tests;
//! the wgpu path renders the same display list on a GPU when an adapter is
//! available and reports a typed error when one is not.

pub mod atlas;
pub mod dirty;
pub mod display_list;
pub mod font;
mod font_data;
pub mod gif;
pub mod gpu;
pub mod image;
pub mod inflate;
pub mod jpeg;
pub mod png;
pub mod png_encode;
pub mod present;
pub mod raster;
pub mod svg;
pub mod webp;
pub mod window;

pub use atlas::{
    ATLAS_SIZE, AtlasUpload, COPY_BYTES_PER_ROW_ALIGNMENT, PackedAtlas, RealGlyph, RealGlyphKey,
    atlas_row_pitch, atlas_upload_layout, glyph_uv, pack_atlas,
};
pub use dirty::{DamageTracker, DirtyRegion};
pub use display_list::{
    BorderColors, DisplayList, DisplayListDiagnostic, DisplayListDiagnosticKind, DrawCommand,
    GradientKind, ImageId, ImageTable, build_display_list,
};
pub use font::{BuiltInFont, FontStore, GLYPH_HEIGHT, GLYPH_WIDTH};
pub use gif::decode_gif;
pub use gpu::{GpuError, GpuReadback, GpuRenderer, pixel_mismatch_count, software_gpu_render};
pub use image::{
    Image, ImageError, ImageFormat, ImageLimits, ImageStore, decode_image, sniff_image_format,
};
pub use jpeg::decode_jpeg;
pub use png::decode_png;
pub use png_encode::{PngEncodeError, encode_png_rgba8};
pub use present::{CpuPresenter, SurfacePresenter};
pub use raster::{Canvas, PaintStats};
pub use svg::decode_svg;
pub use webp::decode_webp;
pub use window::{WindowConfig, WindowError, run_window, run_window_with_fonts};
