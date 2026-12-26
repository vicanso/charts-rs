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

//! Unified vertical & horizontal bar, lollipop, dumbbell, and mixed-line plot
//! rendering built on an orthogonal `(band, value)` coordinate transform.

use std::borrow::Cow;

use super::{
    ChartBase, LabelBoxes, LineAnimState, XAxisMode, axis_value_params, get_y_axis_config,
    mark_statistics, y_axis_split_number,
};
use crate::charts::canvas::{self, Canvas};
use crate::charts::color::*;
use crate::charts::common::*;
use crate::charts::component::*;
use crate::charts::measure_text_width_family;
use crate::charts::util::*;
use crate::charts::x_axis::ContinuousX;

/// Bar orientation along the Cartesian frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Orientation {
    Vertical,
    Horizontal,
}

/// Bar-family visual options passed by `BarChart` and `HorizontalBarChart`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BarPlotSpec {
    pub orientation: Orientation,
    pub radius: Option<f32>,
    pub series_label_position: Option<Position>,
    pub bar_style: BarStyle,
}

/// Orthogonal transform between `(band, value)` coordinates inside a plot box
/// and screen `(x, y)` coordinates.
#[derive(Clone, Copy)]
struct PlotTransform {
    orientation: Orientation,
    plot_width: f32,
    plot_height: f32,
}

impl PlotTransform {
    fn new(orientation: Orientation, plot_width: f32, plot_height: f32) -> Self {
        Self {
            orientation,
            plot_width: plot_width.max(0.0),
            plot_height: plot_height.max(0.0),
        }
    }

    fn band_extent(&self) -> f32 {
        match self.orientation {
            Orientation::Vertical => self.plot_width,
            Orientation::Horizontal => self.plot_height,
        }
    }

    fn value_extent(&self) -> f32 {
        match self.orientation {
            Orientation::Vertical => self.plot_height,
            Orientation::Horizontal => self.plot_width,
        }
    }

    fn point(&self, band_pos: f32, val_pos: f32) -> Point {
        match self.orientation {
            Orientation::Vertical => (band_pos, val_pos).into(),
            Orientation::Horizontal => (val_pos, band_pos).into(),
        }
    }

    fn rect_bounds(
        &self,
        band_start: f32,
        band_span: f32,
        v_end: f32,
        v_base: f32,
    ) -> (f32, f32, f32, f32) {
        let v_lo = v_end.min(v_base);
        let v_span = (v_base - v_end).abs();
        match self.orientation {
            Orientation::Vertical => (band_start, v_lo, band_span, v_span),
            Orientation::Horizontal => (v_lo, band_start, v_span, band_span),
        }
    }

    fn zero_pos(&self, values: &AxisValues) -> f32 {
        let extent = self.value_extent();
        let raw = match self.orientation {
            Orientation::Vertical => values.get_offset_height(0.0, extent).clamp(0.0, extent),
            Orientation::Horizontal => {
                (extent - values.get_offset_height(0.0, extent)).clamp(0.0, extent)
            }
        };
        if raw.is_finite() {
            raw
        } else {
            match self.orientation {
                Orientation::Vertical => extent,
                Orientation::Horizontal => 0.0,
            }
        }
    }

    fn value_pos(&self, values: &AxisValues, zero: f32, value: f32) -> f32 {
        let extent = self.value_extent();
        match self.orientation {
            Orientation::Vertical => values.get_offset_height(value, extent),
            Orientation::Horizontal => {
                if value == 0.0 {
                    zero
                } else {
                    extent - values.get_offset_height(value, extent)
                }
            }
        }
    }

    fn band_start(
        &self,
        base: &ChartBase,
        series: &Series,
        actual_i: usize,
        band_count: usize,
        unit_band: f32,
        x_scale: Option<&ContinuousX>,
    ) -> Option<f32> {
        match self.orientation {
            Orientation::Vertical => match x_scale {
                Some(scale) => base
                    .x_value(series, actual_i)
                    .map(|x| scale.px(x) - unit_band / 2.0),
                None => Some(unit_band * actual_i as f32),
            },
            Orientation::Horizontal => Some(unit_band * (band_count - actual_i - 1) as f32),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_error_bar(
        &self,
        c: &mut Canvas,
        band_center: f32,
        lo: f32,
        hi: f32,
        cap: f32,
        color: Color,
        stroke_width: f32,
    ) {
        let mut seg = |a: (f32, f32), b: (f32, f32)| {
            let p0 = self.point(a.0, a.1);
            let p1 = self.point(b.0, b.1);
            c.line(Line {
                color: Some(color),
                left: p0.x,
                top: p0.y,
                right: p1.x,
                bottom: p1.y,
                stroke_width,
                ..Default::default()
            });
        };
        seg((band_center, lo), (band_center, hi));
        seg((band_center - cap, lo), (band_center + cap, lo));
        seg((band_center - cap, hi), (band_center + cap, hi));
    }
}

struct BarErrorBar {
    band_center: f32,
    lo: f32,
    hi: f32,
    width: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HBarLabelSide {
    Default,
    LeftOfDot,
    RightOfDot,
}

struct HBarLabel {
    point: Point,
    text: String,
    side: HBarLabelSide,
    dot_r: f32,
    extends_left: bool,
}

struct SlotAssignment<'a> {
    series_idx: usize,
    series: &'a Series,
    slot_index: Option<usize>,
    acc_index: Option<usize>,
}

struct AssignedSlots<'a> {
    items: Vec<SlotAssignment<'a>>,
    stack_count: usize,
    slot_count: usize,
    has_line_series: bool,
}

/// Renders either a vertical (`BarChart`) or horizontal (`HorizontalBarChart`)
/// bar-family chart onto a new `Canvas`.
pub(crate) fn render_bar_plot(
    base: &ChartBase,
    y_axis_configs: &[YAxisConfig],
    mut spec: BarPlotSpec,
) -> canvas::Result<Canvas> {
    let mut owned_base: Option<ChartBase> = None;
    let mut owned_y: Option<Vec<YAxisConfig>> = None;

    if spec.bar_style == BarStyle::Dumbbell && base.series_list.iter().any(|s| s.stack.is_some()) {
        let mut cloned = base.clone();
        for s in &mut cloned.series_list {
            s.stack = None;
        }
        owned_base = Some(cloned);
    }

    if owned_base.as_ref().unwrap_or(base).stack_percent {
        let mut cloned = owned_base.take().unwrap_or_else(|| base.clone());
        let mut ys = y_axis_configs.to_vec();
        cloned.apply_stack_percent(&mut ys);
        if spec.series_label_position.is_none() {
            spec.series_label_position = Some(Position::Inside);
        }
        owned_base = Some(cloned);
        owned_y = Some(ys);
    }

    let base_ref: Cow<'_, ChartBase> = match owned_base {
        Some(b) => Cow::Owned(b),
        None => Cow::Borrowed(base),
    };
    let y_ref: Cow<'_, [YAxisConfig]> = match owned_y {
        Some(y) => Cow::Owned(y),
        None => Cow::Borrowed(y_axis_configs),
    };

    match spec.orientation {
        Orientation::Vertical => render_vertical(&base_ref, &y_ref, &spec),
        Orientation::Horizontal => render_horizontal(&base_ref, &y_ref, &spec),
    }
}

fn resolve_point_color(
    base: &ChartBase,
    series: &Series,
    series_idx: usize,
    point_idx: usize,
) -> Color {
    if let Some(colors) = &series.colors
        && let Some(Some(color)) = colors.get(point_idx)
    {
        return *color;
    }
    get_color(&base.series.colors, series.index.unwrap_or(series_idx))
}

