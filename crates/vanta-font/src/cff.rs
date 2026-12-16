//! CFF (OpenType `CFF ` table) parser and Type 2 charstring interpreter.
//!
//! Supports simple and CID-keyed CFF fonts with the common Type 2 drawing and
//! hint operators, local/global subroutines, and bounded recursion. Real
//! numbers, encryption, and bitmap/color CFF tables are not supported.

use crate::outline::OutlineOp;
use crate::{FontError, FontLimits};

const MAX_STACK: usize = 96;
const MAX_OPERATIONS: usize = 65_536;
const MAX_SUBR_DEPTH: usize = 16;

type Range = (usize, usize);

type Program = Vec<u8>;

fn slice_programs(data: &[u8], ranges: Vec<Range>) -> Vec<Program> {
    ranges
        .into_iter()
        .filter_map(|(start, end)| data.get(start..end).map(<[u8]>::to_vec))
        .collect()
}

pub(crate) struct CffFont {
    char_strings: Vec<Program>,
    global_subrs: Vec<Program>,
    fd_subrs: Vec<Vec<Program>>,
    fd_select: Vec<u8>,
}

impl CffFont {
    pub(crate) fn parse(
        data: &[u8],
        glyph_count: u16,
        limits: &FontLimits,
    ) -> Result<Self, FontError> {
        if data.len() > limits.max_input_bytes {
            return Err(FontError::InputTooLarge);
        }
        if data.len() < 4 {
            return Err(FontError::InvalidTable("CFF header too short"));
        }
        if data[0] != 1 {
            return Err(FontError::Unsupported("CFF major version other than 1"));
        }
        let header_size = usize::from(data[2]);
        if header_size < 4 || header_size > data.len() {
            return Err(FontError::InvalidTable("invalid CFF header size"));
        }
        let (_, after_name) = parse_index(data, header_size, limits.max_glyphs)?;
        let (top_dicts, after_top) = parse_index(data, after_name, 4)?;
        let (_, after_strings) = parse_index(data, after_top, limits.max_glyphs)?;
        let (global_subrs, _) = parse_index(data, after_strings, limits.max_glyphs)?;
        let top_range = *top_dicts
            .first()
            .ok_or(FontError::InvalidTable("missing CFF Top DICT"))?;
        let top = &data[top_range.0..top_range.1];
        let top_values = parse_dict(top)?;

        let char_strings_offset = find_op(&top_values, &[17])
            .and_then(|values| values.first().copied())
            .map(|value| value.max(0.0) as usize)
            .ok_or(FontError::InvalidTable("CFF missing CharStrings"))?;
        let (char_strings, _) = parse_index(data, char_strings_offset, limits.max_glyphs)?;
        if char_strings.len() < usize::from(glyph_count) {
            return Err(FontError::InvalidTable(
                "CFF CharStrings shorter than glyph count",
            ));
        }

        let mut fd_subrs = Vec::new();
        let mut fd_select = vec![0u8; usize::from(glyph_count)];
        let fd_array_offset = find_op(&top_values, &[12, 36]).and_then(first_usize);
        let fd_select_offset = find_op(&top_values, &[12, 37]).and_then(first_usize);
        if let Some(fd_array_offset) = fd_array_offset {
            let (font_dicts, _) = parse_index(data, fd_array_offset, limits.max_tables)?;
            for (start, end) in font_dicts {
                let values = parse_dict(&data[start..end])?;
                let ranges = parse_private_subrs(data, &values)?;
                fd_subrs.push(slice_programs(data, ranges));
            }
            if let Some(fd_select_offset) = fd_select_offset {
                fd_select = parse_fd_select(
                    data,
                    fd_select_offset,
                    usize::from(glyph_count),
                    fd_subrs.len(),
                )?;
            }
        } else {
            let ranges = parse_private_subrs(data, &top_values)?;
            fd_subrs.push(slice_programs(data, ranges));
        }
        Ok(Self {
            char_strings: slice_programs(data, char_strings),
            global_subrs: slice_programs(data, global_subrs),
            fd_subrs,
            fd_select,
        })
    }

