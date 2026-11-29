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

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

use super::super::base::{
    compute_diagram_header_height, create_scaled_diagram_canvas, draw_diagram_header,
    is_safe_link_url,
};
use super::super::canvas::Canvas;
use super::super::color::{Color, ensure_readable_text, mix_color, parse_css_color};
use super::super::common::{Align, Fill};
use super::super::component::{Circle, Line, RawPath, Rect, Text};
use super::super::error::Result;
use super::super::font::measure_text_width_family;
use super::super::layout::{
    EdgeRouting, LayeredEdgeInput, LayeredGraph, LayeredNodeInput, LayeredSubgraphInput,
    LayoutDirection, SubgraphBox, force, sugiyama,
};
use super::super::theme::Theme;
use super::super::util::{Point, write_float};
use super::DotChart;
use super::parser::{
    AttrMap, DotCluster, DotGraph, DotNode, DotVal, RankKind, decode_html_entities, is_compass_pt,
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

#[derive(Clone, Debug)]
struct TextLine {
    text: String,
    align: Align,
    bold: bool,
    italic: bool,
    font_size: Option<f32>,
    color: Option<Color>,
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
    content: LabelContent,
    ports: HashMap<String, RelRect>,
    link_url: Option<String>,
    link_target: Option<String>,
    tooltip: Option<String>,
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

fn parse_shape(raw: Option<&str>) -> (ShapeKind, bool) {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return (ShapeKind::Ellipse, false);
    };
    match s.to_ascii_lowercase().as_str() {
        "ellipse" | "oval" => (ShapeKind::Ellipse, false),
        "box" | "rect" | "rectangle" | "square" => (ShapeKind::Box, false),
        "msquare" => (ShapeKind::Box, true),
        "circle" => (ShapeKind::Circle, false),
        "doublecircle" => (ShapeKind::DoubleCircle, false),
        "point" => (ShapeKind::Point, false),
        "plaintext" | "plain" | "none" => (ShapeKind::PlainText, false),
        "diamond" | "mdiamond" => (ShapeKind::Diamond, s.eq_ignore_ascii_case("mdiamond")),
        "hexagon" => (ShapeKind::Hexagon, false),
        "octagon" => (ShapeKind::Octagon, false),
        "parallelogram" => (ShapeKind::Parallelogram, false),
        "trapezium" | "house" => (ShapeKind::Trapezium, false),
        "invtrapezium" | "invhouse" => (ShapeKind::InvTrapezium, false),
        "triangle" => (ShapeKind::Triangle, false),
        "invtriangle" => (ShapeKind::InvTriangle, false),
        "cylinder" => (ShapeKind::Cylinder, false),
        "note" => (ShapeKind::Note, false),
        "folder" => (ShapeKind::Folder, false),
        "tab" => (ShapeKind::Tab, false),
        "component" => (ShapeKind::Component, false),
        "cds" | "rarrow" | "rpromoter" => (ShapeKind::RightArrow, false),
        "larrow" | "lpromoter" => (ShapeKind::LeftArrow, false),
        "record" => (ShapeKind::Record, false),
        "mrecord" => (ShapeKind::Record, true),
        _ => (ShapeKind::Box, false),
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
                return vec![TextLine {
                    text: s,
                    align: Align::Center,
                    bold: false,
                    italic: false,
                    font_size: None,
                    color: None,
                }];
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
                            lines.push(TextLine {
                                text: std::mem::take(&mut buf),
                                align: Align::Center,
                                bold: false,
                                italic: false,
                                font_size: None,
                                color: None,
                            });
                            ended_with_sep = true;
                        }
                        Some('l') => {
                            chars.next();
                            lines.push(TextLine {
                                text: std::mem::take(&mut buf),
                                align: Align::Left,
                                bold: false,
                                italic: false,
                                font_size: None,
                                color: None,
                            });
                            ended_with_sep = true;
                        }
                        Some('r') => {
                            chars.next();
                            lines.push(TextLine {
                                text: std::mem::take(&mut buf),
                                align: Align::Right,
                                bold: false,
                                italic: false,
                                font_size: None,
                                color: None,
                            });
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
                    lines.push(TextLine {
                        text: std::mem::take(&mut buf),
                        align: Align::Center,
                        bold: false,
                        italic: false,
                        font_size: None,
                        color: None,
                    });
                    ended_with_sep = true;
                } else {
                    buf.push(c);
                }
            }
            if !buf.is_empty() || !ended_with_sep {
                lines.push(TextLine {
                    text: buf,
                    align: Align::Center,
                    bold: false,
                    italic: false,
                    font_size: None,
                    color: None,
                });
            }
            if lines.is_empty() {
                lines.push(TextLine {
                    text: String::new(),
                    align: Align::Center,
                    bold: false,
                    italic: false,
                    font_size: None,
                    color: None,
                });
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

fn parse_inline_html_lines(html: &str) -> Vec<TextLine> {
    let mut lines: Vec<TextLine> = Vec::new();
    let mut current_buf = String::new();
    let mut bold_depth = 0usize;
    let mut italic_depth = 0usize;
    let mut font_stack: Vec<(Option<f32>, Option<Color>)> = Vec::new();
    let mut cur_align = Align::Center;
    let mut line_bold = false;
    let mut line_italic = false;
    let mut line_fs = None;
    let mut line_color = None;

    let mut i = 0usize;
    while i < html.len() {
        let rest = &html[i..];
        if let Some(lt) = rest.find('<') {
            let chunk = &rest[..lt];
            if !chunk.is_empty() {
                let decoded = decode_html_entities(chunk);
                if !decoded.is_empty() {
                    if current_buf.is_empty() {
                        line_bold = bold_depth > 0;
                        line_italic = italic_depth > 0;
                        if let Some((fs, col)) = font_stack.last() {
                            line_fs = *fs;
                            line_color = *col;
                        }
                    }
                    current_buf.push_str(&decoded);
                }
            }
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
                match name {
                    "br" => {
                        let tag_attrs = parse_tag_attrs(tag);
                        let br_align = match tag_attrs.get("align").map(String::as_str) {
                            Some("left") => Align::Left,
                            Some("right") => Align::Right,
                            _ => cur_align,
                        };
                        lines.push(TextLine {
                            text: current_buf.trim().to_string(),
                            align: br_align,
                            bold: line_bold || bold_depth > 0,
                            italic: line_italic || italic_depth > 0,
                            font_size: line_fs,
                            color: line_color,
                        });
                        current_buf.clear();
                        cur_align = Align::Center;
                    }
                    "b" => {
                        if closing {
                            bold_depth = bold_depth.saturating_sub(1);
                        } else {
                            bold_depth += 1;
                            line_bold = true;
                        }
                    }
                    "i" => {
                        if closing {
                            italic_depth = italic_depth.saturating_sub(1);
                        } else {
                            italic_depth += 1;
                            line_italic = true;
                        }
                    }
                    "font" => {
                        if closing {
                            font_stack.pop();
                        } else {
                            let attrs = parse_tag_attrs(tag);
                            let fs = attrs
                                .get("point-size")
                                .and_then(|v| v.parse::<f32>().ok())
                                .filter(|v| v.is_finite() && *v > 0.0);
                            let col = attrs.get("color").and_then(|v| resolve_dot_color(v));
                            let top = font_stack.last().copied().unwrap_or((None, None));
                            let entry = (fs.or(top.0), col.or(top.1));
                            font_stack.push(entry);
                            if current_buf.is_empty() {
                                line_fs = entry.0;
                                line_color = entry.1;
                            }
                        }
                    }
                    _ => {}
                }
                i += lt + 1 + gt + 1;
            } else {
                current_buf.push_str(&decode_html_entities(&rest[lt..]));
                break;
            }
        } else {
            let decoded = decode_html_entities(rest);
            if !decoded.trim().is_empty() && current_buf.is_empty() {
                line_bold = bold_depth > 0;
                line_italic = italic_depth > 0;
                if let Some((fs, col)) = font_stack.last() {
                    line_fs = *fs;
                    line_color = *col;
                }
            }
            current_buf.push_str(&decoded);
            break;
        }
    }

    let trimmed = current_buf.trim().to_string();
    if !trimmed.is_empty() || lines.is_empty() {
        lines.push(TextLine {
            text: trimmed,
            align: cur_align,
            bold: line_bold || bold_depth > 0,
            italic: line_italic || italic_depth > 0,
            font_size: line_fs,
            color: line_color,
        });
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

fn parse_record_label(
    raw: &str,
    root_horizontal: bool,
    node_id: &str,
    graph_name: Option<&str>,
) -> RecordCell {
    fn parse_group(
        chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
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
                children.push(parse_group(chars, !horizontal, node_id, graph_name));
                while chars.peek().is_some_and(|c| c.is_whitespace()) {
                    chars.next();
                }
                if matches!(chars.peek(), Some('}')) {
                    chars.next();
                }
            } else {
                let mut leaf_raw = String::new();
                while let Some(&c) = chars.peek() {
                    if c == '\\' {
                        chars.next();
                        if let Some(esc) = chars.next() {
                            match esc {
                                '|' | '{' | '}' | '<' | '>' => leaf_raw.push(esc),
                                'n' | 'l' | 'r' | 't' | '\\' | '"' => {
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
                let trimmed = leaf_raw.trim();
                let (port, body) = if trimmed.starts_with('<')
                    && let Some(end) = trimmed.find('>')
                {
                    let p = trimmed[1..end].trim().to_string();
                    let rest = trimmed[end + 1..].trim();
                    ((!p.is_empty()).then_some(p), rest)
                } else {
                    (None, trimmed)
                };
                let val = DotVal::Text {
                    raw: body.to_string(),
                    quoted: true,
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

    let mut chars = raw.chars().peekable();
    parse_group(&mut chars, root_horizontal, node_id, graph_name)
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

fn measure_text_lines(lines: &[TextLine], font_family: &str, base_size: f32) -> (f32, f32) {
    let mut max_w = 0.0_f32;
    let mut total_h = 0.0_f32;
    for l in lines {
        let fs = l.font_size.unwrap_or(base_size);
        let w = if l.text.is_empty() {
            0.0
        } else {
            measure_text_width_family(font_family, fs, &l.text)
                .map(|b| b.width())
                .unwrap_or_else(|_| l.text.len() as f32 * fs * 0.56)
        };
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
) -> NodeVisual {
    let style = parse_style_flags(attr_str(&node.attrs, "style"));
    let (mut shape, mut is_rounded) = parse_shape(attr_str(&node.attrs, "shape"));
    if style.rounded {
        is_rounded = true;
    }
    let mut style = style;
    style.rounded = is_rounded;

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
        let mut root = parse_record_label(
            &label_val.as_plain(),
            root_horiz,
            &node.id,
            graph.name.as_deref(),
        );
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
            ShapeKind::Diamond => (
                (tw + th * 1.25 + pad_x * 2.0).max(60.0),
                (th * 1.9 + pad_y * 2.0).max(46.0),
            ),
            ShapeKind::Hexagon | ShapeKind::Octagon => {
                ((tw + 32.0 + pad_x).max(64.0), (th + pad_y * 2.2).max(36.0))
            }
            ShapeKind::Parallelogram | ShapeKind::Trapezium | ShapeKind::InvTrapezium => {
                ((tw + 30.0 + pad_x).max(64.0), (th + pad_y * 2.0).max(36.0))
            }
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
        content,
        ports,
        link_url,
        link_target,
        tooltip,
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
    let mut visuals: Vec<NodeVisual> = graph
        .nodes
        .iter()
        .map(|n| build_node_visual(n, graph, &palette, &font_family, rankdir))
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

    let (diagram_w, diagram_h, cluster_boxes, routed_by_edge_idx) = if graph.nodes.is_empty() {
        (
            160.0_f32,
            96.0_f32,
            vec![SubgraphBox::default(); graph.clusters.len()],
            Vec::new(),
        )
    } else if uses_layered_layout(graph) {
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
        apply_layout_force(graph, &mut visuals, node_sep_extra, &font_family)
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

    let offset_x = chart.base.margin.left + (inner_w - diagram_w) * 0.5;
    let offset_y = chart.base.margin.top + header_h + top_graph_label_h;

    for v in &mut visuals {
        v.cx += offset_x;
        v.cy += offset_y;
    }

    let (mut canvas, _, _) = create_scaled_diagram_canvas(&chart.base, content_w, content_h);
    let canvas_bg = if chart.has_custom_background() {
        chart.base.background_color
    } else if let Some(bg) = dot_bg {
        bg
    } else {
        theme.background_color
    };
    if !canvas_bg.is_transparent() {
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
            offset_y + diagram_h + 4.0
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
        offset_x,
        offset_y,
        &palette,
        &font_family,
        chart.allow_links,
    );

    // 2. Draw edges behind nodes
    if !hide_edges {
        draw_edges(
            &mut canvas,
            graph,
            &visuals,
            &routed_by_edge_idx,
            offset_x,
            offset_y,
            &splines_attr,
            &palette,
            &font_family,
            chart.allow_links,
        );
    }

    // 3. Draw nodes on top
    for v in &visuals {
        if v.style.invis {
            continue;
        }
        draw_node(&mut canvas, v, chart.allow_links);
    }

    Ok((canvas.svg()?, content_w, content_h))
}

fn graph_label_w(lines: &[TextLine], font_family: &str, fs: f32) -> f32 {
    measure_text_lines(lines, font_family, fs).0
}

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
) -> (f32, f32, Vec<SubgraphBox>, Vec<Option<Vec<Point>>>) {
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
            ),
            diamond_ports: v.shape == ShapeKind::Diamond,
        })
        .collect();

    let mut layered_edges = Vec::new();
    let mut edge_to_layered: Vec<Option<usize>> = vec![None; graph.edges.len()];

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
        let idx = layered_edges.len();
        layered_edges.push(LayeredEdgeInput {
            from: e.from,
            to: e.to,
            has_label,
            label_size,
            min_len,
            hidden: false,
        });
        edge_to_layered[ei] = Some(idx);
    }

    let mut same_rank_groups: Vec<Vec<usize>> = Vec::new();
    let mut min_group = Vec::new();
    let mut max_group = Vec::new();
    for rg in &graph.rank_groups {
        match rg.kind {
            RankKind::Same => {
                if rg.node_indices.len() >= 2 {
                    same_rank_groups.push(rg.node_indices.clone());
                }
            }
            RankKind::Min | RankKind::Source => {
                for &idx in &rg.node_indices {
                    if !min_group.contains(&idx) {
                        min_group.push(idx);
                    }
                }
            }
            RankKind::Max | RankKind::Sink => {
                for &idx in &rg.node_indices {
                    if !max_group.contains(&idx) {
                        max_group.push(idx);
                    }
                }
            }
        }
    }
    if min_group.len() >= 2 {
        same_rank_groups.push(min_group);
    }
    if max_group.len() >= 2 {
        same_rank_groups.push(max_group);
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
            routed_by_edge_idx[ei] = Some(layout.edges[li].waypoints.clone());
        }
    }

    (
        layout.width,
        layout.height,
        layout.subgraphs,
        routed_by_edge_idx,
    )
}

fn apply_layout_force(
    graph: &DotGraph,
    visuals: &mut [NodeVisual],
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
    let node_sep = (DEFAULT_NODE_SEP + node_sep_extra).max(16.0);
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
            let top_pad = if label_lines.is_empty() {
                pad
            } else {
                let fs = attr_f32(&c.attrs, "fontsize").unwrap_or(CLUSTER_FONT_SIZE);
                let (_, th) = measure_text_lines(&label_lines, font_family, fs);
                th + 18.0
            };
            cluster_boxes[cid] = SubgraphBox {
                x: min_x - pad,
                y: min_y - top_pad,
                width: (max_x - min_x) + pad * 2.0,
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

#[allow(clippy::too_many_arguments)]
fn draw_clusters(
    canvas: &mut Canvas,
    clusters: &[DotCluster],
    boxes: &[SubgraphBox],
    offset_x: f32,
    offset_y: f32,
    palette: &DotPalette,
    base_font_family: &str,
    allow_links: bool,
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
        if let Some(url) = &link_url {
            let target = attr_plain(&cluster.attrs, "target").filter(|s| !s.trim().is_empty());
            let tooltip = attr_plain(&cluster.attrs, "tooltip").filter(|s| !s.trim().is_empty());
            canvas.push_link_open(url.clone(), target, tooltip);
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

        if let Some(label_val) = cluster.attrs.get("label") {
            let lines = parse_plain_lines(label_val, None, None);
            if !lines.is_empty() {
                let font_family = attr_plain(&cluster.attrs, "fontname")
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| base_font_family.to_string());
                let fs = attr_f32(&cluster.attrs, "fontsize")
                    .unwrap_or(CLUSTER_FONT_SIZE)
                    .clamp(7.0, 32.0);
                let eff_bg = if fill.is_transparent() {
                    palette.opaque_bg
                } else {
                    fill
                };
                let fg = attr_str(&cluster.attrs, "fontcolor")
                    .and_then(resolve_dot_color)
                    .unwrap_or_else(|| ensure_readable_text(eff_bg, palette.cluster_text));
                let (tw, th) = measure_text_lines(&lines, &font_family, fs);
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
                draw_lines_centered(canvas, &lines, label_x, label_y, tw, &font_family, fs, fg);
            }
        }

        if link_url.is_some() {
            canvas.push_link_close();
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

#[allow(clippy::too_many_arguments)]
fn draw_edges(
    canvas: &mut Canvas,
    graph: &DotGraph,
    visuals: &[NodeVisual],
    routed_by_edge_idx: &[Option<Vec<Point>>],
    offset_x: f32,
    offset_y: f32,
    splines_attr: &str,
    palette: &DotPalette,
    base_font_family: &str,
    allow_links: bool,
) {
    let is_ortho = splines_attr == "ortho";
    let force_straight = matches!(splines_attr, "false" | "line");
    let no_curve = is_ortho || force_straight || splines_attr == "polyline";

    // Track parallel edges between identical node pairs so overlapping lines
    // receive symmetric curve separation.
    let mut pair_totals: HashMap<(usize, usize), usize> = HashMap::new();
    for e in &graph.edges {
        if e.from != e.to {
            let key = (e.from.min(e.to), e.from.max(e.to));
            *pair_totals.entry(key).or_default() += 1;
        }
    }
    let mut pair_seen: HashMap<(usize, usize), usize> = HashMap::new();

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
        let pair_key = (edge.from.min(edge.to), edge.from.max(edge.to));
        let slot = *pair_seen.get(&pair_key).unwrap_or(&0);
        pair_seen.insert(pair_key, slot + 1);
        let total_same_pair = *pair_totals.get(&pair_key).unwrap_or(&1);

        let sugiyama_wps = routed_by_edge_idx.get(ei).and_then(Option::as_ref);
        let has_sugiyama_route = sugiyama_wps.is_some_and(|wps| !wps.is_empty());

        let mut pts: Vec<Point> = if let Some(wps) = sugiyama_wps
            && !wps.is_empty()
        {
            wps.iter()
                .map(|p| Point {
                    x: p.x + offset_x,
                    y: p.y + offset_y,
                })
                .collect()
        } else if is_self_loop {
            let rx = (src_v.width * 0.5 + 24.0).max(32.0);
            let ry = (src_v.height * 0.5 + 18.0).max(24.0);
            vec![
                Point {
                    x: src_v.cx + src_v.width * 0.35,
                    y: src_v.cy - src_v.height * 0.4,
                },
                Point {
                    x: src_v.cx + rx,
                    y: src_v.cy - ry,
                },
                Point {
                    x: src_v.cx + rx,
                    y: src_v.cy + ry,
                },
                Point {
                    x: src_v.cx + src_v.width * 0.35,
                    y: src_v.cy + src_v.height * 0.4,
                },
            ]
        } else {
            vec![
                Point {
                    x: src_v.cx,
                    y: src_v.cy,
                },
                Point {
                    x: dst_v.cx,
                    y: dst_v.cy,
                },
            ]
        };

        // Add subtle perpendicular bow for parallel edges, or bend an unrouted
        // `constraint=false` edge cleanly around any intermediate node it hits.
        if !is_self_loop
            && !no_curve
            && total_same_pair > 1
            && (!has_sugiyama_route || pts.len() <= 2)
        {
            let dx = dst_v.cx - src_v.cx;
            let dy = dst_v.cy - src_v.cy;
            let len = dx.hypot(dy).max(1.0);
            let nx = -dy / len;
            let ny = dx / len;
            let centered = slot as f32 - (total_same_pair as f32 - 1.0) * 0.5;
            let sign = if edge.from <= edge.to { 1.0 } else { -1.0 };
            let offset = centered * 24.0 * sign;
            if offset.abs() > 0.5 {
                let mid = Point {
                    x: (src_v.cx + dst_v.cx) * 0.5 + nx * offset,
                    y: (src_v.cy + dst_v.cy) * 0.5 + ny * offset,
                };
                pts = vec![pts[0], mid, *pts.last().unwrap()];
            }
        } else if !is_self_loop && !has_sugiyama_route && !no_curve && pts.len() == 2 {
            let p0 = pts[0];
            let p1 = pts[1];
            let dx = p1.x - p0.x;
            let dy = p1.y - p0.y;
            let len_sq = dx * dx + dy * dy;
            if len_sq > 1.0 {
                let len = len_sq.sqrt();
                let nx = -dy / len;
                let ny = dx / len;
                let mut best_push = 0.0_f32;
                for (vi, v) in visuals.iter().enumerate() {
                    if vi == edge.from || vi == edge.to || v.style.invis {
                        continue;
                    }
                    let t = (((v.cx - p0.x) * dx + (v.cy - p0.y) * dy) / len_sq).clamp(0.0, 1.0);
                    let px = p0.x + dx * t;
                    let py = p0.y + dy * t;
                    let hw = v.width * 0.5 + 10.0;
                    let hh = v.height * 0.5 + 10.0;
                    if (px - v.cx).abs() < hw && (py - v.cy).abs() < hh {
                        let signed_dist = (v.cx - p0.x) * nx + (v.cy - p0.y) * ny;
                        let clear = (v.width.max(v.height) * 0.5 + 28.0) - signed_dist.abs();
                        let push = if signed_dist >= 0.0 { -clear } else { clear };
                        if push.abs() > best_push.abs() {
                            best_push = push;
                        }
                    }
                }
                if best_push.abs() > 1.0 {
                    pts = vec![
                        p0,
                        Point {
                            x: (p0.x + p1.x) * 0.5 + nx * best_push * 1.6,
                            y: (p0.y + p1.y) * 0.5 + ny * best_push * 1.6,
                        },
                        p1,
                    ];
                }
            }
        } else if force_straight && !is_self_loop && pts.len() > 2 {
            pts = vec![pts[0], *pts.last().unwrap()];
        }

        // Clip endpoints onto exact node shapes or port rectangles (for ortho
        // Sugiyama edges without explicit port/compass, preserve aligned stubs).
        if !is_self_loop && pts.len() >= 2 {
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
        let d = build_edge_svg_path(&pts, curved);

        let link_url = attr_plain(&edge.attrs, "url")
            .or_else(|| attr_plain(&edge.attrs, "href"))
            .map(|s| s.trim().to_string())
            .filter(|s| allow_links && is_safe_link_url(s));
        if let Some(url) = &link_url {
            let target = attr_plain(&edge.attrs, "target").filter(|s| !s.trim().is_empty());
            let tooltip = attr_plain(&edge.attrs, "tooltip").filter(|s| !s.trim().is_empty());
            canvas.push_link_open(url.clone(), target, tooltip);
        }

        canvas.raw_path(RawPath {
            d,
            fill: None,
            stroke: Some(stroke),
            stroke_width: stroke_w,
            stroke_dash_array: dash.map(str::to_string),
            stroke_linecap: Some("round"),
            stroke_linejoin: Some("round"),
            offset: (0.0, 0.0),
        });

        if pts.len() >= 2 {
            if draw_head && arrowhead != "none" {
                let tip = pts[pts.len() - 1];
                let tail = pts[pts.len() - 2];
                draw_arrowhead(
                    canvas,
                    tail,
                    tip,
                    &arrowhead,
                    arrow_scale,
                    stroke,
                    stroke_w,
                    palette.opaque_bg,
                );
            }
            if draw_tail && arrowtail != "none" {
                let tip = pts[0];
                let next = pts[1];
                draw_arrowhead(
                    canvas,
                    next,
                    tip,
                    &arrowtail,
                    arrow_scale,
                    stroke,
                    stroke_w,
                    palette.opaque_bg,
                );
            }
        }

        let font_family = attr_plain(&edge.attrs, "fontname")
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| base_font_family.to_string());
        let fs = attr_f32(&edge.attrs, "fontsize")
            .unwrap_or(EDGE_FONT_SIZE)
            .clamp(7.0, 28.0);
        let fg = attr_str(&edge.attrs, "fontcolor")
            .and_then(resolve_dot_color)
            .unwrap_or(palette.edge_text);

        let main_label = edge.attrs.get("label").or_else(|| edge.attrs.get("xlabel"));
        if let Some(val) = main_label {
            let lines = parse_plain_lines(val, None, graph.name.as_deref());
            if !lines.is_empty() && pts.len() >= 2 {
                let (mid, normal) = path_midpoint_and_normal(&pts);
                let pos = if is_self_loop {
                    Point {
                        x: mid.x + 14.0,
                        y: mid.y,
                    }
                } else if total_same_pair > 1 {
                    mid
                } else {
                    Point {
                        x: mid.x + normal.x * 0.0,
                        y: mid.y + normal.y * 0.0,
                    }
                };
                draw_label_pill(
                    canvas,
                    &lines,
                    pos.x,
                    pos.y,
                    &font_family,
                    fs,
                    fg,
                    palette.label_pill_bg,
                );
            }
        }

        if let Some(hval) = edge.attrs.get("headlabel") {
            let lines = parse_plain_lines(hval, None, graph.name.as_deref());
            if !lines.is_empty() && pts.len() >= 2 {
                let (px, py) = end_label_pos(pts[pts.len() - 2], pts[pts.len() - 1], 18.0, 12.0);
                draw_label_pill(
                    canvas,
                    &lines,
                    px,
                    py,
                    &font_family,
                    (fs - 1.0).max(8.0),
                    fg,
                    palette.label_pill_bg,
                );
            }
        }
        if let Some(tval) = edge.attrs.get("taillabel") {
            let lines = parse_plain_lines(tval, None, graph.name.as_deref());
            if !lines.is_empty() && pts.len() >= 2 {
                let (px, py) = end_label_pos(pts[1], pts[0], 18.0, -12.0);
                draw_label_pill(
                    canvas,
                    &lines,
                    px,
                    py,
                    &font_family,
                    (fs - 1.0).max(8.0),
                    fg,
                    palette.label_pill_bg,
                );
            }
        }

        if link_url.is_some() {
            canvas.push_link_close();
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

fn path_midpoint_and_normal(pts: &[Point]) -> (Point, Point) {
    let mut total_len = 0.0_f32;
    let mut seg_lens = Vec::with_capacity(pts.len().saturating_sub(1));
    for pair in pts.windows(2) {
        let l = (pair[1].x - pair[0].x).hypot(pair[1].y - pair[0].y);
        seg_lens.push(l);
        total_len += l;
    }
    let half = total_len * 0.5;
    let mut acc = 0.0_f32;
    for (idx, pair) in pts.windows(2).enumerate() {
        let l = seg_lens[idx];
        if acc + l >= half || idx + 1 == seg_lens.len() {
            let t = if l > 1e-4 { (half - acc) / l } else { 0.5 };
            let mid = Point {
                x: pair[0].x + (pair[1].x - pair[0].x) * t,
                y: pair[0].y + (pair[1].y - pair[0].y) * t,
            };
            let len = l.max(1.0);
            let normal = Point {
                x: -(pair[1].y - pair[0].y) / len,
                y: (pair[1].x - pair[0].x) / len,
            };
            return (mid, normal);
        }
        acc += l;
    }
    (pts[0], Point { x: 0.0, y: -1.0 })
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

#[allow(clippy::too_many_arguments)]
fn draw_label_pill(
    canvas: &mut Canvas,
    lines: &[TextLine],
    cx: f32,
    cy: f32,
    font_family: &str,
    fs: f32,
    fg: Color,
    pill_bg: Color,
) {
    let (tw, th) = measure_text_lines(lines, font_family, fs);
    let pad_x = 5.0;
    let pad_y = 2.0;
    let rw = tw + pad_x * 2.0;
    let rh = th + pad_y * 2.0;
    canvas.rect(Rect {
        fill: Some(Fill::Solid(pill_bg)),
        left: cx - rw * 0.5,
        top: cy - rh * 0.5,
        width: rw,
        height: rh,
        rx: Some(4.0),
        ry: Some(4.0),
        ..Default::default()
    });
    draw_lines_centered(canvas, lines, cx, cy - th * 0.5, tw, font_family, fs, fg);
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
        let fs = l.font_size.unwrap_or(base_fs);
        let line_h = fs * 1.28;
        let (x, anchor) = match l.align {
            Align::Left => (cx - box_w * 0.5, Some("start")),
            Align::Right => (cx + box_w * 0.5, Some("end")),
            Align::Center => (cx, Some("middle")),
        };
        if !l.text.is_empty() {
            canvas.text_unmeasured(Text {
                text: l.text.clone(),
                font_family: Some(font_family.to_string()),
                font_size: Some(fs),
                font_color: Some(l.color.unwrap_or(default_fg)),
                font_weight: l.bold.then(|| "bold".to_string()),
                font_style: l.italic.then(|| "italic".to_string()),
                x: Some(x),
                y: Some(y + line_h * 0.5),
                text_anchor: anchor.map(str::to_string),
                dominant_baseline: Some("central".to_string()),
                ..Default::default()
            });
        }
        y += line_h;
    }
}

fn draw_node(canvas: &mut Canvas, v: &NodeVisual, allow_links: bool) {
    let link_url = v
        .link_url
        .as_deref()
        .filter(|url| allow_links && is_safe_link_url(url));
    if let Some(url) = link_url {
        canvas.push_link_open(url.to_string(), v.link_target.clone(), v.tooltip.clone());
    }

    let x = v.cx - v.width * 0.5;
    let y = v.cy - v.height * 0.5;
    let dash = dash_array_for_style(&v.style);

    match &v.content {
        LabelContent::HtmlTable(tbl) => {
            draw_html_table(canvas, v, tbl, dash);
        }
        LabelContent::Record(root) => {
            draw_record_node(canvas, v, root, dash);
        }
        LabelContent::Plain(lines) => {
            draw_node_shape(canvas, v, x, y, v.width, v.height, dash);
            if v.shape != ShapeKind::Point && !lines.is_empty() {
                let (tw, th) = measure_text_lines(lines, &v.font_family, v.font_size);
                let text_top = if v.shape == ShapeKind::Cylinder {
                    v.cy - th * 0.5 + 4.0
                } else {
                    v.cy - th * 0.5
                };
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
) {
    let mut d = String::new();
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
    canvas.raw_path(RawPath {
        d,
        fill,
        stroke,
        stroke_width,
        stroke_dash_array: dash.map(str::to_string),
        stroke_linecap: None,
        stroke_linejoin: None,
        offset: (0.0, 0.0),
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
        }
        ShapeKind::Cylinder => {
            let cap_ry = (h * 0.14).clamp(5.0, 10.0);
            let rx = w * 0.5;
            let body_top = y + cap_ry;
            let body_bot = y + h - cap_ry;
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
            });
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
        ShapeKind::Folder | ShapeKind::Tab => {
            let tab_w = (w * 0.34).min(36.0);
            let tab_h = 7.0;
            draw_polygon_path(
                canvas,
                &[
                    Point { x, y },
                    Point { x: x + tab_w, y },
                    Point {
                        x: x + tab_w + 5.0,
                        y: y + tab_h,
                    },
                    Point {
                        x: x + w,
                        y: y + tab_h,
                    },
                    Point { x: x + w, y: y + h },
                    Point { x, y: y + h },
                ],
                v.fill,
                v.stroke,
                v.stroke_width,
                dash,
            );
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
        draw_lines_centered(
            canvas,
            &cell.lines,
            cell_cx,
            cell_cy - th * 0.5,
            tw,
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

fn draw_html_table(canvas: &mut Canvas, v: &NodeVisual, tbl: &HtmlTableSpec, dash: Option<&str>) {
    let x = v.cx - v.width * 0.5;
    let y = v.cy - v.height * 0.5;
    let tbl_fill = tbl.table_bgcolor.or(v.fill);
    let tbl_stroke = if tbl.border > 0.0 {
        tbl.border_color.or(v.stroke)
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

    for c in &tbl.cells {
        let cx = v.cx + c.rel_x;
        let cy = v.cy + c.rel_y;
        let cell_border_w = c.border.unwrap_or(tbl.cellborder);
        let cell_stroke = if cell_border_w > 0.0 {
            c.border_color.or(tbl.border_color).or(v.stroke)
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
            .or(tbl_fill)
            .filter(|col| !col.is_transparent())
            .unwrap_or((255, 255, 255).into());
        let fg = if cell_fill.is_some() {
            ensure_readable_text(eff_bg, v.font_color)
        } else {
            v.font_color
        };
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
