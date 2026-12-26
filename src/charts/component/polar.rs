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
    /// `data-*` attributes, see [`Rect::dataset`](crate::Rect::dataset).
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

fn emit_filled_path_svg(
    sink: &mut impl TagSink,
    paint: PathPaint<'_>,
    grad_seen: Option<&mut HashSet<String>>,
    write_d: impl FnOnce(&mut String),
) {
    emit_fill_svg_defs(sink, paint.fill, grad_seen);
    let mut w = TagWriter::open(sink, TAG_PATH);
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
    /// Emits path commands for this pie slice into `sink`.
    pub(crate) fn emit_path(&self, sink: &mut impl PathSink) {
        let r = self.r;
        let ir = self.ir;
        let mut border_radius = self.border_radius;
        if border_radius != 0.0 && self.r - self.ir < border_radius {
            border_radius = 2.0;
        }
        let border_angle = 2.0_f32;
        let start_angle = self.start_angle;
        let end_angle = start_angle + self.delta;

        // 左下角第一个点
        if self.ir == 0.0 {
            sink.move_to(self.cx, self.cy);
        } else {
            let point = get_pie_point(self.cx, self.cy, self.ir + border_radius, start_angle);
            sink.move_to(point.x, point.y);
        }

        // 左侧直线
        let point = get_pie_point(self.cx, self.cy, self.r - border_radius, start_angle);
        sink.line_to(point.x, point.y);

        // 左上圆角
        let point = get_pie_point(self.cx, self.cy, self.r, start_angle + border_angle);
        sink.arc_to(border_radius, border_radius, 0.0, 0, 1, point.x, point.y);

        // 大圆弧
        // 如果过大，要先划一半
        if self.delta > 180.0 {
            let point = get_pie_point(
                self.cx,
                self.cy,
                self.r,
                self.start_angle + 180.0 - border_angle,
            );
            sink.arc_to(r, r, 0.0, 0, 1, point.x, point.y);
        }

        let point = get_pie_point(self.cx, self.cy, self.r, end_angle - border_angle);
        sink.arc_to(r, r, 0.0, 0, 1, point.x, point.y);

        // 右上圆角
        let point = get_pie_point(self.cx, self.cy, self.r - border_radius, end_angle);
        sink.arc_to(border_radius, border_radius, 0.0, 0, 1, point.x, point.y);

        // 右侧直线
        let point = get_pie_point(self.cx, self.cy, self.ir + border_radius, end_angle);
        sink.line_to(point.x, point.y);

        if self.ir > 0.0 {
            // 右下圆角
            let point = get_pie_point(self.cx, self.cy, self.ir, end_angle - border_angle);
            sink.arc_to(border_radius, border_radius, 0.0, 0, 1, point.x, point.y);

            // 小圆弧
            // 如果过大，要先划一半
            if self.delta > 180.0 {
                let point = get_pie_point(self.cx, self.cy, self.ir, end_angle - 180.0);
                sink.arc_to(ir, ir, 0.0, 0, 0, point.x, point.y);
            }

            let point = get_pie_point(self.cx, self.cy, self.ir, start_angle + border_angle);
            sink.arc_to(ir, ir, 0.0, 0, 0, point.x, point.y);

            // 左下圆角
            let point = get_pie_point(self.cx, self.cy, self.ir + border_radius, start_angle);
            sink.arc_to(border_radius, border_radius, 0.0, 0, 1, point.x, point.y);
        }

        sink.close();
    }
    /// Writes the SVG path data for this pie slice into `out`.
    pub(crate) fn write_path(&self, out: &mut String) {
        let mut pb = PathBuilder::new(out);
        self.emit_path(&mut pb);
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
    pub(crate) fn emit_svg(
        &self,
        sink: &mut impl TagSink,
        grad_seen: Option<&mut HashSet<String>>,
    ) {
        emit_filled_path_svg(
            sink,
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
    pub(crate) fn write_svg(&self, out: &mut String, grad_seen: Option<&mut HashSet<String>>) {
        let mut sink = StringSink::new(out);
        self.emit_svg(&mut sink, grad_seen);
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
    /// `data-*` attributes, see [`Rect::dataset`](crate::Rect::dataset).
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
    /// Emits path commands for the sector outline into `sink`.
    pub(crate) fn emit_path(&self, sink: &mut impl PathSink) {
        let r = self.r.max(0.0);
        let ir = self.ir.clamp(0.0, r);
        // A backwards sweep is the same shape started from its other end.
        let (start, delta) = if self.delta < 0.0 {
            (self.start_angle + self.delta, -self.delta)
        } else {
            (self.start_angle, self.delta)
        };
        let end = start + delta;

        // The whole ring: an arc cannot end where it starts, so each circle
        // is two halves; the hole runs the other way round to stay empty.
        if delta >= 360.0 {
            let p_start = get_pie_point(self.cx, self.cy, r, start);
            let p_mid = get_pie_point(self.cx, self.cy, r, start + 180.0);
            sink.move_to(p_start.x, p_start.y);
            sink.arc_to(r, r, 0.0, 1, 1, p_mid.x, p_mid.y);
            sink.arc_to(r, r, 0.0, 1, 1, p_start.x, p_start.y);
            sink.close();
            if ir > 0.0 {
                let p_start = get_pie_point(self.cx, self.cy, ir, start);
                let p_mid = get_pie_point(self.cx, self.cy, ir, start + 180.0);
                sink.move_to(p_start.x, p_start.y);
                sink.arc_to(ir, ir, 0.0, 1, 0, p_mid.x, p_mid.y);
                sink.arc_to(ir, ir, 0.0, 1, 0, p_start.x, p_start.y);
                sink.close();
            }
            return;
        }

        let large = u8::from(delta > 180.0);
        let cap = (r - ir) / 2.0;
        let p_r_start = get_pie_point(self.cx, self.cy, r, start);
        let p_r_end = get_pie_point(self.cx, self.cy, r, end);
        sink.move_to(p_r_start.x, p_r_start.y);
        sink.arc_to(r, r, 0.0, large, 1, p_r_end.x, p_r_end.y);

        // Down the far end, round or straight.
        let p_ir_end = get_pie_point(self.cx, self.cy, ir, end);
        if self.round_cap {
            sink.arc_to(cap, cap, 0.0, 0, 1, p_ir_end.x, p_ir_end.y);
        } else {
            sink.line_to(p_ir_end.x, p_ir_end.y);
        }
        // Back along the inner edge; a wedge has only its tip there.
        if ir > 0.0 {
            let p_ir_start = get_pie_point(self.cx, self.cy, ir, start);
            sink.arc_to(ir, ir, 0.0, large, 0, p_ir_start.x, p_ir_start.y);
        }
        if self.round_cap {
            sink.arc_to(cap, cap, 0.0, 0, 1, p_r_start.x, p_r_start.y);
        }
        sink.close();
    }
    /// Writes the outline of the sector as path data into `out`.
    pub(crate) fn write_path(&self, out: &mut String) {
        let mut pb = PathBuilder::new(out);
        self.emit_path(&mut pb);
    }
    /// The outline of the sector as path data.
    #[cfg(test)]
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
    pub(crate) fn emit_svg(
        &self,
        sink: &mut impl TagSink,
        grad_seen: Option<&mut HashSet<String>>,
    ) {
        emit_filled_path_svg(
            sink,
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
    pub(crate) fn write_svg(&self, out: &mut String, grad_seen: Option<&mut HashSet<String>>) {
        let mut sink = StringSink::new(out);
        self.emit_svg(&mut sink, grad_seen);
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
    /// `data-*` attributes, see [`Rect::dataset`](crate::Rect::dataset).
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
    /// Emits path commands for the ribbon outline into `sink`.
    pub(crate) fn emit_path(&self, sink: &mut impl PathSink) {
        let r = self.r.max(0.0);
        // An arc cannot end where it starts: a full turn stops just short.
        let ordered = |(a, b): (f32, f32)| {
            let (from, to) = if a <= b { (a, b) } else { (b, a) };
            (from, to.min(from + 359.9))
        };
        let (source, target) = (ordered(self.source), ordered(self.target));
        let p_s0 = get_pie_point(self.cx, self.cy, r, source.0);
        let p_s1 = get_pie_point(self.cx, self.cy, r, source.1);
        sink.move_to(p_s0.x, p_s0.y);
        sink.arc_to(
            r,
            r,
            0.0,
            u8::from(source.1 - source.0 > 180.0),
            1,
            p_s1.x,
            p_s1.y,
        );
        if source == target {
            sink.quad_to(self.cx, self.cy, p_s0.x, p_s0.y);
            sink.close();
            return;
        }
        let p_t0 = get_pie_point(self.cx, self.cy, r, target.0);
        let p_t1 = get_pie_point(self.cx, self.cy, r, target.1);
        sink.quad_to(self.cx, self.cy, p_t0.x, p_t0.y);
        sink.arc_to(
            r,
            r,
            0.0,
            u8::from(target.1 - target.0 > 180.0),
            1,
            p_t1.x,
            p_t1.y,
        );
        sink.quad_to(self.cx, self.cy, p_s0.x, p_s0.y);
        sink.close();
    }
    /// Writes the outline of the ribbon as path data into `out`.
    pub(crate) fn write_path(&self, out: &mut String) {
        let mut pb = PathBuilder::new(out);
        self.emit_path(&mut pb);
    }
    /// The outline of the ribbon as path data: along the first arc, across
    /// to the second one, along it, and back.
    #[cfg(test)]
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
    pub(crate) fn emit_svg(
        &self,
        sink: &mut impl TagSink,
        grad_seen: Option<&mut HashSet<String>>,
    ) {
        emit_filled_path_svg(
            sink,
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
    pub(crate) fn write_svg(&self, out: &mut String, grad_seen: Option<&mut HashSet<String>>) {
        let mut sink = StringSink::new(out);
        self.emit_svg(&mut sink, grad_seen);
    }
}
