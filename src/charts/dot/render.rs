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

//! Pure-Rust Graphviz DOT renderer backed by the shared Sugiyama layered
//! engine and Fruchterman–Reingold / circular force layout.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fmt::Write as _;

use super::super::base::{
    compute_diagram_header_height, create_scaled_diagram_canvas, draw_diagram_header,
    is_safe_link_url,
};
use super::super::canvas::Canvas;
use super::super::color::{Color, ensure_readable_text, mix_color, parse_css_color};
use super::super::common::{Align, AnimationConfig, Fill};
use super::super::component::{Circle, Line, RawPath, Rect, Text, TextSpan};
use super::super::error::Result;
use super::super::font::{measure_text_advance_family, measure_text_width_family};
use super::super::layout::{
    EdgeRouting, LayeredEdgeInput, LayeredGraph, LayeredNodeInput, LayeredSubgraphInput,
    LayoutDirection, SubgraphBox, force, sugiyama,
};
use super::super::theme::Theme;
use super::super::util::{Point, write_float};
use super::DotChart;
use super::parser::{
    AttrMap, DotCluster, DotEdge, DotGraph, DotNode, DotVal, RankKind, decode_html_entities,
    is_compass_pt,
};

const POINTS_PER_INCH: f32 = 72.0;
const BASE_FONT_SIZE: f32 = 13.0;
const EDGE_FONT_SIZE: f32 = 11.0;
const CLUSTER_FONT_SIZE: f32 = 12.0;
const CANVAS_PAD: f32 = 24.0;
const DEFAULT_RANK_SEP: f32 = 54.0;
const DEFAULT_NODE_SEP: f32 = 34.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ShapeKind {
    Ellipse,
    Box,
    Circle,
    DoubleCircle,
    Point,
    PlainText,
    Diamond,
    Hexagon,
    Octagon,
    Parallelogram,
    Trapezium,
    InvTrapezium,
    House,
    InvHouse,
    Triangle,
    InvTriangle,
    Cylinder,
    Note,
    Folder,
    Tab,
    Component,
    RightArrow,
    LeftArrow,
    Record,
    HtmlTable,
}

#[derive(Clone, Debug, Default)]
struct StyleFlags {
    filled: bool,
    rounded: bool,
    dashed: bool,
    dotted: bool,
    bold: bool,
    invis: bool,
    diagonals: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct TextRun {
    text: String,
    bold: bool,
    italic: bool,
    underline: bool,
    strikethrough: bool,
    font_size: Option<f32>,
    color: Option<Color>,
}

impl TextRun {
    fn same_style(&self, other: &Self) -> bool {
        self.bold == other.bold
            && self.italic == other.italic
            && self.underline == other.underline
            && self.strikethrough == other.strikethrough
            && self.font_size == other.font_size
            && self.color == other.color
    }
}

#[derive(Clone, Debug)]
struct TextLine {
    runs: Vec<TextRun>,
    align: Align,
}

impl TextLine {
    fn plain(text: String, align: Align) -> Self {
        Self {
            runs: vec![TextRun {
                text,
                bold: false,
                italic: false,
                underline: false,
                strikethrough: false,
                font_size: None,
                color: None,
            }],
            align,
        }
    }

    fn is_empty(&self) -> bool {
        self.runs.iter().all(|r| r.text.is_empty())
    }

    fn max_font_size(&self, base: f32) -> f32 {
        let m = self
            .runs
            .iter()
            .map(|r| r.font_size.unwrap_or(base))
            .fold(0.0_f32, f32::max);
        if m > 0.0 { m } else { base }
    }
}

#[derive(Clone, Debug)]
struct RecordCell {
    port: Option<String>,
    lines: Vec<TextLine>,
    children: Vec<RecordCell>,
    horizontal: bool,
    rel_x: f32,
    rel_y: f32,
    width: f32,
    height: f32,
}

#[derive(Clone, Debug)]
struct HtmlCell {
    port: Option<String>,
    bgcolor: Option<Color>,
    border_color: Option<Color>,
    border: Option<f32>,
    align: Align,
    colspan: usize,
    rowspan: usize,
    lines: Vec<TextLine>,
    col_start: usize,
    row_start: usize,
    rel_x: f32,
    rel_y: f32,
    width: f32,
    height: f32,
}

#[derive(Clone, Debug)]
struct HtmlTableSpec {
    cells: Vec<HtmlCell>,
    table_bgcolor: Option<Color>,
    border_color: Option<Color>,
    border: f32,
    cellborder: f32,
    cellpadding: f32,
    total_w: f32,
    total_h: f32,
}

#[derive(Clone, Debug)]
enum LabelContent {
    Plain(Vec<TextLine>),
    Record(RecordCell),
    HtmlTable(HtmlTableSpec),
}

#[derive(Clone, Copy, Debug)]
struct RelRect {
    dx: f32,
    dy: f32,
    w: f32,
    h: f32,
}

#[derive(Clone, Debug)]
struct NodeVisual {
    cx: f32,
    cy: f32,
    width: f32,
    height: f32,
    shape: ShapeKind,
    style: StyleFlags,
    fill: Option<Color>,
    stroke: Option<Color>,
    stroke_width: f32,
    peripheries: usize,
    font_family: String,
    font_size: f32,
    font_color: Color,
    pad_x: f32,
    content: LabelContent,
    ports: HashMap<String, RelRect>,
    link_url: Option<String>,
    link_target: Option<String>,
    tooltip: Option<String>,
    sketch: bool,
}

#[derive(Clone, Debug)]
struct DotPalette {
    opaque_bg: Color,
    node_fill: Color,
    node_filled_default: Color,
    node_stroke: Color,
    node_text: Color,
    edge_stroke: Color,
    edge_text: Color,
    cluster_fill: Color,
    cluster_stroke: Color,
    cluster_text: Color,
    label_pill_bg: Color,
}

impl DotPalette {
    fn from_theme(theme: &Theme, bg_override: Option<Color>) -> Self {
        let bg = bg_override.unwrap_or(theme.background_color);
        let is_light = if bg.is_transparent() {
            theme.is_light
        } else {
            bg.is_light()
        };
        let opaque_bg = if bg.is_transparent() {
            if is_light {
                (255, 255, 255).into()
            } else {
                (24, 24, 28).into()
            }
        } else {
            bg.with_alpha(255)
        };

        let accent = theme
            .series
            .colors
            .first()
            .copied()
            .unwrap_or_else(|| (84, 112, 198).into())
            .with_alpha(255);

        let node_fill = if is_light {
            mix_color((255, 255, 255).into(), accent, 0.04)
        } else {
            mix_color(opaque_bg, (255, 255, 255).into(), 0.08)
        };
        let node_filled_default = if is_light {
            mix_color((241, 245, 249).into(), accent, 0.08)
        } else {
            mix_color(opaque_bg, (255, 255, 255).into(), 0.14)
        };
        let node_stroke = if !theme.x_axis.stroke_color.is_zero() {
            let candidate = theme.x_axis.stroke_color.with_alpha(255);
            if candidate == opaque_bg {
                if is_light {
                    (100, 116, 139).into()
                } else {
                    (148, 163, 184).into()
                }
            } else {
                mix_color(
                    candidate,
                    if is_light {
                        (51, 65, 85).into()
                    } else {
                        (203, 213, 225).into()
                    },
                    0.45,
                )
            }
        } else if is_light {
            (71, 85, 105).into()
        } else {
            (148, 163, 184).into()
        };

        let preferred_text = if !theme.title.font.color.is_zero() {
            theme.title.font.color.with_alpha(255)
        } else if is_light {
            (31, 35, 40).into()
        } else {
            (229, 231, 235).into()
        };
        let node_text = ensure_readable_text(node_fill, preferred_text);
        let edge_stroke = mix_color(node_text, node_stroke, 0.35);
        let edge_text = ensure_readable_text(opaque_bg, preferred_text);
        let cluster_fill = mix_color(opaque_bg, accent, if is_light { 0.05 } else { 0.09 })
            .with_alpha(if is_light { 210 } else { 195 });
        let cluster_stroke = node_stroke.with_alpha(180);
        let cluster_text = ensure_readable_text(opaque_bg, preferred_text);
        let label_pill_bg = opaque_bg.with_alpha(232);

        Self {
            opaque_bg,
            node_fill,
            node_filled_default,
            node_stroke,
            node_text,
            edge_stroke,
            edge_text,
            cluster_fill,
            cluster_stroke,
            cluster_text,
            label_pill_bg,
        }
    }
}

fn attr_str<'a>(attrs: &'a AttrMap, key: &str) -> Option<&'a str> {
    attrs.get(key).map(DotVal::as_raw)
}

fn attr_plain(attrs: &AttrMap, key: &str) -> Option<String> {
    attrs.get(key).map(DotVal::as_plain)
}

fn attr_f32(attrs: &AttrMap, key: &str) -> Option<f32> {
    attr_plain(attrs, key)?
        .trim()
        .trim_end_matches("px")
        .trim_end_matches("pt")
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite())
}

fn attr_bool(attrs: &AttrMap, key: &str) -> Option<bool> {
    let raw = attr_plain(attrs, key)?;
    let lower = raw.trim().to_ascii_lowercase();
    match lower.as_str() {
        "true" | "yes" | "1" => Some(true),
        "false" | "no" | "0" => Some(false),
        _ => None,
    }
}

fn resolve_dot_color(spec: &str) -> Option<Color> {
    let mut s = spec.trim();
    if s.is_empty() {
        return None;
    }
    // Graphviz colorList: `c1:c2` or `c1;0.5:c2` — use the primary stop.
    if let Some((first, _)) = s.split_once(':') {
        s = first.trim();
    }
    if let Some((c, _weight)) = s.split_once(';') {
        s = c.trim();
    }
    if s.eq_ignore_ascii_case("none") || s.eq_ignore_ascii_case("transparent") {
        return Some(Color::transparent());
    }
    if let Some(c) = parse_css_color(s) {
        return Some(c);
    }

    // Graphviz HSV numeric triples: "H S V" or "H,S,V" in [0, 1].
    if let Some(hsv) = parse_dot_hsv(s) {
        return Some(hsv);
    }

    // X11 numbered shade suffix fallback: `lightblue1..4`, `steelblue3`, etc.
    let lower = s.to_ascii_lowercase();
    if let Some(last) = lower.as_bytes().last().copied()
        && matches!(last, b'1'..=b'4')
        && lower.len() > 2
        && !lower.ends_with("gray1")
        && !lower.ends_with("grey1")
    {
        let base = &lower[..lower.len() - 1];
        if let Some(base_color) = parse_css_color(base) {
            return Some(match last {
                b'1' => mix_color(base_color, (255, 255, 255).into(), 0.08),
                b'2' => mix_color(base_color, (0, 0, 0).into(), 0.08),
                b'3' => mix_color(base_color, (0, 0, 0).into(), 0.22),
                b'4' => mix_color(base_color, (0, 0, 0).into(), 0.40),
                _ => base_color,
            });
        }
    }

    None
}

fn parse_dot_hsv(s: &str) -> Option<Color> {
    let parts: Vec<&str> = s
        .split([',', ' ', '\t'])
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    if parts.len() != 3 && parts.len() != 4 {
        return None;
    }
    let h = parts[0].parse::<f32>().ok()?.clamp(0.0, 1.0) * 6.0;
    let sat = parts[1].parse::<f32>().ok()?.clamp(0.0, 1.0);
    let val = parts[2].parse::<f32>().ok()?.clamp(0.0, 1.0);
    let a = if parts.len() == 4 {
        (parts[3].parse::<f32>().ok()?.clamp(0.0, 1.0) * 255.0).round() as u8
    } else {
        255
    };
    let i = h.floor() as i32;
    let f = h - i as f32;
    let p = val * (1.0 - sat);
    let q = val * (1.0 - f * sat);
    let t = val * (1.0 - (1.0 - f) * sat);
    let (r, g, b) = match i.rem_euclid(6) {
        0 => (val, t, p),
        1 => (q, val, p),
        2 => (p, val, t),
        3 => (p, q, val),
        4 => (t, p, val),
        _ => (val, p, q),
    };
    Some(Color {
        r: (r * 255.0).round() as u8,
        g: (g * 255.0).round() as u8,
        b: (b * 255.0).round() as u8,
        a,
    })
}

fn parse_style_flags(raw: Option<&str>) -> StyleFlags {
    let mut flags = StyleFlags::default();
    let Some(raw) = raw else {
        return flags;
    };
    for token in raw
        .split([',', ' '])
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        match token.to_ascii_lowercase().as_str() {
            "filled" => flags.filled = true,
            "rounded" => flags.rounded = true,
            "dashed" => flags.dashed = true,
            "dotted" => flags.dotted = true,
            "bold" => flags.bold = true,
            "invis" | "invisible" => flags.invis = true,
            "diagonals" => flags.diagonals = true,
            _ => {}
        }
    }
    flags
}

fn parse_shape(raw: Option<&str>) -> (ShapeKind, bool, bool) {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return (ShapeKind::Ellipse, false, false);
    };
    match s.to_ascii_lowercase().as_str() {
        "ellipse" | "oval" => (ShapeKind::Ellipse, false, false),
        "box" | "rect" | "rectangle" | "square" => (ShapeKind::Box, false, false),
        "msquare" => (ShapeKind::Box, false, true),
        "circle" => (ShapeKind::Circle, false, false),
        "doublecircle" => (ShapeKind::DoubleCircle, false, false),
        "point" => (ShapeKind::Point, false, false),
        "plaintext" | "plain" | "none" => (ShapeKind::PlainText, false, false),
        "diamond" => (ShapeKind::Diamond, false, false),
        "mdiamond" => (ShapeKind::Diamond, false, true),
        "hexagon" => (ShapeKind::Hexagon, false, false),
        "octagon" => (ShapeKind::Octagon, false, false),
        "parallelogram" => (ShapeKind::Parallelogram, false, false),
        "trapezium" => (ShapeKind::Trapezium, false, false),
        "invtrapezium" => (ShapeKind::InvTrapezium, false, false),
        "house" => (ShapeKind::House, false, false),
        "invhouse" => (ShapeKind::InvHouse, false, false),
        "triangle" => (ShapeKind::Triangle, false, false),
        "invtriangle" => (ShapeKind::InvTriangle, false, false),
        "cylinder" => (ShapeKind::Cylinder, false, false),
        "note" => (ShapeKind::Note, false, false),
        "folder" => (ShapeKind::Folder, false, false),
        "tab" => (ShapeKind::Tab, false, false),
        "component" => (ShapeKind::Component, false, false),
        "cds" | "rarrow" | "rpromoter" => (ShapeKind::RightArrow, false, false),
        "larrow" | "lpromoter" => (ShapeKind::LeftArrow, false, false),
        "record" => (ShapeKind::Record, false, false),
        "mrecord" => (ShapeKind::Record, true, false),
        _ => (ShapeKind::Box, false, false),
    }
}

fn parse_margin_pt(attrs: &AttrMap, default_x: f32, default_y: f32) -> (f32, f32) {
    let Some(raw) = attr_plain(attrs, "margin") else {
        return (default_x, default_y);
    };
    let parts: Vec<f32> = raw
        .split([',', ' '])
        .filter_map(|p| p.trim().parse::<f32>().ok())
        .filter(|v| v.is_finite() && *v >= 0.0)
        .collect();
    match parts.as_slice() {
        [v] => (
            (v * POINTS_PER_INCH).max(2.0),
            (v * POINTS_PER_INCH).max(2.0),
        ),
        [x, y, ..] => (
            (x * POINTS_PER_INCH).max(2.0),
            (y * POINTS_PER_INCH).max(2.0),
        ),
        _ => (default_x, default_y),
    }
}

fn expand_substitutions(text: &str, node_id: Option<&str>, graph_name: Option<&str>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.peek().copied() {
                Some('N') if node_id.is_some() => {
                    chars.next();
                    out.push_str(node_id.unwrap_or(""));
                }
                Some('G') => {
                    chars.next();
                    out.push_str(graph_name.unwrap_or(""));
                }
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                    chars.next();
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn parse_plain_lines(
    val: &DotVal,
    node_id: Option<&str>,
    graph_name: Option<&str>,
) -> Vec<TextLine> {
    match val {
        DotVal::Html(html) => parse_inline_html_lines(html),
        DotVal::Text { raw, quoted } => {
            if !quoted {
                let s = expand_substitutions(raw, node_id, graph_name);
                return vec![TextLine::plain(s, Align::Center)];
            }
            let substituted = expand_substitutions(raw, node_id, graph_name);
            let mut lines = Vec::new();
            let mut buf = String::new();
            let mut ended_with_sep = false;
            let mut chars = substituted.chars().peekable();
            while let Some(c) = chars.next() {
                ended_with_sep = false;
                if c == '\\' {
                    match chars.peek().copied() {
                        Some('"') => {
                            chars.next();
                            buf.push('"');
                        }
                        Some('\\') => {
                            chars.next();
                            buf.push('\\');
                        }
                        Some('n') => {
                            chars.next();
                            lines.push(TextLine::plain(std::mem::take(&mut buf), Align::Center));
                            ended_with_sep = true;
                        }
                        Some('l') => {
                            chars.next();
                            lines.push(TextLine::plain(std::mem::take(&mut buf), Align::Left));
                            ended_with_sep = true;
                        }
                        Some('r') => {
                            chars.next();
                            lines.push(TextLine::plain(std::mem::take(&mut buf), Align::Right));
                            ended_with_sep = true;
                        }
                        Some('t') => {
                            chars.next();
                            buf.push_str("  ");
                        }
                        Some(other) => {
                            chars.next();
                            buf.push(other);
                        }
                        None => buf.push('\\'),
                    }
                } else if c == '\n' {
                    lines.push(TextLine::plain(std::mem::take(&mut buf), Align::Center));
                    ended_with_sep = true;
                } else {
                    buf.push(c);
                }
            }
            if !buf.is_empty() || !ended_with_sep {
                lines.push(TextLine::plain(buf, Align::Center));
            }
            if lines.is_empty() {
                lines.push(TextLine::plain(String::new(), Align::Center));
            }
            lines
        }
    }
}

fn parse_tag_attrs(tag: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let mut rest = tag.trim();
    // Skip tag name
    if let Some(pos) = rest.find(char::is_whitespace) {
        rest = rest[pos..].trim_start();
    } else {
        return map;
    }
    let bytes = rest.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    while i < len {
        while i < len && (bytes[i].is_ascii_whitespace() || bytes[i] == b'/') {
            i += 1;
        }
        if i >= len {
            break;
        }
        let k_start = i;
        while i < len && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' && bytes[i] != b'/' {
            i += 1;
        }
        let key = rest[k_start..i].to_ascii_lowercase();
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < len && bytes[i] == b'=' {
            i += 1;
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            let val = if i < len && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let q = bytes[i];
                i += 1;
                let v_start = i;
                while i < len && bytes[i] != q {
                    i += 1;
                }
                let v = &rest[v_start..i];
                if i < len {
                    i += 1;
                }
                v.to_string()
            } else {
                let v_start = i;
                while i < len && !bytes[i].is_ascii_whitespace() && bytes[i] != b'/' {
                    i += 1;
                }
                rest[v_start..i].to_string()
            };
            if !key.is_empty() {
                map.insert(key, val);
            }
        }
    }
    map
}

fn collapse_html_whitespace(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_ws = false;
    for ch in s.chars() {
        if matches!(ch, ' ' | '\t' | '\n' | '\r') {
            if !prev_ws {
                out.push(' ');
                prev_ws = true;
            }
        } else {
            out.push(ch);
            prev_ws = false;
        }
    }
    out
}

fn finalize_html_line(runs: &mut Vec<TextRun>, align: Align) -> TextLine {
    while let Some(last) = runs.last_mut() {
        let trimmed = last.text.trim_end();
        if trimmed.is_empty() {
            runs.pop();
        } else {
            if trimmed.len() != last.text.len() {
                last.text = trimmed.to_string();
            }
            break;
        }
    }
    TextLine {
        runs: std::mem::take(runs),
        align,
    }
}

fn parse_inline_html_lines(html: &str) -> Vec<TextLine> {
    let mut lines: Vec<TextLine> = Vec::new();
    let mut current_runs: Vec<TextRun> = Vec::new();
    let mut bold_depth = 0usize;
    let mut italic_depth = 0usize;
    let mut underline_depth = 0usize;
    let mut strike_depth = 0usize;
    let mut font_stack: Vec<(Option<f32>, Option<Color>)> = Vec::new();
    let mut cur_align = Align::Center;

    let push_chunk = |runs: &mut Vec<TextRun>,
                      raw_chunk: &str,
                      bold: bool,
                      italic: bool,
                      underline: bool,
                      strikethrough: bool,
                      font_stack: &[(Option<f32>, Option<Color>)]| {
        if raw_chunk.is_empty() {
            return;
        }
        let collapsed = collapse_html_whitespace(raw_chunk);
        let decoded = decode_html_entities(&collapsed);
        let text = if runs.is_empty() {
            decoded.trim_start().to_string()
        } else {
            decoded
        };
        if text.is_empty() {
            return;
        }
        let (font_size, color) = font_stack.last().copied().unwrap_or((None, None));
        let run = TextRun {
            text,
            bold,
            italic,
            underline,
            strikethrough,
            font_size,
            color,
        };
        if let Some(prev) = runs.last_mut()
            && prev.same_style(&run)
        {
            prev.text.push_str(&run.text);
        } else {
            runs.push(run);
        }
    };

    let mut i = 0usize;
    while i < html.len() {
        let rest = &html[i..];
        if let Some(lt) = rest.find('<') {
            push_chunk(
                &mut current_runs,
                &rest[..lt],
                bold_depth > 0,
                italic_depth > 0,
                underline_depth > 0,
                strike_depth > 0,
                &font_stack,
            );
            let after_lt = &rest[lt + 1..];
            if let Some(gt) = after_lt.find('>') {
                let tag = after_lt[..gt].trim();
                let lower = tag.to_ascii_lowercase();
                let name = lower
                    .trim_start_matches('/')
                    .split(|c: char| c.is_whitespace() || c == '/')
                    .next()
                    .unwrap_or("");
                let closing = lower.starts_with('/');
                let self_closing = lower.ends_with('/');
                match name {
                    "br" => {
                        let tag_attrs = parse_tag_attrs(tag);
                        let br_align = match tag_attrs.get("align").map(String::as_str) {
                            Some("left") => Align::Left,
                            Some("right") => Align::Right,
                            _ => cur_align,
                        };
                        lines.push(finalize_html_line(&mut current_runs, br_align));
                        cur_align = Align::Center;
                    }
                    "b" => {
                        if closing {
                            bold_depth = bold_depth.saturating_sub(1);
                        } else if !self_closing {
                            bold_depth += 1;
                        }
                    }
                    "i" => {
                        if closing {
                            italic_depth = italic_depth.saturating_sub(1);
                        } else if !self_closing {
                            italic_depth += 1;
                        }
                    }
                    "u" => {
                        if closing {
                            underline_depth = underline_depth.saturating_sub(1);
                        } else if !self_closing {
                            underline_depth += 1;
                        }
                    }
                    "s" | "strike" => {
                        if closing {
                            strike_depth = strike_depth.saturating_sub(1);
                        } else if !self_closing {
                            strike_depth += 1;
                        }
                    }
                    "font" => {
                        if closing {
                            font_stack.pop();
                        } else if !self_closing {
                            let attrs = parse_tag_attrs(tag);
                            let fs = attrs
                                .get("point-size")
                                .and_then(|v| v.parse::<f32>().ok())
                                .filter(|v| v.is_finite() && *v > 0.0);
                            let col = attrs.get("color").and_then(|v| resolve_dot_color(v));
                            let top = font_stack.last().copied().unwrap_or((None, None));
                            font_stack.push((fs.or(top.0), col.or(top.1)));
                        }
                    }
                    _ => {}
                }
                i += lt + 1 + gt + 1;
            } else {
                push_chunk(
                    &mut current_runs,
                    &rest[lt..],
                    bold_depth > 0,
                    italic_depth > 0,
                    underline_depth > 0,
                    strike_depth > 0,
                    &font_stack,
                );
                break;
            }
        } else {
            push_chunk(
                &mut current_runs,
                rest,
                bold_depth > 0,
                italic_depth > 0,
                underline_depth > 0,
                strike_depth > 0,
                &font_stack,
            );
            break;
        }
    }

    let last_line = finalize_html_line(&mut current_runs, cur_align);
    if !last_line.is_empty() || lines.is_empty() {
        lines.push(last_line);
    }
    lines
}

fn contains_html_table(html: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    lower.contains("<table") && lower.contains("<tr")
}

