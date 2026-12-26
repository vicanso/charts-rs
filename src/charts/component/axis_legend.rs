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

use super::Component;
use super::shapes::{Circle, Line, Rect, Text};
use super::svg::*;
use crate::charts::color::*;
use crate::charts::common::*;
use crate::charts::error::Result;
use crate::charts::font;
use crate::charts::measure_text_width_family;
use crate::charts::path::*;
use crate::charts::util::*;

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
    /// The lines the grid is drawn as, in paint order, for a renderer other
    /// than SVG.
    pub fn primitives(&self) -> Vec<Component> {
        if self.color.is_none_or(|c| c.is_transparent()) {
            return vec![];
        }
        let stroke_dash_array = self.stroke_dash_array.clone().filter(|d| !d.is_empty());
        self.segments()
            .into_iter()
            .map(|(left, top, right, bottom)| {
                Component::Line(Line {
                    color: self.color,
                    stroke_width: self.stroke_width,
                    left,
                    top,
                    right,
                    bottom,
                    stroke_dash_array: stroke_dash_array.clone(),
                    ..Default::default()
                })
            })
            .collect()
    }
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
    /// Streams the grid SVG fragment directly into `sink`.
    pub(crate) fn emit_svg(&self, sink: &mut impl TagSink) {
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
        let mut w = TagWriter::open(sink, TAG_PATH);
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
    /// Streams the grid SVG fragment directly into `out`.
    pub(crate) fn write_svg(&self, out: &mut String) {
        let mut sink = StringSink::new(out);
        self.emit_svg(&mut sink);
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
    /// The axis line, its ticks and its labels, as the lines and texts it is
    /// drawn as, in paint order, for a renderer other than SVG. Built from
    /// the same parts as [`svg`](Self::svg) and sketch mode.
    pub fn primitives(&self) -> Result<Vec<Component>> {
        let AxisParts {
            is_transparent: _,
            segments,
            texts,
        } = self.build_parts()?;
        let has_stroke =
            self.stroke_width > 0.0 && self.stroke_color.is_some_and(|c| !c.is_transparent());
        let lines = has_stroke.then_some(segments).into_iter().flatten().map(
            |(left, top, right, bottom)| {
                Component::Line(Line {
                    color: self.stroke_color,
                    stroke_width: self.stroke_width,
                    left,
                    top,
                    right,
                    bottom,
                    stroke_dash_array: None,
                    ..Default::default()
                })
            },
        );
        let texts = texts
            .into_iter()
            .filter(|t| !t.spans.is_empty() || !t.text.is_empty())
            .map(Component::Text);
        Ok(lines.chain(texts).collect())
    }
    pub(crate) fn build_parts(&self) -> Result<AxisParts> {
        self.build_parts_with(false)
    }
    /// Computes the geometry and label elements of this axis so standard SVG,
    /// adaptive lockstep pairing, and sketch lowering share identical layout.
    pub(crate) fn build_parts_with(&self, retain_transparent: bool) -> Result<AxisParts> {
        let left = self.left;
        let top = self.top;
        let width = self.width;
        let height = self.height;
        let tick_length = self.tick_length;

        let is_transparent = self
            .stroke_color
            .is_some_and(|color| color.is_transparent())
            && !retain_transparent;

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
    #[allow(dead_code)]
    pub(crate) fn write_svg_with_options(
        &self,
        out: &mut String,
        default_font: Option<&str>,
        text_as_paths: bool,
    ) -> Result<()> {
        let mut sink = StringSink::new(out);
        self.emit_svg_with_flags(&mut sink, default_font, text_as_paths, false)
    }
    pub(crate) fn emit_svg_with_flags(
        &self,
        sink: &mut impl TagSink,
        default_font: Option<&str>,
        text_as_paths: bool,
        retain_transparent: bool,
    ) -> Result<()> {
        let AxisParts {
            is_transparent: _,
            segments: line_segments,
            texts,
        } = self.build_parts_with(retain_transparent)?;
        if !line_segments.is_empty() {
            let mut w = TagWriter::open(sink, TAG_PATH);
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
            if !retain_transparent
                && non_empty.len() >= 2
                && let Some(first) = first
                && first.font_color.is_some()
                && non_empty.iter().all(|t| t.font_color == first.font_color)
            {
                let mut w = TagWriter::open(sink, TAG_GROUP);
                w.color(ATTR_FILL, ATTR_FILL_OPACITY, first.font_color);
                w.close_with_fn(|sink| {
                    for t in &non_empty {
                        t.emit_svg_as_paths(sink, default_font, false);
                    }
                });
            } else {
                for t in &non_empty {
                    t.emit_svg_as_paths(sink, default_font, true);
                }
            }
            return Ok(());
        }
        if non_empty.len() == 1 {
            non_empty[0].emit_svg_with_options(sink, default_font, false);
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
                let mut w = TagWriter::open(sink, TAG_GROUP);
                w.opt_float(ATTR_FONT_SIZE, first.font_size)
                    .opt_text(ATTR_FONT_WEIGHT, group_font_weight)
                    .opt_text(ATTR_TEXT_ANCHOR, group_anchor)
                    .opt_text(ATTR_FONT_FAMILY, group_font_family)
                    .color(ATTR_FILL, ATTR_FILL_OPACITY, first.font_color);
                w.close_with_fn(|sink| {
                    for t in &non_empty {
                        t.emit_svg_in_group_with_options(sink, !all_same_anchor, None, false);
                    }
                });
            } else {
                for t in &non_empty {
                    t.emit_svg_with_options(sink, default_font, false);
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
    /// The marker and the label of the entry, as the shapes and the text it
    /// is drawn as, in paint order, for a renderer other than SVG.
    pub fn primitives(&self) -> Vec<Component> {
        let mut primitives = self.marker();
        if !self.text.is_empty() {
            primitives.push(Component::Text(Text {
                text: self.text.clone(),
                font_family: (!self.font_family.is_empty()).then(|| self.font_family.clone()),
                font_size: Some(self.font_size),
                font_color: self.font_color,
                font_weight: self.font_weight.clone(),
                x: Some(self.left + LEGEND_WIDTH + LEGEND_TEXT_MARGIN),
                y: Some(self.top + self.font_size),
                ..Default::default()
            }));
        }
        primitives
    }
    /// The marker's shapes: a rect, a circle, or a line with a dot on it.
    /// The one place they are laid out; sketch mode draws them too.
    pub(crate) fn marker(&self) -> Vec<Component> {
        let stroke_width = 2.0;
        match self.category {
            LegendCategory::Rect | LegendCategory::RoundRect => {
                let height = 10.0_f32;
                let round = (self.category == LegendCategory::RoundRect).then_some(2.0);
                vec![Component::Rect(Rect {
                    color: self.stroke_color,
                    fill: self.stroke_color.map(|c| c.into()),
                    left: self.left,
                    top: self.top + (LEGEND_HEIGHT - height) / 2.0,
                    width: LEGEND_WIDTH,
                    height,
                    rx: round,
                    ry: round,
                    ..Default::default()
                })]
            }
            LegendCategory::Circle => vec![Component::Circle(Circle {
                stroke_width,
                stroke_color: self.stroke_color,
                fill: self.fill,
                cx: self.left + LEGEND_WIDTH * 0.6,
                cy: self.top + LEGEND_HEIGHT / 2.0,
                r: 5.5,
                ..Default::default()
            })],
            LegendCategory::Normal => vec![
                Component::Line(Line {
                    stroke_width,
                    color: self.stroke_color,
                    left: self.left,
                    top: self.top + LEGEND_HEIGHT / 2.0,
                    right: self.left + LEGEND_WIDTH,
                    bottom: self.top + LEGEND_HEIGHT / 2.0,
                    ..Default::default()
                }),
                Component::Circle(Circle {
                    stroke_width,
                    stroke_color: self.stroke_color,
                    fill: self.fill,
                    cx: self.left + LEGEND_WIDTH / 2.0,
                    cy: self.top + LEGEND_HEIGHT / 2.0,
                    r: 5.5,
                    ..Default::default()
                }),
            ],
        }
    }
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
    #[allow(dead_code)]
    pub(crate) fn write_svg_with_options(
        &self,
        out: &mut String,
        default_font: Option<&str>,
        in_text_group: bool,
        text_as_paths: bool,
    ) {
        let mut sink = StringSink::new(out);
        self.emit_svg_with_options(&mut sink, default_font, in_text_group, text_as_paths);
    }
    pub(crate) fn emit_svg_with_options(
        &self,
        sink: &mut impl TagSink,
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
                .emit_svg(sink, None);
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
                .emit_svg(sink, None);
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
                .emit_svg(sink);
            }
            _ => {
                let mut w = TagWriter::open(sink, TAG_GROUP);
                w.color(ATTR_STROKE, ATTR_STROKE_OPACITY, self.stroke_color)
                    .stroke_width(stroke_width, false);
                w.close_with_fn(|sink| {
                    Line {
                        left: self.left,
                        top: self.top + LEGEND_HEIGHT / 2.0,
                        right: self.left + LEGEND_WIDTH,
                        bottom: self.top + LEGEND_HEIGHT / 2.0,
                        ..Default::default()
                    }
                    .emit_bare(sink);
                    let mut cw = TagWriter::open(sink, TAG_CIRCLE);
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
                            cw.static_attr(ATTR_FILL, "none");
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
                label.emit_svg_as_paths(sink, default_font, !in_text_group);
                return;
            }
            let mut w = TagWriter::open(sink, TAG_TEXT);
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
            w.close_with_fn(|sink| sink.escaped_text(&self.text));
        }
    }
    /// Renders the component to an SVG fragment.
    pub fn svg(&self) -> String {
        let mut out = String::new();
        self.write_svg(&mut out);
        out
    }
}
