//! SFNT table parsers and TrueType outline decoding.

use std::collections::HashMap;

use crate::FontError;
use crate::cff::CffFont;
use crate::outline::OutlineOp;
use crate::reader::{Reader, f2dot14_to_f32, i16_at, slice_at, u16_at, u32_at};
use crate::sfnt::Tables;
use crate::{FontLimits, MAX_COMPONENT_DEPTH, MAX_COMPONENTS};

/// Parsed `cmap` Unicode lookup.
#[derive(Debug, Default)]
pub(crate) struct Cmap {
    map: HashMap<u32, u16>,
}

impl Cmap {
    pub(crate) fn glyph(&self, ch: char) -> Option<u16> {
        let code = u32::from(ch);
        self.map.get(&code).copied().filter(|glyph| *glyph != 0)
    }
}

type KernPairs = Vec<((u16, u16), i16)>;
type ContourPoint = (f32, f32, bool);

/// Font-level metrics and glyph tables.
pub(crate) struct FontTables {
    pub(crate) units_per_em: u16,
    pub(crate) ascender: f32,
    pub(crate) descender: f32,
    pub(crate) line_gap: f32,
    pub(crate) num_glyphs: u16,
    pub(crate) advances: Vec<u16>,
    pub(crate) cmap: Cmap,
    pub(crate) kerning: KernPairs,
    pub(crate) outlines: Outlines,
}

pub(crate) enum Outlines {
    TrueType { loca: Vec<u32>, glyf: Vec<u8> },
    Cff(CffFont),
}

impl FontTables {
    pub(crate) fn parse(tables: &Tables, limits: &FontLimits) -> Result<Self, FontError> {
        let head = required(tables, b"head")?;
        let hhea = required(tables, b"hhea")?;
        let maxp = required(tables, b"maxp")?;
        let hmtx = required(tables, b"hmtx")?;
        let cmap_data = required(tables, b"cmap")?;

        if head.len() < 54 {
            return Err(FontError::InvalidTable("head table too short"));
        }
        if hhea.len() < 36 {
            return Err(FontError::InvalidTable("hhea table too short"));
        }
        if maxp.len() < 6 {
            return Err(FontError::InvalidTable("maxp table too short"));
        }
        let units_per_em = u16_at(head, 18)?;
        if !(16..=16_384).contains(&units_per_em) {
            return Err(FontError::InvalidTable("unitsPerEm out of range"));
        }
        let magic = u32_at(head, 12)?;
        if magic != 0x5F0F_3CF5 {
            return Err(FontError::InvalidTable("invalid head magic number"));
        }
        let loca_format = i16_at(head, 50)?;
        if loca_format != 0 && loca_format != 1 {
            return Err(FontError::InvalidTable("unsupported indexToLocFormat"));
        }
        let num_glyphs = u16_at(maxp, 4)?;
        if num_glyphs == 0 {
            return Err(FontError::InvalidTable("font has zero glyphs"));
        }
        if usize::from(num_glyphs) > limits.max_glyphs {
            return Err(FontError::LimitExceeded("glyph count"));
        }
        let ascender = f32::from(i16_at(hhea, 4)?);
        let descender = f32::from(i16_at(hhea, 6)?);
        let line_gap = f32::from(i16_at(hhea, 8)?);
        let num_hmetrics = usize::from(u16_at(hhea, 34)?);
        if num_hmetrics == 0 || num_hmetrics > usize::from(num_glyphs) {
            return Err(FontError::InvalidTable("invalid numberOfHMetrics"));
        }
        let needed = num_hmetrics
            .checked_mul(4)
            .and_then(|bytes| {
                let extra = usize::from(num_glyphs - num_hmetrics as u16) * 2;
                bytes.checked_add(extra)
            })
            .ok_or(FontError::InvalidTable("hmtx size overflow"))?;
        if hmtx.len() < needed {
            return Err(FontError::InvalidTable("hmtx table too short"));
        }
        let mut advances = Vec::with_capacity(usize::from(num_glyphs));
        let mut metrics_reader = Reader::new(hmtx);
        let mut last_advance = 0u16;
        for _ in 0..num_hmetrics {
            last_advance = metrics_reader.read_u16()?;
            let _lsb = metrics_reader.read_i16()?;
            advances.push(last_advance);
        }
        for _ in num_hmetrics..usize::from(num_glyphs) {
            advances.push(last_advance);
            let _lsb = metrics_reader.read_i16()?;
        }
        let cmap = parse_cmap(cmap_data, limits)?;
        let kerning = tables
            .get(b"kern".as_slice())
            .map(|data| parse_kern(data, limits))
            .transpose()?
            .unwrap_or_default();
        let outlines = if let Some(cff) = tables.get(b"CFF ".as_slice()) {
            Outlines::Cff(CffFont::parse(cff, num_glyphs, limits)?)
        } else {
            let loca_data = required(tables, b"loca")?;
            let glyf = required(tables, b"glyf")?;
            let loca = parse_loca(loca_data, loca_format, num_glyphs, glyf.len())?;
            Outlines::TrueType {
                loca,
                glyf: glyf.to_vec(),
            }
        };
        Ok(Self {
            units_per_em,
            ascender,
            descender,
            line_gap,
            num_glyphs,
            advances,
            cmap,
            kerning,
            outlines,
        })
    }