fn parse_html_table(html: &str, font_family: &str, base_font_size: f32) -> Option<HtmlTableSpec> {
    let lower = html.to_ascii_lowercase();
    let table_start = lower.find("<table")?;
    let table_open_end = html[table_start..].find('>')? + table_start;
    let table_tag = &html[table_start + 1..table_open_end];
    let table_attrs = parse_tag_attrs(table_tag);

    let table_bgcolor = table_attrs
        .get("bgcolor")
        .and_then(|v| resolve_dot_color(v));
    let border_color = table_attrs.get("color").and_then(|v| resolve_dot_color(v));
    let border = table_attrs
        .get("border")
        .and_then(|v| v.parse::<f32>().ok())
        .unwrap_or(1.0)
        .max(0.0);
    let cellborder = table_attrs
        .get("cellborder")
        .and_then(|v| v.parse::<f32>().ok())
        .unwrap_or(1.0)
        .max(0.0);
    let cellpadding = table_attrs
        .get("cellpadding")
        .and_then(|v| v.parse::<f32>().ok())
        .unwrap_or(5.0)
        .clamp(1.0, 24.0);
    let cellspacing = table_attrs
        .get("cellspacing")
        .and_then(|v| v.parse::<f32>().ok())
        .unwrap_or(0.0)
        .clamp(0.0, 12.0);

    let mut cells: Vec<HtmlCell> = Vec::new();
    let mut occupied: Vec<Vec<bool>> = Vec::new();
    let mut row_idx = 0usize;
    let mut max_cols = 0usize;

    let body = &html[table_open_end + 1..];
    let mut scan = 0usize;
    while let Some(tr_rel) = body[scan..].to_ascii_lowercase().find("<tr") {
        let tr_start = scan + tr_rel;
        let Some(tr_open_end_rel) = body[tr_start..].find('>') else {
            break;
        };
        let tr_open_end = tr_start + tr_open_end_rel + 1;
        let tr_close = body[tr_open_end..]
            .to_ascii_lowercase()
            .find("</tr>")
            .map_or(body.len(), |p| tr_open_end + p);
        let row_body = &body[tr_open_end..tr_close];

        let mut col_idx = 0usize;
        let mut cell_scan = 0usize;
        while let Some(td_rel) = row_body[cell_scan..].to_ascii_lowercase().find("<td") {
            let td_start = cell_scan + td_rel;
            let Some(td_open_end_rel) = row_body[td_start..].find('>') else {
                break;
            };
            let td_tag = &row_body[td_start + 1..td_start + td_open_end_rel];
            let td_content_start = td_start + td_open_end_rel + 1;
            let td_close = row_body[td_content_start..]
                .to_ascii_lowercase()
                .find("</td>")
                .map_or(row_body.len(), |p| td_content_start + p);
            let td_inner = &row_body[td_content_start..td_close];
            let td_attrs = parse_tag_attrs(td_tag);

            let colspan = td_attrs
                .get("colspan")
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(1)
                .clamp(1, 32);
            let rowspan = td_attrs
                .get("rowspan")
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(1)
                .clamp(1, 32);

            while occupied.len() <= row_idx + rowspan {
                occupied.push(vec![false; 64]);
            }
            while occupied[row_idx].get(col_idx).copied().unwrap_or(false) {
                col_idx += 1;
                if col_idx + colspan >= occupied[row_idx].len() {
                    let new_len = col_idx + colspan + 8;
                    for r in &mut occupied {
                        r.resize(new_len, false);
                    }
                }
            }
            for r in &mut occupied[row_idx..row_idx + rowspan] {
                if r.len() < col_idx + colspan {
                    r.resize(col_idx + colspan + 8, false);
                }
                for item in &mut r[col_idx..col_idx + colspan] {
                    *item = true;
                }
            }
            max_cols = max_cols.max(col_idx + colspan);

            let align = match td_attrs
                .get("align")
                .map(|s| s.to_ascii_lowercase())
                .as_deref()
            {
                Some("left") => Align::Left,
                Some("right") => Align::Right,
                _ => Align::Center,
            };
            let mut lines = parse_inline_html_lines(td_inner);
            if td_attrs.contains_key("align") {
                for l in &mut lines {
                    l.align = align.clone();
                }
            }

            cells.push(HtmlCell {
                port: td_attrs.get("port").cloned(),
                bgcolor: td_attrs.get("bgcolor").and_then(|v| resolve_dot_color(v)),
                border_color: td_attrs.get("color").and_then(|v| resolve_dot_color(v)),
                border: td_attrs.get("border").and_then(|v| v.parse::<f32>().ok()),
                align,
                colspan,
                rowspan,
                lines,
                col_start: col_idx,
                row_start: row_idx,
                rel_x: 0.0,
                rel_y: 0.0,
                width: 0.0,
                height: 0.0,
            });
            col_idx += colspan;
            cell_scan = (td_close + 5).min(row_body.len());
        }

        if col_idx > 0 {
            row_idx += 1;
        }
        scan = (tr_close + 5).min(body.len());
    }

    if cells.is_empty() || max_cols == 0 || row_idx == 0 {
        return None;
    }

    let num_rows = row_idx;
    let mut col_w = vec![24.0_f32; max_cols];
    let mut row_h = vec![base_font_size + cellpadding * 2.0; num_rows];

    for c in &cells {
        let (tw, th) = measure_text_lines(&c.lines, font_family, base_font_size);
        let req_w = tw + cellpadding * 2.0 + 4.0;
        let req_h = th + cellpadding * 2.0;
        let span_cols = c.colspan.min(max_cols - c.col_start).max(1);
        let span_rows = c.rowspan.min(num_rows - c.row_start).max(1);
        let cur_w: f32 = col_w[c.col_start..c.col_start + span_cols].iter().sum();
        if req_w > cur_w {
            let extra = (req_w - cur_w) / span_cols as f32;
            for w in &mut col_w[c.col_start..c.col_start + span_cols] {
                *w += extra;
            }
        }
        let cur_h: f32 = row_h[c.row_start..c.row_start + span_rows].iter().sum();
        if req_h > cur_h {
            let extra = (req_h - cur_h) / span_rows as f32;
            for h in &mut row_h[c.row_start..c.row_start + span_rows] {
                *h += extra;
            }
        }
    }

    let outer_pad = if border > 0.0 {
        cellspacing.max(2.0)
    } else {
        cellspacing
    };
    let total_w = outer_pad * 2.0
        + col_w.iter().sum::<f32>()
        + cellspacing * (max_cols.saturating_sub(1)) as f32;
    let total_h = outer_pad * 2.0
        + row_h.iter().sum::<f32>()
        + cellspacing * (num_rows.saturating_sub(1)) as f32;

    let mut col_x = Vec::with_capacity(max_cols);
    let mut x = outer_pad;
    for w in &col_w {
        col_x.push(x);
        x += w + cellspacing;
    }
    let mut row_y = Vec::with_capacity(num_rows);
    let mut y = outer_pad;
    for h in &row_h {
        row_y.push(y);
        y += h + cellspacing;
    }

    for c in &mut cells {
        let span_cols = c.colspan.min(max_cols - c.col_start).max(1);
        let span_rows = c.rowspan.min(num_rows - c.row_start).max(1);
        c.rel_x = col_x[c.col_start] - total_w * 0.5;
        c.rel_y = row_y[c.row_start] - total_h * 0.5;
        c.width = col_w[c.col_start..c.col_start + span_cols]
            .iter()
            .sum::<f32>()
            + cellspacing * (span_cols.saturating_sub(1)) as f32;
        c.height = row_h[c.row_start..c.row_start + span_rows]
            .iter()
            .sum::<f32>()
            + cellspacing * (span_rows.saturating_sub(1)) as f32;
    }

    Some(HtmlTableSpec {
        cells,
        table_bgcolor,
        border_color,
        border,
        cellborder,
        cellpadding,
        total_w,
        total_h,
    })
}

fn try_take_record_port(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Option<String> {
    if chars.peek() != Some(&'<') {
        return None;
    }
    let mut probe = chars.clone();
    probe.next(); // consume '<'
    let mut port_buf = String::new();
    let mut closed = false;
    for c in probe.by_ref() {
        if c == '>' {
            closed = true;
            break;
        }
        if matches!(c, '|' | '{' | '}' | '\\') {
            return None;
        }
        port_buf.push(c);
    }
    if !closed {
        return None;
    }
    *chars = probe;
    let p = port_buf.trim().to_string();
    (!p.is_empty()).then_some(p)
}

fn parse_record_label(
    label_val: &DotVal,
    root_horizontal: bool,
    node_id: &str,
    graph_name: Option<&str>,
) -> RecordCell {
    fn parse_group(
        chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
        quoted: bool,
        horizontal: bool,
        node_id: &str,
        graph_name: Option<&str>,
    ) -> RecordCell {
        let mut children = Vec::new();
        loop {
            while chars.peek().is_some_and(|c| c.is_whitespace()) {
                chars.next();
            }
            if matches!(chars.peek(), Some('{')) {
                chars.next();
                children.push(parse_group(chars, quoted, !horizontal, node_id, graph_name));
                while chars.peek().is_some_and(|c| c.is_whitespace()) {
                    chars.next();
                }
                if matches!(chars.peek(), Some('}')) {
                    chars.next();
                }
            } else {
                let port = try_take_record_port(chars);
                let mut leaf_raw = String::new();
                while let Some(&c) = chars.peek() {
                    if quoted && c == '\\' {
                        chars.next();
                        if let Some(esc) = chars.next() {
                            match esc {
                                '|' | '{' | '}' | '<' | '>' => leaf_raw.push(esc),
                                'n' | 'l' | 'r' | 't' | '\\' | '"' | 'N' | 'G' => {
                                    leaf_raw.push('\\');
                                    leaf_raw.push(esc);
                                }
                                other => leaf_raw.push(other),
                            }
                        }
                        continue;
                    }
                    if c == '|' || c == '}' {
                        break;
                    }
                    chars.next();
                    leaf_raw.push(c);
                }
                let val = DotVal::Text {
                    raw: leaf_raw.trim().to_string(),
                    quoted,
                };
                children.push(RecordCell {
                    port,
                    lines: parse_plain_lines(&val, Some(node_id), graph_name),
                    children: Vec::new(),
                    horizontal,
                    rel_x: 0.0,
                    rel_y: 0.0,
                    width: 0.0,
                    height: 0.0,
                });
            }

            while chars.peek().is_some_and(|c| c.is_whitespace()) {
                chars.next();
            }
            match chars.peek().copied() {
                Some('|') => {
                    chars.next();
                }
                Some('}') | None => break,
                _ => break,
            }
        }

        if children.len() == 1 {
            children.pop().unwrap()
        } else {
            RecordCell {
                port: None,
                lines: Vec::new(),
                children,
                horizontal,
                rel_x: 0.0,
                rel_y: 0.0,
                width: 0.0,
                height: 0.0,
            }
        }
    }

    match label_val {
        DotVal::Text { raw, quoted } => {
            let mut chars = raw.chars().peekable();
            parse_group(&mut chars, *quoted, root_horizontal, node_id, graph_name)
        }
        DotVal::Html(_) => {
            let plain = label_val.as_plain();
            let mut chars = plain.chars().peekable();
            parse_group(&mut chars, false, root_horizontal, node_id, graph_name)
        }
    }
}

fn measure_record(
    cell: &mut RecordCell,
    font_family: &str,
    font_size: f32,
    pad_x: f32,
    pad_y: f32,
) {
    if cell.children.is_empty() {
        let (tw, th) = measure_text_lines(&cell.lines, font_family, font_size);
        cell.width = (tw + pad_x * 2.0).max(24.0);
        cell.height = (th + pad_y * 2.0).max(font_size + pad_y * 2.0);
        return;
    }
    for ch in &mut cell.children {
        measure_record(ch, font_family, font_size, pad_x, pad_y);
    }
    if cell.horizontal {
        cell.width = cell.children.iter().map(|c| c.width).sum();
        cell.height = cell
            .children
            .iter()
            .map(|c| c.height)
            .fold(0.0_f32, f32::max);
    } else {
        cell.width = cell
            .children
            .iter()
            .map(|c| c.width)
            .fold(0.0_f32, f32::max);
        cell.height = cell.children.iter().map(|c| c.height).sum();
    }
}

fn layout_record_rects(
    cell: &mut RecordCell,
    rel_x: f32,
    rel_y: f32,
    w: f32,
    h: f32,
    ports: &mut HashMap<String, RelRect>,
) {
    cell.rel_x = rel_x;
    cell.rel_y = rel_y;
    cell.width = w;
    cell.height = h;
    if cell.children.is_empty() {
        if let Some(port) = &cell.port {
            ports.insert(
                port.clone(),
                RelRect {
                    dx: rel_x,
                    dy: rel_y,
                    w,
                    h,
                },
            );
        }
        return;
    }
    let min_sum: f32 = if cell.horizontal {
        cell.children.iter().map(|c| c.width).sum()
    } else {
        cell.children.iter().map(|c| c.height).sum()
    };
    let count = cell.children.len() as f32;
    let extra = if cell.horizontal {
        (w - min_sum).max(0.0) / count
    } else {
        (h - min_sum).max(0.0) / count
    };
    let mut cursor = if cell.horizontal { rel_x } else { rel_y };
    for ch in &mut cell.children {
        if cell.horizontal {
            let cw = ch.width + extra;
            layout_record_rects(ch, cursor, rel_y, cw, h, ports);
            cursor += cw;
        } else {
            let ch_h = ch.height + extra;
            layout_record_rects(ch, rel_x, cursor, w, ch_h, ports);
            cursor += ch_h;
        }
    }
}

fn run_advance(font_family: &str, fs: f32, bold: bool, text: &str) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let adv = measure_text_advance_family(font_family, fs, text)
        .unwrap_or_else(|_| text.chars().count() as f32 * fs * 0.54);
    if bold { adv * 1.02 } else { adv }
}

fn measure_text_line_width(line: &TextLine, font_family: &str, base_size: f32) -> f32 {
    if line.is_empty() {
        return 0.0;
    }
    if line.runs.len() == 1 && !line.runs[0].underline && !line.runs[0].strikethrough {
        let r = &line.runs[0];
        let fs = r.font_size.unwrap_or(base_size);
        measure_text_width_family(font_family, fs, &r.text)
            .map(|b| b.width())
            .unwrap_or_else(|_| r.text.len() as f32 * fs * 0.56)
    } else {
        line.runs
            .iter()
            .map(|r| {
                run_advance(
                    font_family,
                    r.font_size.unwrap_or(base_size),
                    r.bold,
                    &r.text,
                )
            })
            .sum()
    }
}

fn measure_text_lines(lines: &[TextLine], font_family: &str, base_size: f32) -> (f32, f32) {
    let mut max_w = 0.0_f32;
    let mut total_h = 0.0_f32;
    for l in lines {
        let fs = l.max_font_size(base_size);
        let w = measure_text_line_width(l, font_family, base_size);
        max_w = max_w.max(w);
        total_h += fs * 1.28;
    }
    (max_w, total_h.max(base_size * 1.28))
}

fn build_node_visual(
    node: &DotNode,
    graph: &DotGraph,
    palette: &DotPalette,
    base_font_family: &str,
    rankdir: LayoutDirection,
    sketch: bool,
) -> NodeVisual {
    let mut style = parse_style_flags(attr_str(&node.attrs, "style"));
    let (mut shape, shape_rounded, shape_diagonals) = parse_shape(attr_str(&node.attrs, "shape"));
    style.rounded |= shape_rounded;
    style.diagonals |= shape_diagonals;

    let font_family = attr_plain(&node.attrs, "fontname")
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| base_font_family.to_string());
    let font_size = attr_f32(&node.attrs, "fontsize")
        .unwrap_or(BASE_FONT_SIZE)
        .clamp(7.0, 48.0);
    let peripheries = attr_f32(&node.attrs, "peripheries")
        .map(|v| (v.round() as usize).clamp(0, 3))
        .unwrap_or(if shape == ShapeKind::DoubleCircle {
            2
        } else {
            1
        });

    let explicit_stroke = attr_str(&node.attrs, "color").and_then(resolve_dot_color);
    let explicit_fill = attr_str(&node.attrs, "fillcolor").and_then(resolve_dot_color);
    let mut stroke = if shape == ShapeKind::PlainText {
        None
    } else {
        Some(explicit_stroke.unwrap_or(palette.node_stroke))
    };

    let fill = if shape == ShapeKind::Point {
        Some(
            explicit_fill
                .or(explicit_stroke)
                .unwrap_or(palette.node_stroke),
        )
    } else if shape == ShapeKind::PlainText {
        style
            .filled
            .then(|| explicit_fill.unwrap_or(palette.node_filled_default))
    } else if style.filled {
        Some(
            explicit_fill
                .or(explicit_stroke)
                .unwrap_or(palette.node_filled_default),
        )
    } else {
        Some(palette.node_fill)
    };

    if peripheries == 0 {
        stroke = None;
    }

    let eff_bg = fill
        .filter(|c| !c.is_transparent())
        .unwrap_or(palette.opaque_bg);
    let explicit_font_color = attr_str(&node.attrs, "fontcolor").and_then(resolve_dot_color);
    let font_color =
        explicit_font_color.unwrap_or_else(|| ensure_readable_text(eff_bg, palette.node_text));

    let mut stroke_width = attr_f32(&node.attrs, "penwidth")
        .unwrap_or(if style.bold { 2.2 } else { 1.15 })
        .clamp(0.4, 8.0);
    if style.bold && attr_f32(&node.attrs, "penwidth").is_none() {
        stroke_width = 2.2;
    }

    let default_label_val = DotVal::Text {
        raw: node.id.clone(),
        quoted: false,
    };
    let label_val = node.attrs.get("label").unwrap_or(&default_label_val);
    let is_html_table = label_val.is_html() && contains_html_table(label_val.as_raw());
    if is_html_table
        && matches!(
            shape,
            ShapeKind::Ellipse | ShapeKind::PlainText | ShapeKind::Box
        )
    {
        shape = ShapeKind::HtmlTable;
        if attr_str(&node.attrs, "shape")
            .is_some_and(|s| s.eq_ignore_ascii_case("none") || s.eq_ignore_ascii_case("plaintext"))
        {
            stroke = None;
        }
    }

    let (pad_x, pad_y) = parse_margin_pt(&node.attrs, 12.0, 8.0);
    let mut ports = HashMap::new();
    let (content, mut content_w, mut content_h) = if shape == ShapeKind::Point {
        (LabelContent::Plain(Vec::new()), 8.0, 8.0)
    } else if shape == ShapeKind::Record {
        let root_horiz = matches!(
            rankdir,
            LayoutDirection::TopBottom | LayoutDirection::BottomTop
        );
        let mut root = parse_record_label(label_val, root_horiz, &node.id, graph.name.as_deref());
        measure_record(&mut root, &font_family, font_size, pad_x, pad_y);
        let rw = root.width;
        let rh = root.height;
        layout_record_rects(&mut root, -rw * 0.5, -rh * 0.5, rw, rh, &mut ports);
        (LabelContent::Record(root), rw, rh)
    } else if shape == ShapeKind::HtmlTable
        && let Some(mut tbl) = parse_html_table(label_val.as_raw(), &font_family, font_size)
    {
        for c in &tbl.cells {
            if let Some(p) = &c.port {
                ports.insert(
                    p.clone(),
                    RelRect {
                        dx: c.rel_x,
                        dy: c.rel_y,
                        w: c.width,
                        h: c.height,
                    },
                );
            }
        }
        // Recenter coordinates only if table grows for explicit `width`/`height` later;
        // default HTML table keeps exact measured dimensions.
        let tw = tbl.total_w;
        let th = tbl.total_h;
        tbl.total_w = tw;
        tbl.total_h = th;
        (LabelContent::HtmlTable(tbl), tw, th)
    } else {
        let lines = parse_plain_lines(label_val, Some(&node.id), graph.name.as_deref());
        let (tw, th) = measure_text_lines(&lines, &font_family, font_size);
        let (w, h) = match shape {
            ShapeKind::PlainText => (tw + 8.0, th + 6.0),
            ShapeKind::Ellipse => (
                (tw * 1.32 + pad_x * 2.0).max(52.0),
                (th * 1.38 + pad_y * 2.0).max(34.0),
            ),
            ShapeKind::Circle | ShapeKind::DoubleCircle => {
                let d = (tw.hypot(th) + pad_x.max(pad_y) * 1.5).max(38.0);
                (d, d)
            }
            ShapeKind::Diamond if style.diagonals => (
                (tw * 1.15 + th * 1.25 + pad_x * 2.0).max(68.0),
                (th * 2.1 + pad_y * 2.0).max(52.0),
            ),
            ShapeKind::Diamond => (
                (tw + th * 1.25 + pad_x * 2.0).max(60.0),
                (th * 1.9 + pad_y * 2.0).max(46.0),
            ),
            ShapeKind::Box if style.diagonals => (
                (tw + pad_x * 2.0 + 10.0).max(48.0),
                (th + pad_y * 2.0 + 10.0).max(48.0),
            ),
            ShapeKind::Hexagon | ShapeKind::Octagon => {
                ((tw + 32.0 + pad_x).max(64.0), (th + pad_y * 2.2).max(36.0))
            }
            ShapeKind::Parallelogram | ShapeKind::Trapezium | ShapeKind::InvTrapezium => {
                ((tw + 30.0 + pad_x).max(64.0), (th + pad_y * 2.0).max(36.0))
            }
            ShapeKind::House | ShapeKind::InvHouse => (
                (tw * 1.15 + pad_x * 2.0).max(58.0),
                (th + pad_y * 2.0 + 16.0).max(44.0),
            ),
            ShapeKind::Tab => (
                (tw + pad_x * 2.0).max(54.0),
                (th + pad_y * 2.0 + 10.0).max(40.0),
            ),
            ShapeKind::Folder => (
                (tw + pad_x * 2.0).max(54.0),
                (th + pad_y * 2.0 + 10.0).max(38.0),
            ),
            ShapeKind::Triangle | ShapeKind::InvTriangle => (
                (tw * 1.7 + pad_x * 2.0).max(58.0),
                (th * 1.9 + pad_y * 2.0).max(46.0),
            ),
            ShapeKind::Cylinder => (
                (tw + pad_x * 2.0).max(52.0),
                (th + pad_y * 2.0 + 16.0).max(44.0),
            ),
            ShapeKind::Component => (
                (tw + pad_x * 2.0 + 14.0).max(60.0),
                (th + pad_y * 2.0).max(36.0),
            ),
            _ => ((tw + pad_x * 2.0).max(44.0), (th + pad_y * 2.0).max(30.0)),
        };
        (LabelContent::Plain(lines), w, h)
    };

    if shape != ShapeKind::Point {
        if let Some(w_in) = attr_f32(&node.attrs, "width")
            && w_in > 0.0
        {
            let target_w = w_in * POINTS_PER_INCH;
            let fixed = attr_bool(&node.attrs, "fixedsize").unwrap_or(false);
            content_w = if fixed {
                target_w
            } else {
                content_w.max(target_w)
            };
        }
        if let Some(h_in) = attr_f32(&node.attrs, "height")
            && h_in > 0.0
        {
            let target_h = h_in * POINTS_PER_INCH;
            let fixed = attr_bool(&node.attrs, "fixedsize").unwrap_or(false);
            content_h = if fixed {
                target_h
            } else {
                content_h.max(target_h)
            };
        }
        if matches!(shape, ShapeKind::Circle | ShapeKind::DoubleCircle)
            || attr_str(&node.attrs, "shape").is_some_and(|s| {
                s.eq_ignore_ascii_case("square") || s.eq_ignore_ascii_case("msquare")
            })
        {
            let d = content_w.max(content_h);
            content_w = d;
            content_h = d;
        }
    }

    let mut content = content;
    if let LabelContent::Record(ref mut root) = content {
        layout_record_rects(
            root,
            -content_w * 0.5,
            -content_h * 0.5,
            content_w,
            content_h,
            &mut ports,
        );
    }

    let link_url = attr_plain(&node.attrs, "url")
        .or_else(|| attr_plain(&node.attrs, "href"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let link_target = attr_plain(&node.attrs, "target").filter(|s| !s.trim().is_empty());
    let tooltip = attr_plain(&node.attrs, "tooltip").filter(|s| !s.trim().is_empty());

    NodeVisual {
        cx: 0.0,
        cy: 0.0,
        width: content_w,
        height: content_h,
        shape,
        style,
        fill,
        stroke,
        stroke_width,
        peripheries,
        font_family,
        font_size,
        font_color,
        pad_x,
        content,
        ports,
        link_url,
        link_target,
        tooltip,
        sketch,
    }
}

fn edge_label_lines(attrs: &AttrMap, key: &str, graph_name: Option<&str>) -> Vec<TextLine> {
    attrs
        .get(key)
        .map(|v| parse_plain_lines(v, None, graph_name))
        .unwrap_or_default()
}

fn render_direction(graph: &DotGraph) -> LayoutDirection {
    attr_plain(&graph.graph_attrs, "rankdir")
        .as_deref()
        .and_then(LayoutDirection::from_token)
        .unwrap_or(LayoutDirection::TopBottom)
}

fn uses_layered_layout(graph: &DotGraph) -> bool {
    let layout = attr_plain(&graph.graph_attrs, "layout")
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    if layout == "dot" {
        return true;
    }
    if matches!(
        layout.as_str(),
        "neato" | "fdp" | "sfdp" | "force" | "circo" | "circular"
    ) {
        return false;
    }
    graph.is_directed
}

pub(crate) fn render(
    chart: &DotChart,
    graph: &DotGraph,
    theme: &Theme,
) -> Result<(String, f32, f32)> {
    let dot_bg = if !chart.has_custom_background() {
        attr_str(&graph.graph_attrs, "bgcolor").and_then(resolve_dot_color)
    } else {
        None
    };
    let palette = DotPalette::from_theme(
        theme,
        chart
            .has_custom_background()
            .then_some(chart.base.background_color)
            .or(dot_bg),
    );
    let mut font_family = chart.resolved_font_family(theme);
    if !chart.has_custom_font_family()
        && let Some(gn_font) = attr_plain(&graph.graph_attrs, "fontname")
        && !gn_font.trim().is_empty()
    {
        font_family = gn_font;
    }

    let rankdir = render_direction(graph);
    let sketch_active = chart
        .base
        .sketch
        .as_ref()
        .is_some_and(|s| s.roughness > 0.0);
    let mut visuals: Vec<NodeVisual> = graph
        .nodes
        .iter()
        .map(|n| build_node_visual(n, graph, &palette, &font_family, rankdir, sketch_active))
        .collect();

    let mut node_cluster: Vec<Option<usize>> = vec![None; graph.nodes.len()];
    for (cid, cluster) in graph.clusters.iter().enumerate() {
        for &ni in &cluster.node_indices {
            if ni < node_cluster.len() {
                node_cluster[ni] = Some(cid);
            }
        }
    }

    let node_sep_extra = attr_f32(&graph.graph_attrs, "nodesep")
        .map(|inches| (inches * POINTS_PER_INCH - DEFAULT_NODE_SEP).max(-20.0))
        .unwrap_or(0.0);
    let rank_sep_extra = attr_f32(&graph.graph_attrs, "ranksep")
        .map(|inches| (inches * POINTS_PER_INCH - DEFAULT_RANK_SEP).max(-28.0))
        .unwrap_or(0.0);

    let splines_attr = attr_plain(&graph.graph_attrs, "splines")
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_else(|| "spline".to_string());
    let hide_edges = splines_attr == "none";
    let is_layered = uses_layered_layout(graph);
    let layout_attr = attr_plain(&graph.graph_attrs, "layout")
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let is_circular = !is_layered && matches!(layout_attr.as_str(), "circo" | "circular");

    let (mut diagram_w, mut diagram_h, cluster_boxes, routed_by_edge_idx, node_steps) =
        if graph.nodes.is_empty() {
            (
                160.0_f32,
                96.0_f32,
                vec![SubgraphBox::default(); graph.clusters.len()],
                Vec::new(),
                Vec::new(),
            )
        } else if is_layered {
            apply_layout_sugiyama(
                graph,
                &mut visuals,
                &node_cluster,
                rankdir,
                rank_sep_extra,
                node_sep_extra,
                &splines_attr,
                &font_family,
            )
        } else {
            let (w, h, cb, routed) = apply_layout_force(
                graph,
                &mut visuals,
                &node_cluster,
                node_sep_extra,
                &font_family,
            );
            let steps = compute_undirected_bfs_steps(graph.nodes.len(), &graph.edges);
            (w, h, cb, routed, steps)
        };

    let anim: Option<&AnimationConfig> = chart.base.animation.as_ref();
    let tooltip_show = chart.base.tooltip.show;

    let mut cluster_steps = vec![usize::MAX; graph.clusters.len()];
    if anim.is_some() {
        for cid in (0..graph.clusters.len()).rev() {
            let mut min_step = cluster_steps[cid];
            for &ni in &graph.clusters[cid].node_indices {
                if let Some(&s) = node_steps.get(ni) {
                    min_step = min_step.min(s);
                }
            }
            cluster_steps[cid] = min_step;
            if let Some(pid) = graph.clusters[cid].parent
                && pid < cluster_steps.len()
            {
                cluster_steps[pid] = cluster_steps[pid].min(min_step);
            }
        }
        for s in &mut cluster_steps {
            if *s == usize::MAX {
                *s = 0;
            }
        }
    }

    let prepared_edges = if !hide_edges && !graph.nodes.is_empty() {
        prepare_edges(
            graph,
            &visuals,
            &cluster_boxes,
            &routed_by_edge_idx,
            &splines_attr,
            rankdir,
            is_layered,
            is_circular,
            &palette,
            &font_family,
            tooltip_show,
        )
    } else {
        Vec::new()
    };

    let (extra_left, extra_top) = if !prepared_edges.is_empty() {
        let (emin_x, emin_y, emax_x, emax_y) = prepared_edges_bounds(&prepared_edges);
        if emin_x.is_finite() {
            let ex_l = (CANVAS_PAD - emin_x).max(0.0);
            let ex_t = (CANVAS_PAD - emin_y).max(0.0);
            diagram_w = (diagram_w + ex_l).max(emax_x + ex_l + CANVAS_PAD);
            diagram_h = (diagram_h + ex_t).max(emax_y + ex_t + CANVAS_PAD);
            (ex_l, ex_t)
        } else {
            (0.0, 0.0)
        }
    } else {
        (0.0, 0.0)
    };

    let json_title = if chart.base.title.text.is_empty() {
        None
    } else {
        Some(chart.base.title.text.clone())
    };
    let graph_label_lines = graph
        .graph_attrs
        .get("label")
        .map(|v| parse_plain_lines(v, None, graph.name.as_deref()))
        .unwrap_or_default();
    let graph_label_loc = attr_plain(&graph.graph_attrs, "labelloc")
        .unwrap_or_else(|| "b".to_string())
        .trim()
        .to_ascii_lowercase();
    let graph_label_fs = attr_f32(&graph.graph_attrs, "fontsize")
        .unwrap_or(BASE_FONT_SIZE + 2.0)
        .clamp(9.0, 36.0);
    let graph_label_h = if !graph_label_lines.is_empty() {
        let (_, th) = measure_text_lines(&graph_label_lines, &font_family, graph_label_fs);
        th + 14.0
    } else {
        0.0
    };

    let header_h = compute_diagram_header_height(&chart.base, json_title.as_deref(), theme);
    let top_graph_label_h = if graph_label_loc == "t" {
        graph_label_h
    } else {
        0.0
    };
    let bot_graph_label_h = if graph_label_loc != "t" {
        graph_label_h
    } else {
        0.0
    };

    let mut min_header_w = if graph_label_lines.is_empty() {
        0.0
    } else {
        graph_label_w(&graph_label_lines, &font_family, graph_label_fs) + 24.0
    };
    if let Some(t) = json_title.as_deref()
        && !t.is_empty()
    {
        let size = if chart.base.title.font.size > 0.0 {
            chart.base.title.font.size
        } else {
            theme.title.font.size
        };
        let m = chart.base.title.margin.unwrap_or_default();
        let tw = measure_text_width_family(&font_family, size, t)
            .map(|b| b.width())
            .unwrap_or_default();
        min_header_w = min_header_w.max(tw + m.left + m.right + 16.0);
    }
    if !chart.base.sub_title.text.is_empty() {
        let size = if chart.base.sub_title.font.size > 0.0 {
            chart.base.sub_title.font.size
        } else {
            theme.sub_title.font.size
        };
        let m = chart.base.sub_title.margin.unwrap_or_default();
        let tw = measure_text_width_family(&font_family, size, &chart.base.sub_title.text)
            .map(|b| b.width())
            .unwrap_or_default();
        min_header_w = min_header_w.max(tw + m.left + m.right + 16.0);
    }

    let inner_w = diagram_w.max(min_header_w);
    let content_w = (inner_w + chart.base.margin.left + chart.base.margin.right).max(120.0);
    let content_h = (header_h
        + top_graph_label_h
        + diagram_h
        + bot_graph_label_h
        + chart.base.margin.top
        + chart.base.margin.bottom)
        .max(80.0);

    let offset_x = chart.base.margin.left + (inner_w - diagram_w) * 0.5 + extra_left;
    let offset_y = chart.base.margin.top + header_h + top_graph_label_h + extra_top;
    let base_offset_y = chart.base.margin.top + header_h + top_graph_label_h;

    for v in &mut visuals {
        v.cx += offset_x;
        v.cy += offset_y;
    }

    let (mut canvas, out_w, out_h) =
        create_scaled_diagram_canvas(&chart.base, content_w, content_h);
    if let Some(a) = anim {
        canvas = canvas.with_style(&a.diagram_fade_css());
    }
    let canvas_bg = if chart.has_custom_background() {
        chart.base.background_color
    } else if let Some(bg) = dot_bg {
        bg
    } else {
        theme.background_color
    };
    if !canvas_bg.is_transparent() || crate::charts::adaptive::in_dual_pass_mode() {
        canvas.rect(Rect {
            fill: Some(Fill::Solid(canvas_bg)),
            left: 0.0,
            top: 0.0,
            width: content_w,
            height: content_h,
            ..Default::default()
        });
    }

    if header_h > 0.0 {
        draw_diagram_header(
            &mut canvas,
            &chart.base,
            &font_family,
            json_title.as_deref(),
            theme,
            content_w,
        );
    }

    if !graph_label_lines.is_empty() {
        let gl_color = attr_str(&graph.graph_attrs, "fontcolor")
            .and_then(resolve_dot_color)
            .unwrap_or(palette.edge_text);
        let y_base = if graph_label_loc == "t" {
            chart.base.margin.top + header_h + 6.0
        } else {
            base_offset_y + diagram_h + 4.0
        };
        draw_lines_centered(
            &mut canvas,
            &graph_label_lines,
            content_w * 0.5,
            y_base,
            graph_label_w(&graph_label_lines, &font_family, graph_label_fs),
            &font_family,
            graph_label_fs,
            gl_color,
        );
    }

    // 1. Draw clusters back-to-front (outer parents before inner children)
    draw_clusters(
        &mut canvas,
        &graph.clusters,
        &cluster_boxes,
        &cluster_steps,
        offset_x,
        offset_y,
        &palette,
        &font_family,
        chart.allow_links,
        tooltip_show,
        anim,
    );

    // 2. Draw edges behind nodes
    if !hide_edges {
        draw_prepared_edges(
            &mut canvas,
            &prepared_edges,
            &node_steps,
            offset_x,
            offset_y,
            &palette,
            chart.allow_links,
            anim,
        );
    }

    // 3. Draw nodes on top
    for (ni, v) in visuals.iter().enumerate() {
        if v.style.invis {
            continue;
        }
        let step = node_steps.get(ni).copied().unwrap_or(0);
        draw_node(
            &mut canvas,
            &graph.nodes[ni].id,
            v,
            &palette,
            chart.allow_links,
            tooltip_show,
            anim,
            step,
        );
    }

    // 4. Draw interior record / HTML table port stubs over cell borders
    if !hide_edges {
        draw_prepared_edge_stubs(
            &mut canvas,
            &prepared_edges,
            &node_steps,
            offset_x,
            offset_y,
            chart.allow_links,
            anim,
        );
    }

    Ok((canvas.svg()?, out_w, out_h))
}

fn compute_undirected_bfs_steps(node_count: usize, edges: &[DotEdge]) -> Vec<usize> {
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); node_count];
    for e in edges {
        if e.from < node_count && e.to < node_count && e.from != e.to {
            adj[e.from].push(e.to);
            adj[e.to].push(e.from);
        }
    }
    let mut steps = vec![usize::MAX; node_count];
    let mut queue = VecDeque::new();
    for start in 0..node_count {
        if steps[start] != usize::MAX {
            continue;
        }
        steps[start] = 0;
        queue.push_back(start);
        while let Some(u) = queue.pop_front() {
            let next_step = steps[u] + 1;
            for &v in &adj[u] {
                if steps[v] == usize::MAX {
                    steps[v] = next_step;
                    queue.push_back(v);
                }
            }
        }
    }
    steps
}