#[allow(clippy::too_many_arguments)]
fn draw_bar_dot(
    base: &ChartBase,
    c: &mut Canvas,
    cx: f32,
    cy: f32,
    r: f32,
    color: Color,
    tooltip_text: Option<String>,
    dataset: Vec<(String, String)>,
    anim_style: Option<String>,
) {
    let show_css_tip = !base.tooltip.title_only;
    let mut classes: Vec<&str> = vec![];
    if anim_style.is_some() {
        classes.push("bar-fade");
    }
    if tooltip_text.is_some() && show_css_tip {
        classes.push("ct-trigger");
    }
    c.circle(Circle {
        stroke_color: Some(color),
        fill: Some(color),
        cx,
        cy,
        r,
        class: (!classes.is_empty()).then(|| classes.join(" ")),
        style: anim_style,
        title: tooltip_text.clone(),
        dataset,
        ..Default::default()
    });
    if show_css_tip && let Some(text) = tooltip_text {
        c.text_unmeasured(Text {
            text,
            class: Some("ct-tip".to_string()),
            font_weight: base.tooltip.font.weight.clone(),
            font_family: Some(base.font_family.clone()),
            font_color: Some(base.tooltip_font_color(base.series.label.font.color)),
            font_size: Some(base.tooltip_font_size(base.series.label.font.size)),
            x: Some(cx),
            y: Some(cy - r),
            dy: Some(-4.0),
            text_anchor: Some("middle".to_string()),
            ..Default::default()
        });
    }
}

fn draw_error_bars(
    base: &ChartBase,
    tf: PlotTransform,
    c: &mut Canvas,
    error_bars: &[BarErrorBar],
    cap: f32,
) {
    for eb in error_bars {
        tf.draw_error_bar(
            c,
            eb.band_center,
            eb.lo,
            eb.hi,
            cap,
            base.series.label.font.color,
            eb.width,
        );
    }
}

fn axis_values_for<'a>(series: &Series, axes: &'a [&'a AxisValues]) -> &'a AxisValues {
    if series.y_axis_index >= axes.len() {
        axes[0]
    } else {
        axes[series.y_axis_index]
    }
}

/// Assigns visual group slots and stack accumulator indices.
/// `stacks_first = false` preserves first-seen order (vertical);
/// `stacks_first = true` numbers stacks `0..stack_count` before unstacked bars (horizontal).
fn assign_slots<'a>(series_list: &[&'a Series], stacks_first: bool) -> AssignedSlots<'a> {
    let mut stack_keys: Vec<(&str, usize)> = vec![];
    let mut items: Vec<SlotAssignment<'a>> = Vec::with_capacity(series_list.len());
    let mut slot_count = 0_usize;
    let mut unstacked_count = 0_usize;
    let mut has_line_series = false;

    for (idx, &series) in series_list.iter().enumerate() {
        if series.category == Some(SeriesCategory::Line) {
            has_line_series = true;
            items.push(SlotAssignment {
                series_idx: idx,
                series,
                slot_index: None,
                acc_index: None,
            });
            continue;
        }
        if let Some(ref stack) = series.stack {
            let key = (stack.as_str(), series.y_axis_index);
            let existing = stack_keys.iter().position(|&k| k == key);
            if stacks_first {
                let stack_idx = existing.unwrap_or(stack_keys.len());
                if existing.is_none() {
                    stack_keys.push(key);
                }
                items.push(SlotAssignment {
                    series_idx: idx,
                    series,
                    slot_index: Some(stack_idx),
                    acc_index: Some(stack_idx),
                });
            } else if let Some(pos) = existing {
                items.push(SlotAssignment {
                    series_idx: idx,
                    series,
                    slot_index: Some(pos),
                    acc_index: Some(pos),
                });
            } else {
                let acc_idx = stack_keys.len();
                stack_keys.push(key);
                items.push(SlotAssignment {
                    series_idx: idx,
                    series,
                    slot_index: Some(slot_count),
                    acc_index: Some(acc_idx),
                });
                slot_count += 1;
            }
        } else {
            let slot = if stacks_first {
                let s = unstacked_count;
                unstacked_count += 1;
                s
            } else {
                let s = slot_count;
                slot_count += 1;
                s
            };
            items.push(SlotAssignment {
                series_idx: idx,
                series,
                slot_index: Some(slot),
                acc_index: None,
            });
        }
    }

    let stack_count = stack_keys.len();
    if stacks_first {
        for item in &mut items {
            if item.acc_index.is_none()
                && let Some(ref mut s) = item.slot_index
            {
                *s += stack_count;
            }
        }
        slot_count = unstacked_count + stack_count;
    }

    AssignedSlots {
        items,
        stack_count,
        slot_count,
        has_line_series,
    }
}

fn bar_band_geometry(unit_band: f32, slot_count: usize) -> (f32, f32, f32) {
    let margin = 5.0_f32;
    let gap = 3.0_f32;
    let min_thickness = 1.0_f32;
    let margin_total = margin * 2.0;
    let gap_total = gap * (slot_count - 1) as f32;
    let spacing = margin_total + gap_total;
    let scale = ((unit_band - min_thickness * slot_count as f32) / spacing).clamp(0.0, 1.0);
    let margin = margin * scale;
    let gap = gap * scale;
    let bar_thickness = (unit_band - spacing * scale) / slot_count as f32;
    (margin, gap, bar_thickness)
}

fn render_vertical(
    base: &ChartBase,
    y_axis_configs: &[YAxisConfig],
    spec: &BarPlotSpec,
) -> canvas::Result<Canvas> {
    let c = base.new_canvas();
    let has_bars = base
        .series_list
        .iter()
        .any(|s| s.category != Some(SeriesCategory::Line));
    let x_mode = if has_bars {
        XAxisMode::Bands
    } else {
        XAxisMode::Points
    };
    let mut bar_series_list = vec![];
    let mut line_series_list = vec![];
    for item in &base.series_list {
        if item.category == Some(SeriesCategory::Line) {
            line_series_list.push(item);
        } else {
            bar_series_list.push(item);
        }
    }

    let layout = base.layout_cartesian(c, y_axis_configs, x_mode, &line_series_list);
    let c = layout.canvas.clone();
    let y_axis_values_list = [&layout.left, &layout.right];
    let max_height = layout.max_height;
    let axis_height = layout.axis_height;
    let mut plot = layout.plot();
    let tf = PlotTransform::new(Orientation::Vertical, plot.width(), max_height);

    let mut bar_series_labels_list = if bar_series_list.is_empty() {
        vec![]
    } else {
        let unit_width = match layout.x.as_ref() {
            Some(scale) => scale.band_width,
            None => plot.width() / layout.x_count as f32,
        }
        .max(0.0);
        if spec.bar_style == BarStyle::Dumbbell {
            render_vertical_dumbbell(
                base,
                tf,
                &mut plot,
                &bar_series_list,
                &y_axis_values_list,
                layout.x_count,
                layout.x.as_ref(),
                unit_width,
            )
        } else {
            let slots = assign_slots(&bar_series_list, false);
            if slots.slot_count == 0 {
                vec![]
            } else {
                render_vertical_bars_or_lollipops(
                    base,
                    tf,
                    &mut plot,
                    &slots,
                    &y_axis_values_list,
                    layout.x_count,
                    layout.x.as_ref(),
                    unit_width,
                    spec,
                )
            }
        }
    };

    let (mut line_series_labels_list, line_anim_css) = base.render_line(
        layout.plot(),
        &line_series_list,
        &y_axis_values_list,
        max_height,
        axis_height,
        layout.x_count,
        layout.x.as_ref(),
        base.animation.as_ref(),
        base.tooltip.show,
    );

    bar_series_labels_list.append(&mut line_series_labels_list);
    base.render_series_label(layout.plot(), bar_series_labels_list);

    let all_series: Vec<&Series> = base.series_list.iter().collect();
    base.render_mark_line(layout.plot(), &all_series, &y_axis_values_list, max_height);

    let css = build_bar_css(
        base,
        !bar_series_list.is_empty(),
        spec.bar_style,
        &line_anim_css,
        false,
    );
    if css.is_empty() {
        Ok(c)
    } else {
        Ok(c.with_style(&css))
    }
}

