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

use super::base::{
    ChartBase, LabelBoxes, LineAnimState, axis_value_params, get_y_axis_config, mark_statistics,
    y_axis_split_number,
};
use super::canvas;
use super::codec::{self, DefaultMeta, EssentialMask, ObjectSpec, ValueShape, scalars};
use super::color::*;
use super::common::*;
use super::component::*;
use super::theme::{get_default_theme_name, get_theme};
use super::util::*;
use crate::charts::measure_text_width_family;

/// Side preference for a horizontal bar, lollipop, dumbbell, or overlaid line label.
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
}

/// A horizontal bar chart: categories on the y axis, values on the x axis.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HorizontalBarChart {
    /// The shared chart options (size, series, title/legend, axes); exposed
    /// directly on the chart through `Deref`, e.g. `chart.title.text`.
    pub base: ChartBase,
    // x axis

    // y axis
    /// Y axis configurations; one per axis, up to two.
    pub y_axis_configs: Vec<YAxisConfig>,

    // grid

    // series
    /// Position of the series value labels.
    pub series_label_position: Option<Position>,
    /// How the bar series are drawn (`Bar`, `Lollipop`, or `Dumbbell`).
    pub bar_style: BarStyle,
}

impl std::ops::Deref for HorizontalBarChart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}
impl std::ops::DerefMut for HorizontalBarChart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

codec::define_object_spec! {
    pub(crate) static SPEC: ObjectSpec<HorizontalBarChart> {
        doc_section: "",
        fields: [
            "series_label_position" => ValueShape::Enum(scalars::POSITION_VALUES), default = DefaultMeta::Str("right"), essential = EssentialMask::NONE
                => |t, v, _| { t.series_label_position = scalars::parse_position(v); },
            "bar_style" => ValueShape::Enum(&["bar", "lollipop", "dumbbell"]), default = DefaultMeta::Str("bar"), essential = EssentialMask::NONE
                => |t, v, _| {
                    if let Some(s) = v.as_str() {
                        if s.eq_ignore_ascii_case("lollipop") {
                            t.bar_style = BarStyle::Lollipop;
                        } else if s.eq_ignore_ascii_case("dumbbell") {
                            t.bar_style = BarStyle::Dumbbell;
                        } else {
                            t.bar_style = BarStyle::Bar;
                        }
                    }
                },
        ]
    }
}

impl codec::CoreChartCodec for HorizontalBarChart {
    const SPEC: &'static ObjectSpec<Self> = &SPEC;
    fn base_and_y_axis_mut(&mut self) -> (&mut ChartBase, &mut Vec<YAxisConfig>) {
        (&mut self.base, &mut self.y_axis_configs)
    }
}

impl HorizontalBarChart {
    /// Creates a horizontal bar from json.
    pub fn from_json(data: &str) -> canvas::Result<HorizontalBarChart> {
        let value: serde_json::Value = serde_json::from_str(data)?;
        Self::from_value_checked(&value, false)
    }
    #[allow(dead_code)]
    pub(crate) fn from_value(value: &serde_json::Value) -> canvas::Result<HorizontalBarChart> {
        Self::from_value_checked(value, false)
    }
    pub(crate) fn from_value_checked(
        value: &serde_json::Value,
        _prevalidated: bool,
    ) -> canvas::Result<HorizontalBarChart> {
        codec::decode_core(value, &[&codec::shared::ENVELOPE_META])
    }
    #[cfg_attr(not(feature = "mermaid"), allow(dead_code))]
    pub(crate) fn new_with_resolved_theme(
        series_list: Vec<Series>,
        x_axis_data: Vec<String>,
        theme: std::sync::Arc<super::theme::Theme>,
    ) -> HorizontalBarChart {
        let mut h = HorizontalBarChart {
            ..Default::default()
        };
        h.series_list = series_list;
        h.x_axis.data = x_axis_data;
        h.base.fill_theme(theme, &mut h.y_axis_configs);
        h
    }
    /// Creates a horizontal bar with custom theme.
    pub fn new_with_theme(
        series_list: Vec<Series>,
        x_axis_data: Vec<String>,
        theme: &str,
    ) -> HorizontalBarChart {
        Self::new_with_resolved_theme(series_list, x_axis_data, get_theme(theme))
    }
    /// Creates a horizontal bar with default theme.
    pub fn new(series_list: Vec<Series>, x_axis_data: Vec<String>) -> HorizontalBarChart {
        HorizontalBarChart::new_with_theme(series_list, x_axis_data, &get_default_theme_name())
    }
    /// Renders horizontal dumbbell series: every bar series shares the row
    /// center, connector lines span min..max first, then dots are drawn on top.
    fn render_dumbbell_bars(
        &self,
        c1: &mut canvas::Canvas,
        category_count: usize,
        unit_height: f32,
        value_x: &dyn Fn(f32) -> f32,
    ) -> Vec<Vec<HBarLabel>> {
        struct DumbbellPoint<'a> {
            series_idx: usize,
            series: &'a Series,
            actual_i: usize,
            point_idx: usize,
            value: f32,
            x: f32,
            cy: f32,
        }

