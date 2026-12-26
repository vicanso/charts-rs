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

use super::base::ChartBase;
use super::canvas;
use super::codec::{self, ChartId, DefaultMeta, EssentialMask, ObjectSpec, ValueShape, scalars};
use super::color::*;
use super::common::*;
use super::component::*;
use super::theme::{DEFAULT_Y_AXIS_WIDTH, get_default_theme_name, get_theme};
use super::util::*;
use crate::charts::measure_text_width_family;

// ── Data types ────────────────────────────────────────────────────────────────

/// A single bar in the waterfall chart.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaterfallData {
    /// The numeric value for this bar (positive = increase, negative = decrease).
    /// For `is_total = true` bars this is the cumulative value to display (usually
    /// computed automatically, but can be set explicitly if you want to override it).
    pub value: f32,
    /// When `true` this bar is rendered as a "total" bar that starts at `0` and
    /// spans to the current running sum.  Colors it with `total_color`.
    pub is_total: bool,
}

impl From<f32> for WaterfallData {
    fn from(value: f32) -> Self {
        WaterfallData {
            value,
            is_total: false,
        }
    }
}

impl From<(f32, bool)> for WaterfallData {
    fn from(v: (f32, bool)) -> Self {
        WaterfallData {
            value: v.0,
            is_total: v.1,
        }
    }
}

// ── WaterfallChart ────────────────────────────────────────────────────────────

/// A waterfall chart showing running totals of increases and decreases.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaterfallChart {
    /// The shared chart options (size, series, title/legend, axes); exposed
    /// directly on the chart through `Deref`, e.g. `chart.title.text`.
    pub base: ChartBase,

    // title

    // sub title

    // x axis

    // y axis
    y_axis_configs: Vec<YAxisConfig>,

    // grid

    // ── Waterfall-specific fields ─────────────────────────────────────────────
    /// The data points.  Each value is an increment/decrement, except for
    /// entries where `is_total = true` which reset to 0 and show the running sum.
    pub data: Vec<WaterfallData>,

    /// Bar color for positive increments.  Defaults to the first `series.colors` entry.
    pub increase_color: Color,

    /// Bar color for negative increments.  Defaults to a warm red.
    pub decrease_color: Color,

    /// Bar color for "total" bars.  Defaults to the second `series.colors` entry.
    pub total_color: Color,

    /// Whether to show value labels above/below each bar (default: true).
    pub label_show: bool,

    /// Whether to draw a dashed connector line between adjacent bars (default: true).
    pub connector_line_show: bool,
    /// Dashes of the connector lines, as `stroke-dasharray` takes them;
    /// `None` is `"4,4"`, and an empty string solid lines.
    pub connector_line_dash_array: Option<String>,

    /// Fraction of each x-unit occupied by a bar (0..1, default: 0.6).
    pub bar_width_ratio: f32,
}

impl std::ops::Deref for WaterfallChart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}
impl std::ops::DerefMut for WaterfallChart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

const WATERFALL_PAIR_SHAPE: &[ValueShape] = &[ValueShape::Number, ValueShape::Bool];
const WATERFALL_DATUM_VARIANTS: &[ValueShape] =
    &[ValueShape::Number, ValueShape::Tuple(WATERFALL_PAIR_SHAPE)];
const WATERFALL_DATUM_SHAPE: ValueShape = ValueShape::AnyOf(WATERFALL_DATUM_VARIANTS);

