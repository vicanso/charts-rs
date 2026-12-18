// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use std::collections::HashSet;
use std::fmt;

use crate::charts::color::*;
use crate::charts::common::*;
use crate::charts::util::*;

pub(crate) static TAG_LINE: &str = "line";
pub(crate) static TAG_RECT: &str = "rect";
pub(crate) static TAG_POLYLINE: &str = "polyline";
pub(crate) static TAG_CIRCLE: &str = "circle";
pub(crate) static TAG_POLYGON: &str = "polygon";
pub(crate) static TAG_TEXT: &str = "text";
pub(crate) static TAG_PATH: &str = "path";
pub(crate) static TAG_GROUP: &str = "g";

pub(crate) static ATTR_HEIGHT: &str = "height";
pub(crate) static ATTR_WIDTH: &str = "width";
pub(crate) static ATTR_FONT_FAMILY: &str = "font-family";
pub(crate) static ATTR_FONT_SIZE: &str = "font-size";
pub(crate) static ATTR_FONT_WEIGHT: &str = "font-weight";
pub(crate) static ATTR_FONT_STYLE: &str = "font-style";
pub(crate) static ATTR_TRANSFORM: &str = "transform";
pub(crate) static ATTR_DOMINANT_BASELINE: &str = "dominant-baseline";
pub(crate) static ATTR_TEXT_ANCHOR: &str = "text-anchor";
pub(crate) static ATTR_ALIGNMENT_BASELINE: &str = "alignment-baseline";
pub(crate) static ATTR_STROKE_OPACITY: &str = "stroke-opacity";
pub(crate) static ATTR_FILL_OPACITY: &str = "fill-opacity";
pub(crate) static ATTR_STROKE_WIDTH: &str = "stroke-width";
pub(crate) static ATTR_STROKE: &str = "stroke";
pub(crate) static ATTR_STROKE_DASH_ARRAY: &str = "stroke-dasharray";
pub(crate) static ATTR_X: &str = "x";
pub(crate) static ATTR_Y: &str = "y";
pub(crate) static ATTR_FILL: &str = "fill";
pub(crate) static ATTR_X1: &str = "x1";
pub(crate) static ATTR_Y1: &str = "y1";
pub(crate) static ATTR_X2: &str = "x2";
pub(crate) static ATTR_Y2: &str = "y2";
pub(crate) static ATTR_RX: &str = "rx";
pub(crate) static ATTR_RY: &str = "ry";
pub(crate) static ATTR_POINTS: &str = "points";
pub(crate) static ATTR_CX: &str = "cx";
pub(crate) static ATTR_CY: &str = "cy";
pub(crate) static ATTR_DX: &str = "dx";
pub(crate) static ATTR_DY: &str = "dy";
pub(crate) static ATTR_R: &str = "r";
pub(crate) static ATTR_D: &str = "d";
pub(crate) static ATTR_CLASS: &str = "class";
pub(crate) static ATTR_ARIA_LABEL: &str = "aria-label";
pub(crate) static ATTR_STYLE: &str = "style";
pub(crate) static ATTR_PATH_LENGTH: &str = "pathLength";

const HEX_UPPER: &[u8; 16] = b"0123456789ABCDEF";

/// Converts opacity to string value.
pub(crate) fn convert_opacity(color: &Color) -> String {
    let mut buf = [0u8; 4];
    Color::alpha_opacity_str(color.a, &mut buf).to_string()
}

#[inline]
fn write_hex_byte(buf: &mut [u8], pos: &mut usize, b: u8) {
    buf[*pos] = HEX_UPPER[(b >> 4) as usize];
    buf[*pos + 1] = HEX_UPPER[(b & 0x0F) as usize];
    *pos += 2;
}