#[allow(clippy::too_many_arguments)]
fn render_vertical_dumbbell(
    base: &ChartBase,
    tf: PlotTransform,
    c1: &mut Canvas,
    series_list: &[&Series],
    axes: &[&AxisValues],
    band_count: usize,
    x_scale: Option<&ContinuousX>,
    unit_width: f32,
) -> Vec<Vec<SeriesLabel>> {
    struct DumbbellPoint<'a> {
        series_idx: usize,
        series: &'a Series,
        actual_i: usize,
        point_idx: usize,
        value: f32,
        cx: f32,
        y: f32,
        axis_values: &'a AxisValues,
    }

    let animation = base.animation.as_ref();
    let tooltip = base.tooltip.show;
    let mut category_ys: Vec<Vec<(f32, f32, usize)>> = vec![vec![]; band_count];
    let mut dots: Vec<Vec<DumbbellPoint<'_>>> = Vec::with_capacity(series_list.len());

    for (series_idx, &series) in series_list.iter().enumerate() {
        let axis_values = axis_values_for(series, axes);
        let mut series_dots = vec![];
        for (i, value) in series.iter_values().enumerate() {
            if value == NIL_VALUE {
                continue;
            }
            let actual_i = match x_scale {
                Some(_) => base.x_slot(series, i),
                None => i.saturating_add(series.start_index),
            };
            if actual_i >= band_count {
                continue;
            }
            let Some(band_left) =
                tf.band_start(base, series, actual_i, band_count, unit_width, x_scale)
            else {
                continue;
            };
            let cx = band_left + unit_width / 2.0;
            let y = axis_values.get_offset_height(value, tf.plot_height);
            category_ys[actual_i].push((cx, y, series_idx));
            series_dots.push(DumbbellPoint {
                series_idx,
                series,
                actual_i,
                point_idx: i,
                value,
                cx,
                y,
                axis_values,
            });
        }
        dots.push(series_dots);
    }

    let mut bottom_series: Vec<Option<usize>> = vec![None; band_count];
    for (actual_i, pts) in category_ys.iter().enumerate() {
        if pts.len() < 2 {
            continue;
        }
        let cx = pts[0].0;
        let min_y = pts.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
        let max_y = pts.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
        bottom_series[actual_i] = pts.iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|p| p.2);
        c1.line(Line {
            color: Some(base.x_axis.stroke_color),
            left: cx,
            top: min_y,
            right: cx,
            bottom: max_y,
            stroke_width: 3.0,
            class: animation.map(|_| "bar-fade".to_string()),
            style: animation.map(|a| a.delay_style(actual_i)),
            ..Default::default()
        });
    }

    let r = (unit_width * 0.15).clamp(3.0, 6.0);
    let font_size = base.series.label.font.size;
    let label_series_count = series_list.iter().filter(|s| s.label_show).count();
    let mut series_labels_list = Vec::with_capacity(label_series_count);
    let mut error_bars: Vec<BarErrorBar> = vec![];

    for series_dots in dots {
        let Some(first) = series_dots.first() else {
            continue;
        };
        let label_show = first.series.label_show;
        let mut series_labels = if label_show {
            Vec::with_capacity(series_dots.len())
        } else {
            Vec::new()
        };
        let error_bar_width = SeriesBand::error_bar_width(first.series.error_bar.as_ref());
        for dot in series_dots {
            let color = resolve_point_color(base, dot.series, dot.series_idx, dot.point_idx);
            let label = if label_show || tooltip {
                base.format_series_label(dot.series, dot.actual_i, dot.value)
            } else {
                String::new()
            };
            let mut dataset = base.point_dataset(dot.series, dot.actual_i, dot.value);
            let mut range = String::new();
            if let Some((lower, upper)) = dot
                .series
                .error_bar
                .as_ref()
                .and_then(|e| e.bounds(dot.point_idx))
            {
                error_bars.push(BarErrorBar {
                    band_center: dot.cx,
                    lo: dot.axis_values.get_offset_height(lower, tf.plot_height),
                    hi: dot.axis_values.get_offset_height(upper, tf.plot_height),
                    width: error_bar_width,
                });
                let (lower, upper) = (format_float(lower), format_float(upper));
                if tooltip {
                    range = format!(" ({lower} – {upper})");
                }
                dataset.push(("lower".to_string(), lower));
                dataset.push(("upper".to_string(), upper));
            }
            let tooltip_text = tooltip.then(|| format!("{}: {}{}", dot.series.name, label, range));
            draw_bar_dot(
                base,
                c1,
                dot.cx,
                dot.y,
                r,
                color,
                tooltip_text,
                dataset,
                animation.map(|a| a.delay_style(dot.actual_i)),
            );
            if dot.series.label_show {
                let is_bottom = bottom_series[dot.actual_i] == Some(dot.series_idx);
                if is_bottom && dot.y + r + font_size > tf.plot_height - 2.0 {
                    let width = measure_text_width_family(&base.font_family, font_size, &label)
                        .map(|b| b.width())
                        .unwrap_or_default();
                    let right_limit = c1.width() + c1.margin.right - 2.0;
                    let left_limit = -c1.margin.left + 2.0;
                    let label_left = if dot.cx + r + 5.0 + width <= right_limit {
                        dot.cx + r + 5.0
                    } else {
                        (dot.cx - r - 5.0 - width).max(left_limit)
                    };
                    series_labels.push(SeriesLabel {
                        point: (
                            label_left + width / 2.0,
                            (dot.y + font_size * 0.35 + 8.0).min(tf.plot_height + 4.0),
                        )
                            .into(),
                        text: label,
                    });
                } else {
                    let label_y = if is_bottom {
                        dot.y + r + font_size + 8.0
                    } else {
                        dot.y - r
                    };
                    series_labels.push(SeriesLabel {
                        point: (dot.cx, label_y).into(),
                        text: label,
                    });
                }
            }
        }
        if label_show {
            series_labels_list.push(series_labels);
        }
    }

    draw_error_bars(base, tf, c1, &error_bars, r.clamp(2.0, 6.0));
    series_labels_list
}

