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

//! Pure-Rust D2 diagram renderer backed by [`sugiyama`](super::super::layout::sugiyama)
//! and shared [`diagram`](super::super::diagram) primitives.

use std::collections::{HashMap, HashSet};

use super::super::base::is_safe_link_url;
use super::super::canvas::Canvas;
use super::super::color::{Color, ensure_readable_text, mix_color};
use super::super::common::AnimationConfig;
use super::super::component::{Circle, Line, Polygon, RawPath, Rect, TextSpan};
use super::super::diagram::draw::{
    EdgeEnd, EdgeMarker, NodeShape, attach_edge_ends, build_routed_path, clip_point_to_rect,
    draw_cardinality_label, draw_edge_label, draw_edge_marker,
};
use super::super::diagram::style::{
    DiagramPalette, EDGE_STROKE_WIDTH, NODE_STROKE_WIDTH, SUBGRAPH_RADIUS, SUBGRAPH_STROKE_WIDTH,
};
use super::super::diagram::text::{FormattedLine, FormattedText, draw_multiline_text_styled};
use super::super::diagram::{ClickLink, DiagramRenderContext};
use super::super::error::Result;
use super::super::font::measure_text_width_family;
use super::super::layout::{
    EdgeRouting, LayeredEdgeInput, LayeredGraph, LayeredNodeInput, LayeredSubgraphInput,
    LayoutDirection, NoteSide, sugiyama,
};
use super::super::theme::Theme;
use super::super::util::{Box as MarginBox, Point, format_float, write_float};
use super::D2Chart;
use super::parser::{
    D2ArrowShape, D2EdgeOp, D2Endpoint, D2Graph, D2Near, D2Node, D2Shape, D2Style, NearPosition,
    TextTransform,
};

const BASE_FONT_SIZE: f32 = 14.0;
const EDGE_FONT_SIZE: f32 = 12.0;
const CONTAINER_FONT_SIZE: f32 = 12.5;
const CODE_FONT_SIZE: f32 = 12.0;
const TABLE_HEADER_H: f32 = 30.0;
const TABLE_ROW_H: f32 = 24.0;
const CLASS_ROW_H: f32 = 20.0;

fn apply_opacity(c: Color, opacity: Option<f32>) -> Color {
    match opacity {
        Some(op) => {
            let a = (c.a as f32 * op.clamp(0.0, 1.0)).round().clamp(0.0, 255.0) as u8;
            c.with_alpha(a)
        }
        None => c,
    }
}

fn transform_text(raw: &str, tr: Option<TextTransform>) -> String {
    match tr {
        None => raw.to_string(),
        Some(TextTransform::Uppercase) => raw.to_uppercase(),
        Some(TextTransform::Lowercase) => raw.to_lowercase(),
        Some(TextTransform::Capitalize) => raw
            .split_inclusive(char::is_whitespace)
            .map(|word| {
                let mut chars = word.chars();
                match chars.next() {
                    Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                    None => String::new(),
                }
            })
            .collect(),
    }
}

fn measure_str_w(font_family: &str, font_size: f32, s: &str) -> f32 {
    if s.is_empty() {
        return 0.0;
    }
    measure_text_width_family(font_family, font_size, s)
        .map(|b| b.width())
        .unwrap_or_else(|_| s.chars().count() as f32 * font_size * 0.6)
}

fn parse_md_inline_spans(raw: &str) -> (Vec<TextSpan>, bool, bool) {
    // Strip inline code backticks cleanly while parsing **bold** and *italic*.
    let stripped = raw.replace('`', "");
    let chars: Vec<char> = stripped.chars().collect();
    let n = chars.len();
    let mut spans: Vec<TextSpan> = Vec::new();
    let mut plain = String::new();
    let mut i = 0;

    let push_span = |spans: &mut Vec<TextSpan>, text: &str, bold: bool, italic: bool| {
        if text.is_empty() {
            return;
        }
        if let Some(last) = spans.last_mut()
            && last.bold == bold
            && last.italic == italic
        {
            last.text.push_str(text);
            return;
        }
        spans.push(TextSpan {
            text: text.to_string(),
            bold,
            italic,
        });
    };

    let find_close = |start: usize, delim: char, count: usize| -> Option<usize> {
        let mut j = start;
        while j + count <= n {
            if (0..count).all(|k| chars[j + k] == delim) {
                if delim == '_' && count == 1 && j + 1 < n && chars[j + 1].is_alphanumeric() {
                    j += 1;
                    continue;
                }
                if j > start {
                    return Some(j);
                }
            }
            j += 1;
        }
        None
    };

    while i < n {
        let ch = chars[i];
        if ch == '*' || ch == '_' {
            let prev_alnum = i > 0 && chars[i - 1].is_alphanumeric();
            let mut matched = false;
            for (count, bold, italic) in [(3usize, true, true), (2, true, false), (1, false, true)]
            {
                if count == 1 && ch == '_' && prev_alnum {
                    continue;
                }
                if i + count < n
                    && (0..count).all(|k| chars[i + k] == ch)
                    && !chars[i + count].is_whitespace()
                    && let Some(end) = find_close(i + count, ch, count)
                {
                    push_span(&mut spans, &plain, false, false);
                    plain.clear();
                    let inner: String = chars[i + count..end].iter().collect();
                    push_span(&mut spans, &inner, bold, italic);
                    i = end + count;
                    matched = true;
                    break;
                }
            }
            if matched {
                continue;
            }
        }
        plain.push(ch);
        i += 1;
    }
    push_span(&mut spans, &plain, false, false);

    if spans.is_empty() {
        (Vec::new(), false, false)
    } else if spans.len() == 1 {
        let s = &spans[0];
        let b = s.bold;
        let it = s.italic;
        (Vec::new(), b, it)
    } else {
        (spans, false, false)
    }
}

fn measure_d2_text(
    raw: &str,
    is_markdown: bool,
    is_code: bool,
    style: &D2Style,
    font_family: &str,
    font_size: f32,
) -> FormattedText {
    let transformed = transform_text(raw, style.text_transform);
    let normalized = transformed.replace("\\n", "\n");
    let raw_lines: Vec<String> = if is_code {
        normalized
            .split('\n')
            .map(|l| l.trim_end_matches('\r').to_string())
            .collect()
    } else {
        normalized
            .split('\n')
            .map(|l| l.trim().to_string())
            .collect()
    };

    let line_height = (font_size * 1.35).ceil();
    let default_bold = style.bold.unwrap_or(false);
    let default_italic = style.italic.unwrap_or(false);
    let mut lines = Vec::with_capacity(raw_lines.len());
    let mut max_w = 0.0_f32;

    for raw_line in raw_lines {
        let (text_line, md_bold, md_italic, spans) = if is_markdown {
            let trimmed = raw_line.trim();
            if let Some(after_hashes) = strip_md_heading(trimmed) {
                let (sp, _, it) = parse_md_inline_spans(after_hashes);
                let plain = if sp.is_empty() {
                    after_hashes.replace('`', "")
                } else {
                    sp.iter().map(|s| s.text.as_str()).collect()
                };
                (plain, true, it, sp)
            } else if let Some(rest) = trimmed
                .strip_prefix("- ")
                .or_else(|| trimmed.strip_prefix("* "))
            {
                let bullet_text = format!("• {rest}");
                let (sp, b, it) = parse_md_inline_spans(&bullet_text);
                let plain = if sp.is_empty() {
                    bullet_text.replace('`', "")
                } else {
                    sp.iter().map(|s| s.text.as_str()).collect()
                };
                (plain, b, it, sp)
            } else {
                let (sp, b, it) = parse_md_inline_spans(trimmed);
                let plain = if sp.is_empty() {
                    trimmed.replace('`', "")
                } else {
                    sp.iter().map(|s| s.text.as_str()).collect()
                };
                (plain, b, it, sp)
            }
        } else {
            (raw_line, false, false, Vec::new())
        };

        let bold = default_bold || md_bold;
        let italic = default_italic || md_italic;
        let mut w = if !spans.is_empty() {
            spans
                .iter()
                .map(|sp| {
                    let sw = measure_str_w(font_family, font_size, &sp.text);
                    if sp.bold || bold { sw * 1.05 } else { sw }
                })
                .sum()
        } else {
            let sw = measure_str_w(font_family, font_size, &text_line);
            if bold { sw * 1.05 } else { sw }
        };
        if is_code {
            w = w.max(measure_str_w(font_family, font_size, &text_line) * 1.03);
        }
        max_w = max_w.max(w);
        lines.push(FormattedLine {
            text: text_line,
            bold,
            italic,
            spans,
        });
    }

    let height = if lines.is_empty() {
        0.0
    } else {
        lines.len() as f32 * line_height
    };
    FormattedText {
        lines,
        width: max_w,
        height,
        line_height,
    }
}

fn strip_md_heading(line: &str) -> Option<&str> {
    let hashes = line.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes) {
        let rest = &line[hashes..];
        if rest.starts_with(char::is_whitespace) {
            return Some(rest.trim());
        }
    }
    None
}

// ── Node Measurement ──────────────────────────────────────────────────────────

struct MeasuredSqlTable {
    title_ft: FormattedText,
    col_name_w: f32,
    col_type_w: f32,
    row_ys: HashMap<String, f32>,
}

struct MeasuredClassBox {
    title_ft: FormattedText,
    header_h: f32,
    fields_h: f32,
}

enum MeasuredBody {
    Standard {
        ft: FormattedText,
        font_family: String,
        font_size: f32,
    },
    SqlTable(MeasuredSqlTable),
    ClassBox(MeasuredClassBox),
}

struct MeasuredNode {
    width: f32,
    height: f32,
    body: MeasuredBody,
}

fn format_class_member_line(m: &super::parser::D2ClassMember) -> String {
    let mut s = String::new();
    if let Some(vis) = m.visibility {
        s.push(vis);
        s.push(' ');
    }
    s.push_str(&m.name);
    if !m.type_or_return.is_empty() {
        s.push_str(": ");
        s.push_str(&m.type_or_return);
    }
    s
}

