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

use super::{BAND_ALPHA, BandTip, CartesianLayout, ChartBase, MARK_POINT_GAP, render_error_bar};
use crate::charts::canvas::Canvas;
use crate::charts::color::*;
use crate::charts::common::*;
use crate::charts::component::*;
use crate::charts::font::text_ellipsis;
use crate::charts::measure_text_width_family;
use crate::charts::path::{smooth_path_length, straight_path_length};
use crate::charts::util::*;
use crate::charts::x_axis::ContinuousX;

impl ChartBase {
    fn format_end_label(
        &self,
        series: &Series,
        actual_i: usize,
        raw_value: f32,
        formatter: Option<&str>,
    ) -> String {
        if let Some(fmt) = formatter.filter(|s| !s.is_empty()) {
            let category = self.x_label(series, actual_i);
            return crate::charts::util::format_series_label(
                fmt,
                raw_value,
                &series.name,
                category.as_deref().unwrap_or(""),
            );
        }
        let val_str = self.format_series_label(series, actual_i, raw_value);
        if series.name.is_empty() {
            val_str
        } else {
            format!("{} {}", series.name, val_str)
        }
    }

    pub(crate) fn reserve_line_end_label_margins(
        &mut self,
        series_list: &[&Series],
        end_label: EndLabelPosition,
        formatter: Option<&str>,
    ) {
        if end_label == EndLabelPosition::None || series_list.is_empty() {
            return;
        }
        const END_LABEL_GAP: f32 = 8.0;
        let has_continuous = self.has_x_values();
        let x_count_limit = if has_continuous {
            self.x_count()
        } else {
            self.x_axis.data.len()
        };

        let mut max_left_w = 0.0_f32;
        let mut max_right_w = 0.0_f32;
        for series in series_list {
            let mut first: Option<(usize, f32)> = None;
            let mut last: Option<(usize, f32)> = None;
            for (i, value) in series.iter_values().enumerate() {
                let actual_i = if has_continuous {
                    self.x_slot(series, i)
                } else {
                    i.saturating_add(series.start_index)
                };
                if value == NIL_VALUE
                    || (has_continuous && self.x_value(series, actual_i).is_none())
                    || (x_count_limit > 0 && actual_i >= x_count_limit)
                {
                    continue;
                }
                if first.is_none() {
                    first = Some((actual_i, value));
                }
                last = Some((actual_i, value));
            }
            if let (Some((i0, v0)), Some((i1, v1))) = (first, last) {
                if matches!(end_label, EndLabelPosition::End | EndLabelPosition::Both) {
                    let label = self.format_end_label(series, i1, v1, formatter);
                    if let Ok(b) = measure_text_width_family(
                        &self.font_family,
                        self.series.label.font.size,
                        &label,
                    ) {
                        max_right_w = max_right_w.max(b.width());
                    }
                }
                if matches!(end_label, EndLabelPosition::Start | EndLabelPosition::Both)
                    && !(end_label == EndLabelPosition::Both && i0 == i1)
                {
                    let label = self.format_end_label(series, i0, v0, formatter);
                    if let Ok(b) = measure_text_width_family(
                        &self.font_family,
                        self.series.label.font.size,
                        &label,
                    ) {
                        max_left_w = max_left_w.max(b.width());
                    }
                }
            }
        }

        let x_boundary_gap = self.x_axis.boundary_gap.unwrap_or(true);
        let is_continuous = self.x_axis.kind != AxisType::Category || has_continuous;
        let n_cats = self
            .x_axis
            .data
            .len()
            .max(
                series_list
                    .iter()
                    .map(|s| s.data.len() + s.start_index)
                    .max()
                    .unwrap_or(1),
            )
            .max(1) as f32;
        let slack = if !is_continuous && x_boundary_gap {
            0.5 / n_cats * (self.width * 0.75)
        } else {
            0.0
        };
        let max_gutter = (self.width * 0.32).max(60.0);

        if matches!(end_label, EndLabelPosition::End | EndLabelPosition::Both)
            && self.grid.right.is_none()
            && !series_list.iter().any(|s| s.y_axis_index != 0)
            && max_right_w > 0.0
        {
            let extra_r = (END_LABEL_GAP + max_right_w + 6.0 - slack).max(0.0);
            if extra_r > 0.0 {
                self.grid.right = Some((self.margin.right + extra_r).min(max_gutter));
            }
        }
        if matches!(end_label, EndLabelPosition::Start | EndLabelPosition::Both)
            && self.grid.left.is_none()
            && self.y_axis_hidden
            && max_left_w > 0.0
        {
            let extra_l = (END_LABEL_GAP + max_left_w + 6.0 - slack).max(0.0);
            if extra_l > 0.0 {
                self.grid.left = Some((self.margin.left + extra_l).min(max_gutter));
            }
        }
    }

