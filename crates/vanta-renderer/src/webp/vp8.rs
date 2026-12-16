//! First-party VP8 key-frame decoder (RFC 6386) for WebP lossy images.
//!
//! The decoder handles intra key frames: segmentation, loop-filter header,
//! token probability updates, all intra prediction modes, coefficient
//! decoding, inverse transforms, in-loop filtering, and YUV output. All
//! allocations and loop counts are bounded by the input dimensions checked
//! against [`ImageLimits`].

use super::tables::{
    AC_QLOOKUP, COEFF_UPDATE_PROBS, DC_QLOOKUP, DEFAULT_COEFF_PROBS, KF_BMODE_PROBS,
};
use crate::image::{ImageError, ImageLimits};

const NB: [u8; 17] = [0, 1, 2, 3, 6, 4, 5, 6, 6, 6, 6, 6, 6, 6, 6, 7, 0];
const ZIGZAG: [usize; 16] = [0, 1, 4, 8, 5, 2, 3, 6, 9, 12, 13, 10, 7, 11, 14, 15];
const CAT_PROBS: [&[u8]; 4] = [
    &[173, 148, 140],
    &[176, 155, 140, 135],
    &[180, 157, 141, 134, 130],
    &[254, 254, 243, 230, 196, 177, 153, 140, 133, 130, 129],
];

const Y_MODE_TREE_PROBS: [u8; 4] = [145, 156, 163, 128];
const UV_MODE_TREE_PROBS: [u8; 3] = [142, 114, 183];

/// Raw YUV420 frame produced by the VP8 decoder.
pub(crate) struct YuvFrame {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) y: Vec<u8>,
    pub(crate) u: Vec<u8>,
    pub(crate) v: Vec<u8>,
    pub(crate) y_stride: usize,
    pub(crate) uv_stride: usize,
}

struct BoolDecoder<'a> {
    data: &'a [u8],
    pos: usize,
    value: u32,
    range: u32,
    count: i32,
    overread: usize,
}

impl<'a> BoolDecoder<'a> {
    fn new(data: &'a [u8]) -> Result<Self, ImageError> {
        if data.len() < 2 {
            return Err(ImageError::Truncated("VP8 boolean partition"));
        }
        let value = (u32::from(data[0]) << 8) | u32::from(data[1]);
        Ok(Self {
            data,
            pos: 2,
            value,
            range: 255,
            count: 0,
            overread: 0,
        })
    }

    fn read_bool(&mut self, prob: u8) -> Result<bool, ImageError> {
        let split = 1 + (((self.range - 1) * u32::from(prob)) >> 8);
        let bigsplit = split << 8;
        let bit = if self.value >= bigsplit {
            self.range -= split;
            self.value -= bigsplit;
            true
        } else {
            self.range = split;
            false
        };
        while self.range < 128 {
            self.range <<= 1;
            self.value <<= 1;
            self.count += 1;
            if self.count == 8 {
                self.count = 0;
                if let Some(&byte) = self.data.get(self.pos) {
                    self.value |= u32::from(byte);
                    self.pos += 1;
                } else {
                    self.overread += 1;
                    if self.overread > 64 {
                        return Err(ImageError::Truncated("VP8 boolean partition"));
                    }
                }
            }
        }
        Ok(bit)
    }

    fn flag(&mut self) -> Result<bool, ImageError> {
        self.read_bool(128)
    }

    fn literal(&mut self, bits: u8) -> Result<u32, ImageError> {
        let mut value = 0u32;
        for _ in 0..bits {
            value = (value << 1) | u32::from(self.read_bool(128)?);
        }
        Ok(value)
    }

    fn signed(&mut self, bits: u8) -> Result<i32, ImageError> {
        let value = self.literal(bits)? as i32;
        Ok(if self.flag()? { -value } else { value })
    }

    fn optional_signed(&mut self, bits: u8) -> Result<i32, ImageError> {
        if self.flag()? {
            self.signed(bits)
        } else {
            Ok(0)
        }
    }
}

#[derive(Clone, Copy)]
struct SegmentHeader {
    enabled: bool,
    update_map: bool,
    absolute: bool,
    quant: [i32; 4],
    filter: [i32; 4],
    probs: [u8; 3],
}

#[derive(Clone)]
struct FrameHeader {
    segment: SegmentHeader,
    filter_simple: bool,
    filter_level: i32,
    sharpness: i32,
    use_lf_delta: bool,
    ref_lf_delta: [i32; 4],
    mode_lf_delta: [i32; 4],
    num_parts: usize,
    y_ac_qi: i32,
    y_dc_delta: i32,
    y2_dc_delta: i32,
    y2_ac_delta: i32,
    uv_dc_delta: i32,
    uv_ac_delta: i32,
    coeff_probs: [u8; 1056],
    use_skip: bool,
    skip_prob: u8,
}

#[derive(Debug, Clone, Copy, Default)]
struct Quant {
    y1_dc: i32,
    y1_ac: i32,
    y2_dc: i32,
    y2_ac: i32,
    uv_dc: i32,
    uv_ac: i32,
}

impl FrameHeader {
    fn quant_for(&self, segment: usize) -> Quant {
        let base = if self.segment.enabled {
            if self.segment.absolute {
                self.segment.quant[segment]
            } else {
                self.y_ac_qi + self.segment.quant[segment]
            }
        } else {
            self.y_ac_qi
        };
        let q = |value: i32, low: i32, high: i32| value.clamp(low, high) as usize;
        let dc = |index: usize| i32::from(DC_QLOOKUP[index]);
        let ac = |index: usize| i32::from(AC_QLOOKUP[index]);
        Quant {
            y1_dc: dc(q(base + self.y_dc_delta, 0, 127)),
            y1_ac: ac(q(base, 0, 127)),
            y2_dc: dc(q(base + self.y2_dc_delta, 0, 127)) * 2,
            y2_ac: ((ac(q(base + self.y2_ac_delta, 0, 127)) * 101581) >> 16).max(8),
            uv_dc: dc(q(base + self.uv_dc_delta, 0, 117)),
            uv_ac: ac(q(base + self.uv_ac_delta, 0, 127)),
        }
    }
}