fn measure_node(node: &D2Node, default_font: &str) -> MeasuredNode {
    let font_size = node.style.font_size.unwrap_or(match node.shape {
        D2Shape::Code => CODE_FONT_SIZE,
        _ => BASE_FONT_SIZE,
    });
    let eff_font = if node.style.mono_font || node.shape == D2Shape::Code || node.is_code_block {
        "monospace"
    } else {
        default_font
    };
    let display_label = node.label.as_deref().unwrap_or(&node.id);

    match node.shape {
        D2Shape::SqlTable => {
            let title_style = D2Style {
                bold: Some(true),
                ..node.style.clone()
            };
            let title_ft = measure_d2_text(
                display_label,
                false,
                false,
                &title_style,
                default_font,
                13.5,
            );
            let mut max_name_w = 0.0_f32;
            let mut max_type_w = 0.0_f32;
            let mut max_key_w = 0.0_f32;
            for col in &node.sql_columns {
                max_name_w = max_name_w.max(measure_str_w(default_font, 11.5, &col.name));
                max_type_w = max_type_w.max(measure_str_w(default_font, 11.0, &col.col_type));
                if !col.constraints.is_empty() {
                    let badge_txt: Vec<&str> =
                        col.constraints.iter().map(|c| c.short_label()).collect();
                    let kw = measure_str_w(default_font, 9.5, &badge_txt.join(",")) + 10.0;
                    max_key_w = max_key_w.max(kw);
                }
            }
            let pad_x = 12.0;
            let col_gap = 12.0;
            let mut row_w = max_name_w;
            if max_type_w > 0.0 {
                row_w += col_gap + max_type_w;
            }
            if max_key_w > 0.0 {
                row_w += col_gap + max_key_w;
            }
            let mut w = (row_w + pad_x * 2.0).max(title_ft.width + 28.0).max(132.0);
            let mut h = if node.sql_columns.is_empty() {
                44.0
            } else {
                TABLE_HEADER_H + node.sql_columns.len() as f32 * TABLE_ROW_H + 4.0
            };
            if let Some(ew) = node.explicit_width {
                w = w.max(ew);
            }
            if let Some(eh) = node.explicit_height {
                h = h.max(eh);
            }
            let mut row_ys = HashMap::new();
            for (i, col) in node.sql_columns.iter().enumerate() {
                let rel_y = -h * 0.5 + TABLE_HEADER_H + (i as f32 + 0.5) * TABLE_ROW_H;
                row_ys.insert(col.name.clone(), rel_y);
            }
            MeasuredNode {
                width: w,
                height: h,
                body: MeasuredBody::SqlTable(MeasuredSqlTable {
                    title_ft,
                    col_name_w: max_name_w,
                    col_type_w: max_type_w,
                    row_ys,
                }),
            }
        }
        D2Shape::Class => {
            let title_style = D2Style {
                bold: Some(true),
                ..node.style.clone()
            };
            let title_ft = measure_d2_text(
                display_label,
                false,
                false,
                &title_style,
                default_font,
                13.5,
            );
            let pad_x = 14.0;
            let mut max_w = title_ft.width + pad_x * 2.0;
            for m in node.class_fields.iter().chain(node.class_methods.iter()) {
                let line = format_class_member_line(m);
                max_w = max_w.max(measure_str_w(default_font, 11.5, &line) + pad_x * 2.0);
            }
            let mut w = max_w.max(120.0);
            let header_h = title_ft.height + 14.0;
            let fields_h = if node.class_fields.is_empty() {
                0.0
            } else {
                node.class_fields.len() as f32 * CLASS_ROW_H + 10.0
            };
            let methods_h = if node.class_methods.is_empty() {
                0.0
            } else {
                node.class_methods.len() as f32 * CLASS_ROW_H + 10.0
            };
            let mut h = (header_h + fields_h + methods_h).max(38.0);
            if let Some(ew) = node.explicit_width {
                w = w.max(ew);
            }
            if let Some(eh) = node.explicit_height {
                h = h.max(eh);
            }
            MeasuredNode {
                width: w,
                height: h,
                body: MeasuredBody::ClassBox(MeasuredClassBox {
                    title_ft,
                    header_h,
                    fields_h,
                }),
            }
        }
        _ => {
            let ft = measure_d2_text(
                display_label,
                node.is_markdown,
                node.is_code_block || node.shape == D2Shape::Code,
                &node.style,
                eff_font,
                font_size,
            );
            let tw = ft.width.max(18.0);
            let th = ft.height.max(18.0);
            let (mut w, mut h) = match node.shape {
                D2Shape::Rectangle => ((tw + 28.0).max(60.0), (th + 20.0).max(38.0)),
                D2Shape::Square => {
                    let side = (tw + 28.0).max(th + 24.0).max(52.0);
                    (side, side)
                }
                D2Shape::Circle => {
                    let side = tw.max(th) + 28.0;
                    let side = side.max(52.0);
                    (side, side)
                }
                D2Shape::Oval => ((tw * 1.35 + 28.0).max(74.0), (th * 1.45 + 24.0).max(44.0)),
                D2Shape::Diamond => ((tw * 1.55 + 34.0).max(68.0), (th * 1.55 + 30.0).max(56.0)),
                D2Shape::Hexagon => ((tw + 44.0).max(74.0), (th + 22.0).max(40.0)),
                D2Shape::Parallelogram => ((tw + 42.0).max(72.0), (th + 20.0).max(38.0)),
                D2Shape::Document => ((tw + 30.0).max(66.0), (th + 28.0).max(46.0)),
                D2Shape::Page => ((tw + 34.0).max(68.0), (th + 24.0).max(46.0)),
                D2Shape::Cylinder => ((tw + 30.0).max(64.0), (th + 34.0).max(50.0)),
                D2Shape::Queue => ((tw + 46.0).max(80.0), (th + 22.0).max(42.0)),
                D2Shape::StoredData => ((tw + 46.0).max(80.0), (th + 22.0).max(42.0)),
                D2Shape::Package => ((tw + 32.0).max(74.0), (th + 34.0).max(52.0)),
                D2Shape::Step => ((tw + 48.0).max(82.0), (th + 22.0).max(40.0)),
                D2Shape::Callout => ((tw + 30.0).max(72.0), (th + 32.0).max(52.0)),
                D2Shape::Person => ((tw + 36.0).max(74.0), (th + 52.0).max(70.0)),
                D2Shape::Cloud => ((tw * 1.35 + 48.0).max(98.0), (th * 1.55 + 38.0).max(64.0)),
                D2Shape::Text => ((tw + 10.0).max(20.0), (th + 8.0).max(20.0)),
                D2Shape::Code => ((tw + 32.0).max(96.0), (th + 22.0).max(42.0)),
                D2Shape::Image => ((tw + 32.0).max(76.0), (th + 46.0).max(66.0)),
                D2Shape::SqlTable | D2Shape::Class => unreachable!(),
            };
            if let Some(ew) = node.explicit_width {
                w = w.max(ew);
            }
            if let Some(eh) = node.explicit_height {
                h = h.max(eh);
            }
            MeasuredNode {
                width: w,
                height: h,
                body: MeasuredBody::Standard {
                    ft,
                    font_family: eff_font.to_string(),
                    font_size,
                },
            }
        }
    }
}

fn to_diagram_node_shape(shape: D2Shape) -> Option<NodeShape> {
    match shape {
        D2Shape::Diamond => Some(NodeShape::Diamond),
        D2Shape::Hexagon => Some(NodeShape::Hexagon),
        D2Shape::Parallelogram => Some(NodeShape::Parallelogram),
        D2Shape::Document => Some(NodeShape::Doc),
        D2Shape::Cylinder => Some(NodeShape::Cylinder),
        D2Shape::Circle => Some(NodeShape::Circle),
        D2Shape::Text => Some(NodeShape::TextOnly),
        _ => None,
    }
}

fn spreads_ports(shape: D2Shape, is_horizontal: bool) -> bool {
    match shape {
        D2Shape::Rectangle
        | D2Shape::Square
        | D2Shape::Page
        | D2Shape::Package
        | D2Shape::Code
        | D2Shape::SqlTable
        | D2Shape::Class
        | D2Shape::Text
        | D2Shape::Image => true,
        D2Shape::Cylinder => is_horizontal,
        D2Shape::Queue => !is_horizontal,
        _ => false,
    }
}

fn step_polygon_vertices(cx: f32, cy: f32, w: f32, h: f32) -> Vec<Point> {
    let hw = w * 0.5;
    let hh = h * 0.5;
    let tip = (h * 0.36).min(w * 0.22);
    vec![
        Point::from((cx - hw, cy - hh)),
        Point::from((cx + hw - tip, cy - hh)),
        Point::from((cx + hw, cy)),
        Point::from((cx + hw - tip, cy + hh)),
        Point::from((cx - hw, cy + hh)),
        Point::from((cx - hw + tip, cy)),
    ]
}

fn clip_point_to_d2_shape(
    shape: D2Shape,
    cx: f32,
    cy: f32,
    w: f32,
    h: f32,
    toward: Point,
) -> Point {
    let dx = toward.x - cx;
    let dy = toward.y - cy;
    let dist = dx.hypot(dy);
    if dist < 1e-4 {
        return Point::from((cx, cy));
    }
    match shape {
        D2Shape::Oval => {
            let rx = (w * 0.5).max(1.0);
            let ry = (h * 0.5).max(1.0);
            let denom = ((dx / rx).powi(2) + (dy / ry).powi(2)).sqrt();
            if denom < 1e-6 {
                return Point::from((cx, cy));
            }
            let t = (1.0 / denom).min(1.0);
            Point::from((cx + dx * t, cy + dy * t))
        }
        D2Shape::Step => {
            let verts = step_polygon_vertices(cx, cy, w, h);
            let mut best_t = f32::MAX;
            for i in 0..verts.len() {
                let a = verts[i];
                let b = verts[(i + 1) % verts.len()];
                let ex = b.x - a.x;
                let ey = b.y - a.y;
                let denom = dx * ey - dy * ex;
                if denom.abs() < 1e-6 {
                    continue;
                }
                let qx = a.x - cx;
                let qy = a.y - cy;
                let t = (qx * ey - qy * ex) / denom;
                let u = (qx * dy - qy * dx) / denom;
                if t > 0.0 && (-1e-4..=1.0001).contains(&u) {
                    best_t = best_t.min(t);
                }
            }
            if best_t.is_finite() {
                let t = best_t.min(1.0);
                Point::from((cx + dx * t, cy + dy * t))
            } else {
                clip_point_to_rect(cx, cy, w, h, toward)
            }
        }
        _ => {
            if let Some(ns) = to_diagram_node_shape(shape) {
                super::super::diagram::draw::clip_point_to_shape(ns, cx, cy, w, h, toward)
            } else {
                clip_point_to_rect(cx, cy, w, h, toward)
            }
        }
    }
}

fn path_from_points(pts: &[Point], closed: bool) -> String {
    let mut d = String::new();
    for (i, p) in pts.iter().enumerate() {
        d.push(if i == 0 { 'M' } else { 'L' });
        write_float(&mut d, p.x);
        d.push(' ');
        write_float(&mut d, p.y);
        if i + 1 < pts.len() {
            d.push(' ');
        }
    }
    if closed {
        d.push_str(" Z");
    }
    d
}

fn ellipse_path(cx: f32, cy: f32, rx: f32, ry: f32) -> String {
    let x_l = format_float(cx - rx);
    let x_r = format_float(cx + rx);
    let cy_s = format_float(cy);
    let rx_s = format_float(rx);
    let ry_s = format_float(ry);
    format!("M{x_l} {cy_s} A {rx_s} {ry_s} 0 1 0 {x_r} {cy_s} A {rx_s} {ry_s} 0 1 0 {x_l} {cy_s} Z")
}

fn cloud_path(x: f32, y: f32, w: f32, h: f32) -> String {
    // Smooth multi-lobe cloud outline normalized over [0..1] x [0..1].
    let px = |u: f32| format_float(x + u * w);
    let py = |v: f32| format_float(y + v * h);
    format!(
        "M{} {} \
         C{} {}, {} {}, {} {} \
         C{} {}, {} {}, {} {} \
         C{} {}, {} {}, {} {} \
         C{} {}, {} {}, {} {} \
         C{} {}, {} {}, {} {} \
         C{} {}, {} {}, {} {} Z",
        px(0.22),
        py(0.84),
        px(0.03),
        py(0.84),
        px(0.02),
        py(0.54),
        px(0.16),
        py(0.46),
        px(0.14),
        py(0.20),
        px(0.36),
        py(0.10),
        px(0.49),
        py(0.22),
        px(0.58),
        py(0.07),
        px(0.82),
        py(0.13),
        px(0.83),
        py(0.35),
        px(0.98),
        py(0.40),
        px(0.99),
        py(0.70),
        px(0.84),
        py(0.80),
        px(0.80),
        py(0.90),
        px(0.62),
        py(0.91),
        px(0.51),
        py(0.85),
        px(0.40),
        py(0.92),
        px(0.27),
        py(0.90),
        px(0.22),
        py(0.84),
    )
}

