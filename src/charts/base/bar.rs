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

use super::{ChartBase, render_error_bar};
use crate::charts::canvas::Canvas;
use crate::charts::color::*;
use crate::charts::common::*;
use crate::charts::component::*;
use crate::charts::measure_text_width_family;
use crate::charts::util::*;
use crate::charts::x_axis::ContinuousX;

impl ChartBase {
    /// Resolves the color of one bar/dot at `point_idx` in `series`.
    pub(crate) fn resolve_bar_point_color(
        &self,
        series: &Series,
        series_idx: usize,
        point_idx: usize,
    ) -> Color {
        if let Some(colors) = &series.colors
            && let Some(Some(color)) = colors.get(point_idx)
        {
            return *color;
        }
        get_color(&self.series.colors, series.index.unwrap_or(series_idx))
    }

    /// Draws a lollipop/dumbbell head circle and its optional hover tooltip.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_bar_dot(
        &self,
        c: &mut Canvas,
        cx: f32,
        cy: f32,
        r: f32,
        color: Color,
        tooltip_text: Option<String>,
        dataset: Vec<(String, String)>,
        anim_style: Option<String>,
    ) {
        let show_css_tip = !self.tooltip.title_only;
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
                font_weight: self.tooltip.font.weight.clone(),
                font_family: Some(self.font_family.clone()),
                font_color: Some(self.tooltip_font_color(self.series.label.font.color)),
                font_size: Some(self.tooltip_font_size(self.series.label.font.size)),
                x: Some(cx),
                y: Some(cy - r),
                dy: Some(-4.0),
                text_anchor: Some("middle".to_string()),
                ..Default::default()
            });
        }
    }

    fn render_bar_error_bars(&self, c: &mut Canvas, error_bars: &[(f32, f32, f32, f32)], cap: f32) {
        for &(x, low, high, width) in error_bars {
            let stroke = (self.series.label.font.color, width);
            render_error_bar(c, x, (low, high), cap, stroke);
        }
    }

    /// Renders dumbbell series: all categories share their band center,
    /// connector lines are drawn across min..max first, then dots on top.
    #[allow(clippy::too_many_arguments)]
    fn render_dumbbell_bars(
        &self,
        mut c1: Canvas,
        series_list: &[&Series],
        y_axis_values_list: &[&AxisValues],
        max_height: f32,
        series_data_count: usize,
        x_scale: Option<&ContinuousX>,
        unit_width: f32,
        animation: Option<&AnimationConfig>,
        tooltip: bool,
    ) -> Vec<Vec<SeriesLabel>> {
        struct DumbbellPoint<'a> {
            series_idx: usize,
            series: &'a Series,
            actual_i: usize,
            point_idx: usize,
            value: f32,
            cx: f32,
            y: f32,
            y_axis_values: &'a AxisValues,
        }

        let mut category_ys: Vec<Vec<(f32, f32, usize)>> = vec![vec![]; series_data_count];
        let mut dots: Vec<Vec<DumbbellPoint<'_>>> = Vec::with_capacity(series_list.len());

        for (series_idx, series) in series_list.iter().enumerate() {
            let y_axis_values = if series.y_axis_index >= y_axis_values_list.len() {
                y_axis_values_list[0]
            } else {
                y_axis_values_list[series.y_axis_index]
            };
            let mut series_dots = vec![];
            for (i, value) in series.iter_values().enumerate() {
                if value == NIL_VALUE {
                    continue;
                }
                let actual_i = match x_scale {
                    Some(_) => self.x_slot(series, i),
                    None => i.saturating_add(series.start_index),
                };
                if actual_i >= series_data_count {
                    continue;
                }
                let band_left = match x_scale {
                    Some(scale) => match self.x_value(series, actual_i) {
                        Some(x) => scale.px(x) - unit_width / 2.0,
                        None => continue,
                    },
                    None => unit_width * actual_i as f32,
                };
                let cx = band_left + unit_width / 2.0;
                let y = y_axis_values.get_offset_height(value, max_height);
                category_ys[actual_i].push((cx, y, series_idx));
                series_dots.push(DumbbellPoint {
                    series_idx,
                    series,
                    actual_i,
                    point_idx: i,
                    value,
                    cx,
                    y,
                    y_axis_values,
                });
            }
            dots.push(series_dots);
        }

        let mut bottom_series: Vec<Option<usize>> = vec![None; series_data_count];
        for (actual_i, pts) in category_ys.iter().enumerate() {
            if pts.len() < 2 {
                continue;
            }
            let cx = pts[0].0;
            let min_y = pts.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
            let max_y = pts.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
            bottom_series[actual_i] = pts.iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|p| p.2);
            c1.line(Line {
                color: Some(self.x_axis.stroke_color),
                left: cx,
                top: min_y,
                right: cx,
                bottom: max_y,
                stroke_width: 3.0,
                stroke_dash_array: None,
                class: animation.map(|_| "bar-fade".to_string()),
                style: animation.map(|a| a.delay_style(actual_i)),
                ..Default::default()
            });
        }

        let r = (unit_width * 0.15).clamp(3.0, 6.0);
        let font_size = self.series.label.font.size;
        let label_series_count = series_list.iter().filter(|s| s.label_show).count();
        let mut series_labels_list = Vec::with_capacity(label_series_count);
        let mut error_bars: Vec<(f32, f32, f32, f32)> = vec![];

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
                let color = self.resolve_bar_point_color(dot.series, dot.series_idx, dot.point_idx);
                let label = if label_show || tooltip {
                    self.format_series_label(dot.series, dot.actual_i, dot.value)
                } else {
                    String::new()
                };
                let mut dataset = self.point_dataset(dot.series, dot.actual_i, dot.value);
                let mut range = String::new();
                if let Some((lower, upper)) = dot
                    .series
                    .error_bar
                    .as_ref()
                    .and_then(|e| e.bounds(dot.point_idx))
                {
                    error_bars.push((
                        dot.cx,
                        dot.y_axis_values.get_offset_height(lower, max_height),
                        dot.y_axis_values.get_offset_height(upper, max_height),
                        error_bar_width,
                    ));
                    let (lower, upper) = (format_float(lower), format_float(upper));
                    if tooltip {
                        range = format!(" ({lower} – {upper})");
                    }
                    dataset.push(("lower".to_string(), lower));
                    dataset.push(("upper".to_string(), upper));
                }
                let tooltip_text = if tooltip {
                    Some(format!("{}: {}{}", dot.series.name, label, range))
                } else {
                    None
                };
                self.render_bar_dot(
                    &mut c1,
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
                    if is_bottom && dot.y + r + font_size > max_height - 2.0 {
                        let width = measure_text_width_family(&self.font_family, font_size, &label)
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
                                // `render_series_label` applies `dy = -8.0`, so `+ 4.0` places the
                                // baseline 4px above the x-axis line at `max_height`.
                                (dot.y + font_size * 0.35 + 8.0).min(max_height + 4.0),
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

        self.render_bar_error_bars(&mut c1, &error_bars, r.clamp(2.0, 6.0));
        series_labels_list
    }

    /// Renders the bar widget for canvas.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_bar(
        &self,
        c: Canvas,
        series_list: &[&Series],
        y_axis_values_list: &[&AxisValues],
        max_height: f32,
        series_data_count: usize,
        x_scale: Option<&ContinuousX>,
        radius: Option<f32>,
        animation: Option<&AnimationConfig>,
        tooltip: bool,
        label_inside: bool,
        bar_style: BarStyle,
    ) -> Vec<Vec<SeriesLabel>> {
        if series_list.is_empty() {
            return vec![];
        }
        let mut c1 = c;

        // A band per category, or on a continuous axis as wide as the
        // smallest gap between two x values.
        // None where the canvas has no room for a plot: a bar is never of
        // a negative width.
        let unit_width = match x_scale {
            Some(scale) => scale.band_width,
            None => c1.width() / series_data_count as f32,
        }
        .max(0.0);

        if bar_style == BarStyle::Dumbbell {
            return self.render_dumbbell_bars(
                c1,
                series_list,
                y_axis_values_list,
                max_height,
                series_data_count,
                x_scale,
                unit_width,
                animation,
                tooltip,
            );
        }
        let bar_chart_margin = 5.0_f32;
        let bar_chart_gap = 3.0_f32;
        let bar_chart_min_width = 1.0_f32;
        let bar_chart_margin_width = bar_chart_margin * 2.0;

        // Assign each series a visual slot index.
        // Non-stacked series each occupy their own slot.
        // All series sharing the same stack key (name + y_axis_index) share one slot.
        let mut stack_slot_keys: Vec<(&str, usize)> = vec![];
        let mut slot_count = 0_usize;
        let mut series_slot_indices: Vec<usize> = Vec::with_capacity(series_list.len());
        let mut series_acc_indices: Vec<Option<usize>> = Vec::with_capacity(series_list.len());
        for series in series_list.iter() {
            if let Some(ref s) = series.stack {
                let key = (s.as_str(), series.y_axis_index);
                if let Some(pos) = stack_slot_keys.iter().position(|&k| k == key) {
                    series_slot_indices.push(pos);
                    series_acc_indices.push(Some(pos));
                } else {
                    let acc_idx = stack_slot_keys.len();
                    series_slot_indices.push(slot_count);
                    series_acc_indices.push(Some(acc_idx));
                    stack_slot_keys.push(key);
                    slot_count += 1;
                }
            } else {
                series_slot_indices.push(slot_count);
                series_acc_indices.push(None);
                slot_count += 1;
            }
        }
        if slot_count == 0 {
            return vec![];
        }

        let bar_chart_gap_width = bar_chart_gap * (slot_count - 1) as f32;
        // A narrow band (many categories in a small canvas) has less room than
        // the fixed margins and gaps need, which would give a negative bar
        // width. Shrink the margins and gaps together, just enough to keep each
        // bar `bar_chart_min_width` wide, so the group stays inside its band
        // and centred on its tick. With room to spare `scale` is 1 and the
        // layout is unchanged.
        let bar_chart_spacing = bar_chart_margin_width + bar_chart_gap_width;
        let scale = ((unit_width - bar_chart_min_width * slot_count as f32) / bar_chart_spacing)
            .clamp(0.0, 1.0);
        let bar_chart_margin = bar_chart_margin * scale;
        let bar_chart_gap = bar_chart_gap * scale;
        let bar_width = (unit_width - bar_chart_spacing * scale) / slot_count as f32;
        let half_bar_width = bar_width / 2.0;

        // Per-stack accumulator: maps stack slot → per-x cumulative data values,
        // kept as (positive sum, negative sum) so each sign stacks away from
        // the baseline on its own side.
        let mut stack_acc: Vec<Vec<(f32, f32)>> =
            vec![vec![(0.0_f32, 0.0_f32); series_data_count]; stack_slot_keys.len()];

        let label_series_count = series_list.iter().filter(|s| s.label_show).count();
        let mut series_labels_list = Vec::with_capacity(label_series_count);
        // `(x, low end, high end, stroke width)` of the error bars of the
        // values.
        let mut error_bars: Vec<(f32, f32, f32, f32)> = vec![];

        let tip_font_color = self.tooltip_font_color(self.series.label.font.color);
        let tip_font_size = self.tooltip_font_size(self.series.label.font.size);
        let show_css_tip = tooltip && !self.tooltip.title_only;
        // A bar may carry both the grow-animation class and the CSS hover-tooltip trigger class.
        let bar_class_str: Option<&'static str> = match (animation.is_some(), show_css_tip) {
            (true, true) => Some("bar-anim ct-trigger"),
            (true, false) => Some("bar-anim"),
            (false, true) => Some("ct-trigger"),
            (false, false) => None,
        };
        let label_font_size = self.series.label.font.size;
        let head_r = (bar_width / 2.0).clamp(3.0, 6.0);
        let format_any_label_or_tip = |label_show: bool| label_show || tooltip;

        for (series_idx, series) in series_list.iter().enumerate() {
            let slot_index = series_slot_indices[series_idx];
            let acc_idx = series_acc_indices[series_idx];
            let y_axis_values = if series.y_axis_index >= y_axis_values_list.len() {
                y_axis_values_list[0]
            } else {
                y_axis_values_list[series.y_axis_index]
            };
            // Bars grow from the 0 line, not from the axis bottom, so negative
            // values hang below it. With a minimum above 0 (a `min` of its own)
            // or a log scale there is no 0 on the axis; fall back to the axis
            // bottom as before.
            let zero_y = y_axis_values
                .get_offset_height(0.0, max_height)
                .clamp(0.0, max_height);
            let zero_y = if zero_y.is_finite() {
                zero_y
            } else {
                max_height
            };

            let mut series_labels = if series.label_show {
                Vec::with_capacity(series.data.len())
            } else {
                Vec::new()
            };
            let error_bar_width = SeriesBand::error_bar_width(series.error_bar.as_ref());
            let format_point = format_any_label_or_tip(series.label_show);
            for (i, value) in series.iter_values().enumerate() {
                if value == NIL_VALUE {
                    continue;
                }
                let actual_i = match x_scale {
                    Some(_) => self.x_slot(series, i),
                    None => i.saturating_add(series.start_index),
                };
                if actual_i >= series_data_count {
                    continue;
                }
                // The band starts at its category, or is centred on the x
                // value (a point without one cannot be placed).
                let band_left = match x_scale {
                    Some(scale) => match self.x_value(series, actual_i) {
                        Some(x) => scale.px(x) - unit_width / 2.0,
                        None => continue,
                    },
                    None => unit_width * actual_i as f32,
                };

                let mut left = band_left + bar_chart_margin;
                left += (bar_width + bar_chart_gap) * slot_index as f32;

                // `y_end` is the value end of the bar (where a label goes);
                // the rect spans from there to the stack base / zero line.
                let (y_top, bar_height, y_end, y_base) = if let Some(aidx) = acc_idx {
                    let (pos, neg) = stack_acc[aidx][actual_i];
                    let base = if value >= 0.0 { pos } else { neg };
                    let y_end = y_axis_values.get_offset_height(base + value, max_height);
                    let y_base = if base == 0.0 {
                        zero_y
                    } else {
                        y_axis_values.get_offset_height(base, max_height)
                    };
                    (y_end.min(y_base), (y_base - y_end).abs(), y_end, y_base)
                } else {
                    let y = y_axis_values.get_offset_height(value, max_height);
                    (y.min(zero_y), (zero_y - y).abs(), y, zero_y)
                };

                let point_color = self.resolve_bar_point_color(series, series_idx, i);
                let fill: Option<Fill> = Some(point_color.into());

                let anim_style = animation.map(|a| a.delay_style(actual_i));
                // Formatted once; only paid for when a label or tooltip
                // actually shows it.
                let label = if format_point {
                    self.format_series_label(series, actual_i, value)
                } else {
                    String::new()
                };
                // The error bar of the value, drawn once every bar is.
                let error = series.error_bar.as_ref().and_then(|e| e.bounds(i));
                let mut dataset = self.point_dataset(series, actual_i, value);
                let mut range = String::new();
                if let Some((lower, upper)) = error {
                    error_bars.push((
                        left + half_bar_width,
                        y_axis_values.get_offset_height(lower, max_height),
                        y_axis_values.get_offset_height(upper, max_height),
                        error_bar_width,
                    ));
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

                if bar_style == BarStyle::Lollipop {
                    let cx = left + half_bar_width;
                    c1.line(Line {
                        color: Some(point_color),
                        left: cx,
                        top: y_base,
                        right: cx,
                        bottom: y_end,
                        stroke_width: 2.0_f32.min(bar_width),
                        stroke_dash_array: None,
                        class: animation.map(|_| "bar-fade".to_string()),
                        style: anim_style.clone(),
                        ..Default::default()
                    });
                    self.render_bar_dot(
                        &mut c1,
                        cx,
                        y_end,
                        head_r,
                        point_color,
                        if tooltip { Some(tooltip_text) } else { None },
                        dataset,
                        anim_style,
                    );
                } else {
                    c1.rect(Rect {
                        fill,
                        left,
                        top: y_top,
                        width: bar_width,
                        height: bar_height,
                        rx: radius,
                        ry: radius,
                        class: bar_class_str.map(str::to_string),
                        style: anim_style,
                        // Native <title> for accessibility / screen readers.
                        title: if tooltip {
                            Some(tooltip_text.clone())
                        } else {
                            None
                        },
                        dataset,
                        color: None,
                        stroke_width: None,
                        ..Default::default()
                    });

                    // CSS hover tooltip: a hidden label drawn immediately
                    // after the bar, revealed via the adjacent-sibling rule
                    // `.ct-trigger:hover + .ct-tip`. Works in any browser.
                    if show_css_tip {
                        c1.text_unmeasured(Text {
                            text: tooltip_text,
                            class: Some("ct-tip".to_string()),
                            font_weight: self.tooltip.font.weight.clone(),
                            font_family: Some(self.font_family.clone()),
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

                // Update stack accumulator after rendering this bar segment.
                if let Some(aidx) = acc_idx {
                    let acc = &mut stack_acc[aidx][actual_i];
                    if value >= 0.0 {
                        acc.0 += value;
                    } else {
                        acc.1 += value;
                    }
                }

                if series.label_show {
                    // A label stands above the end of its bar, or in the
                    // middle of it (it is written 8 above its point). On an
                    // inverse axis the bar hangs down from its base, and the
                    // label goes below its end instead of into it.
                    let label_y = if bar_style == BarStyle::Lollipop {
                        if y_end > y_base {
                            y_end + label_font_size + 12.0 + head_r
                        } else {
                            y_end - head_r
                        }
                    } else if label_inside {
                        y_top + bar_height / 2.0 + label_font_size * 0.35 + 8.0
                    } else if y_axis_values.inverse && value >= 0.0 {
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
        // The error bars, over every bar, in a color that shows on them.
        let cap = (bar_width / 4.0).clamp(2.0, 6.0);
        self.render_bar_error_bars(&mut c1, &error_bars, cap);
        series_labels_list
    }
}