fn parse_frame_header(br: &mut BoolDecoder<'_>) -> Result<FrameHeader, ImageError> {
    // Color space and clamping bits.
    let _ = br.flag()?;
    let _ = br.flag()?;

    let seg_enabled = br.flag()?;
    let mut segment = SegmentHeader {
        enabled: seg_enabled,
        update_map: false,
        absolute: false,
        quant: [0; 4],
        filter: [0; 4],
        probs: [255; 3],
    };
    if seg_enabled {
        segment.update_map = br.flag()?;
        if br.flag()? {
            segment.absolute = br.flag()?;
            for slot in &mut segment.quant {
                *slot = br.optional_signed(7)?;
            }
            for slot in &mut segment.filter {
                *slot = br.optional_signed(6)?;
            }
        }
        if segment.update_map {
            for prob in &mut segment.probs {
                if br.flag()? {
                    *prob = br.literal(8)? as u8;
                }
            }
        }
    }

    let filter_simple = br.flag()?;
    let filter_level = br.literal(6)? as i32;
    let sharpness = br.literal(3)? as i32;
    let use_lf_delta = br.flag()?;
    let mut ref_lf_delta = [0i32; 4];
    let mut mode_lf_delta = [0i32; 4];
    if use_lf_delta && br.flag()? {
        for slot in &mut ref_lf_delta {
            *slot = br.optional_signed(6)?;
        }
        for slot in &mut mode_lf_delta {
            *slot = br.optional_signed(6)?;
        }
    }

    let num_parts = 1usize << br.literal(2)?;
    if num_parts > 8 {
        return Err(ImageError::InvalidHeader("VP8 partition count"));
    }
    let y_ac_qi = br.literal(7)? as i32;
    let y_dc_delta = br.optional_signed(4)?;
    let y2_dc_delta = br.optional_signed(4)?;
    let y2_ac_delta = br.optional_signed(4)?;
    let uv_dc_delta = br.optional_signed(4)?;
    let uv_ac_delta = br.optional_signed(4)?;
    let _refresh_entropy = br.flag()?;

    let mut coeff_probs = [0u8; 1056];
    for index in 0..1056 {
        let prob = DEFAULT_COEFF_PROBS[index];
        let update_prob = COEFF_UPDATE_PROBS[index];
        coeff_probs[index] = if br.read_bool(update_prob)? {
            br.literal(8)? as u8
        } else {
            prob
        };
    }
    let use_skip = br.flag()?;
    let skip_prob = if use_skip { br.literal(8)? as u8 } else { 0 };

    let header = FrameHeader {
        segment,
        filter_simple,
        filter_level,
        sharpness,
        use_lf_delta,
        ref_lf_delta,
        mode_lf_delta,
        num_parts,
        y_ac_qi,
        y_dc_delta,
        y2_dc_delta,
        y2_ac_delta,
        uv_dc_delta,
        uv_ac_delta,
        coeff_probs,
        use_skip,
        skip_prob,
    };
    Ok(header)
}

#[derive(Clone, Copy, Default)]
struct MbInfo {
    segment: usize,
    skip: bool,
    is_i4x4: bool,
    y_mode: u8,
    b_modes: [u8; 16],
    uv_mode: u8,
}

#[allow(clippy::field_reassign_with_default)]
fn parse_modes_row(
    part0: &mut BoolDecoder<'_>,
    header: &FrameHeader,
    mb_width: usize,
    above_bmode: &mut [u8],
    row_modes: &mut [MbInfo],
) -> Result<(), ImageError> {
    let mut left_bmode = [0u8; 4];
    for mbx in 0..mb_width {
        let segment = if header.segment.enabled && header.segment.update_map {
            if !part0.read_bool(header.segment.probs[0])? {
                usize::from(part0.read_bool(header.segment.probs[1])?)
            } else {
                2 + usize::from(part0.read_bool(header.segment.probs[2])?)
            }
        } else {
            0
        };
        let skip = if header.use_skip {
            part0.read_bool(header.skip_prob)?
        } else {
            false
        };
        let mut info = MbInfo {
            segment,
            skip,
            ..MbInfo::default()
        };
        let _ = skip;
        if false {
            part0.read_bool(header.skip_prob)?
        } else {
            false
        };
        // Luma mode tree (libwebp convention: DC=0, TM=1, VE=2, HE=3).
        info.is_i4x4 = !part0.read_bool(Y_MODE_TREE_PROBS[0])?;
        if !info.is_i4x4 {
            let ymode = if part0.read_bool(Y_MODE_TREE_PROBS[1])? {
                if part0.read_bool(Y_MODE_TREE_PROBS[3])? {
                    1
                } else {
                    3
                }
            } else if part0.read_bool(Y_MODE_TREE_PROBS[2])? {
                2
            } else {
                0
            };
            info.y_mode = ymode;
            for slot in above_bmode[mbx * 4..mbx * 4 + 4].iter_mut() {
                *slot = ymode;
            }
            left_bmode = [ymode; 4];
        } else {
            for y in 0..4 {
                let mut mode = left_bmode[y];
                for x in 0..4 {
                    let above = usize::from(above_bmode[mbx * 4 + x]);
                    let left = usize::from(mode);
                    let probs = &KF_BMODE_PROBS[(above * 10 + left) * 9..][..9];
                    mode = if !part0.read_bool(probs[0])? {
                        0
                    } else if !part0.read_bool(probs[1])? {
                        1
                    } else if !part0.read_bool(probs[2])? {
                        2
                    } else if !part0.read_bool(probs[3])? {
                        if !part0.read_bool(probs[4])? {
                            3
                        } else if !part0.read_bool(probs[5])? {
                            4
                        } else {
                            5
                        }
                    } else if !part0.read_bool(probs[6])? {
                        6
                    } else if !part0.read_bool(probs[7])? {
                        7
                    } else if !part0.read_bool(probs[8])? {
                        8
                    } else {
                        9
                    };
                    info.b_modes[y * 4 + x] = mode;
                    above_bmode[mbx * 4 + x] = mode;
                }
                left_bmode[y] = mode;
            }
        }
        info.uv_mode = if !part0.read_bool(UV_MODE_TREE_PROBS[0])? {
            0
        } else if !part0.read_bool(UV_MODE_TREE_PROBS[1])? {
            2
        } else if part0.read_bool(UV_MODE_TREE_PROBS[2])? {
            1
        } else {
            3
        };
        row_modes[mbx] = info;
    }
    Ok(())
}

fn get_large_value(br: &mut BoolDecoder<'_>, p: &[u8; 11]) -> Result<i32, ImageError> {
    if !br.read_bool(p[3])? {
        if !br.read_bool(p[4])? {
            Ok(2)
        } else {
            Ok(3 + i32::from(br.read_bool(p[5])?))
        }
    } else if !br.read_bool(p[6])? {
        if !br.read_bool(p[7])? {
            Ok(5 + i32::from(br.read_bool(159)?))
        } else {
            Ok(7 + 2 * i32::from(br.read_bool(165)?) + i32::from(br.read_bool(145)?))
        }
    } else {
        let bit1 = i32::from(br.read_bool(p[8])?);
        let bit0 = i32::from(br.read_bool(p[9 + bit1 as usize])?);
        let cat = (2 * bit1 + bit0) as usize;
        let mut extra = 0i32;
        for &prob in CAT_PROBS[cat] {
            extra = (extra << 1) | i32::from(br.read_bool(prob)?);
        }
        Ok(3 + (8 << cat) + extra)
    }
}