fn callout_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> String {
    let tail_h = 10.0_f32.min(h * 0.25);
    let body_h = h - tail_h;
    let r = r.min(w * 0.25).min(body_h * 0.35);
    let x2 = x + w;
    let y2 = y + body_h;
    let tx1 = x + (w * 0.22).min(24.0);
    let tx2 = tx1 + 12.0_f32.min(w * 0.2);
    let tip_x = tx1 - 4.0;
    let tip_y = y + h;
    format!(
        "M{} {} L{} {} Q{} {} {} {} L{} {} Q{} {} {} {} L{} {} L{} {} L{} {} L{} {} Q{} {} {} {} L{} {} Q{} {} {} {} Z",
        format_float(x + r),
        format_float(y),
        format_float(x2 - r),
        format_float(y),
        format_float(x2),
        format_float(y),
        format_float(x2),
        format_float(y + r),
        format_float(x2),
        format_float(y2 - r),
        format_float(x2),
        format_float(y2),
        format_float(x2 - r),
        format_float(y2),
        format_float(tx2),
        format_float(y2),
        format_float(tip_x),
        format_float(tip_y),
        format_float(tx1),
        format_float(y2),
        format_float(x + r),
        format_float(y2),
        format_float(x),
        format_float(y2),
        format_float(x),
        format_float(y2 - r),
        format_float(x),
        format_float(y + r),
        format_float(x),
        format_float(y),
        format_float(x + r),
        format_float(y),
    )
}

#[allow(clippy::too_many_arguments)]
fn draw_single_shape_geometry(
    c: &mut Canvas,
    shape: D2Shape,
    cx: f32,
    cy: f32,
    w: f32,
    h: f32,
    fill: Option<Color>,
    stroke: Option<Color>,
    stroke_width: f32,
    dash: Option<String>,
    border_radius: Option<f32>,
    tooltip: Option<String>,
) -> bool {
    let x = cx - w * 0.5;
    let y = cy - h * 0.5;
    let mut attached_tooltip = false;

    match shape {
        D2Shape::Text => {}
        D2Shape::Rectangle
        | D2Shape::Square
        | D2Shape::SqlTable
        | D2Shape::Class
        | D2Shape::Code
        | D2Shape::Image => {
            let default_r = if shape == D2Shape::Code { 6.0 } else { 4.0 };
            let rx = border_radius.unwrap_or(default_r);
            c.rect(Rect {
                left: x,
                top: y,
                width: w,
                height: h,
                rx: (rx > 0.0).then_some(rx),
                ry: (rx > 0.0).then_some(rx),
                fill: fill.map(Into::into),
                color: stroke,
                stroke_width: Some(stroke_width),
                stroke_dash_array: dash,
                title: tooltip.clone(),
                ..Default::default()
            });
            attached_tooltip = true;
        }
        D2Shape::Circle => {
            let r = w.max(h) * 0.5;
            c.circle(Circle {
                cx,
                cy,
                r,
                fill,
                stroke_color: stroke,
                stroke_width,
                stroke_dash_array: dash,
                title: tooltip.clone(),
                ..Default::default()
            });
            attached_tooltip = true;
        }
        D2Shape::Oval => {
            c.raw_path(RawPath {
                d: ellipse_path(cx, cy, w * 0.5, h * 0.5),
                fill,
                stroke,
                stroke_width,
                stroke_dash_array: dash,
                ..Default::default()
            });
        }
        D2Shape::Page => {
            let fold = 12.0_f32.min(w * 0.25).min(h * 0.35);
            let pts = [
                Point::from((x, y)),
                Point::from((x + w - fold, y)),
                Point::from((x + w, y + fold)),
                Point::from((x + w, y + h)),
                Point::from((x, y + h)),
            ];
            c.raw_path(RawPath {
                d: path_from_points(&pts, true),
                fill,
                stroke,
                stroke_width,
                stroke_dash_array: dash.clone(),
                stroke_linejoin: Some("round"),
                ..Default::default()
            });
            if let Some(sc) = stroke {
                for (lx1, ly1, lx2, ly2) in [
                    (x + w - fold, y, x + w - fold, y + fold),
                    (x + w - fold, y + fold, x + w, y + fold),
                ] {
                    c.line(Line {
                        color: Some(sc),
                        stroke_width,
                        left: lx1,
                        top: ly1,
                        right: lx2,
                        bottom: ly2,
                        stroke_dash_array: dash.clone(),
                        ..Default::default()
                    });
                }
            }
        }
        D2Shape::Package => {
            let tab_h = 11.0_f32.min(h * 0.28);
            let tab_w = (w * 0.38).clamp(24.0, 56.0).min(w * 0.7);
            let rx = border_radius.unwrap_or(3.0);
            c.rect(Rect {
                left: x,
                top: y,
                width: tab_w,
                height: tab_h + 2.0,
                rx: Some(2.0),
                ry: Some(2.0),
                fill: fill.map(Into::into),
                color: stroke,
                stroke_width: Some(stroke_width),
                stroke_dash_array: dash.clone(),
                ..Default::default()
            });
            c.rect(Rect {
                left: x,
                top: y + tab_h,
                width: w,
                height: h - tab_h,
                rx: (rx > 0.0).then_some(rx),
                ry: (rx > 0.0).then_some(rx),
                fill: fill.map(Into::into),
                color: stroke,
                stroke_width: Some(stroke_width),
                stroke_dash_array: dash,
                title: tooltip.clone(),
                ..Default::default()
            });
            attached_tooltip = true;
        }
        D2Shape::Queue => {
            let rx = (w * 0.12).clamp(6.0, 11.0);
            let ry = h * 0.5;
            let left_x = x + rx;
            let right_x = x + w - rx;
            let body_d = format!(
                "M{} {} L{} {} A {} {} 0 0 1 {} {} L{} {} A {} {} 0 0 1 {} {} Z",
                format_float(left_x),
                format_float(y),
                format_float(right_x),
                format_float(y),
                format_float(rx),
                format_float(ry),
                format_float(right_x),
                format_float(y + h),
                format_float(left_x),
                format_float(y + h),
                format_float(rx),
                format_float(ry),
                format_float(left_x),
                format_float(y),
            );
            c.raw_path(RawPath {
                d: body_d,
                fill,
                stroke,
                stroke_width,
                stroke_dash_array: dash.clone(),
                ..Default::default()
            });
            if let Some(sc) = stroke {
                let crease_d = format!(
                    "M{} {} A {} {} 0 0 0 {} {}",
                    format_float(right_x),
                    format_float(y),
                    format_float(rx),
                    format_float(ry),
                    format_float(right_x),
                    format_float(y + h),
                );
                c.raw_path(RawPath {
                    d: crease_d,
                    fill: None,
                    stroke: Some(sc),
                    stroke_width,
                    stroke_dash_array: dash,
                    ..Default::default()
                });
            }
        }
        D2Shape::StoredData => {
            let rx = (w * 0.14).clamp(7.0, 13.0);
            let ry = h * 0.5;
            let left_x = x + rx;
            let right_x = x + w;
            let d = format!(
                "M{} {} L{} {} A {} {} 0 0 0 {} {} L{} {} A {} {} 0 0 1 {} {} Z",
                format_float(left_x),
                format_float(y),
                format_float(right_x),
                format_float(y),
                format_float(rx),
                format_float(ry),
                format_float(right_x),
                format_float(y + h),
                format_float(left_x),
                format_float(y + h),
                format_float(rx),
                format_float(ry),
                format_float(left_x),
                format_float(y),
            );
            c.raw_path(RawPath {
                d,
                fill,
                stroke,
                stroke_width,
                stroke_dash_array: dash,
                ..Default::default()
            });
        }
        D2Shape::Step => {
            let pts = step_polygon_vertices(cx, cy, w, h);
            c.raw_path(RawPath {
                d: path_from_points(&pts, true),
                fill,
                stroke,
                stroke_width,
                stroke_dash_array: dash,
                stroke_linejoin: Some("round"),
                ..Default::default()
            });
        }
        D2Shape::Callout => {
            let r = border_radius.unwrap_or(6.0);
            c.raw_path(RawPath {
                d: callout_path(x, y, w, h, r),
                fill,
                stroke,
                stroke_width,
                stroke_dash_array: dash,
                stroke_linejoin: Some("round"),
                ..Default::default()
            });
        }
        D2Shape::Cloud => {
            c.raw_path(RawPath {
                d: cloud_path(x, y, w, h),
                fill,
                stroke,
                stroke_width,
                stroke_dash_array: dash,
                stroke_linejoin: Some("round"),
                ..Default::default()
            });
        }
        D2Shape::Person => {
            let head_r = 9.5_f32;
            let head_cy = y + head_r + 3.0;
            let body_top = head_cy + head_r + 4.0;
            let body_h = (y + h - body_top).max(24.0);
            let rx = border_radius.unwrap_or(10.0).min(body_h * 0.45);
            c.circle(Circle {
                cx,
                cy: head_cy,
                r: head_r,
                fill,
                stroke_color: stroke,
                stroke_width,
                stroke_dash_array: dash.clone(),
                ..Default::default()
            });
            c.rect(Rect {
                left: x,
                top: body_top,
                width: w,
                height: body_h,
                rx: Some(rx),
                ry: Some(rx),
                fill: fill.map(Into::into),
                color: stroke,
                stroke_width: Some(stroke_width),
                stroke_dash_array: dash,
                title: tooltip.clone(),
                ..Default::default()
            });
            attached_tooltip = true;
        }
        D2Shape::Diamond | D2Shape::Hexagon | D2Shape::Parallelogram => {
            let ns = to_diagram_node_shape(shape).unwrap();
            let hw = w * 0.5;
            let hh = h * 0.5;
            let skew = (h * 0.35).min(w * 0.22);
            let hex_indent = (h * 0.42).min(w * 0.25);
            let pts = match ns {
                NodeShape::Diamond => vec![
                    Point::from((cx, cy - hh)),
                    Point::from((cx + hw, cy)),
                    Point::from((cx, cy + hh)),
                    Point::from((cx - hw, cy)),
                ],
                NodeShape::Hexagon => vec![
                    Point::from((cx - hw, cy)),
                    Point::from((cx - hw + hex_indent, cy - hh)),
                    Point::from((cx + hw - hex_indent, cy - hh)),
                    Point::from((cx + hw, cy)),
                    Point::from((cx + hw - hex_indent, cy + hh)),
                    Point::from((cx - hw + hex_indent, cy + hh)),
                ],
                _ => vec![
                    Point::from((cx - hw + skew, cy - hh)),
                    Point::from((cx + hw, cy - hh)),
                    Point::from((cx + hw - skew, cy + hh)),
                    Point::from((cx - hw, cy + hh)),
                ],
            };
            c.raw_path(RawPath {
                d: path_from_points(&pts, true),
                fill,
                stroke,
                stroke_width,
                stroke_dash_array: dash,
                stroke_linejoin: Some("round"),
                ..Default::default()
            });
        }
        D2Shape::Document => {
            let wave = (h * 0.16).clamp(5.0, 9.0);
            let bot = y + h - wave;
            let d = format!(
                "M{} {} L{} {} L{} {} C{} {}, {} {}, {} {} Z",
                format_float(x),
                format_float(y),
                format_float(x + w),
                format_float(y),
                format_float(x + w),
                format_float(bot),
                format_float(x + w * 0.65),
                format_float(bot - wave * 1.4),
                format_float(x + w * 0.35),
                format_float(y + h + wave * 0.6),
                format_float(x),
                format_float(bot),
            );
            c.raw_path(RawPath {
                d,
                fill,
                stroke,
                stroke_width,
                stroke_dash_array: dash,
                stroke_linejoin: Some("round"),
                ..Default::default()
            });
        }
        D2Shape::Cylinder => {
            let ry = (h * 0.14).clamp(5.0, 10.0);
            let rx = w * 0.5;
            let top_y = y + ry;
            let bot_y = y + h - ry;
            let (xs, rx_s, ry_s, xw_s, top_s, bot_s) = (
                format_float(x),
                format_float(rx),
                format_float(ry),
                format_float(x + w),
                format_float(top_y),
                format_float(bot_y),
            );
            let body_d = format!(
                "M{xs} {top_s} A {rx_s} {ry_s} 0 0 1 {xw_s} {top_s} L {xw_s} {bot_s} A {rx_s} {ry_s} 0 0 1 {xs} {bot_s} Z"
            );
            c.raw_path(RawPath {
                d: body_d,
                fill,
                stroke,
                stroke_width,
                stroke_dash_array: dash.clone(),
                ..Default::default()
            });
            if let Some(sc) = stroke {
                let lid_d = format!("M {xs} {top_s} A {rx_s} {ry_s} 0 0 0 {xw_s} {top_s}");
                c.raw_path(RawPath {
                    d: lid_d,
                    fill: None,
                    stroke: Some(sc),
                    stroke_width,
                    stroke_dash_array: dash,
                    ..Default::default()
                });
            }
        }
    }

    attached_tooltip
}

