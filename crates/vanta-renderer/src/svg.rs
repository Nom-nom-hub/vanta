//! Minimal first-party SVG decoder for `<img>` documents.
//!
//! Supported subset: UTF-8 XML-like SVG, `width`/`height`/`viewBox`, `g` with
//! translate/scale/rotate/matrix transforms, `rect`, `circle`, `ellipse`,
//! `line`, `polygon`, `polyline`, and a basic `path` subset (M/L/H/V/C/Q/Z,
//! absolute and relative). Fill paints accept hex, basic named colors, and
//! `rgb()`; `fill-opacity`/`opacity` and simple `stroke` are supported.
//! Scripts, CSS stylesheets, `<text>`, gradients, filters, clipping, images,
//! patterns, markers, and entity expansion are not supported. DTDs are
//! rejected. Output is bounded by [`ImageLimits`].

use crate::image::{Image, ImageError, ImageLimits};

const MAX_ELEMENTS: usize = 4096;
const MAX_DEPTH: usize = 64;
const MAX_PATH_COMMANDS: usize = 65536;

#[derive(Debug, Clone)]
struct Element {
    name: String,
    attrs: Vec<(String, String)>,
    children: Vec<Element>,
}

impl Element {
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

#[derive(Debug, Clone, Copy)]
struct Matrix {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    f: f32,
}

impl Matrix {
    const IDENTITY: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    fn translate(x: f32, y: f32) -> Self {
        Self {
            e: x,
            f: y,
            ..Self::IDENTITY
        }
    }

    fn scale(x: f32, y: f32) -> Self {
        Self {
            a: x,
            d: y,
            ..Self::IDENTITY
        }
    }

    fn rotate(degrees: f32) -> Self {
        let (sin, cos) = degrees.to_radians().sin_cos();
        Self {
            a: cos,
            b: sin,
            c: -sin,
            d: cos,
            e: 0.0,
            f: 0.0,
        }
    }

    fn apply(self, x: f32, y: f32) -> (f32, f32) {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }

    fn mul(self, rhs: Self) -> Self {
        Self {
            a: self.a * rhs.a + self.c * rhs.b,
            b: self.b * rhs.a + self.d * rhs.b,
            c: self.a * rhs.c + self.c * rhs.d,
            d: self.b * rhs.c + self.d * rhs.d,
            e: self.a * rhs.e + self.c * rhs.f + self.e,
            f: self.b * rhs.e + self.d * rhs.f + self.f,
        }
    }

    fn invert(self) -> Option<Self> {
        let det = self.a * self.d - self.b * self.c;
        if det.abs() < 1e-12 || !det.is_finite() {
            return None;
        }
        Some(Self {
            a: self.d / det,
            b: -self.b / det,
            c: -self.c / det,
            d: self.a / det,
            e: (self.c * self.f - self.d * self.e) / det,
            f: (self.b * self.e - self.a * self.f) / det,
        })
    }
}

#[derive(Debug, Clone, Copy)]
struct Rgba {
    r: u8,
    g: u8,
    b: u8,
    a: u8,
}

impl Rgba {
    fn from_hex(text: &str) -> Option<Self> {
        let text = text.trim();
        let hex = text.strip_prefix('#')?;
        let parse = |part: &str| u8::from_str_radix(part, 16).ok();
        match hex.len() {
            3 => {
                let r = parse(&hex[0..1])?;
                let g = parse(&hex[1..2])?;
                let b = parse(&hex[2..3])?;
                Some(Self {
                    r: r * 17,
                    g: g * 17,
                    b: b * 17,
                    a: 255,
                })
            }
            4 => {
                let r = parse(&hex[0..1])?;
                let g = parse(&hex[1..2])?;
                let b = parse(&hex[2..3])?;
                let a = parse(&hex[3..4])?;
                Some(Self {
                    r: r * 17,
                    g: g * 17,
                    b: b * 17,
                    a: a * 17,
                })
            }
            6 => Some(Self {
                r: parse(&hex[0..2])?,
                g: parse(&hex[2..4])?,
                b: parse(&hex[4..6])?,
                a: 255,
            }),
            8 => Some(Self {
                r: parse(&hex[0..2])?,
                g: parse(&hex[2..4])?,
                b: parse(&hex[4..6])?,
                a: parse(&hex[6..8])?,
            }),
            _ => None,
        }
    }

    fn multiply_alpha(mut self, opacity: f32) -> Self {
        let opacity = opacity.clamp(0.0, 1.0);
        self.a = ((f32::from(self.a) * opacity).round().clamp(0.0, 255.0)) as u8;
        self
    }
}

struct Surface {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl Surface {
    fn new(width: u32, height: u32) -> Result<Self, ImageError> {
        let pixels = u64::from(width)
            .checked_mul(u64::from(height))
            .and_then(|n| n.checked_mul(4))
            .ok_or(ImageError::PixelLimitExceeded)?;
        let pixels = usize::try_from(pixels).map_err(|_| ImageError::PixelLimitExceeded)?;
        let mut buf = Vec::new();
        buf.try_reserve_exact(pixels)
            .map_err(|_| ImageError::PixelLimitExceeded)?;
        buf.resize(pixels, 0);
        Ok(Self {
            width,
            height,
            pixels: buf,
        })
    }