fn text_lines_plain(lines: &[TextLine]) -> String {
    lines
        .iter()
        .map(|line| {
            line.runs
                .iter()
                .map(|r| r.text.as_str())
                .collect::<String>()
        })
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn record_cell_plain(cell: &RecordCell, out: &mut Vec<String>) {
    let txt = text_lines_plain(&cell.lines);
    if !txt.is_empty() {
        out.push(txt);
    }
    for child in &cell.children {
        record_cell_plain(child, out);
    }
}

fn node_fallback_label(node_id: &str, content: &LabelContent) -> String {
    let txt = match content {
        LabelContent::Plain(lines) => text_lines_plain(lines),
        LabelContent::Record(root) => {
            let mut parts = Vec::new();
            record_cell_plain(root, &mut parts);
            parts.join(" | ")
        }
        LabelContent::HtmlTable(tbl) => tbl
            .cells
            .iter()
            .map(|c| text_lines_plain(&c.lines))
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" | "),
    };
    if txt.is_empty() {
        node_id.to_string()
    } else {
        txt
    }
}

fn graph_label_w(lines: &[TextLine], font_family: &str, fs: f32) -> f32 {
    measure_text_lines(lines, font_family, fs).0
}

struct DagRankInfo {
    in_deg: Vec<usize>,
    fwd_rank: Vec<usize>,
    tight_rank: Vec<usize>,
    dag_pairs: Vec<(usize, usize)>,
}

fn compute_dag_ranks(n: usize, edges: &[LayeredEdgeInput]) -> DagRankInfo {
    let mut out_adj: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
    let mut in_deg_raw = vec![0usize; n];
    for (idx, e) in edges.iter().enumerate() {
        if e.from != e.to && e.from < n && e.to < n {
            out_adj[e.from].push((e.to, idx));
            in_deg_raw[e.to] += 1;
        }
    }

    let mut state = vec![0u8; n];
    let mut reversed = vec![false; edges.len()];
    fn dfs(u: usize, out_adj: &[Vec<(usize, usize)>], state: &mut [u8], reversed: &mut [bool]) {
        state[u] = 1;
        for &(v, ei) in &out_adj[u] {
            if state[v] == 1 {
                reversed[ei] = true;
            } else if state[v] == 0 {
                dfs(v, out_adj, state, reversed);
            }
        }
        state[u] = 2;
    }
    for u in 0..n {
        if in_deg_raw[u] == 0 && state[u] == 0 {
            dfs(u, &out_adj, &mut state, &mut reversed);
        }
    }
    for u in 0..n {
        if state[u] == 0 {
            dfs(u, &out_adj, &mut state, &mut reversed);
        }
    }

    let mut out_edges: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
    let mut in_edges: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
    let mut in_deg = vec![0usize; n];
    let mut dag_pairs = Vec::new();
    for (ei, e) in edges.iter().enumerate() {
        if e.from == e.to || e.from >= n || e.to >= n {
            continue;
        }
        let (src, dst) = if reversed[ei] {
            (e.to, e.from)
        } else {
            (e.from, e.to)
        };
        let len = e.min_len.max(1);
        out_edges[src].push((dst, len));
        in_edges[dst].push((src, len));
        in_deg[dst] += 1;
        dag_pairs.push((src, dst));
    }

    let mut q = std::collections::VecDeque::new();
    let mut rem_in = in_deg.clone();
    for (u, &deg) in rem_in.iter().enumerate() {
        if deg == 0 {
            q.push_back(u);
        }
    }
    let mut topo = Vec::with_capacity(n);
    while let Some(u) = q.pop_front() {
        topo.push(u);
        for &(v, _) in &out_edges[u] {
            rem_in[v] -= 1;
            if rem_in[v] == 0 {
                q.push_back(v);
            }
        }
    }

    let mut fwd_rank = vec![0usize; n];
    for &u in &topo {
        for &(v, len) in &out_edges[u] {
            fwd_rank[v] = fwd_rank[v].max(fwd_rank[u] + len);
        }
    }

    let mut tight_rank = fwd_rank.clone();
    for &u in topo.iter().rev() {
        if out_edges[u].is_empty() {
            continue;
        }
        let max_allowed = out_edges[u]
            .iter()
            .map(|&(v, len)| tight_rank[v].saturating_sub(len))
            .min()
            .unwrap_or(tight_rank[u]);
        let min_allowed = in_edges[u]
            .iter()
            .map(|&(p, len)| tight_rank[p] + len)
            .max()
            .unwrap_or(0);
        if max_allowed >= min_allowed && max_allowed > tight_rank[u] {
            tight_rank[u] = max_allowed;
        }
    }

    DagRankInfo {
        in_deg,
        fwd_rank,
        tight_rank,
        dag_pairs,
    }
}

type SugiyamaLayoutResult = (
    f32,
    f32,
    Vec<SubgraphBox>,
    Vec<Option<Vec<Point>>>,
    Vec<usize>,
);

#[allow(clippy::too_many_arguments)]
fn apply_layout_sugiyama(
    graph: &DotGraph,
    visuals: &mut [NodeVisual],
    node_cluster: &[Option<usize>],
    rankdir: LayoutDirection,
    rank_sep_extra: f32,
    node_sep_extra: f32,
    splines_attr: &str,
    font_family: &str,
) -> SugiyamaLayoutResult {
    let routing = match splines_attr {
        "ortho" => EdgeRouting::Orthogonal,
        "polyline" | "line" | "false" | "none" => EdgeRouting::Polyline,
        _ => EdgeRouting::Spline,
    };

    let subgraphs: Vec<LayeredSubgraphInput> = graph
        .clusters
        .iter()
        .map(|c| {
            let label_lines = c
                .attrs
                .get("label")
                .map(|v| parse_plain_lines(v, None, graph.name.as_deref()))
                .unwrap_or_default();
            let fs = attr_f32(&c.attrs, "fontsize").unwrap_or(CLUSTER_FONT_SIZE);
            let (tw, th) = if label_lines.is_empty() {
                (0.0, 0.0)
            } else {
                let (w, h) = measure_text_lines(&label_lines, font_family, fs);
                (w + 18.0, h + 10.0)
            };
            LayeredSubgraphInput {
                parent: c.parent,
                title_width: tw,
                title_height: th,
                concurrent_region: false,
                direction: None,
            }
        })
        .collect();

    let nodes: Vec<LayeredNodeInput> = visuals
        .iter()
        .enumerate()
        .map(|(i, v)| LayeredNodeInput {
            width: v.width,
            height: v.height,
            subgraph: node_cluster[i],
            attach_to: None,
            center_port: matches!(
                v.shape,
                ShapeKind::Ellipse
                    | ShapeKind::Circle
                    | ShapeKind::DoubleCircle
                    | ShapeKind::Diamond
                    | ShapeKind::Point
                    | ShapeKind::Triangle
                    | ShapeKind::InvTriangle
                    | ShapeKind::House
                    | ShapeKind::InvHouse
            ),
            diamond_ports: v.shape == ShapeKind::Diamond,
        })
        .collect();

    let mut same_rank_groups: Vec<Vec<usize>> = Vec::new();
    let mut source_nodes = Vec::new();
    let mut min_nodes = Vec::new();
    let mut max_nodes = Vec::new();
    let mut sink_nodes = Vec::new();
    for rg in &graph.rank_groups {
        match rg.kind {
            RankKind::Same => {
                if rg.node_indices.len() >= 2 {
                    same_rank_groups.push(rg.node_indices.clone());
                }
            }
            RankKind::Source => {
                for &idx in &rg.node_indices {
                    if !source_nodes.contains(&idx) {
                        source_nodes.push(idx);
                    }
                }
            }
            RankKind::Min => {
                for &idx in &rg.node_indices {
                    if !min_nodes.contains(&idx) {
                        min_nodes.push(idx);
                    }
                }
            }
            RankKind::Max => {
                for &idx in &rg.node_indices {
                    if !max_nodes.contains(&idx) {
                        max_nodes.push(idx);
                    }
                }
            }
            RankKind::Sink => {
                for &idx in &rg.node_indices {
                    if !sink_nodes.contains(&idx) {
                        sink_nodes.push(idx);
                    }
                }
            }
        }
    }
    let min_set: HashSet<usize> = source_nodes.iter().chain(&min_nodes).copied().collect();
    max_nodes.retain(|idx| !min_set.contains(idx));
    sink_nodes.retain(|idx| !min_set.contains(idx));
    let max_set: HashSet<usize> = max_nodes.iter().chain(&sink_nodes).copied().collect();

    let mut layered_edges = Vec::new();
    let mut edge_to_layered: Vec<Option<usize>> = vec![None; graph.edges.len()];
    let mut flipped_for_rank = vec![false; graph.edges.len()];

    for (ei, e) in graph.edges.iter().enumerate() {
        if !attr_bool(&e.attrs, "constraint").unwrap_or(true) {
            continue;
        }
        let fs = attr_f32(&e.attrs, "fontsize").unwrap_or(EDGE_FONT_SIZE);
        let label_lines = edge_label_lines(&e.attrs, "label", graph.name.as_deref());
        let (has_label, label_size) = if label_lines.is_empty() {
            (false, None)
        } else {
            let (lw, lh) = measure_text_lines(&label_lines, font_family, fs);
            (true, Some((lw + 12.0, lh + 6.0)))
        };
        let min_len = attr_f32(&e.attrs, "minlen")
            .map(|v| (v.round() as usize).clamp(1, 8))
            .unwrap_or(1);

        let opposes_min = e.from != e.to && min_set.contains(&e.to) && !min_set.contains(&e.from);
        let opposes_max = e.from != e.to && max_set.contains(&e.from) && !max_set.contains(&e.to);
        let (from, to, flipped) = if opposes_min || opposes_max {
            (e.to, e.from, true)
        } else {
            (e.from, e.to, false)
        };
        flipped_for_rank[ei] = flipped;

        let idx = layered_edges.len();
        layered_edges.push(LayeredEdgeInput {
            from,
            to,
            has_label,
            label_size,
            min_len,
            hidden: false,
        });
        edge_to_layered[ei] = Some(idx);
    }

    let n = graph.nodes.len();
    let push_hidden_edge = |edges: &mut Vec<LayeredEdgeInput>, from: usize, to: usize| {
        if from != to {
            edges.push(LayeredEdgeInput {
                from,
                to,
                has_label: false,
                label_size: None,
                min_len: 1,
                hidden: true,
            });
        }
    };

    if n > 0 && (!min_set.is_empty() || !max_set.is_empty()) {
        let DagRankInfo {
            in_deg,
            mut fwd_rank,
            tight_rank,
            dag_pairs,
        } = compute_dag_ranks(n, &layered_edges);
        let mut added_source_constraint = false;

        let mut rank0_group: Vec<usize> = Vec::new();
        for &u in source_nodes.iter().chain(&min_nodes) {
            if !rank0_group.contains(&u) {
                rank0_group.push(u);
            }
        }

        if !source_nodes.is_empty() {
            let source_set: HashSet<usize> = source_nodes.iter().copied().collect();
            let src_anchor = source_nodes
                .iter()
                .copied()
                .find(|&s| {
                    !dag_pairs
                        .iter()
                        .any(|&(u, v)| v == s && source_set.contains(&u))
                })
                .unwrap_or(source_nodes[0]);
            for v in 0..n {
                if !min_set.contains(&v) && in_deg[v] == 0 && tight_rank[v] == 0 {
                    push_hidden_edge(&mut layered_edges, src_anchor, v);
                    added_source_constraint = true;
                }
            }
            if rank0_group.len() >= 2 {
                same_rank_groups.push(rank0_group);
            }
        } else if !min_nodes.is_empty() {
            let anchor = (0..n)
                .find(|&r| !min_set.contains(&r) && !max_set.contains(&r) && tight_rank[r] == 0);
            if let Some(r0) = anchor {
                let mut grp = min_nodes.clone();
                grp.push(r0);
                same_rank_groups.push(grp);
            } else if min_nodes.len() >= 2 {
                same_rank_groups.push(min_nodes.clone());
            }
        }

        if added_source_constraint {
            fwd_rank = compute_dag_ranks(n, &layered_edges).fwd_rank;
        }

        let mut bottom_group: Vec<usize> = Vec::new();
        for &u in sink_nodes.iter().chain(&max_nodes) {
            if !bottom_group.contains(&u) {
                bottom_group.push(u);
            }
        }

        if !sink_nodes.is_empty() {
            let max_non_sink = (0..n)
                .filter(|u| !max_set.contains(u))
                .map(|u| fwd_rank[u])
                .max();
            if let Some(max_ns) = max_non_sink
                && let Some(deep_node) =
                    (0..n).find(|&u| !max_set.contains(&u) && fwd_rank[u] == max_ns)
            {
                let sink_set: HashSet<usize> = sink_nodes.iter().copied().collect();
                let mut attached = false;
                for &s in &sink_nodes {
                    let has_sink_pred = dag_pairs
                        .iter()
                        .any(|&(u, v)| v == s && sink_set.contains(&u));
                    if !has_sink_pred && fwd_rank[s] <= max_ns {
                        push_hidden_edge(&mut layered_edges, deep_node, s);
                        attached = true;
                    }
                }
                if !attached && fwd_rank[sink_nodes[0]] <= max_ns {
                    push_hidden_edge(&mut layered_edges, deep_node, sink_nodes[0]);
                }
            }
            if bottom_group.len() >= 2 {
                same_rank_groups.push(bottom_group);
            }
        } else if !max_nodes.is_empty() {
            let max_overall = fwd_rank.iter().copied().max().unwrap_or(0);
            if let Some(deep_node) =
                (0..n).find(|&u| !max_set.contains(&u) && fwd_rank[u] == max_overall)
            {
                if max_overall == 0 && min_set.contains(&deep_node) {
                    for &m in &max_nodes {
                        push_hidden_edge(&mut layered_edges, deep_node, m);
                    }
                    if max_nodes.len() >= 2 {
                        same_rank_groups.push(max_nodes);
                    }
                } else {
                    let mut grp = max_nodes;
                    grp.push(deep_node);
                    same_rank_groups.push(grp);
                }
            } else if max_nodes.len() >= 2 {
                same_rank_groups.push(max_nodes);
            }
        }
    }

    let layered_graph = LayeredGraph {
        direction: rankdir,
        routing,
        rank_sep_extra,
        node_sep_extra,
        nodes,
        edges: layered_edges,
        subgraphs,
        same_rank_groups,
    };

    let layout = sugiyama::layout(&layered_graph);
    for (i, pos) in layout.nodes.iter().enumerate() {
        visuals[i].cx = pos.cx;
        visuals[i].cy = pos.cy;
    }

    let mut routed_by_edge_idx = vec![None; graph.edges.len()];
    for (ei, mapped) in edge_to_layered.into_iter().enumerate() {
        if let Some(li) = mapped {
            let mut wps = layout.edges[li].waypoints.clone();
            if flipped_for_rank[ei] {
                wps.reverse();
            }
            routed_by_edge_idx[ei] = Some(wps);
        }
    }

    (
        layout.width,
        layout.height,
        layout.subgraphs,
        routed_by_edge_idx,
        layout.ranks,
    )
}