    pub(crate) fn outline(
        &self,
        glyph: u16,
        limits: &FontLimits,
    ) -> Result<Vec<OutlineOp>, FontError> {
        let index = usize::from(glyph);
        let Some(program) = self.char_strings.get(index) else {
            return Ok(Vec::new());
        };
        let local = self
            .fd_select
            .get(index)
            .and_then(|fd| self.fd_subrs.get(usize::from(*fd)))
            .map_or(&[][..], Vec::as_slice);
        let mut state = Interp {
            stack: Vec::new(),
            ops: Vec::new(),
            x: 0.0,
            y: 0.0,
            open: false,
            hints: 0,
            first_operator: true,
            finished: false,
            operations: 0,
            transient: [0.0; 32],
            max_ops: MAX_OPERATIONS.min(limits.max_points_per_glyph.saturating_mul(16).max(1024)),
        };
        let control = state.run(program, local, &self.global_subrs, 0)?;
        if control == Control::Return {
            return Err(FontError::GlyphOutline(
                "CFF charstring return outside subroutine",
            ));
        }
        if state.open {
            state.ops.push(OutlineOp::Close);
        }
        if state.ops.len() > 16_384 {
            return Err(FontError::GlyphOutline("CFF outline operation limit"));
        }
        Ok(state.ops)
    }
}

fn first_usize(values: &[f32]) -> Option<usize> {
    values
        .first()
        .copied()
        .filter(|v| *v >= 0.0)
        .map(|v| v as usize)
}

type DictEntry = (Vec<u8>, Vec<f32>);

fn parse_dict(program: &[u8]) -> Result<Vec<DictEntry>, FontError> {
    let mut entries = Vec::new();
    let mut operands = Vec::new();
    let mut index = 0usize;
    while index < program.len() {
        let byte = program[index];
        index += 1;
        match byte {
            0..=21 => {
                let operator = if byte == 12 {
                    if index >= program.len() {
                        return Err(FontError::InvalidTable("CFF DICT escape truncated"));
                    }
                    let second = program[index];
                    index += 1;
                    vec![12, second]
                } else {
                    vec![byte]
                };
                entries.push((operator, std::mem::take(&mut operands)));
            }
            28 => {
                if index + 2 > program.len() {
                    return Err(FontError::InvalidTable("CFF DICT number truncated"));
                }
                let value = i16::from_be_bytes([program[index], program[index + 1]]);
                operands.push(f32::from(value));
                index += 2;
            }
            29 => {
                if index + 4 > program.len() {
                    return Err(FontError::InvalidTable("CFF DICT number truncated"));
                }
                let value = i32::from_be_bytes([
                    program[index],
                    program[index + 1],
                    program[index + 2],
                    program[index + 3],
                ]);
                operands.push(value as f32);
                index += 4;
            }
            30 => {
                // Real number in nibbles. Skip until 0xF terminator; value is
                // not needed for layout/outline metadata.
                let mut done = false;
                while !done && index < program.len() {
                    let byte = program[index];
                    index += 1;
                    done = byte & 0x0F == 0x0F || byte >> 4 == 0x0F;
                }
                operands.push(0.0);
            }
            32..=246 => operands.push(f32::from(byte) - 139.0),
            247..=250 => {
                if index >= program.len() {
                    return Err(FontError::InvalidTable("CFF DICT number truncated"));
                }
                let value = (i32::from(byte) - 247) * 256 + i32::from(program[index]) + 108;
                operands.push(value as f32);
                index += 1;
            }
            251..=254 => {
                if index >= program.len() {
                    return Err(FontError::InvalidTable("CFF DICT number truncated"));
                }
                let value = -(i32::from(byte) - 251) * 256 - i32::from(program[index]) - 108;
                operands.push(value as f32);
                index += 1;
            }
            31 | 255 => {
                if index + 4 > program.len() {
                    return Err(FontError::InvalidTable("CFF DICT number truncated"));
                }
                let raw = i32::from_be_bytes([
                    program[index],
                    program[index + 1],
                    program[index + 2],
                    program[index + 3],
                ]);
                operands.push(raw as f32 / 65536.0);
                index += 4;
            }
            _ => return Err(FontError::InvalidTable("invalid CFF DICT operand")),
        }
        if operands.len() > 48 {
            return Err(FontError::InvalidTable("CFF DICT operand overflow"));
        }
    }
    Ok(entries)
}

fn find_op<'a>(entries: &'a [DictEntry], operator: &[u8]) -> Option<&'a [f32]> {
    entries
        .iter()
        .rev()
        .find(|(op, _)| op.as_slice() == operator)
        .map(|(_, values)| values.as_slice())
}