codec::define_object_spec! {
    pub(crate) static SPEC: ObjectSpec<WaterfallChart> {
        doc_section: "",
        finish: |t, _, _| t.fill_default(),
        fields: [
            "label_show" => ValueShape::Bool, default = DefaultMeta::Bool(true), essential = EssentialMask::bit(ChartId::Waterfall)
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.label_show = b; } },
            "connector_line_show" => ValueShape::Bool, default = DefaultMeta::Bool(true), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.connector_line_show = b; } },
            "connector_line_dash_array" => ValueShape::String, default = DefaultMeta::Str("4,4"), essential = EssentialMask::NONE
                => |t, v, _| { t.connector_line_dash_array = scalars::parse_string(v); },
            "bar_width_ratio" => ValueShape::Number, default = DefaultMeta::Float(0.6), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.bar_width_ratio = n; } },
            "increase_color" => ValueShape::Color, default = DefaultMeta::Theme, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.increase_color = c; } },
            "decrease_color" => ValueShape::Color, default = DefaultMeta::Str("#EE6666"), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.decrease_color = c; } },
            "total_color" => ValueShape::Color, default = DefaultMeta::Theme, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.total_color = c; } },
            "data" => ValueShape::Items(&WATERFALL_DATUM_SHAPE), default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Waterfall)
                => |t, v, _| {
                    if let Some(arr) = v.as_array() {
                        let mut items = Vec::with_capacity(arr.len());
                        for item in arr {
                            if let Some(pair) = item.as_array() {
                                let val = pair.first().and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
                                let is_total = pair.get(1).and_then(|x| x.as_bool()).unwrap_or(false);
                                items.push(WaterfallData { value: val, is_total });
                            } else if let Some(num) = item.as_f64() {
                                items.push(WaterfallData { value: num as f32, is_total: false });
                            }
                        }
                        t.data = items;
                    }
                },
        ]
    }
}

impl codec::CoreChartCodec for WaterfallChart {
    const SPEC: &'static ObjectSpec<Self> = &SPEC;
    fn base_and_y_axis_mut(&mut self) -> (&mut ChartBase, &mut Vec<YAxisConfig>) {
        (&mut self.base, &mut self.y_axis_configs)
    }
    fn on_theme_init(&mut self, _base: &codec::BaseDecodeTarget) {
        self.label_show = true;
        self.connector_line_show = true;
    }
}

impl WaterfallChart {
    fn fill_default(&mut self) {
        // legend hidden by default (no series names in the usual sense)
        if self.legend.show.is_none() {
            self.legend.show = Some(false);
        }
        if !self.bar_width_ratio.is_finite() || self.bar_width_ratio <= 0.0 {
            self.bar_width_ratio = 0.6;
        } else {
            self.bar_width_ratio = self.bar_width_ratio.min(1.0);
        }
        if self.increase_color.is_zero() {
            self.increase_color = get_color(&self.series.colors, 0);
        }
        if self.total_color.is_zero() {
            self.total_color = get_color(&self.series.colors, 1);
        }
        if self.decrease_color.is_zero() {
            // warm red not in the default palette – hard-coded
            self.decrease_color = (238, 102, 102).into(); // #EE6666
        }
    }

    /// Creates a waterfall chart with default theme.
    pub fn new(data: Vec<WaterfallData>, x_axis_data: Vec<String>) -> WaterfallChart {
        WaterfallChart::new_with_theme(data, x_axis_data, &get_default_theme_name())
    }

    /// Creates a waterfall chart with a custom theme.
    pub fn new_with_theme(
        data: Vec<WaterfallData>,
        x_axis_data: Vec<String>,
        theme: &str,
    ) -> WaterfallChart {
        let mut c = WaterfallChart {
            data,
            label_show: true,
            connector_line_show: true,
            ..Default::default()
        };
        c.x_axis.data = x_axis_data;
        c.base.fill_theme(get_theme(theme), &mut c.y_axis_configs);
        c.fill_default();
        c
    }

    /// Creates a waterfall chart from a JSON string.
    pub fn from_json(json: &str) -> canvas::Result<WaterfallChart> {
        let value: serde_json::Value = serde_json::from_str(json)?;
        Self::from_value_checked(&value, false)
    }
    #[allow(dead_code)]
    pub(crate) fn from_value(value: &serde_json::Value) -> canvas::Result<WaterfallChart> {
        Self::from_value_checked(value, false)
    }
    pub(crate) fn from_value_checked(
        value: &serde_json::Value,
        _prevalidated: bool,
    ) -> canvas::Result<WaterfallChart> {
        codec::decode_core(value, &[&codec::shared::ENVELOPE_META])
    }