fn apply_layout_force(
    graph: &DotGraph,
    visuals: &mut [NodeVisual],
    node_cluster: &[Option<usize>],
    node_sep_extra: f32,
    font_family: &str,
) -> (f32, f32, Vec<SubgraphBox>, Vec<Option<Vec<Point>>>) {
    let layout_attr = attr_plain(&graph.graph_attrs, "layout")
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let circular = matches!(layout_attr.as_str(), "circo" | "circular");
    let sizes: Vec<(f32, f32)> = visuals.iter().map(|v| (v.width, v.height)).collect();
    let mut edge_pairs: Vec<(usize, usize)> = graph.edges.iter().map(|e| (e.from, e.to)).collect();
    // Keep clustered nodes close together under force layout.
    if !circular {
        for c in &graph.clusters {
            for win in c.node_indices.windows(2) {
                edge_pairs.push((win[0], win[1]));
            }
        }
    }
    let mut node_sep = (DEFAULT_NODE_SEP + node_sep_extra).max(16.0);
    if circular && !graph.clusters.is_empty() {
        node_sep = node_sep.max(76.0);
    }
    let fl = force::layout_boxes(&sizes, &edge_pairs, node_sep, circular, 220);
    for (i, pos) in fl.nodes.iter().enumerate() {
        visuals[i].cx = pos.cx;
        visuals[i].cy = pos.cy;
    }

    // Build cluster boxes bottom-up around enclosed nodes + child clusters.
    let mut cluster_boxes = vec![SubgraphBox::default(); graph.clusters.len()];
    for cid in (0..graph.clusters.len()).rev() {
        let c = &graph.clusters[cid];
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;

        for &ni in &c.node_indices {
            let v = &visuals[ni];
            min_x = min_x.min(v.cx - v.width * 0.5);
            min_y = min_y.min(v.cy - v.height * 0.5);
            max_x = max_x.max(v.cx + v.width * 0.5);
            max_y = max_y.max(v.cy + v.height * 0.5);
        }
        for (child_id, child) in graph.clusters.iter().enumerate() {
            if child.parent == Some(cid) && cluster_boxes[child_id].visible {
                let b = cluster_boxes[child_id];
                min_x = min_x.min(b.x);
                min_y = min_y.min(b.y);
                max_x = max_x.max(b.x + b.width);
                max_y = max_y.max(b.y + b.height);
            }
        }
        if min_x.is_finite() {
            let pad = 16.0;
            let label_lines = c
                .attrs
                .get("label")
                .map(|v| parse_plain_lines(v, None, graph.name.as_deref()))
                .unwrap_or_default();
            let (tw, top_pad) = if label_lines.is_empty() {
                (0.0, pad)
            } else {
                let cluster_font = attr_plain(&c.attrs, "fontname")
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| font_family.to_string());
                let fs = attr_f32(&c.attrs, "fontsize")
                    .unwrap_or(CLUSTER_FONT_SIZE)
                    .clamp(7.0, 32.0);
                let (tw, th) = measure_text_lines(&label_lines, &cluster_font, fs);
                (tw, th + 18.0)
            };
            let raw_w = (max_x - min_x) + pad * 2.0;
            let min_title_w = if label_lines.is_empty() {
                0.0
            } else {
                tw + pad * 2.0
            };
            let width = raw_w.max(min_title_w);
            let x = min_x - pad - (width - raw_w) * 0.5;
            cluster_boxes[cid] = SubgraphBox {
                x,
                y: min_y - top_pad,
                width,
                height: (max_y - min_y) + pad + top_pad,
                visible: true,
            };
        }
    }

    // Separate top-level overlapping clusters by shifting member subtrees cleanly.
    let top_clusters: Vec<usize> = (0..graph.clusters.len())
        .filter(|&cid| graph.clusters[cid].parent.is_none() && cluster_boxes[cid].visible)
        .collect();
    if top_clusters.len() >= 2 {
        let cluster_gap = 22.0_f32;
        let collect_tree = |root_cid: usize| -> (Vec<usize>, Vec<usize>) {
            let mut cids = vec![root_cid];
            let mut idx = 0;
            while idx < cids.len() {
                let cur = cids[idx];
                idx += 1;
                for (child_id, child) in graph.clusters.iter().enumerate() {
                    if child.parent == Some(cur) && !cids.contains(&child_id) {
                        cids.push(child_id);
                    }
                }
            }
            let mut nodes = Vec::new();
            for &cid in &cids {
                for &ni in &graph.clusters[cid].node_indices {
                    if !nodes.contains(&ni) {
                        nodes.push(ni);
                    }
                }
            }
            (cids, nodes)
        };
        let trees: Vec<(Vec<usize>, Vec<usize>)> =
            top_clusters.iter().map(|&cid| collect_tree(cid)).collect();
        for _ in 0..16 {
            let mut moved = false;
            for i in 0..top_clusters.len() {
                for j in (i + 1)..top_clusters.len() {
                    let a = cluster_boxes[top_clusters[i]];
                    let b = cluster_boxes[top_clusters[j]];
                    let ox = (a.x + a.width + cluster_gap).min(b.x + b.width + cluster_gap)
                        - a.x.max(b.x);
                    let oy = (a.y + a.height + cluster_gap).min(b.y + b.height + cluster_gap)
                        - a.y.max(b.y);
                    if ox > 0.5 && oy > 0.5 {
                        let acx = a.x + a.width * 0.5;
                        let acy = a.y + a.height * 0.5;
                        let bcx = b.x + b.width * 0.5;
                        let bcy = b.y + b.height * 0.5;
                        let (dx, dy) = if ox <= oy {
                            let s = if bcx >= acx { 0.5 } else { -0.5 };
                            (ox * s, 0.0)
                        } else {
                            let s = if bcy >= acy { 0.5 } else { -0.5 };
                            (0.0, oy * s)
                        };
                        for &cid in &trees[i].0 {
                            if cluster_boxes[cid].visible {
                                cluster_boxes[cid].x -= dx;
                                cluster_boxes[cid].y -= dy;
                            }
                        }
                        for &ni in &trees[i].1 {
                            visuals[ni].cx -= dx;
                            visuals[ni].cy -= dy;
                        }
                        for &cid in &trees[j].0 {
                            if cluster_boxes[cid].visible {
                                cluster_boxes[cid].x += dx;
                                cluster_boxes[cid].y += dy;
                            }
                        }
                        for &ni in &trees[j].1 {
                            visuals[ni].cx += dx;
                            visuals[ni].cy += dy;
                        }
                        moved = true;
                    }
                }
            }
            if !moved {
                break;
            }
        }
    }

    // Keep unclustered free nodes outside widened cluster boxes in force/circular layout.
    if !top_clusters.is_empty() {
        let in_cluster_tree = |ni: usize, target: usize| -> bool {
            let mut cur = node_cluster[ni];
            let mut guard = 0usize;
            while let Some(cid) = cur {
                if cid == target {
                    return true;
                }
                cur = graph.clusters.get(cid).and_then(|c| c.parent);
                guard += 1;
                if guard > graph.clusters.len() {
                    break;
                }
            }
            false
        };
        let clearance = if circular { 32.0_f32 } else { 28.0_f32 };
        for (ni, v) in visuals.iter_mut().enumerate() {
            if v.style.invis || node_cluster[ni].is_some() {
                continue;
            }
            for &cid in &top_clusters {
                if in_cluster_tree(ni, cid) {
                    continue;
                }
                let b = cluster_boxes[cid];
                let hw = v.width * 0.5;
                let hh = v.height * 0.5;
                let ox =
                    (v.cx + hw + clearance).min(b.x + b.width) - (v.cx - hw - clearance).max(b.x);
                let oy =
                    (v.cy + hh + clearance).min(b.y + b.height) - (v.cy - hh - clearance).max(b.y);
                if ox > 0.0 && oy > 0.0 {
                    let bcx = b.x + b.width * 0.5;
                    let bcy = b.y + b.height * 0.5;
                    if ox <= oy {
                        v.cx = if v.cx < bcx {
                            b.x - clearance - hw
                        } else {
                            b.x + b.width + clearance + hw
                        };
                    } else {
                        v.cy = if v.cy < bcy {
                            b.y - clearance - hh
                        } else {
                            b.y + b.height + clearance + hh
                        };
                    }
                }
            }
        }
    }

    // Re-normalize bounds around all visible nodes & clusters.
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for v in visuals.iter() {
        if !v.style.invis {
            min_x = min_x.min(v.cx - v.width * 0.5 - CANVAS_PAD);
            min_y = min_y.min(v.cy - v.height * 0.5 - CANVAS_PAD);
            max_x = max_x.max(v.cx + v.width * 0.5 + CANVAS_PAD);
            max_y = max_y.max(v.cy + v.height * 0.5 + CANVAS_PAD);
        }
    }
    for b in &cluster_boxes {
        if b.visible {
            min_x = min_x.min(b.x - CANVAS_PAD);
            min_y = min_y.min(b.y - CANVAS_PAD);
            max_x = max_x.max(b.x + b.width + CANVAS_PAD);
            max_y = max_y.max(b.y + b.height + CANVAS_PAD);
        }
    }
    if !min_x.is_finite() {
        min_x = 0.0;
        min_y = 0.0;
        max_x = fl.width;
        max_y = fl.height;
    }
    let shift_x = -min_x;
    let shift_y = -min_y;
    if shift_x.abs() > 0.01 || shift_y.abs() > 0.01 {
        for v in visuals {
            v.cx += shift_x;
            v.cy += shift_y;
        }
        for b in &mut cluster_boxes {
            if b.visible {
                b.x += shift_x;
                b.y += shift_y;
            }
        }
    }

    let routed = vec![None; graph.edges.len()];
    (max_x - min_x, max_y - min_y, cluster_boxes, routed)
}

struct ClusterLabelLayout {
    lines: Vec<TextLine>,
    font_family: String,
    font_size: f32,
    tw: f32,
    th: f32,
    label_x: f32,
    label_y: f32,
}

fn cluster_label_layout(
    cluster: &DotCluster,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    base_font_family: &str,
) -> Option<ClusterLabelLayout> {
    let label_val = cluster.attrs.get("label")?;
    let lines = parse_plain_lines(label_val, None, None);
    if lines.is_empty() {
        return None;
    }
    let font_family = attr_plain(&cluster.attrs, "fontname")
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| base_font_family.to_string());
    let font_size = attr_f32(&cluster.attrs, "fontsize")
        .unwrap_or(CLUSTER_FONT_SIZE)
        .clamp(7.0, 32.0);
    let (tw, th) = measure_text_lines(&lines, &font_family, font_size);
    let just = attr_plain(&cluster.attrs, "labeljust")
        .unwrap_or_else(|| "c".to_string())
        .trim()
        .to_ascii_lowercase();
    let loc = attr_plain(&cluster.attrs, "labelloc")
        .unwrap_or_else(|| "t".to_string())
        .trim()
        .to_ascii_lowercase();
    let label_x = match just.as_str() {
        "l" => x + 12.0 + tw * 0.5,
        "r" => (x + w - 12.0 - tw * 0.5).max(x + 12.0 + tw * 0.5),
        _ => x + w * 0.5,
    };
    let label_y = if loc == "b" {
        (y + h - th - 6.0).max(y + 6.0)
    } else {
        y + 6.0
    };
    Some(ClusterLabelLayout {
        lines,
        font_family,
        font_size,
        tw,
        th,
        label_x,
        label_y,
    })
}

#[allow(clippy::too_many_arguments)]
fn draw_clusters(
    canvas: &mut Canvas,
    clusters: &[DotCluster],
    boxes: &[SubgraphBox],
    cluster_steps: &[usize],
    offset_x: f32,
    offset_y: f32,
    palette: &DotPalette,
    base_font_family: &str,
    allow_links: bool,
    tooltip_show: bool,
    anim: Option<&AnimationConfig>,
) {
    for (cid, cluster) in clusters.iter().enumerate() {
        let Some(b) = boxes.get(cid).copied() else {
            continue;
        };
        if !b.visible {
            continue;
        }
        let style = parse_style_flags(attr_str(&cluster.attrs, "style"));
        if style.invis {
            continue;
        }

        let x = b.x + offset_x;
        let y = b.y + offset_y;
        let w = b.width;
        let h = b.height;

        let stroke = attr_str(&cluster.attrs, "color")
            .and_then(resolve_dot_color)
            .unwrap_or(palette.cluster_stroke);
        let fill = if style.filled {
            attr_str(&cluster.attrs, "fillcolor")
                .or_else(|| attr_str(&cluster.attrs, "color"))
                .and_then(resolve_dot_color)
                .unwrap_or(palette.cluster_fill)
        } else {
            attr_str(&cluster.attrs, "bgcolor")
                .and_then(resolve_dot_color)
                .unwrap_or(palette.cluster_fill)
        };
        let stroke_w = attr_f32(&cluster.attrs, "penwidth")
            .unwrap_or(if style.bold { 2.0 } else { 1.1 })
            .clamp(0.4, 6.0);
        let dash = dash_array_for_style(&style);

        let link_url = attr_plain(&cluster.attrs, "url")
            .or_else(|| attr_plain(&cluster.attrs, "href"))
            .map(|s| s.trim().to_string())
            .filter(|s| allow_links && is_safe_link_url(s));
        let explicit_tooltip =
            attr_plain(&cluster.attrs, "tooltip").filter(|s| !s.trim().is_empty());
        let eff_tooltip = explicit_tooltip.or_else(|| {
            if !tooltip_show {
                return None;
            }
            let lbl = cluster
                .attrs
                .get("label")
                .map(|v| parse_plain_lines(v, None, None))
                .map(|lines| text_lines_plain(&lines))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| cluster.id.clone());
            (!lbl.is_empty()).then_some(lbl)
        });
        let step = cluster_steps.get(cid).copied().unwrap_or(0);
        let wrap_group = anim.is_some() || (link_url.is_none() && eff_tooltip.is_some());
        if wrap_group {
            canvas.push_group_open(
                anim.map(|_| "diag-anim".to_string()),
                anim.map(|a| a.delay_style(step)),
                if link_url.is_none() {
                    eff_tooltip.clone()
                } else {
                    None
                },
            );
        }
        if let Some(url) = &link_url {
            let target = attr_plain(&cluster.attrs, "target").filter(|s| !s.trim().is_empty());
            canvas.push_link_open(url.clone(), target, eff_tooltip);
        }

        if style.rounded {
            draw_rounded_box_path(
                canvas,
                x,
                y,
                w,
                h,
                8.0,
                Some(fill),
                Some(stroke),
                stroke_w,
                dash,
            );
        } else {
            canvas.rect(Rect {
                fill: Some(Fill::Solid(fill)),
                color: Some(stroke),
                stroke_width: Some(stroke_w),
                stroke_dash_array: dash.map(str::to_string),
                left: x,
                top: y,
                width: w,
                height: h,
                ..Default::default()
            });
        }

        if let Some(layout) = cluster_label_layout(cluster, x, y, w, h, base_font_family) {
            let eff_bg = if fill.is_transparent() {
                palette.opaque_bg
            } else {
                fill
            };
            let fg = attr_str(&cluster.attrs, "fontcolor")
                .and_then(resolve_dot_color)
                .unwrap_or_else(|| ensure_readable_text(eff_bg, palette.cluster_text));
            draw_lines_centered(
                canvas,
                &layout.lines,
                layout.label_x,
                layout.label_y,
                layout.tw,
                &layout.font_family,
                layout.font_size,
                fg,
            );
        }

        if link_url.is_some() {
            canvas.push_link_close();
        }
        if wrap_group {
            canvas.push_group_close();
        }
    }
}

fn dash_array_for_style(style: &StyleFlags) -> Option<&'static str> {
    if style.dashed {
        Some("6,4")
    } else if style.dotted {
        Some("2,3")
    } else {
        None
    }
}

#[derive(Clone, Debug)]
struct PreparedPill {
    lines: Vec<TextLine>,
    cx: f32,
    cy: f32,
    tw: f32,
    th: f32,
    rw: f32,
    rh: f32,
    font_family: String,
    font_size: f32,
    fg: Color,
}

#[derive(Clone, Debug)]
struct PreparedEdge {
    from: usize,
    to: usize,
    pts: Vec<Point>,
    curved: bool,
    stroke: Color,
    stroke_width: f32,
    dash: Option<&'static str>,
    draw_head: bool,
    draw_tail: bool,
    arrowhead: String,
    arrowtail: String,
    arrow_scale: f32,
    main_pill: Option<PreparedPill>,
    head_pill: Option<PreparedPill>,
    tail_pill: Option<PreparedPill>,
    interior_stubs: Vec<Vec<Point>>,
    link_url: Option<String>,
    link_target: Option<String>,
    tooltip: Option<String>,
}

type EndpointPairKey<'a> = (
    (usize, Option<&'a str>, Option<&'a str>),
    (usize, Option<&'a str>, Option<&'a str>),
);

fn endpoint_pair_key<'a>(e: &'a DotEdge) -> EndpointPairKey<'a> {
    let a = (e.from, e.from_port.as_deref(), e.from_compass.as_deref());
    let b = (e.to, e.to_port.as_deref(), e.to_compass.as_deref());
    if a <= b { (a, b) } else { (b, a) }
}

fn endpoint_anchor(v: &NodeVisual, port: Option<&str>) -> Point {
    let (cx, cy, _, _) = port_bounds(v, port);
    Point { x: cx, y: cy }
}

fn eval_quad_bezier(p0: Point, ctrl: Point, p1: Point, t: f32) -> Point {
    let mt = 1.0 - t;
    Point {
        x: mt * mt * p0.x + 2.0 * mt * t * ctrl.x + t * t * p1.x,
        y: mt * mt * p0.y + 2.0 * mt * t * ctrl.y + t * t * p1.y,
    }
}

fn quad_1d_extrema(a: f32, b: f32, c: f32) -> (f32, f32) {
    let mut lo = a.min(c);
    let mut hi = a.max(c);
    let denom = a - 2.0 * b + c;
    if denom.abs() > 1e-6 {
        let t = (a - b) / denom;
        if t > 0.0 && t < 1.0 {
            let mt = 1.0 - t;
            let v = mt * mt * a + 2.0 * mt * t * b + t * t * c;
            lo = lo.min(v);
            hi = hi.max(v);
        }
    }
    (lo, hi)
}

fn route_avoiding_obstacles(
    edge_from: usize,
    edge_to: usize,
    p0: Point,
    p1: Point,
    visuals: &[NodeVisual],
) -> Vec<Point> {
    let dx = p1.x - p0.x;
    let dy = p1.y - p0.y;
    let len_sq = dx * dx + dy * dy;
    if len_sq <= 1.0 {
        return vec![p0, p1];
    }
    let len = len_sq.sqrt();
    let nx = -dy / len;
    let ny = dx / len;

    let mut has_hit = false;
    let mut need_pos = 0.0_f32;
    let mut need_neg = 0.0_f32;
    for (vi, v) in visuals.iter().enumerate() {
        if vi == edge_from || vi == edge_to || v.style.invis {
            continue;
        }
        let t = (((v.cx - p0.x) * dx + (v.cy - p0.y) * dy) / len_sq).clamp(0.0, 1.0);
        let px = p0.x + dx * t;
        let py = p0.y + dy * t;
        let hw = v.width * 0.5 + 10.0;
        let hh = v.height * 0.5 + 10.0;
        if (px - v.cx).abs() < hw && (py - v.cy).abs() < hh {
            has_hit = true;
            let signed_dist = (v.cx - p0.x) * nx + (v.cy - p0.y) * ny;
            let perp_half = (v.width * 0.5) * nx.abs() + (v.height * 0.5) * ny.abs();
            let scale = (4.0 * t * (1.0 - t)).max(0.35);
            let req_pos = (signed_dist + perp_half + 24.0) / scale;
            let req_neg = (signed_dist - (perp_half + 24.0)) / scale;
            if req_pos > need_pos {
                need_pos = req_pos;
            }
            if req_neg < need_neg {
                need_neg = req_neg;
            }
        }
    }
    if !has_hit {
        return vec![p0, p1];
    }

    let mid = Point {
        x: (p0.x + p1.x) * 0.5,
        y: (p0.y + p1.y) * 0.5,
    };
    let count_curve_hits = |ctrl: Point| -> usize {
        let samples = [0.15_f32, 0.28, 0.4, 0.5, 0.6, 0.72, 0.85];
        visuals
            .iter()
            .enumerate()
            .filter(|&(vi, v)| vi != edge_from && vi != edge_to && !v.style.invis)
            .filter(|&(_, v)| {
                let hw = v.width * 0.5 + 8.0;
                let hh = v.height * 0.5 + 8.0;
                samples.iter().any(|&t| {
                    let pt = eval_quad_bezier(p0, ctrl, p1, t);
                    (pt.x - v.cx).abs() < hw && (pt.y - v.cy).abs() < hh
                })
            })
            .count()
    };

    let ctrl_pos = Point {
        x: mid.x + nx * need_pos * 2.0,
        y: mid.y + ny * need_pos * 2.0,
    };
    let ctrl_neg = Point {
        x: mid.x + nx * need_neg * 2.0,
        y: mid.y + ny * need_neg * 2.0,
    };
    let hits_pos = count_curve_hits(ctrl_pos);
    let hits_neg = count_curve_hits(ctrl_neg);

    let chosen_ctrl = if hits_pos != hits_neg {
        if hits_pos < hits_neg {
            ctrl_pos
        } else {
            ctrl_neg
        }
    } else if (need_pos.abs() - need_neg.abs()).abs() > 1.0 {
        if need_pos.abs() < need_neg.abs() {
            ctrl_pos
        } else {
            ctrl_neg
        }
    } else {
        ctrl_neg
    };
    vec![p0, chosen_ctrl, p1]
}

fn measure_pill(
    lines: Vec<TextLine>,
    cx: f32,
    cy: f32,
    font_family: &str,
    font_size: f32,
    fg: Color,
) -> PreparedPill {
    let (tw, th) = measure_text_lines(&lines, font_family, font_size);
    let rw = tw + 10.0;
    let rh = th + 4.0;
    PreparedPill {
        lines,
        cx,
        cy,
        tw,
        th,
        rw,
        rh,
        font_family: font_family.to_string(),
        font_size,
        fg,
    }
}

fn pill_overlap_area_pad(a: &PreparedPill, b: (f32, f32, f32, f32), pad: f32) -> f32 {
    let ax0 = a.cx - a.rw * 0.5 - pad;
    let ax1 = a.cx + a.rw * 0.5 + pad;
    let ay0 = a.cy - a.rh * 0.5 - pad;
    let ay1 = a.cy + a.rh * 0.5 + pad;
    let ox = (ax1.min(b.2) - ax0.max(b.0)).max(0.0);
    let oy = (ay1.min(b.3) - ay0.max(b.1)).max(0.0);
    ox * oy
}

fn pill_overlap_area(a: &PreparedPill, b: (f32, f32, f32, f32)) -> f32 {
    pill_overlap_area_pad(a, b, 3.0)
}

fn push_pill_rect(placed: &mut Vec<(f32, f32, f32, f32)>, pill: &PreparedPill) {
    placed.push((
        pill.cx - pill.rw * 0.5,
        pill.cy - pill.rh * 0.5,
        pill.cx + pill.rw * 0.5,
        pill.cy + pill.rh * 0.5,
    ));
}