/// Decodes one 4x4 coefficient block. Returns the scan position after the
/// last non-zero coefficient (as in libwebp), or `first` when all are zero.
#[allow(clippy::too_many_arguments)]
fn get_coeffs(
    br: &mut BoolDecoder<'_>,
    out: &mut [i32; 16],
    probs: &[u8; 1056],
    btype: usize,
    first: usize,
    ctx: usize,
    q_dc: i32,
    q_ac: i32,
) -> Result<usize, ImageError> {
    let mut n = first;
    let mut p = [0u8; 11];
    let base = ((btype * 8 + usize::from(NB[first])) * 3 + ctx) * 11;
    p.copy_from_slice(&probs[base..base + 11]);
    while n < 16 {
        if !br.read_bool(p[0])? {
            return Ok(n);
        }
        loop {
            if br.read_bool(p[1])? {
                break;
            }
            n += 1;
            if n == 16 {
                return Ok(16);
            }
            let b = ((btype * 8 + usize::from(NB[n])) * 3) * 11;
            p.copy_from_slice(&probs[b..b + 11]);
        }
        let value = if !br.read_bool(p[2])? {
            1
        } else {
            get_large_value(br, &p)?
        };
        let next_pos = (n + 1).min(16);
        let b = ((btype * 8 + usize::from(NB[next_pos])) * 3) * 11;
        let next_ctx = if value == 1 { 1 } else { 2 };
        p.copy_from_slice(&probs[b + next_ctx * 11..b + next_ctx * 11 + 11]);
        let signed = if br.flag()? { -value } else { value };
        let q = if n == 0 { q_dc } else { q_ac };
        out[ZIGZAG[n]] = signed * q;
        n += 1;
    }
    Ok(16)
}

fn iwht4x4(input: &[i32; 16], out: &mut [i32; 16]) {
    let mut tmp = [0i32; 16];
    for c in 0..4 {
        let a = input[c] + input[12 + c];
        let b = input[4 + c] + input[8 + c];
        let c1 = input[4 + c] - input[8 + c];
        let d = input[c] - input[12 + c];
        tmp[c] = a + b;
        tmp[4 + c] = c1 + d;
        tmp[8 + c] = a - b;
        tmp[12 + c] = d - c1;
    }
    for r in 0..4 {
        let o = r * 4;
        let dc = tmp[o] + 3;
        let a = dc + tmp[o + 3];
        let b = tmp[o + 1] + tmp[o + 2];
        let c = tmp[o + 1] - tmp[o + 2];
        let d = dc - tmp[o + 3];
        out[o] = (a + b) >> 3;
        out[o + 1] = (c + d) >> 3;
        out[o + 2] = (a - b) >> 3;
        out[o + 3] = (d - c) >> 3;
    }
}

fn idct4x4_add(input: &[i32; 16], dst: &mut [u8], stride: usize, x0: usize, y0: usize) {
    const C1: i64 = 20091;
    const C2: i64 = 35468;
    let mut tmp = [0i64; 16];
    for c in 0..4 {
        let i0 = i64::from(input[c]);
        let i1 = i64::from(input[4 + c]);
        let i2 = i64::from(input[8 + c]);
        let i3 = i64::from(input[12 + c]);
        let a1 = i0 + i2;
        let b1 = i0 - i2;
        let t1 = (i1 * C2) >> 16;
        let t2 = i3 + ((i3 * C1) >> 16);
        let c1 = t1 - t2;
        let t1 = i1 + ((i1 * C1) >> 16);
        let t2 = (i3 * C2) >> 16;
        let d1 = t1 + t2;
        tmp[c] = a1 + d1;
        tmp[4 + c] = b1 + c1;
        tmp[8 + c] = b1 - c1;
        tmp[12 + c] = a1 - d1;
    }
    for r in 0..4 {
        let o = r * 4;
        let a1 = tmp[o] + tmp[o + 2];
        let b1 = tmp[o] - tmp[o + 2];
        let t1 = (tmp[o + 1] * C2) >> 16;
        let t2 = tmp[o + 3] + ((tmp[o + 3] * C1) >> 16);
        let c1 = t1 - t2;
        let t1 = tmp[o + 1] + ((tmp[o + 1] * C1) >> 16);
        let t2 = (tmp[o + 3] * C2) >> 16;
        let d1 = t1 + t2;
        let vals = [
            (a1 + d1 + 4) >> 3,
            (b1 + c1 + 4) >> 3,
            (b1 - c1 + 4) >> 3,
            (a1 - d1 + 4) >> 3,
        ];
        let row = (y0 + r) * stride + x0;
        for (c, value) in vals.iter().enumerate() {
            let index = row + c;
            if let Some(pixel) = dst.get_mut(index) {
                *pixel = (i64::from(*pixel) + value).clamp(0, 255) as u8;
            }
        }
    }
}

fn avg2(a: u8, b: u8) -> u8 {
    ((u16::from(a) + u16::from(b) + 1) >> 1) as u8
}

fn avg3(a: u8, b: u8, c: u8) -> u8 {
    ((u16::from(a) + 2 * u16::from(b) + u16::from(c) + 2) >> 2) as u8
}

fn predict_16x16(plane: &mut [u8], stride: usize, x0: usize, y0: usize, mode: u8) {
    let has_top = y0 > 0;
    let has_left = x0 > 0;
    let size = 16usize;
    match mode {
        0 => {
            // DC prediction with the standard unavailable-edge rules.
            let mut sum = 0u32;
            let mut count = 0u32;
            if has_top {
                for x in 0..size {
                    sum += u32::from(plane[(y0 - 1) * stride + x0 + x]);
                }
                count += size as u32;
            }
            if has_left {
                for y in 0..size {
                    sum += u32::from(plane[(y0 + y) * stride + x0 - 1]);
                }
                count += size as u32;
            }
            let dc = (sum + (count >> 1))
                .checked_div(count)
                .map_or(128, |value| value as u8);
            for y in 0..size {
                plane[(y0 + y) * stride + x0..(y0 + y) * stride + x0 + size].fill(dc);
            }
        }
        2 => {
            // Vertical.
            for y in 0..size {
                for x in 0..size {
                    plane[(y0 + y) * stride + x0 + x] = if has_top {
                        plane[(y0 - 1) * stride + x0 + x]
                    } else {
                        127
                    };
                }
            }
        }
        3 => {
            // Horizontal.
            for y in 0..size {
                let left = if has_left {
                    plane[(y0 + y) * stride + x0 - 1]
                } else {
                    129
                };
                plane[(y0 + y) * stride + x0..(y0 + y) * stride + x0 + size].fill(left);
            }
        }
        _ => {
            // True motion.
            let corner = if has_top && has_left {
                i32::from(plane[(y0 - 1) * stride + x0 - 1])
            } else if has_top {
                127
            } else if has_left {
                129
            } else {
                127
            };
            for y in 0..size {
                let left = if has_left {
                    i32::from(plane[(y0 + y) * stride + x0 - 1])
                } else {
                    129
                };
                for x in 0..size {
                    let top = if has_top {
                        i32::from(plane[(y0 - 1) * stride + x0 + x])
                    } else {
                        127
                    };
                    plane[(y0 + y) * stride + x0 + x] = (left + top - corner).clamp(0, 255) as u8;
                }
            }
        }
    }
}

