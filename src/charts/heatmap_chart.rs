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

use super::base::{ChartBase, get_y_axis_config};
use super::canvas;
use super::codec::{self, ChartId, DefaultMeta, EssentialMask, ObjectSpec, ValueShape, scalars};
use super::color::*;
use super::common::*;
use super::component::*;
use super::font::measure_max_text_width_family;
use super::theme::{get_default_theme_name, get_theme};
use super::util::*;
use crate::charts::measure_text_width_family;

/// One heatmap cell: a flat grid `index` plus its value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HeatmapData {
    /// Flat index of the cell in the grid.
    pub index: usize,
    /// Value of the cell.
    pub value: f32,
}

impl From<(usize, f32)> for HeatmapData {
    fn from(value: (usize, f32)) -> Self {
        HeatmapData {
            index: value.0,
            value: value.1,
        }
    }
}

/// How a cell of a heatmap shows its value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HeatmapSymbol {
    /// The whole cell, in the color of the value.
    #[default]
    Rect,
    /// A circle in the cell, as large as the value (and in its color): a
    /// punch card.
    Circle,
}

/// The heatmap cells plus the value range and its color mapping.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HeatmapSeries {
    /// The heatmap cells.
    pub data: Vec<HeatmapData>,
    /// Lower bound of the value range.
    pub min: f32,
    /// Upper bound of the value range.
    pub max: f32,
    /// Color mapped to the lower bound.
    pub min_color: Color,
    /// Color mapped to the upper bound.
    pub max_color: Color,
    /// Label font color on low-value cells.
    pub min_font_color: Color,
    /// Label font color on high-value cells.
    pub max_font_color: Color,
    /// The colors of the scale, from the smallest value to the largest.
    /// Two or more take the place of `min_color` and `max_color`: the scale
    /// goes through all of them.
    pub colors: Vec<Color>,
    /// Number of classes of the same width the values are sorted into, each
    /// in one color, instead of a continuous scale. 0 (the default) and 1
    /// keep it continuous.
    pub steps: usize,
    /// The values where one class ends and the next begins; takes the place
    /// of `steps`. A value below the first one is in the first class.
    pub thresholds: Vec<f32>,
    /// Fills the cells, or draws a circle as large as the value in each.
    pub symbol: HeatmapSymbol,
}

impl HeatmapSeries {
    /// True when the scale is more than a gradient from `min_color` to
    /// `max_color`: several colors, or classes.
    fn is_custom_scale(&self) -> bool {
        self.colors.len() >= 2 || self.steps >= 2 || !self.thresholds.is_empty()
    }
    /// The color of `value` on a scale of several colors, or of classes.
    fn scale_color(&self, value: f32) -> Color {
        let position = scale_position(value, (self.min, self.max), self.steps, &self.thresholds);
        if self.colors.len() >= 2 {
            gradient_color(&self.colors, position)
        } else {
            gradient_color(&[self.min_color, self.max_color], position)
        }
    }
    fn get_color(&self, value: f32) -> Color {
        if !value.is_finite() || value == NIL_VALUE {
            return self.min_color;
        }
        if self.is_custom_scale() {
            return self.scale_color(value);
        }
        if value < self.min {
            return self.min_color;
        }
        if value > self.max {
            return self.max_color;
        }
        let span = f64::from(self.max) - f64::from(self.min);
        if !span.is_finite() || span <= 0.0 {
            return self.max_color;
        }
        let percent = ((f64::from(value) - f64::from(self.min)) / span).clamp(0.0, 1.0) as f32;
        let get_value = |max: u8, min: u8| {
            let offset = max.abs_diff(min);
            let offset = (offset as f32 * percent) as u8;
            if max > min {
                min + offset
            } else {
                min - offset
            }
        };
        Color {
            r: get_value(self.max_color.r, self.min_color.r),
            g: get_value(self.max_color.g, self.min_color.g),
            b: get_value(self.max_color.b, self.min_color.b),
            a: get_value(self.max_color.a, self.min_color.a),
        }
    }
}

/// A heatmap over an x/y category grid, coloring cells by value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HeatmapChart {
    /// The shared chart options (size, series, title/legend, axes); exposed
    /// directly on the chart through `Deref`, e.g. `chart.title.text`.
    pub base: ChartBase,
    // no use, but for derive chart
    /// The heatmap cell data and color mapping.
    pub heatmap_series: HeatmapSeries,

    // title

    // sub title

    // legend

    // x axis

    // y axis
    /// Labels of the y axis.
    pub y_axis_data: Vec<String>,
    y_axis_configs: Vec<YAxisConfig>,
    // grid

    // series
}

