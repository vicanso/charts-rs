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

use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::HashSet;
use std::fmt;
use std::vec;

use super::color::*;
use super::common::*;
use super::font;
use super::measure_text_width_family;
use super::path::*;
use super::util::*;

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
fn same_tenth(a: f32, b: f32) -> bool {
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
    if !super::adaptive::in_dual_pass_mode()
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

fn push_escaped_attr<W: fmt::Write>(out: &mut W, raw: &str) -> fmt::Result {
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
    out: &'a mut String,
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
use super::error::Result;

/// One thing drawn on a [`Canvas`](crate::Canvas). A chart is a list of
/// these, which the canvas serialises to SVG.
#[non_exhaustive]
#[derive(Clone, PartialEq, Debug)]
pub enum Component {
    /// An arrow head.
    Arrow(Arrow),
    /// A pin marking a point.
    Bubble(Bubble),
    /// A straight line segment.
    Line(Line),
    /// A rectangle.
    Rect(Rect),
    /// An open polyline.
    Polyline(Polyline),
    /// A circle.
    Circle(Circle),
    /// A closed polygon.
    Polygon(Polygon),
    /// A text.
    Text(Text),
    /// A smooth curve through points.
    SmoothLine(SmoothLine),
    /// A monotone smooth curve through points.
    MonotoneSmoothLine(SmoothLine),
    /// Straight segments through points.
    StraightLine(StraightLine),
    /// The area under a smooth curve.
    SmoothLineFill(SmoothLineFill),
    /// The area under a monotone smooth curve.
    MonotoneSmoothLineFill(SmoothLineFill),
    /// The area under straight segments.
    StraightLineFill(StraightLineFill),
    /// A grid.
    Grid(Grid),
    /// An axis: its line, ticks and labels.
    Axis(Axis),
    /// A legend entry: its marker and label.
    Legend(Legend),
    /// A pie slice, or a ring segment.
    Pie(Pie),
    /// A filled band between two smooth curves.
    SmoothBand(SmoothBand),
    /// A filled band between two monotone smooth curves.
    MonotoneSmoothBand(SmoothBand),
    /// An annular sector with exact arcs.
    Sector(Sector),
    /// A band between two arcs of a circle.
    Ribbon(Ribbon),
    /// A filled shape of several outlines.
    Shape(Shape),
    /// An arbitrary SVG path element (used by graph/diagram renderers).
    RawPath(RawPath),
    /// Opens an SVG `<a href="...">` hyperlink wrapper (used by node links).
    LinkOpen {
        /// Target URL (already validated by a protocol allowlist).
        href: String,
        /// Optional SVG link target (`_blank`, `_self`, `_parent`, `_top`).
        target: Option<String>,
        /// Optional tooltip emitted as `<title>...</title>`.
        tooltip: Option<String>,
    },
    /// Closes an SVG `</a>` hyperlink wrapper.
    LinkClose,
    /// Opens an SVG `<g>` wrapper with optional `class`, `style`, and `<title>`.
    GroupOpen {
        /// Optional CSS class attribute.
        class: Option<String>,
        /// Optional inline style attribute.
        style: Option<String>,
        /// Optional `<title>...</title>` child element.
        title: Option<String>,
    },
    /// Closes an SVG `</g>` wrapper opened by [`Component::GroupOpen`].
    GroupClose,
}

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

/// An arbitrary SVG path element (used internally by graph/diagram renderers).
#[allow(dead_code)]
#[derive(Clone, PartialEq, Debug, Default)]
pub struct RawPath {
    /// Path data, as the `d` attribute of an SVG `<path>` takes it.
    pub d: String,
    /// Fill color; `None` (or a transparent color) is no fill.
    pub fill: Option<Color>,
    /// Stroke color; `None` is no stroke.
    pub stroke: Option<Color>,
    /// Stroke width; the path has no stroke unless it is above zero.
    pub stroke_width: f32,
    /// Dashes of the stroke, as `stroke-dasharray` takes them.
    pub stroke_dash_array: Option<String>,
    /// `stroke-linecap`, e.g. `"round"`.
    pub stroke_linecap: Option<&'static str>,
    /// `stroke-linejoin`, e.g. `"round"`.
    pub stroke_linejoin: Option<&'static str>,
    /// Translation applied to the path data.
    pub offset: (f32, f32),
    /// CSS class attribute of the SVG element.
    pub class: Option<String>,
    /// Inline style attribute of the SVG element.
    pub style: Option<String>,
    /// Optional native `<title>` child (hover tooltip / accessible name).
    pub title: Option<String>,
    /// `data-*` attributes, see [`Rect::dataset`].
    pub dataset: Vec<(String, String)>,
}

#[allow(dead_code)]
impl RawPath {
    pub(crate) fn write_svg(&self, out: &mut String) {
        if self.d.is_empty() {
            return;
        }
        let mut w = TagWriter::open(out, TAG_PATH);
        w.raw(ATTR_D, &self.d);
        if self.offset != (0.0, 0.0) {
            w.attr_raw_fn(ATTR_TRANSFORM, |out| {
                out.push_str("translate(");
                write_float(out, self.offset.0);
                out.push(',');
                write_float(out, self.offset.1);
                out.push(')');
            });
        }
        match self.fill {
            Some(c) if !c.is_transparent() => {
                w.color(ATTR_FILL, ATTR_FILL_OPACITY, Some(c));
            }
            _ => {
                w.raw(ATTR_FILL, "none");
            }
        }
        if self.stroke.is_some() && self.stroke_width > 0.0 {
            w.stroke_width(self.stroke_width, false)
                .color(ATTR_STROKE, ATTR_STROKE_OPACITY, self.stroke)
                .opt_text(
                    ATTR_STROKE_DASH_ARRAY,
                    self.stroke_dash_array.as_ref().filter(|d| !d.is_empty()),
                );
            if let Some(cap) = self.stroke_linecap {
                w.raw("stroke-linecap", cap);
            }
            if let Some(join) = self.stroke_linejoin {
                w.raw("stroke-linejoin", join);
            }
        }
        w.opt_text(ATTR_CLASS, self.class.as_ref())
            .opt_text(ATTR_STYLE, self.style.as_ref())
            .dataset(&self.dataset);
        w.close_with_title(&self.title);
    }
}
#[derive(Clone, PartialEq, Debug)]

/// A straight line segment between two points.
pub struct Line {
    /// Stroke color.
    pub color: Option<Color>,
    /// Stroke width.
    pub stroke_width: f32,
    /// X coordinate of the start point.
    pub left: f32,
    /// Y coordinate of the start point.
    pub top: f32,
    /// X coordinate of the end point.
    pub right: f32,
    /// Y coordinate of the end point.
    pub bottom: f32,
    // dash array
    /// SVG stroke dash array.
    pub stroke_dash_array: Option<String>,
    /// CSS class attribute of the SVG element.
    pub class: Option<String>,
    /// Inline style attribute of the SVG element.
    pub style: Option<String>,
    /// Optional native `<title>` child (hover tooltip / accessible name).
    pub title: Option<String>,
    /// `data-*` attributes, see [`Rect::dataset`].
    pub dataset: Vec<(String, String)>,
}

impl Default for Line {
    fn default() -> Self {
        Line {
            color: None,
            stroke_width: 1.0,
            left: 0.0,
            top: 0.0,
            right: 0.0,
            bottom: 0.0,
            stroke_dash_array: None,
            class: None,
            style: None,
            title: None,
            dataset: vec![],
        }
    }
}

impl Line {
    /// Returns `true` when this line carries no metadata beyond its stroke paint.
    #[inline]
    pub(crate) fn is_bare(&self) -> bool {
        self.class.is_none()
            && self.style.is_none()
            && self.title.is_none()
            && self.dataset.is_empty()
    }
    /// Renders the component to an SVG fragment.
    pub fn svg(&self) -> String {
        let mut out = String::new();
        self.write_svg(&mut out);
        out
    }
    pub(crate) fn write_svg(&self, out: &mut String) {
        if self.stroke_width <= 0.0 {
            return;
        }
        let mut w = TagWriter::open(out, TAG_LINE);
        w.stroke_width(self.stroke_width, false);
        self.write_coordinates(&mut w);
        w.color(ATTR_STROKE, ATTR_STROKE_OPACITY, self.color)
            .opt_text(ATTR_STROKE_DASH_ARRAY, self.stroke_dash_array.as_ref())
            .opt_text(ATTR_CLASS, self.class.as_ref())
            .opt_text(ATTR_STYLE, self.style.as_ref())
            .dataset(&self.dataset);
        w.close_with_title(&self.title);
    }
    /// Writes only the end points, for lines inside a `<g>` that carries the
    /// stroke attributes.
    pub(crate) fn write_bare(&self, out: &mut String) {
        let mut w = TagWriter::open(out, TAG_LINE);
        self.write_coordinates(&mut w);
        w.close();
    }
    fn write_coordinates(&self, w: &mut TagWriter<'_>) {
        w.float(ATTR_X1, self.left)
            .float(ATTR_Y1, self.top)
            .float(ATTR_X2, self.right)
            .float(ATTR_Y2, self.bottom);
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
/// A rectangle, optionally rounded and gradient-filled.
pub struct Rect {
    /// Stroke color.
    pub color: Option<Color>,
    /// Stroke width; `None` leaves it to the default of SVG, 1.
    pub stroke_width: Option<f32>,
    /// Fill (solid or gradient).
    pub fill: Option<Fill>,
    /// Left (x) coordinate.
    pub left: f32,
    /// Top (y) coordinate.
    pub top: f32,
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
    /// Corner radius on the x axis.
    pub rx: Option<f32>,
    /// Corner radius on the y axis.
    pub ry: Option<f32>,
    /// CSS class attribute of the SVG element.
    pub class: Option<String>,
    /// Inline style attribute of the SVG element.
    pub style: Option<String>,
    /// Optional native `<title>` child (hover tooltip / accessible name).
    pub title: Option<String>,
    /// SVG stroke dash array.
    pub stroke_dash_array: Option<String>,
    /// `data-*` attributes for the SVG element: `("date", "2026-01-05")` is
    /// written as `data-date="2026-01-05"`. Keys are limited to ASCII letters,
    /// digits, `-` and `_`; anything else is skipped, as are empty values.
    /// Empty by default, so charts that set none render exactly as before.
    pub dataset: Vec<(String, String)>,
}
impl Rect {
    /// Renders the component to an SVG fragment.
    pub fn svg(&self) -> String {
        let mut out = String::new();
        self.write_svg(&mut out, None);
        out
    }
    pub(crate) fn write_svg(&self, out: &mut String, grad_seen: Option<&mut HashSet<String>>) {
        if let Some(fill) = &self.fill {
            write_fill_svg_defs(out, fill, grad_seen);
        }
        let mut w = TagWriter::open(out, TAG_RECT);
        self.write_geometry(&mut w);
        w.color(ATTR_STROKE, ATTR_STROKE_OPACITY, self.color)
            .opt_stroke_width(self.stroke_width, false)
            .opt_text(
                ATTR_STROKE_DASH_ARRAY,
                self.stroke_dash_array.as_ref().filter(|d| !d.is_empty()),
            );
        if let Some(fill) = &self.fill {
            w.fill(fill, true);
        }
        w.opt_text(ATTR_CLASS, self.class.as_ref())
            .opt_text(ATTR_STYLE, self.style.as_ref())
            .dataset(&self.dataset);
        w.close_with_title(&self.title);
    }
    /// Writes geometry and non-paint attributes for rects inside a `<g>` that
    /// carries the paint attributes.
    pub(crate) fn write_svg_in_group(&self, out: &mut String) {
        let mut w = TagWriter::open(out, TAG_RECT);
        self.write_geometry(&mut w);
        w.opt_text(ATTR_CLASS, self.class.as_ref())
            .opt_text(ATTR_STYLE, self.style.as_ref())
            .dataset(&self.dataset);
        w.close_with_title(&self.title);
    }
    fn write_geometry(&self, w: &mut TagWriter<'_>) {
        if !is_zero_coord(self.left) {
            w.float(ATTR_X, self.left);
        }
        if !is_zero_coord(self.top) {
            w.float(ATTR_Y, self.top);
        }
        w.float(ATTR_WIDTH, self.width)
            .float(ATTR_HEIGHT, self.height);
        match (self.rx, self.ry) {
            (Some(rx), Some(ry)) if is_zero_coord(rx) && is_zero_coord(ry) => {}
            (Some(rx), Some(ry)) if same_tenth(rx, ry) => {
                w.float(ATTR_RX, rx);
            }
            (Some(rx), Some(ry)) => {
                w.float(ATTR_RX, rx).float(ATTR_RY, ry);
            }
            (Some(rx), None) if !is_zero_coord(rx) => {
                w.float(ATTR_RX, rx);
            }
            (None, Some(ry)) if !is_zero_coord(ry) => {
                w.float(ATTR_RY, ry);
            }
            _ => {}
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
/// A polyline through a list of points.
pub struct Polyline {
    /// Stroke color.
    pub color: Option<Color>,
    /// Stroke width.
    pub stroke_width: f32,
    /// The points of the line.
    pub points: Vec<Point>,
    /// CSS class attribute of the SVG element.
    pub class: Option<String>,
    /// Inline style attribute of the SVG element.
    pub style: Option<String>,
    /// Optional native `<title>` child (hover tooltip / accessible name).
    pub title: Option<String>,
    /// `data-*` attributes, see [`Rect::dataset`].
    pub dataset: Vec<(String, String)>,
}

impl Default for Polyline {
    fn default() -> Self {
        Polyline {
            color: None,
            stroke_width: 1.0,
            points: vec![],
            class: None,
            style: None,
            title: None,
            dataset: vec![],
        }
    }
}

impl Polyline {
    /// Renders the component to an SVG fragment.
    pub fn svg(&self) -> String {
        let mut out = String::new();
        self.write_svg(&mut out);
        out
    }
    pub(crate) fn write_svg(&self, out: &mut String) {
        if self.stroke_width <= 0.0 {
            return;
        }
        let mut w = TagWriter::open(out, TAG_POLYLINE);
        w.raw(ATTR_FILL, "none")
            .stroke_width(self.stroke_width, false);
        if !self.points.is_empty() {
            w.attr_raw_fn(ATTR_POINTS, |out| write_point_list(out, &self.points));
        }
        w.color(ATTR_STROKE, ATTR_STROKE_OPACITY, self.color)
            .opt_text(ATTR_CLASS, self.class.as_ref())
            .opt_text(ATTR_STYLE, self.style.as_ref())
            .dataset(&self.dataset);
        w.close_with_title(&self.title);
    }
}

#[derive(Clone, PartialEq, Debug)]
/// A circle.
pub struct Circle {
    /// Stroke color.
    pub stroke_color: Option<Color>,
    /// Fill color.
    pub fill: Option<Color>,
    /// Stroke width.
    pub stroke_width: f32,
    /// Dashes of the stroke, as `stroke-dasharray` takes them; `None` (or an
    /// empty string) is a solid one.
    pub stroke_dash_array: Option<String>,
    /// Center x coordinate.
    pub cx: f32,
    /// Center y coordinate.
    pub cy: f32,
    /// Radius.
    pub r: f32,
    /// Optional native `<title>` child (hover tooltip / accessible name).
    pub title: Option<String>,
    /// Optional CSS class (used for the hover-tooltip trigger).
    pub class: Option<String>,
    /// Inline style attribute of the SVG element.
    pub style: Option<String>,
    /// `data-*` attributes, see [`Rect::dataset`].
    pub dataset: Vec<(String, String)>,
}

impl Default for Circle {
    fn default() -> Self {
        Circle {
            stroke_color: None,
            fill: None,
            stroke_width: 1.0,
            stroke_dash_array: None,
            cx: 0.0,
            cy: 0.0,
            r: 3.0,
            title: None,
            class: None,
            style: None,
            dataset: vec![],
        }
    }
}

impl Circle {
    /// Renders the component to an SVG fragment.
    pub fn svg(&self) -> String {
        let mut out = String::new();
        self.write_svg(&mut out);
        out
    }
    pub(crate) fn write_svg(&self, out: &mut String) {
        let mut w = TagWriter::open(out, TAG_CIRCLE);
        self.write_geometry(&mut w);
        // A stroke width without a stroke color would be dead weight.
        if self.stroke_color.is_some() {
            w.stroke_width(self.stroke_width, false);
        }
        w.color(ATTR_STROKE, ATTR_STROKE_OPACITY, self.stroke_color)
            .opt_text(
                ATTR_STROKE_DASH_ARRAY,
                self.stroke_dash_array.as_ref().filter(|d| !d.is_empty()),
            );
        match self.fill {
            Some(color) => {
                let mut op_buf = [0u8; 4];
                w.raw(
                    ATTR_FILL_OPACITY,
                    Color::alpha_opacity_str(color.a, &mut op_buf),
                );
                let (hex, hex_len) = color.hex_compact_bytes();
                w.raw(
                    ATTR_FILL,
                    std::str::from_utf8(&hex[..hex_len]).unwrap_or(""),
                );
            }
            None => {
                w.raw(ATTR_FILL, "none");
            }
        }
        w.opt_text(ATTR_CLASS, self.class.as_ref())
            .opt_text(ATTR_STYLE, self.style.as_ref())
            .dataset(&self.dataset);
        w.close_with_title(&self.title);
    }
    /// Writes geometry and non-paint attributes for circles inside a `<g>` that
    /// carries the paint attributes.
    pub(crate) fn write_svg_in_group(&self, out: &mut String) {
        let mut w = TagWriter::open(out, TAG_CIRCLE);
        self.write_geometry(&mut w);
        w.opt_text(ATTR_CLASS, self.class.as_ref())
            .opt_text(ATTR_STYLE, self.style.as_ref())
            .dataset(&self.dataset);
        w.close_with_title(&self.title);
    }
    fn write_geometry(&self, w: &mut TagWriter<'_>) {
        w.float(ATTR_CX, self.cx)
            .float(ATTR_CY, self.cy)
            .float(ATTR_R, self.r);
    }
}

/// An arrow head marker pointing right from its tail notch.
#[derive(Clone, PartialEq, Debug)]
pub struct Arrow {
    /// X coordinate of the tail notch.
    pub x: f32,
    /// Y coordinate of the arrow centerline.
    pub y: f32,
    /// Width (and wing span) of the arrow head.
    pub width: f32,
    /// Fill and stroke color of the arrow head.
    pub stroke_color: Color,
}

impl Default for Arrow {
    fn default() -> Self {
        Arrow {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            stroke_color: Color::default(),
        }
    }
}

impl Arrow {
    /// Renders the arrow head to an SVG fragment.
    pub fn svg(&self) -> String {
        let mut out = String::new();
        self.write_svg(&mut out);
        out
    }
    pub(crate) fn write_svg(&self, out: &mut String) {
        let x_offset = self.width / 2.0;
        let y_offset = self.width / 2.0;
        let points = [
            Point {
                x: self.x,
                y: self.y,
            },
            Point {
                x: self.x - x_offset,
                y: self.y - y_offset,
            },
            Point {
                x: self.x + self.width,
                y: self.y,
            },
            Point {
                x: self.x - x_offset,
                y: self.y + y_offset,
            },
        ];
        BaseLine {
            color: Some(self.stroke_color),
            fill: Some(self.stroke_color),
            points: &points,
            stroke_width: 1.0,
            symbol: None,
            is_smooth: false,
            monotone_y: false,
            step: None,
            close: true,
            stroke_dash_array: None,
            class: None,
            style: None,
            path_length: None,
        }
        .write_svg(out);
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
/// A closed polygon through a list of points.
pub struct Polygon {
    /// Stroke color.
    pub color: Option<Color>,
    /// Fill color.
    pub fill: Option<Color>,
    /// Optional gradient fill; when set it overrides `fill`.
    pub gradient: Option<Fill>,
    /// The vertices of the polygon.
    pub points: Vec<Point>,
    /// CSS class attribute of the SVG element.
    pub class: Option<String>,
    /// Inline style attribute of the SVG element.
    pub style: Option<String>,
    /// Optional native `<title>` child (hover tooltip / accessible name).
    pub title: Option<String>,
    /// `data-*` attributes, see [`Rect::dataset`].
    pub dataset: Vec<(String, String)>,
}

impl Polygon {
    /// Renders the component to an SVG fragment.
    pub fn svg(&self) -> String {
        let mut out = String::new();
        self.write_svg(&mut out, None);
        out
    }
    pub(crate) fn write_svg(&self, out: &mut String, grad_seen: Option<&mut HashSet<String>>) {
        if self.points.is_empty() {
            return;
        }
        if let Some(ref fill) = self.gradient {
            write_fill_svg_defs(out, fill, grad_seen);
        }
        let mut w = TagWriter::open(out, TAG_POLYGON);
        w.attr_raw_fn(ATTR_POINTS, |out| write_point_list(out, &self.points))
            .color(ATTR_STROKE, ATTR_STROKE_OPACITY, self.color);
        if let Some(ref fill) = self.gradient {
            w.fill(fill, false);
        } else {
            w.color(ATTR_FILL, ATTR_FILL_OPACITY, self.fill);
        }
        w.opt_text(ATTR_CLASS, self.class.as_ref())
            .opt_text(ATTR_STYLE, self.style.as_ref())
            .dataset(&self.dataset);
        w.close_with_title(&self.title);
    }
    /// Writes points and non-paint attributes for polygons inside a `<g>` that
    /// carries the paint attributes.
    pub(crate) fn write_svg_in_group(&self, out: &mut String) {
        if self.points.is_empty() {
            return;
        }
        let mut w = TagWriter::open(out, TAG_POLYGON);
        w.attr_raw_fn(ATTR_POINTS, |out| write_point_list(out, &self.points))
            .opt_text(ATTR_CLASS, self.class.as_ref())
            .opt_text(ATTR_STYLE, self.style.as_ref())
            .dataset(&self.dataset);
        w.close_with_title(&self.title);
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
/// A filled shape of one or several closed outlines, such as a region of a
/// map with its islands. An outline inside another one is a hole in it.
pub struct Shape {
    /// Stroke color of the outlines.
    pub color: Option<Color>,
    /// Stroke width of the outlines.
    pub stroke_width: f32,
    /// Fill color.
    pub fill: Option<Color>,
    /// The outlines, each a list of corners; they are closed by themselves.
    pub rings: Vec<Vec<Point>>,
    /// CSS class attribute of the SVG element.
    pub class: Option<String>,
    /// Inline style attribute of the SVG element.
    pub style: Option<String>,
    /// Optional native `<title>` child (hover tooltip / accessible name).
    pub title: Option<String>,
    /// `data-*` attributes, see [`Rect::dataset`].
    pub dataset: Vec<(String, String)>,
}

impl Shape {
    /// Renders the component to an SVG fragment.
    pub fn svg(&self) -> String {
        let mut out = String::new();
        self.write_svg(&mut out);
        out
    }
    pub(crate) fn write_svg(&self, out: &mut String) {
        if !self.rings.iter().any(|ring| ring.len() > 1) {
            return;
        }
        let mut w = TagWriter::open(out, TAG_PATH);
        w.attr_raw_fn(ATTR_D, |out| {
            let mut pb = PathBuilder::new(out);
            for ring in self.rings.iter().filter(|ring| ring.len() > 1) {
                write_straight_path_into(&mut pb, ring, true);
            }
        });
        // An outline inside another one is cut out of it.
        if self.rings.len() > 1 {
            w.raw("fill-rule", "evenodd");
        }
        w.color(ATTR_FILL, ATTR_FILL_OPACITY, self.fill);
        if self.color.is_some() && self.stroke_width > 0.0 {
            w.stroke_width(self.stroke_width, false).color(
                ATTR_STROKE,
                ATTR_STROKE_OPACITY,
                self.color,
            );
        }
        w.opt_text(ATTR_CLASS, self.class.as_ref())
            .opt_text(ATTR_STYLE, self.style.as_ref())
            .dataset(&self.dataset);
        w.close_with_title(&self.title);
    }
}

/// A pin-shaped marker pointing downward to `(x, y + 1.5 * r)`.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Bubble {
    /// Radius of the circular head.
    pub r: f32,
    /// X coordinate of the circular head center.
    pub x: f32,
    /// Y coordinate of the circular head center.
    pub y: f32,
    /// Fill color of the pin.
    pub fill: Color,
}

impl Bubble {
    /// Writes the SVG path data for this bubble pin into `out`.
    pub(crate) fn write_path(&self, out: &mut String) {
        let first = get_pie_point(self.x, self.y, self.r, -140.0);
        let last = get_pie_point(self.x, self.y, self.r, 140.0);
        let mut pb = PathBuilder::new(out);
        pb.move_to(first.x, first.y);
        pb.arc_to(self.r, self.r, 0.0, 0, 1, self.x - self.r, self.y);
        pb.arc_to(self.r, self.r, 0.0, 0, 1, self.x + self.r, self.y);
        pb.arc_to(self.r, self.r, 0.0, 0, 1, last.x, last.y);
        pb.line_to(self.x, self.y + self.r * 1.5);
        pb.close();
    }
    /// Returns the SVG path data for this bubble pin.
    pub(crate) fn path(&self) -> String {
        let mut out = String::new();
        self.write_path(&mut out);
        out
    }
    pub(crate) fn write_svg(&self, out: &mut String) {
        let mut w = TagWriter::open(out, TAG_PATH);
        w.attr_raw_fn(ATTR_D, |out| self.write_path(out)).color(
            ATTR_FILL,
            ATTR_FILL_OPACITY,
            Some(self.fill),
        );
        w.close();
    }
    /// Renders the bubble pin to an SVG fragment.
    pub fn svg(&self) -> String {
        let mut out = String::new();
        self.write_svg(&mut out);
        out
    }
}

/// An inline styled text run inside a [`Text`] element, rendered as `<tspan>`.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct TextSpan {
    /// Text content of this run.
    pub text: String,
    /// Emit `font-weight="bold"` on this `<tspan>`.
    pub bold: bool,
    /// Emit `font-style="italic"` on this `<tspan>`.
    pub italic: bool,
}

#[derive(Clone, PartialEq, Debug, Default)]
/// A text element.
pub struct Text {
    /// The text content.
    pub text: String,
    /// Font family.
    pub font_family: Option<String>,
    /// Font size.
    pub font_size: Option<f32>,
    /// Font color.
    pub font_color: Option<Color>,
    /// Line height.
    pub line_height: Option<f32>,
    /// X coordinate.
    pub x: Option<f32>,
    /// Y coordinate.
    pub y: Option<f32>,
    /// X offset.
    pub dx: Option<f32>,
    /// Y offset.
    pub dy: Option<f32>,
    /// Font weight, e.g. `"bold"`.
    pub font_weight: Option<String>,
    /// Font style, e.g. `"italic"`.
    pub font_style: Option<String>,
    /// SVG transform attribute.
    pub transform: Option<String>,
    /// SVG dominant-baseline attribute.
    pub dominant_baseline: Option<String>,
    /// SVG text-anchor attribute.
    pub text_anchor: Option<String>,
    /// SVG alignment-baseline attribute.
    pub alignment_baseline: Option<String>,
    /// CSS class attribute of the SVG element.
    pub class: Option<String>,
    /// Inline style attribute of the SVG element.
    pub style: Option<String>,
    /// Optional inline styled spans; when non-empty, rendered as `<tspan>`
    /// children instead of `text`.
    pub spans: Vec<TextSpan>,
}

impl Text {
    /// Renders the component to an SVG fragment.
    pub fn svg(&self) -> String {
        let mut out = String::new();
        self.write_svg(&mut out);
        out
    }
    pub(crate) fn write_svg(&self, out: &mut String) {
        self.write_svg_with_font(out, None);
    }
    pub(crate) fn write_svg_with_font(&self, out: &mut String, default_font: Option<&str>) {
        self.write_svg_with_options(out, default_font, false);
    }
    pub(crate) fn write_svg_with_options(
        &self,
        out: &mut String,
        default_font: Option<&str>,
        text_as_paths: bool,
    ) {
        if self.spans.is_empty() && self.text.is_empty() {
            return;
        }
        if text_as_paths {
            self.write_svg_as_paths(out, default_font, true);
            return;
        }
        let mut w = TagWriter::open(out, TAG_TEXT);
        w.opt_float(ATTR_FONT_SIZE, self.font_size)
            .opt_float(ATTR_X, self.x)
            .opt_float(ATTR_Y, self.y)
            .opt_float(ATTR_DX, self.dx)
            .opt_float(ATTR_DY, self.dy)
            .opt_text(
                ATTR_FONT_WEIGHT,
                self.font_weight.as_ref().filter(|v| v.as_str() != "normal"),
            )
            .opt_text(
                ATTR_FONT_STYLE,
                self.font_style.as_ref().filter(|v| v.as_str() != "normal"),
            )
            .opt_text(ATTR_TRANSFORM, self.transform.as_ref())
            .opt_text(
                ATTR_DOMINANT_BASELINE,
                self.dominant_baseline
                    .as_ref()
                    .filter(|v| v.as_str() != "auto"),
            )
            .opt_text(
                ATTR_TEXT_ANCHOR,
                self.text_anchor.as_ref().filter(|v| v.as_str() != "start"),
            )
            .opt_text(ATTR_ALIGNMENT_BASELINE, self.alignment_baseline.as_ref())
            .opt_text(
                ATTR_FONT_FAMILY,
                self.font_family
                    .as_ref()
                    .filter(|ff| Some(ff.as_str()) != default_font),
            )
            .color(ATTR_FILL, ATTR_FILL_OPACITY, self.font_color)
            .opt_text(ATTR_CLASS, self.class.as_ref())
            .opt_text(ATTR_STYLE, self.style.as_ref());
        self.write_content(w);
    }
    pub(crate) fn plain_label(&self) -> Cow<'_, str> {
        if self.spans.is_empty() {
            return Cow::Borrowed(&self.text);
        }
        let total: usize = self.spans.iter().map(|s| s.text.len()).sum();
        let mut label = String::with_capacity(total);
        for s in &self.spans {
            label.push_str(&s.text);
        }
        Cow::Owned(label)
    }
    pub(crate) fn write_svg_as_paths(
        &self,
        out: &mut String,
        default_font: Option<&str>,
        emit_fill: bool,
    ) {
        if self.spans.is_empty() && self.text.is_empty() {
            return;
        }
        let runs: Vec<font::TextPathRun<'_>> = self
            .spans
            .iter()
            .map(|s| font::TextPathRun {
                text: &s.text,
                bold: s.bold,
                italic: s.italic,
            })
            .collect();
        let spec = font::TextPathSpec {
            font_family: self
                .font_family
                .as_deref()
                .filter(|s| !s.is_empty())
                .or(default_font),
            font_size: self.font_size,
            font_weight: self.font_weight.as_deref(),
            font_style: self.font_style.as_deref(),
            x: self.x,
            y: self.y,
            dx: self.dx,
            dy: self.dy,
            line_height: self.line_height,
            dominant_baseline: self.dominant_baseline.as_deref(),
            alignment_baseline: self.alignment_baseline.as_deref(),
            text_anchor: self.text_anchor.as_deref(),
            text: &self.text,
            runs: &runs,
        };
        let path_d = font::text_to_svg_path(&spec);
        let label = self.plain_label();
        let mut w = TagWriter::open(out, TAG_GROUP);
        w.text(ATTR_ARIA_LABEL, &label)
            .opt_text(ATTR_TRANSFORM, self.transform.as_ref());
        if emit_fill {
            w.color(ATTR_FILL, ATTR_FILL_OPACITY, self.font_color);
        }
        w.opt_text(ATTR_CLASS, self.class.as_ref())
            .opt_text(ATTR_STYLE, self.style.as_ref());
        if path_d.is_empty() {
            w.close();
        } else {
            w.close_with_fn(|out| {
                out.push_str("<path d=\"");
                out.push_str(&path_d);
                out.push_str("\"/>");
            });
        }
    }
    pub(crate) fn write_svg_in_group_opts(&self, out: &mut String, emit_text_anchor: bool) {
        self.write_svg_in_group_with_options(out, emit_text_anchor, None, false);
    }
    pub(crate) fn write_svg_in_group_with_options(
        &self,
        out: &mut String,
        emit_text_anchor: bool,
        default_font: Option<&str>,
        text_as_paths: bool,
    ) {
        if self.spans.is_empty() && self.text.is_empty() {
            return;
        }
        if text_as_paths {
            self.write_svg_as_paths(out, default_font, false);
            return;
        }
        let mut w = TagWriter::open(out, TAG_TEXT);
        w.opt_float(ATTR_X, self.x)
            .opt_float(ATTR_Y, self.y)
            .opt_float(ATTR_DX, self.dx)
            .opt_float(ATTR_DY, self.dy)
            .opt_text(ATTR_TRANSFORM, self.transform.as_ref());
        if emit_text_anchor {
            w.opt_text(
                ATTR_TEXT_ANCHOR,
                self.text_anchor.as_ref().filter(|v| v.as_str() != "start"),
            );
        }
        w.opt_text(ATTR_CLASS, self.class.as_ref())
            .opt_text(ATTR_STYLE, self.style.as_ref());
        self.write_content(w);
    }
    fn write_content(&self, w: TagWriter<'_>) {
        if self.spans.is_empty() {
            w.close_with_fn(|out| write_escaped_text(out, &self.text));
        } else {
            w.close_with_fn(|out| {
                for span in &self.spans {
                    if span.text.is_empty() {
                        continue;
                    }
                    if !span.bold && !span.italic {
                        write_escaped_text(out, &span.text);
                    } else {
                        out.push_str("<tspan");
                        if span.bold {
                            out.push_str(" font-weight=\"bold\"");
                        }
                        if span.italic {
                            out.push_str(" font-style=\"italic\"");
                        }
                        out.push('>');
                        write_escaped_text(out, &span.text);
                        out.push_str("</tspan>");
                    }
                }
            });
        }
    }
}

/// Opens the `<g>` that carries the paint shared by every symbol of a line,
/// so the per-point shapes only carry their geometry.
fn open_symbol_fill_group(out: &mut String, fill: Option<Color>) {
    let mut w = TagWriter::open(out, TAG_GROUP);
    match fill {
        Some(color) => {
            w.color(ATTR_FILL, ATTR_FILL_OPACITY, Some(color));
        }
        None => {
            w.raw(ATTR_FILL, "none");
        }
    }
    w.out.push('>');
}

fn write_circle_symbols(
    out: &mut String,
    points: &[Point],
    r: f32,
    fill: Option<Color>,
    in_outer: bool,
) {
    if points.is_empty() {
        return;
    }
    if !in_outer {
        open_symbol_fill_group(out, fill);
    }
    for p in points {
        let mut w = TagWriter::open(out, TAG_CIRCLE);
        w.float(ATTR_CX, p.x).float(ATTR_CY, p.y).float(ATTR_R, r);
        w.close();
    }
    if !in_outer {
        out.push_str("</g>");
    }
}

fn write_rect_symbols(
    out: &mut String,
    points: &[Point],
    r: f32,
    fill: Option<Color>,
    in_outer: bool,
) {
    if points.is_empty() {
        return;
    }
    if !in_outer {
        open_symbol_fill_group(out, fill);
    }
    let size = r * 2.0;
    for p in points {
        let mut w = TagWriter::open(out, TAG_RECT);
        let x = p.x - r;
        let y = p.y - r;
        if !is_zero_coord(x) {
            w.float(ATTR_X, x);
        }
        if !is_zero_coord(y) {
            w.float(ATTR_Y, y);
        }
        w.float(ATTR_WIDTH, size).float(ATTR_HEIGHT, size);
        w.close();
    }
    if !in_outer {
        out.push_str("</g>");
    }
}

fn write_triangle_symbols(
    out: &mut String,
    points: &[Point],
    r: f32,
    fill: Option<Color>,
    in_outer: bool,
) {
    if points.is_empty() {
        return;
    }
    if !in_outer {
        open_symbol_fill_group(out, fill);
    }
    let dx = r * 0.866;
    let dy = r * 0.5;
    for p in points {
        let pts = [
            Point { x: p.x, y: p.y - r },
            Point {
                x: p.x + dx,
                y: p.y + dy,
            },
            Point {
                x: p.x - dx,
                y: p.y + dy,
            },
        ];
        let mut w = TagWriter::open(out, TAG_POLYGON);
        w.attr_raw_fn(ATTR_POINTS, |out| write_point_list(out, &pts));
        w.close();
    }
    if !in_outer {
        out.push_str("</g>");
    }
}

fn write_diamond_symbols(
    out: &mut String,
    points: &[Point],
    r: f32,
    fill: Option<Color>,
    in_outer: bool,
) {
    if points.is_empty() {
        return;
    }
    if !in_outer {
        open_symbol_fill_group(out, fill);
    }
    for p in points {
        let pts = [
            Point { x: p.x, y: p.y - r },
            Point { x: p.x + r, y: p.y },
            Point { x: p.x, y: p.y + r },
            Point { x: p.x - r, y: p.y },
        ];
        let mut w = TagWriter::open(out, TAG_POLYGON);
        w.attr_raw_fn(ATTR_POINTS, |out| write_point_list(out, &pts));
        w.close();
    }
    if !in_outer {
        out.push_str("</g>");
    }
}

#[derive(Clone, PartialEq, Debug)]
/// A pie / donut slice.
pub struct Pie {
    /// Fill (solid or gradient).
    pub fill: Fill,
    /// Stroke color.
    pub stroke_color: Option<Color>,
    /// Center x coordinate.
    pub cx: f32,
    /// Center y coordinate.
    pub cy: f32,
    /// Outer radius.
    pub r: f32,
    /// Inner radius; a value above zero renders a donut slice.
    pub ir: f32,
    /// Start angle in degrees.
    pub start_angle: f32,
    /// Sweep angle in degrees.
    pub delta: f32,
    /// Corner radius of the outer edge.
    pub border_radius: f32,
    /// CSS class attribute of the SVG element.
    pub class: Option<String>,
    /// Inline style attribute of the SVG element.
    pub style: Option<String>,
    /// Optional native `<title>` child (hover tooltip / accessible name).
    pub title: Option<String>,
    /// `data-*` attributes, see [`Rect::dataset`].
    pub dataset: Vec<(String, String)>,
}

impl Default for Pie {
    fn default() -> Self {
        Pie {
            fill: Fill::Solid((0, 0, 0).into()),
            stroke_color: None,
            cx: 0.0,
            cy: 0.0,
            r: 250.0,
            ir: 60.0,
            start_angle: 0.0,
            delta: 0.0,
            border_radius: 8.0,
            class: None,
            style: None,
            title: None,
            dataset: vec![],
        }
    }
}

struct PathPaint<'a> {
    fill: &'a Fill,
    stroke_color: Option<Color>,
    class: Option<&'a String>,
    style: Option<&'a String>,
    dataset: &'a [(String, String)],
    title: &'a Option<String>,
}

fn write_filled_path_svg(
    out: &mut String,
    paint: PathPaint<'_>,
    grad_seen: Option<&mut HashSet<String>>,
    write_d: impl FnOnce(&mut String),
) {
    write_fill_svg_defs(out, paint.fill, grad_seen);
    let mut w = TagWriter::open(out, TAG_PATH);
    w.attr_raw_fn(ATTR_D, write_d);
    w.fill(paint.fill, false);
    if let Some(color) = paint.stroke_color {
        w.color(ATTR_STROKE, ATTR_STROKE_OPACITY, Some(color));
    }
    w.opt_text(ATTR_CLASS, paint.class)
        .opt_text(ATTR_STYLE, paint.style)
        .dataset(paint.dataset);
    w.close_with_title(paint.title);
}

impl Pie {
    /// Writes the SVG path data for this pie slice into `out`.
    pub(crate) fn write_path(&self, out: &mut String) {
        let r = self.r;
        let ir = self.ir;
        let mut border_radius = self.border_radius;
        if border_radius != 0.0 && self.r - self.ir < border_radius {
            border_radius = 2.0;
        }
        let border_angle = 2.0_f32;
        let start_angle = self.start_angle;
        let end_angle = start_angle + self.delta;

        let mut pb = PathBuilder::new(out);
        // 左下角第一个点
        if self.ir == 0.0 {
            pb.move_to(self.cx, self.cy);
        } else {
            let point = get_pie_point(self.cx, self.cy, self.ir + border_radius, start_angle);
            pb.move_to(point.x, point.y);
        }

        // 左侧直线
        let point = get_pie_point(self.cx, self.cy, self.r - border_radius, start_angle);
        pb.line_to(point.x, point.y);

        // 左上圆角
        let point = get_pie_point(self.cx, self.cy, self.r, start_angle + border_angle);
        pb.arc_to(border_radius, border_radius, 0.0, 0, 1, point.x, point.y);

        // 大圆弧
        // 如果过大，要先划一半
        if self.delta > 180.0 {
            let point = get_pie_point(
                self.cx,
                self.cy,
                self.r,
                self.start_angle + 180.0 - border_angle,
            );
            pb.arc_to(r, r, 0.0, 0, 1, point.x, point.y);
        }

        let point = get_pie_point(self.cx, self.cy, self.r, end_angle - border_angle);
        pb.arc_to(r, r, 0.0, 0, 1, point.x, point.y);

        // 右上圆角
        let point = get_pie_point(self.cx, self.cy, self.r - border_radius, end_angle);
        pb.arc_to(border_radius, border_radius, 0.0, 0, 1, point.x, point.y);

        // 右侧直线
        let point = get_pie_point(self.cx, self.cy, self.ir + border_radius, end_angle);
        pb.line_to(point.x, point.y);

        if self.ir > 0.0 {
            // 右下圆角
            let point = get_pie_point(self.cx, self.cy, self.ir, end_angle - border_angle);
            pb.arc_to(border_radius, border_radius, 0.0, 0, 1, point.x, point.y);

            // 小圆弧
            // 如果过大，要先划一半
            if self.delta > 180.0 {
                let point = get_pie_point(self.cx, self.cy, self.ir, end_angle - 180.0);
                pb.arc_to(ir, ir, 0.0, 0, 0, point.x, point.y);
            }

            let point = get_pie_point(self.cx, self.cy, self.ir, start_angle + border_angle);
            pb.arc_to(ir, ir, 0.0, 0, 0, point.x, point.y);

            // 左下圆角
            let point = get_pie_point(self.cx, self.cy, self.ir + border_radius, start_angle);
            pb.arc_to(border_radius, border_radius, 0.0, 0, 1, point.x, point.y);
        }

        pb.close();
    }
    /// Returns the SVG path data for this pie slice.
    pub(crate) fn path(&self) -> String {
        let mut out = String::new();
        self.write_path(&mut out);
        out
    }
    /// Renders the component to an SVG fragment.
    pub fn svg(&self) -> String {
        self.svg_with_grad_seen(None)
    }
    pub(crate) fn svg_with_grad_seen(&self, grad_seen: Option<&mut HashSet<String>>) -> String {
        let mut out = String::new();
        self.write_svg(&mut out, grad_seen);
        out
    }
    pub(crate) fn write_svg(&self, out: &mut String, grad_seen: Option<&mut HashSet<String>>) {
        write_filled_path_svg(
            out,
            PathPaint {
                fill: &self.fill,
                stroke_color: self.stroke_color,
                class: self.class.as_ref(),
                style: self.style.as_ref(),
                dataset: &self.dataset,
                title: &self.title,
            },
            grad_seen,
            |out| self.write_path(out),
        );
    }
}

#[derive(Clone, PartialEq, Debug)]
/// An annular sector: the part of a ring between two angles, drawn with
/// exact arcs however thin it is — the bar of a polar chart.
pub struct Sector {
    /// Fill (solid or gradient).
    pub fill: Fill,
    /// Center x coordinate.
    pub cx: f32,
    /// Center y coordinate.
    pub cy: f32,
    /// Outer radius.
    pub r: f32,
    /// Inner radius; 0 renders a wedge from the center.
    pub ir: f32,
    /// Start angle in degrees, clockwise from 12 o'clock.
    pub start_angle: f32,
    /// Sweep angle in degrees, clockwise; a negative sweep runs backwards
    /// from the start angle, and 360 or more is the whole ring.
    pub delta: f32,
    /// Rounds both ends with a half circle (which reaches past the angles).
    pub round_cap: bool,
    /// CSS class attribute of the SVG element.
    pub class: Option<String>,
    /// Inline style attribute of the SVG element.
    pub style: Option<String>,
    /// Optional native `<title>` child (hover tooltip / accessible name).
    pub title: Option<String>,
    /// `data-*` attributes, see [`Rect::dataset`].
    pub dataset: Vec<(String, String)>,
}

impl Default for Sector {
    fn default() -> Self {
        Sector {
            fill: Fill::Solid((0, 0, 0).into()),
            cx: 0.0,
            cy: 0.0,
            r: 0.0,
            ir: 0.0,
            start_angle: 0.0,
            delta: 0.0,
            round_cap: false,
            class: None,
            style: None,
            title: None,
            dataset: vec![],
        }
    }
}

impl Sector {
    /// Renders the component to an SVG fragment.
    pub fn svg(&self) -> String {
        self.svg_with_grad_seen(None)
    }
    /// Writes the outline of the sector as path data into `out`.
    pub(crate) fn write_path(&self, out: &mut String) {
        let r = self.r.max(0.0);
        let ir = self.ir.clamp(0.0, r);
        // A backwards sweep is the same shape started from its other end.
        let (start, delta) = if self.delta < 0.0 {
            (self.start_angle + self.delta, -self.delta)
        } else {
            (self.start_angle, self.delta)
        };
        let end = start + delta;
        let mut pb = PathBuilder::new(out);

        // The whole ring: an arc cannot end where it starts, so each circle
        // is two halves; the hole runs the other way round to stay empty.
        if delta >= 360.0 {
            let p_start = get_pie_point(self.cx, self.cy, r, start);
            let p_mid = get_pie_point(self.cx, self.cy, r, start + 180.0);
            pb.move_to(p_start.x, p_start.y);
            pb.arc_to(r, r, 0.0, 1, 1, p_mid.x, p_mid.y);
            pb.arc_to(r, r, 0.0, 1, 1, p_start.x, p_start.y);
            pb.close();
            if ir > 0.0 {
                let p_start = get_pie_point(self.cx, self.cy, ir, start);
                let p_mid = get_pie_point(self.cx, self.cy, ir, start + 180.0);
                pb.move_to(p_start.x, p_start.y);
                pb.arc_to(ir, ir, 0.0, 1, 0, p_mid.x, p_mid.y);
                pb.arc_to(ir, ir, 0.0, 1, 0, p_start.x, p_start.y);
                pb.close();
            }
            return;
        }

        let large = u8::from(delta > 180.0);
        let cap = (r - ir) / 2.0;
        let p_r_start = get_pie_point(self.cx, self.cy, r, start);
        let p_r_end = get_pie_point(self.cx, self.cy, r, end);
        pb.move_to(p_r_start.x, p_r_start.y);
        pb.arc_to(r, r, 0.0, large, 1, p_r_end.x, p_r_end.y);

        // Down the far end, round or straight.
        let p_ir_end = get_pie_point(self.cx, self.cy, ir, end);
        if self.round_cap {
            pb.arc_to(cap, cap, 0.0, 0, 1, p_ir_end.x, p_ir_end.y);
        } else {
            pb.line_to(p_ir_end.x, p_ir_end.y);
        }
        // Back along the inner edge; a wedge has only its tip there.
        if ir > 0.0 {
            let p_ir_start = get_pie_point(self.cx, self.cy, ir, start);
            pb.arc_to(ir, ir, 0.0, large, 0, p_ir_start.x, p_ir_start.y);
        }
        if self.round_cap {
            pb.arc_to(cap, cap, 0.0, 0, 1, p_r_start.x, p_r_start.y);
        }
        pb.close();
    }
    /// The outline of the sector as path data.
    pub(crate) fn path(&self) -> String {
        let mut out = String::new();
        self.write_path(&mut out);
        out
    }
    pub(crate) fn svg_with_grad_seen(&self, grad_seen: Option<&mut HashSet<String>>) -> String {
        let mut out = String::new();
        self.write_svg(&mut out, grad_seen);
        out
    }
    pub(crate) fn write_svg(&self, out: &mut String, grad_seen: Option<&mut HashSet<String>>) {
        write_filled_path_svg(
            out,
            PathPaint {
                fill: &self.fill,
                stroke_color: None,
                class: self.class.as_ref(),
                style: self.style.as_ref(),
                dataset: &self.dataset,
                title: &self.title,
            },
            grad_seen,
            |out| self.write_path(out),
        );
    }
}

#[derive(Clone, PartialEq, Debug)]
/// The band between two arcs of a circle, drawn in towards its center on
/// the way from one to the other: the link of a chord diagram.
pub struct Ribbon {
    /// Fill (solid or gradient).
    pub fill: Fill,
    /// Center x coordinate.
    pub cx: f32,
    /// Center y coordinate.
    pub cy: f32,
    /// Radius of the circle both arcs lie on.
    pub r: f32,
    /// Start and end angle of the first arc, in degrees clockwise from
    /// 12 o'clock.
    pub source: (f32, f32),
    /// Start and end angle of the second arc. The same angles as `source`
    /// draw a band that leaves its arc and comes back to it.
    pub target: (f32, f32),
    /// CSS class attribute of the SVG element.
    pub class: Option<String>,
    /// Inline style attribute of the SVG element.
    pub style: Option<String>,
    /// Optional native `<title>` child (hover tooltip / accessible name).
    pub title: Option<String>,
    /// `data-*` attributes, see [`Rect::dataset`].
    pub dataset: Vec<(String, String)>,
}

impl Default for Ribbon {
    fn default() -> Self {
        Ribbon {
            fill: Fill::Solid((0, 0, 0).into()),
            cx: 0.0,
            cy: 0.0,
            r: 0.0,
            source: (0.0, 0.0),
            target: (0.0, 0.0),
            class: None,
            style: None,
            title: None,
            dataset: vec![],
        }
    }
}

impl Ribbon {
    /// Renders the component to an SVG fragment.
    pub fn svg(&self) -> String {
        self.svg_with_grad_seen(None)
    }
    /// Writes the outline of the ribbon as path data into `out`.
    pub(crate) fn write_path(&self, out: &mut String) {
        let r = self.r.max(0.0);
        // An arc cannot end where it starts: a full turn stops just short.
        let ordered = |(a, b): (f32, f32)| {
            let (from, to) = if a <= b { (a, b) } else { (b, a) };
            (from, to.min(from + 359.9))
        };
        let (source, target) = (ordered(self.source), ordered(self.target));
        let p_s0 = get_pie_point(self.cx, self.cy, r, source.0);
        let p_s1 = get_pie_point(self.cx, self.cy, r, source.1);
        let mut pb = PathBuilder::new(out);
        pb.move_to(p_s0.x, p_s0.y);
        pb.arc_to(
            r,
            r,
            0.0,
            u8::from(source.1 - source.0 > 180.0),
            1,
            p_s1.x,
            p_s1.y,
        );
        if source == target {
            pb.quad_to(self.cx, self.cy, p_s0.x, p_s0.y);
            pb.close();
            return;
        }
        let p_t0 = get_pie_point(self.cx, self.cy, r, target.0);
        let p_t1 = get_pie_point(self.cx, self.cy, r, target.1);
        pb.quad_to(self.cx, self.cy, p_t0.x, p_t0.y);
        pb.arc_to(
            r,
            r,
            0.0,
            u8::from(target.1 - target.0 > 180.0),
            1,
            p_t1.x,
            p_t1.y,
        );
        pb.quad_to(self.cx, self.cy, p_s0.x, p_s0.y);
        pb.close();
    }
    /// The outline of the ribbon as path data: along the first arc, across
    /// to the second one, along it, and back.
    pub(crate) fn path(&self) -> String {
        let mut out = String::new();
        self.write_path(&mut out);
        out
    }
    pub(crate) fn svg_with_grad_seen(&self, grad_seen: Option<&mut HashSet<String>>) -> String {
        let mut out = String::new();
        self.write_svg(&mut out, grad_seen);
        out
    }
    pub(crate) fn write_svg(&self, out: &mut String, grad_seen: Option<&mut HashSet<String>>) {
        write_filled_path_svg(
            out,
            PathPaint {
                fill: &self.fill,
                stroke_color: None,
                class: self.class.as_ref(),
                style: self.style.as_ref(),
                dataset: &self.dataset,
                title: &self.title,
            },
            grad_seen,
            |out| self.write_path(out),
        );
    }
}

/// The corners of the stepped line through `points`: between two points
/// the line runs level, and changes to the next value where `step` says.
pub(crate) fn step_points(points: &[Point], step: LineStep) -> Vec<Point> {
    let mut stepped = Vec::with_capacity(points.len() * 3);
    for (i, point) in points.iter().enumerate() {
        if i > 0 {
            let prev = points[i - 1];
            match step {
                LineStep::Start => stepped.push((prev.x, point.y).into()),
                LineStep::End => stepped.push((point.x, prev.y).into()),
                LineStep::Middle => {
                    let middle = (prev.x + point.x) / 2.0;
                    stepped.push((middle, prev.y).into());
                    stepped.push((middle, point.y).into());
                }
            }
        }
        stepped.push(*point);
    }
    stepped
}

struct BaseLine<'a> {
    pub color: Option<Color>,
    pub fill: Option<Color>,
    pub points: &'a [Point],
    pub stroke_width: f32,
    pub symbol: Option<Symbol>,
    pub is_smooth: bool,
    pub monotone_y: bool,
    /// Draws the path as steps; the symbols stay on the points.
    pub step: Option<LineStep>,
    pub close: bool,
    pub stroke_dash_array: Option<String>,
    pub class: Option<String>,
    pub style: Option<String>,
    pub path_length: Option<f32>,
}

/// `x,y x,y` point list used by `<polyline>` and `<polygon>`.
fn write_point_list(out: &mut String, points: &[Point]) {
    for (i, p) in points.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        write_float(out, p.x);
        out.push(',');
        write_float(out, p.y);
    }
}

/// Compact straight path data via `PathBuilder`. `close` appends `z`.
pub(crate) fn write_straight_path_into(pb: &mut PathBuilder<'_>, points: &[Point], close: bool) {
    for (index, p) in points.iter().enumerate() {
        if index == 0 {
            pb.move_to(p.x, p.y);
        } else {
            pb.line_to(p.x, p.y);
        }
    }
    if close && !points.is_empty() {
        pb.close();
    }
}

/// Straight `M x y ...` path data. `close` appends `z`.
pub(crate) fn write_straight_path(out: &mut String, points: &[Point], close: bool) {
    let mut pb = PathBuilder::new(out);
    write_straight_path_into(&mut pb, points, close);
}

/// One attribute, skipped when `value` is empty (same rule as `SVGTag`).
fn push_attr(out: &mut String, key: &str, value: &str) {
    if key.is_empty() || value.is_empty() {
        return;
    }
    out.push(' ');
    out.push_str(key);
    out.push_str("=\"");
    let _ = push_escaped_attr(out, value);
    out.push('"');
}

impl<'a> BaseLine<'a> {
    /// Streams the line (and its symbols) into `out`. The path `d` is written
    /// straight into the buffer: it is the largest piece of a line chart.
    pub(crate) fn write_svg(&self, out: &mut String) {
        if self.points.is_empty() || self.stroke_width <= 0.0 {
            return;
        }
        let symbol_fill = match &self.symbol {
            Some(
                Symbol::Circle(_, fill)
                | Symbol::Rect(_, fill)
                | Symbol::Triangle(_, fill)
                | Symbol::Diamond(_, fill),
            ) => Some(*fill),
            _ => None,
        };
        let draw_symbol = symbol_fill.is_some();
        let is_circle_symbol = matches!(self.symbol, Some(Symbol::Circle(_, _)));
        let outer_has_fill_none = draw_symbol && self.fill.is_none() && symbol_fill == Some(None);
        let group_has_sw =
            draw_symbol && (is_circle_symbol || is_unit_stroke_width(self.stroke_width));
        let is_line_draw = self
            .class
            .as_deref()
            .is_some_and(|c| c.starts_with("line-anim"));
        let class_on_group = draw_symbol && !is_line_draw;

        if draw_symbol {
            let mut gw = TagWriter::open(out, TAG_GROUP);
            if group_has_sw {
                gw.stroke_width(self.stroke_width, false);
            }
            gw.color(ATTR_STROKE, ATTR_STROKE_OPACITY, self.color);
            if outer_has_fill_none {
                gw.raw(ATTR_FILL, "none");
            }
            if class_on_group {
                gw.opt_text(ATTR_CLASS, self.class.as_ref())
                    .opt_text(ATTR_STYLE, self.style.as_ref());
            }
            out.push('>');
        }
        out.push_str("<path");
        out.push_str(" d=\"");
        {
            let mut pb = PathBuilder::new(out);
            if self.is_smooth {
                // Smooth curves ignore `close`; only straight lines honour it.
                SmoothCurve::write_points_into(self.points, false, self.monotone_y, &mut pb);
            } else if let Some(step) = self.step {
                write_straight_path_into(&mut pb, &step_points(self.points, step), self.close);
            } else {
                write_straight_path_into(&mut pb, self.points, self.close);
            }
        }
        out.push('"');
        if (!draw_symbol || !group_has_sw) && !is_unit_stroke_width(self.stroke_width) {
            out.push(' ');
            out.push_str(ATTR_STROKE_WIDTH);
            out.push_str("=\"");
            write_float(out, self.stroke_width);
            out.push('"');
        }
        if let Some(fill) = self.fill {
            let (hex, hex_len) = fill.hex_compact_bytes();
            push_attr(
                out,
                ATTR_FILL,
                std::str::from_utf8(&hex[..hex_len]).unwrap_or(""),
            );
            let mut op_buf = [0u8; 4];
            push_attr(
                out,
                ATTR_FILL_OPACITY,
                Color::alpha_opacity_str(fill.a, &mut op_buf),
            );
        } else if !outer_has_fill_none {
            out.push_str(" fill=\"none\"");
        }
        if !draw_symbol && let Some(color) = self.color {
            let (hex, hex_len) = color.hex_compact_bytes();
            push_attr(
                out,
                ATTR_STROKE,
                std::str::from_utf8(&hex[..hex_len]).unwrap_or(""),
            );
            let mut op_buf = [0u8; 4];
            push_attr(
                out,
                ATTR_STROKE_OPACITY,
                Color::alpha_opacity_str(color.a, &mut op_buf),
            );
        }
        if let Some(dash) = &self.stroke_dash_array {
            push_attr(out, ATTR_STROKE_DASH_ARRAY, dash);
        }
        if let Some(pl) = self.path_length {
            out.push(' ');
            out.push_str(ATTR_PATH_LENGTH);
            out.push_str("=\"");
            write_float(out, pl);
            out.push('"');
        }
        if !class_on_group {
            if let Some(class) = &self.class {
                push_attr(out, ATTR_CLASS, class);
            }
            if let Some(style) = &self.style {
                push_attr(out, ATTR_STYLE, style);
            }
        }
        out.push_str("/>");
        if draw_symbol {
            match &self.symbol {
                Some(Symbol::Circle(r, fill)) => {
                    write_circle_symbols(out, self.points, *r, *fill, outer_has_fill_none)
                }
                Some(Symbol::Rect(r, fill)) => {
                    write_rect_symbols(out, self.points, *r, *fill, outer_has_fill_none)
                }
                Some(Symbol::Triangle(r, fill)) => {
                    write_triangle_symbols(out, self.points, *r, *fill, outer_has_fill_none)
                }
                Some(Symbol::Diamond(r, fill)) => {
                    write_diamond_symbols(out, self.points, *r, *fill, outer_has_fill_none)
                }
                _ => {}
            }
            out.push_str("</g>");
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
/// A smooth curve through a list of points.
pub struct SmoothLine {
    /// Stroke color.
    pub color: Option<Color>,
    /// The points the curve passes through.
    pub points: Vec<Point>,
    /// Stroke width.
    pub stroke_width: f32,
    /// Marker drawn on each point.
    pub symbol: Option<Symbol>,
    /// SVG stroke dash array.
    pub stroke_dash_array: Option<String>,
    /// CSS class attribute of the SVG element.
    pub class: Option<String>,
    /// Inline style attribute of the SVG element.
    pub style: Option<String>,
    /// SVG pathLength attribute (used by animations).
    pub path_length: Option<f32>,
}

impl Default for SmoothLine {
    fn default() -> Self {
        SmoothLine {
            color: None,
            points: vec![],
            stroke_width: 1.0,
            symbol: Some(Symbol::Circle(2.0, None)),
            stroke_dash_array: None,
            class: None,
            style: None,
            path_length: None,
        }
    }
}

impl SmoothLine {
    /// Renders the component to an SVG fragment.
    pub fn svg(&self) -> String {
        let mut out = String::new();
        self.write_svg(&mut out);
        out
    }
    pub(crate) fn write_svg(&self, out: &mut String) {
        self.write_svg_with(out, false);
    }
    pub(crate) fn write_svg_monotone(&self, out: &mut String) {
        self.write_svg_with(out, true);
    }
    fn write_svg_with(&self, out: &mut String, monotone_y: bool) {
        BaseLine {
            color: self.color,
            fill: None,
            points: &self.points,
            stroke_width: self.stroke_width,
            symbol: self.symbol.clone(),
            is_smooth: true,
            monotone_y,
            step: None,
            close: false,
            stroke_dash_array: self.stroke_dash_array.clone(),
            class: self.class.clone(),
            style: self.style.clone(),
            path_length: self.path_length,
        }
        .write_svg(out);
    }
}

#[derive(Clone, PartialEq, Debug)]
/// The filled area under a smooth curve.
pub struct SmoothLineFill {
    /// Fill (solid or gradient).
    pub fill: Fill,
    /// The points the curve passes through.
    pub points: Vec<Point>,
    /// Y coordinate of the baseline the fill closes to.
    pub bottom: f32,
}

impl Default for SmoothLineFill {
    fn default() -> Self {
        SmoothLineFill {
            fill: Fill::Solid((255, 255, 255, 255).into()),
            points: vec![],
            bottom: 0.0,
        }
    }
}

/// A filled `<path>`, with gradient defs (if any) written just before it.
fn write_fill_path(
    out: &mut String,
    fill: &Fill,
    grad_seen: Option<&mut HashSet<String>>,
    write_d: impl FnOnce(&mut String),
) {
    write_fill_svg_defs(out, fill, grad_seen);
    let mut w = TagWriter::open(out, TAG_PATH);
    w.attr_raw_fn(ATTR_D, write_d);
    w.fill(fill, false);
    w.close();
}

impl SmoothLineFill {
    /// Renders the component to an SVG fragment.
    pub fn svg(&self) -> String {
        let mut out = String::new();
        self.write_svg(&mut out, None);
        out
    }
    pub(crate) fn write_svg(&self, out: &mut String, grad_seen: Option<&mut HashSet<String>>) {
        self.write_svg_with(out, grad_seen, false);
    }
    pub(crate) fn write_svg_monotone(
        &self,
        out: &mut String,
        grad_seen: Option<&mut HashSet<String>>,
    ) {
        self.write_svg_with(out, grad_seen, true);
    }
    fn write_svg_with(
        &self,
        out: &mut String,
        grad_seen: Option<&mut HashSet<String>>,
        monotone_y: bool,
    ) {
        if self.points.is_empty() || self.fill.is_transparent() {
            return;
        }
        let last = self.points[self.points.len() - 1];
        let first = self.points[0];
        write_fill_path(out, &self.fill, grad_seen, |out| {
            let mut pb = PathBuilder::new(out);
            SmoothCurve::write_points_into(&self.points, false, monotone_y, &mut pb);
            pb.line_to(last.x, self.bottom);
            pb.line_to(first.x, self.bottom);
            pb.close();
        });
    }
}

/// A filled band between two smooth curves, e.g. one stream of a theme
/// river: the top edge runs left to right, the bottom edge back.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct SmoothBand {
    /// Points of the upper edge, left to right.
    pub top: Vec<Point>,
    /// Points of the lower edge, left to right (same x positions).
    pub bottom: Vec<Point>,
    /// Fill color.
    pub fill: Option<Color>,
    /// CSS class attribute of the SVG element.
    pub class: Option<String>,
    /// Inline style attribute of the SVG element.
    pub style: Option<String>,
    /// Optional native `<title>` child (hover tooltip / accessible name).
    pub title: Option<String>,
    /// `data-*` attributes, see [`Rect::dataset`].
    pub dataset: Vec<(String, String)>,
}

impl SmoothBand {
    /// Renders the component to an SVG fragment.
    pub fn svg(&self) -> String {
        let mut out = String::new();
        self.write_svg(&mut out);
        out
    }
    pub(crate) fn svg_monotone(&self) -> String {
        let mut out = String::new();
        self.write_svg_monotone(&mut out);
        out
    }
    pub(crate) fn write_svg(&self, out: &mut String) {
        self.write_svg_with(out, false);
    }
    pub(crate) fn write_svg_monotone(&self, out: &mut String) {
        self.write_svg_with(out, true);
    }
    fn write_svg_with(&self, out: &mut String, monotone_y: bool) {
        if self.top.len() < 2 || self.bottom.len() < 2 {
            return;
        }
        let mut bottom = self.bottom.clone();
        bottom.reverse();
        let mut w = TagWriter::open(out, TAG_PATH);
        w.attr_raw_fn(ATTR_D, |out| {
            let mut pb = PathBuilder::new(out);
            SmoothCurve::write_points_into(&self.top, false, monotone_y, &mut pb);
            SmoothCurve::write_points_joined_into(&bottom, monotone_y, &mut pb);
            pb.close();
        });
        w.color(ATTR_FILL, ATTR_FILL_OPACITY, self.fill)
            .opt_text(ATTR_CLASS, self.class.as_ref())
            .opt_text(ATTR_STYLE, self.style.as_ref())
            .dataset(&self.dataset);
        w.close_with_title(&self.title);
    }
}

#[derive(Clone, PartialEq, Debug)]
/// A series line drawn with straight segments.
pub struct StraightLine {
    /// Stroke color.
    pub color: Option<Color>,
    /// Fill color.
    pub fill: Option<Color>,
    /// The points of the line.
    pub points: Vec<Point>,
    /// Stroke width.
    pub stroke_width: f32,
    /// Marker drawn on each point.
    pub symbol: Option<Symbol>,
    /// Closes the path back to the first point.
    pub close: bool,
    /// SVG stroke dash array.
    pub stroke_dash_array: Option<String>,
    /// CSS class attribute of the SVG element.
    pub class: Option<String>,
    /// Inline style attribute of the SVG element.
    pub style: Option<String>,
    /// SVG pathLength attribute (used by animations).
    pub path_length: Option<f32>,
    /// Draws the line as steps between its points; the markers stay on the
    /// points themselves.
    pub step: Option<LineStep>,
}

impl Default for StraightLine {
    fn default() -> Self {
        StraightLine {
            color: None,
            fill: None,
            points: vec![],
            stroke_width: 1.0,
            symbol: Some(Symbol::Circle(2.0, None)),
            close: false,
            stroke_dash_array: None,
            class: None,
            style: None,
            path_length: None,
            step: None,
        }
    }
}

impl StraightLine {
    /// Renders the component to an SVG fragment.
    pub fn svg(&self) -> String {
        let mut out = String::new();
        self.write_svg(&mut out);
        out
    }
    pub(crate) fn write_svg(&self, out: &mut String) {
        BaseLine {
            color: self.color,
            fill: self.fill,
            points: &self.points,
            stroke_width: self.stroke_width,
            symbol: self.symbol.clone(),
            is_smooth: false,
            monotone_y: false,
            step: self.step,
            close: self.close,
            stroke_dash_array: self.stroke_dash_array.clone(),
            class: self.class.clone(),
            style: self.style.clone(),
            path_length: self.path_length,
        }
        .write_svg(out);
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
/// The filled area under a straight-segment line.
pub struct StraightLineFill {
    /// Fill (solid or gradient).
    pub fill: Fill,
    /// The points of the line.
    pub points: Vec<Point>,
    /// Y coordinate of the baseline the fill closes to.
    pub bottom: f32,
    /// Closes the path back to the first point.
    pub close: bool,
}

impl StraightLineFill {
    /// Renders the component to an SVG fragment.
    pub fn svg(&self) -> String {
        let mut out = String::new();
        self.write_svg(&mut out, None);
        out
    }
    pub(crate) fn write_svg(&self, out: &mut String, grad_seen: Option<&mut HashSet<String>>) {
        if self.points.is_empty() || self.fill.is_transparent() {
            return;
        }
        let last = self.points[self.points.len() - 1];
        let first = self.points[0];
        write_fill_path(out, &self.fill, grad_seen, |out| {
            let mut pb = PathBuilder::new(out);
            write_straight_path_into(&mut pb, &self.points, false);
            pb.line_to(last.x, self.bottom);
            pb.line_to(first.x, self.bottom);
            pb.close();
        });
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
/// The chart grid: evenly spaced vertical and horizontal lines.
pub struct Grid {
    /// Left (x) coordinate.
    pub left: f32,
    /// Top (y) coordinate.
    pub top: f32,
    /// Right (x) coordinate.
    pub right: f32,
    /// Bottom (y) coordinate.
    pub bottom: f32,
    /// Stroke color.
    pub color: Option<Color>,
    /// Stroke width.
    pub stroke_width: f32,
    /// Dashes of the lines, as `stroke-dasharray` takes them; `None` (or an
    /// empty string) is solid lines.
    pub stroke_dash_array: Option<String>,
    /// Number of vertical grid lines.
    pub verticals: usize,
    /// Indexes of vertical lines to hide.
    pub hidden_verticals: Vec<usize>,
    /// Number of horizontal grid lines.
    pub horizontals: usize,
    /// Indexes of horizontal lines to hide.
    pub hidden_horizontals: Vec<usize>,
}

impl Grid {
    /// Returns the `(x1, y1, x2, y2)` line segments forming the grid.
    pub(crate) fn segments(&self) -> Vec<(f32, f32, f32, f32)> {
        if (self.verticals == 0 && self.horizontals == 0) || self.stroke_width <= 0.0 {
            return vec![];
        }
        let mut points = vec![];
        if self.verticals != 0 {
            let unit = (self.right - self.left) / (self.verticals) as f32;
            for index in 0..=self.verticals {
                if self.hidden_verticals.contains(&index) {
                    continue;
                }
                let x = self.left + unit * index as f32;
                points.push((x, self.top, x, self.bottom));
            }
        }
        if self.horizontals != 0 {
            let unit = (self.bottom - self.top) / (self.horizontals) as f32;
            for index in 0..=self.horizontals {
                if self.hidden_horizontals.contains(&index) {
                    continue;
                }
                let y = self.top + unit * index as f32;
                points.push((self.left, y, self.right, y));
            }
        }
        points
    }
    /// Streams the grid SVG fragment directly into `out`.
    pub(crate) fn write_svg(&self, out: &mut String) {
        if (self.verticals == 0 && self.horizontals == 0) || self.stroke_width <= 0.0 {
            return;
        }
        let has_verticals = self.verticals != 0
            && (0..=self.verticals).any(|index| !self.hidden_verticals.contains(&index));
        let has_horizontals = self.horizontals != 0
            && (0..=self.horizontals).any(|index| !self.hidden_horizontals.contains(&index));
        if !has_verticals && !has_horizontals {
            return;
        }
        // Emit all grid lines as a single merged path with shortest relative commands.
        let mut w = TagWriter::open(out, TAG_PATH);
        w.attr_raw_fn(ATTR_D, |out| {
            let mut pb = PathBuilder::new(out);
            if has_verticals {
                let unit = (self.right - self.left) / (self.verticals) as f32;
                for index in 0..=self.verticals {
                    if self.hidden_verticals.contains(&index) {
                        continue;
                    }
                    let x = self.left + unit * index as f32;
                    pb.line_segment(x, self.top, x, self.bottom);
                }
            }
            if has_horizontals {
                let unit = (self.bottom - self.top) / (self.horizontals) as f32;
                for index in 0..=self.horizontals {
                    if self.hidden_horizontals.contains(&index) {
                        continue;
                    }
                    let y = self.top + unit * index as f32;
                    pb.line_segment(self.left, y, self.right, y);
                }
            }
        });
        w.color(ATTR_STROKE, ATTR_STROKE_OPACITY, self.color)
            .stroke_width(self.stroke_width, false)
            .opt_text(
                ATTR_STROKE_DASH_ARRAY,
                self.stroke_dash_array.as_ref().filter(|d| !d.is_empty()),
            );
        w.close();
    }
    /// Renders the component to an SVG fragment.
    pub fn svg(&self) -> String {
        let mut out = String::new();
        self.write_svg(&mut out);
        out
    }
}

#[derive(Clone, PartialEq, Debug)]
/// An axis: its line, tick marks and labels.
pub struct Axis {
    /// Which side of the chart the axis sits on.
    pub position: Position,
    /// Number of intervals the axis splits into.
    pub split_number: usize,
    /// Label font size.
    pub font_size: f32,
    /// Label font family.
    pub font_family: String,
    /// Label font color.
    pub font_color: Option<Color>,
    /// Label font weight, e.g. `"bold"`.
    pub font_weight: Option<String>,
    /// The axis labels.
    pub data: Vec<String>,
    /// Label format, supporting `{c}` value and `{t}` thousands.
    pub formatter: Option<String>,
    /// Gap between the axis line and its labels.
    pub name_gap: f32,
    /// Alignment of the labels.
    pub name_align: Align,
    /// Rotation of the labels, in radians.
    pub name_rotate: f32,
    /// Stroke color of the axis line and ticks.
    pub stroke_color: Option<Color>,
    /// Left (x) coordinate.
    pub left: f32,
    /// Top (y) coordinate.
    pub top: f32,
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
    /// Length of the tick marks.
    pub tick_length: f32,
    /// Index of the first tick.
    pub tick_start: usize,
    /// Interval between ticks.
    pub tick_interval: usize,
    /// What to do with labels that do not fit side by side (horizontal
    /// axes only).
    pub label_overflow: AxisLabelOverflow,
    /// Explicit tick positions, as offsets from the start of the axis, one
    /// per label in `data` (a continuous axis). When set the ticks and
    /// labels sit at these positions instead of being evenly spaced.
    pub tick_positions: Option<Vec<f32>>,
    /// Stroke width of the axis line and the ticks.
    pub stroke_width: f32,
    /// The left and the right edge the labels of a horizontal axis are kept
    /// between: one that would be written beyond an edge, as the label of a
    /// tick at the end of the axis is where there is no margin for half of
    /// it, is moved in to the edge. A canvas keeps the labels of its axes
    /// within itself; an axis on its own has no edges (`None`).
    pub label_bounds: Option<(f32, f32)>,
}
impl Default for Axis {
    fn default() -> Self {
        Axis {
            position: Position::Bottom,
            split_number: 0,
            font_size: 14.0,
            font_family: font::DEFAULT_FONT_FAMILY.to_string(),
            data: vec![],
            formatter: None,
            font_color: None,
            font_weight: None,
            stroke_color: None,
            name_gap: 5.0,
            name_rotate: 0.0,
            name_align: Align::Center,
            left: 0.0,
            top: 0.0,
            width: 0.0,
            height: 0.0,
            tick_length: 5.0,
            tick_start: 0,
            tick_interval: 0,
            label_overflow: AxisLabelOverflow::Thin,
            tick_positions: None,
            stroke_width: 1.0,
            label_bounds: None,
        }
    }
}

/// The least there is between two labels of an axis where one of them was
/// moved in from the edge of the chart.
const AXIS_LABEL_GAP: f32 = 2.0;

/// The label actually drawn at `index`: an ellipsized string when overflow
/// asked for that, otherwise the raw category or its formatted form.
fn axis_visible_label<'a>(
    data: &'a [String],
    ellipsized: &'a Option<Vec<String>>,
    formatter: &str,
    index: usize,
    buf: &'a mut String,
) -> &'a str {
    if let Some(list) = ellipsized {
        return list[index].as_str();
    }
    if formatter.is_empty() {
        return data[index].as_str();
    }
    *buf = format_string(&data[index], formatter);
    buf
}

pub(crate) struct AxisParts {
    pub(crate) is_transparent: bool,
    pub(crate) segments: Vec<(f32, f32, f32, f32)>,
    pub(crate) texts: Vec<Text>,
}

impl Axis {
    /// Computes the geometry and label elements of this axis so both standard SVG
    /// rendering and sketch rendering share identical layout and label placement.
    pub(crate) fn build_parts(&self) -> Result<AxisParts> {
        let left = self.left;
        let top = self.top;
        let width = self.width;
        let height = self.height;
        let tick_length = self.tick_length;

        let is_transparent = self
            .stroke_color
            .is_some_and(|color| color.is_transparent())
            && !super::adaptive::in_dual_pass_mode();

        let mut line_segments = vec![];
        if !is_transparent {
            let values = match self.position {
                Position::Top => {
                    let y = top + height;
                    (left, y, left + width, y)
                }
                Position::Right => {
                    let y = top + height;
                    (left, top, left, y)
                }
                Position::Bottom => (left, top, left + width, top),
                _ => {
                    let x = left + width;
                    (x, top, x, top + height)
                }
            };

            line_segments.push(values);
        }

        let is_horizontal = self.position == Position::Bottom || self.position == Position::Top;

        let axis_length = if is_horizontal {
            self.width
        } else {
            self.height
        };
        let font_size = self.font_size;
        let formatter = self.formatter.as_deref().unwrap_or("");

        let mut ellipsized: Option<Vec<String>> = None;
        let mut text_unit_count: usize = 1;
        let mut name_rotate_rad = self.name_rotate;
        let has_labels = font_size > 0.0 && !self.data.is_empty();
        if has_labels {
            if self.position == Position::Top || self.position == Position::Bottom {
                // Same width as measuring the labels joined by spaces. Cached,
                // so a long category axis does not rebuild that string per render.
                let mut total_measure_width = font::measure_label_row_width(
                    &self.font_family,
                    font_size,
                    formatter,
                    &self.data,
                )?;
                let overflowing = total_measure_width > axis_length;
                match self.label_overflow {
                    // Rotate first; whatever still overlaps is thinned below.
                    AxisLabelOverflow::Rotate if overflowing && name_rotate_rad == 0.0 => {
                        name_rotate_rad = std::f32::consts::FRAC_PI_4;
                    }
                    // Every label is cut to its own slot instead of skipped.
                    AxisLabelOverflow::Ellipsis if overflowing => {
                        let slots = if self.name_align == Align::Left {
                            self.data.len().saturating_sub(1)
                        } else {
                            self.data.len()
                        }
                        .max(1);
                        let slot_width = (axis_length / slots as f32 - 4.0).max(font_size);
                        ellipsized = Some(
                            self.data
                                .iter()
                                .map(|text| {
                                    let shown = if formatter.is_empty() {
                                        text.clone()
                                    } else {
                                        format_string(text, formatter)
                                    };
                                    font::text_ellipsis(
                                        &self.font_family,
                                        font_size,
                                        &shown,
                                        slot_width,
                                    )
                                })
                                .collect(),
                        );
                        total_measure_width = 0.0;
                    }
                    _ => {}
                }
                if name_rotate_rad != 0.0 {
                    total_measure_width *= name_rotate_rad.sin().abs();
                }
                // 位置不够
                // An axis of no length has room for one label, not for a
                // count of them that overflows.
                if total_measure_width > axis_length {
                    text_unit_count = text_unit_count
                        .saturating_add((total_measure_width / axis_length).ceil() as usize);
                }
            } else {
                // Vertical axes: labels stack by their line height, so skip
                // every n-th one when there are more than fit.
                let total_height = self.data.len() as f32 * font_size * 1.2;
                if total_height > axis_length {
                    text_unit_count = text_unit_count
                        .saturating_add((total_height / axis_length).ceil() as usize);
                }
            }
        }

        let mut split_number = self.split_number;
        if split_number == 0 {
            split_number = self.data.len();
        }
        // Floor at 1 so an empty axis cannot divide `axis_length` by zero
        // (which would emit `NaN` tick coordinates).
        let split_number = split_number.max(1);
        if !is_transparent && let Some(positions) = &self.tick_positions {
            // One tick per (shown) label, where the label is.
            for (index, offset) in positions.iter().enumerate() {
                if index % text_unit_count != 0 {
                    continue;
                }
                let values = match self.position {
                    Position::Top => {
                        let x = left + offset;
                        let y = top + height;
                        (x, y - tick_length, x, y)
                    }
                    Position::Right => {
                        let y = top + offset;
                        (left, y, left + tick_length, y)
                    }
                    Position::Bottom => {
                        let x = left + offset;
                        (x, top, x, top + tick_length)
                    }
                    _ => {
                        let y = top + offset;
                        let x = left + width;
                        (x, y, x - tick_length, y)
                    }
                };
                line_segments.push(values);
            }
        } else if !is_transparent {
            let unit = axis_length / split_number as f32;
            let tick_interval = self.tick_interval.max(text_unit_count);
            let tick_start = self.tick_start;
            for i in 0..=split_number {
                if i < tick_start {
                    continue;
                }
                let index = if i > tick_start { i - tick_start } else { i };
                if i != tick_start && (tick_interval != 0 && index % tick_interval != 0) {
                    continue;
                }

                let values = match self.position {
                    Position::Top => {
                        let x = left + unit * i as f32;
                        let y = top + height;
                        (x, y - tick_length, x, y)
                    }
                    Position::Right => {
                        let y = top + unit * i as f32;
                        (left, y, left + tick_length, y)
                    }
                    Position::Bottom => {
                        let x = left + unit * i as f32;
                        (x, top, x, top + tick_length)
                    }
                    _ => {
                        let y = top + unit * i as f32;
                        let x = left + width;
                        (x, y, x - tick_length, y)
                    }
                };

                line_segments.push(values);
            }
        }
        let mut texts = vec![];
        let name_rotate = name_rotate_rad / std::f32::consts::PI * 180.0;
        if has_labels {
            let name_gap = self.name_gap;
            let mut data_len = self.data.len();
            let is_name_align_start = self.name_align == Align::Left;
            // Only shrink when there is more than one tick — otherwise this
            // would underflow (usize) on an empty axis — and floor the divisor
            // at 1 so a single-category axis cannot produce an `inf` unit.
            if is_name_align_start && data_len > 1 {
                data_len -= 1;
            }
            let unit = axis_length / data_len.max(1) as f32;
            // Where the last label ends, and whether it was moved in from
            // an edge to be there.
            let mut written: Option<(f32, bool)> = None;

            for index in 0..self.data.len() {
                if index % text_unit_count != 0 {
                    continue;
                }
                let mut label_buf = String::new();
                let text =
                    axis_visible_label(&self.data, &ellipsized, formatter, index, &mut label_buf);
                let b = measure_text_width_family(&self.font_family, font_size, text)?;
                let mut unit_offset = unit * index as f32 + unit / 2.0;
                if is_name_align_start {
                    unit_offset -= unit / 2.0;
                }
                let text_width = b.width();
                let explicit = self
                    .tick_positions
                    .as_ref()
                    .and_then(|positions| positions.get(index).copied());
                if let Some(offset) = explicit {
                    unit_offset = offset;
                }

                let mut values = match self.position {
                    Position::Top => {
                        let y = top + height - name_gap;
                        let x = left + unit_offset - text_width / 2.0;
                        (x, y)
                    }
                    Position::Right => {
                        let x = left + name_gap;
                        let y = top + unit_offset + font_size / 2.0;
                        (x, y)
                    }
                    Position::Bottom => {
                        let y = top + font_size + name_gap;
                        let x = left + unit_offset - text_width / 2.0;
                        (x, y)
                    }
                    _ => {
                        let x = left + width - text_width - name_gap;
                        let y = top + unit_offset + font_size / 2.0 - 2.0;
                        (x, y)
                    }
                };
                // A label centred on a tick near either end would stick out
                // of the axis; keep it inside.
                if explicit.is_some() && is_horizontal {
                    values.0 = values.0.min(left + width - text_width).max(left);
                }
                // The label of a tick at an end of the axis is half beyond
                // it, and off the chart where there is no margin for that:
                // it is moved in rather than cut. Where that is over the
                // label next to it, the one further in is the one left out.
                if let Some((min, max)) = self.label_bounds
                    && is_horizontal
                    && name_rotate_rad == 0.0
                {
                    let inside = values.0.min(max - text_width).max(min);
                    let moved = inside != values.0;
                    values.0 = inside;
                    if let Some((end, before)) = written
                        && (moved || before)
                        && inside < end + AXIS_LABEL_GAP
                    {
                        // The first label keeps its place at the start; the
                        // last one takes that of the label before it.
                        if before || texts.is_empty() {
                            continue;
                        }
                        texts.pop();
                    }
                    written = Some((inside + text_width, moved));
                }
                let mut transform = None;
                let mut x = Some(values.0);
                let mut y = Some(values.1);
                let mut text_anchor = None;
                if name_rotate != 0.0 {
                    let w = name_rotate_rad.sin().abs() * b.width();
                    let translate_x = (values.0 + b.width() / 2.0) as i32;
                    let translate_y = (values.1 + w / 2.0) as i32;
                    text_anchor = Some("middle".to_string());

                    let a = name_rotate as i32;
                    transform = Some(format!(
                        "translate({translate_x},{translate_y}) rotate({a})"
                    ));
                    x = None;
                    y = None;
                }

                texts.push(Text {
                    text: text.to_string(),
                    font_family: Some(self.font_family.clone()),
                    font_size: Some(self.font_size),
                    font_color: self.font_color,
                    font_weight: self.font_weight.clone(),
                    x,
                    y,
                    transform,
                    text_anchor,
                    ..Default::default()
                });
            }
        }
        Ok(AxisParts {
            is_transparent,
            segments: line_segments,
            texts,
        })
    }
    /// Streams the axis SVG fragment directly into `out`.
    pub(crate) fn write_svg(&self, out: &mut String) -> Result<()> {
        self.write_svg_with_font(out, None)
    }
    #[allow(dead_code)]
    pub(crate) fn write_svg_with_font(
        &self,
        out: &mut String,
        default_font: Option<&str>,
    ) -> Result<()> {
        self.write_svg_with_options(out, default_font, false)
    }
    pub(crate) fn write_svg_with_options(
        &self,
        out: &mut String,
        default_font: Option<&str>,
        text_as_paths: bool,
    ) -> Result<()> {
        let AxisParts {
            is_transparent: _,
            segments: line_segments,
            texts,
        } = self.build_parts()?;
        if !line_segments.is_empty() {
            let mut w = TagWriter::open(out, TAG_PATH);
            w.attr_raw_fn(ATTR_D, |out| {
                let mut pb = PathBuilder::new(out);
                for (left, top, right, bottom) in &line_segments {
                    pb.line_segment(*left, *top, *right, *bottom);
                }
            });
            w.color(ATTR_STROKE, ATTR_STROKE_OPACITY, self.stroke_color)
                .stroke_width(self.stroke_width, false);
            w.close();
        }
        let non_empty: Vec<&Text> = texts
            .iter()
            .filter(|t| !t.spans.is_empty() || !t.text.is_empty())
            .collect();
        if text_as_paths {
            let first = non_empty.first().copied();
            if !super::adaptive::in_dual_pass_mode()
                && non_empty.len() >= 2
                && let Some(first) = first
                && first.font_color.is_some()
                && non_empty.iter().all(|t| t.font_color == first.font_color)
            {
                let mut w = TagWriter::open(out, TAG_GROUP);
                w.color(ATTR_FILL, ATTR_FILL_OPACITY, first.font_color);
                w.close_with_fn(|out| {
                    for t in &non_empty {
                        t.write_svg_as_paths(out, default_font, false);
                    }
                });
            } else {
                for t in &non_empty {
                    t.write_svg_as_paths(out, default_font, true);
                }
            }
            return Ok(());
        }
        if non_empty.len() == 1 {
            non_empty[0].write_svg_with_font(out, default_font);
        } else if non_empty.len() >= 2 {
            let first = non_empty[0];
            let all_same_anchor = non_empty.iter().all(|t| t.text_anchor == first.text_anchor);
            let group_anchor = all_same_anchor
                .then_some(first.text_anchor.as_ref())
                .flatten()
                .filter(|v| v.as_str() != "start");
            let group_font_weight = first
                .font_weight
                .as_ref()
                .filter(|v| v.as_str() != "normal");
            let group_font_family = first
                .font_family
                .as_ref()
                .filter(|ff| Some(ff.as_str()) != default_font);
            let has_group_attr = first.font_size.is_some()
                || first.font_color.is_some()
                || group_font_weight.is_some()
                || group_font_family.is_some()
                || group_anchor.is_some();
            if has_group_attr {
                let mut w = TagWriter::open(out, TAG_GROUP);
                w.opt_float(ATTR_FONT_SIZE, first.font_size)
                    .opt_text(ATTR_FONT_WEIGHT, group_font_weight)
                    .opt_text(ATTR_TEXT_ANCHOR, group_anchor)
                    .opt_text(ATTR_FONT_FAMILY, group_font_family)
                    .color(ATTR_FILL, ATTR_FILL_OPACITY, first.font_color);
                w.close_with_fn(|out| {
                    for t in &non_empty {
                        t.write_svg_in_group_opts(out, !all_same_anchor);
                    }
                });
            } else {
                for t in &non_empty {
                    t.write_svg_with_font(out, default_font);
                }
            }
        }
        Ok(())
    }
    /// Renders the component to an SVG fragment.
    pub fn svg(&self) -> Result<String> {
        let mut out = String::new();
        self.write_svg(&mut out)?;
        Ok(out)
    }
}

pub(crate) static LEGEND_WIDTH: f32 = 25.0;
pub(crate) static LEGEND_HEIGHT: f32 = 20.0;
pub(crate) static LEGEND_TEXT_MARGIN: f32 = 3.0;
pub(crate) static LEGEND_MARGIN: f32 = 8.0;

pub(crate) fn measure_legend_widths(
    font_family: &str,
    font_size: f32,
    legends: &[&str],
) -> Vec<f32> {
    legends
        .iter()
        .map(|&item| {
            let text_box =
                measure_text_width_family(font_family, font_size, item).unwrap_or_default();
            text_box.width() + LEGEND_WIDTH + LEGEND_TEXT_MARGIN
        })
        .collect()
}

pub(crate) fn wrap_legends_to_rows<'a>(
    font_family: &str,
    font_size: f32,
    legends: &[&'a str],
    max_width: f32,
) -> Vec<(f32, Vec<&'a str>)> {
    let widths = measure_legend_widths(font_family, font_size, legends);
    let mut rows = Vec::new();
    let mut current_row_legends = Vec::new();
    let mut current_row_width: f32 = 0.0;

    for (&legend_str, &legend_width) in legends.iter().zip(widths.iter()) {
        let cost_to_add = if current_row_legends.is_empty() {
            legend_width
        } else {
            legend_width + LEGEND_MARGIN
        };
        if current_row_width + cost_to_add > max_width && !current_row_legends.is_empty() {
            rows.push((current_row_width, std::mem::take(&mut current_row_legends)));

            current_row_legends.push(legend_str);
            current_row_width = legend_width;
        } else {
            current_row_legends.push(legend_str);
            current_row_width += cost_to_add;
        }
    }

    if !current_row_legends.is_empty() {
        rows.push((current_row_width, current_row_legends));
    }

    rows
}

// pub(crate) fn measure_legends(
//     font_family: &str,
//     font_size: f32,
//     legends: &[&str],
// ) -> (f32, Vec<f32>) {
//     let widths = measure_legend_widths(font_family, font_size, legends);
//     let width: f32 = widths.iter().sum();
//     let margin = LEGEND_MARGIN * (legends.len() - 1) as f32;

//     (width + margin, widths)
// }

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
/// The marker shape of a legend entry.
pub enum LegendCategory {
    #[default]
    /// The default marker: a line with a dot.
    Normal,
    /// A rounded rectangle marker.
    RoundRect,
    /// A circular marker.
    Circle,
    /// A rectangular marker.
    Rect,
}

#[derive(Clone, PartialEq, Debug, Default)]
/// One legend entry: its marker plus label.
pub struct Legend {
    /// The label text.
    pub text: String,
    /// Label font size.
    pub font_size: f32,
    /// Label font family.
    pub font_family: String,
    /// Label font color.
    pub font_color: Option<Color>,
    /// Label font weight, e.g. `"bold"`.
    pub font_weight: Option<String>,
    /// Stroke color of the marker.
    pub stroke_color: Option<Color>,
    /// Fill color of the marker.
    pub fill: Option<Color>,
    /// Left (x) coordinate.
    pub left: f32,
    /// Top (y) coordinate.
    pub top: f32,
    /// Marker shape of the entry.
    pub category: LegendCategory,
}
impl Legend {
    /// Streams the legend entry SVG fragment directly into `out`.
    pub(crate) fn write_svg(&self, out: &mut String) {
        self.write_svg_with_font(out, None, false);
    }
    #[allow(dead_code)]
    pub(crate) fn write_svg_with_font(
        &self,
        out: &mut String,
        default_font: Option<&str>,
        in_text_group: bool,
    ) {
        self.write_svg_with_options(out, default_font, in_text_group, false);
    }
    pub(crate) fn write_svg_with_options(
        &self,
        out: &mut String,
        default_font: Option<&str>,
        in_text_group: bool,
        text_as_paths: bool,
    ) {
        let stroke_width = 2.0;
        match self.category {
            LegendCategory::Rect => {
                let height = 10.0_f32;
                Rect {
                    color: self.stroke_color,
                    fill: self.stroke_color.map(|c| c.into()),
                    left: self.left,
                    top: self.top + (LEGEND_HEIGHT - height) / 2.0,
                    width: LEGEND_WIDTH,
                    height,
                    ..Default::default()
                }
                .write_svg(out, None);
            }
            LegendCategory::RoundRect => {
                let height = 10.0_f32;
                Rect {
                    color: self.stroke_color,
                    fill: self.stroke_color.map(|c| c.into()),
                    left: self.left,
                    top: self.top + (LEGEND_HEIGHT - height) / 2.0,
                    width: LEGEND_WIDTH,
                    height,
                    rx: Some(2.0),
                    ry: Some(2.0),
                    ..Default::default()
                }
                .write_svg(out, None);
            }
            LegendCategory::Circle => {
                Circle {
                    stroke_width,
                    stroke_color: self.stroke_color,
                    fill: self.fill,
                    cx: self.left + LEGEND_WIDTH * 0.6,
                    cy: self.top + LEGEND_HEIGHT / 2.0,
                    r: 5.5,
                    ..Default::default()
                }
                .write_svg(out);
            }
            _ => {
                let mut w = TagWriter::open(out, TAG_GROUP);
                w.color(ATTR_STROKE, ATTR_STROKE_OPACITY, self.stroke_color)
                    .stroke_width(stroke_width, false);
                w.close_with_fn(|out| {
                    Line {
                        left: self.left,
                        top: self.top + LEGEND_HEIGHT / 2.0,
                        right: self.left + LEGEND_WIDTH,
                        bottom: self.top + LEGEND_HEIGHT / 2.0,
                        ..Default::default()
                    }
                    .write_bare(out);
                    let mut cw = TagWriter::open(out, TAG_CIRCLE);
                    cw.float(ATTR_CX, self.left + LEGEND_WIDTH / 2.0)
                        .float(ATTR_CY, self.top + LEGEND_HEIGHT / 2.0)
                        .float(ATTR_R, 5.5);
                    match self.fill {
                        Some(color) => {
                            let mut op_buf = [0u8; 4];
                            cw.raw(
                                ATTR_FILL_OPACITY,
                                Color::alpha_opacity_str(color.a, &mut op_buf),
                            );
                            let (hex, hex_len) = color.hex_compact_bytes();
                            cw.raw(
                                ATTR_FILL,
                                std::str::from_utf8(&hex[..hex_len]).unwrap_or(""),
                            );
                        }
                        None => {
                            cw.raw(ATTR_FILL, "none");
                        }
                    }
                    cw.close();
                });
            }
        }
        if !self.text.is_empty() {
            if text_as_paths {
                let label = Text {
                    text: self.text.clone(),
                    font_family: (!self.font_family.is_empty()).then(|| self.font_family.clone()),
                    font_size: Some(self.font_size),
                    font_color: self.font_color,
                    font_weight: self.font_weight.clone(),
                    x: Some(self.left + LEGEND_WIDTH + LEGEND_TEXT_MARGIN),
                    y: Some(self.top + self.font_size),
                    ..Default::default()
                };
                label.write_svg_as_paths(out, default_font, !in_text_group);
                return;
            }
            let mut w = TagWriter::open(out, TAG_TEXT);
            if in_text_group {
                w.float(ATTR_X, self.left + LEGEND_WIDTH + LEGEND_TEXT_MARGIN)
                    .float(ATTR_Y, self.top + self.font_size);
            } else {
                w.float(ATTR_FONT_SIZE, self.font_size)
                    .float(ATTR_X, self.left + LEGEND_WIDTH + LEGEND_TEXT_MARGIN)
                    .float(ATTR_Y, self.top + self.font_size)
                    .opt_text(
                        ATTR_FONT_WEIGHT,
                        self.font_weight.as_ref().filter(|v| v.as_str() != "normal"),
                    )
                    .opt_text(
                        ATTR_FONT_FAMILY,
                        (!self.font_family.is_empty()
                            && Some(self.font_family.as_str()) != default_font)
                            .then_some(&self.font_family),
                    )
                    .color(ATTR_FILL, ATTR_FILL_OPACITY, self.font_color);
            }
            w.close_with_fn(|out| write_escaped_text(out, &self.text));
        }
    }
    /// Renders the component to an SVG fragment.
    pub fn svg(&self) -> String {
        let mut out = String::new();
        self.write_svg(&mut out);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Arrow, Axis, Bubble, Circle, Fill, Grid, Legend, LegendCategory, Line, Pie, Polygon,
        Polyline, Rect, Ribbon, Sector, SmoothBand, SmoothLine, SmoothLineFill, StraightLine,
        StraightLineFill, Text, TextSpan, wrap_legends_to_rows, write_svg_open_with_view_box,
    };
    use crate::{Align, Color, DEFAULT_FONT_FAMILY, Position, Symbol};
    use pretty_assertions::assert_eq;
    #[test]
    fn test_ribbon() {
        let ribbon = |source: (f32, f32), target: (f32, f32)| Ribbon {
            fill: Fill::Solid((0, 0, 0).into()),
            cx: 100.0,
            cy: 100.0,
            r: 50.0,
            source,
            target,
            ..Default::default()
        };
        // Along the first arc, through the center to the second one, along
        // it, and back through the center.
        let band = "M100 50a50 50 0 0 1 50 50q-50 0-50 50a50 50 0 0 1-50-50q50 0 50-50z";
        assert_eq!(band, ribbon((0.0, 90.0), (180.0, 270.0)).path());
        assert_eq!(
            format!(r###"<path d="{band}" fill="#000"/>"###),
            ribbon((0.0, 90.0), (180.0, 270.0)).svg()
        );
        // The angles of an arc may come in either order.
        assert_eq!(band, ribbon((90.0, 0.0), (270.0, 180.0)).path());
        // An arc of more than half a turn takes the long way round.
        assert_eq!(
            "M100 50a50 50 0 1 1-50 50q50 0 0 0a50 50 0 0 1 50-50q0 50 0 0z",
            ribbon((0.0, 270.0), (270.0, 360.0)).path()
        );
        // From an arc back to itself.
        assert_eq!(
            "M100 50a50 50 0 0 1 50 50q-50 0-50-50z",
            ribbon((0.0, 90.0), (0.0, 90.0)).path()
        );
        // A full turn stops just short of its start, to stay an arc.
        let whole = ribbon((0.0, 360.0), (0.0, 360.0)).path();
        assert!(whole.starts_with("M100 50a50 50 0 1 1-.1 0q"), "{whole}");

        // Class, style, title and data attributes; a gradient brings its
        // definition along.
        let mut titled = ribbon((0.0, 90.0), (180.0, 270.0));
        titled.class = Some("ct-trigger".to_string());
        titled.style = Some("animation-delay:10ms".to_string());
        titled.title = Some("A → B: 1".to_string());
        titled.dataset = vec![("source".to_string(), "A".to_string())];
        titled.fill = Fill::LinearGradient {
            start_color: (255, 0, 0).into(),
            end_color: (0, 0, 255).into(),
            angle: 90.0,
        };
        let svg = titled.svg();
        assert!(svg.starts_with("<defs><linearGradient id=\"grad_FF0000FF_0000FFFF_90\""));
        assert!(svg.contains(r#"fill="url(#grad_FF0000FF_0000FFFF_90)""#));
        assert!(svg.contains(r#"class="ct-trigger" style="animation-delay:10ms" data-source="A""#));
        assert!(svg.contains("<title>A → B: 1</title>"));
    }

    #[test]
    fn test_sector() {
        let sector = |start_angle: f32, delta: f32| Sector {
            fill: Fill::Solid((0, 0, 0).into()),
            cx: 100.0,
            cy: 100.0,
            r: 50.0,
            ir: 20.0,
            start_angle,
            delta,
            ..Default::default()
        };
        // A quarter of a ring, clockwise from 12 o'clock: out along the
        // outer edge, back along the inner one.
        let quarter = "M100 50a50 50 0 0 1 50 50h-30a20 20 0 0 0-20-20z";
        assert_eq!(quarter, sector(0.0, 90.0).path());
        assert_eq!(
            format!(r###"<path d="{quarter}" fill="#000"/>"###),
            sector(0.0, 90.0).svg()
        );
        // A backwards sweep is the same shape.
        assert_eq!(quarter, sector(90.0, -90.0).path());
        // More than half a turn takes the long way round on both edges.
        assert_eq!(
            "M100 50a50 50 0 1 1-50 50h30a20 20 0 1 0 20-20z",
            sector(0.0, 270.0).path()
        );
        // However thin, a sector keeps its angles.
        assert_eq!(
            "M100 50a50 50 0 0 1 .9 0l-.6 30a20 20 0 0 0-.3 0z",
            sector(0.0, 1.0).path()
        );
        // Without an inner radius it is a wedge from the center.
        let mut wedge = sector(0.0, 90.0);
        wedge.ir = 0.0;
        assert_eq!("M100 50a50 50 0 0 1 50 50h-50z", wedge.path());
        // A full turn is two outlines of two halves each: the ring, and
        // the hole the other way round.
        let ring =
            "M100 50a50 50 0 1 1 0 100 50 50 0 1 1 0-100zm0 30a20 20 0 1 0 0 40 20 20 0 1 0 0-40z";
        assert_eq!(ring, sector(0.0, 360.0).path());
        assert_eq!(ring, sector(0.0, 720.0).path());
        // Round caps: half circles as wide as the ring, at both ends.
        let mut round = sector(0.0, 90.0);
        round.round_cap = true;
        assert_eq!(
            "M100 50a50 50 0 0 1 50 50 15 15 0 0 1-30 0 20 20 0 0 0-20-20 15 15 0 0 1 0-30z",
            round.path()
        );
        // An inner radius beyond the outer one leaves nothing, not a mess.
        let mut inverted = sector(0.0, 90.0);
        inverted.ir = 80.0;
        assert_eq!(
            "M100 50a50 50 0 0 1 50 50h0a50 50 0 0 0-50-50z",
            inverted.path()
        );

        // Class, style, title and data attributes are written like a pie's.
        let mut titled = sector(0.0, 90.0);
        titled.class = Some("ct-trigger".to_string());
        titled.style = Some("animation-delay:10ms".to_string());
        titled.title = Some("A: 1".to_string());
        titled.dataset = vec![("series".to_string(), "A".to_string())];
        let svg = titled.svg();
        assert!(svg.contains(r#"class="ct-trigger" style="animation-delay:10ms" data-series="A""#));
        assert!(svg.contains("<title>A: 1</title>"));
    }
    #[test]
    fn test_line() {
        let line = Line::default();
        assert_eq!(1.0, line.stroke_width);
        assert_eq!(None, line.color);

        assert_eq!(
            r###"<line x1="0" y1="1" x2="30" y2="5" stroke="#000"/>"###,
            Line {
                color: Some((0, 0, 0).into()),
                stroke_width: 1.0,
                left: 0.0,
                top: 1.0,
                right: 30.0,
                bottom: 5.0,
                ..Default::default()
            }
            .svg()
        );

        assert_eq!(
            r###"<line x1="0" y1="1" x2="30" y2="5" stroke="#000" stroke-opacity=".5"/>"###,
            Line {
                color: Some((0, 0, 0, 128).into()),
                stroke_width: 1.0,
                left: 0.0,
                top: 1.0,
                right: 30.0,
                bottom: 5.0,
                ..Default::default()
            }
            .svg()
        );

        assert_eq!(
            r###"<line x1="0" y1="1" x2="30" y2="5"/>"###,
            Line {
                color: None,
                stroke_width: 1.0,
                left: 0.0,
                top: 1.0,
                right: 30.0,
                bottom: 5.0,
                ..Default::default()
            }
            .svg()
        );

        assert_eq!(
            r###"<line x1="30" y1="10" x2="300" y2="10" stroke="#000" stroke-opacity=".5" stroke-dasharray="4,2"/>"###,
            Line {
                color: Some((0, 0, 0, 128).into()),
                stroke_width: 1.0,
                left: 30.0,
                top: 10.0,
                right: 300.0,
                bottom: 10.0,
                stroke_dash_array: Some("4,2".to_string()),
                ..Default::default()
            }
            .svg()
        );
    }

    #[test]
    fn test_rect_dataset() {
        assert_eq!(
            r###"<rect width="10" height="10" data-date="2026-01-05" data-value="2" data-note="a&quot;b&amp;c"/>"###,
            Rect {
                left: 0.0,
                top: 0.0,
                width: 10.0,
                height: 10.0,
                dataset: vec![
                    ("date".to_string(), "2026-01-05".to_string()),
                    ("value".to_string(), "2".to_string()),
                    // dropped: empty key, key that is not a valid attribute
                    // name, and empty value
                    ("".to_string(), "x".to_string()),
                    ("bad key".to_string(), "x".to_string()),
                    ("empty".to_string(), "".to_string()),
                    // values are escaped like any other attribute
                    ("note".to_string(), r#"a"b&c"#.to_string()),
                ],
                ..Default::default()
            }
            .svg()
        );
    }

    #[test]
    fn test_rect() {
        assert_eq!(
            r###"<rect width="50" height="20" rx="3" ry="4" stroke="#000" fill="#FFF"/>"###,
            Rect {
                color: Some((0, 0, 0).into()),
                fill: Some(Fill::Solid((255, 255, 255).into())),
                left: 0.0,
                top: 0.0,
                width: 50.0,
                height: 20.0,
                rx: Some(3.0),
                ry: Some(4.0),
                ..Default::default()
            }
            .svg()
        );

        assert_eq!(
            r###"<rect width="50" height="20" rx="3" ry="4" stroke="#000" stroke-opacity=".5" fill="#FFF" fill-opacity=".2"/>"###,
            Rect {
                color: Some((0, 0, 0, 128).into()),
                fill: Some(Fill::Solid((255, 255, 255, 50).into())),
                left: 0.0,
                top: 0.0,
                width: 50.0,
                height: 20.0,
                rx: Some(3.0),
                ry: Some(4.0),
                ..Default::default()
            }
            .svg()
        );

        assert_eq!(
            r###"<rect width="50" height="20"/>"###,
            Rect {
                left: 0.0,
                top: 0.0,
                width: 50.0,
                height: 20.0,
                ..Default::default()
            }
            .svg()
        );

        // Linear gradient fill
        assert_eq!(
            r###"<defs><linearGradient id="grad_FF0000FF_0000FFFF_90" y1=".5" y2=".5"><stop offset="0" stop-color="#F00"/><stop offset="1" stop-color="#00F"/></linearGradient></defs><rect width="100" height="50" fill="url(#grad_FF0000FF_0000FFFF_90)"/>"###,
            Rect {
                fill: Some(Fill::LinearGradient {
                    start_color: (255, 0, 0).into(),
                    end_color: (0, 0, 255).into(),
                    angle: 90.0,
                }),
                left: 0.0,
                top: 0.0,
                width: 100.0,
                height: 50.0,
                ..Default::default()
            }
            .svg()
        );
    }

    #[test]
    fn test_bubble() {
        let c = Bubble {
            r: 15.0,
            x: 50.0,
            y: 50.0,
            fill: "#7EB26D".into(),
        };

        assert_eq!(
            r###"<path d="M40.4 61.5A15 15 0 0 1 35 50a15 15 0 0 1 30 0 15 15 0 0 1-5.4 11.5l-9.6 11z" fill="#7EB26D"/>"###,
            c.svg()
        );
    }

    #[test]
    fn test_polyline() {
        let polyline = Polyline::default();
        assert_eq!(1.0, polyline.stroke_width);
        assert_eq!(None, polyline.color);

        assert_eq!(
            r###"<polyline fill="none" points="0,0 10,30 20,60 30,120" stroke="#000"/>"###,
            Polyline {
                color: Some((0, 0, 0).into()),
                stroke_width: 1.0,
                points: vec![
                    (0.0, 0.0).into(),
                    (10.0, 30.0).into(),
                    (20.0, 60.0).into(),
                    (30.0, 120.0).into(),
                ],
                ..Default::default()
            }
            .svg()
        );

        assert_eq!(
            r###"<polyline fill="none" points="0,0 10,30 20,60 30,120" stroke="#000" stroke-opacity=".5"/>"###,
            Polyline {
                color: Some((0, 0, 0, 128).into()),
                stroke_width: 1.0,
                points: vec![
                    (0.0, 0.0).into(),
                    (10.0, 30.0).into(),
                    (20.0, 60.0).into(),
                    (30.0, 120.0).into(),
                ],
                ..Default::default()
            }
            .svg()
        );

        assert_eq!(
            r###"<polyline fill="none" points="0,0 10,30 20,60 30,120"/>"###,
            Polyline {
                color: None,
                stroke_width: 1.0,
                points: vec![
                    (0.0, 0.0).into(),
                    (10.0, 30.0).into(),
                    (20.0, 60.0).into(),
                    (30.0, 120.0).into(),
                ],
                ..Default::default()
            }
            .svg()
        );
    }

    #[test]
    fn test_circle() {
        let c = Circle::default();
        assert_eq!(None, c.stroke_color);
        assert_eq!(None, c.fill);
        assert_eq!(1.0, c.stroke_width);
        assert_eq!(3.0, c.r);

        assert_eq!(
            r###"<circle cx="10" cy="10" r="3" stroke="#000" fill="#FFF"/>"###,
            Circle {
                stroke_color: Some((0, 0, 0).into()),
                fill: Some((255, 255, 255).into()),
                stroke_width: 1.0,
                cx: 10.0,
                cy: 10.0,
                r: 3.0,
                ..Default::default()
            }
            .svg()
        );

        assert_eq!(
            r###"<circle cx="10" cy="10" r="3" stroke="#000" stroke-opacity=".5" fill-opacity=".08" fill="#FFF"/>"###,
            Circle {
                stroke_color: Some((0, 0, 0, 128).into()),
                fill: Some((255, 255, 255, 20).into()),
                stroke_width: 1.0,
                cx: 10.0,
                cy: 10.0,
                r: 3.0,
                ..Default::default()
            }
            .svg()
        );

        assert_eq!(
            r###"<circle cx="10" cy="10" r="3" fill="none"/>"###,
            Circle {
                stroke_color: None,
                fill: None,
                stroke_width: 1.0,
                cx: 10.0,
                cy: 10.0,
                r: 3.0,
                ..Default::default()
            }
            .svg()
        );
    }

    #[test]
    fn test_arrow() {
        assert_eq!(
            r###"<path d="M30 30l-5-5 15 5-15 5z" fill="#7EB26D" stroke="#7EB26D"/>"###,
            Arrow {
                x: 30.0,
                y: 30.0,
                stroke_color: (126, 178, 109).into(),
                ..Arrow::default()
            }
            .svg()
        );
    }

    #[test]
    fn test_polygon() {
        assert_eq!(
            r###"<polygon points="0,0 10,30 20,60 30,20" stroke="#000" fill="#FFF"/>"###,
            Polygon {
                color: Some((0, 0, 0).into()),
                fill: Some((255, 255, 255).into()),
                points: vec![
                    (0.0, 0.0).into(),
                    (10.0, 30.0).into(),
                    (20.0, 60.0).into(),
                    (30.0, 20.0).into(),
                ],
                ..Default::default()
            }
            .svg()
        );
        assert_eq!(
            r###"<polygon points="0,0 10,30 20,60 30,20" stroke="#000" stroke-opacity=".5" fill="#FFF" fill-opacity=".08"/>"###,
            Polygon {
                color: Some((0, 0, 0, 128).into()),
                fill: Some((255, 255, 255, 20).into()),
                points: vec![
                    (0.0, 0.0).into(),
                    (10.0, 30.0).into(),
                    (20.0, 60.0).into(),
                    (30.0, 20.0).into(),
                ],
                ..Default::default()
            }
            .svg()
        );
        assert_eq!(
            r###"<polygon points="0,0 10,30 20,60 30,20"/>"###,
            Polygon {
                color: None,
                fill: None,
                points: vec![
                    (0.0, 0.0).into(),
                    (10.0, 30.0).into(),
                    (20.0, 60.0).into(),
                    (30.0, 20.0).into(),
                ],
                ..Default::default()
            }
            .svg()
        );
    }

    #[test]
    fn test_text() {
        assert_eq!(
            r###"<text font-size="14" x="0" y="0" dx="5" dy="5" font-weight="bold" transform="translate(-36 45.5)" font-family="Roboto" fill="#000">Hello World!</text>"###,
            Text {
                text: "Hello World!".to_string(),
                font_family: Some(DEFAULT_FONT_FAMILY.to_string()),
                font_size: Some(14.0),
                font_color: Some((0, 0, 0).into()),
                x: Some(0.0),
                y: Some(0.0),
                dy: Some(5.0),
                dx: Some(5.0),
                font_weight: Some("bold".to_string()),
                transform: Some("translate(-36 45.5)".to_string()),
                ..Default::default()
            }
            .svg()
        );

        assert_eq!(
            r###"<text>Hello World!</text>"###,
            Text {
                text: "Hello World!".to_string(),
                ..Default::default()
            }
            .svg()
        );
    }

    #[test]
    fn test_pie() {
        let p = Pie {
            fill: Fill::Solid((0, 0, 0, 128).into()),
            stroke_color: Some((0, 0, 0).into()),
            cx: 250.0,
            cy: 250.0,
            r: 250.0,
            ir: 60.0,
            start_angle: 45.0,
            delta: 45.0,
            ..Default::default()
        };
        assert_eq!(
            r###"<path d="M298.1 201.9l123-123a8 8 0 0 1 11.7.6 250 250 0 0 1 67 161.8 8 8 0 0 1-7.8 8.7H318a8 8 0 0 1-8-2.1 60 60 0 0 0-16.1-38.8 8 8 0 0 1 4.2-7.2z" fill="#000" fill-opacity=".5" stroke="#000"/>"###,
            p.svg()
        );

        let p = Pie {
            fill: Fill::Solid((0, 0, 0, 128).into()),
            stroke_color: Some((0, 0, 0).into()),
            cx: 250.0,
            cy: 250.0,
            r: 250.0,
            ir: 0.0,
            start_angle: 45.0,
            delta: 45.0,
            border_radius: 0.0,
            ..Default::default()
        };
        assert_eq!(
            r###"<path d="M250 250L426.8 73.2l6 6.3a250 250 0 0 1 67 161.8l.2 8.7H250z" fill="#000" fill-opacity=".5" stroke="#000"/>"###,
            p.svg()
        );

        let p = Pie {
            fill: Fill::Solid((0, 0, 0, 128).into()),
            stroke_color: Some((0, 0, 0).into()),
            cx: 250.0,
            cy: 250.0,
            r: 250.0,
            ir: 0.0,
            start_angle: 45.0,
            delta: 45.0,
            ..Default::default()
        };
        assert_eq!(
            r###"<path d="M250 250L421.1 78.9a8 8 0 0 1 11.7.6 250 250 0 0 1 67 161.8 8 8 0 0 1-7.8 8.7H258z" fill="#000" fill-opacity=".5" stroke="#000"/>"###,
            p.svg()
        );

        let p = Pie {
            fill: Fill::Solid((0, 0, 0, 128).into()),
            stroke_color: Some((0, 0, 0).into()),
            cx: 150.0,
            cy: 150.0,
            r: 50.0,
            ir: 25.0,
            start_angle: 45.0,
            delta: 230.0,
            ..Default::default()
        };
        assert_eq!(
            r###"<path d="M173.3 126.7l6.4-6.4a8 8 0 0 1 6.9-4.4 50 50 0 0 1-70.7 70.7 50 50 0 0 1-15.8-39.2 8 8 0 0 1 8.1-1.1l8.9.8a8 8 0 0 1 7.9 1.6 25 25 0 0 0 49.9 3.5 25 25 0 0 0-6.6-19.2 8 8 0 0 1 5-6.3z" fill="#000" fill-opacity=".5" stroke="#000"/>"###,
            p.svg()
        );
    }

    #[test]
    fn test_smooth_line() {
        let line = SmoothLine::default();
        assert_eq!(None, line.color);
        assert_eq!(1.0, line.stroke_width);
        assert_eq!(Some(Symbol::Circle(2.0, None)), line.symbol);

        assert_eq!(
            r###"<g stroke="#000"><path d="M0 0c2.5 7.5 8.1 22.3 10 30 3.1 12.3 7.7 51.1 10 50 2.7-1.4 6.7-55.1 10-60 1.7-2.6 7.5 22.5 10 30" fill="none"/><g fill="#FFF"><circle cx="0" cy="0" r="3"/><circle cx="10" cy="30" r="3"/><circle cx="20" cy="80" r="3"/><circle cx="30" cy="20" r="3"/><circle cx="40" cy="50" r="3"/></g></g>"###,
            SmoothLine {
                color: Some((0, 0, 0).into()),
                points: vec![
                    (0.0, 0.0).into(),
                    (10.0, 30.0).into(),
                    (20.0, 80.0).into(),
                    (30.0, 20.0).into(),
                    (40.0, 50.0).into(),
                ],
                stroke_width: 1.0,
                symbol: Some(Symbol::Circle(3.0, Some((255, 255, 255).into()))),
                ..Default::default()
            }
            .svg()
        );

        assert_eq!(
            r###"<path d="M0 0c2.5 7.5 8.1 22.3 10 30 3.1 12.3 7.7 51.1 10 50 2.7-1.4 6.7-55.1 10-60 1.7-2.6 7.5 22.5 10 30" fill="none"/>"###,
            SmoothLine {
                color: None,
                points: vec![
                    (0.0, 0.0).into(),
                    (10.0, 30.0).into(),
                    (20.0, 80.0).into(),
                    (30.0, 20.0).into(),
                    (40.0, 50.0).into(),
                ],
                stroke_width: 1.0,
                symbol: None,
                ..Default::default()
            }
            .svg()
        );
    }

    #[test]
    fn test_straight_line() {
        let line = StraightLine::default();
        assert_eq!(None, line.color);
        assert_eq!(1.0, line.stroke_width);
        assert_eq!(Some(Symbol::Circle(2.0, None)), line.symbol);

        assert_eq!(
            r###"<g stroke="#000" fill="none"><path d="M0 0l10 30 10 50 10-60 10 30"/><circle cx="0" cy="0" r="3"/><circle cx="10" cy="30" r="3"/><circle cx="20" cy="80" r="3"/><circle cx="30" cy="20" r="3"/><circle cx="40" cy="50" r="3"/></g>"###,
            StraightLine {
                color: Some((0, 0, 0).into()),
                points: vec![
                    (0.0, 0.0).into(),
                    (10.0, 30.0).into(),
                    (20.0, 80.0).into(),
                    (30.0, 20.0).into(),
                    (40.0, 50.0).into(),
                ],
                stroke_width: 1.0,
                symbol: Some(Symbol::Circle(3.0, None)),
                ..Default::default()
            }
            .svg()
        );

        assert_eq!(
            r###"<path d="M0 0l10 30 10 50 10-60 10 30" fill="none"/>"###,
            StraightLine {
                color: None,
                points: vec![
                    (0.0, 0.0).into(),
                    (10.0, 30.0).into(),
                    (20.0, 80.0).into(),
                    (30.0, 20.0).into(),
                    (40.0, 50.0).into(),
                ],
                stroke_width: 1.0,
                symbol: None,
                ..Default::default()
            }
            .svg()
        );
    }

    #[test]
    fn test_smooth_line_fill() {
        let fill = SmoothLineFill::default();
        assert_eq!(0.0, fill.bottom);
        assert_eq!(Fill::Solid((255, 255, 255, 255).into()), fill.fill);

        assert_eq!(
            r###"<path d="M0 0c2.5 7.5 8.1 22.3 10 30 3.1 12.3 7.7 51.1 10 50 2.7-1.4 6.7-55.1 10-60 1.7-2.6 7.5 22.5 10 30v50H0z" fill="#000" fill-opacity=".5"/>"###,
            SmoothLineFill {
                fill: Fill::Solid((0, 0, 0, 128).into()),
                points: vec![
                    (0.0, 0.0).into(),
                    (10.0, 30.0).into(),
                    (20.0, 80.0).into(),
                    (30.0, 20.0).into(),
                    (40.0, 50.0).into(),
                ],
                bottom: 100.0,
            }
            .svg()
        );
    }
    #[test]
    fn test_straight_line_fill() {
        let fill = StraightLineFill::default();
        assert_eq!(Fill::Solid(Color::default()), fill.fill);
        assert_eq!(0.0, fill.bottom);

        assert_eq!(
            r###"<path d="M0 0l10 30 10 50 10-60 10 30v50H0z" fill="#000" fill-opacity=".5"/>"###,
            StraightLineFill {
                fill: Fill::Solid((0, 0, 0, 128).into()),
                points: vec![
                    (0.0, 0.0).into(),
                    (10.0, 30.0).into(),
                    (20.0, 80.0).into(),
                    (30.0, 20.0).into(),
                    (40.0, 50.0).into(),
                ],
                bottom: 100.0,
                ..Default::default()
            }
            .svg()
        );
    }

    #[test]
    fn test_grid() {
        assert_eq!(
            r###"<path d="M58.3 10v290M106.7 10v290M155 10v290M203.3 10v290M251.7 10v290M10 68h290M10 126h290M10 184h290M10 242h290" stroke="#000"/>"###,
            Grid {
                left: 10.0,
                top: 10.0,
                right: 300.0,
                bottom: 300.0,
                color: Some((0, 0, 0).into()),
                stroke_width: 1.0,
                verticals: 6,
                hidden_verticals: vec![0, 6],
                horizontals: 5,
                hidden_horizontals: vec![0, 5],
                ..Default::default()
            }
            .svg()
        );
    }
    #[test]
    fn test_axis() {
        let a = Axis::default();
        assert_eq!(Position::Bottom, a.position);
        assert_eq!(14.0, a.font_size);
        assert_eq!(DEFAULT_FONT_FAMILY, a.font_family);
        assert_eq!(None, a.font_color);
        assert_eq!(None, a.stroke_color);
        assert_eq!(5.0, a.name_gap);
        assert_eq!(Align::Center, a.name_align);
        assert_eq!(5.0, a.tick_length);

        assert_eq!(
            r###"<path d="M0 50h300M0 50v5m42.9-5v5m42.8-5v5m42.9-5v5m42.8-5v5m42.9-5v5m42.8-5v5M300 50v5" stroke="#000"/><g font-size="14" font-family="Roboto" fill="#000"><text x="7.4" y="69">Mon</text><text x="52.3" y="69">Tue</text><text x="93.1" y="69">Wed</text><text x="138" y="69">Thu</text><text x="184.9" y="69">Fri</text><text x="224.7" y="69">Sat</text><text x="266.6" y="69">Sun</text></g>"###,
            Axis {
                position: Position::Bottom,
                split_number: 7,
                font_color: Some((0, 0, 0).into()),
                data: vec![
                    "Mon".to_string(),
                    "Tue".to_string(),
                    "Wed".to_string(),
                    "Thu".to_string(),
                    "Fri".to_string(),
                    "Sat".to_string(),
                    "Sun".to_string(),
                ],
                stroke_color: Some((0, 0, 0).into()),
                left: 0.0,
                top: 50.0,
                width: 300.0,
                height: 30.0,
                ..Default::default()
            }
            .svg()
            .unwrap()
        );
    }

    #[test]
    fn test_legend() {
        assert_eq!(
            r###"<g stroke="#000" stroke-width="2"><line x1="10" y1="40" x2="35" y2="40"/><circle cx="22.5" cy="40" r="5.5" fill="#000"/></g><text font-size="14" x="38" y="44" font-family="Roboto" fill="#000">Line</text>"###,
            Legend {
                text: "Line".to_string(),
                font_size: 14.0,
                font_family: DEFAULT_FONT_FAMILY.to_string(),
                font_color: Some((0, 0, 0).into()),
                stroke_color: Some((0, 0, 0).into()),
                fill: Some((0, 0, 0).into()),
                left: 10.0,
                top: 30.0,
                ..Default::default()
            }
            .svg()
        );

        assert_eq!(
            r###"<rect x="10" y="35" width="25" height="10" stroke="#000" fill="#000"/><text font-size="14" x="38" y="44" font-family="Roboto" fill="#000">Line</text>"###,
            Legend {
                text: "Line".to_string(),
                font_size: 14.0,
                font_family: DEFAULT_FONT_FAMILY.to_string(),
                font_color: Some((0, 0, 0).into()),
                stroke_color: Some((0, 0, 0).into()),
                fill: Some((0, 0, 0).into()),
                left: 10.0,
                top: 30.0,
                category: LegendCategory::Rect,
                ..Default::default()
            }
            .svg()
        );
    }

    #[test]
    fn test_wrap_legends_to_rows() {
        let rows = wrap_legends_to_rows(
            DEFAULT_FONT_FAMILY,
            14.0,
            &[
                "M1 - End of Inception",
                "M2 - End of Elaboration",
                "M3 - End of Construction",
                "M4 - End of Completion",
            ],
            600.0,
        );
        assert_eq!(
            rows,
            vec![
                (
                    551.0,
                    vec![
                        "M1 - End of Inception",
                        "M2 - End of Elaboration",
                        "M3 - End of Construction"
                    ]
                ),
                (181.0, vec!["M4 - End of Completion"])
            ]
        );
    }

    #[test]
    fn test_streaming_edge_cases() {
        // Text escaping and spans streaming.
        let t = Text {
            text: "A & B < C > D".to_string(),
            ..Default::default()
        };
        assert_eq!("<text>A &amp; B &lt; C &gt; D</text>", t.svg());

        let spanned = Text {
            spans: vec![
                TextSpan {
                    text: "plain ".to_string(),
                    bold: false,
                    italic: false,
                },
                TextSpan {
                    text: "b&i".to_string(),
                    bold: true,
                    italic: true,
                },
                TextSpan {
                    text: "".to_string(),
                    bold: true,
                    italic: false,
                },
            ],
            ..Default::default()
        };
        assert_eq!(
            "<text>plain <tspan font-weight=\"bold\" font-style=\"italic\">b&amp;i</tspan></text>",
            spanned.svg()
        );

        // Title escaping via TagWriter::close_with_title.
        let r = Rect {
            width: 10.0,
            height: 20.0,
            title: Some("x < y & z > 0".to_string()),
            ..Default::default()
        };
        assert_eq!(
            "<rect width=\"10\" height=\"20\"><title>x &lt; y &amp; z &gt; 0</title></rect>",
            r.svg()
        );

        // SmoothBand streaming (standard & monotone) + short guard.
        let empty_band = SmoothBand {
            top: vec![(0.0, 10.0).into()],
            bottom: vec![(0.0, 20.0).into()],
            ..Default::default()
        };
        assert_eq!("", empty_band.svg());

        let band = SmoothBand {
            top: vec![(0.0, 10.0).into(), (50.0, 20.0).into(), (100.0, 5.0).into()],
            bottom: vec![
                (0.0, 40.0).into(),
                (50.0, 50.0).into(),
                (100.0, 35.0).into(),
            ],
            fill: Some((10, 20, 30, 128).into()),
            class: Some("band".to_string()),
            title: Some("A & B".to_string()),
            dataset: vec![("k".to_string(), "v".to_string())],
            ..Default::default()
        };
        let mut streamed_band = String::new();
        band.write_svg(&mut streamed_band);
        assert_eq!(band.svg(), streamed_band);
        assert!(
            streamed_band.starts_with("<path d=\"M0 10c"),
            "{streamed_band}"
        );
        assert!(
            streamed_band
                .contains("fill=\"#0A141E\" fill-opacity=\".5\" class=\"band\" data-k=\"v\"")
        );
        assert!(streamed_band.contains("<title>A &amp; B</title>"));

        let mut streamed_monotone = String::new();
        band.write_svg_monotone(&mut streamed_monotone);
        assert_eq!(band.svg_monotone(), streamed_monotone);

        // Grid with all lines hidden renders empty.
        let hidden_grid = Grid {
            left: 0.0,
            top: 0.0,
            right: 100.0,
            bottom: 100.0,
            stroke_width: 1.0,
            verticals: 1,
            hidden_verticals: vec![0, 1],
            horizontals: 0,
            ..Default::default()
        };
        assert_eq!("", hidden_grid.svg());

        // Axis with transparent stroke_color and empty label preserves framing.
        let transparent_axis = Axis {
            stroke_color: Some((0, 0, 0, 0).into()),
            data: vec!["".to_string(), "X".to_string()],
            width: 100.0,
            height: 20.0,
            ..Default::default()
        };
        let axis_svg = transparent_axis.svg().unwrap();
        assert!(axis_svg.starts_with("<text "), "{axis_svg}");
        assert!(axis_svg.ends_with("</text>"), "{axis_svg}");

        // write_svg_open_with_view_box with offset and viewBox.
        let mut svg_open = String::new();
        write_svg_open_with_view_box(&mut svg_open, 100.0, 50.0, 10.5, 20.0, Some((200.0, 100.0)));
        assert_eq!(
            "<svg width=\"100\" height=\"50\" viewBox=\"0 0 200 100\" xmlns=\"http://www.w3.org/2000/svg\" x=\"10.5\" y=\"20\">",
            svg_open
        );
    }
}