fn fill_grad_id_buf<'a>(start: &Color, end: &Color, angle: f32, buf: &'a mut [u8; 40]) -> &'a str {
    buf[..5].copy_from_slice(b"grad_");
    let mut pos = 5;
    write_hex_byte(buf, &mut pos, start.r);
    write_hex_byte(buf, &mut pos, start.g);
    write_hex_byte(buf, &mut pos, start.b);
    write_hex_byte(buf, &mut pos, start.a);
    buf[pos] = b'_';
    pos += 1;
    write_hex_byte(buf, &mut pos, end.r);
    write_hex_byte(buf, &mut pos, end.g);
    write_hex_byte(buf, &mut pos, end.b);
    write_hex_byte(buf, &mut pos, end.a);
    buf[pos] = b'_';
    pos += 1;

    let angle_i = angle.round() as i32;
    if angle_i < 0 {
        buf[pos] = b'-';
        pos += 1;
    }
    let mut mag = angle_i.unsigned_abs();
    let mut digits = [0u8; 10];
    let mut dlen = 0;
    if mag == 0 {
        digits[0] = b'0';
        dlen = 1;
    } else {
        while mag > 0 {
            digits[dlen] = b'0' + (mag % 10) as u8;
            mag /= 10;
            dlen += 1;
        }
    }
    for i in (0..dlen).rev() {
        buf[pos] = digits[i];
        pos += 1;
    }
    std::str::from_utf8(&buf[..pos]).unwrap_or("")
}

#[inline]
pub(crate) fn is_zero_coord(v: f32) -> bool {
    !v.is_finite() || ((v as f64) * 10.0).round_ties_even() == 0.0
}

#[inline]
pub(crate) fn is_unit_stroke_width(v: f32) -> bool {
    v.is_finite() && ((v as f64) * 10.0).round_ties_even() == 10.0
}

#[inline]
pub(super) fn same_tenth(a: f32, b: f32) -> bool {
    a.is_finite()
        && b.is_finite()
        && ((a as f64) * 10.0).round_ties_even() == ((b as f64) * 10.0).round_ties_even()
}

