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

use super::svg::*;
use crate::charts::color::*;
use crate::charts::common::*;
use crate::charts::path::*;
use crate::charts::util::*;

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

pub(super) struct BaseLine<'a> {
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
    pub(super) fn write_svg(&self, out: &mut String) {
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
    /// `data-*` attributes, see [`Rect::dataset`](crate::Rect::dataset).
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
