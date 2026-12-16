//! Phase 10 asset benchmarks using std timing and public APIs.
//!
//! Measures first-party image decode (PNG/JPEG/GIF/SVG), image paint, built-in
//! text paint, and web-font text paint. Numbers are medians of 15 samples.

use std::hint::black_box;
use std::time::Instant;

use vanta::layout::{Rect, Size};
use vanta::renderer::{
    Canvas, DisplayList, DrawCommand, FontStore, Image, ImageLimits, ImageStore, decode_image,
};
use vanta::style::{Color, FontFamily};

const PNG_4X4: &[u8] = include_bytes!("../tests/fixtures/png_rgba_4x4.png");
const TINY_JPEG: &[u8] = include_bytes!("../tests/fixtures/tiny.jpg");
const TINY_GIF: &[u8] = include_bytes!("../tests/fixtures/tiny.gif");
const TINY_SVG: &[u8] = include_bytes!("../tests/fixtures/tiny.svg");
const TINY_TTF: &[u8] = include_bytes!("../tests/fixtures/tiny.ttf");

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(|a, b| a.total_cmp(b));
    values[values.len() / 2]
}

fn measure_us_per_op(iterations: u64, mut op: impl FnMut()) -> f64 {
    let mut samples = Vec::new();
    for _ in 0..15 {
        let started = Instant::now();
        for _ in 0..iterations {
            op();
        }
        let elapsed = started.elapsed();
        samples.push(elapsed.as_secs_f64() * 1e6 / iterations as f64);
    }
    median(samples)
}

fn measure_ms_per_op(iterations: u64, mut op: impl FnMut()) -> f64 {
    let mut samples = Vec::new();
    for _ in 0..15 {
        let started = Instant::now();
        for _ in 0..iterations {
            op();
        }
        let elapsed = started.elapsed();
        samples.push(elapsed.as_secs_f64() * 1e3 / iterations as f64);
    }
    median(samples)
}

fn main() {
    let limits = ImageLimits::default();
    for (name, bytes, iterations) in [
        ("PNG 4x4", PNG_4X4, 2000u64),
        ("JPEG 1x1", TINY_JPEG, 2000),
        ("GIF 1x1", TINY_GIF, 2000),
        ("SVG 16x16", TINY_SVG, 1000),
    ] {
        let us = measure_us_per_op(iterations, || {
            let image = decode_image(black_box(bytes), &limits).expect("decode fixture");
            black_box(image.pixels().len());
        });
        println!("decode {name}: {us:.2} us/image");
    }

    let mut pixels = Vec::with_capacity(64 * 64 * 4);
    for y in 0..64u8 {
        for x in 0..64u8 {
            pixels.extend_from_slice(&[x * 4, y * 4, 128, 255]);
        }
    }
    let image = Image::from_rgba8(64, 64, pixels).expect("image");
    let mut images = ImageStore::new();
    let image_id = images.insert(image);
    let image_list = DisplayList {
        viewport: Size::new(512.0, 512.0),
        background: Color::rgba(255, 255, 255, 1.0),
        commands: vec![DrawCommand::Image {
            rect: Rect::new(0.0, 0.0, 256.0, 256.0),
            image: Some(image_id),
        }],
        diagnostics: Vec::new(),
    };
    let mut canvas = Canvas::new(512, 512, Color::rgba(255, 255, 255, 1.0)).expect("canvas");
    let ms = measure_ms_per_op(200, || {
        let stats = canvas.paint(&image_list, &images);
        black_box(stats.images);
    });
    println!("paint image 64x64 -> 256x256 on 512x512: {ms:.4} ms/frame");

    let text = "The quick brown fox jumps over the lazy dog. ".repeat(5);
    let text_list = DisplayList {
        viewport: Size::new(512.0, 512.0),
        background: Color::rgba(255, 255, 255, 1.0),
        commands: vec![DrawCommand::TextRun {
            rect: Rect::new(8.0, 8.0, 480.0, 20.0),
            baseline: 24.0,
            text: text.clone(),
            font_size: 16.0,
            color: Color::rgba(0, 0, 0, 1.0),
            font_family: vec![FontFamily::Named("sans-serif".to_string())],
            font_weight: 400.0,
            font_italic: false,
        }],
        diagnostics: Vec::new(),
    };
    let empty_fonts = FontStore::new();
    let ms = measure_ms_per_op(200, || {
        let stats = canvas.paint_with_fonts(&text_list, &images, &empty_fonts);
        black_box(stats.glyphs);
    });
    println!(
        "paint built-in text {} chars on 512x512: {ms:.4} ms/frame",
        text.chars().count()
    );

    let mut fonts = FontStore::new();
    fonts
        .insert_bytes("Tiny", 400.0, false, TINY_TTF)
        .expect("tiny font");
    let web_text = "A".repeat(64);
    let web_list = DisplayList {
        viewport: Size::new(512.0, 512.0),
        background: Color::rgba(255, 255, 255, 1.0),
        commands: vec![DrawCommand::TextRun {
            rect: Rect::new(8.0, 8.0, 480.0, 20.0),
            baseline: 24.0,
            text: web_text,
            font_size: 16.0,
            color: Color::rgba(0, 0, 0, 1.0),
            font_family: vec![FontFamily::Named("Tiny".to_string())],
            font_weight: 400.0,
            font_italic: false,
        }],
        diagnostics: Vec::new(),
    };
    let ms = measure_ms_per_op(200, || {
        let stats = canvas.paint_with_fonts(&web_list, &images, &fonts);
        black_box(stats.glyphs);
    });
    println!("paint web-font text 64 glyphs on 512x512: {ms:.4} ms/frame");
}