#[allow(clippy::too_many_arguments)]
fn render_vertical_bars_or_lollipops(
    base: &ChartBase,
    tf: PlotTransform,
    c1: &mut Canvas,
    slots: &AssignedSlots<'_>,
    axes: &[&AxisValues],
    band_count: usize,
    x_scale: Option<&ContinuousX>,
    unit_width: f32,
    spec: &BarPlotSpec,
) -> Vec<Vec<SeriesLabel>> {
    let animation = base.animation.as_ref();
    let tooltip = base.tooltip.show;
    let label_inside = spec.series_label_position == Some(Position::Inside);
    let (bar_margin, bar_gap, bar_width) = bar_band_geometry(unit_width, slots.slot_count);
    let half_bar_width = bar_width / 2.0;

    let mut stack_acc: Vec<Vec<(f32, f32)>> =
        vec![vec![(0.0_f32, 0.0_f32); band_count]; slots.stack_count];
    let label_series_count = slots.items.iter().filter(|i| i.series.label_show).count();
    let mut series_labels_list = Vec::with_capacity(label_series_count);
    let mut error_bars: Vec<BarErrorBar> = vec![];

    let tip_font_color = base.tooltip_font_color(base.series.label.font.color);
    let tip_font_size = base.tooltip_font_size(base.series.label.font.size);
    let show_css_tip = tooltip && !base.tooltip.title_only;
    let bar_class_str: Option<&'static str> = match (animation.is_some(), show_css_tip) {
        (true, true) => Some("bar-anim ct-trigger"),
        (true, false) => Some("bar-anim"),
        (false, true) => Some("ct-trigger"),
        (false, false) => None,
    };
    let label_font_size = base.series.label.font.size;
    let head_r = (bar_width / 2.0).clamp(3.0, 6.0);

    for item in &slots.items {
        let Some(slot_index) = item.slot_index else {
            continue;
        };
        let series = item.series;
        let axis_values = axis_values_for(series, axes);
        let zero_y = tf.zero_pos(axis_values);

        let mut series_labels = if series.label_show {
            Vec::with_capacity(series.data.len())
        } else {
            Vec::new()
        };
        let error_bar_width = SeriesBand::error_bar_width(series.error_bar.as_ref());
        let format_point = series.label_show || tooltip;
        for (i, value) in series.iter_values().enumerate() {
            if value == NIL_VALUE {
                continue;
            }
            let actual_i = match x_scale {
                Some(_) => base.x_slot(series, i),
                None => i.saturating_add(series.start_index),
            };
            if actual_i >= band_count {
                continue;
            }
            let Some(band_left) =
                tf.band_start(base, series, actual_i, band_count, unit_width, x_scale)
            else {
                continue;
            };
            let left = band_left + bar_margin + (bar_width + bar_gap) * slot_index as f32;

            let (y_end, y_base) = if let Some(aidx) = item.acc_index {
                let (pos, neg) = stack_acc[aidx][actual_i];
                let stack_base = if value >= 0.0 { pos } else { neg };
                let y_end = axis_values.get_offset_height(stack_base + value, tf.plot_height);
                let y_base = if stack_base == 0.0 {
                    zero_y
                } else {
                    axis_values.get_offset_height(stack_base, tf.plot_height)
                };
                (y_end, y_base)
            } else {
                (axis_values.get_offset_height(value, tf.plot_height), zero_y)
            };
            let (rect_left, y_top, rect_width, bar_height) =
                tf.rect_bounds(left, bar_width, y_end, y_base);

            let point_color = resolve_point_color(base, series, item.series_idx, i);
            let anim_style = animation.map(|a| a.delay_style(actual_i));
            let label = if format_point {
                base.format_series_label(series, actual_i, value)
            } else {
                String::new()
            };
            let error = series.error_bar.as_ref().and_then(|e| e.bounds(i));
            let mut dataset = base.point_dataset(series, actual_i, value);
            let mut range = String::new();
            if let Some((lower, upper)) = error {
                error_bars.push(BarErrorBar {
                    band_center: left + half_bar_width,
                    lo: axis_values.get_offset_height(lower, tf.plot_height),
                    hi: axis_values.get_offset_height(upper, tf.plot_height),
                    width: error_bar_width,
                });
                let (lower, upper) = (format_float(lower), format_float(upper));
                if tooltip {
                    range = format!(" ({lower} – {upper})");
                }
                dataset.push(("lower".to_string(), lower));
                dataset.push(("upper".to_string(), upper));
            }
            let tooltip_text = if tooltip {
                format!("{}: {}{}", series.name, label, range)
            } else {
                String::new()
            };

            if spec.bar_style == BarStyle::Lollipop {
                let cx = left + half_bar_width;
                c1.line(Line {
                    color: Some(point_color),
                    left: cx,
                    top: y_base,
                    right: cx,
                    bottom: y_end,
                    stroke_width: 2.0_f32.min(bar_width),
                    class: animation.map(|_| "bar-fade".to_string()),
                    style: anim_style.clone(),
                    ..Default::default()
                });
                draw_bar_dot(
                    base,
                    c1,
                    cx,
                    y_end,
                    head_r,
                    point_color,
                    tooltip.then_some(tooltip_text),
                    dataset,
                    anim_style,
                );
            } else {
                c1.rect(Rect {
                    fill: Some(point_color.into()),
                    left: rect_left,
                    top: y_top,
                    width: rect_width,
                    height: bar_height,
                    rx: spec.radius,
                    ry: spec.radius,
                    class: bar_class_str.map(str::to_string),
                    style: anim_style,
                    title: tooltip.then_some(tooltip_text.clone()),
                    dataset,
                    ..Default::default()
                });
                if show_css_tip {
                    c1.text_unmeasured(Text {
                        text: tooltip_text,
                        class: Some("ct-tip".to_string()),
                        font_weight: base.tooltip.font.weight.clone(),
                        font_family: Some(base.font_family.clone()),
                        font_color: Some(tip_font_color),
                        font_size: Some(tip_font_size),
                        x: Some(left + half_bar_width),
                        y: Some(y_top),
                        dy: Some(-6.0),
                        text_anchor: Some("middle".to_string()),
                        ..Default::default()
                    });
                }
            }

            if let Some(aidx) = item.acc_index {
                let acc = &mut stack_acc[aidx][actual_i];
                if value >= 0.0 {
                    acc.0 += value;
                } else {
                    acc.1 += value;
                }
            }

            if series.label_show {
                let label_y = if spec.bar_style == BarStyle::Lollipop {
                    if y_end > y_base {
                        y_end + label_font_size + 12.0 + head_r
                    } else {
                        y_end - head_r
                    }
                } else if label_inside {
                    y_top + bar_height / 2.0 + label_font_size * 0.35 + 8.0
                } else if axis_values.inverse && value >= 0.0 {
                    y_end + label_font_size + 12.0
                } else {
                    y_end
                };
                series_labels.push(SeriesLabel {
                    point: (left + half_bar_width, label_y).into(),
                    text: label,
                });
            }
        }
        if series.label_show {
            series_labels_list.push(series_labels);
        }
    }

    let cap = (bar_width / 4.0).clamp(2.0, 6.0);
    draw_error_bars(base, tf, c1, &error_bars, cap);
    series_labels_list
}

fn horizontal_axis_range(
    slots: &AssignedSlots<'_>,
    y_axis_configs: &[YAxisConfig],
    axis_index: usize,
    category_count: usize,
) -> (YAxisConfig, AxisValues) {
    let config = get_y_axis_config(y_axis_configs, axis_index);
    let mut data_list = vec![];
    let mut stack_sums: Vec<Vec<(f32, f32)>> =
        vec![vec![(0.0_f32, 0.0_f32); category_count]; slots.stack_count];
    let mut used_stacks = vec![false; slots.stack_count];

    for item in &slots.items {
        let series = item.series;
        if series.y_axis_index != axis_index {
            continue;
        }
        if let Some(ref error) = series.error_bar {
            data_list.extend(error.values());
        }
        match item.acc_index {
            Some(stack_index) => {
                used_stacks[stack_index] = true;
                for (i, v) in series.iter_values().enumerate() {
                    let actual_i = i.saturating_add(series.start_index);
                    if v == NIL_VALUE || actual_i >= category_count {
                        continue;
                    }
                    let entry = &mut stack_sums[stack_index][actual_i];
                    if v >= 0.0 {
                        entry.0 += v;
                    } else {
                        entry.1 += v;
                    }
                }
            }
            None => data_list.extend(series.iter_values()),
        }
    }
    for (idx, sums) in stack_sums.iter().enumerate() {
        if !used_stacks[idx] {
            continue;
        }
        for &(pos, neg) in sums.iter() {
            data_list.push(pos);
            if neg < 0.0 {
                data_list.push(neg);
            }
        }
    }
    let values = get_axis_values(axis_value_params(&config, data_list, false));
    (config, values)
}