#[allow(clippy::too_many_arguments)]
fn draw_styled_d2_shape(
    c: &mut Canvas,
    shape: D2Shape,
    cx: f32,
    cy: f32,
    w: f32,
    h: f32,
    fill: Color,
    stroke: Color,
    stroke_width: f32,
    style: &D2Style,
    tooltip: Option<&str>,
) {
    let dash = style.resolved_dash_array();
    let opacity = style.opacity;
    let eff_fill = apply_opacity(fill, opacity);
    let eff_stroke = apply_opacity(stroke, opacity);

    // 1. Shadow behind shape
    if style.shadow && shape != D2Shape::Text {
        let shadow_col = apply_opacity(
            Color {
                r: 15,
                g: 23,
                b: 42,
                a: 44,
            },
            opacity,
        );
        draw_single_shape_geometry(
            c,
            shape,
            cx + 4.5,
            cy + 4.5,
            w,
            h,
            Some(shadow_col),
            None,
            0.0,
            None,
            style.border_radius,
            None,
        );
    }

    // 2. Multiple stacked cards behind shape
    if style.multiple && shape != D2Shape::Text {
        for offset in [6.0_f32, 3.0] {
            draw_single_shape_geometry(
                c,
                shape,
                cx + offset,
                cy - offset,
                w,
                h,
                Some(eff_fill),
                Some(eff_stroke),
                stroke_width,
                dash.clone(),
                style.border_radius,
                None,
            );
        }
    }

    // 3. 3D graceful 2D layered card bevel behind shape
    if style.three_d && shape != D2Shape::Text {
        let depth_fill = apply_opacity(mix_color(fill, Color::black(), 0.24), opacity);
        if matches!(
            shape,
            D2Shape::Rectangle
                | D2Shape::Square
                | D2Shape::Code
                | D2Shape::SqlTable
                | D2Shape::Class
                | D2Shape::Page
                | D2Shape::Package
                | D2Shape::Image
        ) {
            let x = cx - w * 0.5;
            let y = cy - h * 0.5;
            let d = 6.0;
            // Right + bottom extruded 2D bevel polygon
            let bevel = vec![
                Point::from((x + w, y + 2.0)),
                Point::from((x + w + d, y + d)),
                Point::from((x + w + d, y + h + d)),
                Point::from((x + d, y + h + d)),
                Point::from((x + 2.0, y + h)),
                Point::from((x + w, y + h)),
            ];
            c.raw_path(RawPath {
                d: path_from_points(&bevel, true),
                fill: Some(depth_fill),
                stroke: Some(eff_stroke),
                stroke_width,
                stroke_linejoin: Some("round"),
                ..Default::default()
            });
        } else {
            draw_single_shape_geometry(
                c,
                shape,
                cx + 5.0,
                cy + 5.0,
                w,
                h,
                Some(depth_fill),
                Some(eff_stroke),
                stroke_width,
                dash.clone(),
                style.border_radius,
                None,
            );
        }
    }

    // 4. Primary shape
    let attached = draw_single_shape_geometry(
        c,
        shape,
        cx,
        cy,
        w,
        h,
        Some(eff_fill),
        Some(eff_stroke),
        stroke_width,
        dash.clone(),
        style.border_radius,
        tooltip.map(str::to_string),
    );

    // 5. Optional double-border inset
    if style.double_border && shape != D2Shape::Text && w > 14.0 && h > 14.0 {
        draw_single_shape_geometry(
            c,
            shape,
            cx,
            cy,
            w - 8.0,
            h - 8.0,
            None,
            Some(eff_stroke),
            stroke_width.min(1.0),
            dash,
            style.border_radius.map(|r| (r - 2.0).max(0.0)),
            None,
        );
    }

    // Attach SVG <title> tooltip cleanly if primary path didn't emit one.
    if !attached && let Some(tip) = tooltip {
        c.rect(Rect {
            left: cx - w * 0.5,
            top: cy - h * 0.5,
            width: w,
            height: h,
            fill: None,
            color: None,
            stroke_width: Some(0.0),
            title: Some(tip.to_string()),
            ..Default::default()
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_d2_node(
    c: &mut Canvas,
    node: &D2Node,
    measured: &MeasuredNode,
    cx: f32,
    cy: f32,
    palette: &DiagramPalette,
    enclosing_bg: Color,
    font_family: &str,
    tooltip: Option<&str>,
) {
    let w = measured.width;
    let h = measured.height;
    let x = cx - w * 0.5;
    let y = cy - h * 0.5;

    let fill = node.style.fill.unwrap_or_else(|| match node.shape {
        D2Shape::Code => mix_color(palette.opaque_bg, palette.fg, 0.045),
        _ => palette.node_fill,
    });
    let stroke = node.style.stroke.unwrap_or(palette.node_stroke);
    let stroke_w = node.style.stroke_width.unwrap_or(NODE_STROKE_WIDTH);
    let opacity = node.style.opacity;

    let text_bg = if node.shape == D2Shape::Text || fill.is_transparent() {
        enclosing_bg
    } else {
        fill
    };
    let text_color = apply_opacity(
        node.style.font_color.unwrap_or_else(|| {
            if node.style.fill.is_some() || node.shape == D2Shape::Text {
                ensure_readable_text(text_bg, palette.text_color)
            } else {
                ensure_readable_text(text_bg, palette.node_text_color)
            }
        }),
        opacity,
    );

    draw_styled_d2_shape(
        c,
        node.shape,
        cx,
        cy,
        w,
        h,
        fill,
        stroke,
        stroke_w,
        &node.style,
        tooltip,
    );

    match &measured.body {
        MeasuredBody::SqlTable(tbl) => {
            let eff_stroke = apply_opacity(stroke, opacity);
            let hdr_fill = apply_opacity(
                node.style
                    .fill
                    .map(|f| mix_color(f, palette.accent, 0.18))
                    .unwrap_or(palette.header_fill),
                opacity,
            );
            let hdr_text_color = apply_opacity(
                node.style
                    .font_color
                    .unwrap_or_else(|| ensure_readable_text(hdr_fill, palette.text_color)),
                opacity,
            );
            let rx = node.style.border_radius.unwrap_or(4.0);
            c.rect(Rect {
                left: x + 0.5,
                top: y + 0.5,
                width: (w - 1.0).max(1.0),
                height: TABLE_HEADER_H,
                rx: (rx > 0.0).then_some(rx),
                ry: (rx > 0.0).then_some(rx),
                fill: Some(hdr_fill.into()),
                color: None,
                ..Default::default()
            });
            if rx > 1.0 {
                let strip_h = rx.min(TABLE_HEADER_H * 0.5);
                c.rect(Rect {
                    left: x + 0.5,
                    top: y + TABLE_HEADER_H - strip_h + 0.5,
                    width: (w - 1.0).max(1.0),
                    height: strip_h,
                    fill: Some(hdr_fill.into()),
                    color: None,
                    ..Default::default()
                });
            }
            c.line(Line {
                color: Some(eff_stroke),
                stroke_width: stroke_w,
                left: x,
                top: y + TABLE_HEADER_H,
                right: x + w,
                bottom: y + TABLE_HEADER_H,
                ..Default::default()
            });
            draw_multiline_text_styled(
                c,
                cx,
                y + TABLE_HEADER_H * 0.5,
                &tbl.title_ft,
                font_family,
                13.5,
                hdr_text_color,
                "middle",
                true,
                node.style.italic.unwrap_or(false),
            );

            let pad_x = 12.0;
            let col_gap = 12.0;
            for (i, col) in node.sql_columns.iter().enumerate() {
                let row_top = y + TABLE_HEADER_H + i as f32 * TABLE_ROW_H;
                let row_cy = row_top + TABLE_ROW_H * 0.5;
                if let Some(rf) = col.fill {
                    c.rect(Rect {
                        left: x + 1.0,
                        top: row_top,
                        width: (w - 2.0).max(1.0),
                        height: TABLE_ROW_H,
                        fill: Some(apply_opacity(rf, opacity).into()),
                        color: None,
                        ..Default::default()
                    });
                }
                if i > 0 {
                    c.line(Line {
                        color: Some(apply_opacity(mix_color(eff_stroke, fill, 0.55), opacity)),
                        stroke_width: 0.75,
                        left: x,
                        top: row_top,
                        right: x + w,
                        bottom: row_top,
                        ..Default::default()
                    });
                }
                let row_bg = col.fill.unwrap_or(fill);
                let name_color = apply_opacity(
                    node.style
                        .font_color
                        .unwrap_or_else(|| ensure_readable_text(row_bg, palette.text_color)),
                    opacity,
                );
                let type_color =
                    apply_opacity(ensure_readable_text(row_bg, palette.muted_text), opacity);

                let name_ft = FormattedText {
                    lines: vec![FormattedLine {
                        text: col.name.clone(),
                        bold: false,
                        italic: false,
                        spans: Vec::new(),
                    }],
                    width: measure_str_w(font_family, 11.5, &col.name),
                    height: 14.0,
                    line_height: 15.0,
                };
                draw_multiline_text_styled(
                    c,
                    x + pad_x,
                    row_cy,
                    &name_ft,
                    font_family,
                    11.5,
                    name_color,
                    "start",
                    false,
                    false,
                );
                if !col.col_type.is_empty() {
                    let type_ft = FormattedText {
                        lines: vec![FormattedLine {
                            text: col.col_type.clone(),
                            bold: false,
                            italic: false,
                            spans: Vec::new(),
                        }],
                        width: measure_str_w(font_family, 11.0, &col.col_type),
                        height: 14.0,
                        line_height: 15.0,
                    };
                    let tx = x + pad_x + tbl.col_name_w + col_gap;
                    draw_multiline_text_styled(
                        c,
                        tx,
                        row_cy,
                        &type_ft,
                        font_family,
                        11.0,
                        type_color,
                        "start",
                        false,
                        false,
                    );
                }
                if !col.constraints.is_empty() {
                    let badge_txt: String = col
                        .constraints
                        .iter()
                        .map(|c| c.short_label())
                        .collect::<Vec<_>>()
                        .join(",");
                    let bw = measure_str_w(font_family, 9.5, &badge_txt) + 8.0;
                    let bh = 15.0;
                    let bx = x + w - pad_x - bw;
                    let by = row_cy - bh * 0.5;
                    let badge_bg =
                        apply_opacity(mix_color(palette.opaque_bg, palette.accent, 0.20), opacity);
                    let badge_fg =
                        apply_opacity(ensure_readable_text(badge_bg, palette.text_color), opacity);
                    c.rect(Rect {
                        left: bx,
                        top: by,
                        width: bw,
                        height: bh,
                        rx: Some(3.0),
                        ry: Some(3.0),
                        fill: Some(badge_bg.into()),
                        color: Some(eff_stroke),
                        stroke_width: Some(0.6),
                        ..Default::default()
                    });
                    let bft = FormattedText {
                        lines: vec![FormattedLine {
                            text: badge_txt,
                            bold: true,
                            italic: false,
                            spans: Vec::new(),
                        }],
                        width: bw - 8.0,
                        height: 12.0,
                        line_height: 12.0,
                    };
                    draw_multiline_text_styled(
                        c,
                        bx + bw * 0.5,
                        row_cy,
                        &bft,
                        font_family,
                        9.5,
                        badge_fg,
                        "middle",
                        true,
                        false,
                    );
                    let _ = tbl.col_type_w;
                }
            }
        }
        MeasuredBody::ClassBox(cls) => {
            let eff_stroke = apply_opacity(stroke, opacity);
            let hdr_fill = apply_opacity(
                node.style
                    .fill
                    .map(|f| mix_color(f, palette.accent, 0.16))
                    .unwrap_or(palette.header_fill),
                opacity,
            );
            let hdr_text_color = apply_opacity(
                node.style
                    .font_color
                    .unwrap_or_else(|| ensure_readable_text(hdr_fill, palette.text_color)),
                opacity,
            );
            let rx = node.style.border_radius.unwrap_or(4.0);
            c.rect(Rect {
                left: x + 0.5,
                top: y + 0.5,
                width: (w - 1.0).max(1.0),
                height: cls.header_h,
                rx: (rx > 0.0).then_some(rx),
                ry: (rx > 0.0).then_some(rx),
                fill: Some(hdr_fill.into()),
                color: None,
                ..Default::default()
            });
            if rx > 1.0 && (!node.class_fields.is_empty() || !node.class_methods.is_empty()) {
                let strip_h = rx.min(cls.header_h * 0.5);
                c.rect(Rect {
                    left: x + 0.5,
                    top: y + cls.header_h - strip_h + 0.5,
                    width: (w - 1.0).max(1.0),
                    height: strip_h,
                    fill: Some(hdr_fill.into()),
                    color: None,
                    ..Default::default()
                });
            }
            draw_multiline_text_styled(
                c,
                cx,
                y + cls.header_h * 0.5,
                &cls.title_ft,
                font_family,
                13.5,
                hdr_text_color,
                "middle",
                true,
                node.style.italic.unwrap_or(false),
            );
            let pad_x = 12.0;
            let mut cursor_y = y + cls.header_h;
            if !node.class_fields.is_empty() {
                c.line(Line {
                    color: Some(eff_stroke),
                    stroke_width: stroke_w,
                    left: x,
                    top: cursor_y,
                    right: x + w,
                    bottom: cursor_y,
                    ..Default::default()
                });
                for (i, f) in node.class_fields.iter().enumerate() {
                    let row_cy = cursor_y + 5.0 + (i as f32 + 0.5) * CLASS_ROW_H;
                    let line = format_class_member_line(f);
                    let mft = FormattedText {
                        lines: vec![FormattedLine {
                            text: line.clone(),
                            bold: false,
                            italic: false,
                            spans: Vec::new(),
                        }],
                        width: measure_str_w(font_family, 11.5, &line),
                        height: 14.0,
                        line_height: 15.0,
                    };
                    draw_multiline_text_styled(
                        c,
                        x + pad_x,
                        row_cy,
                        &mft,
                        font_family,
                        11.5,
                        text_color,
                        "start",
                        false,
                        false,
                    );
                }
                cursor_y += cls.fields_h;
            }
            if !node.class_methods.is_empty() {
                c.line(Line {
                    color: Some(eff_stroke),
                    stroke_width: stroke_w,
                    left: x,
                    top: cursor_y,
                    right: x + w,
                    bottom: cursor_y,
                    ..Default::default()
                });
                for (i, m) in node.class_methods.iter().enumerate() {
                    let row_cy = cursor_y + 5.0 + (i as f32 + 0.5) * CLASS_ROW_H;
                    let line = format_class_member_line(m);
                    let mft = FormattedText {
                        lines: vec![FormattedLine {
                            text: line.clone(),
                            bold: false,
                            italic: false,
                            spans: Vec::new(),
                        }],
                        width: measure_str_w(font_family, 11.5, &line),
                        height: 14.0,
                        line_height: 15.0,
                    };
                    draw_multiline_text_styled(
                        c,
                        x + pad_x,
                        row_cy,
                        &mft,
                        font_family,
                        11.5,
                        text_color,
                        "start",
                        false,
                        false,
                    );
                }
            }
        }
        MeasuredBody::Standard {
            ft,
            font_family: node_ff,
            font_size,
        } => {
            if node.shape == D2Shape::Code {
                // Subtle left accent bar inside code card
                let bar_c = apply_opacity(palette.accent, opacity);
                c.rect(Rect {
                    left: x + 1.0,
                    top: y + 4.0,
                    width: 3.5,
                    height: (h - 8.0).max(4.0),
                    rx: Some(1.5),
                    ry: Some(1.5),
                    fill: Some(bar_c.into()),
                    color: None,
                    ..Default::default()
                });
                draw_multiline_text_styled(
                    c,
                    x + 14.0,
                    cy,
                    ft,
                    node_ff,
                    *font_size,
                    text_color,
                    "start",
                    node.style.bold.unwrap_or(false),
                    node.style.italic.unwrap_or(false),
                );
            } else if node.shape == D2Shape::Image {
                // Draw safe geometric image placeholder icon above label (zero file/network IO)
                let icon_w = 24.0;
                let icon_h = 18.0;
                let ix = cx - icon_w * 0.5;
                let iy = y + 9.0;
                let eff_stroke = apply_opacity(stroke, opacity);
                c.rect(Rect {
                    left: ix,
                    top: iy,
                    width: icon_w,
                    height: icon_h,
                    rx: Some(2.0),
                    ry: Some(2.0),
                    fill: None,
                    color: Some(eff_stroke),
                    stroke_width: Some(1.0),
                    ..Default::default()
                });
                let mountain = vec![
                    Point::from((ix + 3.0, iy + icon_h - 3.0)),
                    Point::from((ix + 9.5, iy + 7.0)),
                    Point::from((ix + 14.0, iy + 12.0)),
                    Point::from((ix + 17.5, iy + 8.5)),
                    Point::from((ix + icon_w - 3.0, iy + icon_h - 3.0)),
                ];
                c.polygon(Polygon {
                    points: mountain,
                    fill: Some(apply_opacity(palette.accent, opacity)),
                    color: None,
                    ..Default::default()
                });
                draw_multiline_text_styled(
                    c,
                    cx,
                    y + 34.0 + (h - 38.0) * 0.5,
                    ft,
                    node_ff,
                    *font_size,
                    text_color,
                    "middle",
                    node.style.bold.unwrap_or(false),
                    node.style.italic.unwrap_or(false),
                );
            } else {
                let text_y = match node.shape {
                    D2Shape::Cylinder => cy + (h * 0.14).clamp(5.0, 10.0) * 0.3,
                    D2Shape::Package => {
                        let tab_h = 11.0_f32.min(h * 0.28);
                        y + tab_h + (h - tab_h) * 0.5
                    }
                    D2Shape::Callout => {
                        let tail_h = 10.0_f32.min(h * 0.25);
                        y + (h - tail_h) * 0.5
                    }
                    D2Shape::Person => {
                        let head_r = 9.5_f32;
                        let body_top = y + head_r * 2.0 + 7.0;
                        body_top + (y + h - body_top) * 0.5
                    }
                    _ => cy,
                };
                let text_x = match node.shape {
                    D2Shape::Queue => cx - (w * 0.12).clamp(6.0, 11.0) * 0.35,
                    _ => cx,
                };
                draw_multiline_text_styled(
                    c,
                    text_x,
                    text_y,
                    ft,
                    node_ff,
                    *font_size,
                    text_color,
                    "middle",
                    node.style.bold.unwrap_or(false),
                    node.style.italic.unwrap_or(false),
                );
                if node.style.underline == Some(true) && ft.width > 0.0 {
                    let ul_y = text_y + ft.height * 0.5 + 1.5;
                    c.line(Line {
                        color: Some(text_color),
                        stroke_width: 1.0,
                        left: text_x - ft.width * 0.5,
                        top: ul_y,
                        right: text_x + ft.width * 0.5,
                        bottom: ul_y,
                        ..Default::default()
                    });
                }
            }
        }
    }
}

fn map_arrow_shape(shape: Option<D2ArrowShape>, default_marker: EdgeMarker) -> EdgeMarker {
    match shape {
        None => default_marker,
        Some(D2ArrowShape::None) => EdgeMarker::None,
        Some(D2ArrowShape::Arrow) => EdgeMarker::Arrow,
        Some(D2ArrowShape::Triangle) => EdgeMarker::HollowTriangle,
        Some(D2ArrowShape::Diamond) => EdgeMarker::HollowDiamond,
        Some(D2ArrowShape::FilledDiamond) => EdgeMarker::FilledDiamond,
        Some(D2ArrowShape::Circle) => EdgeMarker::Lollipop,
        Some(D2ArrowShape::FilledCircle) => EdgeMarker::Circle,
        Some(D2ArrowShape::Cross) => EdgeMarker::Cross,
        Some(D2ArrowShape::CfOne) => EdgeMarker::ErZeroOrOne,
        Some(D2ArrowShape::CfOneRequired) => EdgeMarker::ErOnlyOne,
        Some(D2ArrowShape::CfMany) => EdgeMarker::ErZeroOrMore,
        Some(D2ArrowShape::CfManyRequired) => EdgeMarker::ErOneOrMore,
    }
}

fn segment_intersects_rect(p0: Point, p1: Point, rx0: f32, ry0: f32, rx1: f32, ry1: f32) -> bool {
    let dx = p1.x - p0.x;
    let dy = p1.y - p0.y;
    let mut t0 = 0.0_f32;
    let mut t1 = 1.0_f32;
    for (p, q) in [
        (-dx, p0.x - rx0),
        (dx, rx1 - p0.x),
        (-dy, p0.y - ry0),
        (dy, ry1 - p0.y),
    ] {
        if p.abs() < 1e-6 {
            if q < 0.0 {
                return false;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    return false;
                }
                t0 = t0.max(r);
            } else {
                if r < t0 {
                    return false;
                }
                t1 = t1.min(r);
            }
        }
    }
    t0 <= t1
}

/// Renders a parsed [`D2Graph`] using `D2Chart` options and `theme` to `(svg, width, height)`.
pub(crate) fn render(
    chart: &D2Chart,
    graph: &D2Graph,
    theme: &Theme,
) -> Result<(String, f32, f32)> {
    let bg_override = chart
        .has_custom_background()
        .then_some(chart.base.background_color);
    let palette = DiagramPalette::from_theme(theme, bg_override);
    let font_family = chart.resolved_font_family(theme);
    let ctx = DiagramRenderContext {
        base: &chart.base,
        theme,
        palette: &palette,
        font_family: &font_family,
        allow_links: chart.allow_links,
    };

    // Identify root-level edge-less nodes with `near: Position(...)` to place in margin banners.
    let mut referenced_nodes: HashSet<usize> = HashSet::new();
    for e in &graph.edges {
        if let D2Endpoint::Node { index, .. } = e.from {
            referenced_nodes.insert(index);
        }
        if let D2Endpoint::Node { index, .. } = e.to {
            referenced_nodes.insert(index);
        }
    }
    for n in &graph.nodes {
        if let Some(D2Near::NodePath(ref p)) = n.near
            && let Some(&target_idx) = graph.node_map.get(p)
        {
            referenced_nodes.insert(target_idx);
        }
    }

    let mut banner_nodes: Vec<(usize, NearPosition)> = Vec::new();
    let mut is_banner = vec![false; graph.nodes.len()];
    for (idx, n) in graph.nodes.iter().enumerate() {
        if n.container.is_none()
            && !referenced_nodes.contains(&idx)
            && let Some(D2Near::Position(pos)) = n.near
        {
            banner_nodes.push((idx, pos));
            is_banner[idx] = true;
        }
    }

    // Measure all nodes.
    let measured_nodes: Vec<MeasuredNode> = graph
        .nodes
        .iter()
        .map(|n| measure_node(n, &font_family))
        .collect();

    // Map non-banner nodes into Sugiyama node indices.
    let mut d2_to_layout: Vec<Option<usize>> = vec![None; graph.nodes.len()];
    let mut layout_to_d2: Vec<Option<usize>> = Vec::new();
    for (idx, _) in graph.nodes.iter().enumerate() {
        if !is_banner[idx] {
            let l_idx = layout_to_d2.len();
            d2_to_layout[idx] = Some(l_idx);
            layout_to_d2.push(Some(idx));
        }
    }

    // Add invisible anchor nodes for empty containers so they still lay out.
    let mut sg_anchor_layout: HashMap<usize, usize> = HashMap::new();
    let mut anchor_dims: Vec<(f32, f32)> = Vec::new();
    for c_idx in 0..graph.containers.len() {
        let has_node_member = graph
            .nodes
            .iter()
            .enumerate()
            .any(|(idx, n)| !is_banner[idx] && n.container == Some(c_idx));
        let has_child_container = graph.containers.iter().any(|c| c.parent == Some(c_idx));
        if !has_node_member && !has_child_container {
            let c = &graph.containers[c_idx];
            let l_idx = layout_to_d2.len();
            layout_to_d2.push(None);
            sg_anchor_layout.insert(c_idx, l_idx);
            let aw = c.explicit_width.unwrap_or(56.0).max(40.0);
            let ah = c.explicit_height.unwrap_or(28.0).max(20.0);
            anchor_dims.push((aw, ah));
        }
    }

    // Build representative layout node inside each container for container-targeted edges.
    let mut sg_rep_node: HashMap<usize, usize> = sg_anchor_layout.clone();
    for c_idx in (0..graph.containers.len()).rev() {
        if let Some(d2_idx) = graph
            .nodes
            .iter()
            .enumerate()
            .position(|(i, n)| !is_banner[i] && n.container == Some(c_idx))
        {
            if let Some(l_idx) = d2_to_layout[d2_idx] {
                sg_rep_node.entry(c_idx).or_insert(l_idx);
            }
        } else {
            for (child_idx, child) in graph.containers.iter().enumerate() {
                if child.parent == Some(c_idx)
                    && let Some(&rep) = sg_rep_node.get(&child_idx)
                {
                    sg_rep_node.insert(c_idx, rep);
                    break;
                }
            }
        }
    }

    let is_horizontal = matches!(
        graph.direction,
        LayoutDirection::LeftRight | LayoutDirection::RightLeft
    );

    // Build Sugiyama node inputs.
    let mut layout_nodes = Vec::with_capacity(layout_to_d2.len());
    let mut anchor_cursor = 0usize;
    for (l_idx, d2_opt) in layout_to_d2.iter().enumerate() {
        if let Some(d2_idx) = d2_opt {
            let n = &graph.nodes[*d2_idx];
            let m = &measured_nodes[*d2_idx];
            let attach_to = if !referenced_nodes.contains(d2_idx)
                && let Some(D2Near::NodePath(ref p)) = n.near
                && let Some(&target_d2) = graph.node_map.get(p)
                && target_d2 != *d2_idx
                && graph.nodes[target_d2].container == n.container
                && let Some(target_l) = d2_to_layout[target_d2]
            {
                Some((target_l, NoteSide::Right))
            } else {
                None
            };
            layout_nodes.push(LayeredNodeInput {
                width: m.width,
                height: m.height,
                subgraph: n.container,
                attach_to,
                center_port: !spreads_ports(n.shape, is_horizontal),
                diamond_ports: n.shape == D2Shape::Diamond,
            });
        } else {
            let (aw, ah) = anchor_dims[anchor_cursor];
            anchor_cursor += 1;
            let sg_idx = sg_anchor_layout
                .iter()
                .find_map(|(&k, &v)| (v == l_idx).then_some(k));
            layout_nodes.push(LayeredNodeInput {
                width: aw,
                height: ah,
                subgraph: sg_idx,
                attach_to: None,
                center_port: true,
                diamond_ports: false,
            });
        }
    }

    // Measure container titles and check isolation for per-container `direction`.
    let container_within = |mut cur: Option<usize>, target: usize| -> bool {
        let mut guard = 0;
        while let Some(idx) = cur {
            if idx == target {
                return true;
            }
            cur = graph.containers.get(idx).and_then(|c| c.parent);
            guard += 1;
            if guard > graph.containers.len() {
                break;
            }
        }
        false
    };

    let isolated_container = |c_idx: usize| -> bool {
        let side = |ep: &D2Endpoint| -> Option<bool> {
            match *ep {
                D2Endpoint::Container(t) if t == c_idx => None,
                D2Endpoint::Container(t) => Some(container_within(Some(t), c_idx)),
                D2Endpoint::Node { index, .. } => {
                    Some(container_within(graph.nodes[index].container, c_idx))
                }
            }
        };
        graph
            .edges
            .iter()
            .all(|e| match (side(&e.from), side(&e.to)) {
                (Some(a), Some(b)) => a == b,
                (None, Some(inside)) | (Some(inside), None) => !inside,
                (None, None) => true,
            })
    };

    let mut container_labels = Vec::with_capacity(graph.containers.len());
    let mut layout_subgraphs = Vec::with_capacity(graph.containers.len());
    for (c_idx, c) in graph.containers.iter().enumerate() {
        let title_str = c.label.as_deref().unwrap_or(&c.id);
        let title_style = D2Style {
            bold: Some(c.style.bold.unwrap_or(true)),
            ..c.style.clone()
        };
        let c_fs = c.style.font_size.unwrap_or(CONTAINER_FONT_SIZE);
        let ft = measure_d2_text(title_str, false, false, &title_style, &font_family, c_fs);
        layout_subgraphs.push(LayeredSubgraphInput {
            parent: c.parent,
            title_width: ft.width,
            title_height: ft.height,
            concurrent_region: false,
            direction: c.direction.filter(|_| isolated_container(c_idx)),
        });
        container_labels.push((ft, c_fs));
    }

    // Build layout edges, handling `a <- b` as `b -> a` for topological rank direction.
    let mut layout_edges = Vec::new();
    let mut edge_layout_map: Vec<Option<(usize, bool)>> = Vec::with_capacity(graph.edges.len());

    let resolve_layout_node = |ep: &D2Endpoint| -> Option<usize> {
        match *ep {
            D2Endpoint::Node { index, .. } => d2_to_layout[index],
            D2Endpoint::Container(c_idx) => sg_rep_node.get(&c_idx).copied(),
        }
    };

    for e in &graph.edges {
        // Skip container-to-descendant edges in Sugiyama so they never collapse into self-loops.
        let encloses = match (&e.from, &e.to) {
            (D2Endpoint::Container(c), D2Endpoint::Node { index, .. }) => {
                container_within(graph.nodes[*index].container, *c)
            }
            (D2Endpoint::Node { index, .. }, D2Endpoint::Container(c)) => {
                container_within(graph.nodes[*index].container, *c)
            }
            (D2Endpoint::Container(c1), D2Endpoint::Container(c2)) => {
                c1 != c2 && (container_within(Some(*c2), *c1) || container_within(Some(*c1), *c2))
            }
            _ => false,
        };
        if encloses {
            edge_layout_map.push(None);
            continue;
        }
        let Some(from_l) = resolve_layout_node(&e.from) else {
            edge_layout_map.push(None);
            continue;
        };
        let Some(to_l) = resolve_layout_node(&e.to) else {
            edge_layout_map.push(None);
            continue;
        };
        let swapped = e.op == D2EdgeOp::Backward;
        let (l_from, l_to) = if swapped {
            (to_l, from_l)
        } else {
            (from_l, to_l)
        };
        let label_size = e.label.as_deref().filter(|s| !s.is_empty()).map(|lbl| {
            let e_fs = e.style.font_size.unwrap_or(EDGE_FONT_SIZE);
            let ft = measure_d2_text(lbl, false, false, &e.style, &font_family, e_fs);
            (ft.width + 16.0, ft.height + 8.0)
        });
        let le_idx = layout_edges.len();
        layout_edges.push(LayeredEdgeInput {
            from: l_from,
            to: l_to,
            has_label: label_size.is_some(),
            label_size,
            min_len: 1,
            hidden: false,
        });
        edge_layout_map.push(Some((le_idx, swapped)));
    }

    let has_graph_nodes = !layout_nodes.is_empty();
    let layout = if has_graph_nodes {
        Some(sugiyama::layout(&LayeredGraph {
            direction: graph.direction,
            routing: EdgeRouting::Orthogonal,
            rank_sep_extra: 8.0,
            node_sep_extra: 8.0,
            nodes: layout_nodes,
            edges: layout_edges,
            subgraphs: layout_subgraphs,
            same_rank_groups: Vec::new(),
        }))
    } else {
        None
    };

    // Compute space for `near` top/bottom/side banners.
    let mut top_banner_h = 0.0_f32;
    let mut bottom_banner_h = 0.0_f32;
    let mut left_banner_w = 0.0_f32;
    let mut right_banner_w = 0.0_f32;
    let mut top_banners = Vec::new();
    let mut bottom_banners = Vec::new();
    let mut left_banners = Vec::new();
    let mut right_banners = Vec::new();

    for &(idx, pos) in &banner_nodes {
        let m = &measured_nodes[idx];
        match pos {
            NearPosition::TopLeft | NearPosition::TopCenter | NearPosition::TopRight => {
                top_banner_h = top_banner_h.max(m.height);
                top_banners.push((idx, pos));
            }
            NearPosition::BottomLeft | NearPosition::BottomCenter | NearPosition::BottomRight => {
                bottom_banner_h = bottom_banner_h.max(m.height);
                bottom_banners.push((idx, pos));
            }
            NearPosition::CenterLeft => {
                left_banner_w = left_banner_w.max(m.width);
                left_banners.push(idx);
            }
            NearPosition::CenterRight => {
                right_banner_w = right_banner_w.max(m.width);
                right_banners.push(idx);
            }
        }
    }

    let top_pad = if top_banners.is_empty() {
        0.0
    } else {
        top_banner_h + 16.0
    };
    let bot_pad = if bottom_banners.is_empty() {
        0.0
    } else {
        bottom_banner_h + 16.0
    };
    let left_pad = if left_banners.is_empty() {
        0.0
    } else {
        left_banner_w + 20.0
    };
    let right_pad = if right_banners.is_empty() {
        0.0
    } else {
        right_banner_w + 20.0
    };

    let banner_min_w: f32 = banner_nodes
        .iter()
        .map(|&(idx, _)| measured_nodes[idx].width + 32.0)
        .fold(0.0, f32::max);
    let banner_only_h: f32 = if !has_graph_nodes {
        let mid_h = left_banners
            .iter()
            .chain(right_banners.iter())
            .map(|&idx| measured_nodes[idx].height)
            .fold(0.0_f32, f32::max);
        (top_pad + bot_pad + mid_h + 32.0).max(80.0)
    } else {
        0.0
    };

    let graph_w = layout.as_ref().map_or(0.0, |l| l.width);
    let graph_h = layout.as_ref().map_or(banner_only_h, |l| l.height);
    let total_diagram_w = (graph_w + left_pad + right_pad).max(banner_min_w).max(80.0);
    let total_diagram_h = (graph_h + top_pad + bot_pad).max(60.0);

    let title_text = ctx.resolve_title(None);
    let header_h = ctx.compute_header_height(title_text.as_deref());
    let (content_w, center_shift) =
        ctx.compute_canvas_width(title_text.as_deref(), total_diagram_w);
    let content_h =
        (total_diagram_h + header_h + ctx.base.margin.top + ctx.base.margin.bottom).max(1.0);

    let (mut canvas, out_w, out_h) = ctx.create_scaled_canvas(content_w, content_h);
    let anim: Option<&AnimationConfig> = ctx.base.animation.as_ref();
    let tooltip_show = ctx.base.tooltip.show;
    if let Some(a) = anim {
        canvas = canvas.with_style(&a.diagram_fade_css());
    }
    ctx.paint_background(&mut canvas, content_w, content_h);
    ctx.draw_header(&mut canvas, title_text.as_deref(), content_w);

    let graph_shift_x = center_shift
        + left_pad
        + ((total_diagram_w - left_pad - right_pad - graph_w).max(0.0) * 0.5);
    let mut content_canvas = canvas.child(MarginBox {
        left: ctx.base.margin.left + graph_shift_x,
        top: ctx.base.margin.top + header_h + top_pad,
        right: ctx.base.margin.right,
        bottom: ctx.base.margin.bottom,
    });

    if let Some(ref layout) = layout {
        let mut container_steps = vec![usize::MAX; graph.containers.len()];
        if anim.is_some() {
            let mut update_chain = |mut cur: Option<usize>, rank: usize| {
                let mut guard = 0usize;
                while let Some(c_idx) = cur {
                    container_steps[c_idx] = container_steps[c_idx].min(rank);
                    cur = graph.containers.get(c_idx).and_then(|c| c.parent);
                    guard += 1;
                    if guard > graph.containers.len() {
                        break;
                    }
                }
            };
            for (idx, n) in graph.nodes.iter().enumerate() {
                if let Some(l_idx) = d2_to_layout[idx] {
                    let rank = layout.ranks.get(l_idx).copied().unwrap_or(0);
                    update_chain(n.container, rank);
                }
            }
            for (&c_idx, &l_idx) in &sg_anchor_layout {
                let rank = layout.ranks.get(l_idx).copied().unwrap_or(0);
                update_chain(Some(c_idx), rank);
            }
            for s in &mut container_steps {
                if *s == usize::MAX {
                    *s = 0;
                }
            }
        }

        // 1. Containers (outer-to-inner).
        let mut c_depths: Vec<(usize, usize)> = (0..graph.containers.len())
            .map(|i| {
                let mut d = 0usize;
                let mut cur = graph.containers[i].parent;
                while let Some(p) = cur {
                    d += 1;
                    cur = graph.containers[p].parent;
                }
                (d, i)
            })
            .collect();
        c_depths.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

        for &(depth, c_idx) in &c_depths {
            let b = layout.subgraphs[c_idx];
            if !b.visible {
                continue;
            }
            let c = &graph.containers[c_idx];
            let fill = c.style.fill.unwrap_or_else(|| palette.subgraph_fill(depth));
            let stroke = c.style.stroke.unwrap_or(palette.subgraph_stroke);
            let stroke_w = c.style.stroke_width.unwrap_or(SUBGRAPH_STROKE_WIDTH);
            let opacity = c.style.opacity;
            let text_color = apply_opacity(
                c.style
                    .font_color
                    .unwrap_or_else(|| ensure_readable_text(fill, palette.muted_text)),
                opacity,
            );

            let eff_tooltip = container_effective_tooltip(c, tooltip_show);
            let link = c.link.as_ref().map(|href| ClickLink {
                href: href.clone(),
                tooltip: eff_tooltip.clone(),
                target: None,
            });
            let will_link =
                ctx.allow_links && link.as_ref().is_some_and(|l| is_safe_link_url(&l.href));
            let c_step = container_steps[c_idx];
            let wrap_group =
                anim.is_some() || (!will_link && tooltip_show && eff_tooltip.is_some());
            if wrap_group {
                content_canvas.push_group_open(
                    anim.map(|_| "diag-anim".to_string()),
                    anim.map(|a| a.delay_style(c_step)),
                    if !will_link {
                        eff_tooltip.clone()
                    } else {
                        None
                    },
                );
            }
            let linked = ctx.maybe_open_link(&mut content_canvas, link.as_ref());
            let shape_tip = if linked || wrap_group {
                None
            } else {
                eff_tooltip.as_deref()
            };

            let box_style = D2Style {
                border_radius: Some(c.style.border_radius.unwrap_or(SUBGRAPH_RADIUS)),
                ..c.style.clone()
            };
            draw_styled_d2_shape(
                &mut content_canvas,
                D2Shape::Rectangle,
                b.x + b.width * 0.5,
                b.y + b.height * 0.5,
                b.width,
                b.height,
                fill,
                stroke,
                stroke_w,
                &box_style,
                shape_tip,
            );

            let (ref title_ft, c_fs) = container_labels[c_idx];
            if !title_ft.lines.is_empty() {
                let ty = b.y + 10.0 + title_ft.height * 0.5;
                let title_intersects_edges = |tx_left: f32, tx_right: f32| -> bool {
                    let ry0 = ty - title_ft.height * 0.5 - 4.0;
                    let ry1 = ty + title_ft.height * 0.5 + 4.0;
                    layout.edges.iter().any(|re| {
                        re.waypoints.windows(2).any(|w| {
                            segment_intersects_rect(w[0], w[1], tx_left, ry0, tx_right, ry1)
                        })
                    })
                };
                let cx = b.x + b.width * 0.5;
                let half_tw = title_ft.width * 0.5 + 6.0;
                let (tx, anchor) =
                    if !title_intersects_edges(b.x + 6.0, b.x + 10.0 + title_ft.width + 6.0) {
                        (b.x + 10.0, "start")
                    } else if !title_intersects_edges(cx - half_tw, cx + half_tw) {
                        (cx, "middle")
                    } else if !title_intersects_edges(
                        b.x + b.width - 12.0 - title_ft.width - 6.0,
                        b.x + b.width - 8.0,
                    ) {
                        (b.x + b.width - 12.0, "end")
                    } else {
                        (b.x + 12.0, "start")
                    };
                draw_multiline_text_styled(
                    &mut content_canvas,
                    tx,
                    ty,
                    title_ft,
                    &font_family,
                    c_fs,
                    text_color,
                    anchor,
                    c.style.bold.unwrap_or(true),
                    c.style.italic.unwrap_or(false),
                );
            }

            if linked {
                content_canvas.push_link_close();
            }
            if wrap_group {
                content_canvas.push_group_close();
            }
        }

        // 2. Edges (paths & markers first, then labels on top).
        struct DeferredLabel {
            mid: Point,
            ft: FormattedText,
            font_size: f32,
            color: Color,
            cardinality: Vec<(Point, (f32, f32), String, Color)>,
            step: usize,
        }
        let mut deferred_labels: Vec<DeferredLabel> = Vec::new();
        let mut placed_label_centers: Vec<Point> = Vec::new();

        for (e_idx, e) in graph.edges.iter().enumerate() {
            let Some((le_idx, swapped)) = edge_layout_map[e_idx] else {
                continue;
            };
            let routed = &layout.edges[le_idx];
            if routed.waypoints.len() < 2 {
                continue;
            }

            let mut pts = routed.waypoints.clone();
            if swapped {
                pts.reverse();
            }

            if !routed.self_loop {
                let end_of = |ep: &D2Endpoint| -> Option<EdgeEnd> {
                    match *ep {
                        D2Endpoint::Node { index, .. } => {
                            let l_idx = d2_to_layout[index]?;
                            let pos = layout.nodes[l_idx];
                            let m = &measured_nodes[index];
                            let shape = graph.nodes[index].shape;
                            Some(EdgeEnd::Shape {
                                shape: to_diagram_node_shape(shape).unwrap_or(NodeShape::Rect),
                                cx: pos.cx,
                                cy: pos.cy,
                                w: m.width,
                                h: m.height,
                            })
                        }
                        D2Endpoint::Container(c_idx) => {
                            let b = layout.subgraphs[c_idx];
                            Some(EdgeEnd::Box {
                                x: b.x,
                                y: b.y,
                                w: b.width,
                                h: b.height,
                            })
                        }
                    }
                };
                if let (Some(fe), Some(te)) = (end_of(&e.from), end_of(&e.to)) {
                    attach_edge_ends(&mut pts, EdgeRouting::Orthogonal, fe, te, is_horizontal);
                }

                // Re-clip D2-specific curved/polygonal shapes (`Oval`, `Step`) cleanly.
                if let D2Endpoint::Node { index, ref member } = e.from
                    && let Some(l_idx) = d2_to_layout[index]
                {
                    let pos = layout.nodes[l_idx];
                    let m = &measured_nodes[index];
                    let n = &graph.nodes[index];
                    if matches!(n.shape, D2Shape::Oval | D2Shape::Step) && pts.len() >= 2 {
                        pts[0] = clip_point_to_d2_shape(
                            n.shape, pos.cx, pos.cy, m.width, m.height, pts[1],
                        );
                    } else if let Some(col_name) = member
                        && let MeasuredBody::SqlTable(ref tbl) = m.body
                        && let Some(&rel_y) = tbl.row_ys.get(col_name)
                        && (pts[0].x - (pos.cx - m.width * 0.5))
                            .abs()
                            .min((pts[0].x - (pos.cx + m.width * 0.5)).abs())
                            < 2.0
                    {
                        pts[0].y = pos.cy + rel_y;
                    }
                }
                if let D2Endpoint::Node { index, ref member } = e.to
                    && let Some(l_idx) = d2_to_layout[index]
                {
                    let pos = layout.nodes[l_idx];
                    let m = &measured_nodes[index];
                    let n = &graph.nodes[index];
                    let last = pts.len() - 1;
                    if matches!(n.shape, D2Shape::Oval | D2Shape::Step) && pts.len() >= 2 {
                        pts[last] = clip_point_to_d2_shape(
                            n.shape,
                            pos.cx,
                            pos.cy,
                            m.width,
                            m.height,
                            pts[last - 1],
                        );
                    } else if let Some(col_name) = member
                        && let MeasuredBody::SqlTable(ref tbl) = m.body
                        && let Some(&rel_y) = tbl.row_ys.get(col_name)
                        && (pts[last].x - (pos.cx - m.width * 0.5))
                            .abs()
                            .min((pts[last].x - (pos.cx + m.width * 0.5)).abs())
                            < 2.0
                    {
                        pts[last].y = pos.cy + rel_y;
                    }
                }
            }

            let opacity = e.style.opacity;
            let stroke_color =
                apply_opacity(e.style.stroke.unwrap_or(palette.edge_stroke), opacity);
            let stroke_width = e.style.stroke_width.unwrap_or(EDGE_STROKE_WIDTH);
            let dash = e.style.resolved_dash_array();

            let (d, mut mid, start_dir, end_dir) = build_routed_path(&pts, EdgeRouting::Orthogonal);

            let edge_step = if anim.is_some() {
                let s1 = resolve_layout_node(&e.from)
                    .and_then(|l| layout.ranks.get(l).copied())
                    .unwrap_or(0);
                let s2 = resolve_layout_node(&e.to)
                    .and_then(|l| layout.ranks.get(l).copied())
                    .unwrap_or(0);
                s1.max(s2)
            } else {
                0
            };
            let edge_tip = edge_effective_tooltip(graph, e, tooltip_show);
            let wrap_edge = anim.is_some() || edge_tip.is_some();
            if wrap_edge {
                content_canvas.push_group_open(
                    anim.map(|_| "diag-anim".to_string()),
                    anim.map(|a| a.delay_style(edge_step)),
                    edge_tip,
                );
            }

            content_canvas.raw_path(RawPath {
                d,
                fill: None,
                stroke: Some(stroke_color),
                stroke_width,
                stroke_dash_array: dash,
                stroke_linecap: Some("round"),
                stroke_linejoin: Some("round"),
                ..Default::default()
            });

            let (def_start, def_end) = match e.op {
                D2EdgeOp::Forward => (EdgeMarker::None, EdgeMarker::Arrow),
                D2EdgeOp::Backward => (EdgeMarker::Arrow, EdgeMarker::None),
                D2EdgeOp::Bidirectional => (EdgeMarker::Arrow, EdgeMarker::Arrow),
                D2EdgeOp::Undirected => (EdgeMarker::None, EdgeMarker::None),
            };
            let start_marker = map_arrow_shape(e.source_arrowhead.shape, def_start);
            let end_marker = map_arrow_shape(e.target_arrowhead.shape, def_end);

            draw_edge_marker(
                &mut content_canvas,
                start_marker,
                pts[0],
                (-start_dir.0, -start_dir.1),
                stroke_color,
                palette.opaque_bg,
                stroke_width,
            );
            draw_edge_marker(
                &mut content_canvas,
                end_marker,
                *pts.last().unwrap(),
                end_dir,
                stroke_color,
                palette.opaque_bg,
                stroke_width,
            );
            if wrap_edge {
                content_canvas.push_group_close();
            }

            let mut card = Vec::new();
            let card_color =
                apply_opacity(e.style.font_color.unwrap_or(palette.text_color), opacity);
            if let Some(ref sl) = e.source_arrowhead.label {
                card.push((pts[0], (-start_dir.0, -start_dir.1), sl.clone(), card_color));
            }
            if let Some(ref tl) = e.target_arrowhead.label {
                card.push((*pts.last().unwrap(), end_dir, tl.clone(), card_color));
            }

            if let Some(ref lbl) = e.label
                && !lbl.is_empty()
            {
                let e_fs = e.style.font_size.unwrap_or(EDGE_FONT_SIZE);
                let ft = measure_d2_text(lbl, false, false, &e.style, &font_family, e_fs);
                // Nudge midpoint vertically if another edge label already occupies this spot.
                while placed_label_centers
                    .iter()
                    .any(|p| (p.x - mid.x).abs() < ft.width * 0.65 && (p.y - mid.y).abs() < 16.0)
                {
                    mid.y += 18.0;
                }
                placed_label_centers.push(mid);
                deferred_labels.push(DeferredLabel {
                    mid,
                    ft,
                    font_size: e_fs,
                    color: card_color,
                    cardinality: card,
                    step: edge_step,
                });
            } else if !card.is_empty() {
                deferred_labels.push(DeferredLabel {
                    mid,
                    ft: FormattedText {
                        lines: Vec::new(),
                        width: 0.0,
                        height: 0.0,
                        line_height: 0.0,
                    },
                    font_size: EDGE_FONT_SIZE,
                    color: card_color,
                    cardinality: card,
                    step: edge_step,
                });
            }
        }

        for dl in deferred_labels {
            if let Some(a) = anim {
                content_canvas.push_group_open(
                    Some("diag-anim".to_string()),
                    Some(a.delay_style(dl.step)),
                    None,
                );
            }
            if !dl.ft.lines.is_empty() {
                draw_edge_label(
                    &mut content_canvas,
                    dl.mid,
                    &dl.ft,
                    &palette,
                    dl.color,
                    &font_family,
                    dl.font_size,
                );
            }
            for (tip, dir_into, txt, ccol) in dl.cardinality {
                draw_cardinality_label(
                    &mut content_canvas,
                    tip,
                    dir_into,
                    &txt,
                    &palette,
                    ccol,
                    &font_family,
                    11.0,
                );
            }
            if anim.is_some() {
                content_canvas.push_group_close();
            }
        }

        // 3. Nodes.
        for (idx, n) in graph.nodes.iter().enumerate() {
            let Some(l_idx) = d2_to_layout[idx] else {
                continue;
            };
            let pos = layout.nodes[l_idx];
            let m = &measured_nodes[idx];
            let enclosing_bg = n
                .container
                .and_then(|c| graph.containers[c].style.fill)
                .unwrap_or(palette.opaque_bg);

            let eff_tooltip = node_effective_tooltip(n, tooltip_show);
            let link = n.link.as_ref().map(|href| ClickLink {
                href: href.clone(),
                tooltip: eff_tooltip.clone(),
                target: None,
            });
            let will_link =
                ctx.allow_links && link.as_ref().is_some_and(|l| is_safe_link_url(&l.href));
            let n_step = layout.ranks.get(l_idx).copied().unwrap_or(0);
            let wrap_group =
                anim.is_some() || (!will_link && tooltip_show && eff_tooltip.is_some());
            if wrap_group {
                content_canvas.push_group_open(
                    anim.map(|_| "diag-anim".to_string()),
                    anim.map(|a| a.delay_style(n_step)),
                    if !will_link {
                        eff_tooltip.clone()
                    } else {
                        None
                    },
                );
            }
            let linked = ctx.maybe_open_link(&mut content_canvas, link.as_ref());
            let shape_tip = if linked || wrap_group {
                None
            } else {
                eff_tooltip.as_deref()
            };
            draw_d2_node(
                &mut content_canvas,
                n,
                m,
                pos.cx,
                pos.cy,
                &palette,
                enclosing_bg,
                &font_family,
                shape_tip,
            );
            if linked {
                content_canvas.push_link_close();
            }
            if wrap_group {
                content_canvas.push_group_close();
            }
        }
    }

    // 4. Margin banner `near` nodes (root edge-less nodes positioned via `near: top-center`, etc.).
    if !banner_nodes.is_empty() {
        let mut banner_canvas = canvas.child(MarginBox {
            left: ctx.base.margin.left + center_shift,
            top: ctx.base.margin.top + header_h,
            right: ctx.base.margin.right,
            bottom: ctx.base.margin.bottom,
        });

        for &(idx, pos) in &banner_nodes {
            let n = &graph.nodes[idx];
            let m = &measured_nodes[idx];
            let (bx, by) = match pos {
                NearPosition::TopLeft => (12.0 + m.width * 0.5, m.height * 0.5 + 4.0),
                NearPosition::TopCenter => (total_diagram_w * 0.5, m.height * 0.5 + 4.0),
                NearPosition::TopRight => (
                    (total_diagram_w - m.width * 0.5 - 12.0).max(m.width * 0.5),
                    m.height * 0.5 + 4.0,
                ),
                NearPosition::BottomLeft => {
                    (12.0 + m.width * 0.5, total_diagram_h - m.height * 0.5 - 4.0)
                }
                NearPosition::BottomCenter => (
                    total_diagram_w * 0.5,
                    total_diagram_h - m.height * 0.5 - 4.0,
                ),
                NearPosition::BottomRight => (
                    (total_diagram_w - m.width * 0.5 - 12.0).max(m.width * 0.5),
                    total_diagram_h - m.height * 0.5 - 4.0,
                ),
                NearPosition::CenterLeft => (m.width * 0.5 + 8.0, total_diagram_h * 0.5),
                NearPosition::CenterRight => (
                    (total_diagram_w - m.width * 0.5 - 8.0).max(m.width * 0.5),
                    total_diagram_h * 0.5,
                ),
            };
            let eff_tooltip = node_effective_tooltip(n, tooltip_show);
            let link = n.link.as_ref().map(|href| ClickLink {
                href: href.clone(),
                tooltip: eff_tooltip.clone(),
                target: None,
            });
            let will_link =
                ctx.allow_links && link.as_ref().is_some_and(|l| is_safe_link_url(&l.href));
            let wrap_group =
                anim.is_some() || (!will_link && tooltip_show && eff_tooltip.is_some());
            if wrap_group {
                banner_canvas.push_group_open(
                    anim.map(|_| "diag-anim".to_string()),
                    anim.map(|a| a.delay_style(0)),
                    if !will_link {
                        eff_tooltip.clone()
                    } else {
                        None
                    },
                );
            }
            let linked = ctx.maybe_open_link(&mut banner_canvas, link.as_ref());
            let shape_tip = if linked || wrap_group {
                None
            } else {
                eff_tooltip.as_deref()
            };
            draw_d2_node(
                &mut banner_canvas,
                n,
                m,
                bx,
                by,
                &palette,
                palette.opaque_bg,
                &font_family,
                shape_tip,
            );
            if linked {
                banner_canvas.push_link_close();
            }
            if wrap_group {
                banner_canvas.push_group_close();
            }
        }
    }

    Ok((canvas.svg()?, out_w, out_h))
}

fn node_effective_tooltip(n: &D2Node, tooltip_show: bool) -> Option<String> {
    if let Some(ref tt) = n.tooltip {
        return Some(tt.clone());
    }
    if !tooltip_show {
        return None;
    }
    let lbl = n
        .label
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(&n.id);
    (!lbl.is_empty()).then(|| lbl.to_string())
}

fn container_effective_tooltip(
    c: &super::parser::D2Container,
    tooltip_show: bool,
) -> Option<String> {
    if let Some(ref tt) = c.tooltip {
        return Some(tt.clone());
    }
    if !tooltip_show {
        return None;
    }
    let lbl = c
        .label
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(&c.id);
    (!lbl.is_empty()).then(|| lbl.to_string())
}

fn endpoint_display_name<'a>(graph: &'a D2Graph, ep: &D2Endpoint) -> &'a str {
    match *ep {
        D2Endpoint::Node { index, .. } => {
            let n = &graph.nodes[index];
            n.label
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or(&n.id)
        }
        D2Endpoint::Container(c_idx) => {
            let c = &graph.containers[c_idx];
            c.label
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or(&c.id)
        }
    }
}

fn edge_effective_tooltip(
    graph: &D2Graph,
    e: &super::parser::D2Edge,
    tooltip_show: bool,
) -> Option<String> {
    if !tooltip_show {
        return None;
    }
    let lbl = e
        .label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    let from = endpoint_display_name(graph, &e.from);
    let to = endpoint_display_name(graph, &e.to);
    if from.is_empty() && to.is_empty() {
        Some(lbl.to_string())
    } else {
        Some(format!("{from} -> {to}: {lbl}"))
    }
}