    pub(crate) fn render_line_end_labels(
        &self,
        layout: &CartesianLayout,
        series_list: &[&Series],
        end_label: EndLabelPosition,
        formatter: Option<&str>,
        avoid_overlap: bool,
    ) {
        if end_label == EndLabelPosition::None || series_list.is_empty() {
            return;
        }
        const END_LABEL_GAP: f32 = 8.0;

        let mut c = layout.plot();
        let y_axis_values_list = layout.y_axis_values();
        let max_height = layout.max_height;
        let axis_height = layout.axis_height;
        let series_data_count = layout.x_count;
        let x_scale = layout.x.as_ref();

        let x_boundary_gap = self.x_axis.boundary_gap.unwrap_or(true);
        let split_unit_offset = if !x_boundary_gap { 1.0_f32 } else { 0.0_f32 };
        let split_unit_count = (series_data_count as f32 - split_unit_offset).max(1.0);
        let unit_width = c.width() / split_unit_count;

        struct EndpointItem {
            pt: Point,
            next_pt: Option<Point>,
            text: String,
            color: Color,
        }

        let mut stack_acc: Vec<(&str, usize, Vec<f32>)> = vec![];
        let mut left_items: Vec<EndpointItem> = vec![];
        let mut right_items: Vec<EndpointItem> = vec![];
        let mut visible_segments: Vec<(Point, Point)> = vec![];

        for (index, series) in series_list.iter().enumerate() {
            let y_axis_values = if series.y_axis_index >= y_axis_values_list.len() {
                y_axis_values_list[0]
            } else {
                y_axis_values_list[series.y_axis_index]
            };
            let acc_idx = series.stack.as_deref().map(|key| {
                if let Some(pos) = stack_acc
                    .iter()
                    .position(|&(k, axis, _)| k == key && axis == series.y_axis_index)
                {
                    pos
                } else {
                    stack_acc.push((key, series.y_axis_index, vec![0.0_f32; series_data_count]));
                    stack_acc.len() - 1
                }
            });

            let mut first_pt: Option<(Point, usize, f32)> = None;
            let mut second_pt: Option<Point> = None;
            let mut prev_pt: Option<Point> = None;
            let mut last_pt: Option<(Point, usize, f32)> = None;

            for (i, value) in series.iter_values().enumerate() {
                let actual_i = match x_scale {
                    Some(_) => self.x_slot(series, i),
                    None => i.saturating_add(series.start_index),
                };
                let continuous_x = x_scale.map(|scale| {
                    self.x_value(series, actual_i)
                        .map(|x_value| scale.px(x_value))
                });
                if value == NIL_VALUE || continuous_x == Some(None) {
                    prev_pt = None;
                    continue;
                }
                if actual_i >= series_data_count {
                    continue;
                }
                let base_acc = match acc_idx {
                    Some(idx) => stack_acc[idx].2[actual_i],
                    None => 0.0,
                };
                let effective_value = base_acc + value;
                if let Some(idx) = acc_idx {
                    stack_acc[idx].2[actual_i] = effective_value;
                }
                let x = match continuous_x.flatten() {
                    Some(x) => x,
                    None => {
                        let mut x = unit_width * actual_i as f32;
                        if x_boundary_gap {
                            x += unit_width / 2.0;
                        }
                        x
                    }
                };
                let y = y_axis_values.get_offset_height(effective_value, max_height);
                let pt: Point = (x, y).into();
                if let Some(p0) = prev_pt {
                    visible_segments.push((p0, pt));
                }
                if first_pt.is_none() {
                    first_pt = Some((pt, actual_i, value));
                } else if second_pt.is_none() && prev_pt.is_some() {
                    second_pt = Some(pt);
                }
                prev_pt = Some(pt);
                last_pt = Some((pt, actual_i, value));
            }

            let color = get_color(&self.series.colors, series.index.unwrap_or(index));
            if let (Some((pt0, i0, v0)), Some((pt1, i1, v1))) = (first_pt, last_pt) {
                if matches!(end_label, EndLabelPosition::End | EndLabelPosition::Both) {
                    right_items.push(EndpointItem {
                        pt: pt1,
                        next_pt: None,
                        text: self.format_end_label(series, i1, v1, formatter),
                        color,
                    });
                }
                if matches!(end_label, EndLabelPosition::Start | EndLabelPosition::Both)
                    && !(end_label == EndLabelPosition::Both && i0 == i1)
                {
                    left_items.push(EndpointItem {
                        pt: pt0,
                        next_pt: second_pt,
                        text: self.format_end_label(series, i0, v0, formatter),
                        color,
                    });
                }
            }
        }

        let font_size = self.series.label.font.size;
        let min_step = font_size + 3.0;
        let top_bound = font_size * 0.5;
        let bottom_bound = (axis_height - font_size * 0.3).max(top_bound);

        let place_ys = |items: &[EndpointItem]| -> Vec<f32> {
            let mut ys: Vec<(usize, f32)> = items
                .iter()
                .enumerate()
                .map(|(i, item)| (i, item.pt.y))
                .collect();
            if avoid_overlap && ys.len() > 1 {
                relax_end_labels(&mut ys, min_step, top_bound, bottom_bound);
            }
            let mut out = vec![0.0_f32; items.len()];
            for (idx, y) in ys {
                out[idx] = y;
            }
            out
        };

        let right_ys = place_ys(&right_items);
        for (item, &placed_y) in right_items.iter().zip(&right_ys) {
            let avail_r =
                (c.width() + c.margin.right - (item.pt.x + END_LABEL_GAP) - 2.0).max(20.0);
            let text = text_ellipsis(&self.font_family, font_size, &item.text, avail_r);
            if (placed_y - item.pt.y).abs() > 2.5 {
                c.line(Line {
                    color: Some(item.color.with_alpha(160)),
                    stroke_width: 1.0,
                    left: item.pt.x + 3.0,
                    top: item.pt.y,
                    right: item.pt.x + END_LABEL_GAP - 2.0,
                    bottom: placed_y,
                    stroke_dash_array: None,
                    ..Default::default()
                });
            }
            c.text_unmeasured(Text {
                text,
                font_family: Some(self.font_family.clone()),
                font_size: Some(font_size),
                font_color: Some(self.series.label.font.color),
                font_weight: self.series.label.font.weight.clone(),
                x: Some(item.pt.x + END_LABEL_GAP),
                y: Some(placed_y + font_size * 0.35),
                text_anchor: Some("start".to_string()),
                ..Default::default()
            });
        }

        let mut outside_left: Vec<&EndpointItem> = vec![];
        let mut inside_left: Vec<&EndpointItem> = vec![];
        for item in &left_items {
            if self.y_axis_hidden || item.pt.x - END_LABEL_GAP >= 24.0 {
                outside_left.push(item);
            } else {
                inside_left.push(item);
            }
        }

        if !outside_left.is_empty() {
            let inside_plot_bottom = (axis_height - font_size * 0.45 - 4.0).max(top_bound);
            let out_bottom =
                if !self.y_axis_hidden && outside_left.iter().any(|item| item.pt.x > 4.0) {
                    inside_plot_bottom
                } else {
                    bottom_bound
                };
            let mut ys: Vec<(usize, f32)> = outside_left
                .iter()
                .enumerate()
                .map(|(i, item)| (i, item.pt.y))
                .collect();
            if avoid_overlap && ys.len() > 1 {
                relax_end_labels(&mut ys, min_step, top_bound, out_bottom);
            }
            let mut placed_ys = vec![0.0_f32; outside_left.len()];
            for (idx, y) in ys {
                placed_ys[idx] = y;
            }
            for (item, placed_y) in outside_left.iter().zip(&mut placed_ys) {
                if !self.y_axis_hidden && item.pt.x > 4.0 {
                    *placed_y = placed_y.min(inside_plot_bottom);
                }
            }
            for (item, &placed_y) in outside_left.iter().zip(&placed_ys) {
                let avail_l = if self.y_axis_hidden {
                    (item.pt.x - END_LABEL_GAP + c.margin.left - 2.0).max(20.0)
                } else {
                    (item.pt.x - END_LABEL_GAP - 2.0).max(20.0)
                };
                let text = text_ellipsis(&self.font_family, font_size, &item.text, avail_l);
                if (placed_y - item.pt.y).abs() > 2.5 {
                    c.line(Line {
                        color: Some(item.color.with_alpha(160)),
                        stroke_width: 1.0,
                        left: item.pt.x - 3.0,
                        top: item.pt.y,
                        right: item.pt.x - END_LABEL_GAP + 2.0,
                        bottom: placed_y,
                        stroke_dash_array: None,
                        ..Default::default()
                    });
                }
                c.text_unmeasured(Text {
                    text,
                    font_family: Some(self.font_family.clone()),
                    font_size: Some(font_size),
                    font_color: Some(self.series.label.font.color),
                    font_weight: self.series.label.font.weight.clone(),
                    x: Some(item.pt.x - END_LABEL_GAP),
                    y: Some(placed_y + font_size * 0.35),
                    text_anchor: Some("end".to_string()),
                    ..Default::default()
                });
            }
        }

        if !inside_left.is_empty() {
            let sym_r = match self.series.symbol {
                Some(Symbol::Circle(r, _))
                | Some(Symbol::Rect(r, _))
                | Some(Symbol::Triangle(r, _))
                | Some(Symbol::Diamond(r, _))
                    if r.is_finite() && r > 0.0 =>
                {
                    r
                }
                _ => self.series.stroke_width.max(2.0),
            };
            let clearance = sym_r + 6.0 + font_size * 0.5;
            let in_top = font_size * 0.5 + 1.0;
            let in_bottom = (axis_height - font_size * 0.5 - 3.0).max(in_top);
            let avoid_half_h = font_size * 0.5 + 2.0 + (self.series.stroke_width * 0.5).max(1.0);
            let tight_half_h = font_size * 0.5 + 2.0;

            struct InsidePrepared {
                text: String,
                target_y: f32,
                safe_intervals: Vec<(f32, f32)>,
            }

            let mut prepared: Vec<InsidePrepared> = Vec::with_capacity(inside_left.len());
            for item in &inside_left {
                let label_x = item.pt.x + END_LABEL_GAP;
                let avail_in = (c.width() - label_x - 2.0).max(20.0);
                let text = text_ellipsis(&self.font_family, font_size, &item.text, avail_in);
                let text_w = measure_text_width_family(&self.font_family, font_size, &text)
                    .map(|b| b.width())
                    .unwrap_or_default();
                let rx0 = label_x;
                let rx1 = label_x + text_w.max(4.0);
                let y_spans: Vec<(f32, f32)> = visible_segments
                    .iter()
                    .filter_map(|&(p0, p1)| segment_y_span_over_x(p0, p1, rx0, rx1))
                    .collect();
                let build_safe = |pad: f32| -> Vec<(f32, f32)> {
                    let blockers: Vec<(f32, f32)> = y_spans
                        .iter()
                        .map(|&(lo, hi)| (lo - pad, hi + pad))
                        .collect();
                    subtract_intervals(&[(in_top, in_bottom)], &blockers)
                };
                let mut safe_intervals = build_safe(avoid_half_h);
                if safe_intervals.is_empty() {
                    safe_intervals = build_safe(tight_half_h);
                }

                let pref_y = if let Some(next) = item.next_pt {
                    let dx = next.x - item.pt.x;
                    let line_y_at = |x: f32| -> f32 {
                        if dx.abs() <= 1e-3 {
                            item.pt.y
                        } else {
                            let t = ((x - item.pt.x) / dx).clamp(0.0, 1.0);
                            item.pt.y + (next.y - item.pt.y) * t
                        }
                    };
                    if next.y < item.pt.y - 1.0 {
                        // Line rises from the start point: place below if room, otherwise clear above the segment.
                        if item.pt.y + clearance <= in_bottom {
                            item.pt.y + clearance
                        } else {
                            let seg_y = line_y_at((label_x + text_w * 0.75).min(next.x));
                            (seg_y.min(item.pt.y) - sym_r - 5.0 - font_size * 0.5)
                                .clamp(in_top, in_bottom)
                        }
                    } else if item.pt.y - clearance >= in_top {
                        item.pt.y - clearance
                    } else if next.y > item.pt.y + 1.0 {
                        let seg_y = line_y_at((label_x + text_w * 0.75).min(next.x));
                        (seg_y.max(item.pt.y) + sym_r + 5.0 + font_size * 0.5)
                            .clamp(in_top, in_bottom)
                    } else {
                        (item.pt.y + clearance).clamp(in_top, in_bottom)
                    }
                } else if item.pt.y - clearance >= in_top {
                    item.pt.y - clearance
                } else {
                    (item.pt.y + clearance).clamp(in_top, in_bottom)
                };
                let target_y =
                    if safe_intervals.is_empty() || intervals_contain(&safe_intervals, pref_y) {
                        pref_y
                    } else {
                        nearest_in_intervals(&safe_intervals, pref_y).unwrap_or(pref_y)
                    };
                prepared.push(InsidePrepared {
                    text,
                    target_y,
                    safe_intervals,
                });
            }

            let mut ys: Vec<(usize, f32)> = prepared
                .iter()
                .enumerate()
                .map(|(i, p)| (i, p.target_y))
                .collect();
            if avoid_overlap && ys.len() > 1 {
                relax_end_labels(&mut ys, min_step, in_top, in_bottom);
                let safe_sets: Vec<&[(f32, f32)]> = prepared
                    .iter()
                    .map(|p| p.safe_intervals.as_slice())
                    .collect();
                let pt_ys: Vec<f32> = inside_left.iter().map(|it| it.pt.y).collect();
                let target_ys: Vec<f32> = prepared.iter().map(|p| p.target_y).collect();
                resolve_inside_left_slots(
                    &mut ys, &safe_sets, &pt_ys, &target_ys, min_step, in_top, in_bottom,
                );
            }
            let mut placed_ys = vec![0.0_f32; inside_left.len()];
            for (idx, y) in ys {
                placed_ys[idx] = y;
            }
            for ((item, prep), &placed_y) in inside_left.iter().zip(prepared).zip(&placed_ys) {
                if (placed_y - item.pt.y).abs() > clearance + font_size * 0.35 {
                    c.line(Line {
                        color: Some(item.color.with_alpha(160)),
                        stroke_width: 1.0,
                        left: item.pt.x + 2.0,
                        top: item.pt.y,
                        right: item.pt.x + END_LABEL_GAP - 2.0,
                        bottom: placed_y,
                        stroke_dash_array: None,
                        ..Default::default()
                    });
                }
                c.text_unmeasured(Text {
                    text: prep.text,
                    font_family: Some(self.font_family.clone()),
                    font_size: Some(font_size),
                    font_color: Some(self.series.label.font.color),
                    font_weight: self.series.label.font.weight.clone(),
                    x: Some(item.pt.x + END_LABEL_GAP),
                    y: Some(placed_y + font_size * 0.35),
                    text_anchor: Some("start".to_string()),
                    ..Default::default()
                });
            }
        }
    }