    pub(crate) fn advance(&self, glyph: u16) -> Option<u16> {
        self.advances.get(usize::from(glyph)).copied()
    }

    pub(crate) fn kern(&self, left: u16, right: u16) -> i16 {
        let key_pair = (left, right);
        self.kerning
            .binary_search_by_key(&key_pair, |entry| entry.0)
            .ok()
            .map_or(0, |index| self.kerning[index].1)
    }

    pub(crate) fn outline(
        &self,
        glyph: u16,
        limits: &FontLimits,
    ) -> Result<Vec<OutlineOp>, FontError> {
        match &self.outlines {
            Outlines::TrueType { loca, glyf } => {
                let mut total = 0usize;
                true_type_outline(loca, glyf, glyph, limits, 0, &mut total)
            }
            Outlines::Cff(cff) => cff.outline(glyph, limits),
        }
    }
}

fn required<'a>(tables: &'a Tables, tag: &[u8]) -> Result<&'a [u8], FontError> {
    let key: [u8; 4] = tag
        .try_into()
        .map_err(|_| FontError::InvalidContainer("invalid table tag"))?;
    tables
        .get(&key)
        .map(Vec::as_slice)
        .ok_or(FontError::MissingTable(match tag {
            b"head" => "head",
            b"hhea" => "hhea",
            b"maxp" => "maxp",
            b"hmtx" => "hmtx",
            b"cmap" => "cmap",
            b"loca" => "loca",
            b"glyf" => "glyf",
            _ => "required",
        }))
}

fn parse_loca(
    data: &[u8],
    format: i16,
    num_glyphs: u16,
    glyf_len: usize,
) -> Result<Vec<u32>, FontError> {
    let count = usize::from(num_glyphs) + 1;
    let mut offsets = Vec::with_capacity(count);
    if format == 0 {
        if data.len() < count * 2 {
            return Err(FontError::InvalidTable("loca table too short"));
        }
        for index in 0..count {
            offsets.push(u32::from(u16_at(data, index * 2)?) * 2);
        }
    } else {
        if data.len() < count * 4 {
            return Err(FontError::InvalidTable("loca table too short"));
        }
        for index in 0..count {
            offsets.push(u32_at(data, index * 4)?);
        }
    }
    let mut previous = 0u32;
    for &offset in &offsets {
        if offset < previous {
            return Err(FontError::InvalidTable("loca offsets are not sorted"));
        }
        if usize::try_from(offset).map_or(true, |value| value > glyf_len) {
            return Err(FontError::InvalidTable("loca offset past glyf table"));
        }
        previous = offset;
    }
    Ok(offsets)
}