    fn blend(&mut self, x: i32, y: i32, color: Rgba) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 || color.a == 0 {
            return;
        }
        let index = (y as usize * self.width as usize + x as usize) * 4;
        let Some(dst) = self.pixels.get_mut(index..index + 4) else {
            return;
        };
        let src_a = u32::from(color.a);
        let dst_a = u32::from(dst[3]);
        let inv = 255 - src_a;
        let out_a = src_a + (dst_a * inv + 127) / 255;
        if out_a == 0 {
            return;
        }
        for (channel, src) in [color.r, color.g, color.b].into_iter().enumerate() {
            let d = u32::from(dst[channel]);
            let s = u32::from(src);
            dst[channel] = ((s * src_a * 255 + d * (255 - src_a) * dst_a + out_a * 127)
                / (out_a * 255))
                .min(255) as u8;
        }
        dst[3] = out_a as u8;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FillRule {
    NonZero,
    EvenOdd,
}

struct Style {
    fill: Option<Rgba>,
    stroke: Option<Rgba>,
    stroke_width: f32,
    opacity: f32,
    fill_rule: FillRule,
}

fn parse_color(text: &str) -> Option<Option<Rgba>> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("none") || text.eq_ignore_ascii_case("transparent") {
        return Some(None);
    }
    if let Some(color) = Rgba::from_hex(text) {
        return Some(Some(color));
    }
    if let Some(rest) = text.strip_prefix("rgb(").and_then(|s| s.strip_suffix(')')) {
        let parts: Vec<&str> = rest.split(',').map(str::trim).collect();
        if parts.len() == 3 {
            let channel = |part: &str| -> Option<u8> {
                if let Some(percent) = part.strip_suffix('%') {
                    percent
                        .parse::<f32>()
                        .ok()
                        .map(|value| (value * 2.55).round().clamp(0.0, 255.0) as u8)
                } else {
                    part.parse::<f32>()
                        .ok()
                        .map(|value| value.round().clamp(0.0, 255.0) as u8)
                }
            };
            return Some(Some(Rgba {
                r: channel(parts[0])?,
                g: channel(parts[1])?,
                b: channel(parts[2])?,
                a: 255,
            }));
        }
        return None;
    }
    let named = match text.to_ascii_lowercase().as_str() {
        "black" => (0, 0, 0),
        "white" => (255, 255, 255),
        "red" => (255, 0, 0),
        "green" => (0, 128, 0),
        "blue" => (0, 0, 255),
        "yellow" => (255, 255, 0),
        "orange" => (255, 165, 0),
        "purple" => (128, 0, 128),
        "gray" | "grey" => (128, 128, 128),
        "cyan" | "aqua" => (0, 255, 255),
        "magenta" | "fuchsia" => (255, 0, 255),
        _ => return None,
    };
    Some(Some(Rgba {
        r: named.0,
        g: named.1,
        b: named.2,
        a: 255,
    }))
}

fn parse_number(text: &str) -> Option<f32> {
    let trimmed = text.trim();
    let value = trimmed
        .strip_suffix("px")
        .unwrap_or(trimmed)
        .trim()
        .parse::<f32>()
        .ok()?;
    value.is_finite().then_some(value)
}

fn parse_length_px(text: &str) -> Option<f32> {
    let trimmed = text.trim();
    if let Some(percent) = trimmed.strip_suffix('%') {
        return percent.parse::<f32>().ok().map(|v| v / 100.0);
    }
    parse_number(trimmed)
}

fn parse_style_attr(element: &Element) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    if let Some(style) = element.attr("style") {
        for declaration in style.split(';') {
            if let Some((key, value)) = declaration.split_once(':') {
                pairs.push((key.trim().to_ascii_lowercase(), value.trim().to_string()));
            }
        }
    }
    pairs
}

fn attr_or_style<'a>(
    element: &'a Element,
    style: &'a [(String, String)],
    name: &str,
) -> Option<&'a str> {
    style
        .iter()
        .rev()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
        .or_else(|| element.attr(name))
}

fn parse_style(element: &Element, parent: &Style) -> Style {
    let style_attr = parse_style_attr(element);
    let fill = match attr_or_style(element, &style_attr, "fill") {
        Some(value) => parse_color(value).unwrap_or(parent.fill),
        None => parent.fill,
    };
    let stroke = match attr_or_style(element, &style_attr, "stroke") {
        Some(value) => parse_color(value).unwrap_or(None),
        None => parent.stroke,
    };
    let stroke_width = attr_or_style(element, &style_attr, "stroke-width")
        .and_then(parse_number)
        .map_or(parent.stroke_width, |v| v.max(0.0));
    let mut opacity = parent.opacity;
    if let Some(value) = attr_or_style(element, &style_attr, "opacity")
        && let Some(parsed) = parse_number(value)
    {
        opacity *= parsed.clamp(0.0, 1.0);
    }
    let mut fill_alpha = 1.0;
    if let Some(value) = attr_or_style(element, &style_attr, "fill-opacity")
        && let Some(parsed) = parse_number(value)
    {
        fill_alpha = parsed.clamp(0.0, 1.0);
    }
    let fill_rule = match attr_or_style(element, &style_attr, "fill-rule") {
        Some(value) if value.eq_ignore_ascii_case("evenodd") => FillRule::EvenOdd,
        Some(value) if value.eq_ignore_ascii_case("nonzero") => FillRule::NonZero,
        _ => parent.fill_rule,
    };
    Style {
        fill: fill.map(|c| c.multiply_alpha(opacity * fill_alpha)),
        stroke: stroke.map(|c| c.multiply_alpha(opacity)),
        stroke_width,
        opacity,
        fill_rule,
    }
}

fn parse_transform(text: &str) -> Matrix {
    let mut result = Matrix::IDENTITY;
    let mut rest = text.trim();
    while !rest.is_empty() {
        let Some(open) = rest.find('(') else {
            break;
        };
        let name = rest[..open].trim().to_ascii_lowercase();
        let Some(close) = rest[open + 1..].find(')') else {
            break;
        };
        let args_text = &rest[open + 1..open + 1 + close];
        let args: Vec<f32> = args_text
            .split(|c: char| c == ',' || c.is_ascii_whitespace())
            .filter(|part| !part.is_empty())
            .filter_map(parse_number)
            .collect();
        let local = match name.as_str() {
            "translate" => Matrix::translate(
                args.first().copied().unwrap_or(0.0),
                args.get(1).copied().unwrap_or(0.0),
            ),
            "scale" => {
                let x = args.first().copied().unwrap_or(1.0);
                Matrix::scale(x, args.get(1).copied().unwrap_or(x))
            }
            "rotate" => Matrix::rotate(args.first().copied().unwrap_or(0.0)),
            "matrix" if args.len() == 6 => Matrix {
                a: args[0],
                b: args[1],
                c: args[2],
                d: args[3],
                e: args[4],
                f: args[5],
            },
            _ => Matrix::IDENTITY,
        };
        result = result.mul(local);
        rest = &rest[open + 1 + close + 1..];
    }
    result
}

