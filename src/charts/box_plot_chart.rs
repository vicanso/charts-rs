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

use super::base::{ChartBase, axis_value_params, get_y_axis_config};
use super::canvas;
use super::color::*;
use super::common::*;
use super::component::*;
use super::kde;
use super::params::*;
use super::theme::{DEFAULT_Y_AXIS_WIDTH, get_default_theme_name, get_theme};
use super::util::*;
use crate::charts::measure_text_width_family;

/// Number of evaluation steps along a violin density profile.
const VIOLIN_STEPS: usize = 64;

/// One data series for a box plot.
///
/// Each entry in `data` encodes one box as `[min, q1, median, q3, max]`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoxPlotSeries {
    /// Name of the series, shown in the legend.
    pub name: String,
    /// `[min, q1, median, q3, max]` per x-axis category.
    pub data: Vec<[f32; 5]>,
    /// Explicit palette index; `None` follows the series position.
    pub index: Option<usize>,
}

/// One sample series for a violin plot.
///
/// Each entry in `data` holds the raw sample observations for one x-axis category.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ViolinSeries {
    /// Name of the series, shown in the legend.
    pub name: String,
    /// Raw sample values per x-axis category.
    pub data: Vec<Vec<f32>>,
    /// Explicit palette index; `None` follows the series position.
    pub index: Option<usize>,
}

impl ViolinSeries {
    /// Creates a violin series from per-category sample vectors.
    pub fn new(name: impl Into<String>, data: Vec<Vec<f32>>) -> Self {
        Self {
            name: name.into(),
            data,
            index: None,
        }
    }
}

/// A box plot chart drawing `[min, q1, median, q3, max]` boxes or mirrored
/// kernel-density violin contours per category.
#[derive(Clone, Debug, PartialEq)]
pub struct BoxPlotChart {
    /// The shared chart options (size, series, title/legend, axes); exposed
    /// directly on the chart through `Deref`, e.g. `chart.title.text`.
    pub base: ChartBase,
    // x axis

    // y axis
    /// Y axis configurations; one per axis, up to two.
    pub y_axis_configs: Vec<YAxisConfig>,

    // grid

    // box plot specific
    /// The box plot series (`[min, q1, median, q3, max]` per category).
    pub box_series: Vec<BoxPlotSeries>,
    /// Raw sample observation series rendered as mirrored KDE violin contours.
    pub violin_series: Vec<ViolinSeries>,
    /// Rendering mode for `box_series` (`Box` default, or `Violin`).
    pub box_style: BoxPlotStyle,
    /// Draws the inner whisker spine, IQR bar, and median dot inside each
    /// violin contour (default: `true`).
    pub inner_box_show: bool,
    /// Optional fixed 1D KDE bandwidth in axis units (log-axis exponent units
    /// when scaled logarithmically); `None` uses Silverman's rule of thumb.
    pub bandwidth: Option<f32>,
}

impl Default for BoxPlotChart {
    fn default() -> Self {
        Self {
            base: ChartBase::default(),
            y_axis_configs: Vec::new(),
            box_series: Vec::new(),
            violin_series: Vec::new(),
            box_style: BoxPlotStyle::default(),
            inner_box_show: true,
            bandwidth: None,
        }
    }
}

impl std::ops::Deref for BoxPlotChart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}
impl std::ops::DerefMut for BoxPlotChart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

enum PreparedCell {
    Box([f32; 5]),
    Violin {
        summary: [f32; 5],
        scaled_sorted: Vec<f64>,
    },
}

struct PreparedSeries {
    name: String,
    color_index: usize,
    cells: Vec<Option<PreparedCell>>,
}

struct CellDraw<'a> {
    name: &'a str,
    ci: usize,
    cx: f32,
    width: f32,
    color: Color,
    stroke_w: f32,
    y_axis_values: &'a AxisValues,
    axis_height: f32,
}

fn to_scale_val(scale: &AxisScale, v: f32) -> Option<f64> {
    if !v.is_finite() || v == NIL_VALUE {
        return None;
    }
    match scale {
        AxisScale::Linear => Some(f64::from(v)),
        AxisScale::Log(base) => (v > 0.0).then(|| f64::from(v).log(f64::from(*base))),
    }
}

fn from_scale_val(scale: &AxisScale, s: f64) -> f32 {
    match scale {
        AxisScale::Linear => s as f32,
        AxisScale::Log(base) => f64::from(*base).powf(s) as f32,
    }
}

fn box_cell_dataset(
    name: &str,
    category: Option<&String>,
    [v_min, v_q1, v_med, v_q3, v_max]: [f32; 5],
) -> Vec<(String, String)> {
    vec![
        ("series".to_string(), name.to_string()),
        (
            "category".to_string(),
            category.cloned().unwrap_or_default(),
        ),
        ("min".to_string(), format_float(v_min)),
        ("q1".to_string(), format_float(v_q1)),
        ("median".to_string(), format_float(v_med)),
        ("q3".to_string(), format_float(v_q3)),
        ("max".to_string(), format_float(v_max)),
    ]
}