fn render_horizontal(
    base: &ChartBase,
    y_axis_configs: &[YAxisConfig],
    spec: &BarPlotSpec,
) -> canvas::Result<Canvas> {
    let mut c = base.new_canvas();
    let axis_top = base.render_header(&mut c);
    let titles = base.reserve_axis_titles(&mut c, y_axis_configs, &base.x_axis.title, false);

    let has_top_axis = base.series_list.iter().any(|s| s.y_axis_index != 0);
    let x_axis_height = if base.x_axis.hidden {
        0.0
    } else {
        base.x_axis.height
    };
    let top_axis_height = if !base.x_axis.hidden && has_top_axis {
        base.x_axis.height
    } else {
        0.0
    };
    let axis_height = (c.height() - axis_top - top_axis_height - x_axis_height).max(0.0);
    if axis_top > 0.0 {
        c = c.child(Box {
            top: axis_top,
            ..Default::default()
        });
    }

    let mut y_axis_width = 0.0;
    if !base.y_axis_hidden {
        let mut data = base.x_axis.data.clone();
        data.reverse();
        let mut max_width = 0.0;
        for text in data.iter() {
            if let Ok(b) = measure_text_width_family(&base.font_family, base.x_axis.font.size, text)
                && b.width() > max_width
            {
                max_width = b.width();
            }
        }
        y_axis_width = max_width + 5.0;
        c.child(Box {
            top: top_axis_height,
            ..Default::default()
        })
        .axis(Axis {
            position: Position::Left,
            height: axis_height,
            width: y_axis_width,
            split_number: base.x_axis.data.len(),
            font_family: base.font_family.clone(),
            stroke_color: Some(base.x_axis.stroke_color),
            stroke_width: base.x_axis.stroke_width.unwrap_or(1.0),
            name_align: Align::Center,
            name_gap: base.x_axis.name_gap,
            font_color: Some(base.x_axis.font.color),
            font_size: base.x_axis.font.size,
            font_weight: base.x_axis.font.weight.clone(),
            data,
            ..Default::default()
        });
    }

    let category_count = base.x_axis.data.len().max(1);
    let all_series: Vec<&Series> = base.series_list.iter().collect();
    let slots = assign_slots(&all_series, true);
    let (bottom_config, bottom_values) =
        horizontal_axis_range(&slots, y_axis_configs, 0, category_count);
    let top_axis_pair =
        has_top_axis.then(|| horizontal_axis_range(&slots, y_axis_configs, 1, category_count));

    let x_axis_width = c.width() - y_axis_width;
    base.render_axis_titles(
        &titles,
        y_axis_configs,
        &base.x_axis.title,
        y_axis_width,
        axis_top + top_axis_height,
        x_axis_width,
        axis_height,
    );

    let render_value_axis =
        |c: &Canvas, pos: Position, cfg: &YAxisConfig, vals: &AxisValues, top: f32, h: f32| {
            c.child(Box {
                left: y_axis_width,
                top,
                ..Default::default()
            })
            .axis(Axis {
                position: pos,
                height: h,
                width: x_axis_width,
                split_number: y_axis_split_number(cfg, &vals.data),
                font_family: base.font_family.clone(),
                stroke_color: Some(cfg.stroke_color),
                stroke_width: cfg.stroke_width.unwrap_or(1.0),
                name_align: Align::Left,
                name_gap: cfg.name_gap,
                font_color: Some(cfg.font.color),
                font_size: cfg.font.size,
                font_weight: cfg.font.weight.clone(),
                data: vals.data.clone(),
                formatter: cfg.formatter.clone(),
                ..Default::default()
            });
        };

    if !base.x_axis.hidden {
        if let Some((ref top_cfg, ref top_vals)) = top_axis_pair {
            render_value_axis(&c, Position::Top, top_cfg, top_vals, 0.0, top_axis_height);
        }
        render_value_axis(
            &c,
            Position::Bottom,
            &bottom_config,
            &bottom_values,
            top_axis_height + axis_height,
            x_axis_height,
        );
    }

    c.child(Box {
        left: y_axis_width,
        top: top_axis_height,
        ..Default::default()
    })
    .grid(Grid {
        right: x_axis_width,
        bottom: axis_height,
        color: Some(base.grid.stroke_color),
        stroke_width: base.grid.stroke_width,
        stroke_dash_array: base.grid.stroke_dash_array.clone(),
        verticals: y_axis_split_number(&bottom_config, &bottom_values.data),
        hidden_verticals: vec![0],
        ..Default::default()
    });

    let mut line_anim = LineAnimState::default();
    let show_css_tip = base.tooltip.show && !base.tooltip.title_only;

    if slots.slot_count > 0 || slots.has_line_series {
        let mut c1 = c.child(Box {
            left: y_axis_width,
            top: top_axis_height,
            bottom: x_axis_height,
            ..Default::default()
        });
        let tf = PlotTransform::new(Orientation::Horizontal, c1.width(), c1.height());
        let unit_height = tf.band_extent() / category_count as f32;

        let axes_vec: Vec<&AxisValues> = match top_axis_pair {
            Some((_, ref top_vals)) => vec![&bottom_values, top_vals],
            None => vec![&bottom_values],
        };

        let mut series_labels_list: Vec<Vec<HBarLabel>> = vec![];
        if slots.slot_count > 0 && spec.bar_style == BarStyle::Dumbbell {
            series_labels_list.extend(render_horizontal_dumbbell(
                base,
                tf,
                &mut c1,
                &slots,
                &axes_vec,
                category_count,
                unit_height,
            ));
        } else if slots.slot_count > 0 {
            series_labels_list.extend(render_horizontal_bars_or_lollipops(
                base,
                tf,
                &mut c1,
                &slots,
                &axes_vec,
                category_count,
                unit_height,
                spec,
            ));
        }

        if slots.has_line_series {
            render_horizontal_overlay_lines(
                base,
                tf,
                &mut c1,
                &slots,
                &axes_vec,
                category_count,
                unit_height,
                show_css_tip,
                &mut line_anim,
                &mut series_labels_list,
            );
        }

        render_horizontal_labels(base, &mut c1, &series_labels_list, unit_height, spec);

        let mut mark_c = c.child(Box {
            left: y_axis_width,
            top: top_axis_height,
            bottom: x_axis_height,
            ..Default::default()
        });
        render_horizontal_marks(base, tf, &mut mark_c, &axes_vec);
    }

    let line_anim_css = line_anim.finish(base.animation.as_ref());
    let css = build_bar_css(
        base,
        slots.slot_count > 0,
        spec.bar_style,
        &line_anim_css,
        true,
    );
    if css.is_empty() {
        Ok(c)
    } else {
        Ok(c.with_style(&css))
    }
}