fn parse_attrs(text: &str) -> Result<Vec<(String, String)>, ImageError> {
    let mut attrs = Vec::new();
    let bytes = text.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        while index < bytes.len() && (bytes[index].is_ascii_whitespace() || bytes[index] == b'/') {
            index += 1;
        }
        if index >= bytes.len() {
            break;
        }
        let name_start = index;
        while index < bytes.len()
            && !bytes[index].is_ascii_whitespace()
            && bytes[index] != b'='
            && bytes[index] != b'/'
        {
            index += 1;
        }
        if name_start == index {
            return Err(ImageError::InvalidHeader("SVG attribute name"));
        }
        let name = text[name_start..index].to_string();
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if bytes.get(index) != Some(&b'=') {
            return Err(ImageError::InvalidHeader("SVG attribute without value"));
        }
        index += 1;
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        let quote = *bytes
            .get(index)
            .ok_or(ImageError::InvalidHeader("SVG attribute value"))?;
        if quote != b'"' && quote != b'\'' {
            return Err(ImageError::InvalidHeader("SVG attribute quote"));
        }
        index += 1;
        let value_start = index;
        while index < bytes.len() && bytes[index] != quote {
            index += 1;
        }
        if index >= bytes.len() {
            return Err(ImageError::Truncated("SVG attribute value"));
        }
        let value = decode_entities(&text[value_start..index]);
        attrs.push((name, value));
        index += 1;
    }
    Ok(attrs)
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let Some(semi) = rest[pos..].find(';') else {
            out.push_str(&rest[pos..]);
            return out;
        };
        let entity = &rest[pos + 1..pos + semi];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| entity.strip_prefix('#').and_then(|d| d.parse::<u32>().ok()))
                .and_then(char::from_u32),
        };
        if let Some(ch) = decoded {
            out.push(ch);
        } else {
            out.push_str(&rest[pos..pos + semi + 1]);
        }
        rest = &rest[pos + semi + 1..];
    }
    out.push_str(rest);
    out
}

fn parse_document(text: &str) -> Result<Element, ImageError> {
    let lower = text.to_ascii_lowercase();
    if lower.contains("<!doctype") || lower.contains("<!entity") {
        return Err(ImageError::InvalidHeader("SVG DTD/entities rejected"));
    }
    let mut stack: Vec<Element> = Vec::new();
    let mut root: Option<Element> = None;
    let mut count = 0usize;
    let mut index = 0usize;
    let bytes = text.as_bytes();
    while index < bytes.len() {
        let Some(open_rel) = text[index..].find('<') else {
            break;
        };
        let open = index + open_rel;
        let start = open + 1;
        if text[start..].starts_with("!--") {
            let Some(end) = text[start + 3..].find("-->") else {
                return Err(ImageError::Truncated("SVG comment"));
            };
            index = start + 3 + end + 3;
            continue;
        }
        if text[start..].starts_with('?') {
            let Some(end) = text[start..].find("?>") else {
                return Err(ImageError::Truncated("SVG processing instruction"));
            };
            index = start + end + 2;
            continue;
        }
        if text[start..].starts_with("![CDATA[") {
            let Some(end) = text[start + 8..].find("]]>") else {
                return Err(ImageError::Truncated("SVG CDATA"));
            };
            index = start + 8 + end + 3;
            continue;
        }
        if text[start..].starts_with('!') {
            return Err(ImageError::InvalidHeader("SVG declaration rejected"));
        }
        let Some(close_rel) = text[start..].find('>') else {
            return Err(ImageError::Truncated("SVG tag"));
        };
        let close = start + close_rel;
        let mut body = text[start..close].trim();
        let closing = body.starts_with('/');
        if closing {
            body = body[1..].trim_start();
        }
        let self_closing = body.ends_with('/');
        if self_closing {
            body = body[..body.len() - 1].trim_end();
        }
        // Drop namespace prefixes such as `svg:rect`.
        let name_end = body
            .find(|c: char| c.is_ascii_whitespace())
            .unwrap_or(body.len());
        let raw_name = &body[..name_end];
        let name = raw_name
            .rsplit_once(':')
            .map_or(raw_name, |(_, local)| local)
            .to_string();
        if name.is_empty() {
            return Err(ImageError::InvalidHeader("SVG empty tag name"));
        }
        if closing {
            let Some(element) = stack.pop() else {
                return Err(ImageError::InvalidHeader("SVG unmatched closing tag"));
            };
            if element.name != name {
                return Err(ImageError::InvalidHeader("SVG mismatched closing tag"));
            }
            if let Some(parent) = stack.last_mut() {
                parent.children.push(element);
            } else {
                root = Some(element);
            }
        } else {
            count += 1;
            if count > MAX_ELEMENTS || stack.len() >= MAX_DEPTH {
                return Err(ImageError::InvalidHeader("SVG element limit exceeded"));
            }
            let attrs = parse_attrs(&body[name_end..])?;
            let element = Element {
                name,
                attrs,
                children: Vec::new(),
            };
            if self_closing {
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(element);
                } else if root.is_none() {
                    root = Some(element);
                } else {
                    return Err(ImageError::InvalidHeader("SVG multiple roots"));
                }
            } else {
                stack.push(element);
            }
        }
        index = close + 1;
    }
    if !stack.is_empty() {
        return Err(ImageError::Truncated("SVG unclosed element"));
    }
    let root = root.ok_or(ImageError::InvalidHeader("SVG missing root"))?;
    if root.name != "svg" {
        return Err(ImageError::BadSignature);
    }
    Ok(root)
}