impl BoxPlotChart {
    fn fill_default(&mut self) {
        // Sync series_list from box_series and violin_series so legend and color-cycling work.
        if self.series_list.is_empty() {
            let mut series_list = vec![];
            for (i, bs) in self.box_series.iter().enumerate() {
                let mut s = Series::new(bs.name.clone(), vec![]);
                s.index = Some(bs.index.unwrap_or(i));
                series_list.push(s);
            }
            for (vi, vs) in self.violin_series.iter().enumerate() {
                let mut s = Series::new(vs.name.clone(), vec![]);
                s.index = Some(vs.index.unwrap_or(self.box_series.len() + vi));
                series_list.push(s);
            }
            self.series_list = series_list;
        }
        let x_stroke = self.x_axis.stroke_color;
        if let Some(y0) = self.y_axis_configs.first_mut()
            && y0.stroke_color.is_zero()
        {
            y0.stroke_color = x_stroke;
        }
    }

    /// Creates a box plot chart with the given theme.
    pub fn new_with_theme(
        box_series: Vec<BoxPlotSeries>,
        x_axis_data: Vec<String>,
        theme: &str,
    ) -> BoxPlotChart {
        let mut c = BoxPlotChart {
            box_series,
            ..Default::default()
        };
        c.x_axis.data = x_axis_data;
        c.base.fill_theme(get_theme(theme), &mut c.y_axis_configs);
        c.fill_default();
        c
    }

    /// Creates a box plot chart with the default theme.
    pub fn new(box_series: Vec<BoxPlotSeries>, x_axis_data: Vec<String>) -> BoxPlotChart {
        BoxPlotChart::new_with_theme(box_series, x_axis_data, &get_default_theme_name())
    }

    /// Creates a violin plot chart from raw sample series with the given theme.
    pub fn new_violin_with_theme(
        violin_series: Vec<ViolinSeries>,
        x_axis_data: Vec<String>,
        theme: &str,
    ) -> BoxPlotChart {
        let mut c = BoxPlotChart {
            violin_series,
            box_style: BoxPlotStyle::Violin,
            ..Default::default()
        };
        c.x_axis.data = x_axis_data;
        c.base.fill_theme(get_theme(theme), &mut c.y_axis_configs);
        c.fill_default();
        c
    }

    /// Creates a violin plot chart from raw sample series with the default theme.
    pub fn new_violin(violin_series: Vec<ViolinSeries>, x_axis_data: Vec<String>) -> BoxPlotChart {
        BoxPlotChart::new_violin_with_theme(violin_series, x_axis_data, &get_default_theme_name())
    }

    /// Creates a box plot chart from JSON options.
    pub fn from_json(json: &str) -> canvas::Result<BoxPlotChart> {
        let mut c = BoxPlotChart::default();
        let value =
            c.base
                .fill_option(json, &mut c.y_axis_configs, super::schema::BOX_PLOT_FIELDS)?;
        // Parse box_series array
        if let Some(arr) = value.get("box_series").and_then(|v| v.as_array()) {
            for (i, item) in arr.iter().enumerate() {
                let name = get_string_from_value(item, "name").unwrap_or_default();
                let index = get_f32_from_value(item, "index").map(|v| v as usize);
                let mut data: Vec<[f32; 5]> = vec![];
                if let Some(rows) = item.get("data").and_then(|v| v.as_array()) {
                    for row in rows {
                        if let Some(vals) = row.as_array()
                            && vals.len() >= 5
                        {
                            let f = |idx: usize| vals[idx].as_f64().unwrap_or(0.0) as f32;
                            data.push([f(0), f(1), f(2), f(3), f(4)]);
                        }
                    }
                }
                c.box_series.push(BoxPlotSeries {
                    name,
                    data,
                    index: index.or(Some(i)),
                });
            }
        }
        if let Some(arr) = value.get("violin_series").and_then(|v| v.as_array()) {
            for (i, item) in arr.iter().enumerate() {
                let name = get_string_from_value(item, "name").unwrap_or_default();
                let index = get_f32_from_value(item, "index").map(|v| v as usize);
                let mut data: Vec<Vec<f32>> = vec![];
                if let Some(rows) = item.get("data").and_then(|v| v.as_array()) {
                    for row in rows {
                        if let Some(vals) = row.as_array() {
                            let sample: Vec<f32> = vals
                                .iter()
                                .filter_map(|v| v.as_f64().map(|x| x as f32))
                                .filter(|x| x.is_finite())
                                .collect();
                            data.push(sample);
                        }
                    }
                }
                c.violin_series.push(ViolinSeries {
                    name,
                    data,
                    index: index.or(Some(c.box_series.len() + i)),
                });
            }
        }
        if let Some(style) = get_string_from_value(&value, "box_style") {
            if style.eq_ignore_ascii_case("violin") {
                c.box_style = BoxPlotStyle::Violin;
            } else if style.eq_ignore_ascii_case("box") {
                c.box_style = BoxPlotStyle::Box;
            }
        }
        if let Some(show) = get_bool_from_value(&value, "inner_box_show") {
            c.inner_box_show = show;
        }
        if let Some(bw) = get_f32_from_value(&value, "bandwidth")
            && bw.is_finite()
            && bw > 0.0
        {
            c.bandwidth = Some(bw);
        }
        c.fill_default();
        Ok(c)
    }