fn predict_8x8(plane: &mut [u8], stride: usize, x0: usize, y0: usize, mode: u8) {
    let has_top = y0 > 0;
    let has_left = x0 > 0;
    let size = 8usize;
    match mode {
        0 => {
            let mut sum = 0u32;
            let mut count = 0u32;
            if has_top {
                for x in 0..size {
                    sum += u32::from(plane[(y0 - 1) * stride + x0 + x]);
                }
                count += size as u32;
            }
            if has_left {
                for y in 0..size {
                    sum += u32::from(plane[(y0 + y) * stride + x0 - 1]);
                }
                count += size as u32;
            }
            let dc = (sum + (count >> 1))
                .checked_div(count)
                .map_or(128, |value| value as u8);
            for y in 0..size {
                plane[(y0 + y) * stride + x0..(y0 + y) * stride + x0 + size].fill(dc);
            }
        }
        2 => {
            for y in 0..size {
                for x in 0..size {
                    plane[(y0 + y) * stride + x0 + x] = if has_top {
                        plane[(y0 - 1) * stride + x0 + x]
                    } else {
                        127
                    };
                }
            }
        }
        3 => {
            for y in 0..size {
                let left = if has_left {
                    plane[(y0 + y) * stride + x0 - 1]
                } else {
                    129
                };
                plane[(y0 + y) * stride + x0..(y0 + y) * stride + x0 + size].fill(left);
            }
        }
        _ => {
            let corner = if has_top && has_left {
                i32::from(plane[(y0 - 1) * stride + x0 - 1])
            } else if has_top {
                127
            } else if has_left {
                129
            } else {
                127
            };
            for y in 0..size {
                let left = if has_left {
                    i32::from(plane[(y0 + y) * stride + x0 - 1])
                } else {
                    129
                };
                for x in 0..size {
                    let top = if has_top {
                        i32::from(plane[(y0 - 1) * stride + x0 + x])
                    } else {
                        127
                    };
                    plane[(y0 + y) * stride + x0 + x] = (left + top - corner).clamp(0, 255) as u8;
                }
            }
        }
    }
}

/// 4x4 luma prediction. `mode` uses the libwebp/RFC bitstream numbering
/// (0=DC, 1=TM, 2=VE, 3=HE, 4=RD, 5=VR, 6=LD, 7=VL, 8=HD, 9=HU).
fn predict_4x4(
    plane: &mut [u8],
    stride: usize,
    x0: usize,
    y0: usize,
    mode: u8,
    plane_width: usize,
) {
    let has_top = y0 > 0;
    let has_left = x0 > 0;
    let top_missing = 127u8;
    let left_missing = 129u8;
    let mut a = [top_missing; 8];
    if has_top {
        let mb_x0 = x0 & !15usize;
        let mb_y0 = y0 & !15usize;
        let right_column = x0 == mb_x0 + 12;
        if right_column {
            // Subblocks 3, 7, 11 and 15 (the right-edge subblocks of a
            // macroblock) share the four extra top-right samples from the row
            // above the macroblock, as required by RFC 6386 section 12.4.
            for (i, slot) in a.iter_mut().take(4).enumerate() {
                *slot = if x0 + i < plane_width {
                    plane[(y0 - 1) * stride + x0 + i]
                } else {
                    let last = plane_width.saturating_sub(1).max(mb_x0);
                    plane[(y0 - 1) * stride + last.min(mb_x0 + 15)]
                };
            }
            if mb_y0 > 0 {
                for (i, slot) in a.iter_mut().enumerate().skip(4) {
                    let col = mb_x0 + 16 + (i - 4);
                    *slot = if col < plane_width {
                        plane[(mb_y0 - 1) * stride + col]
                    } else {
                        let last = plane_width.saturating_sub(1).max(mb_x0);
                        plane[(mb_y0 - 1) * stride + last.min(mb_x0 + 15)]
                    };
                }
            }
        } else {
            for (i, slot) in a.iter_mut().take(4).enumerate() {
                *slot = plane[(y0 - 1) * stride + x0 + i];
            }
            let a3 = plane[(y0 - 1) * stride + x0 + 3];
            for (i, slot) in a.iter_mut().enumerate().skip(4) {
                *slot = if x0 + i < plane_width {
                    plane[(y0 - 1) * stride + x0 + i]
                } else {
                    a3
                };
            }
        }
    }
    let mut left = [left_missing; 4];
    if has_left {
        for (i, slot) in left.iter_mut().enumerate() {
            *slot = plane[(y0 + i) * stride + x0 - 1];
        }
    }
    let corner = if has_top && has_left {
        plane[(y0 - 1) * stride + x0 - 1]
    } else if has_top {
        left_missing
    } else {
        top_missing
    };

    let mut blk = [[0u8; 4]; 4];
    match mode {
        0 => {
            let sum: u32 = a[..4]
                .iter()
                .chain(left.iter())
                .map(|&v| u32::from(v))
                .sum();
            let dc = ((sum + 4) >> 3) as u8;
            blk = [[dc; 4]; 4];
        }
        1 => {
            for r in 0..4 {
                for c in 0..4 {
                    blk[r][c] = (i32::from(left[r]) + i32::from(a[c]) - i32::from(corner))
                        .clamp(0, 255) as u8;
                }
            }
        }
        2 => {
            let values = [
                avg3(corner, a[0], a[1]),
                avg3(a[0], a[1], a[2]),
                avg3(a[1], a[2], a[3]),
                avg3(a[2], a[3], a[4]),
            ];
            blk = [values; 4];
        }
        3 => {
            let values = [
                avg3(corner, left[0], left[1]),
                avg3(left[0], left[1], left[2]),
                avg3(left[1], left[2], left[3]),
                avg3(left[2], left[3], left[3]),
            ];
            for r in 0..4 {
                blk[r] = [values[r]; 4];
            }
        }
        6 => {
            // Down-left: uses top samples.
            let d = [
                avg3(a[0], a[1], a[2]),
                avg3(a[1], a[2], a[3]),
                avg3(a[2], a[3], a[4]),
                avg3(a[3], a[4], a[5]),
                avg3(a[4], a[5], a[6]),
                avg3(a[5], a[6], a[7]),
                avg3(a[6], a[7], a[7]),
            ];
            for r in 0..4 {
                blk[r].copy_from_slice(&d[r..r + 4]);
            }
        }
        4 => {
            // Down-right.
            let i = left[0];
            let j = left[1];
            let k = left[2];
            let l = left[3];
            let x = corner;
            blk[3][0] = avg3(j, k, l);
            blk[3][1] = avg3(i, j, k);
            blk[2][0] = blk[3][1];
            blk[3][2] = avg3(x, i, j);
            blk[2][1] = blk[3][2];
            blk[1][0] = blk[3][2];
            blk[3][3] = avg3(a[0], x, i);
            blk[2][2] = blk[3][3];
            blk[1][1] = blk[3][3];
            blk[0][0] = blk[3][3];
            blk[2][3] = avg3(a[1], a[0], x);
            blk[1][2] = blk[2][3];
            blk[0][1] = blk[2][3];
            blk[1][3] = avg3(a[2], a[1], a[0]);
            blk[0][2] = blk[1][3];
            blk[0][3] = avg3(a[3], a[2], a[1]);
        }
        5 => {
            // Vertical-right.
            let i = left[0];
            let j = left[1];
            let k = left[2];
            let l = left[3];
            let x = corner;
            let _ = l;
            blk[3][0] = avg3(k, j, i);
            blk[2][0] = avg3(j, i, x);
            blk[3][1] = avg3(i, x, a[0]);
            blk[1][0] = avg3(i, x, a[0]);
            blk[2][1] = avg2(x, a[0]);
            blk[0][0] = avg2(x, a[0]);
            blk[3][2] = avg3(x, a[0], a[1]);
            blk[1][1] = avg3(x, a[0], a[1]);
            blk[2][2] = avg2(a[0], a[1]);
            blk[0][1] = avg2(a[0], a[1]);
            blk[3][3] = avg3(a[0], a[1], a[2]);
            blk[1][2] = avg3(a[0], a[1], a[2]);
            blk[2][3] = avg2(a[1], a[2]);
            blk[0][2] = avg2(a[1], a[2]);
            blk[1][3] = avg3(a[1], a[2], a[3]);
            blk[0][3] = avg2(a[2], a[3]);
        }
        7 => {
            // Vertical-left.
            blk[0][0] = avg2(a[0], a[1]);
            blk[1][0] = avg3(a[0], a[1], a[2]);
            blk[2][0] = avg2(a[1], a[2]);
            blk[0][1] = blk[2][0];
            blk[1][1] = avg3(a[1], a[2], a[3]);
            blk[3][0] = blk[1][1];
            blk[2][1] = avg2(a[2], a[3]);
            blk[0][2] = blk[2][1];
            blk[3][1] = avg3(a[2], a[3], a[4]);
            blk[1][2] = blk[3][1];
            blk[2][2] = avg2(a[3], a[4]);
            blk[0][3] = blk[2][2];
            blk[3][2] = avg3(a[3], a[4], a[5]);
            blk[1][3] = blk[3][2];
            blk[2][3] = avg3(a[4], a[5], a[6]);
            blk[3][3] = avg3(a[5], a[6], a[7]);
        }
        8 => {
            // Horizontal-down.
            let i = left[0];
            let j = left[1];
            let k = left[2];
            let l = left[3];
            let x = corner;
            blk[3][0] = avg2(l, k);
            blk[3][1] = avg3(l, k, j);
            blk[2][0] = avg2(k, j);
            blk[3][2] = avg2(k, j);
            blk[2][1] = avg3(k, j, i);
            blk[3][3] = avg3(k, j, i);
            blk[2][2] = avg2(j, i);
            blk[1][0] = avg2(j, i);
            blk[2][3] = avg3(j, i, x);
            blk[1][1] = avg3(j, i, x);
            blk[1][2] = avg2(i, x);
            blk[0][0] = avg2(i, x);
            blk[1][3] = avg3(i, x, a[0]);
            blk[0][1] = avg3(i, x, a[0]);
            blk[0][2] = avg3(x, a[0], a[1]);
            blk[0][3] = avg3(a[0], a[1], a[2]);
        }
        _ => {
            // Horizontal-up.
            let i = left[0];
            let j = left[1];
            let k = left[2];
            let l = left[3];
            blk[0][0] = avg2(i, j);
            blk[0][1] = avg3(i, j, k);
            blk[0][2] = avg2(j, k);
            blk[1][0] = avg2(j, k);
            blk[0][3] = avg3(j, k, l);
            blk[1][1] = avg3(j, k, l);
            blk[1][2] = avg2(k, l);
            blk[2][0] = avg2(k, l);
            blk[1][3] = avg3(k, l, l);
            blk[2][1] = avg3(k, l, l);
            blk[2][2] = l;
            blk[2][3] = l;
            blk[3][0] = l;
            blk[3][1] = l;
            blk[3][2] = l;
            blk[3][3] = l;
        }
    }
    for (r, row) in blk.iter().enumerate() {
        let row_start = (y0 + r) * stride + x0;
        plane[row_start..row_start + 4].copy_from_slice(row);
    }
}