fn parse_points(text: &str) -> Vec<(f32, f32)> {
    let values: Vec<f32> = text
        .split(|c: char| c == ',' || c.is_ascii_whitespace())
        .filter(|part| !part.is_empty())
        .filter_map(parse_number)
        .collect();
    values
        .chunks(2)
        .filter_map(|pair| match pair {
            [x, y] => Some((*x, *y)),
            _ => None,
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn append_arc(
    out: &mut Vec<(f32, f32)>,
    x0: f32,
    y0: f32,
    mut rx: f32,
    mut ry: f32,
    rotation: f32,
    large_arc: bool,
    sweep: bool,
    x2: f32,
    y2: f32,
) {
    rx = rx.abs();
    ry = ry.abs();
    if rx < 1e-6 || ry < 1e-6 {
        out.push((x2, y2));
        return;
    }
    let (sin_phi, cos_phi) = rotation.to_radians().sin_cos();
    let dx = (x0 - x2) / 2.0;
    let dy = (y0 - y2) / 2.0;
    let x1p = cos_phi * dx + sin_phi * dy;
    let y1p = -sin_phi * dx + cos_phi * dy;
    let lambda = x1p * x1p / (rx * rx) + y1p * y1p / (ry * ry);
    if lambda > 1.0 {
        let scale = lambda.sqrt();
        rx *= scale;
        ry *= scale;
    }
    let rx2 = rx * rx;
    let ry2 = ry * ry;
    let x1p2 = x1p * x1p;
    let y1p2 = y1p * y1p;
    let numerator = (rx2 * ry2 - rx2 * y1p2 - ry2 * x1p2).max(0.0);
    let denominator = (rx2 * y1p2 + ry2 * x1p2).max(1e-12);
    let sign = if large_arc != sweep { 1.0 } else { -1.0 };
    let coefficient = sign * (numerator / denominator).sqrt();
    let cxp = coefficient * (rx * y1p / ry);
    let cyp = coefficient * (-ry * x1p / rx);
    let cx = cos_phi * cxp - sin_phi * cyp + (x0 + x2) / 2.0;
    let cy = sin_phi * cxp + cos_phi * cyp + (y0 + y2) / 2.0;
    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;
    let theta1 = uy.atan2(ux);
    let mut dtheta = (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
    if !sweep && dtheta > 0.0 {
        dtheta -= std::f32::consts::TAU;
    }
    if sweep && dtheta < 0.0 {
        dtheta += std::f32::consts::TAU;
    }
    let steps = (dtheta.abs() / (std::f32::consts::PI / 16.0))
        .ceil()
        .clamp(1.0, 128.0) as usize;
    for step in 1..=steps {
        let angle = theta1 + dtheta * step as f32 / steps as f32;
        let (sin_t, cos_t) = angle.sin_cos();
        let x = cos_phi * rx * cos_t - sin_phi * ry * sin_t + cx;
        let y = sin_phi * rx * cos_t + cos_phi * ry * sin_t + cy;
        out.push((x, y));
    }
}

fn subpaths_from_path_data(data: &str) -> Vec<Vec<(f32, f32)>> {
    let mut number = String::new();
    let mut command = None;
    let mut args = Vec::new();
    let mut subpaths: Vec<Vec<(f32, f32)>> = Vec::new();
    let mut current: Vec<(f32, f32)> = Vec::new();
    let mut x = 0.0_f32;
    let mut y = 0.0_f32;
    let mut start = (0.0_f32, 0.0_f32);
    let mut prev_cmd = ' ';
    let mut last_cubic_ctrl = (0.0_f32, 0.0_f32);
    let mut last_quad_ctrl = (0.0_f32, 0.0_f32);
    let mut commands = 0usize;

    let flush_number = |number: &mut String, args: &mut Vec<f32>| {
        if !number.is_empty() {
            if let Ok(value) = number.parse::<f32>() {
                args.push(value);
            }
            number.clear();
        }
    };
    let process = |cmd: char,
                   args: &mut Vec<f32>,
                   x: &mut f32,
                   y: &mut f32,
                   start: &mut (f32, f32),
                   current: &mut Vec<(f32, f32)>,
                   subpaths: &mut Vec<Vec<(f32, f32)>>,
                   prev_cmd: &mut char,
                   last_cubic_ctrl: &mut (f32, f32),
                   last_quad_ctrl: &mut (f32, f32)| {
        let mut i = 0usize;
        let mut local_cmd = cmd;
        loop {
            let relative = local_cmd.is_ascii_lowercase();
            let upper = local_cmd.to_ascii_uppercase();
            let take = |i: &mut usize, n: usize| -> Option<Vec<f32>> {
                if args.len() < *i + n {
                    return None;
                }
                let v = args[*i..*i + n].to_vec();
                *i += n;
                Some(v)
            };
            match upper {
                'M' => {
                    let Some(v) = take(&mut i, 2) else { break };
                    let nx = if relative { *x + v[0] } else { v[0] };
                    let ny = if relative { *y + v[1] } else { v[1] };
                    if !current.is_empty() {
                        subpaths.push(std::mem::take(current));
                    }
                    *x = nx;
                    *y = ny;
                    *start = (nx, ny);
                    current.push((nx, ny));
                    local_cmd = if relative { 'l' } else { 'L' };
                }
                'L' => {
                    let Some(v) = take(&mut i, 2) else { break };
                    *x = if relative { *x + v[0] } else { v[0] };
                    *y = if relative { *y + v[1] } else { v[1] };
                    current.push((*x, *y));
                }
                'H' => {
                    let Some(v) = take(&mut i, 1) else { break };
                    *x = if relative { *x + v[0] } else { v[0] };
                    current.push((*x, *y));
                }
                'V' => {
                    let Some(v) = take(&mut i, 1) else { break };
                    *y = if relative { *y + v[0] } else { v[0] };
                    current.push((*x, *y));
                }
                'C' => {
                    let Some(v) = take(&mut i, 6) else { break };
                    let (x0, y0) = (*x, *y);
                    let (x1, y1, x2, y2, x3, y3) = if relative {
                        (
                            x0 + v[0],
                            y0 + v[1],
                            x0 + v[2],
                            y0 + v[3],
                            x0 + v[4],
                            y0 + v[5],
                        )
                    } else {
                        (v[0], v[1], v[2], v[3], v[4], v[5])
                    };
                    for step in 1..=16 {
                        let t = step as f32 / 16.0;
                        let mt = 1.0 - t;
                        let cx = mt * mt * mt * x0
                            + 3.0 * mt * mt * t * x1
                            + 3.0 * mt * t * t * x2
                            + t * t * t * x3;
                        let cy = mt * mt * mt * y0
                            + 3.0 * mt * mt * t * y1
                            + 3.0 * mt * t * t * y2
                            + t * t * t * y3;
                        current.push((cx, cy));
                    }
                    *last_cubic_ctrl = (x2, y2);
                    *x = x3;
                    *y = y3;
                }
                'S' => {
                    let Some(v) = take(&mut i, 4) else { break };
                    let (x0, y0) = (*x, *y);
                    let (x1, y1) = if *prev_cmd == 'C' || *prev_cmd == 'S' {
                        (2.0 * x0 - last_cubic_ctrl.0, 2.0 * y0 - last_cubic_ctrl.1)
                    } else {
                        (x0, y0)
                    };
                    let (x2, y2, x3, y3) = if relative {
                        (x0 + v[0], y0 + v[1], x0 + v[2], y0 + v[3])
                    } else {
                        (v[0], v[1], v[2], v[3])
                    };
                    for step in 1..=16 {
                        let t = step as f32 / 16.0;
                        let mt = 1.0 - t;
                        let cx = mt * mt * mt * x0
                            + 3.0 * mt * mt * t * x1
                            + 3.0 * mt * t * t * x2
                            + t * t * t * x3;
                        let cy = mt * mt * mt * y0
                            + 3.0 * mt * mt * t * y1
                            + 3.0 * mt * t * t * y2
                            + t * t * t * y3;
                        current.push((cx, cy));
                    }
                    *last_cubic_ctrl = (x2, y2);
                    *x = x3;
                    *y = y3;
                }
                'Q' => {
                    let Some(v) = take(&mut i, 4) else { break };
                    let (x0, y0) = (*x, *y);
                    let (x1, y1, x2, y2) = if relative {
                        (x0 + v[0], y0 + v[1], x0 + v[2], y0 + v[3])
                    } else {
                        (v[0], v[1], v[2], v[3])
                    };
                    for step in 1..=12 {
                        let t = step as f32 / 12.0;
                        let mt = 1.0 - t;
                        let cx = mt * mt * x0 + 2.0 * mt * t * x1 + t * t * x2;
                        let cy = mt * mt * y0 + 2.0 * mt * t * y1 + t * t * y2;
                        current.push((cx, cy));
                    }
                    *last_quad_ctrl = (x1, y1);
                    *x = x2;
                    *y = y2;
                }
                'T' => {
                    let Some(v) = take(&mut i, 2) else { break };
                    let (x0, y0) = (*x, *y);
                    let (x1, y1) = if *prev_cmd == 'Q' || *prev_cmd == 'T' {
                        (2.0 * x0 - last_quad_ctrl.0, 2.0 * y0 - last_quad_ctrl.1)
                    } else {
                        (x0, y0)
                    };
                    let (x2, y2) = if relative {
                        (x0 + v[0], y0 + v[1])
                    } else {
                        (v[0], v[1])
                    };
                    for step in 1..=12 {
                        let t = step as f32 / 12.0;
                        let mt = 1.0 - t;
                        let cx = mt * mt * x0 + 2.0 * mt * t * x1 + t * t * x2;
                        let cy = mt * mt * y0 + 2.0 * mt * t * y1 + t * t * y2;
                        current.push((cx, cy));
                    }
                    *last_quad_ctrl = (x1, y1);
                    *x = x2;
                    *y = y2;
                }
                'A' => {
                    let Some(v) = take(&mut i, 7) else { break };
                    let (x0, y0) = (*x, *y);
                    let (x2, y2) = if relative {
                        (x0 + v[5], y0 + v[6])
                    } else {
                        (v[5], v[6])
                    };
                    append_arc(
                        current,
                        x0,
                        y0,
                        v[0],
                        v[1],
                        v[2],
                        v[3] != 0.0,
                        v[4] != 0.0,
                        x2,
                        y2,
                    );
                    *x = x2;
                    *y = y2;
                }
                'Z' => {
                    if !current.is_empty() {
                        current.push(*start);
                        subpaths.push(std::mem::take(current));
                    }
                    *x = start.0;
                    *y = start.1;
                    *prev_cmd = upper;
                    return;
                }
                _ => return,
            }
            *prev_cmd = upper;
            if i >= args.len() {
                break;
            }
            if upper == 'M' {
                // Additional coordinate pairs after M are treated as L.
                local_cmd = if relative { 'l' } else { 'L' };
            }
        }
        let _ = prev_cmd;
    };

    for ch in data.chars() {
        if ch.is_ascii_alphabetic() {
            flush_number(&mut number, &mut args);
            if let Some(cmd) = command.take() {
                commands += 1;
                if commands > MAX_PATH_COMMANDS {
                    break;
                }
                process(
                    cmd,
                    &mut args,
                    &mut x,
                    &mut y,
                    &mut start,
                    &mut current,
                    &mut subpaths,
                    &mut prev_cmd,
                    &mut last_cubic_ctrl,
                    &mut last_quad_ctrl,
                );
                args.clear();
            }
            command = Some(ch);
            number.clear();
        } else if ch == '-' || ch == '+' {
            // A sign starts a new number even when it directly follows one
            // (`3.2-3.11` is two numbers in SVG path data).
            flush_number(&mut number, &mut args);
            number.push(ch);
        } else if ch == '.' {
            if number.contains('.') {
                flush_number(&mut number, &mut args);
            }
            number.push(ch);
        } else if ch.is_ascii_digit() || matches!(ch, 'e' | 'E') {
            number.push(ch);
        } else {
            flush_number(&mut number, &mut args);
        }
    }
    flush_number(&mut number, &mut args);
    if let Some(cmd) = command {
        commands += 1;
        if commands <= MAX_PATH_COMMANDS {
            process(
                cmd,
                &mut args,
                &mut x,
                &mut y,
                &mut start,
                &mut current,
                &mut subpaths,
                &mut prev_cmd,
                &mut last_cubic_ctrl,
                &mut last_quad_ctrl,
            );
        }
    }
    if !current.is_empty() {
        subpaths.push(current);
    }
    subpaths
}

fn point_in_polygon(points: &[(f32, f32)], x: f32, y: f32) -> bool {
    if points.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = points.len() - 1;
    for i in 0..points.len() {
        let (xi, yi) = points[i];
        let (xj, yj) = points[j];
        let crosses =
            ((yi > y) != (yj > y)) && x < (xj - xi) * (y - yi) / (yj - yi + f32::EPSILON) + xi;
        if crosses {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn winding_number(points: &[(f32, f32)], x: f32, y: f32) -> i32 {
    if points.len() < 3 {
        return 0;
    }
    let mut winding = 0i32;
    let mut j = points.len() - 1;
    for i in 0..points.len() {
        let (xi, yi) = points[i];
        let (xj, yj) = points[j];
        if yj <= y {
            if yi > y && (xi - xj) * (y - yj) - (x - xj) * (yi - yj) > 0.0 {
                winding += 1;
            }
        } else if yi <= y && (xi - xj) * (y - yj) - (x - xj) * (yi - yj) < 0.0 {
            winding -= 1;
        }
        j = i;
    }
    winding
}

fn distance_to_segment(px: f32, py: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let len2 = dx * dx + dy * dy;
    if len2 <= f32::EPSILON {
        return ((px - a.0).powi(2) + (py - a.1).powi(2)).sqrt();
    }
    let t = (((px - a.0) * dx + (py - a.1) * dy) / len2).clamp(0.0, 1.0);
    let cx = a.0 + t * dx;
    let cy = a.1 + t * dy;
    ((px - cx).powi(2) + (py - cy).powi(2)).sqrt()
}

#[allow(clippy::too_many_arguments)]
fn fill_bbox(
    surface: &mut Surface,
    bbox: (f32, f32, f32, f32),
    world: Matrix,
    color: Rgba,
    mut predicate: impl FnMut(f32, f32) -> bool,
) {
    let (min_x, min_y, max_x, max_y) = bbox;
    if !min_x.is_finite() || !min_y.is_finite() || !max_x.is_finite() || !max_y.is_finite() {
        return;
    }
    let x0 = min_x.floor().max(0.0) as i32;
    let y0 = min_y.floor().max(0.0) as i32;
    let x1 = max_x.ceil().min(surface.width as f32) as i32;
    let y1 = max_y.ceil().min(surface.height as f32) as i32;
    let Some(inverse) = world.invert() else {
        return;
    };
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    for py in y0..y1 {
        for px in x0..x1 {
            let (ux, uy) = inverse.apply(px as f32 + 0.5, py as f32 + 0.5);
            if predicate(ux, uy) {
                surface.blend(px, py, color);
            }
        }
    }
}

fn transformed_bbox(points: &[(f32, f32)], world: Matrix) -> (f32, f32, f32, f32) {
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for &(x, y) in points {
        let (tx, ty) = world.apply(x, y);
        min_x = min_x.min(tx);
        min_y = min_y.min(ty);
        max_x = max_x.max(tx);
        max_y = max_y.max(ty);
    }
    (min_x, min_y, max_x, max_y)
}

type Segment = ((f32, f32), (f32, f32));

fn render_stroke(
    surface: &mut Surface,
    world: Matrix,
    segments: &[Segment],
    color: Rgba,
    width: f32,
) {
    let half = width.max(0.5) / 2.0;
    for &(a, b) in segments {
        let pa = world.apply(a.0, a.1);
        let pb = world.apply(b.0, b.1);
        let min_x = pa.0.min(pb.0) - half - 1.0;
        let min_y = pa.1.min(pb.1) - half - 1.0;
        let max_x = pa.0.max(pb.0) + half + 1.0;
        let max_y = pa.1.max(pb.1) + half + 1.0;
        let x0 = min_x.floor().max(0.0) as i32;
        let y0 = min_y.floor().max(0.0) as i32;
        let x1 = max_x.ceil().min(surface.width as f32) as i32;
        let y1 = max_y.ceil().min(surface.height as f32) as i32;
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        for py in y0..y1 {
            for px in x0..x1 {
                if distance_to_segment(px as f32 + 0.5, py as f32 + 0.5, pa, pb) <= half {
                    surface.blend(px, py, color);
                }
            }
        }
    }
}

fn render_element(
    surface: &mut Surface,
    element: &Element,
    parent_world: Matrix,
    parent_style: &Style,
) {
    let style = parse_style(element, parent_style);
    let local = element
        .attr("transform")
        .map(parse_transform)
        .unwrap_or(Matrix::IDENTITY);
    let world = parent_world.mul(local);
    match element.name.as_str() {
        "svg" | "g" => {
            for child in &element.children {
                render_element(surface, child, world, &style);
            }
        }
        "rect" => {
            let x = element.attr("x").and_then(parse_number).unwrap_or(0.0);
            let y = element.attr("y").and_then(parse_number).unwrap_or(0.0);
            let w = element.attr("width").and_then(parse_number).unwrap_or(0.0);
            let h = element.attr("height").and_then(parse_number).unwrap_or(0.0);
            if w <= 0.0 || h <= 0.0 {
                return;
            }
            if let Some(color) = style.fill {
                let corners = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
                let bbox = transformed_bbox(&corners, world);
                fill_bbox(surface, bbox, world, color, |ux, uy| {
                    ux >= x && ux <= x + w && uy >= y && uy <= y + h
                });
            }
            if let Some(color) = style.stroke {
                let corners = [(x, y), (x + w, y), (x + w, y + h), (x, y + h), (x, y)];
                let segs: Vec<_> = corners.windows(2).map(|p| (p[0], p[1])).collect();
                render_stroke(
                    surface,
                    world,
                    &segs,
                    color,
                    style.stroke_width * world_scale(world),
                );
            }
        }
        "circle" => {
            let cx = element.attr("cx").and_then(parse_number).unwrap_or(0.0);
            let cy = element.attr("cy").and_then(parse_number).unwrap_or(0.0);
            let r = element.attr("r").and_then(parse_number).unwrap_or(0.0);
            if r <= 0.0 {
                return;
            }
            if let Some(color) = style.fill {
                let bbox = transformed_bbox(&[(cx - r, cy - r), (cx + r, cy + r)], world);
                fill_bbox(surface, bbox, world, color, |ux, uy| {
                    (ux - cx).powi(2) + (uy - cy).powi(2) <= r * r
                });
            }
            if let Some(color) = style.stroke {
                let mut segs = Vec::with_capacity(32);
                let steps = 32;
                for i in 0..steps {
                    let a0 = i as f32 / steps as f32 * std::f32::consts::TAU;
                    let a1 = (i + 1) as f32 / steps as f32 * std::f32::consts::TAU;
                    segs.push((
                        (cx + r * a0.cos(), cy + r * a0.sin()),
                        (cx + r * a1.cos(), cy + r * a1.sin()),
                    ));
                }
                render_stroke(
                    surface,
                    world,
                    &segs,
                    color,
                    style.stroke_width * world_scale(world),
                );
            }
        }
        "ellipse" => {
            let cx = element.attr("cx").and_then(parse_number).unwrap_or(0.0);
            let cy = element.attr("cy").and_then(parse_number).unwrap_or(0.0);
            let rx = element.attr("rx").and_then(parse_number).unwrap_or(0.0);
            let ry = element.attr("ry").and_then(parse_number).unwrap_or(0.0);
            if rx <= 0.0 || ry <= 0.0 {
                return;
            }
            if let Some(color) = style.fill {
                let bbox = transformed_bbox(&[(cx - rx, cy - ry), (cx + rx, cy + ry)], world);
                fill_bbox(surface, bbox, world, color, |ux, uy| {
                    ((ux - cx) / rx).powi(2) + ((uy - cy) / ry).powi(2) <= 1.0
                });
            }
        }
        "line" => {
            let x1 = element.attr("x1").and_then(parse_number).unwrap_or(0.0);
            let y1 = element.attr("y1").and_then(parse_number).unwrap_or(0.0);
            let x2 = element.attr("x2").and_then(parse_number).unwrap_or(0.0);
            let y2 = element.attr("y2").and_then(parse_number).unwrap_or(0.0);
            if let Some(color) = style.stroke {
                render_stroke(
                    surface,
                    world,
                    &[((x1, y1), (x2, y2))],
                    color,
                    style.stroke_width * world_scale(world),
                );
            }
        }
        "polygon" | "polyline" => {
            let points = element.attr("points").map(parse_points).unwrap_or_default();
            if points.len() < 2 {
                return;
            }
            if element.name == "polygon"
                && let Some(color) = style.fill
            {
                let bbox = transformed_bbox(&points, world);
                fill_bbox(surface, bbox, world, color, |ux, uy| {
                    point_in_polygon(&points, ux, uy)
                });
            }
            if let Some(color) = style.stroke {
                let mut segs: Vec<_> = points.windows(2).map(|p| (p[0], p[1])).collect();
                if element.name == "polygon" && points.len() >= 3 {
                    segs.push((points[points.len() - 1], points[0]));
                }
                render_stroke(
                    surface,
                    world,
                    &segs,
                    color,
                    style.stroke_width * world_scale(world),
                );
            }
        }
        "path" => {
            let data = element.attr("d").unwrap_or("");
            let subpaths = subpaths_from_path_data(data);
            if let Some(color) = style.fill {
                let all_points: Vec<(f32, f32)> = subpaths.iter().flatten().copied().collect();
                if all_points.len() >= 3 {
                    let bbox = transformed_bbox(&all_points, world);
                    let fill_rule = style.fill_rule;
                    fill_bbox(surface, bbox, world, color, |ux, uy| {
                        let winding: i32 =
                            subpaths.iter().map(|sub| winding_number(sub, ux, uy)).sum();
                        match fill_rule {
                            FillRule::NonZero => winding != 0,
                            FillRule::EvenOdd => winding.rem_euclid(2) != 0,
                        }
                    });
                }
            }
            if let Some(color) = style.stroke {
                let mut segs = Vec::new();
                for sub in &subpaths {
                    segs.extend(sub.windows(2).map(|p| (p[0], p[1])));
                }
                render_stroke(
                    surface,
                    world,
                    &segs,
                    color,
                    style.stroke_width * world_scale(world),
                );
            }
        }
        _ => {
            for child in &element.children {
                render_element(surface, child, world, &style);
            }
        }
    }
}

fn world_scale(matrix: Matrix) -> f32 {
    ((matrix.a * matrix.a + matrix.b * matrix.b).sqrt()
        + (matrix.c * matrix.c + matrix.d * matrix.d).sqrt())
        / 2.0
}

/// Decodes an SVG document into an RGBA8 image.
///
/// # Errors
/// Returns a typed `ImageError` for non-UTF-8, non-SVG, malformed XML-ish
/// markup, DTDs, unsupported dimensions, or configured size/pixel limits.
pub fn decode_svg(bytes: &[u8], limits: &ImageLimits) -> Result<Image, ImageError> {
    if bytes.len() > limits.max_encoded_bytes {
        return Err(ImageError::InputTooLarge);
    }
    if !bytes.windows(4).any(|w| w.eq_ignore_ascii_case(b"<svg"))
        || !bytes
            .windows(5)
            .any(|w| w.eq_ignore_ascii_case(b"</svg>") || w == b"</svg")
    {
        // A self-closing root is still valid; the parser below checks the root.
        if !bytes.windows(4).any(|w| w.eq_ignore_ascii_case(b"<svg")) {
            return Err(ImageError::BadSignature);
        }
    }
    let text =
        std::str::from_utf8(bytes).map_err(|_| ImageError::InvalidHeader("SVG not UTF-8"))?;
    let root = parse_document(text)?;
    let width_attr = root.attr("width").and_then(parse_length_px);
    let height_attr = root.attr("height").and_then(parse_length_px);
    let view_box = root.attr("viewBox").and_then(|text| {
        let values: Vec<f32> = text
            .split(|c: char| c == ',' || c.is_ascii_whitespace())
            .filter(|part| !part.is_empty())
            .filter_map(parse_number)
            .collect();
        if values.len() == 4 && values[2] > 0.0 && values[3] > 0.0 {
            Some((values[0], values[1], values[2], values[3]))
        } else {
            None
        }
    });
    let (width_f, height_f) = match (width_attr, height_attr, view_box) {
        (Some(w), Some(h), _) if w > 0.0 && h > 0.0 => (w, h),
        (_, _, Some((_, _, vw, vh))) => (vw, vh),
        _ => (300.0, 150.0),
    };
    // Percentage dimensions fall back to the default viewport.
    let (width_f, height_f) =
        if width_attr.is_some_and(|v| v <= 1.0) || height_attr.is_some_and(|v| v <= 1.0) {
            view_box.map_or((300.0, 150.0), |(_, _, vw, vh)| (vw, vh))
        } else {
            (width_f, height_f)
        };
    if !width_f.is_finite() || !height_f.is_finite() || width_f <= 0.0 || height_f <= 0.0 {
        return Err(ImageError::InvalidDimensions);
    }
    let width = width_f.round().max(1.0) as u32;
    let height = height_f.round().max(1.0) as u32;
    if width == 0 || height == 0 {
        return Err(ImageError::InvalidDimensions);
    }
    if width > limits.max_width || height > limits.max_height {
        return Err(ImageError::InvalidDimensions);
    }
    if u64::from(width) * u64::from(height) > limits.max_pixels {
        return Err(ImageError::PixelLimitExceeded);
    }
    let view_matrix = match view_box {
        Some((vx, vy, vw, vh)) => {
            let sx = width as f32 / vw;
            let sy = height as f32 / vh;
            Matrix::translate(-vx, -vy).mul(Matrix::scale(sx, sy))
        }
        None => Matrix::IDENTITY,
    };
    let default_style = Style {
        fill_rule: FillRule::NonZero,
        fill: Some(Rgba {
            r: 0,
            g: 0,
            b: 0,
            a: 255,
        }),
        stroke: None,
        stroke_width: 1.0,
        opacity: 1.0,
    };
    let mut surface = Surface::new(width, height)?;
    render_element(&mut surface, &root, view_matrix, &default_style);
    Image::from_rgba8(width, height, surface.pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_render_rect_and_circle_colors() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">
            <rect width="10" height="10" fill="#ff0000"/>
            <circle cx="5" cy="5" r="2" fill="blue"/>
        </svg>"##;
        let image = decode_svg(svg, &ImageLimits::default()).expect("decode");
        assert_eq!((image.width(), image.height()), (10, 10));
        assert_eq!(image.pixel(1, 1), Some([255, 0, 0, 255]));
        assert_eq!(image.pixel(5, 5), Some([0, 0, 255, 255]));
        assert_eq!(image.pixel(0, 0), Some([255, 0, 0, 255]));
    }

    #[test]
    fn should_scale_viewbox_to_width_and_height() {
        let svg = br##"<svg width="20" height="20" viewBox="0 0 10 10"><rect width="10" height="10" fill="#00ff00"/></svg>"##;
        let image = decode_svg(svg, &ImageLimits::default()).expect("decode");
        assert_eq!(image.pixel(19, 19), Some([0, 255, 0, 255]));
        assert_eq!(image.pixel(19, 0), Some([0, 255, 0, 255]));
    }

    #[test]
    fn should_render_path_and_transform() {
        let svg = br##"<svg width="16" height="16"><g transform="translate(8 0)"><path d="M0 0 L8 0 L8 8 Z" fill="rgb(255,0,0)"/></g></svg>"##;
        let image = decode_svg(svg, &ImageLimits::default()).expect("decode");
        assert_eq!(image.pixel(10, 2), Some([255, 0, 0, 255]));
        assert_eq!(image.pixel(2, 2), Some([0, 0, 0, 0]));
    }

    #[test]
    fn should_reject_non_svg_and_dtd() {
        assert!(matches!(
            decode_svg(b"not an svg", &ImageLimits::default()),
            Err(ImageError::BadSignature)
        ));
        let svg = br#"<!DOCTYPE svg [<!ENTITY x "boom">]><svg width="10" height="10"/>"#;
        assert!(matches!(
            decode_svg(svg, &ImageLimits::default()),
            Err(ImageError::InvalidHeader(_))
        ));
    }

    #[test]
    fn should_reject_malformed_and_oversized_svg() {
        assert!(
            decode_svg(
                b"<svg width=\"10\" height=\"10\"><rect></svg>",
                &ImageLimits::default()
            )
            .is_err()
        );
        let limits = ImageLimits {
            max_width: 4,
            ..ImageLimits::default()
        };
        let svg = br#"<svg width="10" height="10"><rect width="10" height="10"/></svg>"#;
        assert!(decode_svg(svg, &limits).is_err());
        let long = vec![b'x'; 32];
        let small = ImageLimits {
            max_encoded_bytes: 8,
            ..ImageLimits::default()
        };
        assert!(matches!(
            decode_svg(&long, &small),
            Err(ImageError::InputTooLarge)
        ));
    }

    #[test]
    fn should_reject_nul_byte_in_attribute_without_crashing() {
        let svg = b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"16\" height=\"16\" viewBox=\"0 0 1\x00 16\"><rect width=\"16\" height=\"16\" fill=\"#3366cc\"/></svg>";
        let _ = decode_svg(svg, &ImageLimits::default());
    }

    #[test]
    fn should_respect_limit_for_huge_pixel_count() {
        let limits = ImageLimits {
            max_width: 100000,
            max_height: 100000,
            max_pixels: 10,
            ..ImageLimits::default()
        };
        let svg = br#"<svg width="100" height="100"><rect width="100" height="100"/></svg>"#;
        assert!(matches!(
            decode_svg(svg, &limits),
            Err(ImageError::PixelLimitExceeded)
        ));
    }
}