    fn draw_box_cell(&self, data_c: &mut canvas::Canvas, cell: CellDraw<'_>, summary: [f32; 5]) {
        let [v_min, v_q1, v_med, v_q3, v_max] = summary;
        let fill_color = cell.color.with_alpha(80);
        let cap_half = cell.width * 0.3;

        let y_min = cell
            .y_axis_values
            .get_offset_height(v_min, cell.axis_height);
        let y_q1 = cell.y_axis_values.get_offset_height(v_q1, cell.axis_height);
        let y_med = cell
            .y_axis_values
            .get_offset_height(v_med, cell.axis_height);
        let y_q3 = cell.y_axis_values.get_offset_height(v_q3, cell.axis_height);
        let y_max = cell
            .y_axis_values
            .get_offset_height(v_max, cell.axis_height);

        let box_left = cell.cx - cell.width / 2.0;
        let box_top = y_q3; // Q3 is higher value → lower y pixel
        let box_height = (y_q1 - y_q3).abs();

        let tooltip_text = self.summary_tooltip(cell.name, summary);
        data_c.rect(Rect {
            fill: Some(Fill::Solid(fill_color)),
            color: Some(cell.color),
            left: box_left,
            top: box_top,
            width: cell.width,
            height: box_height,
            title: tooltip_text.clone(),
            class: tooltip_text.as_ref().map(|_| "ct-trigger".to_string()),
            dataset: box_cell_dataset(cell.name, self.x_axis.data.get(cell.ci), summary),
            ..Default::default()
        });
        if let Some(text) = tooltip_text {
            data_c.text(Text {
                text,
                class: Some("ct-tip".to_string()),
                font_weight: self.tooltip.font.weight.clone(),
                font_family: Some(self.font_family.clone()),
                font_color: Some(self.tooltip_font_color(self.series.label.font.color)),
                font_size: Some(self.tooltip_font_size(self.series.label.font.size)),
                x: Some(cell.cx),
                y: Some(y_max),
                dy: Some(-6.0),
                text_anchor: Some("middle".to_string()),
                ..Default::default()
            });
        }

        // Median line
        data_c.line(Line {
            color: Some(cell.color),
            stroke_width: cell.stroke_w + 1.0,
            left: box_left,
            right: box_left + cell.width,
            top: y_med,
            bottom: y_med,
            ..Default::default()
        });

        // Upper whisker Q3 → max
        data_c.line(Line {
            color: Some(cell.color),
            stroke_width: cell.stroke_w,
            left: cell.cx,
            right: cell.cx,
            top: y_max,
            bottom: y_q3,
            ..Default::default()
        });

        // Lower whisker min → Q1
        data_c.line(Line {
            color: Some(cell.color),
            stroke_width: cell.stroke_w,
            left: cell.cx,
            right: cell.cx,
            top: y_q1,
            bottom: y_min,
            ..Default::default()
        });

        // Upper cap at max
        data_c.line(Line {
            color: Some(cell.color),
            stroke_width: cell.stroke_w,
            left: cell.cx - cap_half,
            right: cell.cx + cap_half,
            top: y_max,
            bottom: y_max,
            ..Default::default()
        });

        // Lower cap at min
        data_c.line(Line {
            color: Some(cell.color),
            stroke_width: cell.stroke_w,
            left: cell.cx - cap_half,
            right: cell.cx + cap_half,
            top: y_min,
            bottom: y_min,
            ..Default::default()
        });
    }

    fn summary_tooltip(
        &self,
        name: &str,
        [v_min, v_q1, v_med, v_q3, v_max]: [f32; 5],
    ) -> Option<String> {
        self.tooltip.show.then(|| {
            format!(
                "{}: {} / {} / {} / {} / {}",
                name,
                format_float(v_min),
                format_float(v_q1),
                format_float(v_med),
                format_float(v_q3),
                format_float(v_max)
            )
        })
    }