fn parse_kern(data: &[u8], limits: &FontLimits) -> Result<KernPairs, FontError> {
    if data.len() < 4 {
        return Err(FontError::InvalidTable("kern table too short"));
    }
    let version = u16_at(data, 0)?;
    if version != 0 {
        // Apple kern version 1.0 (fixed 0x00010000) is not implemented.
        return Ok(Vec::new());
    }
    let table_count = usize::from(u16_at(data, 2)?);
    let mut offset = 4usize;
    let mut pairs: KernPairs = Vec::new();
    for _ in 0..table_count.min(64) {
        if data.len().saturating_sub(offset) < 6 {
            break;
        }
        let _sub_version = u16_at(data, offset)?;
        let length = usize::from(u16_at(data, offset + 2)?);
        let coverage = u16_at(data, offset + 4)?;
        if length < 6 {
            return Err(FontError::InvalidTable("invalid kern subtable length"));
        }
        let sub_end = offset
            .checked_add(length)
            .ok_or(FontError::InvalidTable("kern subtable overflow"))?;
        if sub_end > data.len() {
            return Err(FontError::InvalidTable("kern subtable past end"));
        }
        let format = coverage >> 8;
        let horizontal = coverage & 0x0001 != 0;
        if format == 0 && horizontal && data.len().saturating_sub(offset) >= 14 {
            let pair_count = usize::from(u16_at(data, offset + 6)?);
            if pair_count > limits.max_kerning_pairs {
                return Err(FontError::LimitExceeded("kerning pair count"));
            }
            let pairs_start = offset + 14;
            let pairs_bytes = pair_count
                .checked_mul(6)
                .ok_or(FontError::InvalidTable("kern pair size overflow"))?;
            if pairs_start.saturating_add(pairs_bytes) > sub_end {
                return Err(FontError::InvalidTable("kern pairs past subtable"));
            }
            for index in 0..pair_count {
                let entry = pairs_start + index * 6;
                let left = u16_at(data, entry)?;
                let right = u16_at(data, entry + 2)?;
                let value = i16_at(data, entry + 4)?;
                pairs.push(((left, right), value));
            }
        }
        offset = sub_end;
    }
    pairs.sort_by_key(|entry| entry.0);
    pairs.dedup_by_key(|entry| entry.0);
    Ok(pairs)
}

fn parse_cmap(data: &[u8], limits: &FontLimits) -> Result<Cmap, FontError> {
    if data.len() < 4 {
        return Err(FontError::InvalidTable("cmap table too short"));
    }
    let num_tables = usize::from(u16_at(data, 2)?);
    if num_tables > limits.max_tables {
        return Err(FontError::LimitExceeded("cmap encoding count"));
    }
    let mut candidates: Vec<(u8, usize, u16)> = Vec::new();
    for index in 0..num_tables {
        let record = 4 + index * 8;
        if record + 8 > data.len() {
            return Err(FontError::InvalidTable("cmap encoding past end"));
        }
        let platform = u16_at(data, record)?;
        let encoding = u16_at(data, record + 2)?;
        let sub_offset = usize::try_from(u32_at(data, record + 4)?)
            .map_err(|_| FontError::InvalidTable("cmap offset overflow"))?;
        if sub_offset + 2 > data.len() {
            return Err(FontError::InvalidTable(
                "cmap subtable offset out of bounds",
            ));
        }
        let format = u16_at(data, sub_offset)?;
        let priority = match (platform, encoding, format) {
            (3, 10, 12) | (0, 4, 12) | (0, 6, 12) => 0,
            (3, 1, 4) | (0, 3, 4) | (0, 0, 4) | (0, 1, 4) | (0, 2, 4) => 1,
            (3, 0, 4) => 2,
            (_, _, 0) | (_, _, 6) => 3,
            _ => continue,
        };
        candidates.push((priority, sub_offset, format));
    }
    candidates.sort_by_key(|entry| entry.0);
    for (_, offset, format) in candidates {
        let map = match format {
            0 => parse_cmap_format0(data, offset, limits)?,
            4 => parse_cmap_format4(data, offset, limits)?,
            6 => parse_cmap_format6(data, offset, limits)?,
            12 => parse_cmap_format12(data, offset, limits)?,
            _ => continue,
        };
        if !map.is_empty() {
            return Ok(Cmap { map });
        }
    }
    Err(FontError::InvalidTable("no supported cmap subtable"))
}

fn insert_mapping(
    map: &mut HashMap<u32, u16>,
    code: u32,
    glyph: u16,
    limits: &FontLimits,
) -> Result<(), FontError> {
    if glyph == 0 {
        return Ok(());
    }
    if map.len() >= limits.max_cmap_entries && !map.contains_key(&code) {
        return Err(FontError::LimitExceeded("cmap mapping count"));
    }
    map.insert(code, glyph);
    Ok(())
}