    /// Renders the line widget for canvas, returning the collected series
    /// labels and any line entrance-animation CSS rules.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_line(
        &self,
        c: Canvas,
        series_list: &[&Series],
        y_axis_values_list: &[&AxisValues],
        max_height: f32,
        axis_height: f32,
        series_data_count: usize,
        x_scale: Option<&ContinuousX>,
        animation: Option<&AnimationConfig>,
        tooltip: bool,
    ) -> (Vec<Vec<SeriesLabel>>, String) {
        if series_list.is_empty() {
            return (vec![], String::new());
        }
        let mut c1 = c;
        let mut line_anim = LineAnimState::default();
        let x_boundary_gap = self.x_axis.boundary_gap.unwrap_or(true);
        let split_unit_offset = if !x_boundary_gap { 1.0_f32 } else { 0.0_f32 };
        // A single point without boundary gap would give 0 units (inf width).
        let split_unit_count = (series_data_count as f32 - split_unit_offset).max(1.0);
        let unit_width = c1.width() / split_unit_count;
        let label_series_count = series_list.iter().filter(|s| s.label_show).count();
        let mut series_labels_list = Vec::with_capacity(label_series_count);
        let tip_font_color = self.tooltip_font_color(self.series.label.font.color);
        let tip_font_size = self.tooltip_font_size(self.series.label.font.size);

        // Bands first, so every line is drawn over every band. A point with
        // a missing bound (or no place on the x axis) ends a stretch of band.
        let mut band_tips: Vec<BandTip> = vec![];
        for (index, series) in series_list.iter().enumerate() {
            let Some(band) = &series.band else {
                continue;
            };
            let y_axis_values = if series.y_axis_index >= y_axis_values_list.len() {
                y_axis_values_list[0]
            } else {
                y_axis_values_list[series.y_axis_index]
            };
            let color = get_color(&self.series.colors, series.index.unwrap_or(index))
                .with_alpha(BAND_ALPHA);
            let smooth = series.step.is_none() && series.smooth.unwrap_or(self.series.smooth);
            let (mut top, mut bottom): (Vec<Point>, Vec<Point>) = (
                Vec::with_capacity(band.len()),
                Vec::with_capacity(band.len()),
            );
            for i in 0..=band.len() {
                let slot = match x_scale {
                    Some(_) => self.x_slot(series, i),
                    None => i.saturating_add(series.start_index),
                };
                let x = if slot >= series_data_count {
                    None
                } else {
                    match x_scale {
                        Some(scale) => self.x_value(series, slot).map(|v| scale.px(v)),
                        None if x_boundary_gap => Some(unit_width * slot as f32 + unit_width / 2.0),
                        None => Some(unit_width * slot as f32),
                    }
                };
                if let (Some((lower, upper)), Some(x)) = (band.bounds(i), x) {
                    let top_y = y_axis_values.get_offset_height(upper, max_height);
                    let bottom_y = y_axis_values.get_offset_height(lower, max_height);
                    top.push((x, top_y).into());
                    bottom.push((x, bottom_y).into());
                    // Where the line has a point its tooltip tells the bounds;
                    // elsewhere the band needs a hover target of its own.
                    let has_point = matches!(
                        series.data.get(i),
                        Some(Some(v)) if v.is_finite() && *v != NIL_VALUE
                    );
                    if tooltip && !has_point {
                        band_tips.push(BandTip {
                            series: index,
                            slot,
                            x,
                            top: top_y,
                            bottom: bottom_y,
                            lower,
                            upper,
                        });
                    }
                    continue;
                }
                // End of a stretch (the index past the last point always is).
                let (top, bottom) = (std::mem::take(&mut top), std::mem::take(&mut bottom));
                if top.len() < 2 {
                    continue;
                }
                let dataset = vec![("series".to_string(), series.name.clone())];
                if smooth {
                    c1.monotone_smooth_band(SmoothBand {
                        top,
                        bottom,
                        fill: Some(color),
                        class: Some("ct-band".to_string()),
                        dataset,
                        ..Default::default()
                    });
                } else {
                    // The band of a stepped line steps along with it.
                    let (mut points, bottom) = match series.step {
                        Some(step) => (step_points(&top, step), step_points(&bottom, step)),
                        None => (top, bottom),
                    };
                    points.extend(bottom.into_iter().rev());
                    c1.polygon(Polygon {
                        fill: Some(color),
                        points,
                        class: Some("ct-band".to_string()),
                        dataset,
                        ..Default::default()
                    });
                }
            }
        }

        // Stack accumulators for line series: (stack_name, y_axis_index) -> Vec<f32>
        // of cumulative data values per x-position (data space, not pixel space).
        let mut stack_acc: Vec<(&str, usize, Vec<f32>)> = vec![];

        for (index, series) in series_list.iter().enumerate() {
            let y_axis_values = if series.y_axis_index >= y_axis_values_list.len() {
                y_axis_values_list[0]
            } else {
                y_axis_values_list[series.y_axis_index]
            };

            // Previous stack totals, updated in place. A non-stacked series
            // reads a base of 0 and allocates nothing.
            let acc_idx = series.stack.as_deref().map(|key| {
                if let Some(pos) = stack_acc
                    .iter()
                    .position(|&(k, axis, _)| k == key && axis == series.y_axis_index)
                {
                    pos
                } else {
                    stack_acc.push((key, series.y_axis_index, vec![0.0_f32; series_data_count]));
                    stack_acc.len() - 1
                }
            });
            let is_stacked = acc_idx.is_some();

            let n_pts = series.data.len();
            let mut points: Vec<Point> = Vec::with_capacity(n_pts);
            // For stacked fills: the "floor" points of the previous stack level.
            let mut floor_points: Vec<Point> = if is_stacked {
                Vec::with_capacity(n_pts)
            } else {
                Vec::new()
            };
            let mut points_list: Vec<Vec<Point>> = Vec::with_capacity(1);
            let mut floor_points_list: Vec<Vec<Point>> = if is_stacked {
                Vec::with_capacity(1)
            } else {
                Vec::new()
            };
            // Labels and hit targets are only built when something displays them.
            let track_points = series.label_show || tooltip || !series.mark_points.is_empty();
            let format_every_label = series.label_show || tooltip;
            let mut series_labels = if track_points {
                Vec::with_capacity(n_pts)
            } else {
                Vec::new()
            };
            let mut point_datasets = if tooltip {
                Vec::with_capacity(n_pts)
            } else {
                Vec::new()
            };
            // `(x, low end, high end)` of the error bars of the points.
            let mut error_bars: Vec<(f32, f32, f32)> = if series.error_bar.is_some() {
                Vec::with_capacity(n_pts)
            } else {
                Vec::new()
            };
            let has_bounds = series.band.is_some() || series.error_bar.is_some();

            let mut max_value = f32::MIN;
            let mut min_value = f32::MAX;
            let mut max_index = 0;
            let mut min_index = 0;
            let mut max_actual_i = 0;
            let mut min_actual_i = 0;
            let mut max_raw = 0.0_f32;
            let mut min_raw = 0.0_f32;
            // The points that are marked by their index: for each its
            // index, where it is among the labels, and what its label is
            // made of.
            let marked: Vec<usize> = if series.mark_points.is_empty() {
                Vec::new()
            } else {
                series
                    .mark_points
                    .iter()
                    .filter_map(|mark_point| match mark_point.category {
                        MarkPointCategory::Index(index) => Some(index),
                        _ => None,
                    })
                    .collect()
            };
            let mut indexed: Vec<(usize, usize, usize, f32)> = vec![];

            for (i, value) in series.iter_values().enumerate() {
                let actual_i = match x_scale {
                    Some(_) => self.x_slot(series, i),
                    None => i.saturating_add(series.start_index),
                };
                // On a continuous axis the point sits at its x value; one
                // without an x value breaks the line like a missing point.
                let continuous_x = x_scale.map(|scale| {
                    self.x_value(series, actual_i)
                        .map(|x_value| scale.px(x_value))
                });
                if value == NIL_VALUE || continuous_x == Some(None) {
                    if !points.is_empty() {
                        points_list.push(std::mem::take(&mut points));
                        floor_points_list.push(std::mem::take(&mut floor_points));
                    }
                    continue;
                }
                if actual_i >= series_data_count {
                    continue;
                }

                let base_acc = match acc_idx {
                    Some(idx) => stack_acc[idx].2[actual_i],
                    None => 0.0,
                };
                let effective_value = base_acc + value;

                // Index into `series_labels` (which skips missing points), not
                // the raw data index, so a mark point lands on the right label.
                if track_points {
                    if effective_value > max_value {
                        max_value = effective_value;
                        max_index = series_labels.len();
                        max_actual_i = actual_i;
                        max_raw = value;
                    }
                    if effective_value < min_value {
                        min_value = effective_value;
                        min_index = series_labels.len();
                        min_actual_i = actual_i;
                        min_raw = value;
                    }
                    if !marked.is_empty() && marked.contains(&i) {
                        indexed.push((i, series_labels.len(), actual_i, value));
                    }
                }

                let x = match continuous_x.flatten() {
                    Some(x) => x,
                    None => {
                        let mut x = unit_width * actual_i as f32;
                        if x_boundary_gap {
                            x += unit_width / 2.0;
                        }
                        x
                    }
                };
                let y = y_axis_values.get_offset_height(effective_value, max_height);
                points.push((x, y).into());
                if let Some((lower, upper)) = series.error_bar.as_ref().and_then(|e| e.bounds(i)) {
                    error_bars.push((
                        x,
                        y_axis_values.get_offset_height(lower, max_height),
                        y_axis_values.get_offset_height(upper, max_height),
                    ));
                }

                // Floor points for stacked area fill (previous cumulative level).
                if is_stacked {
                    let floor_y = y_axis_values.get_offset_height(base_acc, max_height);
                    floor_points.push((x, floor_y).into());
                }

                if let Some(idx) = acc_idx {
                    stack_acc[idx].2[actual_i] = effective_value;
                }

                if track_points {
                    let text = if format_every_label {
                        self.format_series_label(series, actual_i, value)
                    } else {
                        String::new()
                    };
                    series_labels.push(SeriesLabel {
                        point: (x, y).into(),
                        text,
                    });
                    if tooltip {
                        let mut dataset = self.point_dataset(series, actual_i, value);
                        // A point inside a band, or with an error bar, also
                        // tells its bounds.
                        let range = if has_bounds {
                            [&series.band, &series.error_bar]
                                .into_iter()
                                .flatten()
                                .find_map(|b| b.bounds(i))
                                .map(|(lower, upper)| {
                                    let (lower, upper) = (format_float(lower), format_float(upper));
                                    dataset.push(("lower".to_string(), lower.clone()));
                                    dataset.push(("upper".to_string(), upper.clone()));
                                    format!(" ({lower} – {upper})")
                                })
                        } else {
                            None
                        };
                        point_datasets.push((dataset, range));
                    }
                }
            }

            if !points.is_empty() {
                points_list.push(points);
                floor_points_list.push(floor_points);
            }

            // Mark points only need the labels of the points they are on,
            // not one per point.
            if track_points && !format_every_label {
                if let Some(label) = series_labels.get_mut(max_index) {
                    label.text = self.format_series_label(series, max_actual_i, max_raw);
                }
                if min_index != max_index
                    && let Some(label) = series_labels.get_mut(min_index)
                {
                    label.text = self.format_series_label(series, min_actual_i, min_raw);
                }
                for (_, label_index, actual_i, raw) in indexed.iter() {
                    if let Some(label) = series_labels.get_mut(*label_index)
                        && label.text.is_empty()
                    {
                        label.text = self.format_series_label(series, *actual_i, *raw);
                    }
                }
            }

            if series.label_show {
                if tooltip || !series.mark_points.is_empty() {
                    series_labels_list.push(series_labels.clone());
                } else {
                    series_labels_list.push(std::mem::take(&mut series_labels));
                }
            }

            let color = get_color(&self.series.colors, series.index.unwrap_or(index));
            let fill_color = color.with_alpha(self.fill_alpha(100));
            let fill: Fill = fill_color.into();
            let series_fill = series.fill.unwrap_or(self.series.fill);
            // The area of a line reaches down to the start of its axis,
            // which is at the top when the axis is inverse.
            let fill_bottom = if y_axis_values.inverse {
                0.0
            } else {
                axis_height
            };
            // Steps have corners: a stepped line is never smooth.
            let step = series.step;
            let series_smooth = step.is_none() && series.smooth.unwrap_or(self.series.smooth);
            let mut symbol = series.symbol.clone().or_else(|| self.series.symbol.clone());

            let seg_count = points_list.len();
            for (seg_idx, (points, floor)) in
                points_list.into_iter().zip(floor_points_list).enumerate()
            {
                // Fill first, then stroke. The stacked-area polygon is
                // identical for smooth and straight lines, so it lives in
                // one place; only the non-stacked fill and the stroke
                // itself differ by `series.smooth`. The stroke takes ownership
                // of `points`; the fill clones only when it is also drawn.
                // The outline of the area: the line itself, or its steps.
                let outline = |points: &[Point]| match step {
                    Some(step) => step_points(points, step),
                    None => points.to_vec(),
                };
                if series_fill {
                    if is_stacked {
                        // Area between the current and previous stack
                        // level: top points forward + floor reversed.
                        let mut poly = outline(&points);
                        let mut rev_floor = outline(&floor);
                        rev_floor.reverse();
                        poly.extend(rev_floor);
                        if animation.is_some() {
                            line_anim.mark_fill();
                        }
                        c1.polygon(Polygon {
                            fill: Some(fill_color),
                            points: poly,
                            class: animation.map(|_| "line-fill-anim".to_string()),
                            style: animation.map(|a| a.delay_style(index)),
                            ..Default::default()
                        });
                    } else {
                        if let Some(anim) = animation {
                            line_anim.mark_fill();
                            c1.push_group_open(
                                Some("line-fill-anim".to_string()),
                                Some(anim.delay_style(index)),
                                None,
                            );
                        }
                        if series_smooth {
                            c1.monotone_smooth_line_fill(SmoothLineFill {
                                fill,
                                points: points.clone(),
                                bottom: fill_bottom,
                            });
                        } else {
                            c1.straight_line_fill(StraightLineFill {
                                fill,
                                points: outline(&points),
                                bottom: fill_bottom,
                                ..Default::default()
                            });
                        }
                        if animation.is_some() {
                            c1.push_group_close();
                        }
                    }
                }
                let (line_class, line_style) = if let Some(anim) = animation {
                    let dashed = series.stroke_dash_array.is_some();
                    if !series_smooth
                        && !dashed
                        && let Some(step) = step
                    {
                        let stepped = step_points(&points, step);
                        line_anim.next_segment(anim, index, &stepped, false, true, false)
                    } else {
                        line_anim.next_segment(anim, index, &points, series_smooth, true, dashed)
                    }
                } else {
                    (None, None)
                };
                let seg_symbol = if seg_idx + 1 == seg_count {
                    symbol.take()
                } else {
                    symbol.clone()
                };
                if series_smooth {
                    c1.monotone_smooth_line(SmoothLine {
                        points,
                        color: Some(color),
                        stroke_width: self.series.stroke_width,
                        symbol: seg_symbol,
                        stroke_dash_array: series.stroke_dash_array.clone(),
                        class: line_class,
                        style: line_style,
                        ..Default::default()
                    });
                } else {
                    c1.straight_line(StraightLine {
                        points,
                        color: Some(color),
                        stroke_width: self.series.stroke_width,
                        symbol: seg_symbol,
                        stroke_dash_array: series.stroke_dash_array.clone(),
                        class: line_class,
                        style: line_style,
                        step,
                        ..Default::default()
                    });
                }
            }

            // The error bars of the points, over the line, in its color.
            let error_bar_width = SeriesBand::error_bar_width(series.error_bar.as_ref());
            for (x, low, high) in error_bars {
                render_error_bar(&mut c1, x, (low, high), 4.0, (color, error_bar_width));
            }

            // Transparent hit-circles at each data point (the line's own
            // symbols are batch-drawn). Each carries a native <title>
            // (accessibility) and the `ct-trigger` class, immediately
            // followed by a hidden `.ct-tip` label revealed on hover.
            if tooltip {
                let show_css_tip = !self.tooltip.title_only;
                let hit_class = show_css_tip.then(|| "ct-trigger".to_string());
                let hit_r = self.series.stroke_width.max(2.0) + 2.0;
                for (label, (dataset, range)) in series_labels.iter().zip(point_datasets) {
                    let text = format!(
                        "{}: {}{}",
                        series.name,
                        label.text,
                        range.as_deref().unwrap_or("")
                    );
                    c1.circle(Circle {
                        cx: label.point.x,
                        cy: label.point.y,
                        r: hit_r,
                        fill: Some(Color::transparent()),
                        title: Some(text.clone()),
                        class: hit_class.clone(),
                        dataset,
                        ..Default::default()
                    });
                    if show_css_tip {
                        c1.text_unmeasured(Text {
                            text,
                            class: Some("ct-tip".to_string()),
                            font_weight: self.tooltip.font.weight.clone(),
                            font_family: Some(self.font_family.clone()),
                            font_color: Some(tip_font_color),
                            font_size: Some(tip_font_size),
                            x: Some(label.point.x),
                            y: Some(label.point.y),
                            dy: Some(-8.0),
                            text_anchor: Some("middle".to_string()),
                            ..Default::default()
                        });
                    }
                }
                // The band points without a line point: a transparent strip
                // across the band, as wide as the hit-circles above.
                for tip in band_tips.iter().filter(|tip| tip.series == index) {
                    let (lower, upper) = (format_float(tip.lower), format_float(tip.upper));
                    let text = format!("{}: {lower} – {upper}", series.name);
                    let mut dataset = Vec::with_capacity(4);
                    dataset.push(("series".to_string(), series.name.clone()));
                    if let Some(category) = self.x_label(series, tip.slot) {
                        dataset.push(("category".to_string(), category.into_owned()));
                    }
                    dataset.push(("lower".to_string(), lower));
                    dataset.push(("upper".to_string(), upper));
                    c1.rect(Rect {
                        fill: Some(Color::transparent().into()),
                        left: tip.x - hit_r,
                        top: tip.top,
                        width: hit_r * 2.0,
                        height: (tip.bottom - tip.top).max(1.0),
                        title: Some(text.clone()),
                        class: hit_class.clone(),
                        // Nothing is painted, so ask for the hover anyway.
                        style: Some("pointer-events:all".to_string()),
                        dataset,
                        ..Default::default()
                    });
                    if show_css_tip {
                        c1.text_unmeasured(Text {
                            text,
                            class: Some("ct-tip".to_string()),
                            font_weight: self.tooltip.font.weight.clone(),
                            font_family: Some(self.font_family.clone()),
                            font_color: Some(tip_font_color),
                            font_size: Some(tip_font_size),
                            x: Some(tip.x),
                            y: Some(tip.top),
                            dy: Some(-8.0),
                            text_anchor: Some("middle".to_string()),
                            ..Default::default()
                        });
                    }
                }
            }

            // One marker for a point, however often it is asked for.
            let mut marked_labels: Vec<usize> = vec![];
            for mark_point in series.mark_points.iter() {
                let mp_index = match mark_point.category {
                    MarkPointCategory::Max => Some(max_index),
                    MarkPointCategory::Min => Some(min_index),
                    MarkPointCategory::Index(index) => indexed
                        .iter()
                        .find(|(i, ..)| *i == index)
                        .map(|(_, label_index, ..)| *label_index),
                };
                let Some(mp_index) = mp_index.filter(|index| !marked_labels.contains(index)) else {
                    continue;
                };
                marked_labels.push(mp_index);
                if let Some(label) = series_labels.get(mp_index) {
                    // As large as the value in it needs, its tip above the
                    // point.
                    let r = self.mark_point_radius(&label.text);
                    let y = label.point.y - r * 1.5 - MARK_POINT_GAP;
                    c1.bubble(Bubble {
                        x: label.point.x,
                        y,
                        r,
                        fill: color,
                    });
                    // In the middle of it, in white on a dark marker and in
                    // a dark grey on a light one.
                    let font_color = if color.is_light() {
                        "#464646".into()
                    } else {
                        Color::white()
                    };
                    c1.text(Text {
                        text: label.text.clone(),
                        font_color: Some(font_color),
                        font_family: Some(self.font_family.clone()),
                        font_size: Some(self.series.label.font.size),
                        font_weight: self.series.label.font.weight.clone(),
                        x: Some(label.point.x),
                        y: Some(y),
                        text_anchor: Some("middle".to_string()),
                        dominant_baseline: Some("central".to_string()),
                        ..Default::default()
                    });
                }
            }
        }
        (series_labels_list, line_anim.finish(animation))
    }
}