        let mut cat_xs: Vec<Vec<(f32, f32, usize)>> = vec![vec![]; category_count];
        let mut dots: Vec<Vec<DumbbellPoint<'_>>> = vec![];

        for (index, series) in self.series_list.iter().enumerate() {
            if series.category == Some(SeriesCategory::Line) {
                continue;
            }
            let mut series_dots = vec![];
            for (i, value) in series.iter_values().enumerate() {
                if value == NIL_VALUE {
                    continue;
                }
                let actual_i = i.saturating_add(series.start_index);
                if actual_i >= category_count {
                    continue;
                }
                let x = value_x(value);
                let cy = unit_height * (category_count - actual_i - 1) as f32 + unit_height / 2.0;
                cat_xs[actual_i].push((x, cy, index));
                series_dots.push(DumbbellPoint {
                    series_idx: index,
                    series,
                    actual_i,
                    point_idx: i,
                    value,
                    x,
                    cy,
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
                color: Some(self.x_axis.stroke_color),
                left: min_x,
                top: cy,
                right: max_x,
                bottom: cy,
                stroke_width: 3.0,
                stroke_dash_array: None,
                class: self.animation.as_ref().map(|_| "bar-fade".to_string()),
                style: self.animation.as_ref().map(|a| a.delay_style(actual_i)),
                ..Default::default()
            });
        }

        let r = (unit_height * 0.15).clamp(3.0, 6.0);
        let mut series_labels_list = vec![];
        for series_dots in dots {
            let Some(first) = series_dots.first() else {
                continue;
            };
            let label_show = first.series.label_show;
            let mut series_labels = vec![];
            for dot in series_dots {
                let color = self.resolve_bar_point_color(dot.series, dot.series_idx, dot.point_idx);
                let label = self.format_series_label(dot.series, dot.actual_i, dot.value);
                let tip = if self.tooltip.show {
                    Some(format!("{}: {}", dot.series.name, label))
                } else {
                    None
                };
                self.render_bar_dot(
                    c1,
                    dot.x,
                    dot.cy,
                    r,
                    color,
                    tip,
                    self.point_dataset(dot.series, dot.actual_i, dot.value),
                    self.animation.as_ref().map(|a| a.delay_style(dot.actual_i)),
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
                    });
                }
            }
            if label_show {
                series_labels_list.push(series_labels);
            }
        }
        series_labels_list
    }

    /// Converts horizontal bar chart to svg.
    pub(crate) fn to_dark_pass(&self, dark: &std::sync::Arc<super::theme::Theme>) -> Self {
        let light = self.resolved_light_theme();
        let mut dc = self.clone();
        dc.base
            .apply_dark_theme_delta(&mut dc.y_axis_configs, &light, dark);
        dc
    }
    /// Renders the chart to an SVG string.
    pub fn svg(&self) -> canvas::Result<String> {
        super::adaptive::render_chart_svg(
            self,
            |c| &c.base,
            |c| &mut c.base,
            |c, _light, dark| Ok(c.to_dark_pass(dark)),
            Self::canvas,
        )
    }
    /// Lays the chart out on a canvas, whose components [`svg`](Self::svg)
    /// serialises: a renderer other than SVG draws them from here.
    pub fn canvas(&self) -> canvas::Result<canvas::Canvas> {
        if self.bar_style == BarStyle::Dumbbell
            && self.series_list.iter().any(|s| s.stack.is_some())
        {
            let mut chart = self.clone();
            for s in &mut chart.series_list {
                s.stack = None;
            }
            return chart.canvas();
        }
        // Shares of the stacks: the same chart, drawn from their percentages.
        if self.stack_percent {
            let mut chart = self.clone();
            chart.base.apply_stack_percent(&mut chart.y_axis_configs);
            // A full stack leaves no room past its bars for their labels.
            if chart.series_label_position.is_none() {
                chart.series_label_position = Some(Position::Inside);
            }
            return chart.canvas();
        }
        let mut c = self.new_canvas();

        let axis_top = self.render_header(&mut c);
        // Titles follow position too: `x_axis.title` below the value axis,
        // the first y config's `title` beside the categories.
        let titles =
            self.reserve_axis_titles(&mut c, &self.y_axis_configs, &self.x_axis.title, false);

        // The value axis is the base's "x axis" (bottom) and the category
        // axis its "y axis" (left), so `x_axis_*` / `y_axis_*` options keep
        // their meaning of "the axis at the bottom / on the left".
        let x_axis_height = if self.x_axis.hidden {
            0.0
        } else {
            self.x_axis.height
        };
        let axis_height = c.height() - axis_top - x_axis_height;
        // minus the height of top text area
        if axis_top > 0.0 {
            c = c.child(Box {
                top: axis_top,
                ..Default::default()
            });
        }

        let mut y_axis_width = 0.0;
        if !self.y_axis_hidden {
            let mut data = self.x_axis.data.clone();
            data.reverse();
            let mut max_width = 0.0;
            for text in data.iter() {
                if let Ok(b) =
                    measure_text_width_family(&self.font_family, self.x_axis.font.size, text)
                    && b.width() > max_width
                {
                    max_width = b.width();
                }
            }
            y_axis_width = max_width + 5.0;
            c.axis(Axis {
                position: Position::Left,
                height: axis_height,
                width: y_axis_width,
                split_number: self.x_axis.data.len(),
                font_family: self.font_family.clone(),
                stroke_color: Some(self.x_axis.stroke_color),
                stroke_width: self.x_axis.stroke_width.unwrap_or(1.0),
                name_align: Align::Center,
                name_gap: self.x_axis.name_gap,
                font_color: Some(self.x_axis.font.color),
                font_size: self.x_axis.font.size,
                font_weight: self.x_axis.font.weight.clone(),
                data,
                ..Default::default()
            });
        }

        let category_count = self.x_axis.data.len().max(1);
        // Assign each bar series a slot: stacked bar series share one. Line
        // series (`SeriesCategory::Line`) are drawn over the category centers
        // and do not occupy bar slots. Positive and negative values stack
        // separately, away from the 0 line.
        let mut stack_slot_keys: Vec<String> = vec![];
        let mut series_slot_indices: Vec<Option<usize>> =
            Vec::with_capacity(self.series_list.len());
        let mut series_stack_indices: Vec<Option<usize>> =
            Vec::with_capacity(self.series_list.len());
        let mut slot_count = 0_usize;
        let mut has_line_series = false;
        for series in self.series_list.iter() {
            if series.category == Some(SeriesCategory::Line) {
                has_line_series = true;
                series_slot_indices.push(None);
                series_stack_indices.push(None);
                continue;
            }
            if let Some(ref stack) = series.stack {
                let key = format!("{}_{}", stack, series.y_axis_index);
                let pos = stack_slot_keys.iter().position(|k| k == &key);
                let stack_index = pos.unwrap_or(stack_slot_keys.len());
                if pos.is_none() {
                    stack_slot_keys.push(key);
                }
                series_slot_indices.push(Some(stack_index));
                series_stack_indices.push(Some(stack_index));
            } else {
                series_slot_indices.push(Some(slot_count));
                series_stack_indices.push(None);
                slot_count += 1;
            }
        }
        // Stacked slots are numbered first, plain bar series after them.
        let stack_count = stack_slot_keys.len();
        for (slot, stack) in series_slot_indices
            .iter_mut()
            .zip(series_stack_indices.iter())
        {
            if let Some(slot_idx) = slot
                && stack.is_none()
            {
                *slot_idx += stack_count;
            }
        }
        slot_count += stack_count;

        // The value axis has to cover the stacked totals on both sides of 0.
        let mut data_list = vec![];
        let mut stack_sums: Vec<Vec<(f32, f32)>> =
            vec![vec![(0.0_f32, 0.0_f32); category_count]; stack_count];
        for (index, series) in self.series_list.iter().enumerate() {
            match series_stack_indices[index] {
                Some(stack_index) => {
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
        for sums in stack_sums.iter() {
            for &(pos, neg) in sums.iter() {
                data_list.push(pos);
                if neg < 0.0 {
                    data_list.push(neg);
                }
            }
        }
        let x_axis_config = get_y_axis_config(&self.y_axis_configs, 0);
        let x_axis_values = get_axis_values(axis_value_params(&x_axis_config, data_list, false));

        let x_axis_width = c.width() - y_axis_width;
        self.render_axis_titles(
            &titles,
            &self.y_axis_configs,
            &self.x_axis.title,
            y_axis_width,
            axis_top,
            x_axis_width,
            axis_height,
        );
        if !self.x_axis.hidden {
            c.child(Box {
                left: y_axis_width,
                top: axis_height,
                ..Default::default()
            })
            .axis(Axis {
                position: Position::Bottom,
                height: x_axis_height,
                width: x_axis_width,
                split_number: y_axis_split_number(&x_axis_config, &x_axis_values.data),
                font_family: self.font_family.clone(),
                stroke_color: Some(x_axis_config.stroke_color),
                stroke_width: x_axis_config.stroke_width.unwrap_or(1.0),
                name_align: Align::Left,
                name_gap: x_axis_config.name_gap,
                font_color: Some(x_axis_config.font.color),
                font_size: x_axis_config.font.size,
                font_weight: x_axis_config.font.weight.clone(),
                data: x_axis_values.data.clone(),
                formatter: x_axis_config.formatter.clone(),
                ..Default::default()
            });
        }

        c.child(Box {
            left: y_axis_width,
            ..Default::default()
        })
        .grid(Grid {
            right: x_axis_width,
            bottom: axis_height,
            color: Some(self.grid.stroke_color),
            stroke_width: self.grid.stroke_width,
            stroke_dash_array: self.grid.stroke_dash_array.clone(),
            verticals: y_axis_split_number(&x_axis_config, &x_axis_values.data),
            hidden_verticals: vec![0],
            ..Default::default()
        });

        let mut line_anim = LineAnimState::default();
        let show_css_tip = self.tooltip.show && !self.tooltip.title_only;

        // horizontal bar and optional overlaid line series
        if slot_count > 0 || has_line_series {
            let mut c1 = c.child(Box {
                left: y_axis_width,
                bottom: x_axis_height,
                ..Default::default()
            });
            // None where the canvas has no room for a plot.
            let max_width = c1.width().max(0.0);
            // Row count is the number of categories (the y-axis ticks use
            // `x_axis_data.len()`), not the first series' length: a short/empty
            // first series must not divide by zero or misplace every bar.
            let unit_height = c1.height().max(0.0) / category_count as f32;

            // Bars grow from the 0 line so negative values extend to the left
            // of it; with a positive `min` there is no 0 and the axis
            // start is used, as before.
            let zero_x =
                (max_width - x_axis_values.get_offset_height(0.0, max_width)).clamp(0.0, max_width);
            let zero_x = if zero_x.is_finite() { zero_x } else { 0.0 };
            let value_x = |value: f32| -> f32 {
                if value == 0.0 {
                    zero_x
                } else {
                    max_width - x_axis_values.get_offset_height(value, max_width)
                }
            };

            let mut series_labels_list: Vec<Vec<HBarLabel>> = vec![];

            if slot_count > 0 && self.bar_style == BarStyle::Dumbbell {
                series_labels_list.extend(self.render_dumbbell_bars(
                    &mut c1,
                    category_count,
                    unit_height,
                    &value_x,
                ));
            } else if slot_count > 0 {
                let bar_chart_margin = 5.0_f32;
                let bar_chart_gap = 3.0_f32;
                let bar_chart_min_height = 1.0_f32;

                let bar_chart_margin_height = bar_chart_margin * 2.0;
                let bar_chart_gap_height = bar_chart_gap * (slot_count - 1) as f32;
                // A narrow band (many categories in a small canvas) has less room
                // than the fixed margins and gaps need, which would give a negative
                // bar height. Shrink the margins and gaps together, just enough to
                // keep each bar `bar_chart_min_height` tall, so the group stays
                // inside its band. With room to spare `scale` is 1 and the layout
                // is unchanged.
                let bar_chart_spacing = bar_chart_margin_height + bar_chart_gap_height;
                let scale = ((unit_height - bar_chart_min_height * slot_count as f32)
                    / bar_chart_spacing)
                    .clamp(0.0, 1.0);
                let bar_chart_margin = bar_chart_margin * scale;
                let bar_chart_gap = bar_chart_gap * scale;
                let bar_height = (unit_height - bar_chart_spacing * scale) / slot_count as f32;
                let half_bar_height = bar_height / 2.0;

                // Running (positive, negative) sums per stack and row.
                let mut stack_acc: Vec<Vec<(f32, f32)>> =
                    vec![vec![(0.0_f32, 0.0_f32); category_count]; stack_count];

                for (index, series) in self.series_list.iter().enumerate() {
                    let Some(slot_index) = series_slot_indices[index] else {
                        continue;
                    };
                    let stack_index = series_stack_indices[index];

                    let mut series_labels = vec![];
                    for (i, value) in series.iter_values().enumerate() {
                        if value == NIL_VALUE {
                            continue;
                        }
                        // Rows are categories (bottom-up), shared by every series;
                        // a shorter series must not shift its bars onto other rows.
                        let actual_i = i.saturating_add(series.start_index);
                        if actual_i >= category_count {
                            continue;
                        }
                        let mut top =
                            unit_height * (category_count - actual_i - 1) as f32 + bar_chart_margin;
                        top += (bar_height + bar_chart_gap) * slot_index as f32;

                        let base = match stack_index {
                            Some(si) => {
                                let (pos, neg) = stack_acc[si][actual_i];
                                if value >= 0.0 { pos } else { neg }
                            }
                            None => 0.0,
                        };
                        let x_base = value_x(base);
                        let x = value_x(base + value);
                        if let Some(si) = stack_index {
                            let acc = &mut stack_acc[si][actual_i];
                            if value >= 0.0 {
                                acc.0 += value;
                            } else {
                                acc.1 += value;
                            }
                        }

                        let fill_color = self.resolve_bar_point_color(series, index, i);
                        let label = self.format_series_label(series, actual_i, value);
                        let tip = if self.tooltip.show {
                            Some(format!("{}: {}", series.name, label))
                        } else {
                            None
                        };
                        let mut classes: Vec<&str> = vec![];
                        if self.animation.is_some() {
                            classes.push("bar-anim");
                        }
                        if tip.is_some() && show_css_tip {
                            classes.push("ct-trigger");
                        }
                        let class = if classes.is_empty() {
                            None
                        } else {
                            Some(classes.join(" "))
                        };
                        // Negative bars grow leftwards from the 0 line.
                        let style = self.animation.as_ref().map(|a| {
                            let origin = if value < 0.0 { "right" } else { "left" };
                            format!(
                                "transform-origin:{origin} center;animation-delay:{}ms",
                                a.stagger_delay_ms(actual_i)
                            )
                        });
                        let head_r = (bar_height / 2.0).clamp(3.0, 6.0);
                        if self.bar_style == BarStyle::Lollipop {
                            let cy = top + half_bar_height;
                            c1.line(Line {
                                color: Some(fill_color),
                                left: x_base,
                                top: cy,
                                right: x,
                                bottom: cy,
                                stroke_width: 2.0_f32.min(bar_height),
                                stroke_dash_array: None,
                                class: self.animation.as_ref().map(|_| "bar-fade".to_string()),
                                style: self.animation.as_ref().map(|a| a.delay_style(actual_i)),
                                ..Default::default()
                            });
                            self.render_bar_dot(
                                &mut c1,
                                x,
                                cy,
                                head_r,
                                fill_color,
                                tip,
                                self.point_dataset(series, actual_i, value),
                                self.animation.as_ref().map(|a| a.delay_style(actual_i)),
                            );
                        } else {
                            c1.rect(Rect {
                                fill: Some(fill_color.into()),
                                left: x.min(x_base),
                                top,
                                width: (x - x_base).abs(),
                                height: bar_height,
                                title: tip.clone(),
                                class,
                                style,
                                dataset: self.point_dataset(series, actual_i, value),
                                ..Default::default()
                            });
                            if show_css_tip && let Some(text) = tip {
                                c1.text_unmeasured(Text {
                                    text,
                                    class: Some("ct-tip".to_string()),
                                    font_weight: self.tooltip.font.weight.clone(),
                                    font_family: Some(self.font_family.clone()),
                                    font_color: Some(
                                        self.tooltip_font_color(self.series.label.font.color),
                                    ),
                                    font_size: Some(
                                        self.tooltip_font_size(self.series.label.font.size),
                                    ),
                                    x: Some(x),
                                    y: Some(top + half_bar_height),
                                    dy: Some(-4.0),
                                    text_anchor: Some("end".to_string()),
                                    ..Default::default()
                                });
                            }
                        }
                        // A label goes past the end of its bar, or in the
                        // middle of it.
                        if self.bar_style == BarStyle::Lollipop {
                            let extends_left = x < x_base || (x == x_base && x_axis_values.inverse);
                            series_labels.push(HBarLabel {
                                point: (x, top + half_bar_height).into(),
                                text: label,
                                side: if extends_left {
                                    HBarLabelSide::LeftOfDot
                                } else {
                                    HBarLabelSide::RightOfDot
                                },
                                dot_r: head_r,
                            });
                        } else {
                            let label_x = if self.series_label_position == Some(Position::Inside) {
                                (x_base + x) / 2.0
                            } else {
                                x
                            };
                            series_labels.push(HBarLabel {
                                point: (label_x, top + half_bar_height).into(),
                                text: label,
                                side: HBarLabelSide::Default,
                                dot_r: 0.0,
                            });
                        }
                    }
                    if series.label_show {
                        series_labels_list.push(series_labels);
                    }
                }
            }

            if has_line_series {
                let mut line_series_idx = 0usize;
                for (index, series) in self.series_list.iter().enumerate() {
                    if series.category != Some(SeriesCategory::Line) {
                        continue;
                    }
                    let line_idx = line_series_idx;
                    line_series_idx += 1;
                    let color = get_color(&self.series.colors, series.index.unwrap_or(index));
                    let symbol = series.symbol.clone().or_else(|| self.series.symbol.clone());
                    let series_smooth = series.smooth.unwrap_or(self.series.smooth);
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
                        let x = value_x(value);
                        let y = unit_height * (category_count - actual_i - 1) as f32
                            + unit_height / 2.0;
                        let pt: Point = (x, y).into();
                        points.push(pt);

                        let label = self.format_series_label(series, actual_i, value);
                        if series.label_show {
                            series_labels.push(HBarLabel {
                                point: pt,
                                text: label.clone(),
                                side: HBarLabelSide::Default,
                                dot_r: 0.0,
                            });
                        }
                        if self.tooltip.show {
                            tooltip_points.push(LineTip {
                                pt,
                                text: format!("{}: {}", series.name, label),
                                dataset: self.point_dataset(series, actual_i, value),
                            });
                        }
                    }
                    if !points.is_empty() {
                        points_list.push(points);
                    }

                    for seg in points_list {
                        let (line_class, line_style) = if let Some(ref anim) = self.animation {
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
                                stroke_width: self.series.stroke_width,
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
                                stroke_width: self.series.stroke_width,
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
                                font_weight: self.tooltip.font.weight.clone(),
                                font_family: Some(self.font_family.clone()),
                                font_color: Some(
                                    self.tooltip_font_color(self.series.label.font.color),
                                ),
                                font_size: Some(
                                    self.tooltip_font_size(self.series.label.font.size),
                                ),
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

            let series_label_position = self
                .series_label_position
                .clone()
                .map(|pos| {
                    if self.bar_style != BarStyle::Bar && pos == Position::Inside {
                        Position::Right
                    } else {
                        pos
                    }
                })
                .unwrap_or(Position::Right);
            let mut placed = LabelBoxes::new(self.series.label.hide_overlap);
            let svg_min_x = -c1.margin.left + 2.0;
            let min_dot_x = if self.y_axis_hidden { svg_min_x } else { 2.0 };
            let svg_max_right = c1.width() + c1.margin.right - 2.0;
            let font_size = self.series.label.font.size;
            for series_labels in series_labels_list.iter() {
                for series_label in series_labels.iter() {
                    let mut dy = None;
                    let mut dx = Some(3.0);
                    let mut x = Some(series_label.point.x);
                    let mut label_y = series_label.point.y;
                    let mut label_width = 0.0;
                    if let Ok(value) =
                        measure_text_width_family(&self.font_family, font_size, &series_label.text)
                    {
                        dy = Some(value.height() / 2.0 - 2.0);
                        label_width = value.width();
                        if series_label_position == Position::Inside {
                            // Centered on the middle of its bar.
                            dx = None;
                            let left = series_label.point.x - label_width / 2.0;
                            if left <= 0.0 {
                                x = Some(1.0);
                            } else {
                                x = Some(left);
                            }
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
                                    let ideal_left = series_label.point.x
                                        - series_label.dot_r
                                        - 3.0
                                        - label_width;
                                    if ideal_left >= min_dot_x {
                                        x = Some(ideal_left - 3.0);
                                        dx = Some(3.0);
                                    } else {
                                        let max_left = (svg_max_right - label_width).max(min_dot_x);
                                        let clamped = (series_label.point.x - label_width / 2.0)
                                            .clamp(min_dot_x, max_left);
                                        label_y = place_above_or_below(
                                            series_label.point.y,
                                            series_label.dot_r,
                                        );
                                        x = Some(clamped);
                                        dx = None;
                                    }
                                }
                                HBarLabelSide::RightOfDot => {
                                    let ideal_left =
                                        series_label.point.x + series_label.dot_r + 3.0;
                                    if ideal_left + label_width <= svg_max_right {
                                        x = Some(series_label.point.x + series_label.dot_r);
                                        dx = Some(3.0);
                                    } else {
                                        let max_left = (svg_max_right - label_width).max(min_dot_x);
                                        let clamped = (series_label.point.x - label_width / 2.0)
                                            .clamp(min_dot_x, max_left);
                                        label_y = place_above_or_below(
                                            series_label.point.y,
                                            series_label.dot_r,
                                        );
                                        x = Some(clamped);
                                        dx = None;
                                    }
                                }
                                HBarLabelSide::Default => {
                                    let ideal_left = if x_axis_values.inverse {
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
                    // The label is vertically centred on its bar.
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
                        font_family: Some(self.font_family.clone()),
                        font_color: Some(self.series.label.font.color),
                        font_size: Some(font_size),
                        font_weight: self.series.label.font.weight.clone(),
                        x,
                        y: Some(label_y),
                        ..Default::default()
                    });
                }
            }
        }

        // Mark lines and areas run vertically at their value.
        if slot_count > 0 || has_line_series {
            let mut c1 = c.child(Box {
                left: y_axis_width,
                bottom: x_axis_height,
                ..Default::default()
            });
            let max_width = c1.width().max(0.0);
            let max_height = c1.height().max(0.0);
            for (index, series) in self.series_list.iter().enumerate() {
                if series.mark_lines.is_empty() && series.mark_areas.is_empty() {
                    continue;
                }
                let color = get_color(&self.series.colors, series.index.unwrap_or(index));
                let values: Vec<f32> = series.iter_values().filter(|v| *v != NIL_VALUE).collect();
                let stat = mark_statistics(&values);
                let value_x =
                    |value: f32| max_width - x_axis_values.get_offset_height(value, max_width);
                for mark_area in series.mark_areas.iter() {
                    let (Some(from), Some(to)) = (stat(&mark_area.from), stat(&mark_area.to))
                    else {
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
                        font_family: Some(self.font_family.clone()),
                        font_size: Some(self.series.label.font.size),
                        font_color: Some(self.series.label.font.color),
                        x: Some(x),
                        y: Some(self.series.label.font.size),
                        dx: Some(4.0),
                        ..Default::default()
                    });
                }
            }
        }

        let line_anim_css = line_anim.finish(self.animation.as_ref());
        let mut css = String::new();
        if let Some(ref anim) = self.animation {
            if slot_count > 0 {
                if self.bar_style == BarStyle::Bar {
                    css.push_str(&format!(
                        "@keyframes hbar-grow{{from{{transform:scaleX(0)}}to{{transform:scaleX(1)}}}} \
                         .bar-anim{{transform-box:fill-box;animation:hbar-grow {}ms {} both}}",
                        anim.duration,
                        anim.safe_easing()
                    ));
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
                css.push_str(&line_anim_css);
            }
            if !css.is_empty() {
                css.push(' ');
                css.push_str(REDUCED_MOTION_STYLE);
            }
        }
        if show_css_tip {
            if !css.is_empty() {
                css.push(' ');
            }
            css.push_str(TOOLTIP_STYLE);
        }
        if css.is_empty() {
            Ok(c)
        } else {
            Ok(c.with_style(&css))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::HorizontalBarChart;
    use crate::{Align, NIL_VALUE, Position};
    #[test]
    fn horizontal_bar_chart_basic() {
        let mut horizontal_bar_chart = HorizontalBarChart::new(
            vec![
                (
                    "2011",
                    vec![18203.0, 23489.0, 29034.0, 104970.0, 131744.0, 630230.0],
                )
                    .into(),
                (
                    "2012",
                    vec![19325.0, 23438.0, 31000.0, 121594.0, 134141.0, 681807.0],
                )
                    .into(),
            ],
            vec![
                "Brazil".to_string(),
                "Indonesia".to_string(),
                "USA".to_string(),
                "India".to_string(),
                "China".to_string(),
                "World".to_string(),
            ],
        );
        horizontal_bar_chart.title.text = "World Population".to_string();
        horizontal_bar_chart.series.label.formatter = "{t}".to_string();
        horizontal_bar_chart.margin.right = 15.0;
        horizontal_bar_chart.series_list[0].label_show = true;
        horizontal_bar_chart.title.align = Align::Left;
        assert_snapshot!(
            "horizontal_bar_chart/basic.svg",
            horizontal_bar_chart.svg().unwrap()
        );
    }

    #[test]
    fn horizontal_bar_chart_inside() {
        let mut horizontal_bar_chart = HorizontalBarChart::new(
            vec![
                (
                    "2011",
                    vec![18203.0, 23489.0, 29034.0, 104970.0, 131744.0, 630230.0],
                )
                    .into(),
                (
                    "2012",
                    vec![19325.0, 23438.0, 31000.0, 121594.0, 134141.0, 681807.0],
                )
                    .into(),
            ],
            vec![
                "Brazil".to_string(),
                "Indonesia".to_string(),
                "USA".to_string(),
                "India".to_string(),
                "China".to_string(),
                "World".to_string(),
            ],
        );
        horizontal_bar_chart.title.text = "World Population".to_string();
        horizontal_bar_chart.series.label.formatter = "{t}".to_string();
        horizontal_bar_chart.margin.right = 15.0;
        horizontal_bar_chart.series_list[0].label_show = true;
        horizontal_bar_chart.title.align = Align::Left;
        horizontal_bar_chart.series_label_position = Some(Position::Inside);
        assert_snapshot!(
            "horizontal_bar_chart/basic_label_inside.svg",
            horizontal_bar_chart.svg().unwrap()
        );
    }

    #[test]
    fn horizontal_bar_chart_nil_value() {
        let mut horizontal_bar_chart = HorizontalBarChart::new(
            vec![
                (
                    "2011",
                    vec![18203.0, 23489.0, NIL_VALUE, 104970.0, 131744.0, 630230.0],
                )
                    .into(),
                (
                    "2012",
                    vec![19325.0, 23438.0, 31000.0, 121594.0, NIL_VALUE, 681807.0],
                )
                    .into(),
            ],
            vec![
                "Brazil".to_string(),
                "Indonesia".to_string(),
                "USA".to_string(),
                "India".to_string(),
                "China".to_string(),
                "World".to_string(),
            ],
        );
        horizontal_bar_chart.title.text = "World Population".to_string();
        horizontal_bar_chart.margin.right = 15.0;
        horizontal_bar_chart.series_list[0].label_show = true;
        horizontal_bar_chart.title.align = Align::Left;
        assert_snapshot!(
            "horizontal_bar_chart/nil_value.svg",
            horizontal_bar_chart.svg().unwrap()
        );
    }

    #[test]
    fn horizontal_bar_chart_tooltip() {
        let chart = HorizontalBarChart::from_json(
            r#"{"tooltip_show": true, "series_list": [{"name": "A", "data": [1]}], "x_axis_data": ["x"]}"#,
        )
        .unwrap();
        let svg = chart.svg().unwrap();
        assert!(svg.contains("<title>A: 1</title>"), "missing hbar title");
        assert!(svg.contains(r#"class="ct-tip""#), "missing hover label");
        assert!(
            svg.contains(".ct-trigger:hover+.ct-tip"),
            "missing hover css"
        );
        let off = HorizontalBarChart::from_json(
            r#"{"series_list": [{"name": "A", "data": [1]}], "x_axis_data": ["x"]}"#,
        )
        .unwrap();
        let off_svg = off.svg().unwrap();
        assert!(!off_svg.contains("<title>"));
        assert!(!off_svg.contains("ct-tip"));
    }

    // An empty first series must not divide by zero (row count comes from the
    // categories now), so later series still render finite bars.
    #[test]
    fn empty_first_series_no_inf() {
        let chart = HorizontalBarChart::from_json(
            r#"{"series_list":[{"name":"A","data":[]},{"name":"B","data":[10,20,30]}],"x_axis_data":["x","y","z"]}"#,
        )
        .unwrap();
        let svg = chart.svg().unwrap();
        assert!(!svg.contains("inf"), "empty first series must not emit inf");
        assert!(!svg.contains("NaN"), "empty first series must not emit NaN");
    }
}