fn parse_cmap_format0(
    data: &[u8],
    offset: usize,
    limits: &FontLimits,
) -> Result<HashMap<u32, u16>, FontError> {
    let length = usize::from(u16_at(data, offset + 2)?);
    if length < 6 + 256 {
        return Err(FontError::InvalidTable("cmap format 0 too short"));
    }
    let bytes = slice_at(data, offset + 6, 256)?;
    let mut map = HashMap::new();
    for (code, &glyph) in bytes.iter().enumerate() {
        insert_mapping(&mut map, code as u32, u16::from(glyph), limits)?;
    }
    Ok(map)
}

fn parse_cmap_format6(
    data: &[u8],
    offset: usize,
    limits: &FontLimits,
) -> Result<HashMap<u32, u16>, FontError> {
    let length = usize::from(u16_at(data, offset + 2)?);
    let first = u16_at(data, offset + 6)?;
    let count = usize::from(u16_at(data, offset + 8)?);
    let needed = count
        .checked_mul(2)
        .and_then(|bytes| bytes.checked_add(10))
        .ok_or(FontError::InvalidTable("cmap format 6 overflow"))?;
    if needed > length || offset.saturating_add(length) > data.len() {
        return Err(FontError::InvalidTable("cmap format 6 truncated"));
    }
    let mut map = HashMap::new();
    for index in 0..count {
        let glyph = u16_at(data, offset + 10 + index * 2)?;
        let code = u32::from(first) + index as u32;
        insert_mapping(&mut map, code, glyph, limits)?;
    }
    Ok(map)
}

fn parse_cmap_format4(
    data: &[u8],
    offset: usize,
    limits: &FontLimits,
) -> Result<HashMap<u32, u16>, FontError> {
    let length = usize::from(u16_at(data, offset + 2)?);
    if length < 16 {
        return Err(FontError::InvalidTable("cmap format 4 too short"));
    }
    let end = offset
        .checked_add(length)
        .ok_or(FontError::InvalidTable("cmap format 4 overflow"))?;
    if end > data.len() {
        return Err(FontError::InvalidTable("cmap format 4 past end"));
    }
    let seg_count_x2 = u16_at(data, offset + 6)?;
    if seg_count_x2 == 0 || seg_count_x2 % 2 != 0 {
        return Err(FontError::InvalidTable(
            "invalid cmap format 4 segment count",
        ));
    }
    let seg_count = usize::from(seg_count_x2 / 2);
    let arrays_len = seg_count
        .checked_mul(8)
        .and_then(|value| value.checked_add(16))
        .ok_or(FontError::InvalidTable("cmap format 4 size overflow"))?;
    if length < arrays_len {
        return Err(FontError::InvalidTable("cmap format 4 arrays truncated"));
    }
    let end_codes = offset + 14;
    let start_codes = end_codes + seg_count * 2 + 2;
    let deltas = start_codes + seg_count * 2;
    let range_offsets = deltas + seg_count * 2;
    let mut map = HashMap::new();
    for index in 0..seg_count {
        let end_code = u16_at(data, end_codes + index * 2)?;
        let start_code = u16_at(data, start_codes + index * 2)?;
        let delta = u16_at(data, deltas + index * 2)?;
        let range_offset = usize::from(u16_at(data, range_offsets + index * 2)?);
        if start_code > end_code {
            return Err(FontError::InvalidTable("cmap format 4 segment inverted"));
        }
        if start_code == 0xFFFF && end_code == 0xFFFF {
            continue;
        }
        let span = u32::from(end_code) - u32::from(start_code) + 1;
        if span > 65_536 {
            return Err(FontError::InvalidTable("cmap format 4 segment too large"));
        }
        for code in u32::from(start_code)..=u32::from(end_code) {
            if code == 0xFFFF {
                continue;
            }
            let glyph = if range_offset == 0 {
                (code as u16).wrapping_add(delta)
            } else {
                let word_position = range_offsets + index * 2;
                let glyph_address = word_position
                    .checked_add(range_offset)
                    .and_then(|base| {
                        base.checked_add(((code - u32::from(start_code)) as usize) * 2)
                    })
                    .ok_or(FontError::InvalidTable("cmap format 4 address overflow"))?;
                if glyph_address + 2 > end {
                    return Err(FontError::InvalidTable(
                        "cmap format 4 glyph address past end",
                    ));
                }
                let raw = u16_at(data, glyph_address)?;
                if raw == 0 { 0 } else { raw.wrapping_add(delta) }
            };
            insert_mapping(&mut map, code, glyph, limits)?;
        }
    }
    Ok(map)
}