/// Accumulates per-segment arc-length stroke-draw and area/dash fade CSS for
/// line series without emitting static `stroke-dasharray` / `opacity: 0`
/// declarations outside `@keyframes`.
#[derive(Default)]
pub(crate) struct LineAnimState {
    css: String,
    seg_k: usize,
    has_fade: bool,
    has_fill: bool,
}

impl LineAnimState {
    pub(crate) fn next_segment(
        &mut self,
        anim: &AnimationConfig,
        series_idx: usize,
        points: &[Point],
        smooth: bool,
        monotone_y: bool,
        dashed: bool,
    ) -> (Option<String>, Option<String>) {
        if dashed {
            self.has_fade = true;
            return (
                Some("line-fade".to_string()),
                Some(anim.delay_style(series_idx)),
            );
        }
        let arc_len = if smooth {
            smooth_path_length(points, false, monotone_y)
        } else {
            straight_path_length(points, false)
        };
        let len = (arc_len.ceil() as u32).max(1);
        let k = self.seg_k;
        self.seg_k += 1;
        let delay = anim.stagger_delay_ms(series_idx);
        if !self.css.is_empty() {
            self.css.push(' ');
        }
        self.css.push_str(&format!(
            "@keyframes line-draw-{k}{{from{{stroke-dasharray:{len};stroke-dashoffset:{len}}}to{{stroke-dasharray:{len};stroke-dashoffset:0}}}} \
             .line-anim-{k}{{animation:line-draw-{k} {}ms {} {}ms backwards}}",
            anim.duration,
            anim.safe_easing(),
            delay
        ));
        (Some(format!("line-anim-{k}")), None)
    }