    fn draw_violin_cell(
        &self,
        data_c: &mut canvas::Canvas,
        cell: CellDraw<'_>,
        summary: [f32; 5],
        scaled_sorted: &[f64],
    ) -> canvas::Result<()> {
        let [v_min, v_q1, v_med, v_q3, v_max] = summary;
        let fill_color = cell.color.with_alpha(self.fill_alpha(88));
        let max_half_w = cell.width * 0.5;

        let y_min = cell
            .y_axis_values
            .get_offset_height(v_min, cell.axis_height);
        let y_q1 = cell.y_axis_values.get_offset_height(v_q1, cell.axis_height);
        let y_med = cell
            .y_axis_values
            .get_offset_height(v_med, cell.axis_height);
        let y_q3 = cell.y_axis_values.get_offset_height(v_q3, cell.axis_height);
        let y_max = cell
            .y_axis_values
            .get_offset_height(v_max, cell.axis_height);

        let tooltip_text = self.summary_tooltip(cell.name, summary);
        let dataset = box_cell_dataset(cell.name, self.x_axis.data.get(cell.ci), summary);

        let s_min = scaled_sorted[0];
        let s_max = *scaled_sorted.last().unwrap();
        if (s_max - s_min).abs() < 1e-9 {
            data_c.line(Line {
                color: Some(cell.color),
                stroke_width: cell.stroke_w + 1.0,
                left: cell.cx - max_half_w * 0.6,
                right: cell.cx + max_half_w * 0.6,
                top: y_med,
                bottom: y_med,
                ..Default::default()
            });
            if let Some(ref tip) = tooltip_text {
                data_c.rect(Rect {
                    fill: Some(Color::transparent().into()),
                    left: cell.cx - max_half_w * 0.6,
                    top: y_med - 6.0,
                    width: (max_half_w * 1.2).max(1.0),
                    height: 12.0,
                    class: Some("ct-trigger".to_string()),
                    style: Some("pointer-events:all".to_string()),
                    title: Some(tip.clone()),
                    dataset,
                    ..Default::default()
                });
            }
        } else {
            let span = s_max - s_min;
            let q1 = kde::quantile_sorted(scaled_sorted, 0.25);
            let q3 = kde::quantile_sorted(scaled_sorted, 0.75);
            let iqr = q3 - q1;
            let robust_iqr = if iqr > 1e-9 {
                iqr
            } else if scaled_sorted.len() >= 4 {
                span * 0.04
            } else {
                span
            };
            let stretched = robust_iqr > 1e-9 && span > robust_iqr * 5.0;
            let steps = if stretched {
                ((span / robust_iqr * 12.0).ceil() as usize).clamp(VIOLIN_STEPS, 256)
            } else {
                VIOLIN_STEPS
            };
            let bw_override = self.bandwidth.map(f64::from);
            let densities = kde::density_1d(scaled_sorted, (s_min, s_max), steps, bw_override)?;
            let h_eff = bw_override
                .filter(|b| b.is_finite() && *b > 0.0)
                .unwrap_or_else(|| kde::bandwidth_1d(scaled_sorted, span, steps))
                .max(span / steps as f64);
            let lo_fence = q1 - 1.5 * robust_iqr;
            let hi_fence = q3 + 1.5 * robust_iqr;
            let upper_outlier_tip = stretched && s_max > q3 + 3.0 * robust_iqr;
            let lower_outlier_tip = stretched && s_min < q1 - 3.0 * robust_iqr;
            let upper_tip_w = (2.5 * h_eff)
                .min((s_max - hi_fence).max(0.0))
                .max(span / steps as f64);
            let lower_tip_w = (2.5 * h_eff)
                .min((lo_fence - s_min).max(0.0))
                .max(span / steps as f64);

            let peak = densities.iter().copied().fold(0.0_f64, f64::max).max(1e-12);
            let mut points = Vec::with_capacity(2 * (steps + 1));
            let mut y_coords = Vec::with_capacity(steps + 1);
            let mut half_widths = Vec::with_capacity(steps + 1);
            for (j, &density) in densities.iter().enumerate() {
                let s = s_min + span * (j as f64 / steps as f64);
                let val = from_scale_val(&cell.y_axis_values.scale, s);
                let y = cell.y_axis_values.get_offset_height(val, cell.axis_height);
                let mut rel = density / peak;
                if stretched {
                    if s > hi_fence {
                        let z = (s - hi_fence) / robust_iqr;
                        rel /= 1.0 + z.sqrt() * 0.9;
                        if upper_outlier_tip {
                            rel *= ((s_max - s) / upper_tip_w).clamp(0.0, 1.0);
                        }
                    } else if s < lo_fence {
                        let z = (lo_fence - s) / robust_iqr;
                        rel /= 1.0 + z.sqrt() * 0.9;
                        if lower_outlier_tip {
                            rel *= ((s - s_min) / lower_tip_w).clamp(0.0, 1.0);
                        }
                    }
                }
                let hw = max_half_w * rel as f32;
                y_coords.push(y);
                half_widths.push(hw);
                points.push(Point::from((cell.cx + hw, y)));
            }
            for j in (0..=steps).rev() {
                points.push(Point::from((cell.cx - half_widths[j], y_coords[j])));
            }
            data_c.polygon(Polygon {
                color: Some(cell.color),
                fill: Some(fill_color),
                points,
                class: tooltip_text.as_ref().map(|_| "ct-trigger".to_string()),
                style: (cell.stroke_w > 1.0)
                    .then(|| format!("stroke-width:{}", format_float(cell.stroke_w))),
                title: tooltip_text.clone(),
                dataset,
                ..Default::default()
            });
        }

        if let Some(text) = tooltip_text {
            data_c.text(Text {
                text,
                class: Some("ct-tip".to_string()),
                font_weight: self.tooltip.font.weight.clone(),
                font_family: Some(self.font_family.clone()),
                font_color: Some(self.tooltip_font_color(self.series.label.font.color)),
                font_size: Some(self.tooltip_font_size(self.series.label.font.size)),
                x: Some(cell.cx),
                y: Some(y_max.min(y_min)),
                dy: Some(-6.0),
                text_anchor: Some("middle".to_string()),
                ..Default::default()
            });
        }

        if self.inner_box_show {
            let spine_top = y_max.min(y_min);
            let spine_bottom = y_max.max(y_min);
            if (spine_bottom - spine_top).abs() > 0.5 {
                data_c.line(Line {
                    color: Some(cell.color),
                    stroke_width: cell.stroke_w,
                    left: cell.cx,
                    right: cell.cx,
                    top: spine_top,
                    bottom: spine_bottom,
                    ..Default::default()
                });
            }
            let inner_w = (cell.width * 0.16).clamp(3.0, 8.0);
            let box_top = y_q1.min(y_q3);
            let box_bottom = y_q1.max(y_q3);
            if (box_bottom - box_top).abs() > 0.5 {
                data_c.rect(Rect {
                    fill: Some(Fill::Solid(cell.color)),
                    color: Some(cell.color),
                    left: cell.cx - inner_w * 0.5,
                    top: box_top,
                    width: inner_w,
                    height: box_bottom - box_top,
                    ..Default::default()
                });
            }
            let median_fill = if self.background_color.is_transparent() {
                (255, 255, 255).into()
            } else {
                self.background_color
            };
            data_c.circle(Circle {
                cx: cell.cx,
                cy: y_med,
                r: (inner_w * 0.42).clamp(1.8, 3.2),
                stroke_color: Some(cell.color),
                stroke_width: 1.2,
                fill: Some(median_fill),
                ..Default::default()
            });
        }
        Ok(())
    }

