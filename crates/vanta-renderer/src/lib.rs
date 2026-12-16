#![forbid(unsafe_code)]
//! VANTA renderer: display lists, CPU reference rasterizer, text and image
//! drawing, clipping, compositing, dirty regions, and the wgpu/winit backends.
//!
//! The renderer consumes a Phase 4 [`vanta_layout::LayoutTree`] and never
//! parses HTML or CSS. The CPU rasterizer is the reference path used by tests;
//! the wgpu path renders the same display list on a GPU when an adapter is
//! available and reports a typed error when one is not.

pub mod dirty;
pub mod display_list;
pub mod font;
mod font_data;
pub mod gpu;
pub mod image;
pub mod inflate;
pub mod png;
pub mod png_encode;
pub mod present;
pub mod raster;
pub mod window;

pub use dirty::{DamageTracker, DirtyRegion};
pub use display_list::{
    BorderColors, DisplayList, DisplayListDiagnostic, DisplayListDiagnosticKind, DrawCommand,
    ImageTable, build_display_list,
};
pub use font::{BuiltInFont, GLYPH_HEIGHT, GLYPH_WIDTH};
pub use gpu::{GpuError, GpuReadback, GpuRenderer};
pub use image::{Image, ImageError, ImageLimits, ImageStore};
pub use png::decode_png;
pub use png_encode::{PngEncodeError, encode_png_rgba8};
pub use present::SurfacePresenter;
pub use raster::{Canvas, PaintStats};
pub use window::{WindowConfig, WindowError, run_window};