    pub(crate) fn mark_fill(&mut self) {
        self.has_fill = true;
    }

    pub(crate) fn finish(mut self, anim: Option<&AnimationConfig>) -> String {
        if let Some(anim) = anim {
            let easing = anim.safe_easing();
            if self.has_fade || self.has_fill {
                if !self.css.is_empty() {
                    self.css.push(' ');
                }
                self.css
                    .push_str("@keyframes line-fade{from{opacity:0}to{opacity:1}}");
            }
            if self.has_fade {
                self.css.push_str(&format!(
                    " .line-fade{{animation:line-fade {}ms {} both}}",
                    anim.duration, easing
                ));
            }
            if self.has_fill {
                self.css.push_str(&format!(
                    " .line-fill-anim{{animation:line-fade {}ms {} both}}",
                    anim.duration, easing
                ));
            }
        }
        self.css
    }
}

fn segment_y_span_over_x(p0: Point, p1: Point, rx0: f32, rx1: f32) -> Option<(f32, f32)> {
    if p0.x.max(p1.x) < rx0 || p0.x.min(p1.x) > rx1 {
        return None;
    }
    let dx = p1.x - p0.x;
    if dx.abs() <= 1e-4 {
        return Some((p0.y.min(p1.y), p0.y.max(p1.y)));
    }
    let ta = ((rx0 - p0.x) / dx).clamp(0.0, 1.0);
    let tb = ((rx1 - p0.x) / dx).clamp(0.0, 1.0);
    let (t0, t1) = if ta <= tb { (ta, tb) } else { (tb, ta) };
    let y0 = p0.y + (p1.y - p0.y) * t0;
    let y1 = p0.y + (p1.y - p0.y) * t1;
    Some((y0.min(y1), y0.max(y1)))
}