#[allow(clippy::too_many_arguments)]
fn select_clear_pill(
    lines: Vec<TextLine>,
    pts: &[Point],
    curved: bool,
    font_family: &str,
    fs: f32,
    fg: Color,
    candidates: impl IntoIterator<Item = f32>,
    placed_pills: &[(f32, f32, f32, f32)],
    node_obstacles: &[(f32, f32, f32, f32)],
    cluster_header_obstacles: &[(f32, f32, f32, f32)],
    cluster_border_obstacles: &[(f32, f32, f32, f32)],
) -> Option<PreparedPill> {
    let mut best_pill = None;
    let mut best_overlap = f32::INFINITY;
    for t in candidates {
        let (pt, _) = path_point_and_normal_at(pts, curved, t);
        let cand = measure_pill(lines.clone(), pt.x, pt.y, font_family, fs, fg);
        let raw_hard: f32 = placed_pills
            .iter()
            .chain(node_obstacles.iter())
            .chain(cluster_header_obstacles.iter())
            .map(|&other| pill_overlap_area_pad(&cand, other, 0.0))
            .sum();
        let pad_hard: f32 = placed_pills
            .iter()
            .chain(node_obstacles.iter())
            .chain(cluster_header_obstacles.iter())
            .map(|&other| pill_overlap_area(&cand, other))
            .sum();
        let raw_border: f32 = cluster_border_obstacles
            .iter()
            .map(|&border| pill_overlap_area_pad(&cand, border, 0.0))
            .sum();
        let pad_border: f32 = cluster_border_obstacles
            .iter()
            .map(|&border| pill_overlap_area(&cand, border))
            .sum();
        let score = raw_hard * 100.0 + pad_hard * 4.0 + raw_border * 20.0 + pad_border;
        if score < 0.5 {
            return Some(cand);
        }
        if score < best_overlap {
            best_overlap = score;
            best_pill = Some(cand);
        }
    }
    best_pill
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PortSide {
    North,
    South,
    East,
    West,
}

impl PortSide {
    fn outward_dir(self) -> Point {
        match self {
            PortSide::North => Point { x: 0.0, y: -1.0 },
            PortSide::South => Point { x: 0.0, y: 1.0 },
            PortSide::East => Point { x: 1.0, y: 0.0 },
            PortSide::West => Point { x: -1.0, y: 0.0 },
        }
    }
}

fn compass_outward_dir(compass: Option<&str>) -> Option<Point> {
    match compass? {
        "n" => Some(PortSide::North.outward_dir()),
        "s" => Some(PortSide::South.outward_dir()),
        "e" => Some(PortSide::East.outward_dir()),
        "w" => Some(PortSide::West.outward_dir()),
        _ => None,
    }
}

fn collect_node_cells(v: &NodeVisual) -> Vec<(f32, f32, f32, f32)> {
    let mut out = Vec::new();
    match &v.content {
        LabelContent::Record(root) => {
            fn walk(v: &NodeVisual, cell: &RecordCell, out: &mut Vec<(f32, f32, f32, f32)>) {
                if cell.children.is_empty() {
                    let x0 = v.cx + cell.rel_x;
                    let y0 = v.cy + cell.rel_y;
                    out.push((x0, y0, x0 + cell.width, y0 + cell.height));
                } else {
                    for ch in &cell.children {
                        walk(v, ch, out);
                    }
                }
            }
            walk(v, root, &mut out);
        }
        LabelContent::HtmlTable(tbl) => {
            for c in &tbl.cells {
                let x0 = v.cx + c.rel_x;
                let y0 = v.cy + c.rel_y;
                out.push((x0, y0, x0 + c.width, y0 + c.height));
            }
        }
        LabelContent::Plain(_) => {}
    }
    out
}

fn dedup_sorted_coords(mut vals: Vec<f32>) -> Vec<f32> {
    vals.sort_by(|a, b| a.total_cmp(b));
    let mut out: Vec<f32> = Vec::with_capacity(vals.len());
    for v in vals {
        if out.last().is_none_or(|&prev| (v - prev).abs() > 0.4) {
            out.push(v);
        }
    }
    out
}

fn simplify_orth_stub(pts: Vec<Point>) -> Vec<Point> {
    if pts.len() <= 2 {
        return pts;
    }
    let mut out: Vec<Point> = Vec::with_capacity(pts.len());
    for p in pts {
        while out.len() >= 2 {
            let a = out[out.len() - 2];
            let b = out[out.len() - 1];
            let collinear_x = (a.x - b.x).abs() < 0.2 && (b.x - p.x).abs() < 0.2;
            let collinear_y = (a.y - b.y).abs() < 0.2 && (b.y - p.y).abs() < 0.2;
            let dup = (b.x - p.x).hypot(b.y - p.y) < 0.2;
            if collinear_x || collinear_y || dup {
                out.pop();
            } else {
                break;
            }
        }
        out.push(p);
    }
    out
}

fn resolve_interior_port(
    v: &NodeVisual,
    port: Option<&str>,
    compass: Option<&str>,
    clipped_pt: Point,
    adj_pt: Point,
    other_target: Point,
) -> Option<(Vec<Point>, Point, Point)> {
    let p_name = port?;
    let rel = v.ports.get(p_name)?;
    let cells = collect_node_cells(v);
    if cells.is_empty() {
        return None;
    }

    let min_cx0 = cells.iter().map(|c| c.0).fold(f32::INFINITY, f32::min);
    let min_cy0 = cells.iter().map(|c| c.1).fold(f32::INFINITY, f32::min);
    let max_cx1 = cells.iter().map(|c| c.2).fold(f32::NEG_INFINITY, f32::max);
    let max_cy1 = cells.iter().map(|c| c.3).fold(f32::NEG_INFINITY, f32::max);

    let vx0 = v.cx - v.width * 0.5;
    let vx1 = v.cx + v.width * 0.5;
    let vy0 = v.cy - v.height * 0.5;
    let vy1 = v.cy + v.height * 0.5;

    let px0 = v.cx + rel.dx;
    let py0 = v.cy + rel.dy;
    let px1 = px0 + rel.w;
    let py1 = py0 + rel.h;

    let side = match compass {
        Some("e") => (px1 < max_cx1 - 2.0).then_some(PortSide::East)?,
        Some("w") => (px0 > min_cx0 + 2.0).then_some(PortSide::West)?,
        Some("n") => (py0 > min_cy0 + 2.0).then_some(PortSide::North)?,
        Some("s") => (py1 < max_cy1 - 2.0).then_some(PortSide::South)?,
        Some("ne") => {
            if px1 < max_cx1 - 2.0 {
                PortSide::East
            } else if py0 > min_cy0 + 2.0 {
                PortSide::North
            } else {
                return None;
            }
        }
        Some("se") => {
            if px1 < max_cx1 - 2.0 {
                PortSide::East
            } else if py1 < max_cy1 - 2.0 {
                PortSide::South
            } else {
                return None;
            }
        }
        Some("nw") => {
            if px0 > min_cx0 + 2.0 {
                PortSide::West
            } else if py0 > min_cy0 + 2.0 {
                PortSide::North
            } else {
                return None;
            }
        }
        Some("sw") => {
            if px0 > min_cx0 + 2.0 {
                PortSide::West
            } else if py1 < max_cy1 - 2.0 {
                PortSide::South
            } else {
                return None;
            }
        }
        Some("c" | "_") => return None,
        _ => {
            if (clipped_pt.x - px1).abs() < 0.75 && px1 < max_cx1 - 2.0 && adj_pt.x > vx1 {
                PortSide::East
            } else if (clipped_pt.x - px0).abs() < 0.75 && px0 > min_cx0 + 2.0 && adj_pt.x < vx0 {
                PortSide::West
            } else if (clipped_pt.y - py0).abs() < 0.75 && py0 > min_cy0 + 2.0 && adj_pt.y < vy0 {
                PortSide::North
            } else if (clipped_pt.y - py1).abs() < 0.75 && py1 < max_cy1 - 2.0 && adj_pt.y > vy1 {
                PortSide::South
            } else {
                return None;
            }
        }
    };

    let mut raw_xs = vec![vx0, vx1, clipped_pt.x.clamp(vx0, vx1)];
    let mut raw_ys = vec![vy0, vy1, clipped_pt.y.clamp(vy0, vy1)];
    for &(cx0, cy0, cx1, cy1) in &cells {
        raw_xs.push(cx0.clamp(vx0, vx1));
        raw_xs.push(cx1.clamp(vx0, vx1));
        raw_ys.push(cy0.clamp(vy0, vy1));
        raw_ys.push(cy1.clamp(vy0, vy1));
    }
    let mut xs = dedup_sorted_coords(raw_xs);
    let mut ys = dedup_sorted_coords(raw_ys);
    if let Some(first) = xs.first_mut() {
        *first = vx0;
    }
    if let Some(last) = xs.last_mut() {
        *last = vx1;
    }
    if let Some(first) = ys.first_mut() {
        *first = vy0;
    }
    if let Some(last) = ys.last_mut() {
        *last = vy1;
    }
    let nx = xs.len();
    let ny = ys.len();
    if nx < 2 || ny < 2 {
        return None;
    }

    let nearest_idx = |coords: &[f32], target: f32| -> usize {
        coords
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| (*a - target).abs().total_cmp(&(*b - target).abs()))
            .map_or(0, |(i, _)| i)
    };
    let sx = nearest_idx(&xs, clipped_pt.x);
    let sy = nearest_idx(&ys, clipped_pt.y);

    let seg_clear = |x_a: f32, y_a: f32, x_b: f32, y_b: f32| -> bool {
        let mx = (x_a + x_b) * 0.5;
        let my = (y_a + y_b) * 0.5;
        !cells.iter().any(|&(cx0, cy0, cx1, cy1)| {
            mx > cx0 + 1.5 && mx < cx1 - 1.5 && my > cy0 + 1.5 && my < cy1 - 1.5
        })
    };

    let is_goal = |ix: usize, iy: usize| -> bool {
        match side {
            PortSide::East => ix + 1 == nx,
            PortSide::West => ix == 0,
            PortSide::North => iy == 0,
            PortSide::South => iy + 1 == ny,
        }
    };

    let total = nx * ny;
    let mut dist = vec![f32::INFINITY; total];
    let mut prev = vec![usize::MAX; total];
    let mut used = vec![false; total];
    let start = sy * nx + sx;
    dist[start] = 0.0;

    let mut best_goal: Option<(usize, f32)> = None;
    for _ in 0..total {
        let mut u = usize::MAX;
        let mut best_d = f32::INFINITY;
        for (idx, &d) in dist.iter().enumerate() {
            if !used[idx] && d < best_d {
                best_d = d;
                u = idx;
            }
        }
        if u == usize::MAX {
            break;
        }
        used[u] = true;
        let ix = u % nx;
        let iy = u / nx;
        if is_goal(ix, iy) {
            let tie = match side {
                PortSide::East | PortSide::West => (ys[iy] - other_target.y).abs(),
                PortSide::North | PortSide::South => (xs[ix] - other_target.x).abs(),
            };
            let score = best_d + tie * 0.15;
            if best_goal.is_none_or(|(_, gs)| score < gs) {
                best_goal = Some((u, score));
            }
        }
        let neighbors = [
            (ix > 0).then(|| (ix - 1, iy)),
            (ix + 1 < nx).then(|| (ix + 1, iy)),
            (iy > 0).then(|| (ix, iy - 1)),
            (iy + 1 < ny).then(|| (ix, iy + 1)),
        ];
        for cand in neighbors.into_iter().flatten() {
            let (jx, jy) = cand;
            let v_idx = jy * nx + jx;
            if used[v_idx] || !seg_clear(xs[ix], ys[iy], xs[jx], ys[jy]) {
                continue;
            }
            let step_len = (xs[jx] - xs[ix]).abs() + (ys[jy] - ys[iy]).abs();
            let nd = best_d + step_len;
            if nd < dist[v_idx] {
                dist[v_idx] = nd;
                prev[v_idx] = u;
            }
        }
    }

    let (goal_idx, _) = best_goal?;
    let mut path_rev = Vec::new();
    let mut cur = goal_idx;
    while cur != usize::MAX {
        let ix = cur % nx;
        let iy = cur / nx;
        path_rev.push(Point {
            x: xs[ix],
            y: ys[iy],
        });
        if cur == start {
            break;
        }
        cur = prev[cur];
    }
    path_rev.reverse();
    if let Some(first) = path_rev.first_mut() {
        *first = clipped_pt;
    }
    let perim_pt = *path_rev.last()?;
    let simplified = simplify_orth_stub(path_rev);
    Some((simplified, perim_pt, side.outward_dir()))
}

fn build_top_self_loop(src_v: &NodeVisual, edge: &DotEdge, rx: f32, ry_out: f32) -> Vec<Point> {
    let c1 = Point {
        x: src_v.cx - rx,
        y: src_v.cy - ry_out,
    };
    let c2 = Point {
        x: src_v.cx + rx,
        y: src_v.cy - ry_out,
    };
    let p0 = clip_endpoint(
        src_v,
        edge.from_port.as_deref(),
        edge.from_compass.as_deref(),
        c1,
    );
    let p3 = clip_endpoint(
        src_v,
        edge.to_port.as_deref(),
        edge.to_compass.as_deref(),
        c2,
    );
    vec![p0, c1, c2, p3]
}