fn parse_cmap_format12(
    data: &[u8],
    offset: usize,
    limits: &FontLimits,
) -> Result<HashMap<u32, u16>, FontError> {
    let length = usize::try_from(u32_at(data, offset + 4)?)
        .map_err(|_| FontError::InvalidTable("cmap format 12 length overflow"))?;
    if length < 16 {
        return Err(FontError::InvalidTable("cmap format 12 too short"));
    }
    let end = offset
        .checked_add(length)
        .ok_or(FontError::InvalidTable("cmap format 12 overflow"))?;
    if end > data.len() {
        return Err(FontError::InvalidTable("cmap format 12 past end"));
    }
    let group_count = usize::try_from(u32_at(data, offset + 12)?)
        .map_err(|_| FontError::InvalidTable("cmap format 12 group overflow"))?;
    if group_count > limits.max_cmap_entries {
        return Err(FontError::LimitExceeded("cmap group count"));
    }
    if offset + 16 + group_count * 12 > end {
        return Err(FontError::InvalidTable("cmap format 12 groups truncated"));
    }
    let mut map = HashMap::new();
    for index in 0..group_count {
        let record = offset + 16 + index * 12;
        let start = u32_at(data, record)?;
        let finish = u32_at(data, record + 4)?;
        let start_glyph = u32_at(data, record + 8)?;
        if finish < start {
            return Err(FontError::InvalidTable("cmap format 12 group inverted"));
        }
        let span = u64::from(finish) - u64::from(start) + 1;
        if span > 1_114_112 {
            return Err(FontError::InvalidTable("cmap format 12 group too large"));
        }
        for offset_code in 0..span {
            let code = u64::from(start) + offset_code;
            let glyph = u64::from(start_glyph) + offset_code;
            if glyph > u64::from(u16::MAX) {
                break;
            }
            insert_mapping(&mut map, code as u32, glyph as u16, limits)?;
        }
    }
    Ok(map)
}

fn true_type_outline(
    loca: &[u32],
    glyf: &[u8],
    glyph: u16,
    limits: &FontLimits,
    depth: usize,
    total_points: &mut usize,
) -> Result<Vec<OutlineOp>, FontError> {
    if depth > MAX_COMPONENT_DEPTH {
        return Err(FontError::GlyphOutline("composite glyph depth limit"));
    }
    let glyph_index = usize::from(glyph);
    let start = *loca
        .get(glyph_index)
        .ok_or(FontError::GlyphOutline("glyph index out of range"))?;
    let end = *loca
        .get(glyph_index + 1)
        .ok_or(FontError::GlyphOutline("glyph index out of range"))?;
    if end <= start {
        return Ok(Vec::new());
    }
    let start_usize =
        usize::try_from(start).map_err(|_| FontError::GlyphOutline("offset overflow"))?;
    let end_usize = usize::try_from(end).map_err(|_| FontError::GlyphOutline("offset overflow"))?;
    let data = slice_at(glyf, start_usize, end_usize - start_usize)
        .map_err(|_| FontError::GlyphOutline("glyph data out of bounds"))?;
    if data.len() < 10 {
        return Err(FontError::GlyphOutline("glyph header truncated"));
    }
    let contour_count = i16_at(data, 0)?;
    if contour_count == 0 {
        return Ok(Vec::new());
    }
    if contour_count > 0 {
        parse_simple_glyph(data, contour_count as usize, limits, total_points)
    } else {
        parse_composite_glyph(data, loca, glyf, limits, depth, total_points)
    }
}