fn parse_private_subrs(data: &[u8], dict: &[DictEntry]) -> Result<Vec<Range>, FontError> {
    let Some(private) = find_op(dict, &[18]) else {
        return Ok(Vec::new());
    };
    if private.len() < 2 {
        return Err(FontError::InvalidTable("CFF Private DICT missing operands"));
    }
    let size = private[0].max(0.0) as usize;
    let offset = private[1].max(0.0) as usize;
    if offset.saturating_add(size) > data.len() || size == 0 {
        return Err(FontError::InvalidTable("CFF Private DICT out of bounds"));
    }
    let private_dict = &data[offset..offset + size];
    let entries = parse_dict(private_dict)?;
    let Some(subrs) = find_op(&entries, &[19]).and_then(first_usize) else {
        return Ok(Vec::new());
    };
    let subrs_offset = offset
        .checked_add(subrs)
        .ok_or(FontError::InvalidTable("CFF Subrs offset overflow"))?;
    let (ranges, _) = parse_index(data, subrs_offset, 65_535)?;
    Ok(ranges)
}

fn parse_index(
    data: &[u8],
    offset: usize,
    max_items: usize,
) -> Result<(Vec<Range>, usize), FontError> {
    if offset.checked_add(2).is_none_or(|end| end > data.len()) {
        return Err(FontError::InvalidTable("CFF INDEX header out of bounds"));
    }
    let count = usize::from(u16::from_be_bytes([data[offset], data[offset + 1]]));
    if count == 0 {
        return Ok((Vec::new(), offset + 2));
    }
    if count > max_items {
        return Err(FontError::LimitExceeded("CFF INDEX count"));
    }
    if offset + 3 > data.len() {
        return Err(FontError::InvalidTable("CFF INDEX offSize truncated"));
    }
    let off_size = usize::from(data[offset + 2]);
    if !(1..=4).contains(&off_size) {
        return Err(FontError::InvalidTable("invalid CFF INDEX offSize"));
    }
    let offsets_start = offset + 3;
    let offsets_len = (count + 1)
        .checked_mul(off_size)
        .ok_or(FontError::InvalidTable("CFF INDEX offset size overflow"))?;
    let data_start = offsets_start
        .checked_add(offsets_len)
        .ok_or(FontError::InvalidTable("CFF INDEX offset overflow"))?;
    if data_start > data.len() {
        return Err(FontError::InvalidTable("CFF INDEX offsets truncated"));
    }
    let mut offsets = Vec::with_capacity(count + 1);
    for index in 0..=count {
        let pos = offsets_start + index * off_size;
        let mut value = 0usize;
        for byte in 0..off_size {
            value = (value << 8) | usize::from(data[pos + byte]);
        }
        offsets.push(value);
    }
    if offsets[0] == 0 {
        return Err(FontError::InvalidTable("CFF INDEX first offset is zero"));
    }
    let base = data_start
        .checked_sub(1)
        .ok_or(FontError::InvalidTable("CFF INDEX base"))?;
    let mut ranges = Vec::with_capacity(count);
    for index in 0..count {
        let start_off = offsets[index];
        let end_off = offsets[index + 1];
        if end_off < start_off {
            return Err(FontError::InvalidTable("CFF INDEX offsets are not sorted"));
        }
        let start = base
            .checked_add(start_off)
            .ok_or(FontError::InvalidTable("CFF INDEX offset overflow"))?;
        let end = base
            .checked_add(end_off)
            .ok_or(FontError::InvalidTable("CFF INDEX offset overflow"))?;
        if end > data.len() {
            return Err(FontError::InvalidTable("CFF INDEX item past end"));
        }
        ranges.push((start, end));
    }
    let next = base
        .checked_add(offsets[count])
        .ok_or(FontError::InvalidTable("CFF INDEX end overflow"))?;
    Ok((ranges, next))
}