#[allow(clippy::too_many_arguments)]
fn prepare_edges(
    graph: &DotGraph,
    visuals: &[NodeVisual],
    cluster_boxes: &[SubgraphBox],
    routed_by_edge_idx: &[Option<Vec<Point>>],
    splines_attr: &str,
    rankdir: LayoutDirection,
    is_layered: bool,
    is_circular: bool,
    palette: &DotPalette,
    base_font_family: &str,
    tooltip_show: bool,
) -> Vec<PreparedEdge> {
    let is_ortho = splines_attr == "ortho";
    let force_straight = matches!(splines_attr, "false" | "line");
    let no_curve = is_ortho || force_straight || splines_attr == "polyline";

    let mut pair_totals: HashMap<EndpointPairKey<'_>, usize> = HashMap::new();
    let mut loop_totals: HashMap<usize, usize> = HashMap::new();
    let mut pair_midpoints: HashMap<EndpointPairKey<'_>, Vec<Point>> = HashMap::new();

    for (ei, e) in graph.edges.iter().enumerate() {
        let style = parse_style_flags(attr_str(&e.attrs, "style"));
        if style.invis {
            continue;
        }
        let src_v = &visuals[e.from];
        let dst_v = &visuals[e.to];
        if src_v.style.invis && dst_v.style.invis {
            continue;
        }
        if e.from == e.to {
            *loop_totals.entry(e.from).or_default() += 1;
        } else {
            let key = endpoint_pair_key(e);
            *pair_totals.entry(key).or_default() += 1;
            if let Some(wps) = routed_by_edge_idx.get(ei).and_then(Option::as_ref)
                && wps.len() >= 2
            {
                let (mid, _) = path_point_and_normal_at(wps, true, 0.5);
                pair_midpoints.entry(key).or_default().push(mid);
            }
        }
    }

    let mut pair_routes_close: HashMap<EndpointPairKey<'_>, bool> = HashMap::new();
    for (key, mids) in &pair_midpoints {
        let mut close = false;
        'outer: for i in 0..mids.len() {
            for j in (i + 1)..mids.len() {
                if (mids[i].x - mids[j].x).hypot(mids[i].y - mids[j].y) < 18.0 {
                    close = true;
                    break 'outer;
                }
            }
        }
        pair_routes_close.insert(*key, close);
    }

    let (circ_cx, circ_cy, circ_r) = if is_circular && visuals.len() >= 3 {
        let visible: Vec<&NodeVisual> = visuals.iter().filter(|v| !v.style.invis).collect();
        let cnt = visible.len().max(1) as f32;
        let cx = visible.iter().map(|v| v.cx).sum::<f32>() / cnt;
        let cy = visible.iter().map(|v| v.cy).sum::<f32>() / cnt;
        let r = visible
            .iter()
            .map(|v| (v.cx - cx).hypot(v.cy - cy))
            .sum::<f32>()
            / cnt;
        (cx, cy, r)
    } else {
        (0.0, 0.0, 0.0)
    };

    let mut edge_chord_slot: HashMap<usize, usize> = HashMap::new();
    if is_circular && circ_r > 1.0 {
        let center_thresh = (circ_r * 0.38).max(28.0);
        let mut center_edges = Vec::new();
        for (ei, e) in graph.edges.iter().enumerate() {
            let style = parse_style_flags(attr_str(&e.attrs, "style"));
            if style.invis || e.from == e.to {
                continue;
            }
            let key = endpoint_pair_key(e);
            if pair_totals.get(&key).copied().unwrap_or(1) != 1 {
                continue;
            }
            let p0 = endpoint_anchor(&visuals[e.from], e.from_port.as_deref());
            let p1 = endpoint_anchor(&visuals[e.to], e.to_port.as_deref());
            let dx = p1.x - p0.x;
            let dy = p1.y - p0.y;
            let len_sq = dx * dx + dy * dy;
            if len_sq > 1.0 {
                let t = (((circ_cx - p0.x) * dx + (circ_cy - p0.y) * dy) / len_sq).clamp(0.0, 1.0);
                let px = p0.x + dx * t;
                let py = p0.y + dy * t;
                if (px - circ_cx).hypot(py - circ_cy) <= center_thresh {
                    center_edges.push(ei);
                }
            }
        }
        if center_edges.len() >= 2 {
            for (slot, ei) in center_edges.into_iter().enumerate() {
                edge_chord_slot.insert(ei, slot);
            }
        }
    }
    let center_chord_total = edge_chord_slot.len();

    let mut pair_seen: HashMap<EndpointPairKey<'_>, usize> = HashMap::new();
    let mut loop_seen: HashMap<usize, usize> = HashMap::new();
    let mut loop_max_ry_out: HashMap<usize, f32> = HashMap::new();
    let mut loop_prev_top_y: HashMap<usize, f32> = HashMap::new();
    let mut placed_pills: Vec<(f32, f32, f32, f32)> = Vec::new();
    let node_obstacles: Vec<(f32, f32, f32, f32)> = visuals
        .iter()
        .filter(|v| !v.style.invis)
        .map(|v| {
            (
                v.cx - v.width * 0.5,
                v.cy - v.height * 0.5,
                v.cx + v.width * 0.5,
                v.cy + v.height * 0.5,
            )
        })
        .collect();
    let cluster_header_obstacles: Vec<(f32, f32, f32, f32)> = graph
        .clusters
        .iter()
        .enumerate()
        .filter_map(|(cid, cluster)| {
            let b = cluster_boxes.get(cid).copied()?;
            if !b.visible || parse_style_flags(attr_str(&cluster.attrs, "style")).invis {
                return None;
            }
            let layout =
                cluster_label_layout(cluster, b.x, b.y, b.width, b.height, base_font_family)?;
            Some((
                layout.label_x - layout.tw * 0.5,
                layout.label_y,
                layout.label_x + layout.tw * 0.5,
                layout.label_y + layout.th,
            ))
        })
        .collect();
    let mut cluster_border_obstacles: Vec<(f32, f32, f32, f32)> = Vec::new();
    if is_circular {
        for (cid, cluster) in graph.clusters.iter().enumerate() {
            let Some(b) = cluster_boxes.get(cid).copied() else {
                continue;
            };
            if !b.visible || parse_style_flags(attr_str(&cluster.attrs, "style")).invis {
                continue;
            }
            cluster_border_obstacles.push((b.x, b.y - 1.5, b.x + b.width, b.y + 1.5));
            cluster_border_obstacles.push((
                b.x,
                b.y + b.height - 1.5,
                b.x + b.width,
                b.y + b.height + 1.5,
            ));
            cluster_border_obstacles.push((b.x - 1.5, b.y, b.x + 1.5, b.y + b.height));
            cluster_border_obstacles.push((
                b.x + b.width - 1.5,
                b.y,
                b.x + b.width + 1.5,
                b.y + b.height,
            ));
        }
    }
    let mut prepared = Vec::with_capacity(graph.edges.len());

    for (ei, edge) in graph.edges.iter().enumerate() {
        let style = parse_style_flags(attr_str(&edge.attrs, "style"));
        if style.invis {
            continue;
        }
        let src_v = &visuals[edge.from];
        let dst_v = &visuals[edge.to];
        if src_v.style.invis && dst_v.style.invis {
            continue;
        }

        let is_self_loop = edge.from == edge.to;
        let pair_key = endpoint_pair_key(edge);
        let slot = if is_self_loop {
            let idx = *loop_seen.get(&edge.from).unwrap_or(&0);
            loop_seen.insert(edge.from, idx + 1);
            idx
        } else {
            let idx = *pair_seen.get(&pair_key).unwrap_or(&0);
            pair_seen.insert(pair_key, idx + 1);
            idx
        };
        let total_same_pair = if is_self_loop {
            1
        } else {
            *pair_totals.get(&pair_key).unwrap_or(&1)
        };
        let loop_total = if is_self_loop {
            *loop_totals.get(&edge.from).unwrap_or(&1)
        } else {
            1
        };

        let sugiyama_wps = routed_by_edge_idx.get(ei).and_then(Option::as_ref);
        let has_sugiyama_route = sugiyama_wps.is_some_and(|wps| !wps.is_empty());

        let loop_archs_top = is_self_loop
            && is_layered
            && matches!(
                rankdir,
                LayoutDirection::LeftRight | LayoutDirection::RightLeft
            );

        let font_family = attr_plain(&edge.attrs, "fontname")
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| base_font_family.to_string());
        let fs = attr_f32(&edge.attrs, "fontsize")
            .unwrap_or(EDGE_FONT_SIZE)
            .clamp(7.0, 28.0);
        let fg = attr_str(&edge.attrs, "fontcolor")
            .and_then(resolve_dot_color)
            .unwrap_or(palette.edge_text);
        let main_label_lines = edge
            .attrs
            .get("label")
            .or_else(|| edge.attrs.get("xlabel"))
            .map(|val| parse_plain_lines(val, None, graph.name.as_deref()))
            .filter(|lines| !lines.is_empty());

        let mut pts: Vec<Point> = if is_self_loop {
            let step = slot as f32;
            if is_ortho && has_sugiyama_route {
                if loop_archs_top {
                    let y0 = src_v.cy - src_v.height * 0.5;
                    let max_dx = (src_v.width * 0.42).max(6.0);
                    let dx = ((src_v.width * 0.25).clamp(6.0, 14.0) + step * 5.0).min(max_dx);
                    let y1 = y0 - 24.0 - step * 22.0;
                    vec![
                        Point {
                            x: src_v.cx - dx,
                            y: y0,
                        },
                        Point {
                            x: src_v.cx - dx,
                            y: y1,
                        },
                        Point {
                            x: src_v.cx + dx,
                            y: y1,
                        },
                        Point {
                            x: src_v.cx + dx,
                            y: y0,
                        },
                    ]
                } else {
                    let x0 = src_v.cx + src_v.width * 0.5;
                    let dy = (src_v.height * 0.25).clamp(6.0, 14.0) + step * 5.0;
                    let x1 = x0 + 24.0 + step * 22.0;
                    vec![
                        Point {
                            x: x0,
                            y: src_v.cy - dy,
                        },
                        Point {
                            x: x1,
                            y: src_v.cy - dy,
                        },
                        Point {
                            x: x1,
                            y: src_v.cy + dy,
                        },
                        Point {
                            x: x0,
                            y: src_v.cy + dy,
                        },
                    ]
                }
            } else if loop_archs_top {
                let half_w = src_v.width * 0.5;
                let max_rx = (half_w * 0.90).max(10.0);
                let rx = ((half_w * 0.65).max(10.0) + step * 4.0).min(max_rx);
                let base_ry = (src_v.height * 0.5 + 32.0 + step * 28.0).max(36.0);
                let prev_ry = loop_max_ry_out
                    .get(&edge.from)
                    .map_or(0.0, |&prev| prev + 28.0);
                let pill_clear_ry = loop_prev_top_y
                    .get(&edge.from)
                    .map_or(0.0, |&prev_top| (src_v.cy - (prev_top - 12.0)) / 0.72);
                let mut ry_out = base_ry.max(prev_ry).max(pill_clear_ry);

                let pill_dims = main_label_lines
                    .as_ref()
                    .map(|lines| measure_pill(lines.clone(), 0.0, 0.0, &font_family, fs, fg));

                for _ in 0..4 {
                    let candidate = build_top_self_loop(src_v, edge, rx, ry_out);
                    let (mid, _) = path_point_and_normal_at(&candidate, true, 0.5);
                    let (box_x0, box_x1, box_y0, box_y1) = if let Some(ref p) = pill_dims {
                        (
                            (mid.x - p.rw * 0.5 - 4.0).min(src_v.cx - rx),
                            (mid.x + p.rw * 0.5 + 4.0).max(src_v.cx + rx),
                            mid.y - p.rh - 8.0,
                            (src_v.cy - src_v.height * 0.5 - 2.0).max(mid.y),
                        )
                    } else {
                        (
                            src_v.cx - rx,
                            src_v.cx + rx,
                            mid.y - 4.0,
                            (src_v.cy - src_v.height * 0.5 - 2.0).max(mid.y),
                        )
                    };
                    let mut raise_to = ry_out;
                    for (vi, other) in visuals.iter().enumerate() {
                        if vi == edge.from || other.style.invis {
                            continue;
                        }
                        let ox0 = other.cx - other.width * 0.5 - 6.0;
                        let ox1 = other.cx + other.width * 0.5 + 6.0;
                        let oy0 = other.cy - other.height * 0.5 - 6.0;
                        let oy1 = other.cy + other.height * 0.5 + 6.0;
                        let overlaps_x = box_x1 > ox0 && box_x0 < ox1;
                        let overlaps_y = box_y1 > oy0 && box_y0 < oy1;
                        if overlaps_x && overlaps_y {
                            let pill_clear = pill_dims.as_ref().map_or(8.0, |p| p.rh + 12.0);
                            let needed = (src_v.cy - oy0 + pill_clear) / 0.72;
                            raise_to = raise_to.max(needed);
                        }
                    }
                    if raise_to <= ry_out + 0.5 {
                        break;
                    }
                    ry_out = raise_to;
                }
                loop_max_ry_out.insert(edge.from, ry_out);
                let final_pts = build_top_self_loop(src_v, edge, rx, ry_out);
                let (mid, _) = path_point_and_normal_at(&final_pts, true, 0.5);
                let top_y = mid.y - pill_dims.as_ref().map_or(4.0, |p| p.rh + 6.0);
                loop_prev_top_y.insert(edge.from, top_y);
                final_pts
            } else {
                let rx_out = (src_v.width * 0.5 + 30.0 + step * 34.0).max(36.0);
                let ry = (src_v.height * 0.42).max(18.0) + step * 16.0;
                let c1 = Point {
                    x: src_v.cx + rx_out,
                    y: src_v.cy - ry,
                };
                let c2 = Point {
                    x: src_v.cx + rx_out,
                    y: src_v.cy + ry,
                };
                let p0 = clip_endpoint(
                    src_v,
                    edge.from_port.as_deref(),
                    edge.from_compass.as_deref(),
                    c1,
                );
                let p3 = clip_endpoint(
                    src_v,
                    edge.to_port.as_deref(),
                    edge.to_compass.as_deref(),
                    c2,
                );
                vec![p0, c1, c2, p3]
            }
        } else if let Some(wps) = sugiyama_wps
            && !wps.is_empty()
        {
            wps.clone()
        } else {
            vec![
                endpoint_anchor(src_v, edge.from_port.as_deref()),
                endpoint_anchor(dst_v, edge.to_port.as_deref()),
            ]
        };

        if !is_self_loop && !no_curve && total_same_pair > 1 {
            let p_a = endpoint_anchor(&visuals[pair_key.0.0], pair_key.0.1);
            let p_b = endpoint_anchor(&visuals[pair_key.1.0], pair_key.1.1);
            let dx = p_b.x - p_a.x;
            let dy = p_b.y - p_a.y;
            let len = dx.hypot(dy).max(1.0);
            let nx = -dy / len;
            let ny = dx / len;
            let centered = slot as f32 - (total_same_pair as f32 - 1.0) * 0.5;
            let src_anchor = endpoint_anchor(src_v, edge.from_port.as_deref());
            let dst_anchor = endpoint_anchor(dst_v, edge.to_port.as_deref());

            let max_perp_dev = pts
                .iter()
                .map(|p| ((p.x - p_a.x) * nx + (p.y - p_a.y) * ny).abs())
                .fold(0.0_f32, f32::max);

            if !has_sugiyama_route || pts.len() <= 2 || (pts.len() <= 4 && max_perp_dev < 14.0) {
                let bow = centered * 56.0;
                if bow.abs() > 0.5 {
                    let mid = Point {
                        x: (src_anchor.x + dst_anchor.x) * 0.5 + nx * bow,
                        y: (src_anchor.y + dst_anchor.y) * 0.5 + ny * bow,
                    };
                    pts = vec![src_anchor, mid, dst_anchor];
                } else {
                    pts = vec![src_anchor, dst_anchor];
                }
            } else if pair_routes_close.get(&pair_key).copied().unwrap_or(false)
                && centered.abs() > 0.01
            {
                let shift = centered * 28.0;
                let last = pts.len() - 1;
                for p in &mut pts[1..last] {
                    p.x += nx * shift;
                    p.y += ny * shift;
                }
            }
        }

        if !is_self_loop && !has_sugiyama_route && !no_curve && pts.len() == 2 {
            pts = route_avoiding_obstacles(edge.from, edge.to, pts[0], pts[1], visuals);
            if pts.len() == 2
                && center_chord_total >= 2
                && let Some(&chord_idx) = edge_chord_slot.get(&ei)
            {
                let p0 = pts[0];
                let p1 = pts[1];
                let dx = p1.x - p0.x;
                let dy = p1.y - p0.y;
                let len = dx.hypot(dy).max(1.0);
                let nx = -dy / len;
                let ny = dx / len;
                let side = if chord_idx % 2 == 0 { 1.0 } else { -1.0 };
                let mag = 22.0 + (chord_idx / 2) as f32 * 14.0;
                let ctrl = Point {
                    x: (p0.x + p1.x) * 0.5 + nx * side * mag,
                    y: (p0.y + p1.y) * 0.5 + ny * side * mag,
                };
                pts = vec![p0, ctrl, p1];
            }
        } else if force_straight && !is_self_loop && pts.len() > 2 {
            pts = vec![pts[0], *pts.last().unwrap()];
        }

        // Clip endpoints onto exact node shapes or port rectangles (for ortho
        // Sugiyama edges without explicit port/compass, preserve aligned stubs),
        // and route interior record / HTML table ports cleanly out to the outer perimeter.
        let mut interior_stubs: Vec<Vec<Point>> = Vec::new();
        if is_self_loop && pts.len() >= 2 {
            let src_anchor = Point {
                x: src_v.cx,
                y: src_v.cy,
            };
            if let Some((stub, perim, _)) = resolve_interior_port(
                src_v,
                edge.from_port.as_deref(),
                edge.from_compass.as_deref(),
                pts[0],
                pts[1],
                pts[1],
            ) {
                pts[0] = perim;
                interior_stubs.push(stub);
            }
            let last_idx = pts.len() - 1;
            if let Some((stub, perim, _)) = resolve_interior_port(
                dst_v,
                edge.to_port.as_deref(),
                edge.to_compass.as_deref(),
                pts[last_idx],
                pts[last_idx - 1],
                src_anchor,
            ) {
                pts[last_idx] = perim;
                interior_stubs.push(stub);
            }
        } else if !is_self_loop && pts.len() >= 2 {
            let has_src_port = edge.from_port.is_some() || edge.from_compass.is_some();
            let has_dst_port = edge.to_port.is_some() || edge.to_compass.is_some();
            if !(is_ortho && has_sugiyama_route && !has_src_port) {
                let next_pt = pts[1];
                pts[0] = clip_endpoint(
                    src_v,
                    edge.from_port.as_deref(),
                    edge.from_compass.as_deref(),
                    next_pt,
                );
            }
            if !(is_ortho && has_sugiyama_route && !has_dst_port) {
                let prev_pt = pts[pts.len() - 2];
                let last_idx = pts.len() - 1;
                pts[last_idx] = clip_endpoint(
                    dst_v,
                    edge.to_port.as_deref(),
                    edge.to_compass.as_deref(),
                    prev_pt,
                );
            }

            let src_res = resolve_interior_port(
                src_v,
                edge.from_port.as_deref(),
                edge.from_compass.as_deref(),
                pts[0],
                pts[1],
                pts[pts.len() - 1],
            );
            let dst_res = resolve_interior_port(
                dst_v,
                edge.to_port.as_deref(),
                edge.to_compass.as_deref(),
                pts[pts.len() - 1],
                pts[pts.len() - 2],
                src_res.as_ref().map_or(pts[0], |(_, perim, _)| *perim),
            );

            let (mut src_lead_dist, mut dst_lead_dist) = (16.0_f32, 16.0_f32);
            if let (Some((_, sp, sd)), Some((_, dp, dd))) = (&src_res, &dst_res) {
                let fwd_s = (dp.x - sp.x) * sd.x + (dp.y - sp.y) * sd.y;
                let fwd_d = (sp.x - dp.x) * dd.x + (sp.y - dp.y) * dd.y;
                if fwd_s > 0.0 && fwd_d > 0.0 {
                    let span = (dp.x - sp.x).hypot(dp.y - sp.y);
                    let capped = (span * 0.35).clamp(10.0, 16.0);
                    src_lead_dist = capped;
                    dst_lead_dist = capped;
                }
            }

            if let Some((stub, perim, dir)) = src_res {
                pts[0] = perim;
                let next = pts[1];
                let forward = (next.x - perim.x) * dir.x + (next.y - perim.y) * dir.y;
                let dist = if pts.len() == 2 && forward > 24.0 {
                    (forward * 0.35).clamp(10.0, src_lead_dist)
                } else {
                    src_lead_dist
                };
                if pts.len() == 2 || forward < 12.0 {
                    let lead = Point {
                        x: perim.x + dir.x * dist,
                        y: perim.y + dir.y * dist,
                    };
                    pts.insert(1, lead);
                    if !no_curve && pts.len() >= 4 {
                        let follow = pts[2];
                        let back = (follow.x - lead.x) * dir.x + (follow.y - lead.y) * dir.y;
                        if back < -4.0 {
                            let perp = Point {
                                x: -dir.y,
                                y: dir.x,
                            };
                            let side_step =
                                (follow.x - lead.x) * perp.x + (follow.y - lead.y) * perp.y;
                            let shift = if side_step.abs() > 1.0 {
                                side_step.signum() * 20.0
                            } else {
                                18.0
                            };
                            pts.insert(
                                2,
                                Point {
                                    x: lead.x + perp.x * shift,
                                    y: lead.y + perp.y * shift,
                                },
                            );
                        }
                    }
                }
                interior_stubs.push(stub);
            } else if let Some(dir) = compass_outward_dir(edge.from_compass.as_deref()) {
                let perim = pts[0];
                let next = pts[1];
                let forward = (next.x - perim.x) * dir.x + (next.y - perim.y) * dir.y;
                if forward < 10.0 {
                    let lead = Point {
                        x: perim.x + dir.x * 16.0,
                        y: perim.y + dir.y * 16.0,
                    };
                    pts.insert(1, lead);
                }
            }
            if let Some((stub, perim, dir)) = dst_res {
                let last_idx = pts.len() - 1;
                pts[last_idx] = perim;
                let prev = pts[last_idx - 1];
                let forward = (prev.x - perim.x) * dir.x + (prev.y - perim.y) * dir.y;
                let dist = if forward > 24.0 {
                    (forward * 0.35).clamp(11.0, dst_lead_dist)
                } else {
                    dst_lead_dist
                };
                let lead = Point {
                    x: perim.x + dir.x * dist,
                    y: perim.y + dir.y * dist,
                };
                pts.insert(last_idx, lead);
                if !no_curve && pts.len() >= 4 {
                    let before = pts[last_idx - 1];
                    let back = (before.x - lead.x) * dir.x + (before.y - lead.y) * dir.y;
                    if back < -4.0 {
                        let perp = Point {
                            x: -dir.y,
                            y: dir.x,
                        };
                        let side_step = (before.x - lead.x) * perp.x + (before.y - lead.y) * perp.y;
                        let shift = if side_step.abs() > 1.0 {
                            side_step.signum() * 18.0
                        } else {
                            -16.0
                        };
                        pts.insert(
                            last_idx,
                            Point {
                                x: lead.x + perp.x * shift,
                                y: lead.y + perp.y * shift,
                            },
                        );
                    }
                }
                interior_stubs.push(stub);
            } else if let Some(dir) = compass_outward_dir(edge.to_compass.as_deref()) {
                let last_idx = pts.len() - 1;
                let perim = pts[last_idx];
                let prev = pts[last_idx - 1];
                let forward = (prev.x - perim.x) * dir.x + (prev.y - perim.y) * dir.y;
                if forward < 10.0 {
                    let lead = Point {
                        x: perim.x + dir.x * 16.0,
                        y: perim.y + dir.y * 16.0,
                    };
                    pts.insert(last_idx, lead);
                }
            }
        }

        let stroke = attr_str(&edge.attrs, "color")
            .and_then(resolve_dot_color)
            .unwrap_or(palette.edge_stroke);
        let stroke_w = attr_f32(&edge.attrs, "penwidth")
            .unwrap_or(if style.bold { 2.2 } else { 1.35 })
            .clamp(0.4, 8.0);
        let dash = dash_array_for_style(&style);

        let dir_str = attr_plain(&edge.attrs, "dir")
            .map(|s| s.trim().to_ascii_lowercase())
            .unwrap_or_else(|| {
                if graph.is_directed {
                    "forward".to_string()
                } else {
                    "none".to_string()
                }
            });
        let draw_head = matches!(dir_str.as_str(), "forward" | "both");
        let draw_tail = matches!(dir_str.as_str(), "back" | "both");
        let arrowhead = attr_plain(&edge.attrs, "arrowhead")
            .map(|s| s.trim().to_ascii_lowercase())
            .unwrap_or_else(|| "normal".to_string());
        let arrowtail = attr_plain(&edge.attrs, "arrowtail")
            .map(|s| s.trim().to_ascii_lowercase())
            .unwrap_or_else(|| "normal".to_string());
        let arrow_scale = attr_f32(&edge.attrs, "arrowsize")
            .unwrap_or(1.0)
            .clamp(0.4, 3.0);

        let curved = is_self_loop || (!no_curve && (has_sugiyama_route || pts.len() >= 3));

        let mut main_pill = None;
        if let Some(lines) = main_label_lines
            && pts.len() >= 2
        {
            if is_self_loop {
                let (mid, _) = path_point_and_normal_at(&pts, curved, 0.5);
                let probe = measure_pill(lines, mid.x, mid.y, &font_family, fs, fg);
                let (px, py) = if loop_archs_top {
                    (mid.x, mid.y - probe.rh * 0.5 - 4.0)
                } else {
                    let stagger_y = if loop_total > 1 {
                        (slot as f32 - (loop_total as f32 - 1.0) * 0.5) * 24.0
                    } else {
                        0.0
                    };
                    (mid.x + 14.0, mid.y + stagger_y)
                };
                main_pill = Some(PreparedPill {
                    cx: px,
                    cy: py,
                    ..probe
                });
            } else if is_circular && edge_chord_slot.contains_key(&ei) {
                let chord_idx = edge_chord_slot[&ei];
                let primary: &[f32] = &[0.35, 0.65, 0.26, 0.74, 0.42, 0.58];
                let fallback: &[f32] = &[
                    0.20, 0.80, 0.30, 0.70, 0.46, 0.54, 0.16, 0.84, 0.23, 0.77, 0.13, 0.87,
                ];
                let n_prim = primary.len();
                let candidates = (0..n_prim)
                    .map(|k| primary[(chord_idx + k) % n_prim])
                    .chain(fallback.iter().copied());
                main_pill = select_clear_pill(
                    lines,
                    &pts,
                    curved,
                    &font_family,
                    fs,
                    fg,
                    candidates,
                    &placed_pills,
                    &node_obstacles,
                    &cluster_header_obstacles,
                    &cluster_border_obstacles,
                );
            } else if total_same_pair == 1 {
                let candidates = [
                    0.5_f32, 0.36, 0.64, 0.28, 0.72, 0.42, 0.58, 0.22, 0.78, 0.47, 0.53, 0.45,
                    0.55, 0.32, 0.68, 0.25, 0.75, 0.18, 0.82, 0.13, 0.87, 0.09, 0.91,
                ];
                main_pill = select_clear_pill(
                    lines,
                    &pts,
                    curved,
                    &font_family,
                    fs,
                    fg,
                    candidates,
                    &placed_pills,
                    &node_obstacles,
                    &cluster_header_obstacles,
                    &cluster_border_obstacles,
                );
            } else {
                let primary: &[f32] = if total_same_pair == 2 {
                    &[0.36, 0.64, 0.28, 0.72, 0.44, 0.56]
                } else {
                    &[0.34, 0.66, 0.26, 0.74, 0.42, 0.58]
                };
                let fallback: &[f32] =
                    &[0.22, 0.78, 0.30, 0.70, 0.46, 0.54, 0.18, 0.82, 0.14, 0.86];
                let same_orient = edge.from == pair_key.0.0
                    && edge.from_port.as_deref() == pair_key.0.1
                    && edge.from_compass.as_deref() == pair_key.0.2;
                let n_prim = primary.len();
                let candidates = (0..n_prim)
                    .map(|k| primary[(slot + k) % n_prim])
                    .chain(fallback.iter().copied())
                    .map(|t_canon| if same_orient { t_canon } else { 1.0 - t_canon });
                main_pill = select_clear_pill(
                    lines,
                    &pts,
                    curved,
                    &font_family,
                    fs,
                    fg,
                    candidates,
                    &placed_pills,
                    &node_obstacles,
                    &cluster_header_obstacles,
                    &cluster_border_obstacles,
                );
            }
        }

        let head_pill = edge.attrs.get("headlabel").and_then(|hval| {
            let lines = parse_plain_lines(hval, None, graph.name.as_deref());
            (!lines.is_empty() && pts.len() >= 2).then(|| {
                let (px, py) = end_label_pos(pts[pts.len() - 2], pts[pts.len() - 1], 18.0, 12.0);
                measure_pill(lines, px, py, &font_family, (fs - 1.0).max(8.0), fg)
            })
        });
        let tail_pill = edge.attrs.get("taillabel").and_then(|tval| {
            let lines = parse_plain_lines(tval, None, graph.name.as_deref());
            (!lines.is_empty() && pts.len() >= 2).then(|| {
                let (px, py) = end_label_pos(pts[1], pts[0], 18.0, -12.0);
                measure_pill(lines, px, py, &font_family, (fs - 1.0).max(8.0), fg)
            })
        });
        for pill in [&main_pill, &head_pill, &tail_pill].into_iter().flatten() {
            push_pill_rect(&mut placed_pills, pill);
        }

        let link_url = attr_plain(&edge.attrs, "url")
            .or_else(|| attr_plain(&edge.attrs, "href"))
            .map(|s| s.trim().to_string())
            .filter(|s| is_safe_link_url(s));
        let link_target = attr_plain(&edge.attrs, "target").filter(|s| !s.trim().is_empty());
        let explicit_tooltip = attr_plain(&edge.attrs, "tooltip").filter(|s| !s.trim().is_empty());
        let pill_labels: Vec<String> = [&main_pill, &head_pill, &tail_pill]
            .into_iter()
            .flatten()
            .map(|p| text_lines_plain(&p.lines))
            .filter(|s| !s.is_empty())
            .collect();
        let tooltip = explicit_tooltip.or_else(|| {
            if !tooltip_show || pill_labels.is_empty() {
                return None;
            }
            let from_name =
                node_fallback_label(&graph.nodes[edge.from].id, &visuals[edge.from].content);
            let to_name = node_fallback_label(&graph.nodes[edge.to].id, &visuals[edge.to].content);
            Some(format!(
                "{from_name} -> {to_name}: {}",
                pill_labels.join(" ")
            ))
        });

        prepared.push(PreparedEdge {
            from: edge.from,
            to: edge.to,
            pts,
            curved,
            stroke,
            stroke_width: stroke_w,
            dash,
            draw_head,
            draw_tail,
            arrowhead,
            arrowtail,
            arrow_scale,
            main_pill,
            head_pill,
            tail_pill,
            interior_stubs,
            link_url,
            link_target,
            tooltip,
        });
    }

    prepared
}

fn prepared_edges_bounds(edges: &[PreparedEdge]) -> (f32, f32, f32, f32) {
    struct Bounds {
        min_x: f32,
        min_y: f32,
        max_x: f32,
        max_y: f32,
    }
    impl Bounds {
        fn include_xy(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
            self.min_x = self.min_x.min(x0);
            self.min_y = self.min_y.min(y0);
            self.max_x = self.max_x.max(x1);
            self.max_y = self.max_y.max(y1);
        }
        fn include_quad(&mut self, p0: Point, ctrl: Point, p1: Point, pad: f32) {
            let (x0, x1) = quad_1d_extrema(p0.x, ctrl.x, p1.x);
            let (y0, y1) = quad_1d_extrema(p0.y, ctrl.y, p1.y);
            self.include_xy(x0 - pad, y0 - pad, x1 + pad, y1 + pad);
        }
        fn include_pill(&mut self, pill: &Option<PreparedPill>) {
            if let Some(p) = pill {
                self.include_xy(
                    p.cx - p.rw * 0.5,
                    p.cy - p.rh * 0.5,
                    p.cx + p.rw * 0.5,
                    p.cy + p.rh * 0.5,
                );
            }
        }
    }

    let mut b = Bounds {
        min_x: f32::INFINITY,
        min_y: f32::INFINITY,
        max_x: f32::NEG_INFINITY,
        max_y: f32::NEG_INFINITY,
    };

    for e in edges {
        let pad = e.stroke_width * 0.5 + 1.5;
        if e.pts.len() == 2 || !e.curved {
            for p in &e.pts {
                b.include_xy(p.x - pad, p.y - pad, p.x + pad, p.y + pad);
            }
        } else if e.pts.len() == 3 {
            b.include_quad(e.pts[0], e.pts[1], e.pts[2], pad);
        } else if e.pts.len() >= 4 {
            let mut cur = e.pts[0];
            for i in 1..e.pts.len() - 1 {
                let end = Point {
                    x: (e.pts[i].x + e.pts[i + 1].x) * 0.5,
                    y: (e.pts[i].y + e.pts[i + 1].y) * 0.5,
                };
                b.include_quad(cur, e.pts[i], end, pad);
                cur = end;
            }
            let last = e.pts[e.pts.len() - 1];
            b.include_xy(cur.x - pad, cur.y - pad, cur.x + pad, cur.y + pad);
            b.include_xy(last.x - pad, last.y - pad, last.x + pad, last.y + pad);
        }

        if e.pts.len() >= 2 {
            let arrow_pad = (8.5 * e.arrow_scale).clamp(4.0, 22.0) * 0.6;
            if e.draw_head && e.arrowhead != "none" {
                let tip = e.pts[e.pts.len() - 1];
                b.include_xy(
                    tip.x - arrow_pad,
                    tip.y - arrow_pad,
                    tip.x + arrow_pad,
                    tip.y + arrow_pad,
                );
            }
            if e.draw_tail && e.arrowtail != "none" {
                let tip = e.pts[0];
                b.include_xy(
                    tip.x - arrow_pad,
                    tip.y - arrow_pad,
                    tip.x + arrow_pad,
                    tip.y + arrow_pad,
                );
            }
        }

        b.include_pill(&e.main_pill);
        b.include_pill(&e.head_pill);
        b.include_pill(&e.tail_pill);
    }

    (b.min_x, b.min_y, b.max_x, b.max_y)
}

#[allow(clippy::too_many_arguments)]
fn draw_prepared_edges(
    canvas: &mut Canvas,
    edges: &[PreparedEdge],
    node_steps: &[usize],
    offset_x: f32,
    offset_y: f32,
    palette: &DotPalette,
    allow_links: bool,
    anim: Option<&AnimationConfig>,
) {
    for e in edges {
        let pts: Vec<Point> = e
            .pts
            .iter()
            .map(|p| Point {
                x: p.x + offset_x,
                y: p.y + offset_y,
            })
            .collect();
        let d = build_edge_svg_path(&pts, e.curved);

        let edge_step = node_steps
            .get(e.from)
            .copied()
            .unwrap_or(0)
            .max(node_steps.get(e.to).copied().unwrap_or(0));
        let link_url = allow_links.then_some(e.link_url.as_deref()).flatten();
        let wrap_group = anim.is_some() || (link_url.is_none() && e.tooltip.is_some());
        if wrap_group {
            canvas.push_group_open(
                anim.map(|_| "diag-anim".to_string()),
                anim.map(|a| a.delay_style(edge_step)),
                if link_url.is_none() {
                    e.tooltip.clone()
                } else {
                    None
                },
            );
        }
        if let Some(url) = link_url {
            canvas.push_link_open(url.to_string(), e.link_target.clone(), e.tooltip.clone());
        }

        canvas.raw_path(RawPath {
            d,
            fill: None,
            stroke: Some(e.stroke),
            stroke_width: e.stroke_width,
            stroke_dash_array: e.dash.map(str::to_string),
            stroke_linecap: Some("round"),
            stroke_linejoin: Some("round"),
            offset: (0.0, 0.0),
            ..Default::default()
        });

        if pts.len() >= 2 {
            if e.draw_head && e.arrowhead != "none" {
                let tip = pts[pts.len() - 1];
                let tail = pts[pts.len() - 2];
                draw_arrowhead(
                    canvas,
                    tail,
                    tip,
                    &e.arrowhead,
                    e.arrow_scale,
                    e.stroke,
                    e.stroke_width,
                    palette.opaque_bg,
                );
            }
            if e.draw_tail && e.arrowtail != "none" {
                let tip = pts[0];
                let next = pts[1];
                draw_arrowhead(
                    canvas,
                    next,
                    tip,
                    &e.arrowtail,
                    e.arrow_scale,
                    e.stroke,
                    e.stroke_width,
                    palette.opaque_bg,
                );
            }
        }

        for p in [&e.main_pill, &e.head_pill, &e.tail_pill]
            .into_iter()
            .flatten()
        {
            draw_prepared_pill(canvas, p, offset_x, offset_y, palette.label_pill_bg);
        }

        if link_url.is_some() {
            canvas.push_link_close();
        }
        if wrap_group {
            canvas.push_group_close();
        }
    }
}

fn draw_prepared_edge_stubs(
    canvas: &mut Canvas,
    edges: &[PreparedEdge],
    node_steps: &[usize],
    offset_x: f32,
    offset_y: f32,
    allow_links: bool,
    anim: Option<&AnimationConfig>,
) {
    for e in edges {
        if e.interior_stubs.is_empty() {
            continue;
        }
        let edge_step = node_steps
            .get(e.from)
            .copied()
            .unwrap_or(0)
            .max(node_steps.get(e.to).copied().unwrap_or(0));
        if let Some(a) = anim {
            canvas.push_group_open(
                Some("diag-anim".to_string()),
                Some(a.delay_style(edge_step)),
                None,
            );
        }
        let link_url = allow_links.then_some(e.link_url.as_deref()).flatten();
        if let Some(url) = link_url {
            canvas.push_link_open(url.to_string(), e.link_target.clone(), e.tooltip.clone());
        }
        for stub in &e.interior_stubs {
            if stub.len() < 2 {
                continue;
            }
            let pts: Vec<Point> = stub
                .iter()
                .map(|p| Point {
                    x: p.x + offset_x,
                    y: p.y + offset_y,
                })
                .collect();
            let d = build_edge_svg_path(&pts, false);
            canvas.raw_path(RawPath {
                d,
                fill: None,
                stroke: Some(e.stroke),
                stroke_width: e.stroke_width,
                stroke_dash_array: e.dash.map(str::to_string),
                stroke_linecap: Some("round"),
                stroke_linejoin: Some("round"),
                offset: (0.0, 0.0),
                ..Default::default()
            });
        }
        if link_url.is_some() {
            canvas.push_link_close();
        }
        if anim.is_some() {
            canvas.push_group_close();
        }
    }
}