/// Formats `value` in `[0, 1]` with up to 2 decimal places, dropping trailing
/// zeros and the leading `'0'` on `0.x`.
fn write_compact_2dec(out: &mut String, value: f32) {
    if !value.is_finite() {
        out.push('0');
        return;
    }
    let scaled = ((value as f64) * 100.0).round_ties_even() as i64;
    if scaled == 0 {
        out.push('0');
        return;
    }
    if scaled == 100 {
        out.push('1');
        return;
    }
    if scaled > 0 && scaled < 100 {
        let d1 = (scaled / 10) as u8;
        let d2 = (scaled % 10) as u8;
        out.push('.');
        out.push((b'0' + d1) as char);
        if d2 != 0 {
            out.push((b'0' + d2) as char);
        }
        return;
    }
    let mut s = format!("{value:.2}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    out.push_str(&s);
}

#[inline]
fn compact_2dec_str(value: f32, buf: &mut [u8; 8]) -> Option<&str> {
    if !value.is_finite() {
        return Some("0");
    }
    let scaled = ((value as f64) * 100.0).round_ties_even() as i64;
    if scaled == 0 {
        return Some("0");
    }
    if scaled == 100 {
        return Some("1");
    }
    if scaled > 0 && scaled < 100 {
        let d1 = (scaled / 10) as u8;
        let d2 = (scaled % 10) as u8;
        buf[0] = b'.';
        buf[1] = b'0' + d1;
        if d2 == 0 {
            return std::str::from_utf8(&buf[..2]).ok();
        }
        buf[2] = b'0' + d2;
        return std::str::from_utf8(&buf[..3]).ok();
    }
    None
}

fn push_compact_2dec_attr(out: &mut String, key: &str, value: f32) {
    out.push(' ');
    out.push_str(key);
    out.push_str("=\"");
    let mut buf = [0u8; 8];
    if let Some(s) = compact_2dec_str(value, &mut buf) {
        out.push_str(s);
    } else {
        write_compact_2dec(out, value);
    }
    out.push('"');
}

/// Writes the `<defs>` block for a gradient fill straight into `out`.
pub(crate) fn write_fill_svg_defs(
    out: &mut String,
    fill: &Fill,
    grad_seen: Option<&mut HashSet<String>>,
) {
    let Fill::LinearGradient {
        start_color,
        end_color,
        angle,
    } = fill
    else {
        return;
    };
    let mut id_buf = [0u8; 40];
    let id = fill_grad_id_buf(start_color, end_color, *angle, &mut id_buf);
    if !crate::charts::adaptive::in_dual_pass_mode()
        && let Some(seen) = grad_seen
    {
        if seen.contains(id) {
            return;
        }
        seen.insert(id.to_owned());
    }
    let angle_rad = angle * std::f32::consts::PI / 180.0;
    let x1 = 0.5 - 0.5 * angle_rad.sin();
    let y1 = 0.5 - 0.5 * angle_rad.cos();
    let x2 = 0.5 + 0.5 * angle_rad.sin();
    let y2 = 0.5 + 0.5 * angle_rad.cos();
    out.push_str("<defs><linearGradient id=\"");
    out.push_str(id);
    out.push('"');
    let mut b1 = [0u8; 8];
    if compact_2dec_str(x1, &mut b1) != Some("0") {
        push_compact_2dec_attr(out, "x1", x1);
    }
    if compact_2dec_str(y1, &mut b1) != Some("0") {
        push_compact_2dec_attr(out, "y1", y1);
    }
    if compact_2dec_str(x2, &mut b1) != Some("1") {
        push_compact_2dec_attr(out, "x2", x2);
    }
    if compact_2dec_str(y2, &mut b1) != Some("0") {
        push_compact_2dec_attr(out, "y2", y2);
    }
    out.push_str("><stop offset=\"0\" stop-color=\"");
    let (start_hex, start_len) = start_color.hex_compact_bytes();
    out.push_str(std::str::from_utf8(&start_hex[..start_len]).unwrap_or(""));
    out.push('"');
    let mut op_buf = [0u8; 4];
    let start_op = Color::alpha_opacity_str(start_color.a, &mut op_buf);
    if !start_op.is_empty() {
        out.push_str(" stop-opacity=\"");
        out.push_str(start_op);
        out.push('"');
    }
    out.push_str("/><stop offset=\"1\" stop-color=\"");
    let (end_hex, end_len) = end_color.hex_compact_bytes();
    out.push_str(std::str::from_utf8(&end_hex[..end_len]).unwrap_or(""));
    out.push('"');
    let end_op = Color::alpha_opacity_str(end_color.a, &mut op_buf);
    if !end_op.is_empty() {
        out.push_str(" stop-opacity=\"");
        out.push_str(end_op);
        out.push('"');
    }
    out.push_str("/></linearGradient></defs>");
}

/// Renders the `<defs>` block for a gradient fill. When a render-scoped
/// `grad_seen` set is provided, a gradient id that was already emitted in this
/// document is skipped — identical gradients share one definition instead of
/// repeating an (invalid) duplicate id per shape.
pub(crate) fn fill_svg_defs(fill: &Fill, grad_seen: Option<&mut HashSet<String>>) -> String {
    let mut out = String::new();
    write_fill_svg_defs(&mut out, fill, grad_seen);
    out
}

pub(crate) fn fill_svg_attr(fill: &Fill) -> String {
    match fill {
        Fill::Solid(c) => {
            if c.is_transparent() {
                "none".to_string()
            } else {
                c.hex()
            }
        }
        Fill::LinearGradient {
            start_color,
            end_color,
            angle,
        } => {
            let mut id_buf = [0u8; 40];
            let id = fill_grad_id_buf(start_color, end_color, *angle, &mut id_buf);
            let mut out = String::with_capacity(id.len() + 5);
            out.push_str("url(#");
            out.push_str(id);
            out.push(')');
            out
        }
    }
}

pub(crate) fn fill_svg_opacity(fill: &Fill) -> String {
    match fill {
        Fill::Solid(c) => convert_opacity(c),
        Fill::LinearGradient { .. } => String::new(),
    }
}

/// Builds the `<title>` child element (escaped) for a shape's tooltip, or
/// `None` when no title is set (keeping the shape a self-closing tag).
#[allow(dead_code)]
pub(crate) fn title_data(title: &Option<String>) -> Option<String> {
    title
        .as_ref()
        .map(|t| format!("<title>{}</title>", encode_text(t)))
}

/// Shared CSS for the opt-in hover tooltip: a hidden `.ct-tip` label revealed
/// when the adjacent `.ct-trigger` data shape is hovered. Charts inject this
/// (via `svg_with_style`) when `tooltip.show` is set. Works in any browser,
/// unlike the bare `<title>` element.
pub(crate) const TOOLTIP_STYLE: &str =
    ".ct-tip{opacity:0;pointer-events:none} .ct-trigger:hover+.ct-tip{opacity:1}";

pub fn generate_svg(width: f32, height: f32, x: f32, y: f32, data: String) -> String {
    let mut out = String::with_capacity(data.len() + 160);
    write_svg_open(&mut out, width, height, x, y);
    out.push_str(&data);
    write_svg_close(&mut out);
    out
}

/// Writes the opening `<svg …>` tag with an optional logical `viewBox` size
/// and optional root `font-family`.
pub(crate) fn write_svg_open_with_view_box_and_font(
    out: &mut String,
    width: f32,
    height: f32,
    x: f32,
    y: f32,
    view_box: Option<(f32, f32)>,
    font_family: Option<&str>,
) {
    let (vb_w, vb_h) = view_box.unwrap_or((width, height));
    out.push_str("<svg width=\"");
    write_float(out, width);
    out.push_str("\" height=\"");
    write_float(out, height);
    out.push_str("\" viewBox=\"0 0 ");
    write_float(out, vb_w);
    out.push(' ');
    write_float(out, vb_h);
    out.push_str("\" xmlns=\"http://www.w3.org/2000/svg\"");
    if x != 0.0 {
        out.push_str(" x=\"");
        write_float(out, x);
        out.push('"');
    }
    if y != 0.0 {
        out.push_str(" y=\"");
        write_float(out, y);
        out.push('"');
    }
    if let Some(font) = font_family
        && !font.is_empty()
    {
        out.push_str(" font-family=\"");
        let _ = push_escaped_attr(out, font);
        out.push('"');
    }
    out.push('>');
}

/// Writes the opening `<svg …>` tag with an optional logical `viewBox` size
/// independent of the viewport `width`/`height`.
#[cfg(test)]
pub(crate) fn write_svg_open_with_view_box(
    out: &mut String,
    width: f32,
    height: f32,
    x: f32,
    y: f32,
    view_box: Option<(f32, f32)>,
) {
    write_svg_open_with_view_box_and_font(out, width, height, x, y, view_box, None);
}

/// Writes the opening `<svg …>` tag so a chart can stream its components
/// right behind it.
pub(crate) fn write_svg_open(out: &mut String, width: f32, height: f32, x: f32, y: f32) {
    write_svg_open_with_view_box_and_font(out, width, height, x, y, None, None);
}

/// Writes the closing `</svg>` tag.
pub(crate) fn write_svg_close(out: &mut String) {
    out.push_str("</svg>");
}

/// Adds accessibility metadata to an SVG produced by a chart's `svg()`: sets
/// `role="img"` on the root `<svg>` and inserts a `<title>` (and, when `desc`
/// is non-empty, a `<desc>`) as its first children, giving assistive
/// technology an accessible name. This is opt-in — chart output is unchanged
/// unless you call it — and `role="img"` is only added together with a
/// non-empty `title`, since a role without a name would hide the content.
///
/// ```rust
/// use charts_rs::{BarChart, svg_with_accessibility};
/// let chart = BarChart::new(vec![("v", vec![1.0]).into()], vec!["a".to_string()]);
/// let svg = svg_with_accessibility(&chart.svg().unwrap(), "Weekly traffic", "");
/// assert!(svg.contains(r#"role="img""#));
/// assert!(svg.contains("<title>Weekly traffic</title>"));
/// ```
pub fn svg_with_accessibility(svg: &str, title: &str, desc: &str) -> String {
    if title.is_empty() {
        return svg.to_string();
    }
    let Some(tag_end) = svg.find('>') else {
        return svg.to_string();
    };
    let (open, rest) = svg.split_at(tag_end + 1);
    // The first `>` closes the root `<svg …>` tag (attribute values are quoted
    // and contain no `>`), so this turns it into `<svg … role="img">`.
    let open = open.replacen('>', " role=\"img\">", 1);
    let mut children = format!("<title>{}</title>", encode_text(title));
    if !desc.is_empty() {
        children.push_str(&format!("<desc>{}</desc>", encode_text(desc)));
    }
    format!("{open}{children}{rest}")
}

/// Writes an SVG/XML attribute value into `out`, escaping the characters that
/// could otherwise break out of the double-quoted attribute (`&`, `<`, `>`,
/// `"`). Without this, free-form string fields sourced from JSON (e.g.
/// `stroke_dash_array`, the various `*_font_weight` values) could inject
/// arbitrary markup — a stored/reflected XSS vector for any consumer that
/// serves `svg()` output to a browser. Only does per-character work when an
/// unsafe byte is present, so the common case stays a single `push_str`.
/// Escapes a string for use as SVG/XML text content (`&`, `<`, `>`); the
/// quote characters are fine inside text nodes, matching the escaping set of
/// the `html_escape::encode_text` this replaced (byte-identical output).
/// Streams `raw` escaped for SVG/XML text content (`&`, `<`, `>`) directly
/// into `out`, fast-pathing strings without special characters.
pub(crate) fn write_escaped_text(out: &mut String, raw: &str) {
    if raw.bytes().any(|b| matches!(b, b'&' | b'<' | b'>')) {
        for c in raw.chars() {
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                _ => out.push(c),
            }
        }
    } else {
        out.push_str(raw);
    }
}