impl std::ops::Deref for HeatmapChart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}
impl std::ops::DerefMut for HeatmapChart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

const HEATMAP_DATUM_TUPLE: &[ValueShape] = &[ValueShape::Index, ValueShape::Number];
const HEATMAP_DATUM_SHAPE: ValueShape = ValueShape::Tuple(HEATMAP_DATUM_TUPLE);

codec::define_object_spec! {
    static HEATMAP_SERIES_SPEC: ObjectSpec<HeatmapSeries> {
        doc_section: "series",
        fields: [
            "min" => ValueShape::Number, default = DefaultMeta::Int(0), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.min = n; } },
            "max" => ValueShape::Number, default = DefaultMeta::Int(0), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.max = n; } },
            "min_color" => ValueShape::Color, default = DefaultMeta::Str("#F0D99C"), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.min_color = c; } },
            "max_color" => ValueShape::Color, default = DefaultMeta::Str("#BF444C"), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.max_color = c; } },
            "min_font_color" => ValueShape::Color, default = DefaultMeta::Str("#464646"), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.min_font_color = c; } },
            "max_font_color" => ValueShape::Color, default = DefaultMeta::Str("#EEEEEE"), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.max_font_color = c; } },
            "colors" => ValueShape::ColorArray, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(cs) = scalars::parse_color_slice(v) { t.colors = cs; } },
            "steps" => ValueShape::Count, default = DefaultMeta::Int(0), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_usize(v) { t.steps = n; } },
            "thresholds" => ValueShape::NumberArray, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(ts) = scalars::parse_f32_slice(v) { t.thresholds = ts; } },
            "symbol" => ValueShape::Enum(&["rect", "circle"]), default = DefaultMeta::Str("rect"), essential = EssentialMask::NONE
                => |t, v, _| {
                    if let Some(s) = v.as_str() {
                        t.symbol = if s.eq_ignore_ascii_case("circle") {
                            HeatmapSymbol::Circle
                        } else {
                            HeatmapSymbol::Rect
                        };
                    }
                },
            "data" => ValueShape::Items(&HEATMAP_DATUM_SHAPE), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| {
                    if let Some(arr) = v.as_array() {
                        let mut values = Vec::with_capacity(arr.len());
                        for item in arr {
                            if let Some(pair) = item.as_array() && pair.len() == 2 {
                                values.push(HeatmapData {
                                    index: pair[0].as_i64().unwrap_or_default() as usize,
                                    value: pair[1].as_f64().unwrap_or_default() as f32,
                                });
                            }
                        }
                        t.data = values;
                    }
                },
        ]
    }
}

codec::define_object_spec! {
    pub(crate) static SPEC: ObjectSpec<HeatmapChart> {
        doc_section: "",
        finish: |t, _, _| t.fill_default(),
        fields: [
            "y_axis_data" => ValueShape::StringArray, default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Heatmap)
                => |t, v, _| { if let Some(d) = scalars::parse_string_slice(v) { t.y_axis_data = d; } },
            "series" => ValueShape::Object(&HEATMAP_SERIES_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Heatmap)
                => |t, v, ctx| {
                    let mut hs = HeatmapSeries::default();
                    if codec::evaluate_object(&HEATMAP_SERIES_SPEC, &mut hs, v, ctx, 1) {
                        t.heatmap_series = hs;
                    }
                },
        ]
    }
}

impl codec::CoreChartCodec for HeatmapChart {
    const SPEC: &'static ObjectSpec<Self> = &SPEC;
    fn base_and_y_axis_mut(&mut self) -> (&mut ChartBase, &mut Vec<YAxisConfig>) {
        (&mut self.base, &mut self.y_axis_configs)
    }
}

impl super::adaptive::CoreChartHost for HeatmapChart {
    fn render_canvas(&self) -> canvas::Result<canvas::Canvas> {
        self.canvas()
    }
    fn extra_data_points(&self, _cap: usize) -> usize {
        self.heatmap_series
            .data
            .len()
            .saturating_add(self.heatmap_series.colors.len())
            .saturating_add(self.heatmap_series.thresholds.len())
            .saturating_add(self.y_axis_data.len())
    }
    fn apply_extra_dark_delta(
        &mut self,
        light: &super::theme::Theme,
        dark: &std::sync::Arc<super::theme::Theme>,
    ) {
        if light.y_axis.stroke_color.is_zero()
            && let Some(y0) = self.y_axis_configs.first_mut()
            && y0.stroke_color == light.x_axis.stroke_color
        {
            y0.stroke_color = if dark.y_axis.stroke_color.is_zero() {
                dark.x_axis.stroke_color
            } else {
                dark.y_axis.stroke_color
            };
        }
    }
}