#[derive(Clone, Copy, Default)]
struct MbResidual {
    luma: [[i32; 16]; 16],
    u: [[i32; 16]; 4],
    v: [[i32; 16]; 4],
    has_y2: bool,
    has_nonzero: bool,
}

#[allow(clippy::too_many_arguments)]
#[allow(clippy::needless_range_loop)]
fn decode_residuals(
    token: &mut BoolDecoder<'_>,
    header: &FrameHeader,
    info: &MbInfo,
    quant: Quant,
    mbx: usize,
    above_y_ac: &mut [u8],
    left_y_ac: &mut [u8; 4],
    above_y_dc: &mut [u8],
    left_y_dc: &mut u8,
    above_u: &mut [u8],
    left_u: &mut [u8; 2],
    above_v: &mut [u8],
    left_v: &mut [u8; 2],
) -> Result<MbResidual, ImageError> {
    let mut residual = MbResidual::default();
    if info.skip {
        for slot in &mut above_y_ac[mbx * 4..mbx * 4 + 4] {
            *slot = 0;
        }
        *left_y_ac = [0; 4];
        for slot in &mut above_u[mbx * 2..mbx * 2 + 2] {
            *slot = 0;
        }
        for slot in &mut above_v[mbx * 2..mbx * 2 + 2] {
            *slot = 0;
        }
        *left_u = [0; 2];
        *left_v = [0; 2];
        if !info.is_i4x4 {
            above_y_dc[mbx] = 0;
            *left_y_dc = 0;
        }
        return Ok(residual);
    }

    let probs = &header.coeff_probs;
    let mut y2 = [0i32; 16];
    if !info.is_i4x4 {
        let ctx = usize::from(above_y_dc[mbx] + *left_y_dc);
        let position = get_coeffs(token, &mut y2, probs, 1, 0, ctx, quant.y2_dc, quant.y2_ac)?;
        let nz = u8::from(position > 0);
        above_y_dc[mbx] = nz;
        *left_y_dc = nz;
        if position > 0 {
            residual.has_y2 = true;
            residual.has_nonzero = true;
            let mut dc_blocks = [0i32; 16];
            iwht4x4(&y2, &mut dc_blocks);
            for block in 0..16 {
                residual.luma[block][0] = dc_blocks[block];
            }
        }
        let first = 1;
        let btype = 0;
        for by in 0..4 {
            for bx in 0..4 {
                let ctx = usize::from(above_y_ac[mbx * 4 + bx] + left_y_ac[by]);
                let index = by * 4 + bx;
                let position = get_coeffs(
                    token,
                    &mut residual.luma[index],
                    probs,
                    btype,
                    first,
                    ctx,
                    quant.y1_dc,
                    quant.y1_ac,
                )?;
                let nz = u8::from(position > first);
                above_y_ac[mbx * 4 + bx] = nz;
                left_y_ac[by] = nz;
                if position > first {
                    residual.has_nonzero = true;
                }
            }
        }
    } else {
        let first = 0;
        let btype = 3;
        for by in 0..4 {
            for bx in 0..4 {
                let ctx = usize::from(above_y_ac[mbx * 4 + bx] + left_y_ac[by]);
                let index = by * 4 + bx;
                let position = get_coeffs(
                    token,
                    &mut residual.luma[index],
                    probs,
                    btype,
                    first,
                    ctx,
                    quant.y1_dc,
                    quant.y1_ac,
                )?;
                let nz = u8::from(position > 0);
                above_y_ac[mbx * 4 + bx] = nz;
                left_y_ac[by] = nz;
                if position > 0 {
                    residual.has_nonzero = true;
                }
            }
        }
    }

    for by in 0..2 {
        for bx in 0..2 {
            let index = by * 2 + bx;
            let ctx = usize::from(above_u[mbx * 2 + bx] + left_u[by]);
            let position = get_coeffs(
                token,
                &mut residual.u[index],
                probs,
                2,
                0,
                ctx,
                quant.uv_dc,
                quant.uv_ac,
            )?;
            let nz = u8::from(position > 0);
            above_u[mbx * 2 + bx] = nz;
            left_u[by] = nz;
            if position > 0 {
                residual.has_nonzero = true;
            }
        }
    }
    for by in 0..2 {
        for bx in 0..2 {
            let index = by * 2 + bx;
            let ctx = usize::from(above_v[mbx * 2 + bx] + left_v[by]);
            let position = get_coeffs(
                token,
                &mut residual.v[index],
                probs,
                2,
                0,
                ctx,
                quant.uv_dc,
                quant.uv_ac,
            )?;
            let nz = u8::from(position > 0);
            above_v[mbx * 2 + bx] = nz;
            left_v[by] = nz;
            if position > 0 {
                residual.has_nonzero = true;
            }
        }
    }
    Ok(residual)
}