#[allow(clippy::too_many_arguments)]
fn render_horizontal_dumbbell(
    base: &ChartBase,
    tf: PlotTransform,
    c1: &mut Canvas,
    slots: &AssignedSlots<'_>,
    axes: &[&AxisValues],
    category_count: usize,
    unit_height: f32,
) -> Vec<Vec<HBarLabel>> {
    struct DumbbellPoint<'a> {
        series_idx: usize,
        series: &'a Series,
        actual_i: usize,
        point_idx: usize,
        value: f32,
        x: f32,
        cy: f32,
        axis_values: &'a AxisValues,
        zero: f32,
    }

    let mut cat_xs: Vec<Vec<(f32, f32, usize)>> = vec![vec![]; category_count];
    let mut dots: Vec<Vec<DumbbellPoint<'_>>> = vec![];

    for item in &slots.items {
        if item.series.category == Some(SeriesCategory::Line) {
            continue;
        }
        let series = item.series;
        let axis_values = axis_values_for(series, axes);
        let zero = tf.zero_pos(axis_values);
        let mut series_dots = vec![];
        for (i, value) in series.iter_values().enumerate() {
            if value == NIL_VALUE {
                continue;
            }
            let actual_i = i.saturating_add(series.start_index);
            if actual_i >= category_count {
                continue;
            }
            let x = tf.value_pos(axis_values, zero, value);
            let cy = tf
                .band_start(base, series, actual_i, category_count, unit_height, None)
                .unwrap_or(0.0)
                + unit_height / 2.0;
            cat_xs[actual_i].push((x, cy, item.series_idx));
            series_dots.push(DumbbellPoint {
                series_idx: item.series_idx,
                series,
                actual_i,
                point_idx: i,
                value,
                x,
                cy,
                axis_values,
                zero,
            });
        }
        dots.push(series_dots);
    }

    let mut left_series: Vec<Option<usize>> = vec![None; category_count];
    for (actual_i, pts) in cat_xs.iter().enumerate() {
        if pts.len() < 2 {
            continue;
        }
        let cy = pts[0].1;
        let min_x = pts.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
        let max_x = pts.iter().map(|p| p.0).fold(f32::NEG_INFINITY, f32::max);
        left_series[actual_i] = pts.iter().min_by(|a, b| a.0.total_cmp(&b.0)).map(|p| p.2);
        c1.line(Line {
            color: Some(base.x_axis.stroke_color),
            left: min_x,
            top: cy,
            right: max_x,
            bottom: cy,
            stroke_width: 3.0,
            class: base.animation.as_ref().map(|_| "bar-fade".to_string()),
            style: base.animation.as_ref().map(|a| a.delay_style(actual_i)),
            ..Default::default()
        });
    }

    let r = (unit_height * 0.15).clamp(3.0, 6.0);
    let mut series_labels_list = vec![];
    let mut error_bars: Vec<BarErrorBar> = vec![];
    for series_dots in dots {
        let Some(first) = series_dots.first() else {
            continue;
        };
        let label_show = first.series.label_show;
        let error_bar_width = SeriesBand::error_bar_width(first.series.error_bar.as_ref());
        let mut series_labels = vec![];
        for dot in series_dots {
            let color = resolve_point_color(base, dot.series, dot.series_idx, dot.point_idx);
            let label = base.format_series_label(dot.series, dot.actual_i, dot.value);
            let mut dataset = base.point_dataset(dot.series, dot.actual_i, dot.value);
            let mut range = String::new();
            if let Some((lower, upper)) = dot
                .series
                .error_bar
                .as_ref()
                .and_then(|e| e.bounds(dot.point_idx))
            {
                error_bars.push(BarErrorBar {
                    band_center: dot.cy,
                    lo: tf.value_pos(dot.axis_values, dot.zero, lower),
                    hi: tf.value_pos(dot.axis_values, dot.zero, upper),
                    width: error_bar_width,
                });
                let (lower, upper) = (format_float(lower), format_float(upper));
                if base.tooltip.show {
                    range = format!(" ({lower} – {upper})");
                }
                dataset.push(("lower".to_string(), lower));
                dataset.push(("upper".to_string(), upper));
            }
            let tip = base
                .tooltip
                .show
                .then(|| format!("{}: {}{}", dot.series.name, label, range));
            draw_bar_dot(
                base,
                c1,
                dot.x,
                dot.cy,
                r,
                color,
                tip,
                dataset,
                base.animation.as_ref().map(|a| a.delay_style(dot.actual_i)),
            );
            if dot.series.label_show {
                let is_left = left_series[dot.actual_i] == Some(dot.series_idx);
                series_labels.push(HBarLabel {
                    point: (dot.x, dot.cy).into(),
                    text: label,
                    side: if is_left {
                        HBarLabelSide::LeftOfDot
                    } else {
                        HBarLabelSide::RightOfDot
                    },
                    dot_r: r,
                    extends_left: is_left,
                });
            }
        }
        if label_show {
            series_labels_list.push(series_labels);
        }
    }
    draw_error_bars(base, tf, c1, &error_bars, r.clamp(2.0, 6.0));
    series_labels_list
}

#[allow(clippy::too_many_arguments)]
fn render_horizontal_bars_or_lollipops(
    base: &ChartBase,
    tf: PlotTransform,
    c1: &mut Canvas,
    slots: &AssignedSlots<'_>,
    axes: &[&AxisValues],
    category_count: usize,
    unit_height: f32,
    spec: &BarPlotSpec,
) -> Vec<Vec<HBarLabel>> {
    let show_css_tip = base.tooltip.show && !base.tooltip.title_only;
    let (bar_margin, bar_gap, bar_height) = bar_band_geometry(unit_height, slots.slot_count);
    let half_bar_height = bar_height / 2.0;

    let mut stack_acc: Vec<Vec<(f32, f32)>> =
        vec![vec![(0.0_f32, 0.0_f32); category_count]; slots.stack_count];
    let mut series_labels_list = vec![];
    let mut error_bars: Vec<BarErrorBar> = vec![];

    for item in &slots.items {
        let Some(slot_index) = item.slot_index else {
            continue;
        };
        let series = item.series;
        let axis_values = axis_values_for(series, axes);
        let zero_x = tf.zero_pos(axis_values);
        let error_bar_width = SeriesBand::error_bar_width(series.error_bar.as_ref());
        let mut series_labels = vec![];

        for (i, value) in series.iter_values().enumerate() {
            if value == NIL_VALUE {
                continue;
            }
            let actual_i = i.saturating_add(series.start_index);
            if actual_i >= category_count {
                continue;
            }
            let band_top = tf
                .band_start(base, series, actual_i, category_count, unit_height, None)
                .unwrap_or(0.0)
                + bar_margin
                + (bar_height + bar_gap) * slot_index as f32;

            let stack_base = match item.acc_index {
                Some(si) => {
                    let (pos, neg) = stack_acc[si][actual_i];
                    if value >= 0.0 { pos } else { neg }
                }
                None => 0.0,
            };
            let x_base = tf.value_pos(axis_values, zero_x, stack_base);
            let x = tf.value_pos(axis_values, zero_x, stack_base + value);
            if let Some(si) = item.acc_index {
                let acc = &mut stack_acc[si][actual_i];
                if value >= 0.0 {
                    acc.0 += value;
                } else {
                    acc.1 += value;
                }
            }

            let fill_color = resolve_point_color(base, series, item.series_idx, i);
            let label = base.format_series_label(series, actual_i, value);
            let mut dataset = base.point_dataset(series, actual_i, value);
            let mut range = String::new();
            if let Some((lower, upper)) = series.error_bar.as_ref().and_then(|e| e.bounds(i)) {
                error_bars.push(BarErrorBar {
                    band_center: band_top + half_bar_height,
                    lo: tf.value_pos(axis_values, zero_x, lower),
                    hi: tf.value_pos(axis_values, zero_x, upper),
                    width: error_bar_width,
                });
                let (lower, upper) = (format_float(lower), format_float(upper));
                if base.tooltip.show {
                    range = format!(" ({lower} – {upper})");
                }
                dataset.push(("lower".to_string(), lower));
                dataset.push(("upper".to_string(), upper));
            }
            let tip = base
                .tooltip
                .show
                .then(|| format!("{}: {}{}", series.name, label, range));

            let mut classes: Vec<&str> = vec![];
            if base.animation.is_some() {
                classes.push("bar-anim");
            }
            if tip.is_some() && show_css_tip {
                classes.push("ct-trigger");
            }
            let class = (!classes.is_empty()).then(|| classes.join(" "));
            let style = base.animation.as_ref().map(|a| {
                let origin = if x < x_base { "right" } else { "left" };
                format!(
                    "transform-origin:{origin} center;animation-delay:{}ms",
                    a.stagger_delay_ms(actual_i)
                )
            });
            let head_r = (bar_height / 2.0).clamp(3.0, 6.0);
            if spec.bar_style == BarStyle::Lollipop {
                let cy = band_top + half_bar_height;
                c1.line(Line {
                    color: Some(fill_color),
                    left: x_base,
                    top: cy,
                    right: x,
                    bottom: cy,
                    stroke_width: 2.0_f32.min(bar_height),
                    class: base.animation.as_ref().map(|_| "bar-fade".to_string()),
                    style: base.animation.as_ref().map(|a| a.delay_style(actual_i)),
                    ..Default::default()
                });
                draw_bar_dot(
                    base,
                    c1,
                    x,
                    cy,
                    head_r,
                    fill_color,
                    tip,
                    dataset,
                    base.animation.as_ref().map(|a| a.delay_style(actual_i)),
                );
            } else {
                let (rect_left, rect_top, rect_width, rect_height) =
                    tf.rect_bounds(band_top, bar_height, x, x_base);
                c1.rect(Rect {
                    fill: Some(fill_color.into()),
                    left: rect_left,
                    top: rect_top,
                    width: rect_width,
                    height: rect_height,
                    rx: spec.radius,
                    ry: spec.radius,
                    title: tip.clone(),
                    class,
                    style,
                    dataset,
                    ..Default::default()
                });
                if show_css_tip && let Some(text) = tip {
                    c1.text_unmeasured(Text {
                        text,
                        class: Some("ct-tip".to_string()),
                        font_weight: base.tooltip.font.weight.clone(),
                        font_family: Some(base.font_family.clone()),
                        font_color: Some(base.tooltip_font_color(base.series.label.font.color)),
                        font_size: Some(base.tooltip_font_size(base.series.label.font.size)),
                        x: Some(x),
                        y: Some(band_top + half_bar_height),
                        dy: Some(-4.0),
                        text_anchor: Some("end".to_string()),
                        ..Default::default()
                    });
                }
            }
            let extends_left = x < x_base || (x == x_base && axis_values.inverse);
            if spec.bar_style == BarStyle::Lollipop {
                series_labels.push(HBarLabel {
                    point: (x, band_top + half_bar_height).into(),
                    text: label,
                    side: if extends_left {
                        HBarLabelSide::LeftOfDot
                    } else {
                        HBarLabelSide::RightOfDot
                    },
                    dot_r: head_r,
                    extends_left,
                });
            } else {
                let label_x = if spec.series_label_position == Some(Position::Inside) {
                    (x_base + x) / 2.0
                } else {
                    x
                };
                series_labels.push(HBarLabel {
                    point: (label_x, band_top + half_bar_height).into(),
                    text: label,
                    side: HBarLabelSide::Default,
                    dot_r: 0.0,
                    extends_left,
                });
            }
        }
        if series.label_show {
            series_labels_list.push(series_labels);
        }
    }

    let cap = (bar_height / 4.0).clamp(2.0, 6.0);
    draw_error_bars(base, tf, c1, &error_bars, cap);
    series_labels_list
}