fn end_label_pos(from: Point, tip: Point, back_dist: f32, side_dist: f32) -> (f32, f32) {
    let dx = tip.x - from.x;
    let dy = tip.y - from.y;
    let len = dx.hypot(dy).max(1.0);
    let ux = dx / len;
    let uy = dy / len;
    let nx = -uy;
    let ny = ux;
    (
        tip.x - ux * back_dist.min(len * 0.45) + nx * side_dist,
        tip.y - uy * back_dist.min(len * 0.45) + ny * side_dist,
    )
}

fn port_bounds(v: &NodeVisual, port: Option<&str>) -> (f32, f32, f32, f32) {
    if let Some(p) = port
        && let Some(rect) = v.ports.get(p)
    {
        return (
            v.cx + rect.dx + rect.w * 0.5,
            v.cy + rect.dy + rect.h * 0.5,
            rect.w,
            rect.h,
        );
    }
    (v.cx, v.cy, v.width, v.height)
}

fn compass_point(cx: f32, cy: f32, hw: f32, hh: f32, c: &str, shape: ShapeKind) -> Option<Point> {
    let diag_scale = if matches!(
        shape,
        ShapeKind::Ellipse | ShapeKind::Circle | ShapeKind::DoubleCircle
    ) {
        std::f32::consts::FRAC_1_SQRT_2
    } else if shape == ShapeKind::Diamond {
        0.5
    } else {
        1.0
    };
    Some(match c {
        "n" => Point { x: cx, y: cy - hh },
        "ne" => Point {
            x: cx + hw * diag_scale,
            y: cy - hh * diag_scale,
        },
        "e" => Point { x: cx + hw, y: cy },
        "se" => Point {
            x: cx + hw * diag_scale,
            y: cy + hh * diag_scale,
        },
        "s" => Point { x: cx, y: cy + hh },
        "sw" => Point {
            x: cx - hw * diag_scale,
            y: cy + hh * diag_scale,
        },
        "w" => Point { x: cx - hw, y: cy },
        "nw" => Point {
            x: cx - hw * diag_scale,
            y: cy - hh * diag_scale,
        },
        "c" | "_" => Point { x: cx, y: cy },
        _ => return None,
    })
}

fn clip_endpoint(
    v: &NodeVisual,
    port: Option<&str>,
    compass: Option<&str>,
    target: Point,
) -> Point {
    let has_explicit_port = port.is_some_and(|p| v.ports.contains_key(p));
    let (cx, cy, w, h) = if has_explicit_port {
        port_bounds(v, port)
    } else {
        (v.cx, v.cy, v.width, v.height)
    };
    let hw = (w * 0.5).max(1.0);
    let hh = (h * 0.5).max(1.0);

    // Resolve explicit compass or `:compass` when no named port matches
    if let Some(c) = compass {
        if let Some(pt) = compass_point(
            cx,
            cy,
            hw,
            hh,
            c,
            if has_explicit_port {
                ShapeKind::Box
            } else {
                v.shape
            },
        ) {
            return pt;
        }
    } else if !has_explicit_port
        && let Some(p) = port
        && is_compass_pt(p)
        && let Some(pt) = compass_point(cx, cy, hw, hh, &p.to_ascii_lowercase(), v.shape)
    {
        return pt;
    }

    let dx = target.x - cx;
    let dy = target.y - cy;
    let dist = dx.hypot(dy);
    if dist < 1e-3 {
        return Point { x: cx, y: cy };
    }

    if has_explicit_port {
        return clip_ray_aabb(cx, cy, hw, hh, dx, dy);
    }

    match v.shape {
        ShapeKind::Ellipse | ShapeKind::Circle | ShapeKind::DoubleCircle | ShapeKind::Point => {
            let t = ((dx / hw).powi(2) + (dy / hh).powi(2)).sqrt().max(1e-3);
            Point {
                x: cx + dx / t,
                y: cy + dy / t,
            }
        }
        ShapeKind::Diamond => {
            let t = (dx.abs() / hw + dy.abs() / hh).max(1e-3);
            Point {
                x: cx + dx / t,
                y: cy + dy / t,
            }
        }
        ShapeKind::Hexagon
        | ShapeKind::Octagon
        | ShapeKind::Parallelogram
        | ShapeKind::Trapezium
        | ShapeKind::InvTrapezium
        | ShapeKind::House
        | ShapeKind::InvHouse
        | ShapeKind::Folder
        | ShapeKind::Tab
        | ShapeKind::Triangle
        | ShapeKind::InvTriangle
        | ShapeKind::RightArrow
        | ShapeKind::LeftArrow => {
            let poly = shape_polygon_points(v.shape, cx, cy, w, h);
            clip_ray_polygon(cx, cy, dx, dy, &poly)
                .unwrap_or_else(|| clip_ray_aabb(cx, cy, hw, hh, dx, dy))
        }
        _ => clip_ray_aabb(cx, cy, hw, hh, dx, dy),
    }
}

fn clip_ray_aabb(cx: f32, cy: f32, hw: f32, hh: f32, dx: f32, dy: f32) -> Point {
    let sx = if dx.abs() > 1e-4 {
        hw / dx.abs()
    } else {
        f32::INFINITY
    };
    let sy = if dy.abs() > 1e-4 {
        hh / dy.abs()
    } else {
        f32::INFINITY
    };
    let t = sx.min(sy);
    Point {
        x: cx + dx * t,
        y: cy + dy * t,
    }
}

fn clip_ray_polygon(cx: f32, cy: f32, dx: f32, dy: f32, poly: &[Point]) -> Option<Point> {
    let mut best_t = f32::INFINITY;
    let n = poly.len();
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        let ex = b.x - a.x;
        let ey = b.y - a.y;
        let denom = dx * ey - dy * ex;
        if denom.abs() < 1e-6 {
            continue;
        }
        let acx = a.x - cx;
        let acy = a.y - cy;
        let t = (acx * ey - acy * ex) / denom;
        let u = (acx * dy - acy * dx) / denom;
        if t > 0.0 && (-1e-3..=1.001).contains(&u) && t < best_t {
            best_t = t;
        }
    }
    best_t.is_finite().then_some(Point {
        x: cx + dx * best_t,
        y: cy + dy * best_t,
    })
}

fn build_edge_svg_path(pts: &[Point], curved: bool) -> String {
    let mut d = String::new();
    if pts.is_empty() {
        return d;
    }
    let _ = d.write_str("M");
    write_float(&mut d, pts[0].x);
    d.push(' ');
    write_float(&mut d, pts[0].y);

    if pts.len() == 2 || !curved {
        for p in &pts[1..] {
            d.push_str(" L");
            write_float(&mut d, p.x);
            d.push(' ');
            write_float(&mut d, p.y);
        }
        return d;
    }

    if pts.len() == 3 {
        d.push_str(" Q");
        write_float(&mut d, pts[1].x);
        d.push(' ');
        write_float(&mut d, pts[1].y);
        d.push(' ');
        write_float(&mut d, pts[2].x);
        d.push(' ');
        write_float(&mut d, pts[2].y);
        return d;
    }

    // Smooth quadratic midpoint spline through intermediate control points.
    for i in 1..pts.len() - 1 {
        let mid_x = (pts[i].x + pts[i + 1].x) * 0.5;
        let mid_y = (pts[i].y + pts[i + 1].y) * 0.5;
        d.push_str(" Q");
        write_float(&mut d, pts[i].x);
        d.push(' ');
        write_float(&mut d, pts[i].y);
        d.push(' ');
        write_float(&mut d, mid_x);
        d.push(' ');
        write_float(&mut d, mid_y);
    }
    let last = pts[pts.len() - 1];
    d.push_str(" L");
    write_float(&mut d, last.x);
    d.push(' ');
    write_float(&mut d, last.y);
    d
}

fn polyline_point_and_normal_at(pts: &[Point], fraction: f32) -> (Point, Point) {
    let mut total_len = 0.0_f32;
    let mut seg_lens = Vec::with_capacity(pts.len().saturating_sub(1));
    for pair in pts.windows(2) {
        let l = (pair[1].x - pair[0].x).hypot(pair[1].y - pair[0].y);
        seg_lens.push(l);
        total_len += l;
    }
    let target = total_len * fraction.clamp(0.0, 1.0);
    let mut acc = 0.0_f32;
    for (idx, pair) in pts.windows(2).enumerate() {
        let l = seg_lens[idx];
        if acc + l >= target || idx + 1 == seg_lens.len() {
            let t = if l > 1e-4 { (target - acc) / l } else { 0.5 };
            let pt = Point {
                x: pair[0].x + (pair[1].x - pair[0].x) * t,
                y: pair[0].y + (pair[1].y - pair[0].y) * t,
            };
            let len = l.max(1.0);
            let normal = Point {
                x: -(pair[1].y - pair[0].y) / len,
                y: (pair[1].x - pair[0].x) / len,
            };
            return (pt, normal);
        }
        acc += l;
    }
    (pts[0], Point { x: 0.0, y: -1.0 })
}

fn path_point_and_normal_at(pts: &[Point], curved: bool, t: f32) -> (Point, Point) {
    if pts.len() == 3 && curved {
        let p0 = pts[0];
        let ctrl = pts[1];
        let p1 = pts[2];
        let t = t.clamp(0.0, 1.0);
        let mt = 1.0 - t;
        let pt = eval_quad_bezier(p0, ctrl, p1, t);
        let dx = 2.0 * mt * (ctrl.x - p0.x) + 2.0 * t * (p1.x - ctrl.x);
        let dy = 2.0 * mt * (ctrl.y - p0.y) + 2.0 * t * (p1.y - ctrl.y);
        let len = dx.hypot(dy);
        let normal = if len > 1e-4 {
            Point {
                x: -dy / len,
                y: dx / len,
            }
        } else {
            let chord_len = (p1.x - p0.x).hypot(p1.y - p0.y).max(1.0);
            Point {
                x: -(p1.y - p0.y) / chord_len,
                y: (p1.x - p0.x) / chord_len,
            }
        };
        return (pt, normal);
    }
    if curved && pts.len() >= 4 && (t - 0.5).abs() >= 1e-4 {
        let mut sampled = Vec::with_capacity(pts.len() * 6);
        let mut cur = pts[0];
        sampled.push(cur);
        for i in 1..pts.len() - 1 {
            let end = Point {
                x: (pts[i].x + pts[i + 1].x) * 0.5,
                y: (pts[i].y + pts[i + 1].y) * 0.5,
            };
            for s in 1..=6 {
                sampled.push(eval_quad_bezier(cur, pts[i], end, s as f32 / 6.0));
            }
            cur = end;
        }
        sampled.push(pts[pts.len() - 1]);
        return polyline_point_and_normal_at(&sampled, t);
    }
    polyline_point_and_normal_at(pts, t)
}

#[allow(clippy::too_many_arguments)]
fn draw_arrowhead(
    canvas: &mut Canvas,
    from: Point,
    tip: Point,
    kind: &str,
    scale: f32,
    stroke: Color,
    stroke_w: f32,
    bg: Color,
) {
    let dx = tip.x - from.x;
    let dy = tip.y - from.y;
    let len = dx.hypot(dy);
    if len < 1e-3 {
        return;
    }
    let ux = dx / len;
    let uy = dy / len;
    let nx = -uy;
    let ny = ux;
    let size = (8.5 * scale).clamp(4.0, 22.0);
    let half_w = size * 0.45;

    match kind {
        "dot" | "odot" => {
            let r = (size * 0.36).clamp(2.5, 9.0);
            let fill = if kind == "odot" { bg } else { stroke };
            canvas.circle(Circle {
                cx: tip.x - ux * r,
                cy: tip.y - uy * r,
                r,
                fill: Some(fill),
                stroke_color: Some(stroke),
                stroke_width: stroke_w.max(1.2),
                ..Default::default()
            });
        }
        "diamond" | "odiamond" => {
            let fill = if kind == "odiamond" { bg } else { stroke };
            let back = Point {
                x: tip.x - ux * (size * 1.15),
                y: tip.y - uy * (size * 1.15),
            };
            let mid = Point {
                x: tip.x - ux * (size * 0.57),
                y: tip.y - uy * (size * 0.57),
            };
            draw_polygon_path(
                canvas,
                &[
                    tip,
                    Point {
                        x: mid.x + nx * half_w,
                        y: mid.y + ny * half_w,
                    },
                    back,
                    Point {
                        x: mid.x - nx * half_w,
                        y: mid.y - ny * half_w,
                    },
                ],
                Some(fill),
                Some(stroke),
                1.0,
                None,
            );
        }
        "box" | "obox" => {
            let fill = if kind == "obox" { bg } else { stroke };
            let back = Point {
                x: tip.x - ux * size * 0.85,
                y: tip.y - uy * size * 0.85,
            };
            draw_polygon_path(
                canvas,
                &[
                    Point {
                        x: tip.x + nx * half_w * 0.8,
                        y: tip.y + ny * half_w * 0.8,
                    },
                    Point {
                        x: tip.x - nx * half_w * 0.8,
                        y: tip.y - ny * half_w * 0.8,
                    },
                    Point {
                        x: back.x - nx * half_w * 0.8,
                        y: back.y - ny * half_w * 0.8,
                    },
                    Point {
                        x: back.x + nx * half_w * 0.8,
                        y: back.y + ny * half_w * 0.8,
                    },
                ],
                Some(fill),
                Some(stroke),
                1.0,
                None,
            );
        }
        "tee" => {
            let p1 = Point {
                x: tip.x + nx * half_w * 1.1 - ux * 2.0,
                y: tip.y + ny * half_w * 1.1 - uy * 2.0,
            };
            let p2 = Point {
                x: tip.x - nx * half_w * 1.1 - ux * 2.0,
                y: tip.y - ny * half_w * 1.1 - uy * 2.0,
            };
            canvas.line(Line {
                color: Some(stroke),
                stroke_width: (stroke_w + 0.6).max(1.8),
                left: p1.x,
                top: p1.y,
                right: p2.x,
                bottom: p2.y,
                ..Default::default()
            });
        }
        "vee" | "open" => {
            let p1 = Point {
                x: tip.x - ux * size + nx * half_w,
                y: tip.y - uy * size + ny * half_w,
            };
            let p2 = Point {
                x: tip.x - ux * size - nx * half_w,
                y: tip.y - uy * size - ny * half_w,
            };
            let mut d = String::new();
            d.push('M');
            write_float(&mut d, p1.x);
            d.push(' ');
            write_float(&mut d, p1.y);
            d.push_str(" L");
            write_float(&mut d, tip.x);
            d.push(' ');
            write_float(&mut d, tip.y);
            d.push_str(" L");
            write_float(&mut d, p2.x);
            d.push(' ');
            write_float(&mut d, p2.y);
            canvas.raw_path(RawPath {
                d,
                fill: None,
                stroke: Some(stroke),
                stroke_width: stroke_w.max(1.4),
                stroke_dash_array: None,
                stroke_linecap: Some("round"),
                stroke_linejoin: Some("round"),
                offset: (0.0, 0.0),
                ..Default::default()
            });
        }
        "empty" | "onormal" => {
            let p1 = Point {
                x: tip.x - ux * size + nx * half_w,
                y: tip.y - uy * size + ny * half_w,
            };
            let p2 = Point {
                x: tip.x - ux * size - nx * half_w,
                y: tip.y - uy * size - ny * half_w,
            };
            draw_polygon_path(canvas, &[tip, p1, p2], Some(bg), Some(stroke), 1.2, None);
        }
        _ => {
            let p1 = Point {
                x: tip.x - ux * size + nx * half_w,
                y: tip.y - uy * size + ny * half_w,
            };
            let p2 = Point {
                x: tip.x - ux * size - nx * half_w,
                y: tip.y - uy * size - ny * half_w,
            };
            draw_polygon_path(canvas, &[tip, p1, p2], Some(stroke), None, 0.0, None);
        }
    }
}

