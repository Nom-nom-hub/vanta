//! GPU text self-check: render a deterministic frame through the real wgpu
//! pipeline, read it back, compare it with the CPU reference rasterizer, and
//! write the GPU frame to `docs/screenshots/window-gpu.png` when an adapter is
//! available.

use std::fs;
use std::path::Path;

use vanta_layout::{Rect, Size};
use vanta_renderer::{
    Canvas, DisplayList, DrawCommand, FontStore, GpuError, GpuReadback, GpuRenderer, ImageStore,
    encode_png_rgba8, pixel_mismatch_count,
};
use vanta_style::{Color, FontFamily};

/// Width of the self-check frame in pixels.
pub const SELFCHECK_WIDTH: u32 = 1024;
/// Height of the self-check frame in pixels.
pub const SELFCHECK_HEIGHT: u32 = 768;
/// Output path for the GPU-rendered frame, relative to the repository root.
pub const SELFCHECK_PNG: &str = "docs/screenshots/window-gpu.png";

/// Builds the deterministic display list used by the GPU self-check.
///
/// All coordinates and baselines are integers so the comparison measures
/// atlas/UV/shader behavior rather than fill-edge rounding differences.
#[must_use]
pub fn gpu_selfcheck_frame(width: u32, height: u32) -> DisplayList {
    let sans = vec![FontFamily::Named("Space Grotesk".to_string())];
    let mono = vec![FontFamily::Named("JetBrains Mono".to_string())];
    let mut commands = vec![
        DrawCommand::FillRect {
            rect: Rect::new(0.0, 0.0, width as f32, 72.0),
            color: Color::rgba(18, 20, 24, 1.0),
        },
        DrawCommand::FillRect {
            rect: Rect::new(0.0, 72.0, width as f32, 2.0),
            color: Color::rgba(255, 90, 31, 1.0),
        },
        DrawCommand::TextRun {
            rect: Rect::new(16.0, 0.0, 160.0, 72.0),
            baseline: 52.0,
            text: "VANTA".to_string(),
            font_size: 34.0,
            color: Color::rgba(255, 90, 31, 1.0),
            font_family: sans.clone(),
            font_weight: 700.0,
            font_italic: false,
        },
        DrawCommand::TextRun {
            rect: Rect::new(156.0, 0.0, 400.0, 72.0),
            baseline: 50.0,
            text: "GPU text self-check".to_string(),
            font_size: 15.0,
            color: Color::rgba(180, 186, 198, 1.0),
            font_family: mono.clone(),
            font_weight: 500.0,
            font_italic: false,
        },
        DrawCommand::TextRun {
            rect: Rect::new(32.0, 104.0, 940.0, 40.0),
            baseline: 140.0,
            text: "The quick brown fox jumps over the lazy dog.".to_string(),
            font_size: 26.0,
            color: Color::rgba(244, 246, 250, 1.0),
            font_family: sans.clone(),
            font_weight: 700.0,
            font_italic: false,
        },
        DrawCommand::TextRun {
            rect: Rect::new(32.0, 164.0, 940.0, 28.0),
            baseline: 188.0,
            text: "0123456789 ABCDEFGHIJKLMNOPQRSTUVWXYZ abcdefghijklmnopqrstuvwxyz".to_string(),
            font_size: 19.0,
            color: Color::rgba(220, 224, 232, 1.0),
            font_family: sans.clone(),
            font_weight: 400.0,
            font_italic: false,
        },
        DrawCommand::TextRun {
            rect: Rect::new(32.0, 214.0, 940.0, 26.0),
            baseline: 236.0,
            text: "Symbols: @#$%&()[]{}<>+-=_/\\|~^?;:,.!\"'".to_string(),
            font_size: 18.0,
            color: Color::rgba(220, 224, 232, 1.0),
            font_family: sans.clone(),
            font_weight: 500.0,
            font_italic: false,
        },
        DrawCommand::TextRun {
            rect: Rect::new(32.0, 268.0, 940.0, 28.0),
            baseline: 292.0,
            text: "Secure connection failed: TLS error for 'example.com'".to_string(),
            font_size: 17.0,
            color: Color::rgba(255, 110, 90, 1.0),
            font_family: sans.clone(),
            font_weight: 700.0,
            font_italic: false,
        },
        DrawCommand::TextRun {
            rect: Rect::new(32.0, 318.0, 940.0, 28.0),
            baseline: 342.0,
            text: "trust store error: failed to load platform trust store".to_string(),
            font_size: 16.0,
            color: Color::rgba(255, 170, 120, 1.0),
            font_family: mono.clone(),
            font_weight: 500.0,
            font_italic: false,
        },
        DrawCommand::TextRun {
            rect: Rect::new(32.0, 368.0, 940.0, 28.0),
            baseline: 392.0,
            text: "https://example.com/path?q=vanta#glyphs".to_string(),
            font_size: 18.0,
            color: Color::rgba(120, 190, 255, 1.0),
            font_family: mono.clone(),
            font_weight: 500.0,
            font_italic: false,
        },
        DrawCommand::TextRun {
            rect: Rect::new(32.0, 418.0, 940.0, 26.0),
            baseline: 440.0,
            text: "DNS lookup failed / TLS failure / timeout (30000 ms)".to_string(),
            font_size: 15.0,
            color: Color::rgba(160, 225, 170, 1.0),
            font_family: mono,
            font_weight: 500.0,
            font_italic: false,
        },
    ];
    let swatches = [
        (Color::rgba(255, 0, 0, 1.0), "RED"),
        (Color::rgba(0, 200, 0, 1.0), "GREEN"),
        (Color::rgba(0, 80, 255, 1.0), "BLUE"),
        (Color::rgba(255, 255, 255, 1.0), "WHITE"),
        (Color::rgba(255, 90, 31, 1.0), "ORANGE"),
        (Color::rgba(0, 190, 200, 1.0), "TEAL"),
    ];
    for (index, (color, label)) in swatches.into_iter().enumerate() {
        let x = 32.0 + index as f32 * 128.0;
        commands.push(DrawCommand::FillRect {
            rect: Rect::new(x, 500.0, 96.0, 64.0),
            color,
        });
        commands.push(DrawCommand::TextRun {
            rect: Rect::new(x, 572.0, 112.0, 22.0),
            baseline: 588.0,
            text: label.to_string(),
            font_size: 12.0,
            color: Color::rgba(180, 186, 198, 1.0),
            font_family: sans.clone(),
            font_weight: 500.0,
            font_italic: false,
        });
    }
    commands.push(DrawCommand::TextRun {
        rect: Rect::new(32.0, 660.0, 940.0, 26.0),
        baseline: 682.0,
        text: "Rendered with the wgpu atlas/shader, read back to CPU, compared with the CPU rasterizer."
            .to_string(),
        font_size: 15.0,
        color: Color::rgba(150, 156, 168, 1.0),
        font_family: sans,
        font_weight: 400.0,
        font_italic: false,
    });
    DisplayList {
        viewport: Size::new(width as f32, height as f32),
        background: Color::rgba(8, 9, 11, 1.0),
        commands,
        diagnostics: Vec::new(),
    }
}