fn reconstruct_mb(
    frame: &mut YuvFrame,
    info: &MbInfo,
    residual: &MbResidual,
    mbx: usize,
    mby: usize,
) {
    let y_stride = frame.y_stride;
    let uv_stride = frame.uv_stride;
    let y_x = mbx * 16;
    let y_y = mby * 16;
    if info.is_i4x4 {
        for by in 0..4 {
            for bx in 0..4 {
                let x0 = y_x + bx * 4;
                let y0 = y_y + by * 4;
                predict_4x4(
                    &mut frame.y,
                    y_stride,
                    x0,
                    y0,
                    info.b_modes[by * 4 + bx],
                    frame.width as usize,
                );
                let block = &residual.luma[by * 4 + bx];
                if block.iter().any(|&value| value != 0) {
                    idct4x4_add(block, &mut frame.y, y_stride, x0, y0);
                }
            }
        }
    } else {
        predict_16x16(&mut frame.y, y_stride, y_x, y_y, info.y_mode);
        for by in 0..4 {
            for bx in 0..4 {
                let block = &residual.luma[by * 4 + bx];
                if block.iter().any(|&value| value != 0) {
                    idct4x4_add(block, &mut frame.y, y_stride, y_x + bx * 4, y_y + by * 4);
                }
            }
        }
    }
    let uv_x = mbx * 8;
    let uv_y = mby * 8;
    predict_8x8(&mut frame.u, uv_stride, uv_x, uv_y, info.uv_mode);
    predict_8x8(&mut frame.v, uv_stride, uv_x, uv_y, info.uv_mode);
    for by in 0..2 {
        for bx in 0..2 {
            let index = by * 2 + bx;
            let u = &residual.u[index];
            if u.iter().any(|&value| value != 0) {
                idct4x4_add(u, &mut frame.u, uv_stride, uv_x + bx * 4, uv_y + by * 4);
            }
            let v = &residual.v[index];
            if v.iter().any(|&value| value != 0) {
                idct4x4_add(v, &mut frame.v, uv_stride, uv_x + bx * 4, uv_y + by * 4);
            }
        }
    }
}

fn clip1(value: i32) -> u8 {
    value.clamp(0, 255) as u8
}

fn sclip1(value: i32) -> i32 {
    value.clamp(-128, 127)
}

fn sclip2(value: i32) -> i32 {
    value.clamp(-16, 15)
}

fn needs_filter2(plane: &[u8], index: usize, step: isize, threshold: i32, inner: i32) -> bool {
    let get = |offset: isize| -> i32 {
        let pos = index as isize + step * offset;
        if pos >= 0 {
            plane.get(pos as usize).copied().unwrap_or(128) as i32
        } else {
            0
        }
    };
    let p3 = get(-4);
    let p2 = get(-3);
    let p1 = get(-2);
    let p0 = get(-1);
    let q0 = get(0);
    let q1 = get(1);
    let q2 = get(2);
    let q3 = get(3);
    if 4 * (p0 - q0).abs() + (p1 - q1).abs() > threshold {
        return false;
    }
    (p3 - p2).abs() <= inner
        && (p2 - p1).abs() <= inner
        && (p1 - p0).abs() <= inner
        && (q3 - q2).abs() <= inner
        && (q2 - q1).abs() <= inner
        && (q1 - q0).abs() <= inner
}

fn filter2(plane: &mut [u8], index: usize, step: isize) {
    let get = |plane: &[u8], offset: isize| -> i32 {
        let pos = index as isize + step * offset;
        if pos >= 0 {
            plane.get(pos as usize).copied().unwrap_or(128) as i32
        } else {
            0
        }
    };
    let p1 = get(plane, -2);
    let p0 = get(plane, -1);
    let q0 = get(plane, 0);
    let q1 = get(plane, 1);
    let a = 3 * (q0 - p0) + sclip1(p1 - q1);
    let a1 = sclip2((a + 4) >> 3);
    let a2 = sclip2((a + 3) >> 3);
    let set = |plane: &mut [u8], offset: isize, value: u8| {
        let pos = index as isize + step * offset;
        if pos >= 0
            && let Some(slot) = plane.get_mut(pos as usize)
        {
            *slot = value;
        }
    };
    set(plane, -1, clip1(p0 + a2));
    set(plane, 0, clip1(q0 - a1));
}

fn filter4(plane: &mut [u8], index: usize, step: isize) {
    let get = |plane: &[u8], offset: isize| -> i32 {
        let pos = index as isize + step * offset;
        if pos >= 0 {
            plane.get(pos as usize).copied().unwrap_or(128) as i32
        } else {
            0
        }
    };
    let p1 = get(plane, -2);
    let p0 = get(plane, -1);
    let q0 = get(plane, 0);
    let q1 = get(plane, 1);
    let a = 3 * (q0 - p0);
    let a1 = sclip2((a + 4) >> 3);
    let a2 = sclip2((a + 3) >> 3);
    let a3 = (a1 + 1) >> 1;
    let set = |plane: &mut [u8], offset: isize, value: u8| {
        let pos = index as isize + step * offset;
        if pos >= 0
            && let Some(slot) = plane.get_mut(pos as usize)
        {
            *slot = value;
        }
    };
    set(plane, -2, clip1(p1 + a3));
    set(plane, -1, clip1(p0 + a2));
    set(plane, 0, clip1(q0 - a1));
    set(plane, 1, clip1(q1 - a3));
}