fn parse_fd_select(
    data: &[u8],
    offset: usize,
    glyph_count: usize,
    fd_count: usize,
) -> Result<Vec<u8>, FontError> {
    if offset >= data.len() {
        return Err(FontError::InvalidTable("CFF FDSelect out of bounds"));
    }
    let format = data[offset];
    let mut select = vec![0u8; glyph_count];
    match format {
        0 => {
            if offset + 1 + glyph_count > data.len() {
                return Err(FontError::InvalidTable("CFF FDSelect format 0 truncated"));
            }
            for (index, slot) in select.iter_mut().enumerate() {
                *slot = data[offset + 1 + index];
            }
        }
        3 => {
            if offset + 3 > data.len() {
                return Err(FontError::InvalidTable("CFF FDSelect format 3 truncated"));
            }
            let n_ranges = usize::from(u16::from_be_bytes([data[offset + 1], data[offset + 2]]));
            let ranges_start = offset + 3;
            let sentinel_pos = ranges_start + n_ranges * 3;
            if n_ranges == 0 || sentinel_pos + 2 > data.len() {
                return Err(FontError::InvalidTable("CFF FDSelect format 3 truncated"));
            }
            let mut next_start = usize::from(u16::from_be_bytes([
                data[sentinel_pos],
                data[sentinel_pos + 1],
            ]));
            if next_start != glyph_count {
                return Err(FontError::InvalidTable("CFF FDSelect sentinel mismatch"));
            }
            for range_index in (0..n_ranges).rev() {
                let pos = ranges_start + range_index * 3;
                let start = usize::from(u16::from_be_bytes([data[pos], data[pos + 1]]));
                let fd = data[pos + 2];
                if start > next_start || next_start > glyph_count {
                    return Err(FontError::InvalidTable("CFF FDSelect ranges inverted"));
                }
                if usize::from(fd) >= fd_count {
                    return Err(FontError::InvalidTable("CFF FDSelect index out of range"));
                }
                for slot in &mut select[start..next_start] {
                    *slot = fd;
                }
                next_start = start;
            }
        }
        _ => return Err(FontError::Unsupported("CFF FDSelect format")),
    }
    if select.iter().any(|fd| usize::from(*fd) >= fd_count) {
        return Err(FontError::InvalidTable("CFF FD index out of range"));
    }
    Ok(select)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Control {
    End,
    Return,
}

struct Interp {
    stack: Vec<f32>,
    ops: Vec<OutlineOp>,
    x: f32,
    y: f32,
    open: bool,
    hints: usize,
    first_operator: bool,
    finished: bool,
    operations: usize,
    transient: [f32; 32],
    max_ops: usize,
}

impl Interp {
    fn push(&mut self, value: f32) -> Result<(), FontError> {
        if !value.is_finite() {
            return Err(FontError::GlyphOutline("non-finite CFF operand"));
        }
        if self.stack.len() >= MAX_STACK {
            return Err(FontError::GlyphOutline("CFF operand stack overflow"));
        }
        self.stack.push(value);
        Ok(())
    }

    fn bump(&mut self) -> Result<(), FontError> {
        self.operations = self.operations.saturating_add(1);
        if self.operations > self.max_ops {
            return Err(FontError::GlyphOutline("CFF operation budget exceeded"));
        }
        Ok(())
    }

    fn pop(&mut self) -> f32 {
        self.stack.pop().unwrap_or(0.0)
    }

    fn close_contour(&mut self) {
        if self.open {
            self.ops.push(OutlineOp::Close);
            self.open = false;
        }
    }

    fn handle_width_stems(&mut self, _vertical: bool) {
        if self.first_operator && self.stack.len() % 2 == 1 {
            self.stack.remove(0);
        }
        self.first_operator = false;
    }

    fn handle_width_endchar(&mut self) {
        if self.first_operator && matches!(self.stack.len(), 1 | 5) {
            self.stack.remove(0);
        }
        self.first_operator = false;
    }

    fn moveto(&mut self, operator: u8) -> Result<(), FontError> {
        let expected = match operator {
            21 => 2,
            _ => 1,
        };
        if self.first_operator && self.stack.len() > expected {
            self.stack.remove(0);
        }
        self.first_operator = false;
        self.close_contour();
        match operator {
            21 => {
                if self.stack.len() < 2 {
                    return Err(FontError::GlyphOutline("rmoveto needs two operands"));
                }
                let dx = self.stack[self.stack.len() - 2];
                let dy = self.stack[self.stack.len() - 1];
                self.x += dx;
                self.y += dy;
            }
            22 => {
                if self.stack.is_empty() {
                    return Err(FontError::GlyphOutline("hmoveto needs one operand"));
                }
                self.x += *self.stack.last().unwrap_or(&0.0);
            }
            4 => {
                if self.stack.is_empty() {
                    return Err(FontError::GlyphOutline("vmoveto needs one operand"));
                }
                self.y += *self.stack.last().unwrap_or(&0.0);
            }
            _ => return Err(FontError::GlyphOutline("invalid moveto operator")),
        }
        self.stack.clear();
        if !self.x.is_finite() || !self.y.is_finite() {
            return Err(FontError::GlyphOutline("non-finite CFF pen position"));
        }
        self.ops.push(OutlineOp::MoveTo(self.x, self.y));
        self.open = true;
        Ok(())
    }

    fn line(&mut self, dx: f32, dy: f32) -> Result<(), FontError> {
        if !dx.is_finite() || !dy.is_finite() {
            return Err(FontError::GlyphOutline("non-finite CFF line"));
        }
        self.x += dx;
        self.y += dy;
        if !self.x.is_finite() || !self.y.is_finite() {
            return Err(FontError::GlyphOutline("non-finite CFF pen position"));
        }
        self.ops.push(OutlineOp::LineTo(self.x, self.y));
        Ok(())
    }

    fn curve(
        &mut self,
        dx1: f32,
        dy1: f32,
        dx2: f32,
        dy2: f32,
        dx3: f32,
        dy3: f32,
    ) -> Result<(), FontError> {
        if ![dx1, dy1, dx2, dy2, dx3, dy3]
            .iter()
            .all(|value| value.is_finite())
        {
            return Err(FontError::GlyphOutline("non-finite CFF curve"));
        }
        let c1x = self.x + dx1;
        let c1y = self.y + dy1;
        let c2x = c1x + dx2;
        let c2y = c1y + dy2;
        let ex = c2x + dx3;
        let ey = c2y + dy3;
        self.x = ex;
        self.y = ey;
        if ![c1x, c1y, c2x, c2y, ex, ey]
            .iter()
            .all(|value| value.is_finite())
        {
            return Err(FontError::GlyphOutline("non-finite CFF curve"));
        }
        self.ops
            .push(OutlineOp::CubicTo(c1x, c1y, c2x, c2y, ex, ey));
        Ok(())
    }

    fn path_operator(&mut self, operator: u8) -> Result<(), FontError> {
        let args = std::mem::take(&mut self.stack);
        self.first_operator = false;
        match operator {
            5 => {
                if !args.len().is_multiple_of(2) || args.is_empty() {
                    return Err(FontError::GlyphOutline("rlineto arity"));
                }
                for pair in args.as_chunks::<2>().0 {
                    self.line(pair[0], pair[1])?;
                }
            }
            6 | 7 => {
                let mut horizontal = operator == 6;
                for &value in &args {
                    if horizontal {
                        self.line(value, 0.0)?;
                    } else {
                        self.line(0.0, value)?;
                    }
                    horizontal = !horizontal;
                }
            }
            8 => {
                if !args.len().is_multiple_of(6) || args.is_empty() {
                    return Err(FontError::GlyphOutline("rrcurveto arity"));
                }
                for curve in args.as_chunks::<6>().0 {
                    self.curve(curve[0], curve[1], curve[2], curve[3], curve[4], curve[5])?;
                }
            }
            24 => {
                if args.len() < 8 || !(args.len() - 2).is_multiple_of(6) {
                    return Err(FontError::GlyphOutline("rcurveline arity"));
                }
                let curve_end = args.len() - 2;
                for curve in args[..curve_end].as_chunks::<6>().0 {
                    self.curve(curve[0], curve[1], curve[2], curve[3], curve[4], curve[5])?;
                }
                self.line(args[curve_end], args[curve_end + 1])?;
            }
            25 => {
                if args.len() < 8 || !(args.len() - 6).is_multiple_of(2) {
                    return Err(FontError::GlyphOutline("rlinecurve arity"));
                }
                let line_end = args.len() - 6;
                for pair in args[..line_end].as_chunks::<2>().0 {
                    self.line(pair[0], pair[1])?;
                }
                let curve = &args[line_end..];
                self.curve(curve[0], curve[1], curve[2], curve[3], curve[4], curve[5])?;
            }
            26 => {
                let (first_dx, groups) = if args.len() % 4 == 1 {
                    (args[0], &args[1..])
                } else {
                    (0.0, &args[..])
                };
                if groups.is_empty() || groups.len() % 4 != 0 {
                    return Err(FontError::GlyphOutline("vvcurveto arity"));
                }
                let mut dx1 = first_dx;
                for group in groups.as_chunks::<4>().0 {
                    self.curve(dx1, group[0], group[1], group[2], 0.0, group[3])?;
                    dx1 = 0.0;
                }
            }
            27 => {
                let (first_dy, groups) = if args.len() % 4 == 1 {
                    (args[0], &args[1..])
                } else {
                    (0.0, &args[..])
                };
                if groups.is_empty() || groups.len() % 4 != 0 {
                    return Err(FontError::GlyphOutline("hhcurveto arity"));
                }
                let mut dy1 = first_dy;
                for group in groups.as_chunks::<4>().0 {
                    self.curve(group[0], dy1, group[1], group[2], group[3], 0.0)?;
                    dy1 = 0.0;
                }
            }
            30 | 31 => self.alternating_curves(operator, &args)?,
            _ => return Err(FontError::Unsupported("CFF path operator")),
        }
        Ok(())
    }

    fn alternating_curves(&mut self, operator: u8, args: &[f32]) -> Result<(), FontError> {
        let mut index = 0usize;
        let mut vertical_start = operator == 30;
        if args.is_empty() {
            return Err(FontError::GlyphOutline("alternating curve arity"));
        }
        while index < args.len() {
            let remaining = args.len() - index;
            if remaining < 4 {
                return Err(FontError::GlyphOutline("alternating curve arity"));
            }
            let fifth = if remaining == 5 {
                Some(args[index + 4])
            } else {
                None
            };
            let a = args[index];
            let b = args[index + 1];
            let c = args[index + 2];
            let d = args[index + 3];
            if vertical_start {
                let dx_end = d;
                let dy_end = fifth.unwrap_or(0.0);
                self.curve(0.0, a, b, c, dx_end, dy_end)?;
            } else {
                let dx_end = fifth.unwrap_or(0.0);
                let dy_end = d;
                self.curve(a, 0.0, b, c, dx_end, dy_end)?;
            }
            index += if fifth.is_some() { 5 } else { 4 };
            vertical_start = !vertical_start;
            if remaining == 5 && index != args.len() {
                return Err(FontError::GlyphOutline(
                    "alternating curve trailing operands",
                ));
            }
        }
        Ok(())
    }

    fn escaped(&mut self, second: u8) -> Result<(), FontError> {
        let args = std::mem::take(&mut self.stack);
        match second {
            3 => self.push(if args.len() >= 2 && args[0] != 0.0 && args[1] != 0.0 {
                1.0
            } else {
                0.0
            })?,
            4 => self.push(if args.len() >= 2 && (args[0] != 0.0 || args[1] != 0.0) {
                1.0
            } else {
                0.0
            })?,
            5 => self.push(if args.last().copied().unwrap_or(0.0) == 0.0 {
                1.0
            } else {
                0.0
            })?,
            9 => {
                if args.len() != 1 {
                    return Err(FontError::GlyphOutline("abs arity"));
                }
                self.push(args[0].abs())?;
            }
            10 => {
                if args.len() != 2 {
                    return Err(FontError::GlyphOutline("add arity"));
                }
                self.push(args[0] + args[1])?;
            }
            11 => {
                if args.len() != 2 {
                    return Err(FontError::GlyphOutline("sub arity"));
                }
                self.push(args[0] - args[1])?;
            }
            12 => {
                if args.len() != 2 {
                    return Err(FontError::GlyphOutline("div arity"));
                }
                if args[1] == 0.0 {
                    return Err(FontError::GlyphOutline("CFF division by zero"));
                }
                self.push(args[0] / args[1])?;
            }
            14 => {
                if args.len() != 1 {
                    return Err(FontError::GlyphOutline("neg arity"));
                }
                self.push(-args[0])?;
            }
            18 => {}
            20 => {
                if args.len() != 2 {
                    return Err(FontError::GlyphOutline("put arity"));
                }
                let slot = args[1] as i32;
                if !(0..32).contains(&slot) {
                    return Err(FontError::GlyphOutline("put index"));
                }
                self.transient[slot as usize] = args[0];
            }
            21 => {
                if args.len() != 1 {
                    return Err(FontError::GlyphOutline("get arity"));
                }
                let slot = args[0] as i32;
                if !(0..32).contains(&slot) {
                    return Err(FontError::GlyphOutline("get index"));
                }
                self.push(self.transient[slot as usize])?;
            }
            22 => {
                if args.len() != 4 {
                    return Err(FontError::GlyphOutline("ifelse arity"));
                }
                self.push(if args[2] <= args[3] { args[0] } else { args[1] })?;
            }
            23 => self.push(0.5)?,
            24 => {
                if args.len() != 2 {
                    return Err(FontError::GlyphOutline("mul arity"));
                }
                self.push(args[0] * args[1])?;
            }
            26 => {
                if args.len() != 1 {
                    return Err(FontError::GlyphOutline("sqrt arity"));
                }
                if args[0] < 0.0 {
                    return Err(FontError::GlyphOutline("sqrt of negative"));
                }
                self.push(args[0].sqrt())?;
            }
            27 => {
                if args.is_empty() {
                    return Err(FontError::GlyphOutline("dup arity"));
                }
                let last = args[args.len() - 1];
                self.push(last)?;
                self.push(last)?;
            }
            28 => {
                if args.len() != 2 {
                    return Err(FontError::GlyphOutline("exch arity"));
                }
                self.push(args[1])?;
                self.push(args[0])?;
            }
            29 => {
                if args.len() != 2 {
                    return Err(FontError::GlyphOutline("index arity"));
                }
                let depth = args[1] as i32;
                if depth < 0 {
                    return Err(FontError::GlyphOutline("index range"));
                }
                let pos = args.len().saturating_sub(2 + depth as usize);
                let value = args.get(pos).copied().unwrap_or(0.0);
                self.push(value)?;
            }
            30 => {
                if args.len() < 2 {
                    return Err(FontError::GlyphOutline("roll arity"));
                }
                let count = args[args.len() - 2] as i32;
                let shift = args[args.len() - 1] as i32;
                if !(1..=32).contains(&count) {
                    return Err(FontError::GlyphOutline("roll count"));
                }
                let count = count as usize;
                if args.len() < count + 2 {
                    return Err(FontError::GlyphOutline("roll arity"));
                }
                let values_start = args.len() - 2 - count;
                let mut values: Vec<f32> = args[values_start..values_start + count].to_vec();
                let shift = shift.rem_euclid(count as i32) as usize;
                values.rotate_right(shift);
                for value in values {
                    self.push(value)?;
                }
            }
            34 => {
                if args.len() != 7 {
                    return Err(FontError::GlyphOutline("hflex arity"));
                }
                self.curve(args[0], 0.0, args[1], args[2], args[3], 0.0)?;
                self.curve(args[4], 0.0, args[5], -args[2], args[6], 0.0)?;
            }
            35 => {
                if args.len() != 13 {
                    return Err(FontError::GlyphOutline("flex arity"));
                }
                self.curve(args[0], args[1], args[2], args[3], args[4], args[5])?;
                self.curve(args[6], args[7], args[8], args[9], args[10], args[11])?;
            }
            36 => {
                if args.len() != 9 {
                    return Err(FontError::GlyphOutline("hflex1 arity"));
                }
                let dy6 = -(args[1] + args[3] + args[7]);
                self.curve(args[0], args[1], args[2], args[3], args[4], 0.0)?;
                self.curve(args[5], 0.0, args[6], args[7], args[8], dy6)?;
            }
            37 => {
                if args.len() != 11 {
                    return Err(FontError::GlyphOutline("flex1 arity"));
                }
                let dx_sum = args[0] + args[2] + args[4] + args[6] + args[8];
                let dy_sum = args[1] + args[3] + args[5] + args[7] + args[9];
                let (dx6, dy6) = if dx_sum.abs() > dy_sum.abs() {
                    (args[10], -dy_sum)
                } else {
                    (-dx_sum, args[10])
                };
                self.curve(args[0], args[1], args[2], args[3], args[4], args[5])?;
                self.curve(args[6], args[7], args[8], args[9], dx6, dy6)?;
            }
            _ => return Err(FontError::Unsupported("CFF escaped operator")),
        }
        Ok(())
    }

    fn run(
        &mut self,
        program: &[u8],
        local_subrs: &[Program],
        global_subrs: &[Program],
        depth: usize,
    ) -> Result<Control, FontError> {
        if depth > MAX_SUBR_DEPTH {
            return Err(FontError::GlyphOutline("CFF subroutine depth limit"));
        }
        let mut index = 0usize;
        while index < program.len() && !self.finished {
            let byte = program[index];
            index += 1;
            match byte {
                32..=246 => self.push(f32::from(byte) - 139.0)?,
                247..=250 => {
                    if index >= program.len() {
                        return Err(FontError::GlyphOutline("CFF number truncated"));
                    }
                    let value = (i32::from(byte) - 247) * 256 + i32::from(program[index]) + 108;
                    index += 1;
                    self.push(value as f32)?;
                }
                251..=254 => {
                    if index >= program.len() {
                        return Err(FontError::GlyphOutline("CFF number truncated"));
                    }
                    let value = -(i32::from(byte) - 251) * 256 - i32::from(program[index]) - 108;
                    index += 1;
                    self.push(value as f32)?;
                }
                28 => {
                    if index + 2 > program.len() {
                        return Err(FontError::GlyphOutline("CFF number truncated"));
                    }
                    let value = i16::from_be_bytes([program[index], program[index + 1]]);
                    index += 2;
                    self.push(f32::from(value))?;
                }
                255 => {
                    if index + 4 > program.len() {
                        return Err(FontError::GlyphOutline("CFF number truncated"));
                    }
                    let raw = i32::from_be_bytes([
                        program[index],
                        program[index + 1],
                        program[index + 2],
                        program[index + 3],
                    ]);
                    index += 4;
                    self.push(raw as f32 / 65536.0)?;
                }
                1 | 3 | 18 | 23 => {
                    self.handle_width_stems(false);
                    self.hints = self.hints.saturating_add(self.stack.len() / 2);
                    self.stack.clear();
                    self.bump()?;
                }
                19 | 20 => {
                    self.handle_width_stems(false);
                    self.hints = self.hints.saturating_add(self.stack.len() / 2);
                    self.stack.clear();
                    let mask_bytes = self.hints.div_ceil(8);
                    index = index
                        .checked_add(mask_bytes)
                        .ok_or(FontError::GlyphOutline("CFF hintmask overflow"))?;
                    if index > program.len() {
                        return Err(FontError::GlyphOutline("CFF hintmask truncated"));
                    }
                    self.bump()?;
                }
                4 | 21 | 22 => {
                    self.moveto(byte)?;
                    self.bump()?;
                }
                5 | 6 | 7 | 8 | 24 | 25 | 26 | 27 | 30 | 31 => {
                    self.path_operator(byte)?;
                    self.bump()?;
                }
                10 | 29 => {
                    let subr_index = self.pop() as i32;
                    let subrs = if byte == 10 {
                        local_subrs
                    } else {
                        global_subrs
                    };
                    let bias = subr_bias(subrs.len());
                    let target = subr_index + bias;
                    if target < 0 {
                        return Err(FontError::GlyphOutline("CFF negative subroutine index"));
                    }
                    let subroutine = subrs
                        .get(target as usize)
                        .ok_or(FontError::GlyphOutline("CFF subroutine out of range"))?;
                    self.bump()?;
                    let control = self.run(subroutine, local_subrs, global_subrs, depth + 1)?;
                    if control == Control::End && !self.finished {
                        // A subroutine that ran out of bytes behaves like return.
                    } else if control == Control::End {
                        return Ok(Control::End);
                    }
                }
                11 => return Ok(Control::Return),
                14 => {
                    self.handle_width_endchar();
                    self.finished = true;
                    self.bump()?;
                    return Ok(Control::End);
                }
                12 => {
                    if index >= program.len() {
                        return Err(FontError::GlyphOutline("CFF escape truncated"));
                    }
                    let second = program[index];
                    index += 1;
                    self.escaped(second)?;
                    self.bump()?;
                }
                _ => return Err(FontError::Unsupported("CFF Type 2 operator")),
            }
        }
        Ok(Control::End)
    }
}

fn subr_bias(count: usize) -> i32 {
    if count < 1240 {
        107
    } else if count < 33_900 {
        1131
    } else {
        32_768
    }
}
