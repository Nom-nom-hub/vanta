use vanta::layout::{Rect, Size};
use vanta::renderer::{
    Canvas, DisplayList, DrawCommand, FontStore, Image, ImageStore, pixel_mismatch_count,
    software_gpu_render,
};
use vanta::style::{Color, FontFamily};

fn test_frame(images: &mut ImageStore) -> DisplayList {
    let image = Image::from_rgba8(
        2,
        2,
        vec![
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 0, 255,
        ],
    )
    .expect("image");
    let image_id = images.insert(image);
    let sans = vec![FontFamily::Named("Space Grotesk".to_string())];
    let mono = vec![FontFamily::Named("JetBrains Mono".to_string())];
    DisplayList {
        viewport: Size::new(480.0, 140.0),
        background: Color::rgba(16, 18, 22, 1.0),
        commands: vec![
            DrawCommand::FillRect {
                rect: Rect::new(0.0, 0.0, 480.0, 52.0),
                color: Color::rgba(8, 9, 11, 1.0),
            },
            DrawCommand::TextRun {
                rect: Rect::new(12.0, 0.0, 90.0, 52.0),
                baseline: 35.0,
                text: "VANTA".to_string(),
                font_size: 30.0,
                color: Color::rgba(255, 90, 31, 1.0),
                font_family: sans.clone(),
                font_weight: 700.0,
                font_italic: false,
            },
            DrawCommand::TextRun {
                rect: Rect::new(12.0, 52.0, 440.0, 24.0),
                baseline: 70.0,
                text: "The quick brown fox jumps over the lazy dog 0123456789".to_string(),
                font_size: 16.0,
                color: Color::rgba(244, 246, 250, 1.0),
                font_family: sans.clone(),
                font_weight: 400.0,
                font_italic: false,
            },
            DrawCommand::TextRun {
                rect: Rect::new(12.0, 78.0, 440.0, 20.0),
                baseline: 92.0,
                text: "Secure connection failed: TLS error for 'example.com'".to_string(),
                font_size: 13.0,
                color: Color::rgba(255, 100, 80, 1.0),
                font_family: sans,
                font_weight: 700.0,
                font_italic: false,
            },
            DrawCommand::TextRun {
                rect: Rect::new(12.0, 106.0, 440.0, 20.0),
                baseline: 120.0,
                text: "DNS lookup failed / timeout (30000 ms) @#$%&".to_string(),
                font_size: 12.0,
                color: Color::rgba(180, 186, 198, 1.0),
                font_family: mono,
                font_weight: 500.0,
                font_italic: false,
            },
            DrawCommand::Image {
                rect: Rect::new(444.0, 92.0, 24.0, 24.0),
                image: Some(image_id),
            },
        ],
        diagnostics: Vec::new(),
    }
}

#[test]
fn should_match_gpu_atlas_uv_shader_path_against_cpu_rasterizer() {
    let fonts = FontStore::with_bundled_defaults();
    assert!(fonts.has_bundled_defaults());
    let mut images = ImageStore::new();
    let list = test_frame(&mut images);

    let mut canvas = Canvas::new(480, 140, list.background).expect("canvas");
    canvas
        .paint_scaled_with_fonts(&list, &images, &fonts, 1.0)
        .expect("CPU paint");

    let gpu =
        software_gpu_render(&list, &images, &fonts, 1.0, 480, 140).expect("software GPU pipeline");

    let mut non_background = 0usize;
    for pixel in gpu.pixels.as_chunks::<4>().0 {
        if *pixel != [16, 18, 22, 255] {
            non_background += 1;
        }
    }
    assert!(
        non_background > 1000,
        "expected rendered text/image pixels, got {non_background}"
    );

    assert_eq!(
        pixel_mismatch_count(&gpu, &readback(canvas.pixels(), 480, 140), 2),
        0,
        "GPU atlas/UV/shader path must match the CPU reference for glyphs, text colors, and images"
    );
}

fn readback(pixels: &[u8], width: u32, height: u32) -> vanta::renderer::GpuReadback {
    vanta::renderer::GpuReadback {
        width,
        height,
        pixels: pixels.to_vec(),
    }
}

#[test]
fn selfcheck_frame_matches_cpu_reference_through_software_gpu_pipeline() {
    let width = 1024;
    let height = 768;
    let list = vanta::app::gpu_selfcheck_frame(width, height);
    let fonts = FontStore::with_bundled_defaults();
    let images = ImageStore::new();
    let mut canvas = Canvas::new(width, height, list.background).expect("canvas");
    canvas
        .paint_scaled_with_fonts(&list, &images, &fonts, 1.0)
        .expect("CPU paint");
    let gpu = software_gpu_render(&list, &images, &fonts, 1.0, width, height)
        .expect("software GPU pipeline");
    assert_eq!(
        pixel_mismatch_count(&gpu, &readback(canvas.pixels(), width, height), 2),
        0,
        "self-check frame must have zero mismatches through the atlas shader path"
    );
}