fn filter6(plane: &mut [u8], index: usize, step: isize) {
    let get = |plane: &[u8], offset: isize| -> i32 {
        let pos = index as isize + step * offset;
        if pos >= 0 {
            plane.get(pos as usize).copied().unwrap_or(128) as i32
        } else {
            0
        }
    };
    let p2 = get(plane, -3);
    let p1 = get(plane, -2);
    let p0 = get(plane, -1);
    let q0 = get(plane, 0);
    let q1 = get(plane, 1);
    let q2 = get(plane, 2);
    let a = sclip1(3 * (q0 - p0) + sclip1(p1 - q1));
    let a1 = (27 * a + 63) >> 7;
    let a2 = (18 * a + 63) >> 7;
    let a3 = (9 * a + 63) >> 7;
    let set = |plane: &mut [u8], offset: isize, value: u8| {
        let pos = index as isize + step * offset;
        if pos >= 0
            && let Some(slot) = plane.get_mut(pos as usize)
        {
            *slot = value;
        }
    };
    set(plane, -3, clip1(p2 + a3));
    set(plane, -2, clip1(p1 + a2));
    set(plane, -1, clip1(p0 + a1));
    set(plane, 0, clip1(q0 - a1));
    set(plane, 1, clip1(q1 - a2));
    set(plane, 2, clip1(q2 - a3));
}

fn hev(plane: &[u8], index: usize, step: isize, threshold: i32) -> bool {
    let get = |offset: isize| -> i32 {
        let pos = index as isize + step * offset;
        if pos >= 0 {
            plane.get(pos as usize).copied().unwrap_or(128) as i32
        } else {
            0
        }
    };
    (get(-2) - get(-1)).abs() > threshold || (get(1) - get(0)).abs() > threshold
}

#[allow(clippy::too_many_arguments)]
fn filter_loop(
    plane: &mut [u8],
    stride: usize,
    edge_x: usize,
    edge_y: usize,
    length: usize,
    vertical: bool,
    limit: i32,
    ilevel: i32,
    hev_thresh: i32,
    is_mb_edge: bool,
    simple: bool,
) {
    let threshold = if is_mb_edge {
        2 * (limit + 4) + 1
    } else {
        2 * limit + 1
    };
    for offset in 0..length {
        let (x, y) = if vertical {
            (edge_x, edge_y + offset)
        } else {
            (edge_x + offset, edge_y)
        };
        if x >= stride {
            continue;
        }
        let index = match y.checked_mul(stride).and_then(|row| row.checked_add(x)) {
            Some(index) => index,
            None => continue,
        };
        let step = if vertical { 1isize } else { stride as isize };
        if simple {
            let get = |offset: isize| -> i32 {
                let pos = index as isize + step * offset;
                if pos >= 0 {
                    plane.get(pos as usize).copied().unwrap_or(128) as i32
                } else {
                    0
                }
            };
            if 4 * (get(-1) - get(0)).abs() + (get(-2) - get(1)).abs() <= threshold {
                filter2(plane, index, step);
            }
            continue;
        }
        if !needs_filter2(plane, index, step, threshold, ilevel) {
            continue;
        }
        if hev(plane, index, step, hev_thresh) {
            filter2(plane, index, step);
        } else if is_mb_edge {
            filter6(plane, index, step);
        } else {
            filter4(plane, index, step);
        }
    }
}

#[derive(Clone, Copy, Default)]
struct FilterStrength {
    level: i32,
    ilevel: i32,
    limit: i32,
    hev: i32,
}