fn subtract_intervals(base: &[(f32, f32)], blockers: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let mut cur = base.to_vec();
    for &(blo, bhi) in blockers {
        if bhi <= blo {
            continue;
        }
        let mut next = Vec::with_capacity(cur.len() + 1);
        for (alo, ahi) in cur {
            if bhi <= alo || blo >= ahi {
                next.push((alo, ahi));
            } else {
                if blo > alo + 0.05 {
                    next.push((alo, blo));
                }
                if bhi < ahi - 0.05 {
                    next.push((bhi, ahi));
                }
            }
        }
        cur = next;
    }
    cur
}

fn intervals_contain(intervals: &[(f32, f32)], y: f32) -> bool {
    intervals
        .iter()
        .any(|&(lo, hi)| y >= lo - 0.05 && y <= hi + 0.05)
}

fn nearest_in_intervals(intervals: &[(f32, f32)], target: f32) -> Option<f32> {
    intervals
        .iter()
        .map(|&(lo, hi)| target.clamp(lo, hi))
        .min_by(|a, b| (a - target).abs().total_cmp(&(b - target).abs()))
}

fn resolve_inside_left_slots(
    ys: &mut [(usize, f32)],
    safe_sets: &[&[(f32, f32)]],
    pt_ys: &[f32],
    target_ys: &[f32],
    min_step: f32,
    in_top: f32,
    in_bottom: f32,
) {
    let n = ys.len();
    let count_violations = |cand: &[(usize, f32)]| -> (usize, f32) {
        let mut sorted = cand.to_vec();
        sorted.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        let mut viol = 0usize;
        for (k, &(idx, y)) in sorted.iter().enumerate() {
            if !safe_sets[idx].is_empty() && !intervals_contain(safe_sets[idx], y) {
                viol += 1;
            }
            if k > 0 && sorted[k].1 - sorted[k - 1].1 < min_step - 0.5 {
                viol += 1;
            }
        }
        let dist: f32 = sorted.iter().map(|&(idx, y)| (y - pt_ys[idx]).abs()).sum();
        (viol, dist)
    };

    if count_violations(ys).0 == 0 {
        return;
    }

    // Tier 1: Preserve vertical ordering by packing collided clusters upward or downward out of
    // whichever segment band `relax_end_labels` pushed them into.
    let mut best = ys.to_vec();
    let mut best_score = count_violations(&best);

    for _ in 0..n * 2 {
        let mut cur = best.clone();
        cur.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        let Some(bad_pos) = cur.iter().position(|&(idx, y)| {
            !safe_sets[idx].is_empty() && !intervals_contain(safe_sets[idx], y)
        }) else {
            break;
        };
        let bad_idx = cur[bad_pos].0;
        let bad_y = cur[bad_pos].1;
        let up_edge = safe_sets[bad_idx]
            .iter()
            .filter(|&&(_, hi)| hi < bad_y)
            .map(|&(_, hi)| hi)
            .next_back();
        let down_edge = safe_sets[bad_idx]
            .iter()
            .filter(|&&(lo, _)| lo > bad_y)
            .map(|&(lo, _)| lo)
            .next();

        let mut improved = false;
        if let Some(edge) = up_edge {
            let mut trial = cur.clone();
            trial[bad_pos].1 = edge.clamp(in_top, in_bottom);
            for m in (0..bad_pos).rev() {
                trial[m].1 = trial[m].1.min(trial[m + 1].1 - min_step).max(in_top);
            }
            for m in (bad_pos + 1)..n {
                trial[m].1 = trial[m].1.max(trial[m - 1].1 + min_step).min(in_bottom);
            }
            let sc = count_violations(&trial);
            if sc < best_score {
                best = trial;
                best_score = sc;
                improved = true;
            }
        }
        if let Some(edge) = down_edge {
            let mut trial = cur;
            trial[bad_pos].1 = edge.clamp(in_top, in_bottom);
            for m in (bad_pos + 1)..n {
                trial[m].1 = trial[m].1.max(trial[m - 1].1 + min_step).min(in_bottom);
            }
            for m in (0..bad_pos).rev() {
                trial[m].1 = trial[m].1.min(trial[m + 1].1 - min_step).max(in_top);
            }
            let sc = count_violations(&trial);
            if sc < best_score {
                best = trial;
                best_score = sc;
                improved = true;
            }
        }
        if !improved || best_score.0 == 0 {
            break;
        }
    }

    // Tier 2: If preserving order still hits another line or runs out of one side's space,
    // allow re-ordering into non-intersecting vertical slots (most constrained labels first).
    if best_score.0 > 0 {
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by(|&a, &b| {
            let span_a: f32 = safe_sets[a].iter().map(|&(l, h)| h - l).sum();
            let span_b: f32 = safe_sets[b].iter().map(|&(l, h)| h - l).sum();
            span_a
                .total_cmp(&span_b)
                .then_with(|| pt_ys[a].total_cmp(&pt_ys[b]))
                .then_with(|| a.cmp(&b))
        });
        let mut greedy: Vec<(usize, f32)> = Vec::with_capacity(n);
        for idx in order {
            let blockers: Vec<(f32, f32)> = greedy
                .iter()
                .map(|&(_, py)| (py - min_step, py + min_step))
                .collect();
            let base: Vec<(f32, f32)> = if safe_sets[idx].is_empty() {
                vec![(in_top, in_bottom)]
            } else {
                safe_sets[idx].to_vec()
            };
            let free = subtract_intervals(&base, &blockers);
            let chosen = nearest_in_intervals(&free, target_ys[idx])
                .or_else(|| {
                    let any_free = subtract_intervals(&[(in_top, in_bottom)], &blockers);
                    nearest_in_intervals(&any_free, target_ys[idx])
                })
                .unwrap_or_else(|| target_ys[idx].clamp(in_top, in_bottom));
            greedy.push((idx, chosen));
        }
        if count_violations(&greedy) < best_score {
            best = greedy;
        }
    }

    ys.copy_from_slice(&best);
}