    fn prepare_series(&self, scale: &AxisScale) -> (Vec<PreparedSeries>, Vec<f32>) {
        let mut prepared = Vec::with_capacity(self.box_series.len() + self.violin_series.len());
        let mut all_values = Vec::new();

        for (si, bs) in self.box_series.iter().enumerate() {
            let mut cells = Vec::with_capacity(bs.data.len());
            for entry in &bs.data {
                if self.box_style == BoxPlotStyle::Box {
                    if to_scale_val(scale, entry[0]).is_some()
                        && to_scale_val(scale, entry[4]).is_some()
                    {
                        all_values.push(entry[0]);
                        all_values.push(entry[4]);
                        cells.push(Some(PreparedCell::Box(*entry)));
                    } else {
                        cells.push(None);
                    }
                } else {
                    let mut raw = *entry;
                    raw.sort_by(f32::total_cmp);
                    let [v_min, v_q1, v_med, v_q3, v_max] = raw;
                    let weighted = [v_min, v_q1, v_q1, v_med, v_med, v_med, v_q3, v_q3, v_max];
                    let mut scaled_sorted: Vec<f64> = weighted
                        .iter()
                        .filter_map(|&v| to_scale_val(scale, v))
                        .collect();
                    if scaled_sorted.is_empty() {
                        cells.push(None);
                    } else {
                        scaled_sorted.sort_by(f64::total_cmp);
                        let valid_raw: Vec<f32> = raw
                            .iter()
                            .copied()
                            .filter(|&v| to_scale_val(scale, v).is_some())
                            .collect();
                        let s_summary = if valid_raw.len() == 5 {
                            raw
                        } else {
                            let r64: Vec<f64> = valid_raw.iter().copied().map(f64::from).collect();
                            [
                                kde::quantile_sorted(&r64, 0.0) as f32,
                                kde::quantile_sorted(&r64, 0.25) as f32,
                                kde::quantile_sorted(&r64, 0.50) as f32,
                                kde::quantile_sorted(&r64, 0.75) as f32,
                                kde::quantile_sorted(&r64, 1.0) as f32,
                            ]
                        };
                        all_values.push(s_summary[0]);
                        all_values.push(s_summary[4]);
                        cells.push(Some(PreparedCell::Violin {
                            summary: s_summary,
                            scaled_sorted,
                        }));
                    }
                }
            }
            prepared.push(PreparedSeries {
                name: bs.name.clone(),
                color_index: bs.index.unwrap_or(si),
                cells,
            });
        }

        for (vi, vs) in self.violin_series.iter().enumerate() {
            let mut cells = Vec::with_capacity(vs.data.len());
            for row in &vs.data {
                let mut paired: Vec<(f64, f64)> = row
                    .iter()
                    .filter_map(|&v| to_scale_val(scale, v).map(|s| (f64::from(v), s)))
                    .collect();
                if paired.is_empty() {
                    cells.push(None);
                    continue;
                }
                paired.sort_by(|a, b| a.0.total_cmp(&b.0));
                let raw_sorted: Vec<f64> = paired.iter().map(|&(r, _)| r).collect();
                let mut scaled_sorted: Vec<f64> = paired.iter().map(|&(_, s)| s).collect();
                scaled_sorted.sort_by(f64::total_cmp);
                let summary = [
                    kde::quantile_sorted(&raw_sorted, 0.0) as f32,
                    kde::quantile_sorted(&raw_sorted, 0.25) as f32,
                    kde::quantile_sorted(&raw_sorted, 0.50) as f32,
                    kde::quantile_sorted(&raw_sorted, 0.75) as f32,
                    kde::quantile_sorted(&raw_sorted, 1.0) as f32,
                ];
                all_values.push(summary[0]);
                all_values.push(summary[4]);
                cells.push(Some(PreparedCell::Violin {
                    summary,
                    scaled_sorted,
                }));
            }
            prepared.push(PreparedSeries {
                name: vs.name.clone(),
                color_index: vs.index.unwrap_or(self.box_series.len() + vi),
                cells,
            });
        }

        (prepared, all_values)
    }