#[allow(clippy::too_many_arguments)]
fn render_horizontal_overlay_lines(
    base: &ChartBase,
    tf: PlotTransform,
    c1: &mut Canvas,
    slots: &AssignedSlots<'_>,
    axes: &[&AxisValues],
    category_count: usize,
    unit_height: f32,
    show_css_tip: bool,
    line_anim: &mut LineAnimState,
    series_labels_list: &mut Vec<Vec<HBarLabel>>,
) {
    let mut line_series_idx = 0usize;
    for item in &slots.items {
        let series = item.series;
        if series.category != Some(SeriesCategory::Line) {
            continue;
        }
        let line_idx = line_series_idx;
        line_series_idx += 1;
        let axis_values = axis_values_for(series, axes);
        let zero_x = tf.zero_pos(axis_values);
        let zero_ref = tf.value_pos(axis_values, zero_x, 0.0);
        let color = get_color(&base.series.colors, series.index.unwrap_or(item.series_idx));
        let symbol = series.symbol.clone().or_else(|| base.series.symbol.clone());
        let series_smooth = series.smooth.unwrap_or(base.series.smooth);
        let mut points_list: Vec<Vec<Point>> = vec![];
        let mut points: Vec<Point> = vec![];
        let mut series_labels: Vec<HBarLabel> = vec![];
        struct LineTip {
            pt: Point,
            text: String,
            dataset: Vec<(String, String)>,
        }
        let mut tooltip_points: Vec<LineTip> = vec![];

        for (i, value) in series.iter_values().enumerate() {
            if value == NIL_VALUE {
                if !points.is_empty() {
                    points_list.push(std::mem::take(&mut points));
                }
                continue;
            }
            let actual_i = i.saturating_add(series.start_index);
            if actual_i >= category_count {
                continue;
            }
            let x = tf.value_pos(axis_values, zero_x, value);
            let y = tf
                .band_start(base, series, actual_i, category_count, unit_height, None)
                .unwrap_or(0.0)
                + unit_height / 2.0;
            let pt: Point = (x, y).into();
            points.push(pt);

            let label = base.format_series_label(series, actual_i, value);
            if series.label_show {
                series_labels.push(HBarLabel {
                    point: pt,
                    text: label.clone(),
                    side: HBarLabelSide::Default,
                    dot_r: 0.0,
                    extends_left: x < zero_ref || (x == zero_ref && axis_values.inverse),
                });
            }
            if base.tooltip.show {
                tooltip_points.push(LineTip {
                    pt,
                    text: format!("{}: {}", series.name, label),
                    dataset: base.point_dataset(series, actual_i, value),
                });
            }
        }
        if !points.is_empty() {
            points_list.push(points);
        }

        for seg in points_list {
            let (line_class, line_style) = if let Some(ref anim) = base.animation {
                line_anim.next_segment(
                    anim,
                    line_idx,
                    &seg,
                    series_smooth,
                    false,
                    series.stroke_dash_array.is_some(),
                )
            } else {
                (None, None)
            };
            if series_smooth {
                c1.smooth_line(SmoothLine {
                    points: seg,
                    color: Some(color),
                    stroke_width: base.series.stroke_width,
                    symbol: symbol.clone(),
                    stroke_dash_array: series.stroke_dash_array.clone(),
                    class: line_class,
                    style: line_style,
                    ..Default::default()
                });
            } else {
                c1.straight_line(StraightLine {
                    points: seg,
                    color: Some(color),
                    stroke_width: base.series.stroke_width,
                    symbol: symbol.clone(),
                    stroke_dash_array: series.stroke_dash_array.clone(),
                    class: line_class,
                    style: line_style,
                    ..Default::default()
                });
            }
        }

        for tip in tooltip_points {
            c1.circle(Circle {
                stroke_color: None,
                fill: Some(Color::transparent()),
                cx: tip.pt.x,
                cy: tip.pt.y,
                r: 6.0,
                class: show_css_tip.then(|| "ct-trigger".to_string()),
                title: Some(tip.text.clone()),
                dataset: tip.dataset,
                ..Default::default()
            });
            if show_css_tip {
                c1.text_unmeasured(Text {
                    text: tip.text,
                    class: Some("ct-tip".to_string()),
                    font_weight: base.tooltip.font.weight.clone(),
                    font_family: Some(base.font_family.clone()),
                    font_color: Some(base.tooltip_font_color(base.series.label.font.color)),
                    font_size: Some(base.tooltip_font_size(base.series.label.font.size)),
                    x: Some(tip.pt.x),
                    y: Some(tip.pt.y),
                    dy: Some(-8.0),
                    text_anchor: Some("middle".to_string()),
                    ..Default::default()
                });
            }
        }

        if series.label_show {
            series_labels_list.push(series_labels);
        }
    }
}