fn parse_simple_glyph(
    data: &[u8],
    contour_count: usize,
    limits: &FontLimits,
    total_points: &mut usize,
) -> Result<Vec<OutlineOp>, FontError> {
    let mut reader = Reader::new(data);
    let _header = reader.read_bytes(10)?;
    let mut end_points = Vec::with_capacity(contour_count);
    let mut previous = None;
    for _ in 0..contour_count {
        let point = reader.read_u16()?;
        if previous.is_some_and(|prev: u16| point <= prev) {
            return Err(FontError::GlyphOutline("contour end points are not sorted"));
        }
        previous = Some(point);
        end_points.push(usize::from(point));
    }
    let point_count = end_points.last().map_or(0, |last| last.saturating_add(1));
    if point_count == 0 {
        return Ok(Vec::new());
    }
    if point_count > limits.max_points_per_glyph {
        return Err(FontError::GlyphOutline("glyph point count limit"));
    }
    *total_points = total_points.saturating_add(point_count);
    if *total_points > limits.max_points_per_glyph {
        return Err(FontError::GlyphOutline("composite glyph point budget"));
    }
    let instruction_length = usize::from(reader.read_u16()?);
    reader.skip(instruction_length)?;
    let mut flags = Vec::with_capacity(point_count);
    while flags.len() < point_count {
        let flag = reader.read_u8()?;
        flags.push(flag);
        if flag & 0x08 != 0 {
            let repeat = usize::from(reader.read_u8()?);
            if flags.len().saturating_add(repeat) > point_count {
                return Err(FontError::GlyphOutline(
                    "glyph flag repeat overflows points",
                ));
            }
            for _ in 0..repeat {
                flags.push(flag);
            }
        }
    }
    let mut xs = Vec::with_capacity(point_count);
    let mut current_x = 0i32;
    for &flag in &flags {
        let delta = if flag & 0x02 != 0 {
            let value = i32::from(reader.read_u8()?);
            if flag & 0x10 != 0 { value } else { -value }
        } else if flag & 0x10 != 0 {
            0
        } else {
            i32::from(reader.read_i16()?)
        };
        current_x = current_x
            .checked_add(delta)
            .ok_or(FontError::GlyphOutline("x coordinate overflow"))?;
        xs.push(current_x);
    }
    let mut ys = Vec::with_capacity(point_count);
    let mut current_y = 0i32;
    for &flag in &flags {
        let delta = if flag & 0x04 != 0 {
            let value = i32::from(reader.read_u8()?);
            if flag & 0x20 != 0 { value } else { -value }
        } else if flag & 0x20 != 0 {
            0
        } else {
            i32::from(reader.read_i16()?)
        };
        current_y = current_y
            .checked_add(delta)
            .ok_or(FontError::GlyphOutline("y coordinate overflow"))?;
        ys.push(current_y);
    }
    let mut ops = Vec::new();
    let mut contour_start = 0usize;
    for end_point in end_points {
        let contour_end = end_point.min(point_count.saturating_sub(1));
        if contour_start > contour_end {
            return Err(FontError::GlyphOutline("invalid contour range"));
        }
        let points: Vec<ContourPoint> = (contour_start..=contour_end)
            .map(|index| (xs[index] as f32, ys[index] as f32, flags[index] & 0x01 != 0))
            .collect();
        append_contour_ops(&mut ops, &points)?;
        contour_start = contour_end + 1;
    }
    Ok(ops)
}

fn append_contour_ops(ops: &mut Vec<OutlineOp>, points: &[ContourPoint]) -> Result<(), FontError> {
    if points.is_empty() {
        return Ok(());
    }
    let on_index = points.iter().position(|point| point.2);
    let (start, sequence): ((f32, f32), Vec<ContourPoint>) = match on_index {
        Some(index) => {
            let start = (points[index].0, points[index].1);
            let mut sequence = Vec::with_capacity(points.len());
            for step in 1..points.len() {
                sequence.push(points[(index + step) % points.len()]);
            }
            (start, sequence)
        }
        None => {
            let first = points[0];
            let last = points[points.len() - 1];
            let start = ((first.0 + last.0) * 0.5, (first.1 + last.1) * 0.5);
            (start, points.to_vec())
        }
    };
    if ops.len() >= 16_384 {
        return Err(FontError::GlyphOutline("outline operation limit"));
    }
    ops.push(OutlineOp::MoveTo(start.0, start.1));
    let mut control: Option<(f32, f32)> = None;
    let mut current = start;
    for &(x, y, on_curve) in &sequence {
        if on_curve {
            if let Some(c) = control.take() {
                ops.push(OutlineOp::QuadTo(c.0, c.1, x, y));
            } else if (x - current.0).abs() > f32::EPSILON || (y - current.1).abs() > f32::EPSILON {
                ops.push(OutlineOp::LineTo(x, y));
            }
            current = (x, y);
        } else if let Some(c) = control.take() {
            let mid = ((c.0 + x) * 0.5, (c.1 + y) * 0.5);
            ops.push(OutlineOp::QuadTo(c.0, c.1, mid.0, mid.1));
            current = mid;
            control = Some((x, y));
        } else {
            control = Some((x, y));
        }
    }
    if let Some(c) = control {
        ops.push(OutlineOp::QuadTo(c.0, c.1, start.0, start.1));
    } else if (current.0 - start.0).abs() > f32::EPSILON
        || (current.1 - start.1).abs() > f32::EPSILON
    {
        ops.push(OutlineOp::LineTo(start.0, start.1));
    }
    ops.push(OutlineOp::Close);
    if ops.len() > 16_384 {
        return Err(FontError::GlyphOutline("outline operation limit"));
    }
    Ok(())
}