    fn setup_axes_and_grid(
        &self,
        all_values: Vec<f32>,
    ) -> Result<(canvas::Canvas, AxisValues, f32, f32, f32), std::boxed::Box<canvas::Canvas>> {
        let mut c = self.new_canvas();
        let mut x_axis_height = self.x_axis.height;
        if self.x_axis.hidden {
            x_axis_height = 0.0;
        }
        let axis_top = self.render_header(&mut c);
        let titles =
            self.reserve_axis_titles(&mut c, &self.y_axis_configs, &self.x_axis.title, false);

        if all_values.is_empty() {
            return Err(std::boxed::Box::new(c));
        }

        let y_axis_config = get_y_axis_config(&self.y_axis_configs, 0);
        let y_axis_values = get_axis_values(axis_value_params(&y_axis_config, all_values, true));

        let y_axis_width = if self.y_axis_hidden {
            0.0
        } else if let Some(w) = y_axis_config.width {
            w
        } else {
            // A log axis of no values has no labels to be as wide as.
            let formatter = y_axis_config.formatter.clone().unwrap_or_default();
            y_axis_values
                .data
                .first()
                .and_then(|label| {
                    let label = format_string(label, &formatter);
                    measure_text_width_family(&self.font_family, y_axis_config.font.size, &label)
                        .ok()
                })
                .map(|b| b.width() + 5.0)
                .unwrap_or(DEFAULT_Y_AXIS_WIDTH)
        };

        // Further in, where the plot is to line up with others.
        let (y_axis_width, right) = self.fit_plot(&c, y_axis_width, 0.0);
        let axis_height = c.height() - x_axis_height - axis_top;
        let axis_width = c.width() - y_axis_width - right;
        self.render_axis_titles(
            &titles,
            &self.y_axis_configs,
            &self.x_axis.title,
            y_axis_width,
            axis_top,
            axis_width,
            axis_height,
        );

        if axis_top > 0.0 {
            c = c.child(Box {
                top: axis_top,
                ..Default::default()
            });
        }

        // Grid
        self.render_grid(
            c.child(Box {
                left: y_axis_width,
                ..Default::default()
            }),
            &self.y_axis_configs,
            axis_width,
            axis_height,
        );

        // Y axis
        if !self.y_axis_hidden {
            self.render_y_axis(
                c.child(Box::default()),
                &self.y_axis_configs,
                y_axis_values.data.clone(),
                axis_height,
                y_axis_width,
                0,
            );
        }

        // X axis
        if !self.x_axis.hidden {
            self.render_x_axis(
                c.child(Box {
                    top: c.height() - x_axis_height,
                    left: y_axis_width,
                    ..Default::default()
                }),
                self.x_axis.data.clone(),
                axis_width,
            );
        }

        Ok((c, y_axis_values, y_axis_width, axis_width, axis_height))
    }