fn draw_prepared_pill(
    canvas: &mut Canvas,
    pill: &PreparedPill,
    offset_x: f32,
    offset_y: f32,
    pill_bg: Color,
) {
    let cx = pill.cx + offset_x;
    let cy = pill.cy + offset_y;
    canvas.rect(Rect {
        fill: Some(Fill::Solid(pill_bg)),
        left: cx - pill.rw * 0.5,
        top: cy - pill.rh * 0.5,
        width: pill.rw,
        height: pill.rh,
        rx: Some(4.0),
        ry: Some(4.0),
        ..Default::default()
    });
    draw_lines_centered(
        canvas,
        &pill.lines,
        cx,
        cy - pill.th * 0.5,
        pill.tw,
        &pill.font_family,
        pill.font_size,
        pill.fg,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_text_decorations(
    canvas: &mut Canvas,
    underline: bool,
    strikethrough: bool,
    x0: f32,
    x1: f32,
    y_mid: f32,
    fs: f32,
    color: Color,
) {
    let sw = (fs * 0.075).clamp(0.8, 2.0);
    if underline && x1 > x0 + 0.5 {
        canvas.line(Line {
            color: Some(color),
            stroke_width: sw,
            left: x0,
            top: y_mid + fs * 0.44,
            right: x1,
            bottom: y_mid + fs * 0.44,
            ..Default::default()
        });
    }
    if strikethrough && x1 > x0 + 0.5 {
        canvas.line(Line {
            color: Some(color),
            stroke_width: sw,
            left: x0,
            top: y_mid + fs * 0.04,
            right: x1,
            bottom: y_mid + fs * 0.04,
            ..Default::default()
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_lines_centered(
    canvas: &mut Canvas,
    lines: &[TextLine],
    cx: f32,
    top_y: f32,
    box_w: f32,
    font_family: &str,
    base_fs: f32,
    default_fg: Color,
) {
    let mut y = top_y;
    for l in lines {
        let line_fs = l.max_font_size(base_fs);
        let line_h = line_fs * 1.28;
        let y_mid = y + line_h * 0.5;
        if l.is_empty() {
            y += line_h;
            continue;
        }

        let (x, anchor) = match l.align {
            Align::Left => (cx - box_w * 0.5, Some("start")),
            Align::Right => (cx + box_w * 0.5, Some("end")),
            Align::Center => (cx, Some("middle")),
        };

        if l.runs.len() == 1 {
            let r = &l.runs[0];
            let fs = r.font_size.unwrap_or(base_fs);
            let fg = r.color.unwrap_or(default_fg);
            canvas.text_unmeasured(Text {
                text: r.text.clone(),
                font_family: Some(font_family.to_string()),
                font_size: Some(fs),
                font_color: Some(fg),
                font_weight: r.bold.then(|| "bold".to_string()),
                font_style: r.italic.then(|| "italic".to_string()),
                x: Some(x),
                y: Some(y_mid),
                text_anchor: anchor.map(str::to_string),
                dominant_baseline: Some("central".to_string()),
                ..Default::default()
            });
            if r.underline || r.strikethrough {
                let tw = run_advance(font_family, fs, r.bold, &r.text);
                let sx = match l.align {
                    Align::Left => cx - box_w * 0.5,
                    Align::Right => cx + box_w * 0.5 - tw,
                    Align::Center => cx - tw * 0.5,
                };
                draw_text_decorations(
                    canvas,
                    r.underline,
                    r.strikethrough,
                    sx,
                    sx + tw,
                    y_mid,
                    fs,
                    fg,
                );
            }
        } else {
            let first_fs = l.runs[0].font_size;
            let first_col = l.runs[0].color;
            let can_use_tspan = l.runs.iter().all(|r| {
                !r.underline && !r.strikethrough && r.font_size == first_fs && r.color == first_col
            });
            if can_use_tspan {
                let spans: Vec<TextSpan> = l
                    .runs
                    .iter()
                    .filter(|r| !r.text.is_empty())
                    .map(|r| TextSpan {
                        text: r.text.clone(),
                        bold: r.bold,
                        italic: r.italic,
                    })
                    .collect();
                canvas.text_unmeasured(Text {
                    font_family: Some(font_family.to_string()),
                    font_size: Some(first_fs.unwrap_or(base_fs)),
                    font_color: Some(first_col.unwrap_or(default_fg)),
                    x: Some(x),
                    y: Some(y_mid),
                    text_anchor: anchor.map(str::to_string),
                    dominant_baseline: Some("central".to_string()),
                    spans,
                    ..Default::default()
                });
            } else {
                let total_w = measure_text_line_width(l, font_family, base_fs);
                let mut cur_x = match l.align {
                    Align::Left => cx - box_w * 0.5,
                    Align::Right => cx + box_w * 0.5 - total_w,
                    Align::Center => cx - total_w * 0.5,
                };
                for r in &l.runs {
                    let r_fs = r.font_size.unwrap_or(base_fs);
                    let r_fg = r.color.unwrap_or(default_fg);
                    let r_w = run_advance(font_family, r_fs, r.bold, &r.text);
                    let trimmed_start = r.text.trim_start();
                    let lead_ws = &r.text[..r.text.len() - trimmed_start.len()];
                    let core = trimmed_start.trim_end();
                    let lead_w = run_advance(font_family, r_fs, r.bold, lead_ws);
                    let core_w = run_advance(font_family, r_fs, r.bold, core);
                    if !core.is_empty() {
                        canvas.text_unmeasured(Text {
                            text: core.to_string(),
                            font_family: Some(font_family.to_string()),
                            font_size: Some(r_fs),
                            font_color: Some(r_fg),
                            font_weight: r.bold.then(|| "bold".to_string()),
                            font_style: r.italic.then(|| "italic".to_string()),
                            x: Some(cur_x + lead_w),
                            y: Some(y_mid),
                            text_anchor: Some("start".to_string()),
                            dominant_baseline: Some("central".to_string()),
                            ..Default::default()
                        });
                        draw_text_decorations(
                            canvas,
                            r.underline,
                            r.strikethrough,
                            cur_x + lead_w,
                            cur_x + lead_w + core_w,
                            y_mid,
                            r_fs,
                            r_fg,
                        );
                    }
                    cur_x += r_w;
                }
            }
        }
        y += line_h;
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_node(
    canvas: &mut Canvas,
    node_id: &str,
    v: &NodeVisual,
    palette: &DotPalette,
    allow_links: bool,
    tooltip_show: bool,
    anim: Option<&AnimationConfig>,
    step: usize,
) {
    let eff_tooltip = v
        .tooltip
        .clone()
        .or_else(|| tooltip_show.then(|| node_fallback_label(node_id, &v.content)));
    let link_url = v
        .link_url
        .as_deref()
        .filter(|url| allow_links && is_safe_link_url(url));
    let wrap_group = anim.is_some() || (link_url.is_none() && eff_tooltip.is_some());
    if wrap_group {
        canvas.push_group_open(
            anim.map(|_| "diag-anim".to_string()),
            anim.map(|a| a.delay_style(step)),
            if link_url.is_none() {
                eff_tooltip.clone()
            } else {
                None
            },
        );
    }
    if let Some(url) = link_url {
        canvas.push_link_open(url.to_string(), v.link_target.clone(), eff_tooltip);
    }

    let x = v.cx - v.width * 0.5;
    let y = v.cy - v.height * 0.5;
    let dash = dash_array_for_style(&v.style);

    match &v.content {
        LabelContent::HtmlTable(tbl) => {
            draw_html_table(canvas, v, tbl, palette, dash);
        }
        LabelContent::Record(root) => {
            draw_record_node(canvas, v, root, dash);
        }
        LabelContent::Plain(lines) => {
            draw_node_shape(canvas, v, x, y, v.width, v.height, dash);
            if v.shape != ShapeKind::Point && !lines.is_empty() {
                let (tw, th) = measure_text_lines(lines, &v.font_family, v.font_size);
                let y_shift = match v.shape {
                    ShapeKind::Cylinder | ShapeKind::House | ShapeKind::Tab => 4.0,
                    ShapeKind::Folder => 3.5,
                    ShapeKind::InvHouse => -4.0,
                    _ => 0.0,
                };
                let text_top = v.cy - th * 0.5 + y_shift;
                draw_lines_centered(
                    canvas,
                    lines,
                    v.cx,
                    text_top,
                    tw,
                    &v.font_family,
                    v.font_size,
                    v.font_color,
                );
            }
        }
    }

    if link_url.is_some() {
        canvas.push_link_close();
    }
    if wrap_group {
        canvas.push_group_close();
    }
}

fn draw_polygon_path(
    canvas: &mut Canvas,
    points: &[Point],
    fill: Option<Color>,
    stroke: Option<Color>,
    stroke_width: f32,
    dash: Option<&str>,
) {
    if points.is_empty() {
        return;
    }
    let mut d = String::new();
    d.push('M');
    write_float(&mut d, points[0].x);
    d.push(' ');
    write_float(&mut d, points[0].y);
    for p in &points[1..] {
        d.push_str(" L");
        write_float(&mut d, p.x);
        d.push(' ');
        write_float(&mut d, p.y);
    }
    d.push_str(" Z");
    canvas.raw_path(RawPath {
        d,
        fill,
        stroke,
        stroke_width,
        stroke_dash_array: dash.map(str::to_string),
        stroke_linecap: None,
        stroke_linejoin: Some("round"),
        offset: (0.0, 0.0),
        ..Default::default()
    });
}

#[allow(clippy::too_many_arguments)]
fn draw_rounded_box_path(
    canvas: &mut Canvas,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    fill: Option<Color>,
    stroke: Option<Color>,
    stroke_width: f32,
    dash: Option<&str>,
) {
    canvas.rect(Rect {
        fill: Some(Fill::Solid(fill.unwrap_or_else(Color::transparent))),
        color: stroke,
        stroke_width: Some(stroke_width),
        stroke_dash_array: dash.map(str::to_string),
        left: x,
        top: y,
        width: w,
        height: h,
        rx: Some(r),
        ry: Some(r),
        ..Default::default()
    });
}

#[allow(clippy::too_many_arguments)]
fn draw_ellipse_path(
    canvas: &mut Canvas,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    fill: Option<Color>,
    stroke: Option<Color>,
    stroke_width: f32,
    dash: Option<&str>,
    sketch: bool,
) {
    let mut d = String::new();
    if sketch {
        const STEPS: usize = 36;
        for i in 0..STEPS {
            let theta = i as f32 * (std::f32::consts::TAU / STEPS as f32);
            let px = cx + rx * theta.cos();
            let py = cy + ry * theta.sin();
            if i == 0 {
                d.push('M');
            } else {
                d.push_str(" L");
            }
            write_float(&mut d, px);
            d.push(' ');
            write_float(&mut d, py);
        }
        d.push_str(" Z");
    } else {
        let _ = write!(d, "M");
        write_float(&mut d, cx + rx);
        d.push(' ');
        write_float(&mut d, cy);
        d.push_str(" A");
        write_float(&mut d, rx);
        d.push(',');
        write_float(&mut d, ry);
        d.push_str(" 0 1,0 ");
        write_float(&mut d, cx - rx);
        d.push(' ');
        write_float(&mut d, cy);
        d.push_str(" A");
        write_float(&mut d, rx);
        d.push(',');
        write_float(&mut d, ry);
        d.push_str(" 0 1,0 ");
        write_float(&mut d, cx + rx);
        d.push(' ');
        write_float(&mut d, cy);
        d.push_str(" Z");
    }
    canvas.raw_path(RawPath {
        d,
        fill,
        stroke,
        stroke_width,
        stroke_dash_array: dash.map(str::to_string),
        stroke_linecap: None,
        stroke_linejoin: sketch.then_some("round"),
        offset: (0.0, 0.0),
        ..Default::default()
    });
}

fn shape_polygon_points(shape: ShapeKind, cx: f32, cy: f32, w: f32, h: f32) -> Vec<Point> {
    let hw = w * 0.5;
    let hh = h * 0.5;
    let x0 = cx - hw;
    let x1 = cx + hw;
    let y0 = cy - hh;
    let y1 = cy + hh;
    match shape {
        ShapeKind::Diamond => vec![
            Point { x: cx, y: y0 },
            Point { x: x1, y: cy },
            Point { x: cx, y: y1 },
            Point { x: x0, y: cy },
        ],
        ShapeKind::Hexagon => {
            let cut = (w * 0.16).min(18.0);
            vec![
                Point { x: x0 + cut, y: y0 },
                Point { x: x1 - cut, y: y0 },
                Point { x: x1, y: cy },
                Point { x: x1 - cut, y: y1 },
                Point { x: x0 + cut, y: y1 },
                Point { x: x0, y: cy },
            ]
        }
        ShapeKind::Octagon => {
            let cx_cut = (w * 0.22).min(16.0);
            let cy_cut = (h * 0.25).min(14.0);
            vec![
                Point {
                    x: x0 + cx_cut,
                    y: y0,
                },
                Point {
                    x: x1 - cx_cut,
                    y: y0,
                },
                Point {
                    x: x1,
                    y: y0 + cy_cut,
                },
                Point {
                    x: x1,
                    y: y1 - cy_cut,
                },
                Point {
                    x: x1 - cx_cut,
                    y: y1,
                },
                Point {
                    x: x0 + cx_cut,
                    y: y1,
                },
                Point {
                    x: x0,
                    y: y1 - cy_cut,
                },
                Point {
                    x: x0,
                    y: y0 + cy_cut,
                },
            ]
        }
        ShapeKind::Parallelogram => {
            let skew = (w * 0.16).min(16.0);
            vec![
                Point {
                    x: x0 + skew,
                    y: y0,
                },
                Point { x: x1, y: y0 },
                Point {
                    x: x1 - skew,
                    y: y1,
                },
                Point { x: x0, y: y1 },
            ]
        }
        ShapeKind::Trapezium => {
            let cut = (w * 0.18).min(18.0);
            vec![
                Point { x: x0 + cut, y: y0 },
                Point { x: x1 - cut, y: y0 },
                Point { x: x1, y: y1 },
                Point { x: x0, y: y1 },
            ]
        }
        ShapeKind::InvTrapezium => {
            let cut = (w * 0.18).min(18.0);
            vec![
                Point { x: x0, y: y0 },
                Point { x: x1, y: y0 },
                Point { x: x1 - cut, y: y1 },
                Point { x: x0 + cut, y: y1 },
            ]
        }
        ShapeKind::House => {
            let roof = (h * 0.35).clamp(10.0, 22.0);
            vec![
                Point { x: cx, y: y0 },
                Point {
                    x: x1,
                    y: y0 + roof,
                },
                Point { x: x1, y: y1 },
                Point { x: x0, y: y1 },
                Point {
                    x: x0,
                    y: y0 + roof,
                },
            ]
        }
        ShapeKind::InvHouse => {
            let roof = (h * 0.35).clamp(10.0, 22.0);
            vec![
                Point { x: x0, y: y0 },
                Point { x: x1, y: y0 },
                Point {
                    x: x1,
                    y: y1 - roof,
                },
                Point { x: cx, y: y1 },
                Point {
                    x: x0,
                    y: y1 - roof,
                },
            ]
        }
        ShapeKind::Folder => {
            let tab_w = (w * 0.34).min(36.0);
            let tab_h = 7.0;
            vec![
                Point { x: x0, y: y0 },
                Point {
                    x: x0 + tab_w,
                    y: y0,
                },
                Point {
                    x: x0 + tab_w + 5.0,
                    y: y0 + tab_h,
                },
                Point {
                    x: x1,
                    y: y0 + tab_h,
                },
                Point { x: x1, y: y1 },
                Point { x: x0, y: y1 },
            ]
        }
        ShapeKind::Tab => {
            let tab_w = (w * 0.36).clamp(14.0, 34.0).min(w * 0.55);
            let tab_h = (h * 0.20).clamp(6.0, 9.0);
            vec![
                Point { x: x0, y: y0 },
                Point {
                    x: x0 + tab_w,
                    y: y0,
                },
                Point {
                    x: x0 + tab_w,
                    y: y0 + tab_h,
                },
                Point {
                    x: x1,
                    y: y0 + tab_h,
                },
                Point { x: x1, y: y1 },
                Point { x: x0, y: y1 },
            ]
        }
        ShapeKind::Triangle => vec![
            Point { x: cx, y: y0 },
            Point { x: x1, y: y1 },
            Point { x: x0, y: y1 },
        ],
        ShapeKind::InvTriangle => vec![
            Point { x: x0, y: y0 },
            Point { x: x1, y: y0 },
            Point { x: cx, y: y1 },
        ],
        ShapeKind::RightArrow => {
            let cut = (w * 0.22).min(18.0);
            vec![
                Point { x: x0, y: y0 },
                Point { x: x1 - cut, y: y0 },
                Point { x: x1, y: cy },
                Point { x: x1 - cut, y: y1 },
                Point { x: x0, y: y1 },
            ]
        }
        ShapeKind::LeftArrow => {
            let cut = (w * 0.22).min(18.0);
            vec![
                Point { x: x0 + cut, y: y0 },
                Point { x: x1, y: y0 },
                Point { x: x1, y: y1 },
                Point { x: x0 + cut, y: y1 },
                Point { x: x0, y: cy },
            ]
        }
        _ => vec![
            Point { x: x0, y: y0 },
            Point { x: x1, y: y0 },
            Point { x: x1, y: y1 },
            Point { x: x0, y: y1 },
        ],
    }
}

fn draw_node_shape(
    canvas: &mut Canvas,
    v: &NodeVisual,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    dash: Option<&str>,
) {
    let rx = if v.style.rounded { Some(8.0) } else { None };
    match v.shape {
        ShapeKind::PlainText => {
            if let Some(fill) = v.fill {
                canvas.rect(Rect {
                    fill: Some(Fill::Solid(fill)),
                    left: x,
                    top: y,
                    width: w,
                    height: h,
                    rx,
                    ry: rx,
                    ..Default::default()
                });
            }
        }
        ShapeKind::Point => {
            canvas.circle(Circle {
                cx: v.cx,
                cy: v.cy,
                r: w * 0.5,
                fill: v.fill,
                stroke_color: v.stroke,
                stroke_width: v.stroke_width,
                ..Default::default()
            });
        }
        ShapeKind::Circle | ShapeKind::DoubleCircle => {
            let r = w.min(h) * 0.5;
            if v.sketch {
                draw_ellipse_path(
                    canvas,
                    v.cx,
                    v.cy,
                    r,
                    r,
                    v.fill,
                    v.stroke,
                    v.stroke_width,
                    dash,
                    true,
                );
                for p in 1..v.peripheries {
                    let inner_r = (r - 3.5 * p as f32).max(2.0);
                    draw_ellipse_path(
                        canvas,
                        v.cx,
                        v.cy,
                        inner_r,
                        inner_r,
                        None,
                        v.stroke,
                        v.stroke_width,
                        dash,
                        true,
                    );
                }
            } else {
                canvas.circle(Circle {
                    cx: v.cx,
                    cy: v.cy,
                    r,
                    fill: v.fill,
                    stroke_color: v.stroke,
                    stroke_width: v.stroke_width,
                    stroke_dash_array: dash.map(str::to_string),
                    ..Default::default()
                });
                for p in 1..v.peripheries {
                    let inner_r = (r - 3.5 * p as f32).max(2.0);
                    canvas.circle(Circle {
                        cx: v.cx,
                        cy: v.cy,
                        r: inner_r,
                        fill: None,
                        stroke_color: v.stroke,
                        stroke_width: v.stroke_width,
                        stroke_dash_array: dash.map(str::to_string),
                        ..Default::default()
                    });
                }
            }
        }
        ShapeKind::Ellipse => {
            draw_ellipse_path(
                canvas,
                v.cx,
                v.cy,
                w * 0.5,
                h * 0.5,
                v.fill,
                v.stroke,
                v.stroke_width,
                dash,
                v.sketch,
            );
            for p in 1..v.peripheries {
                let inset = 3.5 * p as f32;
                draw_ellipse_path(
                    canvas,
                    v.cx,
                    v.cy,
                    (w * 0.5 - inset).max(2.0),
                    (h * 0.5 - inset).max(2.0),
                    None,
                    v.stroke,
                    v.stroke_width,
                    dash,
                    v.sketch,
                );
            }
        }
        ShapeKind::Box | ShapeKind::Record | ShapeKind::HtmlTable => {
            canvas.rect(Rect {
                fill: Some(Fill::Solid(v.fill.unwrap_or_else(Color::transparent))),
                color: v.stroke,
                stroke_width: Some(v.stroke_width),
                stroke_dash_array: dash.map(str::to_string),
                left: x,
                top: y,
                width: w,
                height: h,
                rx,
                ry: rx,
                ..Default::default()
            });
            for p in 1..v.peripheries {
                let inset = 3.5 * p as f32;
                canvas.rect(Rect {
                    fill: Some(Fill::Solid(Color::transparent())),
                    color: v.stroke,
                    stroke_width: Some(v.stroke_width),
                    stroke_dash_array: dash.map(str::to_string),
                    left: x + inset,
                    top: y + inset,
                    width: (w - inset * 2.0).max(2.0),
                    height: (h - inset * 2.0).max(2.0),
                    rx,
                    ry: rx,
                    ..Default::default()
                });
            }
            if v.shape == ShapeKind::Box && v.style.diagonals && v.stroke.is_some() {
                let cut = (w.min(h) * 0.18).clamp(6.0, 12.0);
                for (x0, y0, x1, y1) in [
                    (x, y + cut, x + cut, y),
                    (x + w - cut, y, x + w, y + cut),
                    (x + w, y + h - cut, x + w - cut, y + h),
                    (x + cut, y + h, x, y + h - cut),
                ] {
                    canvas.line(Line {
                        color: v.stroke,
                        stroke_width: v.stroke_width,
                        left: x0,
                        top: y0,
                        right: x1,
                        bottom: y1,
                        ..Default::default()
                    });
                }
            }
        }
        ShapeKind::Cylinder => {
            let cap_ry = (h * 0.14).clamp(5.0, 10.0);
            let rx = w * 0.5;
            let body_top = y + cap_ry;
            let body_bot = y + h - cap_ry;
            if v.sketch {
                const STEPS: usize = 18;
                let mut body_pts = Vec::with_capacity((STEPS + 1) * 2);
                for i in 0..=STEPS {
                    let theta = i as f32 * (std::f32::consts::PI / STEPS as f32);
                    body_pts.push(Point {
                        x: v.cx - rx * theta.cos(),
                        y: body_top - cap_ry * theta.sin(),
                    });
                }
                for i in 0..=STEPS {
                    let theta = i as f32 * (std::f32::consts::PI / STEPS as f32);
                    body_pts.push(Point {
                        x: v.cx + rx * theta.cos(),
                        y: body_bot + cap_ry * theta.sin(),
                    });
                }
                draw_polygon_path(canvas, &body_pts, v.fill, v.stroke, v.stroke_width, dash);
                let mut lid = String::new();
                for i in 0..=STEPS {
                    let theta = i as f32 * (std::f32::consts::PI / STEPS as f32);
                    let px = v.cx - rx * theta.cos();
                    let py = body_top + cap_ry * theta.sin();
                    if i == 0 {
                        lid.push('M');
                    } else {
                        lid.push_str(" L");
                    }
                    write_float(&mut lid, px);
                    lid.push(' ');
                    write_float(&mut lid, py);
                }
                canvas.raw_path(RawPath {
                    d: lid,
                    fill: None,
                    stroke: v.stroke,
                    stroke_width: v.stroke_width,
                    stroke_dash_array: dash.map(str::to_string),
                    stroke_linecap: None,
                    stroke_linejoin: Some("round"),
                    offset: (0.0, 0.0),
                    ..Default::default()
                });
            } else {
                let mut d = String::new();
                let _ = write!(d, "M");
                write_float(&mut d, x);
                d.push(' ');
                write_float(&mut d, body_top);
                d.push_str(" A");
                write_float(&mut d, rx);
                d.push(',');
                write_float(&mut d, cap_ry);
                d.push_str(" 0 0,1 ");
                write_float(&mut d, x + w);
                d.push(' ');
                write_float(&mut d, body_top);
                d.push_str(" L");
                write_float(&mut d, x + w);
                d.push(' ');
                write_float(&mut d, body_bot);
                d.push_str(" A");
                write_float(&mut d, rx);
                d.push(',');
                write_float(&mut d, cap_ry);
                d.push_str(" 0 0,1 ");
                write_float(&mut d, x);
                d.push(' ');
                write_float(&mut d, body_bot);
                d.push_str(" Z");
                canvas.raw_path(RawPath {
                    d,
                    fill: v.fill,
                    stroke: v.stroke,
                    stroke_width: v.stroke_width,
                    stroke_dash_array: dash.map(str::to_string),
                    stroke_linecap: None,
                    stroke_linejoin: None,
                    offset: (0.0, 0.0),
                    ..Default::default()
                });
                // Lower curve of top lid
                let mut lid = String::new();
                let _ = write!(lid, "M");
                write_float(&mut lid, x);
                lid.push(' ');
                write_float(&mut lid, body_top);
                lid.push_str(" A");
                write_float(&mut lid, rx);
                lid.push(',');
                write_float(&mut lid, cap_ry);
                lid.push_str(" 0 0,0 ");
                write_float(&mut lid, x + w);
                lid.push(' ');
                write_float(&mut lid, body_top);
                canvas.raw_path(RawPath {
                    d: lid,
                    fill: None,
                    stroke: v.stroke,
                    stroke_width: v.stroke_width,
                    stroke_dash_array: dash.map(str::to_string),
                    stroke_linecap: None,
                    stroke_linejoin: None,
                    offset: (0.0, 0.0),
                    ..Default::default()
                });
            }
        }
        ShapeKind::Note => {
            let fold = 10.0_f32.min(w * 0.25).min(h * 0.3);
            draw_polygon_path(
                canvas,
                &[
                    Point { x, y },
                    Point { x: x + w - fold, y },
                    Point {
                        x: x + w,
                        y: y + fold,
                    },
                    Point { x: x + w, y: y + h },
                    Point { x, y: y + h },
                ],
                v.fill,
                v.stroke,
                v.stroke_width,
                dash,
            );
            canvas.line(Line {
                color: v.stroke,
                stroke_width: v.stroke_width,
                left: x + w - fold,
                top: y,
                right: x + w - fold,
                bottom: y + fold,
                ..Default::default()
            });
            canvas.line(Line {
                color: v.stroke,
                stroke_width: v.stroke_width,
                left: x + w - fold,
                top: y + fold,
                right: x + w,
                bottom: y + fold,
                ..Default::default()
            });
        }
        ShapeKind::Folder => {
            let points = shape_polygon_points(ShapeKind::Folder, v.cx, v.cy, w, h);
            draw_polygon_path(canvas, &points, v.fill, v.stroke, v.stroke_width, dash);
        }
        ShapeKind::Tab => {
            let tab_w = (w * 0.36).clamp(14.0, 34.0).min(w * 0.55);
            let tab_h = (h * 0.20).clamp(6.0, 9.0);
            let points = shape_polygon_points(ShapeKind::Tab, v.cx, v.cy, w, h);
            draw_polygon_path(canvas, &points, v.fill, v.stroke, v.stroke_width, dash);
            if v.stroke.is_some() {
                canvas.line(Line {
                    color: v.stroke,
                    stroke_width: v.stroke_width,
                    left: x,
                    top: y + tab_h,
                    right: x + tab_w,
                    bottom: y + tab_h,
                    ..Default::default()
                });
            }
        }
        ShapeKind::Component => {
            canvas.rect(Rect {
                fill: v.fill.map(Fill::Solid),
                color: v.stroke,
                stroke_width: Some(v.stroke_width),
                stroke_dash_array: dash.map(str::to_string),
                left: x + 6.0,
                top: y,
                width: (w - 6.0).max(8.0),
                height: h,
                ..Default::default()
            });
            for dy in [h * 0.25, h * 0.65] {
                canvas.rect(Rect {
                    fill: v.fill.map(Fill::Solid),
                    color: v.stroke,
                    stroke_width: Some(v.stroke_width),
                    stroke_dash_array: dash.map(str::to_string),
                    left: x,
                    top: y + dy,
                    width: 12.0,
                    height: 6.0,
                    ..Default::default()
                });
            }
        }
        _ => {
            let points = shape_polygon_points(v.shape, v.cx, v.cy, w, h);
            draw_polygon_path(canvas, &points, v.fill, v.stroke, v.stroke_width, dash);
            for p in 1..v.peripheries {
                let scale_w = (w - 7.0 * p as f32) / w.max(1.0);
                let scale_h = (h - 7.0 * p as f32) / h.max(1.0);
                if scale_w > 0.2 && scale_h > 0.2 {
                    let inner = shape_polygon_points(v.shape, v.cx, v.cy, w * scale_w, h * scale_h);
                    draw_polygon_path(canvas, &inner, None, v.stroke, v.stroke_width, dash);
                }
            }
            if v.shape == ShapeKind::Diamond && v.style.diagonals && v.stroke.is_some() {
                let hw = w * 0.5;
                let hh = h * 0.5;
                let dx = hw * 0.22;
                let dy = hh * 0.22;
                for (x0, y0, x1, y1) in [
                    (v.cx - dx, y + dy, v.cx + dx, y + dy),
                    (v.cx - dx, y + h - dy, v.cx + dx, y + h - dy),
                    (x + dx, v.cy - dy, x + dx, v.cy + dy),
                    (x + w - dx, v.cy - dy, x + w - dx, v.cy + dy),
                ] {
                    canvas.line(Line {
                        color: v.stroke,
                        stroke_width: v.stroke_width,
                        left: x0,
                        top: y0,
                        right: x1,
                        bottom: y1,
                        ..Default::default()
                    });
                }
            }
        }
    }
}

fn draw_record_node(canvas: &mut Canvas, v: &NodeVisual, root: &RecordCell, dash: Option<&str>) {
    let x = v.cx - v.width * 0.5;
    let y = v.cy - v.height * 0.5;
    let rx = if v.style.rounded { Some(8.0) } else { None };
    canvas.rect(Rect {
        fill: v.fill.map(Fill::Solid),
        color: v.stroke,
        stroke_width: Some(v.stroke_width),
        stroke_dash_array: dash.map(str::to_string),
        left: x,
        top: y,
        width: v.width,
        height: v.height,
        rx,
        ry: rx,
        ..Default::default()
    });
    draw_record_cells(canvas, v, root);
}

fn draw_record_cells(canvas: &mut Canvas, v: &NodeVisual, cell: &RecordCell) {
    if cell.children.is_empty() {
        let cell_cx = v.cx + cell.rel_x + cell.width * 0.5;
        let cell_cy = v.cy + cell.rel_y + cell.height * 0.5;
        let (tw, th) = measure_text_lines(&cell.lines, &v.font_family, v.font_size);
        let box_w = (cell.width - v.pad_x * 2.0).max(tw);
        draw_lines_centered(
            canvas,
            &cell.lines,
            cell_cx,
            cell_cy - th * 0.5,
            box_w,
            &v.font_family,
            v.font_size,
            v.font_color,
        );
        return;
    }

    for (idx, child) in cell.children.iter().enumerate() {
        if idx > 0 {
            if cell.horizontal {
                let div_x = v.cx + child.rel_x;
                let top = v.cy + cell.rel_y;
                canvas.line(Line {
                    color: v.stroke,
                    stroke_width: v.stroke_width,
                    left: div_x,
                    top,
                    right: div_x,
                    bottom: top + cell.height,
                    ..Default::default()
                });
            } else {
                let left = v.cx + cell.rel_x;
                let div_y = v.cy + child.rel_y;
                canvas.line(Line {
                    color: v.stroke,
                    stroke_width: v.stroke_width,
                    left,
                    top: div_y,
                    right: left + cell.width,
                    bottom: div_y,
                    ..Default::default()
                });
            }
        }
        draw_record_cells(canvas, v, child);
    }
}

fn draw_html_table(
    canvas: &mut Canvas,
    v: &NodeVisual,
    tbl: &HtmlTableSpec,
    palette: &DotPalette,
    dash: Option<&str>,
) {
    let x = v.cx - v.width * 0.5;
    let y = v.cy - v.height * 0.5;
    let default_border_color = v.stroke.unwrap_or(palette.node_stroke);
    let tbl_fill = tbl.table_bgcolor.or(v.fill);
    let tbl_stroke = if tbl.border > 0.0 {
        Some(tbl.border_color.unwrap_or(default_border_color))
    } else {
        None
    };
    let rx = if v.style.rounded { Some(6.0) } else { None };
    canvas.rect(Rect {
        fill: Some(Fill::Solid(tbl_fill.unwrap_or_else(Color::transparent))),
        color: tbl_stroke,
        stroke_width: Some(if tbl_stroke.is_some() {
            tbl.border.max(v.stroke_width)
        } else {
            0.0
        }),
        stroke_dash_array: dash.map(str::to_string),
        left: x,
        top: y,
        width: v.width,
        height: v.height,
        rx,
        ry: rx,
        ..Default::default()
    });

    let composite_over = |base: Color, top: Color| -> Color {
        if top.a < 255 {
            mix_color(base, top.with_alpha(255), top.a as f32 / 255.0)
        } else {
            top
        }
    };
    let table_backdrop = tbl_fill
        .filter(|col| !col.is_transparent())
        .map(|col| composite_over(palette.opaque_bg, col));

    for c in &tbl.cells {
        let cx = v.cx + c.rel_x;
        let cy = v.cy + c.rel_y;
        let cell_border_w = c.border.unwrap_or(tbl.cellborder);
        let cell_stroke = if cell_border_w > 0.0 {
            Some(
                c.border_color
                    .or(tbl.border_color)
                    .unwrap_or(default_border_color),
            )
        } else {
            None
        };
        let cell_fill = c.bgcolor;
        if cell_fill.is_some() || cell_stroke.is_some() {
            canvas.rect(Rect {
                fill: Some(Fill::Solid(cell_fill.unwrap_or_else(Color::transparent))),
                color: cell_stroke,
                stroke_width: Some(cell_border_w.min(3.0)),
                left: cx,
                top: cy,
                width: c.width,
                height: c.height,
                ..Default::default()
            });
        }
        let eff_bg = cell_fill
            .filter(|col| !col.is_transparent())
            .map(|col| composite_over(table_backdrop.unwrap_or(palette.opaque_bg), col))
            .or(table_backdrop);
        let fg = eff_bg
            .map(|bg| ensure_readable_text(bg, v.font_color))
            .unwrap_or(v.font_color);
        let (tw, th) = measure_text_lines(&c.lines, &v.font_family, v.font_size);
        let text_cx = match c.align {
            Align::Left => cx + tbl.cellpadding + tw * 0.5,
            Align::Right => (cx + c.width - tbl.cellpadding - tw * 0.5).max(cx + tbl.cellpadding),
            Align::Center => cx + c.width * 0.5,
        };
        draw_lines_centered(
            canvas,
            &c.lines,
            text_cx,
            cy + (c.height - th) * 0.5,
            tw,
            &v.font_family,
            v.font_size,
            fg,
        );
    }
}