impl HeatmapChart {
    fn fill_default(&mut self) {
        let x_stroke_color = self.x_axis.stroke_color;
        if let Some(y0) = self.y_axis_configs.first_mut() {
            if y0.stroke_color.is_zero() {
                y0.stroke_color = x_stroke_color;
            }
            y0.name_align = Some(Align::Center);
            y0.split_number += 1;
        }
        if self.heatmap_series.max_color.is_zero() {
            self.heatmap_series.max_color = (191, 68, 76).into();
        }
        if self.heatmap_series.min_color.is_zero() {
            self.heatmap_series.min_color = (240, 217, 156).into();
        }
        if self.heatmap_series.min_font_color.is_zero() {
            self.heatmap_series.min_font_color = (70, 70, 70).into();
        }
        if self.heatmap_series.max_font_color.is_zero() {
            self.heatmap_series.max_font_color = (238, 238, 238).into();
        }
        if !self.heatmap_series.min.is_finite() {
            self.heatmap_series.min = 0.0;
        }
        if !self.heatmap_series.max.is_finite() {
            self.heatmap_series.max = 0.0;
        }
        if self.heatmap_series.max == 0.0 {
            let mut max = 0.0;
            for item in self.heatmap_series.data.iter() {
                if item.value.is_finite() && item.value != NIL_VALUE && item.value > max {
                    max = item.value
                }
            }
            self.heatmap_series.max = max;
        }
    }
    /// Creates a heatmap chart from json.
    pub fn from_json(data: &str) -> canvas::Result<HeatmapChart> {
        let value: serde_json::Value = serde_json::from_str(data)?;
        Self::from_value_checked(&value, false)
    }
    #[allow(dead_code)]
    pub(crate) fn from_value(value: &serde_json::Value) -> canvas::Result<HeatmapChart> {
        Self::from_value_checked(value, false)
    }
    pub(crate) fn from_value_checked(
        value: &serde_json::Value,
        _prevalidated: bool,
    ) -> canvas::Result<HeatmapChart> {
        codec::decode_core(value, &[&codec::shared::ENVELOPE_META])
    }
    /// Creates a heatmap chart with default theme.
    pub fn new(
        series_data: Vec<(usize, f32)>,
        x_axis_data: Vec<String>,
        y_axis_data: Vec<String>,
    ) -> HeatmapChart {
        HeatmapChart::new_with_theme(
            series_data,
            x_axis_data,
            y_axis_data,
            &get_default_theme_name(),
        )
    }
    /// Creates a heatmap chart with custom theme.
    pub fn new_with_theme(
        series_data: Vec<(usize, f32)>,
        x_axis_data: Vec<String>,
        y_axis_data: Vec<String>,
        theme: &str,
    ) -> HeatmapChart {
        let mut h = HeatmapChart {
            y_axis_data,
            ..Default::default()
        };
        h.x_axis.data = x_axis_data;
        let mut max = 0.0_f32;
        let mut data = vec![];
        for item in series_data.iter() {
            if item.1 > max {
                max = item.1;
            }
            data.push((*item).into());
        }
        h.heatmap_series.data = data;
        let theme = get_theme(theme);
        h.base.fill_theme(theme, &mut h.y_axis_configs);
        h.fill_default();
        h
    }
    /// Renders the chart to an SVG string.
    pub fn svg(&self) -> canvas::Result<String> {
        super::adaptive::render_adaptive_svg(self)
    }
    /// Lays the chart out on a canvas, whose components [`svg`](Self::svg)
    /// serialises: a renderer other than SVG draws them from here.
    pub fn canvas(&self) -> canvas::Result<canvas::Canvas> {
        let mut c = self.new_canvas();

        if self.x_axis.data.is_empty() || self.y_axis_data.is_empty() {
            return Err(canvas::Error::Params {
                message: "x axis or y axis can not be empty".to_string(),
            });
        }

        let mut x_axis_height = self.x_axis.height;
        if self.x_axis.hidden {
            x_axis_height = 0.0;
        }
        let axis_top = self.render_header(&mut c);
        let titles =
            self.reserve_axis_titles(&mut c, &self.y_axis_configs, &self.x_axis.title, false);
        let axis_height = c.height() - x_axis_height - axis_top;

        // minus the height of top text area
        if axis_top > 0.0 {
            c = c.child(Box {
                top: axis_top,
                ..Default::default()
            });
        }
        let mut y_axis_width = 0.0;
        if !self.y_axis_hidden {
            let max_text_width_box = measure_max_text_width_family(
                &self.font_family,
                get_y_axis_config(&self.y_axis_configs, 0).font.size,
                self.y_axis_data.iter().map(|item| item.as_str()).collect(),
            )?;
            y_axis_width = max_text_width_box.width() + self.margin.left;
            // y axis
            let mut y_axis_data = self.y_axis_data.clone();
            y_axis_data.reverse();
            self.render_y_axis(
                c.child_left_top(Box::default()),
                &self.y_axis_configs,
                y_axis_data,
                axis_height,
                y_axis_width,
                0,
            );
        }
        let axis_width = c.width() - y_axis_width;
        self.render_axis_titles(
            &titles,
            &self.y_axis_configs,
            &self.x_axis.title,
            y_axis_width,
            axis_top,
            axis_width,
            axis_height,
        );
        // x axis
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
        let mut data = vec![None; self.x_axis.data.len() * self.y_axis_data.len()];
        for item in self.heatmap_series.data.iter() {
            if item.index < data.len() && item.value.is_finite() && item.value != NIL_VALUE {
                data[item.index] = Some(item.value);
            }
        }
        if self.x_axis.data.is_empty()
            || self.y_axis_data.is_empty()
            || axis_width <= 1.0
            || axis_height <= 1.0
        {
            return Ok(c);
        }

        let x_unit = (axis_width - 1.0) / self.x_axis.data.len() as f32;
        let y_unit = (axis_height - 1.0) / self.y_axis_data.len() as f32;
        let mut c1 = c.child(Box {
            left: y_axis_width + 1.0,
            ..Default::default()
        });
        let y_axis_count = self.y_axis_data.len();
        let circles = self.heatmap_series.symbol == HeatmapSymbol::Circle;
        for i in 0..y_axis_count {
            // A punch card: the circles of a row lie on a line.
            if circles {
                let y = y_unit * (y_axis_count - i - 1) as f32 + y_unit / 2.0;
                c1.line(Line {
                    color: Some(self.grid.stroke_color),
                    stroke_width: self.grid.stroke_width,
                    stroke_dash_array: self.grid.stroke_dash_array.clone(),
                    left: 0.0,
                    top: y,
                    right: x_unit * self.x_axis.data.len() as f32,
                    bottom: y,
                    ..Default::default()
                });
            }
            for j in 0..self.x_axis.data.len() {
                let index = i * self.x_axis.data.len() + j;
                let x = x_unit * j as f32;
                // position of y axis starts from bottom
                let y = y_unit * (y_axis_count - i - 1) as f32;
                let mut text = "".to_string();
                let mut font_color = self.heatmap_series.min_font_color;
                let color = if let Some(value) = data[index] {
                    let span =
                        f64::from(self.heatmap_series.max) - f64::from(self.heatmap_series.min);
                    let percent = if span.is_finite() && span > 0.0 {
                        ((f64::from(value) - f64::from(self.heatmap_series.min)) / span) as f32
                    } else {
                        1.0
                    };
                    // The light font on the high values of a plain scale; on
                    // a scale of one's own, wherever the cell is dark.
                    let dark_cell = if self.heatmap_series.is_custom_scale() {
                        !self.heatmap_series.get_color(value).is_light()
                    } else {
                        percent >= 0.8
                    };
                    if dark_cell {
                        font_color = self.heatmap_series.max_font_color;
                    }

                    text = format_series_label(
                        &self.series.label.formatter,
                        value,
                        &self.y_axis_data[i],
                        &self.x_axis.data[j],
                    );
                    self.heatmap_series.get_color(value)
                } else {
                    let mut color_index = j;
                    if i % 2 != 0 {
                        color_index += 1;
                    }
                    let mut color = self.background_color;
                    let offset = 20;
                    if color.is_light() {
                        color.r = color.r.saturating_sub(offset);
                        color.g = color.g.saturating_sub(offset);
                        color.b = color.b.saturating_sub(offset);
                    } else {
                        color.r = color.r.saturating_add(offset);
                        color.g = color.g.saturating_add(offset);
                        color.b = color.b.saturating_add(offset);
                    }
                    if color_index % 2 != 0 {
                        color = color.with_alpha(100);
                    }
                    color
                };
                // Cell identity for callers that make the rendered SVG
                // interactive. `index` is the same flat index the series data
                // is keyed by; only cells that have data carry a value.
                let mut dataset = vec![
                    ("index".to_string(), index.to_string()),
                    ("x".to_string(), self.x_axis.data[j].clone()),
                    ("y".to_string(), self.y_axis_data[i].clone()),
                ];
                if let Some(value) = data[index] {
                    dataset.push(("value".to_string(), format_float(value)));
                }
                let tooltip_text = match (self.tooltip.show, data[index]) {
                    (true, Some(value)) => Some(format!(
                        "{}, {}: {}",
                        self.x_axis.data[j],
                        self.y_axis_data[i],
                        format_float(value)
                    )),
                    _ => None,
                };
                let anim_class = self.animation.as_ref().map(|_| "heatmap-anim".to_string());
                let anim_style = self.animation.as_ref().map(|a| a.delay_style(i + j));
                let cell_class = match (self.animation.is_some(), tooltip_text.is_some()) {
                    (true, true) => Some("heatmap-anim ct-trigger".to_string()),
                    (true, false) => Some("heatmap-anim".to_string()),
                    (false, true) => Some("ct-trigger".to_string()),
                    (false, false) => None,
                };
                if circles {
                    // The area of the circle tells the value; a cell
                    // without one stays empty.
                    let Some(value) = data[index] else {
                        continue;
                    };
                    let span =
                        f64::from(self.heatmap_series.max) - f64::from(self.heatmap_series.min);
                    let share = if span.is_finite() && span > 0.0 {
                        ((f64::from(value) - f64::from(self.heatmap_series.min)) / span)
                            .clamp(0.0, 1.0) as f32
                    } else {
                        1.0
                    };
                    let radius = (x_unit.min(y_unit) * 0.45 * share.sqrt()).max(1.5);
                    let (cx, cy) = (x + x_unit / 2.0, y + y_unit / 2.0);
                    c1.circle(Circle {
                        stroke_color: None,
                        fill: Some(color),
                        stroke_width: 0.0,
                        stroke_dash_array: None,
                        cx,
                        cy,
                        r: radius,
                        title: tooltip_text.clone(),
                        class: cell_class,
                        style: anim_style,
                        dataset,
                    });
                    if let Some(tip) = tooltip_text {
                        c1.text_unmeasured(Text {
                            text: tip,
                            class: Some("ct-tip".to_string()),
                            font_weight: self.tooltip.font.weight.clone(),
                            font_family: Some(self.font_family.clone()),
                            font_color: Some(self.tooltip_font_color(self.series.label.font.color)),
                            font_size: Some(self.tooltip_font_size(self.series.label.font.size)),
                            x: Some(cx),
                            y: Some(cy - radius),
                            dy: Some(-4.0),
                            text_anchor: Some("middle".to_string()),
                            ..Default::default()
                        });
                    }
                    continue;
                }
                c1.rect(Rect {
                    color: Some(color),
                    fill: Some(color.into()),
                    left: x,
                    top: y,
                    width: x_unit,
                    height: y_unit,
                    title: tooltip_text.clone(),
                    class: cell_class,
                    style: anim_style.clone(),
                    dataset,
                    ..Default::default()
                });
                if let Some(tip) = tooltip_text {
                    c1.text_unmeasured(Text {
                        text: tip,
                        class: Some("ct-tip".to_string()),
                        font_weight: self.tooltip.font.weight.clone(),
                        font_family: Some(self.font_family.clone()),
                        font_color: Some(self.tooltip_font_color(self.series.label.font.color)),
                        font_size: Some(self.tooltip_font_size(self.series.label.font.size)),
                        x: Some(x + x_unit / 2.0),
                        y: Some(y),
                        dy: Some(-4.0),
                        text_anchor: Some("middle".to_string()),
                        ..Default::default()
                    });
                }
                if !text.is_empty() {
                    let mut x1 = x + x_unit / 2.0;
                    let y1 = y + y_unit / 2.0;
                    if let Ok(b) = measure_text_width_family(
                        &self.font_family,
                        self.series.label.font.size,
                        &text,
                    ) {
                        x1 -= b.width() / 2.0;
                    }
                    c1.text_unmeasured(Text {
                        text,
                        font_family: Some(self.font_family.clone()),
                        font_color: Some(font_color),
                        font_size: Some(self.series.label.font.size),
                        font_weight: self.series.label.font.weight.clone(),
                        dominant_baseline: Some("central".to_string()),
                        x: Some(x1),
                        y: Some(y1),
                        class: anim_class,
                        style: anim_style,
                        ..Default::default()
                    });
                }
            }
        }

        let mut css = String::new();
        if let Some(ref anim) = self.animation {
            css.push_str(&format!(
                "@keyframes heatmap-in{{from{{opacity:0}}to{{opacity:1}}}} \
                 .heatmap-anim{{animation:heatmap-in {}ms {} both}} {REDUCED_MOTION_STYLE}",
                anim.duration,
                anim.safe_easing(),
            ));
        }
        if self.tooltip.show {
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
    use crate::THEME_DARK;

    use super::HeatmapChart;

    #[test]
    fn heatmap_chart_basic() {
        let x_axis_data = vec![
            "12a", "1a", "2a", "3a", "4a", "5a", "6a", "7a", "8a", "9a", "10a", "11a", "12p", "1p",
            "2p", "3p", "4p", "5p", "6p", "7p", "8p", "9p", "10p", "11p",
        ]
        .iter()
        .map(|item| item.to_string())
        .collect();
        let y_axis_data = [
            "Saturday",
            "Friday",
            "Thursday",
            "Wednesday",
            "Tuesday",
            "Monday",
            "Sunday",
        ]
        .iter()
        .map(|item| item.to_string())
        .collect();
        let mut heatmap_chart = HeatmapChart::new(
            vec![
                (0, 9.0),
                (1, 3.0),
                (7, 3.0),
                (12, 3.0),
                (24, 12.0),
                (28, 10.0),
                (31, 8.0),
                (50, 4.0),
                (63, 2.0),
            ],
            x_axis_data,
            y_axis_data,
        );
        heatmap_chart.width = 800.0;
        heatmap_chart.heatmap_series.max = 10.0;

        assert_snapshot!("heatmap_chart/basic.svg", heatmap_chart.svg().unwrap());
    }

    #[test]
    fn heatmap_chart_dark() {
        let x_axis_data = vec![
            "12a", "1a", "2a", "3a", "4a", "5a", "6a", "7a", "8a", "9a", "10a", "11a", "12p", "1p",
            "2p", "3p", "4p", "5p", "6p", "7p", "8p", "9p", "10p", "11p",
        ]
        .iter()
        .map(|item| item.to_string())
        .collect();
        let y_axis_data = [
            "Saturday",
            "Friday",
            "Thursday",
            "Wednesday",
            "Tuesday",
            "Monday",
            "Sunday",
        ]
        .iter()
        .map(|item| item.to_string())
        .collect();
        let mut heatmap_chart = HeatmapChart::new_with_theme(
            vec![
                (0, 9.0),
                (1, 3.0),
                (7, 3.0),
                (12, 3.0),
                (24, 12.0),
                (28, 10.0),
                (31, 8.0),
                (50, 4.0),
                (63, 2.0),
            ],
            x_axis_data,
            y_axis_data,
            THEME_DARK,
        );
        heatmap_chart.width = 800.0;
        heatmap_chart.heatmap_series.max = 10.0;

        assert_snapshot!("heatmap_chart/basic_dark.svg", heatmap_chart.svg().unwrap());
    }

    #[test]
    fn heatmap_chart_no_axis() {
        let x_axis_data = vec![
            "12a", "1a", "2a", "3a", "4a", "5a", "6a", "7a", "8a", "9a", "10a", "11a", "12p", "1p",
            "2p", "3p", "4p", "5p", "6p", "7p", "8p", "9p", "10p", "11p",
        ]
        .iter()
        .map(|item| item.to_string())
        .collect();
        let y_axis_data = [
            "Saturday",
            "Friday",
            "Thursday",
            "Wednesday",
            "Tuesday",
            "Monday",
            "Sunday",
        ]
        .iter()
        .map(|item| item.to_string())
        .collect();
        let mut heatmap_chart = HeatmapChart::new(
            vec![
                (0, 9.0),
                (1, 3.0),
                (7, 3.0),
                (12, 3.0),
                (24, 12.0),
                (28, 10.0),
                (31, 8.0),
                (50, 4.0),
                (63, 2.0),
            ],
            x_axis_data,
            y_axis_data,
        );
        heatmap_chart.width = 800.0;
        heatmap_chart.heatmap_series.max = 10.0;
        heatmap_chart.x_axis.hidden = true;
        heatmap_chart.y_axis_hidden = true;

        assert_snapshot!("heatmap_chart/no_axis.svg", heatmap_chart.svg().unwrap());
    }
}