    /// Renders the chart to an SVG string.
    pub(crate) fn to_dark_pass(&self, dark: &std::sync::Arc<super::theme::Theme>) -> Self {
        let light = self.resolved_light_theme();
        let mut dc = self.clone();
        dc.base
            .apply_dark_theme_delta(&mut dc.y_axis_configs, &light, dark);
        if light.y_axis.stroke_color.is_zero()
            && let Some(y0) = dc.y_axis_configs.first_mut()
            && y0.stroke_color == light.x_axis.stroke_color
        {
            y0.stroke_color = if dark.y_axis.stroke_color.is_zero() {
                dark.x_axis.stroke_color
            } else {
                dark.y_axis.stroke_color
            };
        }
        dc
    }
    /// Renders the chart to an SVG string.
    pub fn svg(&self) -> canvas::Result<String> {
        super::adaptive::render_chart_svg(
            self,
            |c| &c.base,
            |c| &mut c.base,
            |c, _light, dark| Ok(c.to_dark_pass(dark)),
            |c| c.canvas()?.svg(),
        )
    }
    /// Lays the chart out on a canvas, whose components [`svg`](Self::svg)
    /// serialises: a renderer other than SVG draws them from here.
    pub fn canvas(&self) -> canvas::Result<canvas::Canvas> {
        if self.series_list.is_empty()
            && (!self.box_series.is_empty() || !self.violin_series.is_empty())
        {
            let mut chart = self.clone();
            chart.fill_default();
            return chart.canvas();
        }

        // Classic box-only fast path preserves all existing box plot outputs identically.
        if self.violin_series.is_empty() && self.box_style == BoxPlotStyle::Box {
            let mut all_values: Vec<f32> = vec![];
            for bs in &self.box_series {
                for entry in &bs.data {
                    all_values.push(entry[0]); // min
                    all_values.push(entry[4]); // max
                }
            }
            let (c, y_axis_values, y_axis_width, axis_width, axis_height) =
                match self.setup_axes_and_grid(all_values) {
                    Ok(ok) => ok,
                    Err(canvas) => return Ok(*canvas),
                };

            let num_cats = self.x_axis.data.len().max(
                self.box_series
                    .iter()
                    .map(|bs| bs.data.len())
                    .max()
                    .unwrap_or(0),
            );
            if num_cats == 0 {
                return Ok(c);
            }

            let num_series = self.box_series.len();
            let col_w = axis_width / num_cats as f32;
            // step = spacing between adjacent box centres; box_w = rendered width (80% of step)
            let total_boxes_w = col_w * 0.6_f32;
            let box_step = if num_series > 0 {
                total_boxes_w / num_series as f32
            } else {
                total_boxes_w
            };
            let box_w = box_step * 0.8;
            let stroke_w = self.series.stroke_width.max(1.0);

            let mut data_c = c.child(Box {
                left: y_axis_width,
                ..Default::default()
            });

            for (si, bs) in self.box_series.iter().enumerate() {
                let color = get_color(&self.series.colors, bs.index.unwrap_or(si));
                for (ci, entry) in bs.data.iter().enumerate() {
                    if ci >= num_cats {
                        break;
                    }
                    let cat_cx = col_w * (ci as f32 + 0.5);
                    let series_offset = (si as f32 - (num_series as f32 - 1.0) / 2.0) * box_step;
                    let cx = cat_cx + series_offset;
                    self.draw_box_cell(
                        &mut data_c,
                        CellDraw {
                            name: &bs.name,
                            ci,
                            cx,
                            width: box_w,
                            color,
                            stroke_w,
                            y_axis_values: &y_axis_values,
                            axis_height,
                        },
                        *entry,
                    );
                }
            }

            return if self.tooltip.show {
                Ok(c.with_style(TOOLTIP_STYLE))
            } else {
                Ok(c)
            };
        }

        let y_axis_config = get_y_axis_config(&self.y_axis_configs, 0);
        let (prepared, all_values) = self.prepare_series(&y_axis_config.scale);
        let (c, y_axis_values, y_axis_width, axis_width, axis_height) =
            match self.setup_axes_and_grid(all_values) {
                Ok(ok) => ok,
                Err(canvas) => return Ok(*canvas),
            };

        let num_cats = self
            .x_axis
            .data
            .len()
            .max(prepared.iter().map(|ps| ps.cells.len()).max().unwrap_or(0));
        if num_cats == 0 {
            return Ok(c);
        }

        let num_series = prepared.len();
        let col_w = axis_width / num_cats as f32;
        let total_w = col_w * 0.72_f32;
        let slot_step = if num_series > 0 {
            total_w / num_series as f32
        } else {
            total_w
        };
        let violin_w = slot_step * 0.88;
        let box_w = slot_step * 0.8;
        let stroke_w = self.series.stroke_width.max(1.0);

        let mut data_c = c.child(Box {
            left: y_axis_width,
            ..Default::default()
        });

        for (slot_idx, ps) in prepared.iter().enumerate() {
            let color = get_color(&self.series.colors, ps.color_index);
            for (ci, maybe_cell) in ps.cells.iter().enumerate() {
                if ci >= num_cats {
                    break;
                }
                let Some(cell) = maybe_cell else {
                    continue;
                };
                let cat_cx = col_w * (ci as f32 + 0.5);
                let series_offset = (slot_idx as f32 - (num_series as f32 - 1.0) / 2.0) * slot_step;
                let cx = cat_cx + series_offset;
                match cell {
                    PreparedCell::Box(summary) => self.draw_box_cell(
                        &mut data_c,
                        CellDraw {
                            name: &ps.name,
                            ci,
                            cx,
                            width: box_w,
                            color,
                            stroke_w,
                            y_axis_values: &y_axis_values,
                            axis_height,
                        },
                        *summary,
                    ),
                    PreparedCell::Violin {
                        summary,
                        scaled_sorted,
                    } => self.draw_violin_cell(
                        &mut data_c,
                        CellDraw {
                            name: &ps.name,
                            ci,
                            cx,
                            width: violin_w,
                            color,
                            stroke_w,
                            y_axis_values: &y_axis_values,
                            axis_height,
                        },
                        *summary,
                        scaled_sorted,
                    )?,
                }
            }
        }

        if self.tooltip.show {
            Ok(c.with_style(TOOLTIP_STYLE))
        } else {
            Ok(c)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{BoxPlotChart, BoxPlotSeries};

    fn make_box_plot() -> BoxPlotChart {
        BoxPlotChart::new(
            vec![
                BoxPlotSeries {
                    name: "Series A".to_string(),
                    data: vec![
                        [3.0, 10.0, 18.0, 28.0, 40.0],
                        [5.0, 14.0, 22.0, 32.0, 45.0],
                        [1.0, 8.0, 15.0, 24.0, 35.0],
                        [6.0, 12.0, 20.0, 30.0, 42.0],
                    ],
                    index: None,
                },
                BoxPlotSeries {
                    name: "Series B".to_string(),
                    data: vec![
                        [5.0, 13.0, 21.0, 31.0, 43.0],
                        [2.0, 9.0, 17.0, 26.0, 38.0],
                        [4.0, 11.0, 19.0, 29.0, 41.0],
                        [7.0, 15.0, 23.0, 33.0, 46.0],
                    ],
                    index: None,
                },
            ],
            vec![
                "Category A".to_string(),
                "Category B".to_string(),
                "Category C".to_string(),
                "Category D".to_string(),
            ],
        )
    }

    #[test]
    fn box_plot_chart_basic() {
        assert_snapshot!("box_plot_chart/basic.svg", make_box_plot().svg().unwrap());
    }

    #[test]
    fn box_plot_chart_basic_json() {
        let chart = BoxPlotChart::from_json(
            r##"{
                "title_text": "Box Plot",
                "x_axis_data": ["Cat A", "Cat B", "Cat C"],
                "box_series": [
                    {
                        "name": "Group 1",
                        "data": [
                            [3, 10, 18, 28, 40],
                            [5, 14, 22, 32, 45],
                            [1,  8, 15, 24, 35]
                        ]
                    },
                    {
                        "name": "Group 2",
                        "data": [
                            [5, 13, 21, 31, 43],
                            [2,  9, 17, 26, 38],
                            [4, 11, 19, 29, 41]
                        ]
                    }
                ]
            }"##,
        )
        .unwrap();
        assert_snapshot!("box_plot_chart/basic_json.svg", chart.svg().unwrap());
    }

    // `x_axis.hidden` / `y_axis_hidden` must be honored from JSON (previously
    // parsed nowhere, so `svg()` ignored them).
    #[test]
    fn box_plot_axis_hidden_from_json() {
        let hidden = BoxPlotChart::from_json(
            r##"{
                "x_axis_data": ["A"],
                "x_axis_hidden": true,
                "y_axis_hidden": true,
                "box_series": [{"name": "G", "data": [[1, 2, 3, 4, 5]]}]
            }"##,
        )
        .unwrap();
        assert!(hidden.x_axis.hidden, "x_axis_hidden must be parsed");
        assert!(hidden.y_axis_hidden, "y_axis_hidden must be parsed");

        let shown = BoxPlotChart::from_json(
            r##"{
                "x_axis_data": ["A"],
                "box_series": [{"name": "G", "data": [[1, 2, 3, 4, 5]]}]
            }"##,
        )
        .unwrap();
        // Hiding the axes must actually change the rendered output.
        assert_ne!(hidden.svg().unwrap(), shown.svg().unwrap());
    }
}