fn render_horizontal_labels(
    base: &ChartBase,
    c1: &mut Canvas,
    series_labels_list: &[Vec<HBarLabel>],
    unit_height: f32,
    spec: &BarPlotSpec,
) {
    let series_label_position = spec
        .series_label_position
        .clone()
        .map(|pos| {
            if spec.bar_style != BarStyle::Bar && pos == Position::Inside {
                Position::Right
            } else {
                pos
            }
        })
        .unwrap_or(Position::Right);
    let mut placed = LabelBoxes::new(base.series.label.hide_overlap);
    let svg_min_x = -c1.margin.left + 2.0;
    let min_dot_x = if base.y_axis_hidden { svg_min_x } else { 2.0 };
    let svg_max_right = c1.width() + c1.margin.right - 2.0;
    let font_size = base.series.label.font.size;

    for series_labels in series_labels_list.iter() {
        for series_label in series_labels.iter() {
            let mut dy = None;
            let mut dx = Some(3.0);
            let mut x = Some(series_label.point.x);
            let mut label_y = series_label.point.y;
            let mut label_width = 0.0;
            if let Ok(value) =
                measure_text_width_family(&base.font_family, font_size, &series_label.text)
            {
                dy = Some(value.height() / 2.0 - 2.0);
                label_width = value.width();
                if series_label_position == Position::Inside {
                    dx = None;
                    let left = series_label.point.x - label_width / 2.0;
                    x = Some(if left <= 0.0 { 1.0 } else { left });
                } else if series_label_position == Position::Left {
                    x = Some(0.0);
                    dx = Some(-label_width);
                } else {
                    let place_above_or_below = |cy: f32, dot_r: f32| -> f32 {
                        if unit_height >= 2.0 * dot_r + font_size + 4.0 {
                            let above_y = cy - dot_r - font_size / 2.0 - 2.0;
                            let below_y = cy + dot_r + font_size / 2.0 + 2.0;
                            if above_y - font_size / 2.0 >= 0.0 {
                                return above_y;
                            }
                            if below_y + font_size / 2.0 <= c1.height() {
                                return below_y;
                            }
                        }
                        cy
                    };
                    match series_label.side {
                        HBarLabelSide::LeftOfDot => {
                            let ideal_left =
                                series_label.point.x - series_label.dot_r - 3.0 - label_width;
                            if ideal_left >= min_dot_x {
                                x = Some(ideal_left - 3.0);
                                dx = Some(3.0);
                            } else {
                                let max_left = (svg_max_right - label_width).max(min_dot_x);
                                let clamped = (series_label.point.x - label_width / 2.0)
                                    .clamp(min_dot_x, max_left);
                                label_y =
                                    place_above_or_below(series_label.point.y, series_label.dot_r);
                                x = Some(clamped);
                                dx = None;
                            }
                        }
                        HBarLabelSide::RightOfDot => {
                            let ideal_left = series_label.point.x + series_label.dot_r + 3.0;
                            if ideal_left + label_width <= svg_max_right {
                                x = Some(series_label.point.x + series_label.dot_r);
                                dx = Some(3.0);
                            } else {
                                let max_left = (svg_max_right - label_width).max(min_dot_x);
                                let clamped = (series_label.point.x - label_width / 2.0)
                                    .clamp(min_dot_x, max_left);
                                label_y =
                                    place_above_or_below(series_label.point.y, series_label.dot_r);
                                x = Some(clamped);
                                dx = None;
                            }
                        }
                        HBarLabelSide::Default => {
                            let ideal_left = if series_label.extends_left {
                                series_label.point.x - label_width - 3.0
                            } else {
                                series_label.point.x + 3.0
                            };
                            let max_left = (svg_max_right - label_width).max(svg_min_x);
                            let clamped = ideal_left.clamp(svg_min_x, max_left);
                            dx = Some(clamped - series_label.point.x);
                        }
                    }
                }
            }
            if !placed.try_place(
                x.unwrap_or_default() + dx.unwrap_or_default(),
                label_y - font_size / 2.0,
                label_width,
                font_size,
            ) {
                continue;
            }
            c1.text_unmeasured(Text {
                text: series_label.text.clone(),
                dx,
                dy,
                font_family: Some(base.font_family.clone()),
                font_color: Some(base.series.label.font.color),
                font_size: Some(font_size),
                font_weight: base.series.label.font.weight.clone(),
                x,
                y: Some(label_y),
                ..Default::default()
            });
        }
    }
}

fn render_horizontal_marks(
    base: &ChartBase,
    tf: PlotTransform,
    c1: &mut Canvas,
    axes: &[&AxisValues],
) {
    let max_width = c1.width().max(0.0);
    let max_height = c1.height().max(0.0);
    for (index, series) in base.series_list.iter().enumerate() {
        if series.mark_lines.is_empty() && series.mark_areas.is_empty() {
            continue;
        }
        let axis_values = axis_values_for(series, axes);
        let color = get_color(&base.series.colors, series.index.unwrap_or(index));
        let values: Vec<f32> = series.iter_values().filter(|v| *v != NIL_VALUE).collect();
        let stat = mark_statistics(&values);
        let value_x = |value: f32| max_width - axis_values.get_offset_height(value, max_width);
        let _ = tf;

        for mark_area in series.mark_areas.iter() {
            let (Some(from), Some(to)) = (stat(&mark_area.from), stat(&mark_area.to)) else {
                continue;
            };
            let (x_from, x_to) = (value_x(from), value_x(to));
            c1.rect(Rect {
                fill: Some(mark_area.fill(color).into()),
                left: x_from.min(x_to),
                top: 0.0,
                width: (x_from - x_to).abs(),
                height: max_height,
                ..Default::default()
            });
        }
        for mark_line in series.mark_lines.iter() {
            let Some(value) = stat(&mark_line.category) else {
                continue;
            };
            let color = mark_line.color.unwrap_or(color);
            let x = value_x(value);
            c1.circle(Circle {
                stroke_color: Some(color),
                fill: Some(color),
                cx: x,
                cy: max_height - 3.0,
                r: 3.5,
                ..Default::default()
            });
            c1.line(Line {
                color: Some(color),
                left: x,
                top: 4.0,
                right: x,
                bottom: max_height - 8.0,
                stroke_width: mark_line.stroke_width.unwrap_or(1.0),
                stroke_dash_array: mark_line.dash(),
                ..Default::default()
            });
            c1.text(Text {
                text: format_float(value),
                font_family: Some(base.font_family.clone()),
                font_size: Some(base.series.label.font.size),
                font_color: Some(base.series.label.font.color),
                x: Some(x),
                y: Some(base.series.label.font.size),
                dx: Some(4.0),
                ..Default::default()
            });
        }
    }
}

fn build_bar_css(
    base: &ChartBase,
    has_bars: bool,
    bar_style: BarStyle,
    line_anim_css: &str,
    horizontal: bool,
) -> String {
    let mut css = String::new();
    if let Some(ref anim) = base.animation {
        if has_bars {
            if bar_style == BarStyle::Bar {
                if horizontal {
                    css.push_str(&format!(
                        "@keyframes hbar-grow{{from{{transform:scaleX(0)}}to{{transform:scaleX(1)}}}} \
                         .bar-anim{{transform-box:fill-box;animation:hbar-grow {}ms {} both}}",
                        anim.duration,
                        anim.safe_easing()
                    ));
                } else {
                    css.push_str(&format!(
                        "@keyframes bar-grow{{from{{transform:scaleY(0)}}to{{transform:scaleY(1)}}}} \
                         .bar-anim{{transform-box:fill-box;transform-origin:center bottom;\
                         animation:bar-grow {}ms {} both}}",
                        anim.duration,
                        anim.safe_easing()
                    ));
                }
            } else {
                css.push_str(&format!(
                    "@keyframes bar-fade{{from{{opacity:0}}to{{opacity:1}}}} \
                     .bar-fade{{animation:bar-fade {}ms {} both}}",
                    anim.duration,
                    anim.safe_easing()
                ));
            }
        }
        if !line_anim_css.is_empty() {
            if !css.is_empty() {
                css.push(' ');
            }
            css.push_str(line_anim_css);
        }
        if !css.is_empty() {
            css.push(' ');
            css.push_str(REDUCED_MOTION_STYLE);
        }
    }
    if base.tooltip.show && !base.tooltip.title_only {
        if !css.is_empty() {
            css.push(' ');
        }
        css.push_str(TOOLTIP_STYLE);
    }
    css
}