    /// Computes the cumulative running sum at each bar position.
    ///
    /// For a normal bar, the cumulative *before* is the sum of all previous
    /// non-total bars.  For a total bar, the running sum is the value to display
    /// (we auto-compute it unless the user supplied a non-zero explicit value).
    fn compute_cumulative(&self) -> Vec<(f32, f32)> {
        // Returns (bar_bottom, bar_top) in data coordinates for every bar.
        // (bar_bottom, bar_top) with bar_top >= bar_bottom means visually the
        // filled region runs from bar_bottom upward to bar_top.
        let mut cum: f32 = 0.0;
        let mut result = Vec::with_capacity(self.data.len());

        for item in &self.data {
            let val = if item.value.is_finite() && item.value != NIL_VALUE {
                item.value
            } else {
                0.0
            };
            if item.is_total {
                // Total bar: visual range is [0, cumulative_sum].
                // If the user set an explicit value, use it; otherwise auto-compute.
                let display = if val != 0.0 { val } else { cum };
                result.push((0.0_f32, display));
                // Totals reset-accumulate to match the display value for subsequent deltas
                cum = display;
            } else {
                let bottom = cum;
                let top = cum + val;
                result.push((bottom, top));
                cum = top;
            }
        }
        result
    }

    /// Renders the waterfall chart to an SVG string.
    pub(crate) fn to_dark_pass(&self, dark: &std::sync::Arc<super::theme::Theme>) -> Self {
        let light = self.resolved_light_theme();
        let mut dc = self.clone();
        dc.base
            .apply_dark_theme_delta(&mut dc.y_axis_configs, &light, dark);
        if dc.increase_color == get_color(&light.series.colors, 0) {
            dc.increase_color = get_color(&dark.series.colors, 0);
        }
        if dc.total_color == get_color(&light.series.colors, 1) {
            dc.total_color = get_color(&dark.series.colors, 1);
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
            Self::canvas,
        )
    }
    /// Lays the chart out on a canvas, whose components [`svg`](Self::svg)
    /// serialises: a renderer other than SVG draws them from here.
    pub fn canvas(&self) -> canvas::Result<canvas::Canvas> {
        if self.data.is_empty() {
            return Err(canvas::Error::Params {
                message: "data is empty".to_string(),
            });
        }

        let mut c = self.new_canvas();

        let mut x_axis_height = self.x_axis.height;
        if self.x_axis.hidden {
            x_axis_height = 0.0;
        }
        let axis_top = self.render_header(&mut c);
        let titles =
            self.reserve_axis_titles(&mut c, &self.y_axis_configs, &self.x_axis.title, false);

        // ── Compute axis values ───────────────────────────────────────────────
        let cum = self.compute_cumulative();
        // Collect all boundary values for the y-axis range
        let all_vals: Vec<f32> = cum.iter().flat_map(|(b, t)| [*b, *t]).collect();

        let y_axis_config = &self.y_axis_configs[0];
        let y_axis_values = get_axis_values(AxisValueParams {
            data_list: all_vals,
            split_number: y_axis_config.split_number,
            reverse: Some(true),
            min: y_axis_config.min,
            max: y_axis_config.max,
            thousands_format: y_axis_config
                .formatter
                .as_deref()
                .unwrap_or("")
                .contains(THOUSANDS_FORMAT_LABEL),
            precision: y_axis_config.precision,
            scale: y_axis_config.scale.clone(),
            inverse: y_axis_config.inverse,
        });

        let mut y_axis_width = if self.y_axis_hidden {
            0.0
        } else if let Some(w) = y_axis_config.width {
            w
        } else {
            let formatter = y_axis_config.formatter.clone().unwrap_or_default();
            let longest = y_axis_values
                .data
                .iter()
                .max_by_key(|s| s.len())
                .map(|s| s.as_str())
                .unwrap_or("");
            let label = format_string(longest, &formatter);
            measure_text_width_family(&self.font_family, y_axis_config.font.size, &label)
                .map(|b| b.width() + 5.0)
                .unwrap_or(DEFAULT_Y_AXIS_WIDTH)
        };
        if self.y_axis_hidden {
            y_axis_width = 0.0;
        }
        // Further in, where the plot is to line up with others.
        let (y_axis_width, right) = self.fit_plot(&c, y_axis_width, 0.0);

        let axis_height = c.height() - x_axis_height - axis_top;
        let axis_width = c.width() - y_axis_width - right;
        if axis_width <= 0.0 || axis_height <= 0.0 {
            return Ok(c);
        }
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

        // ── Render grid / axes ────────────────────────────────────────────────
        self.render_grid(
            c.child(Box {
                left: y_axis_width,
                ..Default::default()
            }),
            &self.y_axis_configs,
            &y_axis_values.data,
            axis_width,
            axis_height,
        );

        // A hidden axis may still have room, where the plot lines up.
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

        // ── Render bars ───────────────────────────────────────────────────────
        let n = self.data.len();
        let max_height = c.height() - x_axis_height;
        let unit_w = axis_width / n as f32;
        let bar_w = unit_w * self.bar_width_ratio;
        let bar_margin = (unit_w - bar_w) / 2.0;

        // Label format – {c} = value, {a} = series name (empty here)
        let formatter = if self.series.label.formatter.is_empty() {
            "{c}".to_string()
        } else {
            self.series.label.formatter.clone()
        };

        let mut draw_c = c.child(Box {
            left: y_axis_width,
            ..Default::default()
        });

        let zero_y = y_axis_values.get_offset_height(0.0, max_height);

        for (i, item) in self.data.iter().enumerate() {
            let (bar_bot_val, bar_top_val) = cum[i];

            // Visual top is the larger value (smaller y-pixel)
            let high_val = bar_bot_val.max(bar_top_val);
            let low_val = bar_bot_val.min(bar_top_val);

            let y_high = y_axis_values.get_offset_height(high_val, max_height);
            let y_low = y_axis_values.get_offset_height(low_val, max_height);
            let (y_top, y_bot) = (y_high.min(y_low), y_high.max(y_low));
            let bar_h = (y_bot - y_top).max(1.0);

            let x_left = i as f32 * unit_w + bar_margin;

            let val = if item.value.is_finite() && item.value != NIL_VALUE {
                item.value
            } else {
                0.0
            };
            let color = if item.is_total {
                self.total_color
            } else if val >= 0.0 {
                self.increase_color
            } else {
                self.decrease_color
            };

            let category = self.x_axis.data.get(i).cloned().unwrap_or_default();
            let shown_value = if item.is_total { bar_top_val } else { val };
            let tooltip_text = self
                .tooltip
                .show
                .then(|| format!("{}: {}", category, format_float(shown_value)));
            let rect_class = match (self.animation.is_some(), tooltip_text.is_some()) {
                (true, true) => Some("bar-anim ct-trigger".to_string()),
                (true, false) => Some("bar-anim".to_string()),
                (false, true) => Some("ct-trigger".to_string()),
                (false, false) => None,
            };
            let rect_style = self.animation.as_ref().map(|a| {
                let origin = if bar_top_val < bar_bot_val {
                    "center top"
                } else {
                    "center bottom"
                };
                format!("transform-origin:{origin};{}", a.delay_style(i))
            });
            let fade_class = self
                .animation
                .as_ref()
                .map(|_| "waterfall-fade".to_string());
            let fade_style = self.animation.as_ref().map(|a| a.delay_style(i));
            draw_c.rect(Rect {
                color: Some(color),
                fill: Some(color.into()),
                left: x_left,
                top: y_top,
                width: bar_w,
                height: bar_h,
                rx: Some(2.0),
                ry: Some(2.0),
                title: tooltip_text.clone(),
                class: rect_class,
                style: rect_style,
                dataset: vec![
                    ("category".to_string(), category),
                    ("value".to_string(), format_float(shown_value)),
                    ("total".to_string(), item.is_total.to_string()),
                ],
                ..Default::default()
            });
            if let Some(text) = tooltip_text {
                draw_c.text(Text {
                    text,
                    class: Some("ct-tip".to_string()),
                    font_weight: self.tooltip.font.weight.clone(),
                    font_family: Some(self.font_family.clone()),
                    font_color: Some(self.tooltip_font_color(self.series.label.font.color)),
                    font_size: Some(self.tooltip_font_size(self.series.label.font.size)),
                    x: Some(x_left + bar_w / 2.0),
                    y: Some(y_top),
                    dy: Some(-6.0),
                    text_anchor: Some("middle".to_string()),
                    ..Default::default()
                });
            }

            // ── Value label ───────────────────────────────────────────────────
            if self.label_show {
                // A total bar shows the running sum it spans to (its own
                // `value` is 0 when auto-computed), a delta bar its magnitude.
                let label_value = if item.is_total {
                    bar_top_val
                } else {
                    val.abs()
                };
                let label_opt = LabelOption {
                    value: label_value,
                    formatter: formatter.clone(),
                    ..Default::default()
                };
                let label_text = label_opt.format();
                let goes_up = (val >= 0.0 || item.is_total) != y_axis_values.inverse;
                let label_y = if goes_up {
                    y_top - 4.0 // above bar
                } else {
                    y_bot + self.series.label.font.size + 2.0 // below bar
                };
                let mut label_x = x_left + bar_w / 2.0;
                if let Ok(b) = measure_text_width_family(
                    &self.font_family,
                    self.series.label.font.size,
                    &label_text,
                ) {
                    label_x -= b.width() / 2.0;
                }
                draw_c.text(Text {
                    text: label_text,
                    font_family: Some(self.font_family.clone()),
                    font_color: Some(self.series.label.font.color),
                    font_size: Some(self.series.label.font.size),
                    font_weight: self.series.label.font.weight.clone(),
                    x: Some(label_x),
                    y: Some(label_y),
                    class: fade_class.clone(),
                    style: fade_style.clone(),
                    ..Default::default()
                });
            }

            // ── Connector line to next bar ────────────────────────────────────
            if self.connector_line_show && i + 1 < n {
                // Connect at the top of the running cumulative after this bar
                let connector_y = y_axis_values.get_offset_height(bar_top_val, max_height);
                let x_right = x_left + bar_w;
                let next_x_left = (i + 1) as f32 * unit_w + bar_margin;

                draw_c.line(Line {
                    color: Some(self.grid.stroke_color),
                    stroke_width: 1.0,
                    stroke_dash_array: match &self.connector_line_dash_array {
                        None => Some("4,4".to_string()),
                        Some(dash) if dash.is_empty() => None,
                        Some(dash) => Some(dash.clone()),
                    },
                    left: x_right,
                    top: connector_y,
                    right: next_x_left,
                    bottom: connector_y,
                    class: fade_class,
                    style: fade_style,
                    ..Default::default()
                });
            }
        }

        // Zero baseline (solid line at y=0 when there are negative values)
        let has_negative = self.data.iter().any(|d| d.value < 0.0);
        if has_negative {
            draw_c.line(Line {
                color: Some(self.x_axis.stroke_color),
                stroke_width: self.x_axis.stroke_width.unwrap_or(1.0),
                left: 0.0,
                top: zero_y,
                right: axis_width,
                bottom: zero_y,
                ..Default::default()
            });
        }

        let mut css = String::new();
        if let Some(ref anim) = self.animation {
            let easing = anim.safe_easing();
            css.push_str(&format!(
                "@keyframes bar-grow{{from{{transform:scaleY(0)}}to{{transform:scaleY(1)}}}} \
                 @keyframes waterfall-fade{{from{{opacity:0}}to{{opacity:1}}}} \
                 .bar-anim{{transform-box:fill-box;animation:bar-grow {}ms {} both}} \
                 .waterfall-fade{{animation:waterfall-fade {}ms {} both}} {REDUCED_MOTION_STYLE}",
                anim.duration, easing, anim.duration, easing,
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
    use super::{WaterfallChart, WaterfallData};

    fn make_data() -> (Vec<WaterfallData>, Vec<String>) {
        let data = vec![
            (900.0, false).into(),
            (345.0, false).into(),
            (393.0, false).into(),
            (-108.0, false).into(),
            (-154.0, false).into(),
            (135.0, false).into(),
            (-333.0, false).into(),
            (548.0, false).into(),
            (0.0, true).into(), // auto-total
        ];
        let labels = vec![
            "Initial".to_string(),
            "Product Revenue".to_string(),
            "Service Revenue".to_string(),
            "Purchases".to_string(),
            "Marketing".to_string(),
            "Other Income".to_string(),
            "Payroll".to_string(),
            "Other Expenses".to_string(),
            "Profit".to_string(),
        ];
        (data, labels)
    }

    #[test]
    fn waterfall_chart_basic() {
        let (data, labels) = make_data();
        let chart = WaterfallChart::new(data, labels);
        assert_snapshot!("waterfall_chart/basic.svg", chart.svg().unwrap());
    }

    #[test]
    fn waterfall_chart_basic_json() {
        let chart = WaterfallChart::from_json(
            r#"{
                "title_text": "Waterfall Chart",
                "x_axis_data": ["Initial","Revenue","Services","Purchases","Marketing","Profit"],
                "data": [
                    [900, false],
                    [345, false],
                    [393, false],
                    [-108, false],
                    [-154, false],
                    [0, true]
                ]
            }"#,
        )
        .unwrap();
        assert_snapshot!("waterfall_chart/basic_json.svg", chart.svg().unwrap());
    }
}