pub(crate) fn encode_text(raw: &str) -> String {
    if !raw.bytes().any(|b| matches!(b, b'&' | b'<' | b'>')) {
        return raw.to_string();
    }
    let mut out = String::with_capacity(raw.len() + 8);
    write_escaped_text(&mut out, raw);
    out
}

pub(super) fn push_escaped_attr<W: fmt::Write>(out: &mut W, raw: &str) -> fmt::Result {
    if raw.bytes().any(|b| matches!(b, b'&' | b'<' | b'>' | b'"')) {
        for c in raw.chars() {
            match c {
                '&' => out.write_str("&amp;")?,
                '<' => out.write_str("&lt;")?,
                '>' => out.write_str("&gt;")?,
                '"' => out.write_str("&quot;")?,
                _ => out.write_char(c)?,
            }
        }
        Ok(())
    } else {
        out.write_str(raw)
    }
}

// A `data-*` key reaches the markup verbatim (only values are escaped), so a
// key that would not form a valid attribute name is dropped instead.
fn is_data_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Streams one element straight into the output buffer: attributes are
/// written as they are set (numbers without an intermediate string), so the
/// hot shapes of a chart cost no per-attribute allocation.
pub(crate) struct TagWriter<'a> {
    pub(super) out: &'a mut String,
    tag: &'static str,
}