/// Runs the GPU self-check and writes [`SELFCHECK_PNG`] when an adapter exists.
///
/// # Errors
/// Returns an error for font loading failure, GPU initialization other than
/// `NoAdapter`, readback failure, PNG/file I/O failure, or a pixel mismatch
/// against the CPU reference rasterizer.
pub fn run_gpu_selfcheck() -> Result<(), String> {
    let fonts = FontStore::with_bundled_defaults();
    if let Some(error) = fonts.bundled_error() {
        return Err(format!("bundled fonts failed to load: {error}"));
    }
    if !fonts.has_bundled_defaults() {
        return Err("bundled fonts are unavailable".to_string());
    }
    let images = ImageStore::new();
    let list = gpu_selfcheck_frame(SELFCHECK_WIDTH, SELFCHECK_HEIGHT);
    let renderer = match GpuRenderer::new_headless(SELFCHECK_WIDTH, SELFCHECK_HEIGHT) {
        Ok(renderer) => renderer,
        Err(GpuError::NoAdapter) => {
            println!(
                "GPU self-check: SKIPPED - no wgpu GPU adapter is available in this environment."
            );
            println!(
                "No {SELFCHECK_PNG} was written because no GPU frame was rendered. Run on Windows from the repository root:"
            );
            println!("  cargo run --release -- --gpu-selfcheck");
            return Ok(());
        }
        Err(error) => return Err(format!("GPU self-check initialization failed: {error}")),
    };
    let gpu = renderer
        .render_to_texture_with_fonts(&list, &images, &fonts, 1.0)
        .map_err(|error| format!("GPU frame render failed: {error}"))?;
    let mut canvas = Canvas::new(SELFCHECK_WIDTH, SELFCHECK_HEIGHT, list.background)
        .map_err(|error| format!("CPU reference canvas failed: {error}"))?;
    canvas
        .paint_scaled_with_fonts(&list, &images, &fonts, 1.0)
        .map_err(|error| format!("CPU reference paint failed: {error}"))?;
    let cpu = GpuReadback {
        width: SELFCHECK_WIDTH,
        height: SELFCHECK_HEIGHT,
        pixels: canvas.pixels().to_vec(),
    };
    let mismatches = pixel_mismatch_count(&gpu, &cpu, 2);
    let path = Path::new(SELFCHECK_PNG);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
    }
    let png = encode_png_rgba8(SELFCHECK_WIDTH, SELFCHECK_HEIGHT, &gpu.pixels)
        .map_err(|error| format!("GPU frame PNG encoding failed: {error}"))?;
    fs::write(path, png).map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    println!(
        "GPU self-check adapter format: {:?}, frame: {}x{}",
        renderer.format(),
        SELFCHECK_WIDTH,
        SELFCHECK_HEIGHT
    );
    println!(
        "GPU self-check test strings: \"VANTA\", \"The quick brown fox jumps over the lazy dog.\", URL, TLS/DNS/trust-store lines"
    );
    println!("GPU self-check mismatch count (channel tolerance 2): {mismatches}");
    println!("GPU self-check frame written: {SELFCHECK_PNG}");
    if mismatches > 0 {
        return Err(format!(
            "GPU self-check FAILED: {mismatches} pixels differ from the CPU rasterizer"
        ));
    }
    println!("GPU self-check: PASS");
    Ok(())
}