fn relax_end_labels(ys: &mut [(usize, f32)], min_step: f32, top_bound: f32, bottom_bound: f32) {
    if ys.len() <= 1 {
        return;
    }
    let bottom = bottom_bound.max(top_bound);
    ys.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
    for item in ys.iter_mut() {
        item.1 = item.1.clamp(top_bound, bottom);
    }
    for _ in 0..16 {
        let mut moved = false;
        for m in 1..ys.len() {
            if ys[m].1 < ys[m - 1].1 + min_step {
                let mid = 0.5 * (ys[m - 1].1 + ys[m].1);
                ys[m - 1].1 = mid - 0.5 * min_step;
                ys[m].1 = mid + 0.5 * min_step;
                moved = true;
            }
        }
        if ys[0].1 < top_bound {
            ys[0].1 = top_bound;
            for m in 1..ys.len() {
                let floor = ys[m - 1].1 + min_step;
                if ys[m].1 < floor {
                    ys[m].1 = floor;
                }
            }
            moved = true;
        }
        let last = ys.len() - 1;
        if ys[last].1 > bottom {
            ys[last].1 = bottom;
            for m in (0..last).rev() {
                let ceil = ys[m + 1].1 - min_step;
                if ys[m].1 > ceil {
                    ys[m].1 = ceil;
                }
            }
            moved = true;
        }
        if !moved {
            break;
        }
    }
}