impl<'a> TagWriter<'a> {
    pub(crate) fn open(out: &'a mut String, tag: &'static str) -> Self {
        out.push('<');
        out.push_str(tag);
        TagWriter { out, tag }
    }
    pub(crate) fn float(&mut self, key: &str, value: f32) -> &mut Self {
        self.out.push(' ');
        self.out.push_str(key);
        self.out.push_str("=\"");
        write_float(self.out, value);
        self.out.push('"');
        self
    }
    pub(crate) fn opt_float(&mut self, key: &str, value: Option<f32>) -> &mut Self {
        if let Some(value) = value {
            self.float(key, value);
        }
        self
    }
    pub(crate) fn stroke_width(&mut self, value: f32, inherited_sw: bool) -> &mut Self {
        if inherited_sw || !is_unit_stroke_width(value) {
            self.float(ATTR_STROKE_WIDTH, value);
        }
        self
    }
    pub(crate) fn opt_stroke_width(&mut self, value: Option<f32>, inherited_sw: bool) -> &mut Self {
        if let Some(value) = value {
            self.stroke_width(value, inherited_sw);
        }
        self
    }
    /// A value that is known to be safe markup (hex colors, keywords).
    pub(crate) fn raw(&mut self, key: &str, value: &str) -> &mut Self {
        if !value.is_empty() {
            self.out.push(' ');
            self.out.push_str(key);
            self.out.push_str("=\"");
            self.out.push_str(value);
            self.out.push('"');
        }
        self
    }
    /// A free-form value, escaped for the attribute.
    pub(crate) fn text(&mut self, key: &str, value: &str) -> &mut Self {
        if !value.is_empty() {
            self.out.push(' ');
            self.out.push_str(key);
            self.out.push_str("=\"");
            let _ = push_escaped_attr(self.out, value);
            self.out.push('"');
        }
        self
    }
    pub(crate) fn opt_text(&mut self, key: &str, value: Option<&String>) -> &mut Self {
        if let Some(value) = value {
            self.text(key, value);
        }
        self
    }
    pub(crate) fn attr_raw_fn(&mut self, key: &str, f: impl FnOnce(&mut String)) -> &mut Self {
        self.out.push(' ');
        self.out.push_str(key);
        self.out.push_str("=\"");
        f(self.out);
        self.out.push('"');
        self
    }
    pub(crate) fn color(
        &mut self,
        key: &str,
        opacity_key: &str,
        color: Option<Color>,
    ) -> &mut Self {
        if let Some(color) = color {
            let (hex, hex_len) = color.hex_compact_bytes();
            self.raw(key, std::str::from_utf8(&hex[..hex_len]).unwrap_or(""));
            let mut op_buf = [0u8; 4];
            self.raw(opacity_key, Color::alpha_opacity_str(color.a, &mut op_buf));
        }
        self
    }
    pub(crate) fn fill(&mut self, fill: &Fill, skip_zero_opacity: bool) -> &mut Self {
        match fill {
            Fill::Solid(c) => {
                if c.is_transparent() {
                    self.raw(ATTR_FILL, "none");
                    if !skip_zero_opacity {
                        self.raw(ATTR_FILL_OPACITY, "0");
                    }
                } else {
                    let (hex, hex_len) = c.hex_compact_bytes();
                    self.raw(
                        ATTR_FILL,
                        std::str::from_utf8(&hex[..hex_len]).unwrap_or(""),
                    );
                    let mut op_buf = [0u8; 4];
                    self.raw(
                        ATTR_FILL_OPACITY,
                        Color::alpha_opacity_str(c.a, &mut op_buf),
                    );
                }
            }
            Fill::LinearGradient {
                start_color,
                end_color,
                angle,
            } => {
                let mut id_buf = [0u8; 40];
                let id = fill_grad_id_buf(start_color, end_color, *angle, &mut id_buf);
                self.out.push(' ');
                self.out.push_str(ATTR_FILL);
                self.out.push_str("=\"url(#");
                self.out.push_str(id);
                self.out.push_str(")\"");
            }
        }
        self
    }
    pub(crate) fn dataset(&mut self, dataset: &[(String, String)]) -> &mut Self {
        for (k, v) in dataset.iter() {
            if v.is_empty() || !is_data_key(k) {
                continue;
            }
            self.out.push_str(" data-");
            self.out.push_str(k);
            self.out.push_str("=\"");
            let _ = push_escaped_attr(self.out, v);
            self.out.push('"');
        }
        self
    }
    /// Closes a childless element.
    pub(crate) fn close(self) {
        self.out.push_str("/>");
    }
    /// Finishes the opening tag `<g ...>` so child elements can be streamed
    /// inside it and closed manually with `</g>`.
    pub(crate) fn open_group(self) {
        self.out.push('>');
    }
    /// Closes the element around `data` (already escaped markup / text).
    #[allow(dead_code)]
    pub(crate) fn close_with(self, data: &str) {
        self.out.push('>');
        self.out.push_str(data);
        self.out.push_str("</");
        self.out.push_str(self.tag);
        self.out.push('>');
    }
    /// Closes the element around content streamed directly into `self.out`.
    pub(crate) fn close_with_fn(self, f: impl FnOnce(&mut String)) {
        self.out.push('>');
        f(self.out);
        self.out.push_str("</");
        self.out.push_str(self.tag);
        self.out.push('>');
    }
    /// Closes the element with an optional `<title>` child.
    pub(crate) fn close_with_title(self, title: &Option<String>) {
        if let Some(t) = title {
            self.out.push_str("><title>");
            write_escaped_text(self.out, t);
            self.out.push_str("</title></");
            self.out.push_str(self.tag);
            self.out.push('>');
        } else {
            self.close();
        }
    }
}

