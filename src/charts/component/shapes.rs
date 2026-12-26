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

use std::borrow::Cow;
use std::collections::HashSet;

use super::lines::{BaseLine, write_straight_path_into};
use super::svg::*;
use crate::charts::color::*;
use crate::charts::common::*;
use crate::charts::font;
use crate::charts::path::*;
use crate::charts::util::*;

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
    pub(crate) fn emit_svg(&self, sink: &mut impl TagSink) {
        if self.d.is_empty() {
            return;
        }
        let mut w = TagWriter::open(sink, TAG_PATH);
        w.text(ATTR_D, &self.d);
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
                w.static_attr(ATTR_FILL, "none");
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
                w.text("stroke-linecap", cap);
            }
            if let Some(join) = self.stroke_linejoin {
                w.text("stroke-linejoin", join);
            }
        }
        w.opt_text(ATTR_CLASS, self.class.as_ref())
            .opt_text(ATTR_STYLE, self.style.as_ref())
            .dataset(&self.dataset);
        w.close_with_title(&self.title);
    }
    pub(crate) fn write_svg(&self, out: &mut String) {
        let mut sink = StringSink::new(out);
        self.emit_svg(&mut sink);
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
    pub(crate) fn emit_svg(&self, sink: &mut impl TagSink) {
        if self.stroke_width <= 0.0 {
            return;
        }
        let mut w = TagWriter::open(sink, TAG_LINE);
        w.stroke_width(self.stroke_width, false);
        self.write_coordinates(&mut w);
        w.color(ATTR_STROKE, ATTR_STROKE_OPACITY, self.color)
            .opt_text(ATTR_STROKE_DASH_ARRAY, self.stroke_dash_array.as_ref())
            .opt_text(ATTR_CLASS, self.class.as_ref())
            .opt_text(ATTR_STYLE, self.style.as_ref())
            .dataset(&self.dataset);
        w.close_with_title(&self.title);
    }
    pub(crate) fn write_svg(&self, out: &mut String) {
        let mut sink = StringSink::new(out);
        self.emit_svg(&mut sink);
    }
    /// Writes only the end points, for lines inside a `<g>` that carries the
    /// stroke attributes.
    pub(crate) fn emit_bare(&self, sink: &mut impl TagSink) {
        let mut w = TagWriter::open(sink, TAG_LINE);
        self.write_coordinates(&mut w);
        w.close();
    }
    #[allow(dead_code)]
    pub(crate) fn write_bare(&self, out: &mut String) {
        let mut sink = StringSink::new(out);
        self.emit_bare(&mut sink);
    }
    fn write_coordinates<S: TagSink>(&self, w: &mut TagWriter<'_, S>) {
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
    pub(crate) fn emit_svg(
        &self,
        sink: &mut impl TagSink,
        grad_seen: Option<&mut HashSet<String>>,
    ) {
        if let Some(fill) = &self.fill {
            emit_fill_svg_defs(sink, fill, grad_seen);
        }
        let mut w = TagWriter::open(sink, TAG_RECT);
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
    pub(crate) fn write_svg(&self, out: &mut String, grad_seen: Option<&mut HashSet<String>>) {
        let mut sink = StringSink::new(out);
        self.emit_svg(&mut sink, grad_seen);
    }
    /// Writes geometry and non-paint attributes for rects inside a `<g>` that
    /// carries the paint attributes.
    pub(crate) fn emit_svg_in_group(&self, sink: &mut impl TagSink) {
        let mut w = TagWriter::open(sink, TAG_RECT);
        self.write_geometry(&mut w);
        w.opt_text(ATTR_CLASS, self.class.as_ref())
            .opt_text(ATTR_STYLE, self.style.as_ref())
            .dataset(&self.dataset);
        w.close_with_title(&self.title);
    }
    #[allow(dead_code)]
    pub(crate) fn write_svg_in_group(&self, out: &mut String) {
        let mut sink = StringSink::new(out);
        self.emit_svg_in_group(&mut sink);
    }
    fn write_geometry<S: TagSink>(&self, w: &mut TagWriter<'_, S>) {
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
    pub(crate) fn emit_svg(&self, sink: &mut impl TagSink) {
        if self.stroke_width <= 0.0 {
            return;
        }
        let mut w = TagWriter::open(sink, TAG_POLYLINE);
        w.static_attr(ATTR_FILL, "none")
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
    pub(crate) fn write_svg(&self, out: &mut String) {
        let mut sink = StringSink::new(out);
        self.emit_svg(&mut sink);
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
    pub(crate) fn emit_svg(&self, sink: &mut impl TagSink) {
        let mut w = TagWriter::open(sink, TAG_CIRCLE);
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
                w.static_attr(ATTR_FILL, "none");
            }
        }
        w.opt_text(ATTR_CLASS, self.class.as_ref())
            .opt_text(ATTR_STYLE, self.style.as_ref())
            .dataset(&self.dataset);
        w.close_with_title(&self.title);
    }
    pub(crate) fn write_svg(&self, out: &mut String) {
        let mut sink = StringSink::new(out);
        self.emit_svg(&mut sink);
    }
    /// Writes geometry and non-paint attributes for circles inside a `<g>` that
    /// carries the paint attributes.
    pub(crate) fn emit_svg_in_group(&self, sink: &mut impl TagSink) {
        let mut w = TagWriter::open(sink, TAG_CIRCLE);
        self.write_geometry(&mut w);
        w.opt_text(ATTR_CLASS, self.class.as_ref())
            .opt_text(ATTR_STYLE, self.style.as_ref())
            .dataset(&self.dataset);
        w.close_with_title(&self.title);
    }
    #[allow(dead_code)]
    pub(crate) fn write_svg_in_group(&self, out: &mut String) {
        let mut sink = StringSink::new(out);
        self.emit_svg_in_group(&mut sink);
    }
    fn write_geometry<S: TagSink>(&self, w: &mut TagWriter<'_, S>) {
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
    pub(crate) fn emit_svg(&self, sink: &mut impl TagSink) {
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
        .emit_svg(sink);
    }
    pub(crate) fn write_svg(&self, out: &mut String) {
        let mut sink = StringSink::new(out);
        self.emit_svg(&mut sink);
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
    pub(crate) fn emit_svg(
        &self,
        sink: &mut impl TagSink,
        grad_seen: Option<&mut HashSet<String>>,
    ) {
        if self.points.is_empty() {
            return;
        }
        if let Some(ref fill) = self.gradient {
            emit_fill_svg_defs(sink, fill, grad_seen);
        }
        let mut w = TagWriter::open(sink, TAG_POLYGON);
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
    pub(crate) fn write_svg(&self, out: &mut String, grad_seen: Option<&mut HashSet<String>>) {
        let mut sink = StringSink::new(out);
        self.emit_svg(&mut sink, grad_seen);
    }
    /// Writes points and non-paint attributes for polygons inside a `<g>` that
    /// carries the paint attributes.
    pub(crate) fn emit_svg_in_group(&self, sink: &mut impl TagSink) {
        if self.points.is_empty() {
            return;
        }
        let mut w = TagWriter::open(sink, TAG_POLYGON);
        w.attr_raw_fn(ATTR_POINTS, |out| write_point_list(out, &self.points))
            .opt_text(ATTR_CLASS, self.class.as_ref())
            .opt_text(ATTR_STYLE, self.style.as_ref())
            .dataset(&self.dataset);
        w.close_with_title(&self.title);
    }
    #[allow(dead_code)]
    pub(crate) fn write_svg_in_group(&self, out: &mut String) {
        let mut sink = StringSink::new(out);
        self.emit_svg_in_group(&mut sink);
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
    pub(crate) fn emit_path(&self, sink: &mut impl PathSink) {
        for ring in self.rings.iter().filter(|ring| ring.len() > 1) {
            write_straight_path_into(sink, ring, true);
        }
    }
    /// Renders the component to an SVG fragment.
    pub fn svg(&self) -> String {
        let mut out = String::new();
        self.write_svg(&mut out);
        out
    }
    pub(crate) fn emit_svg(&self, sink: &mut impl TagSink) {
        if !self.rings.iter().any(|ring| ring.len() > 1) {
            return;
        }
        let mut w = TagWriter::open(sink, TAG_PATH);
        w.attr_raw_fn(ATTR_D, |out| {
            let mut pb = PathBuilder::new(out);
            self.emit_path(&mut pb);
        });
        // An outline inside another one is cut out of it.
        if self.rings.len() > 1 {
            w.static_attr("fill-rule", "evenodd");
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
    pub(crate) fn write_svg(&self, out: &mut String) {
        let mut sink = StringSink::new(out);
        self.emit_svg(&mut sink);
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
    /// Emits path commands for this bubble pin into `sink`.
    pub(crate) fn emit_path(&self, sink: &mut impl PathSink) {
        let first = get_pie_point(self.x, self.y, self.r, -140.0);
        let last = get_pie_point(self.x, self.y, self.r, 140.0);
        sink.move_to(first.x, first.y);
        sink.arc_to(self.r, self.r, 0.0, 0, 1, self.x - self.r, self.y);
        sink.arc_to(self.r, self.r, 0.0, 0, 1, self.x + self.r, self.y);
        sink.arc_to(self.r, self.r, 0.0, 0, 1, last.x, last.y);
        sink.line_to(self.x, self.y + self.r * 1.5);
        sink.close();
    }
    /// Writes the SVG path data for this bubble pin into `out`.
    pub(crate) fn write_path(&self, out: &mut String) {
        let mut pb = PathBuilder::new(out);
        self.emit_path(&mut pb);
    }
    pub(crate) fn emit_svg(&self, sink: &mut impl TagSink) {
        let mut w = TagWriter::open(sink, TAG_PATH);
        w.attr_raw_fn(ATTR_D, |out| self.write_path(out)).color(
            ATTR_FILL,
            ATTR_FILL_OPACITY,
            Some(self.fill),
        );
        w.close();
    }
    pub(crate) fn write_svg(&self, out: &mut String) {
        let mut sink = StringSink::new(out);
        self.emit_svg(&mut sink);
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
    pub(crate) fn emit_svg_with_options(
        &self,
        sink: &mut impl TagSink,
        default_font: Option<&str>,
        text_as_paths: bool,
    ) {
        if self.spans.is_empty() && self.text.is_empty() {
            return;
        }
        if text_as_paths {
            self.emit_svg_as_paths(sink, default_font, true);
            return;
        }
        let mut w = TagWriter::open(sink, TAG_TEXT);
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
        self.emit_content(w);
    }
    pub(crate) fn write_svg_with_options(
        &self,
        out: &mut String,
        default_font: Option<&str>,
        text_as_paths: bool,
    ) {
        let mut sink = StringSink::new(out);
        self.emit_svg_with_options(&mut sink, default_font, text_as_paths);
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
    pub(crate) fn to_path_d(&self, default_font: Option<&str>, transform: Option<&str>) -> String {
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
        font::text_to_svg_path_transformed(&spec, transform)
    }
    pub(crate) fn emit_svg_as_paths(
        &self,
        sink: &mut impl TagSink,
        default_font: Option<&str>,
        emit_fill: bool,
    ) {
        if self.spans.is_empty() && self.text.is_empty() {
            return;
        }
        let path_d = self.to_path_d(default_font, None);
        let label = self.plain_label();
        let mut w = TagWriter::open(sink, TAG_GROUP);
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
            w.close_with_fn(|sink| {
                let mut pw = TagWriter::open(sink, TAG_PATH);
                pw.raw(ATTR_D, &path_d);
                pw.close();
            });
        }
    }
    #[allow(dead_code)]
    pub(crate) fn write_svg_in_group_opts(&self, out: &mut String, emit_text_anchor: bool) {
        self.write_svg_in_group_with_options(out, emit_text_anchor, None, false);
    }
    pub(crate) fn emit_svg_in_group_with_options(
        &self,
        sink: &mut impl TagSink,
        emit_text_anchor: bool,
        default_font: Option<&str>,
        text_as_paths: bool,
    ) {
        if self.spans.is_empty() && self.text.is_empty() {
            return;
        }
        if text_as_paths {
            self.emit_svg_as_paths(sink, default_font, false);
            return;
        }
        let mut w = TagWriter::open(sink, TAG_TEXT);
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
        self.emit_content(w);
    }
    #[allow(dead_code)]
    pub(crate) fn write_svg_in_group_with_options(
        &self,
        out: &mut String,
        emit_text_anchor: bool,
        default_font: Option<&str>,
        text_as_paths: bool,
    ) {
        let mut sink = StringSink::new(out);
        self.emit_svg_in_group_with_options(
            &mut sink,
            emit_text_anchor,
            default_font,
            text_as_paths,
        );
    }
    fn emit_content<S: TagSink>(&self, w: TagWriter<'_, S>) {
        if self.spans.is_empty() {
            w.close_with_fn(|sink| sink.escaped_text(&self.text));
        } else {
            w.close_with_fn(|sink| {
                for span in &self.spans {
                    if span.text.is_empty() {
                        continue;
                    }
                    if !span.bold && !span.italic {
                        sink.escaped_text(&span.text);
                    } else {
                        let mut tw = TagWriter::open(sink, "tspan");
                        if span.bold {
                            tw.static_attr("font-weight", "bold");
                        }
                        if span.italic {
                            tw.static_attr("font-style", "italic");
                        }
                        tw.close_with_fn(|sink| sink.escaped_text(&span.text));
                    }
                }
            });
        }
    }
}