fn parse_composite_glyph(
    data: &[u8],
    loca: &[u32],
    glyf: &[u8],
    limits: &FontLimits,
    depth: usize,
    total_points: &mut usize,
) -> Result<Vec<OutlineOp>, FontError> {
    let mut reader = Reader::new(data);
    let _header = reader.read_bytes(10)?;
    let mut ops = Vec::new();
    let mut have_instructions = false;
    for _ in 0..MAX_COMPONENTS {
        let flags = reader.read_u16()?;
        let component_glyph = reader.read_u16()?;
        let words = flags & 0x0001 != 0;
        let xy_values = flags & 0x0002 != 0;
        let (arg1, arg2) = if words {
            (f32::from(reader.read_i16()?), f32::from(reader.read_i16()?))
        } else if xy_values {
            (f32::from(reader.read_i8()?), f32::from(reader.read_i8()?))
        } else {
            let _a = reader.read_u8()?;
            let _b = reader.read_u8()?;
            return Err(FontError::Unsupported(
                "point-matched composite glyph offsets are not supported",
            ));
        };
        let (dx, dy) = if xy_values { (arg1, arg2) } else { (0.0, 0.0) };
        let mut matrix = [1.0f32, 0.0, 0.0, 1.0];
        if flags & 0x0008 != 0 {
            let scale = f2dot14_to_f32(reader.read_i16()?);
            matrix = [scale, 0.0, 0.0, scale];
        } else if flags & 0x0040 != 0 {
            let sx = f2dot14_to_f32(reader.read_i16()?);
            let sy = f2dot14_to_f32(reader.read_i16()?);
            matrix = [sx, 0.0, 0.0, sy];
        } else if flags & 0x0080 != 0 {
            let a = f2dot14_to_f32(reader.read_i16()?);
            let b = f2dot14_to_f32(reader.read_i16()?);
            let c = f2dot14_to_f32(reader.read_i16()?);
            let d = f2dot14_to_f32(reader.read_i16()?);
            matrix = [a, b, c, d];
        }
        let component =
            true_type_outline(loca, glyf, component_glyph, limits, depth + 1, total_points)?;
        for op in component {
            let transformed = transform_op(op, matrix, dx, dy);
            ops.push(transformed);
            if ops.len() > 16_384 {
                return Err(FontError::GlyphOutline("composite outline limit"));
            }
        }
        if flags & 0x0100 != 0 {
            have_instructions = true;
        }
        if flags & 0x0020 == 0 {
            if have_instructions && reader.remaining() >= 2 {
                let length = usize::from(reader.read_u16()?);
                let _ = reader.skip(length.min(reader.remaining()));
            }
            return Ok(ops);
        }
    }
    Err(FontError::GlyphOutline("too many composite components"))
}

fn transform_op(op: OutlineOp, m: [f32; 4], dx: f32, dy: f32) -> OutlineOp {
    let point = |x: f32, y: f32| (m[0] * x + m[2] * y + dx, m[1] * x + m[3] * y + dy);
    match op {
        OutlineOp::MoveTo(x, y) => {
            let (x, y) = point(x, y);
            OutlineOp::MoveTo(x, y)
        }
        OutlineOp::LineTo(x, y) => {
            let (x, y) = point(x, y);
            OutlineOp::LineTo(x, y)
        }
        OutlineOp::QuadTo(cx, cy, x, y) => {
            let (cx, cy) = point(cx, cy);
            let (x, y) = point(x, y);
            OutlineOp::QuadTo(cx, cy, x, y)
        }
        OutlineOp::CubicTo(c1x, c1y, c2x, c2y, x, y) => {
            let (c1x, c1y) = point(c1x, c1y);
            let (c2x, c2y) = point(c2x, c2y);
            let (x, y) = point(x, y);
            OutlineOp::CubicTo(c1x, c1y, c2x, c2y, x, y)
        }
        OutlineOp::Close => OutlineOp::Close,
    }
}