// Crate-level result type (see `error.rs`).

#[allow(dead_code)]
pub(crate) fn write_group_open_svg(
    out: &mut String,
    class: Option<&str>,
    style: Option<&str>,
    title: Option<&str>,
) {
    let mut w = TagWriter::open(out, TAG_GROUP);
    if let Some(c) = class.filter(|s| !s.is_empty()) {
        w.text(ATTR_CLASS, c);
    }
    if let Some(s) = style.filter(|s| !s.is_empty()) {
        w.text(ATTR_STYLE, s);
    }
    w.open_group();
    if let Some(tip) = title
        && !tip.is_empty()
    {
        out.push_str("<title>");
        write_escaped_text(out, tip);
        out.push_str("</title>");
    }
}

#[allow(dead_code)]
pub(crate) fn write_link_open_svg(
    out: &mut String,
    href: &str,
    target: Option<&str>,
    tooltip: Option<&str>,
) {
    out.push_str("<a href=\"");
    let _ = push_escaped_attr(out, href);
    out.push('"');
    if let Some(t) = target {
        out.push_str(" target=\"");
        let _ = push_escaped_attr(out, t);
        out.push('"');
    }
    out.push('>');
    if let Some(tip) = tooltip
        && !tip.is_empty()
    {
        out.push_str("<title>");
        let _ = push_escaped_attr(out, tip);
        out.push_str("</title>");
    }
}

/// `x,y x,y` point list used by `<polyline>` and `<polygon>`.
pub(super) fn write_point_list(out: &mut String, points: &[Point]) {
    for (i, p) in points.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        write_float(out, p.x);
        out.push(',');
        write_float(out, p.y);
    }
}
