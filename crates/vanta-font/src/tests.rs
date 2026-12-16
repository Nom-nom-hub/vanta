use super::*;

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn push_i16(out: &mut Vec<u8>, value: i16) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn put_u16(data: &mut [u8], offset: usize, value: u16) {
    data[offset..offset + 2].copy_from_slice(&value.to_be_bytes());
}

fn put_u32(data: &mut [u8], offset: usize, value: u32) {
    data[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
}

fn simple_square_glyph() -> Vec<u8> {
    let mut glyph = Vec::new();
    push_i16(&mut glyph, 1);
    push_i16(&mut glyph, 50);
    push_i16(&mut glyph, 0);
    push_i16(&mut glyph, 550);
    push_i16(&mut glyph, 700);
    push_u16(&mut glyph, 3);
    push_u16(&mut glyph, 0);
    glyph.extend_from_slice(&[0x01, 0x01, 0x01, 0x01]);
    for delta in [50i16, 500, 0, -500] {
        push_i16(&mut glyph, delta);
    }
    for delta in [0i16, 0, 700, 0] {
        push_i16(&mut glyph, delta);
    }
    glyph
}

fn composite_glyph() -> Vec<u8> {
    let mut glyph = Vec::new();
    push_i16(&mut glyph, -1);
    push_i16(&mut glyph, 100);
    push_i16(&mut glyph, 0);
    push_i16(&mut glyph, 400);
    push_i16(&mut glyph, 350);
    push_u16(&mut glyph, 0x0002 | 0x0008);
    push_u16(&mut glyph, 1);
    glyph.extend_from_slice(&[100u8, 0u8]);
    push_i16(&mut glyph, 0x2000);
    glyph
}

fn cmap_table() -> Vec<u8> {
    let mut subtable = Vec::new();
    push_u16(&mut subtable, 4);
    push_u16(&mut subtable, 32);
    push_u16(&mut subtable, 0);
    push_u16(&mut subtable, 4);
    push_u16(&mut subtable, 4);
    push_u16(&mut subtable, 1);
    push_u16(&mut subtable, 0);
    push_u16(&mut subtable, 66);
    push_u16(&mut subtable, 0xFFFF);
    push_u16(&mut subtable, 0);
    push_u16(&mut subtable, 65);
    push_u16(&mut subtable, 0xFFFF);
    push_u16(&mut subtable, (-64i16) as u16);
    push_u16(&mut subtable, 1);
    push_u16(&mut subtable, 0);
    push_u16(&mut subtable, 0);
    let mut cmap = Vec::new();
    push_u16(&mut cmap, 0);
    push_u16(&mut cmap, 1);
    push_u16(&mut cmap, 3);
    push_u16(&mut cmap, 1);
    push_u32(&mut cmap, 12);
    cmap.extend_from_slice(&subtable);
    cmap
}

fn common_tables(num_glyphs: u16) -> Vec<([u8; 4], Vec<u8>)> {
    let mut head = vec![0u8; 54];
    put_u32(&mut head, 0, 0x0001_0000);
    put_u32(&mut head, 12, 0x5F0F_3CF5);
    put_u16(&mut head, 18, 1000);
    put_u16(&mut head, 50, 1);
    let mut hhea = vec![0u8; 36];
    put_u32(&mut hhea, 0, 0x0001_0000);
    put_u16(&mut hhea, 4, 800);
    put_u16(&mut hhea, 6, (-200i16) as u16);
    put_u16(&mut hhea, 34, num_glyphs);
    let mut maxp = vec![0u8; 32];
    put_u32(&mut maxp, 0, 0x0001_0000);
    put_u16(&mut maxp, 4, num_glyphs);
    let mut hmtx = Vec::new();
    for _ in 0..num_glyphs {
        push_u16(&mut hmtx, 600);
        push_i16(&mut hmtx, 50);
    }
    vec![
        (*b"head", head),
        (*b"hhea", hhea),
        (*b"maxp", maxp),
        (*b"hmtx", hmtx),
        (*b"cmap", cmap_table()),
    ]
}

fn build_ttf_tables() -> Vec<([u8; 4], Vec<u8>)> {
    let mut tables = common_tables(3);
    let first = simple_square_glyph();
    let second = composite_glyph();
    let mut glyf = first.clone();
    let split = glyf.len() as u32;
    glyf.extend_from_slice(&second);
    let mut loca = Vec::new();
    for value in [0u32, 0, split, glyf.len() as u32] {
        push_u32(&mut loca, value);
    }
    tables.push((*b"glyf", glyf));
    tables.push((*b"loca", loca));
    tables
}

fn build_sfnt(version: u32, tables: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut sorted = tables.to_vec();
    sorted.sort_by_key(|entry| entry.0);
    let count = sorted.len() as u16;
    let mut out = Vec::new();
    push_u32(&mut out, version);
    push_u16(&mut out, count);
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    let header_end = 12 + 16 * sorted.len();
    let mut offset = header_end;
    let mut records = Vec::new();
    let mut data = Vec::new();
    for (tag, bytes) in &sorted {
        let padded = (4 - (offset % 4)) % 4;
        data.extend(std::iter::repeat_n(0u8, padded));
        offset += padded;
        let start = offset;
        data.extend_from_slice(bytes);
        offset += bytes.len();
        records.push((*tag, start, bytes.len()));
    }
    for (tag, start, length) in records {
        out.extend_from_slice(&tag);
        push_u32(&mut out, 0);
        push_u32(&mut out, start as u32);
        push_u32(&mut out, length as u32);
    }
    out.extend_from_slice(&data);
    out
}

fn zlib_zeros_258() -> Vec<u8> {
    // zlib.compress(bytes(258)): fixed Huffman block decoding to 258 zero bytes.
    vec![
        0x78, 0xda, 0x63, 0x60, 0x18, 0xe9, 0x00, 0x00, 0x01, 0x02, 0x00, 0x01,
    ]
}

fn build_woff(tables: &[([u8; 4], Vec<u8>)], compress_first_table: bool) -> Vec<u8> {
    let mut sorted = tables.to_vec();
    sorted.sort_by_key(|entry| entry.0);
    let mut out = Vec::new();
    push_u32(&mut out, 0x774F_4646);
    push_u32(&mut out, 0x0001_0000);
    let header_pos = out.len();
    push_u32(&mut out, 0);
    push_u16(&mut out, sorted.len() as u16);
    push_u16(&mut out, 0);
    push_u32(&mut out, 0);
    push_u16(&mut out, 1);
    push_u16(&mut out, 0);
    push_u32(&mut out, 0);
    push_u32(&mut out, 0);
    push_u32(&mut out, 0);
    push_u32(&mut out, 0);
    push_u32(&mut out, 0);
    let mut records = Vec::new();
    let mut payload = Vec::new();
    let data_start = 44 + 20 * sorted.len();
    let mut offset = data_start;
    for (tag, bytes) in &sorted {
        let padded = (4 - (offset % 4)) % 4;
        payload.extend(std::iter::repeat_n(0u8, padded));
        offset += padded;
        let stored = if compress_first_table && tag == b"TEST" {
            zlib_zeros_258()
        } else {
            bytes.clone()
        };
        records.push((*tag, offset, stored.len(), bytes.len()));
        payload.extend_from_slice(&stored);
        offset += stored.len();
    }
    let total_len = offset as u32;
    let mut header = Vec::new();
    for (tag, table_offset, comp_len, orig_len) in records {
        header.extend_from_slice(&tag);
        push_u32(&mut header, table_offset as u32);
        push_u32(&mut header, comp_len as u32);
        push_u32(&mut header, orig_len as u32);
        push_u32(&mut header, 0);
    }
    out.extend_from_slice(&header);
    out.extend_from_slice(&payload);
    put_u32(&mut out, header_pos, total_len);
    out
}

fn cff_number(value: i32) -> Vec<u8> {
    if (-107..=107).contains(&value) {
        vec![(value + 139) as u8]
    } else if (-32_768..=32_767).contains(&value) {
        vec![28, (value >> 8) as u8, value as u8]
    } else {
        let mut out = vec![255];
        out.extend_from_slice(&(value << 16).to_be_bytes());
        out
    }
}

fn cff_index(items: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    push_u16(&mut out, items.len() as u16);
    if items.is_empty() {
        return out;
    }
    out.push(4);
    let mut offset = 1u32;
    push_u32(&mut out, offset);
    for item in items {
        offset += item.len() as u32;
        push_u32(&mut out, offset);
    }
    for item in items {
        out.extend_from_slice(item);
    }
    out
}

fn cff_rect_string() -> Vec<u8> {
    let mut program = Vec::new();
    program.extend(cff_number(50));
    program.extend(cff_number(0));
    program.push(21);
    program.extend(cff_number(500));
    program.extend(cff_number(0));
    program.push(5);
    program.extend(cff_number(0));
    program.extend(cff_number(700));
    program.push(5);
    program.extend(cff_number(-500));
    program.extend(cff_number(0));
    program.push(5);
    program.extend(cff_number(0));
    program.extend(cff_number(-700));
    program.push(5);
    program.push(14);
    program
}

fn build_otf_cff() -> Vec<u8> {
    let mut tables = common_tables(3);
    let char_strings = cff_index(&[vec![14], cff_rect_string(), vec![14]]);
    // Header(4) + Name(9) + Top(11) + String(2) + GlobalSubr(2) = 28.
    let char_strings_offset = 40usize;
    let mut top = vec![29];
    top.extend_from_slice(&(char_strings_offset as i32).to_be_bytes());
    top.push(17);
    let mut cff = vec![1, 0, 4, 4];
    cff.extend_from_slice(&cff_index(&[b"Test".to_vec()]));
    cff.extend_from_slice(&cff_index(&[top]));
    cff.extend_from_slice(&cff_index(&[]));
    cff.extend_from_slice(&cff_index(&[]));
    cff.extend_from_slice(&char_strings);
    assert_eq!(cff.len() - char_strings.len(), char_strings_offset);
    tables.push((*b"CFF ", cff));
    build_sfnt(0x4F54_544F, &tables)
}

#[test]
fn should_parse_ttf_metrics_and_cmap() {
    let bytes = build_sfnt(0x0001_0000, &build_ttf_tables());
    let face = FontFace::parse_default(&bytes).expect("valid TTF");
    assert_eq!(face.units_per_em(), 1000);
    assert_eq!(face.num_glyphs(), 3);
    assert!((face.ascender() - 0.8).abs() < 1e-6);
    assert!((face.descender() + 0.2).abs() < 1e-6);
    assert!((face.line_gap()).abs() < 1e-6);
    assert!((face.line_height() - 1.0).abs() < 1e-6);
    assert_eq!(face.glyph_index('A'), Some(1));
    assert_eq!(face.glyph_index('B'), Some(2));
    assert_eq!(face.glyph_index('C'), None);
    assert!(face.has_glyph('A'));
    assert!(!face.has_glyph('Z'));
    assert_eq!(face.advance_units(1), Some(600));
    assert!((face.advance_width(1).expect("advance") - 0.6).abs() < 1e-6);
    assert_eq!(face.kerning(1, 2), 0.0);
    assert!((face.text_advance("AB", 100.0) - 120.0).abs() < 1e-3);
}

#[test]
fn should_rasterize_true_type_square_glyph() {
    let bytes = build_sfnt(0x0001_0000, &build_ttf_tables());
    let face = FontFace::parse_default(&bytes).expect("valid TTF");
    let glyph = face
        .rasterize_glyph(1, 100.0)
        .expect("glyph should rasterize");
    assert_eq!(glyph.width, 50);
    assert_eq!(glyph.height, 70);
    assert_eq!(glyph.left, 5);
    assert_eq!(glyph.top, 70);
    assert!((glyph.advance - 60.0).abs() < 1e-3);
    assert_eq!(glyph.coverage.len(), 50 * 70);
    let full = glyph.coverage.iter().filter(|value| **value >= 250).count();
    assert!(full > 3000, "square interior should be covered: {full}");
    assert_eq!(full, 50 * 70);
    let larger = face
        .rasterize_glyph(1, 200.0)
        .expect("larger glyph should rasterize");
    assert_eq!(larger.width, 100);
    assert_eq!(larger.height, 140);
    assert!(face.rasterize_glyph(999, 100.0).is_none());
}

#[test]
fn should_rasterize_composite_glyph_with_scale_and_offset() {
    let bytes = build_sfnt(0x0001_0000, &build_ttf_tables());
    let face = FontFace::parse_default(&bytes).expect("valid TTF");
    let glyph = face
        .rasterize_glyph(2, 100.0)
        .expect("composite glyph should rasterize");
    assert!(glyph.width > 0 && glyph.height > 0);
    assert_eq!(glyph.width, 26);
    assert_eq!(glyph.height, 35);
    assert_eq!(glyph.left, 12);
    assert_eq!(glyph.top, 35);
    assert!(glyph.coverage.iter().any(|value| *value > 200));
}

#[test]
fn should_parse_woff_with_uncompressed_and_zlib_tables() {
    let mut tables = build_ttf_tables();
    tables.push((*b"TEST", vec![0u8; 258]));
    let woff = build_woff(&tables, false);
    let face = FontFace::parse_default(&woff).expect("valid uncompressed WOFF");
    assert_eq!(face.glyph_index('A'), Some(1));
    assert!(face.rasterize_glyph(1, 64.0).is_some());

    let compressed = build_woff(&tables, true);
    let face = FontFace::parse_default(&compressed).expect("valid compressed WOFF");
    assert_eq!(face.num_glyphs(), 3);
    assert!(face.rasterize_glyph(1, 64.0).is_some());
}

#[test]
fn should_parse_otf_with_cff_outlines_and_rasterize() {
    let bytes = build_otf_cff();
    let face = FontFace::parse_default(&bytes).expect("valid CFF OTF");
    assert_eq!(face.glyph_index('A'), Some(1));
    let glyph = face.rasterize_glyph(1, 100.0).expect("CFF glyph");
    assert_eq!(glyph.width, 50);
    assert_eq!(glyph.height, 70);
    assert!(glyph.coverage.iter().any(|value| *value >= 250));
    assert_eq!(
        face.rasterize_glyph(0, 100.0).map(|g| (g.width, g.height)),
        Some((0, 0))
    );
}

#[test]
fn should_reject_malformed_and_limited_fonts() {
    assert!(matches!(
        FontFace::parse_default(b""),
        Err(FontError::InvalidContainer(_))
    ));
    let bytes = build_sfnt(0x0001_0000, &build_ttf_tables());
    let truncated = &bytes[..bytes.len() / 2];
    assert!(FontFace::parse_default(truncated).is_err());
    let limits = FontLimits {
        max_input_bytes: 16,
        ..FontLimits::default()
    };
    assert!(matches!(
        FontFace::parse(&bytes, &limits),
        Err(FontError::InputTooLarge)
    ));
    let mut woff2 = b"wOF2".to_vec();
    woff2.extend_from_slice(&[0u8; 40]);
    assert!(matches!(
        FontFace::parse_default(&woff2),
        Err(FontError::Unsupported(_))
    ));
    let mut bad = bytes.clone();
    let cmap = b"cmap";
    if let Some(position) = bad.windows(4).position(|window| window == cmap) {
        bad[position..position + 4].copy_from_slice(b"xxxx");
    }
    assert!(FontFace::parse_default(&bad).is_err());
}

#[test]
fn should_enforce_raster_dimension_limit_without_panicking() {
    let bytes = build_sfnt(0x0001_0000, &build_ttf_tables());
    let limits = FontLimits {
        max_raster_dimension: 32,
        ..FontLimits::default()
    };
    let face = FontFace::parse(&bytes, &limits).expect("valid TTF");
    assert!(face.rasterize_glyph(1, 100.0).is_none());
    assert!(face.rasterize_glyph(1, 10.0).is_some());
    assert!(face.rasterize_glyph(1, f32::NAN).is_none());
    assert!(face.rasterize_glyph(1, 0.0).is_none());
}