#[allow(clippy::needless_range_loop)]
fn compute_strengths(header: &FrameHeader) -> [[FilterStrength; 2]; 4] {
    let mut out = [[FilterStrength::default(); 2]; 4];
    if header.filter_simple && header.filter_level == 0 {
        return out;
    }
    for segment in 0..4 {
        let base_level = if header.segment.enabled {
            header.segment.filter[segment]
                + if header.segment.absolute {
                    0
                } else {
                    header.filter_level
                }
        } else {
            header.filter_level
        };
        for mode in 0..2 {
            let mut level = base_level;
            if header.use_lf_delta {
                level += header.ref_lf_delta[0];
                if mode == 1 {
                    level += header.mode_lf_delta[0];
                }
            }
            level = level.clamp(0, 63);
            let strength = &mut out[segment][mode];
            if level > 0 {
                let mut ilevel = level;
                if header.sharpness > 0 {
                    ilevel >>= if header.sharpness > 4 { 2 } else { 1 };
                    ilevel = ilevel.min(9 - header.sharpness);
                }
                ilevel = ilevel.max(1);
                let hev = if level >= 40 {
                    2
                } else if level >= 15 {
                    1
                } else {
                    0
                };
                *strength = FilterStrength {
                    level,
                    ilevel,
                    limit: 2 * level + ilevel,
                    hev,
                };
            }
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
#[allow(clippy::collapsible_if)]
fn filter_macroblock(
    frame: &mut YuvFrame,
    strength: FilterStrength,
    simple: bool,
    inner: bool,
    mbx: usize,
    mby: usize,
) {
    if strength.level == 0 || strength.limit <= 0 {
        return;
    }
    let y_stride = frame.y_stride;
    let uv_stride = frame.uv_stride;
    let y_x = mbx * 16;
    let y_y = mby * 16;
    let uv_x = mbx * 8;
    let uv_y = mby * 8;
    // Left macroblock edge and inner vertical edges.
    if mbx > 0 {
        filter_loop(
            &mut frame.y,
            y_stride,
            y_x,
            y_y,
            16,
            true,
            strength.limit,
            strength.ilevel,
            strength.hev,
            true,
            simple,
        );
        if !simple {
            filter_loop(
                &mut frame.u,
                uv_stride,
                uv_x,
                uv_y,
                8,
                true,
                strength.limit,
                strength.ilevel,
                strength.hev,
                true,
                false,
            );
            filter_loop(
                &mut frame.v,
                uv_stride,
                uv_x,
                uv_y,
                8,
                true,
                strength.limit,
                strength.ilevel,
                strength.hev,
                true,
                false,
            );
        }
    }
    if inner {
        for dx in [4usize, 8, 12] {
            filter_loop(
                &mut frame.y,
                y_stride,
                y_x + dx,
                y_y,
                16,
                true,
                strength.limit,
                strength.ilevel,
                strength.hev,
                false,
                simple,
            );
        }
        if !simple {
            filter_loop(
                &mut frame.u,
                uv_stride,
                uv_x + 4,
                uv_y,
                8,
                true,
                strength.limit,
                strength.ilevel,
                strength.hev,
                false,
                false,
            );
            filter_loop(
                &mut frame.v,
                uv_stride,
                uv_x + 4,
                uv_y,
                8,
                true,
                strength.limit,
                strength.ilevel,
                strength.hev,
                false,
                false,
            );
        }
    }
    // Top macroblock edge and inner horizontal edges.
    if mby > 0 {
        filter_loop(
            &mut frame.y,
            y_stride,
            y_x,
            y_y,
            16,
            false,
            strength.limit,
            strength.ilevel,
            strength.hev,
            true,
            simple,
        );
        if !simple {
            filter_loop(
                &mut frame.u,
                uv_stride,
                uv_x,
                uv_y,
                8,
                false,
                strength.limit,
                strength.ilevel,
                strength.hev,
                true,
                false,
            );
            filter_loop(
                &mut frame.v,
                uv_stride,
                uv_x,
                uv_y,
                8,
                false,
                strength.limit,
                strength.ilevel,
                strength.hev,
                true,
                false,
            );
        }
    }
    if inner {
        for dy in [4usize, 8, 12] {
            filter_loop(
                &mut frame.y,
                y_stride,
                y_x,
                y_y + dy,
                16,
                false,
                strength.limit,
                strength.ilevel,
                strength.hev,
                false,
                simple,
            );
        }
        if !simple {
            filter_loop(
                &mut frame.u,
                uv_stride,
                uv_x,
                uv_y + 4,
                8,
                false,
                strength.limit,
                strength.ilevel,
                strength.hev,
                false,
                false,
            );
            filter_loop(
                &mut frame.v,
                uv_stride,
                uv_x,
                uv_y + 4,
                8,
                false,
                strength.limit,
                strength.ilevel,
                strength.hev,
                false,
                false,
            );
        }
    }
}

/// Decodes a WebP `VP8 ` chunk into a YUV420 frame.
#[allow(clippy::needless_range_loop)]
pub(crate) fn decode_vp8_frame(data: &[u8], limits: &ImageLimits) -> Result<YuvFrame, ImageError> {
    if data.len() < 10 {
        return Err(ImageError::Truncated("WebP VP8 header"));
    }
    if data[3..6] != [0x9d, 0x01, 0x2a] {
        return Err(ImageError::InvalidHeader("WebP VP8 start code"));
    }
    let width = (u32::from(data[6]) | (u32::from(data[7]) << 8)) & 0x3fff;
    let height = (u32::from(data[8]) | (u32::from(data[9]) << 8)) & 0x3fff;
    if width == 0 || height == 0 {
        return Err(ImageError::InvalidDimensions);
    }
    if width > limits.max_width || height > limits.max_height {
        return Err(ImageError::InvalidDimensions);
    }
    if u64::from(width) * u64::from(height) > limits.max_pixels {
        return Err(ImageError::PixelLimitExceeded);
    }
    let tag = u32::from(data[0]) | (u32::from(data[1]) << 8) | (u32::from(data[2]) << 16);
    if (tag & 1) != 0 {
        return Err(ImageError::InvalidHeader("WebP VP8 inter frame"));
    }
    let part0_len = ((tag >> 5) & 0x7ffff) as usize;
    if 10usize
        .checked_add(part0_len)
        .is_none_or(|end| end > data.len())
    {
        return Err(ImageError::Truncated("VP8 partition 0"));
    }
    let mut part0 = BoolDecoder::new(&data[10..10 + part0_len])?;
    let header = parse_frame_header(&mut part0)?;

    let mb_w = (width as usize).div_ceil(16);
    let mb_h = (height as usize).div_ceil(16);
    let y_stride = mb_w.checked_mul(16).ok_or(ImageError::InvalidDimensions)?;
    let uv_stride = mb_w.checked_mul(8).ok_or(ImageError::InvalidDimensions)?;
    let y_len = y_stride
        .checked_mul(mb_h.checked_mul(16).ok_or(ImageError::InvalidDimensions)?)
        .ok_or(ImageError::InvalidDimensions)?;
    let uv_len = uv_stride
        .checked_mul(mb_h.checked_mul(8).ok_or(ImageError::InvalidDimensions)?)
        .ok_or(ImageError::InvalidDimensions)?;
    let mut frame = YuvFrame {
        width,
        height,
        y: vec![128u8; y_len],
        u: vec![128u8; uv_len],
        v: vec![128u8; uv_len],
        y_stride,
        uv_stride,
    };

    // Token partition slices.
    let token_start = 10 + part0_len;
    let table_bytes = (header.num_parts - 1) * 3;
    if token_start + table_bytes > data.len() {
        return Err(ImageError::Truncated("VP8 partition table"));
    }
    let mut sizes = Vec::with_capacity(header.num_parts);
    for index in 0..header.num_parts - 1 {
        let off = token_start + index * 3;
        sizes.push(
            usize::from(data[off])
                | (usize::from(data[off + 1]) << 8)
                | (usize::from(data[off + 2]) << 16),
        );
    }
    let mut cursor = token_start + table_bytes;
    let mut partitions = Vec::with_capacity(header.num_parts);
    for index in 0..header.num_parts {
        let end = if index + 1 == header.num_parts {
            data.len()
        } else {
            let end = cursor
                .checked_add(sizes[index])
                .ok_or(ImageError::InvalidHeader("VP8 partition size"))?;
            if end > data.len() {
                return Err(ImageError::Truncated("VP8 token partition"));
            }
            end
        };
        partitions.push((cursor, end));
        cursor = end;
    }
    let mut token_decoders: Vec<BoolDecoder<'_>> = Vec::with_capacity(header.num_parts);
    for (start, end) in &partitions {
        token_decoders.push(BoolDecoder::new(&data[*start..*end])?);
    }

    let mut above_bmode = vec![0u8; mb_w * 4];
    let mut above_y_ac = vec![0u8; mb_w * 4];
    let mut above_y_dc = vec![0u8; mb_w];
    let mut above_u = vec![0u8; mb_w * 2];
    let mut above_v = vec![0u8; mb_w * 2];
    let strengths = compute_strengths(&header);
    let mut row_modes = vec![MbInfo::default(); mb_w];
    let mut filter_info: Vec<(bool, usize, bool)> = Vec::with_capacity(mb_w * mb_h);

    for mby in 0..mb_h {
        parse_modes_row(&mut part0, &header, mb_w, &mut above_bmode, &mut row_modes)?;
        let part_index = mby & (header.num_parts - 1);
        let mut left_y_ac = [0u8; 4];
        let mut left_y_dc = 0u8;
        let mut left_u = [0u8; 2];
        let mut left_v = [0u8; 2];
        for mbx in 0..mb_w {
            let info = row_modes[mbx];
            let quant = header.quant_for(info.segment);
            let residual = {
                let token = &mut token_decoders[part_index];
                decode_residuals(
                    token,
                    &header,
                    &info,
                    quant,
                    mbx,
                    &mut above_y_ac,
                    &mut left_y_ac,
                    &mut above_y_dc,
                    &mut left_y_dc,
                    &mut above_u,
                    &mut left_u,
                    &mut above_v,
                    &mut left_v,
                )?
            };
            reconstruct_mb(&mut frame, &info, &residual, mbx, mby);
            let inner = info.is_i4x4 || residual.has_nonzero;
            filter_info.push((info.is_i4x4, info.segment, inner));
        }
    }

    if header.filter_level > 0 {
        let simple = header.filter_simple;
        for mby in 0..mb_h {
            for mbx in 0..mb_w {
                let (is_i4x4, segment, inner) = filter_info[mby * mb_w + mbx];
                let strength = strengths[segment][usize::from(is_i4x4)];
                filter_macroblock(&mut frame, strength, simple, inner, mbx, mby);
            }
        }
    }
    Ok(frame)
}
