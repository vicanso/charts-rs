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
use super::theme::{get_default_theme_name, get_theme};
use super::util::*;
use crate::charts::measure_text_width_family;

/// A funnel chart for stage conversion data.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FunnelChart {
    /// The shared chart options (size, series, title/legend, axes); exposed
    /// directly on the chart through `Deref`, e.g. `chart.title.text`.
    pub base: ChartBase,

    y_axis_configs: Vec<YAxisConfig>,

    /// Label position: `"inside"`, `"left"`, or `"right"` (default).
    pub series_label_position: Option<String>,

    // ── Funnel-specific fields ────────────────────────────────────────────────
    /// Vertical gap between trapezoids in pixels (default: 2).
    pub funnel_gap: f32,

    /// Horizontal alignment of all trapezoids (default: `Center`).
    pub funnel_align: Align,

    /// If `true`, smallest value at top; if `false` (default), largest at top.
    pub sort_ascending: bool,

    /// Minimum trapezoid width for the narrowest end, in pixels (default: 20).
    pub min_width: f32,
}

impl std::ops::Deref for FunnelChart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}
impl std::ops::DerefMut for FunnelChart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

codec::define_object_spec! {
    pub(crate) static SPEC: ObjectSpec<FunnelChart> {
        doc_section: "",
        finish: |t, _, _| t.fill_default(),
        fields: [
            "funnel_gap" => ValueShape::Number, default = DefaultMeta::Int(2), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.funnel_gap = n; } },
            "min_width" => ValueShape::Number, default = DefaultMeta::Int(20), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.min_width = n; } },
            "sort_ascending" => ValueShape::Bool, default = DefaultMeta::Bool(false), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.sort_ascending = b; } },
            "series_label_position" => ValueShape::Enum(&["inside", "left", "right"]), default = DefaultMeta::Str("right"), essential = EssentialMask::bit(ChartId::Funnel)
                => |t, v, _| { t.series_label_position = scalars::parse_enum_string(&["inside", "left", "right"], v); },
            "funnel_align" => ValueShape::Enum(scalars::ALIGN_VALUES), default = DefaultMeta::Str("center"), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(a) = scalars::parse_align(v) { t.funnel_align = a; } },
        ]
    }
}

impl codec::CoreChartCodec for FunnelChart {
    const SPEC: &'static ObjectSpec<Self> = &SPEC;
    fn base_and_y_axis_mut(&mut self) -> (&mut ChartBase, &mut Vec<YAxisConfig>) {
        (&mut self.base, &mut self.y_axis_configs)
    }
}

impl FunnelChart {
    fn fill_default(&mut self) {
        if !self.funnel_gap.is_finite() || self.funnel_gap <= 0.0 {
            self.funnel_gap = 2.0;
        }
        if !self.min_width.is_finite() || self.min_width <= 0.0 {
            self.min_width = 20.0;
        }
        // default label position
        if self.series_label_position.is_none() {
            self.series_label_position = Some("right".to_string());
        }
    }

    /// Creates a funnel chart with default theme.
    pub fn new(series_list: Vec<Series>) -> FunnelChart {
        FunnelChart::new_with_theme(series_list, &get_default_theme_name())
    }

    /// Creates a funnel chart with a custom theme.
    pub fn new_with_theme(series_list: Vec<Series>, theme: &str) -> FunnelChart {
        let mut c = FunnelChart {
            ..Default::default()
        };
        c.series_list = series_list;
        c.base.fill_theme(get_theme(theme), &mut c.y_axis_configs);
        c.fill_default();
        c
    }

    /// Creates a funnel chart from a JSON string.
    pub fn from_json(json: &str) -> canvas::Result<FunnelChart> {
        let value: serde_json::Value = serde_json::from_str(json)?;
        Self::from_value_checked(&value, false)
    }
    #[allow(dead_code)]
    pub(crate) fn from_value(value: &serde_json::Value) -> canvas::Result<FunnelChart> {
        Self::from_value_checked(value, false)
    }
    pub(crate) fn from_value_checked(
        value: &serde_json::Value,
        _prevalidated: bool,
    ) -> canvas::Result<FunnelChart> {
        codec::decode_core(value, &[&codec::shared::ENVELOPE_META])
    }

    /// Renders the funnel chart to an SVG string.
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
        if self.series_list.is_empty() {
            return Err(canvas::Error::Params {
                message: "series_list is empty".to_string(),
            });
        }

        let mut c = self.new_canvas();
        let axis_top = self.render_header(&mut c);

        if axis_top > 0.0 {
            c = c.child(Box {
                top: axis_top,
                ..Default::default()
            });
        }

        let funnel_width = c.width();
        let funnel_height = c.height();
        if funnel_width <= 0.0 || funnel_height <= 0.0 {
            return Ok(c);
        }

        // ── Collect & sort series ─────────────────────────────────────────────
        // Tuple: (color_index, value, name).
        let mut stages: Vec<(usize, f32, String)> = self
            .series_list
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let sum: f64 = s
                    .iter_values()
                    .filter(|&v| v != NIL_VALUE && v.is_finite())
                    .map(|v| f64::from(v.max(0.0)))
                    .sum();
                let val = sum.min(f64::from(f32::MAX)) as f32;
                (s.index.unwrap_or(i), val, s.name.clone())
            })
            .collect();

        if self.sort_ascending {
            stages.sort_by(|a, b| a.1.total_cmp(&b.1));
        } else {
            stages.sort_by(|a, b| b.1.total_cmp(&a.1));
        }

        let max_val = stages.iter().map(|(_, v, _)| *v).fold(0.0_f32, f32::max);
        if !max_val.is_finite() || max_val <= 0.0 {
            return Ok(c);
        }
        let total: f64 = stages.iter().map(|(_, v, _)| f64::from(*v)).sum();

        let n = stages.len();
        let gap = if n > 1 {
            self.funnel_gap.clamp(0.0, funnel_height / (n as f32 - 1.0))
        } else {
            0.0
        };
        let stage_h = ((funnel_height - (n as f32 - 1.0) * gap) / n as f32).max(0.0);
        let min_w = self.min_width.clamp(0.0, funnel_width);

        let label_pos = self.series_label_position.as_deref().unwrap_or("right");
        let label_font_size = self.series.label.font.size;
        let label_color = self.series.label.font.color;
        let mut formatter = self.series.label.formatter.clone();
        if formatter.is_empty() {
            formatter = "{a}: {c}".to_string();
        }
        let anim_class = self.animation.as_ref().map(|_| "funnel-anim".to_string());
        let show_css_tip = self.tooltip.show && !self.tooltip.title_only;

        for (stage_idx, (color_idx, val, name)) in stages.iter().enumerate() {
            let top_w = ((f64::from(*val) / f64::from(max_val)) * f64::from(funnel_width)) as f32;
            // bottom width = next stage's width (or min_width for last stage)
            let bot_w = if stage_idx + 1 < n {
                let next_val = stages[stage_idx + 1].1;
                (((f64::from(next_val) / f64::from(max_val)) * f64::from(funnel_width)) as f32)
                    .max(min_w)
            } else {
                min_w
            };

            let y_top = stage_idx as f32 * (stage_h + gap);
            let y_bot = y_top + stage_h;

            // horizontal offset per alignment
            let (x_left_top, x_left_bot) = match self.funnel_align {
                Align::Left => (0.0, 0.0),
                Align::Right => (funnel_width - top_w, funnel_width - bot_w),
                _ => ((funnel_width - top_w) / 2.0, (funnel_width - bot_w) / 2.0),
            };
            let x_right_top = x_left_top + top_w;
            let x_right_bot = x_left_bot + bot_w;

            let color = get_color(&self.series.colors, *color_idx);
            let percentage = if total > 0.0 {
                (f64::from(*val) / total) as f32
            } else {
                0.0
            };

            let tooltip_text = self.tooltip.show.then(|| {
                LabelOption {
                    series_name: name.clone(),
                    value: *val,
                    percentage,
                    formatter: "{a}: {c} ({d})".to_string(),
                    ..Default::default()
                }
                .format()
            });
            let mut class = anim_class.clone();
            if show_css_tip {
                class = Some(match class {
                    Some(c) => format!("{c} ct-trigger"),
                    None => "ct-trigger".to_string(),
                });
            }
            let anim_style = self.animation.as_ref().map(|a| a.delay_style(stage_idx));
            c.polygon(Polygon {
                color: Some(color),
                fill: Some(color),
                points: vec![
                    (x_left_top, y_top).into(),
                    (x_right_top, y_top).into(),
                    (x_right_bot, y_bot).into(),
                    (x_left_bot, y_bot).into(),
                ],
                class,
                style: anim_style.clone(),
                title: tooltip_text.clone(),
                dataset: vec![
                    ("series".to_string(), name.clone()),
                    ("value".to_string(), format_float(*val)),
                    ("percentage".to_string(), format_float(percentage * 100.0)),
                ],
                ..Default::default()
            });

            let mid_y = (y_top + y_bot) / 2.0;
            // Hidden hover label right after the shape (adjacent-sibling reveal).
            if show_css_tip && let Some(text) = tooltip_text {
                c.text(Text {
                    text,
                    class: Some("ct-tip".to_string()),
                    font_weight: self.tooltip.font.weight.clone(),
                    font_family: Some(self.font_family.clone()),
                    font_color: Some(self.tooltip_font_color(label_color)),
                    font_size: Some(self.tooltip_font_size(label_font_size)),
                    x: Some((x_left_top + x_right_top) / 2.0),
                    y: Some(mid_y),
                    text_anchor: Some("middle".to_string()),
                    dominant_baseline: Some("central".to_string()),
                    ..Default::default()
                });
            }

            let label_option = LabelOption {
                series_name: name.clone(),
                value: *val,
                percentage,
                formatter: formatter.clone(),
                ..Default::default()
            };
            let label_text = label_option.format();

            match label_pos {
                "inside" => {
                    // Center text inside the trapezoid
                    let mid_x = (x_left_top + x_right_top) / 2.0;
                    let mut text_x = mid_x;
                    let mut text_w = 0.0;
                    if let Ok(b) =
                        measure_text_width_family(&self.font_family, label_font_size, &label_text)
                    {
                        text_w = b.width();
                        text_x -= text_w / 2.0;
                    }
                    // Use contrasting text when the label fits inside the slice;
                    // narrow bottom slices whose text spills onto the canvas keep label_color.
                    let mid_w = (top_w + bot_w) / 2.0;
                    let inside_color = if text_w <= mid_w {
                        if color.is_light() {
                            Color {
                                r: 30,
                                g: 30,
                                b: 30,
                                a: 255,
                            }
                        } else {
                            Color::white()
                        }
                    } else {
                        label_color
                    };
                    c.text(Text {
                        text: label_text,
                        font_family: Some(self.font_family.clone()),
                        font_color: Some(inside_color),
                        font_size: Some(label_font_size),
                        font_weight: self.series.label.font.weight.clone(),
                        dominant_baseline: Some("central".to_string()),
                        x: Some(text_x),
                        y: Some(mid_y),
                        class: anim_class.clone(),
                        style: anim_style,
                        ..Default::default()
                    });
                }
                "left" => {
                    let x_edge = x_left_top.min(x_left_bot) - 5.0;
                    let mut text_x = x_edge;
                    if let Ok(b) =
                        measure_text_width_family(&self.font_family, label_font_size, &label_text)
                    {
                        text_x -= b.width();
                    }
                    c.text(Text {
                        text: label_text,
                        font_family: Some(self.font_family.clone()),
                        font_color: Some(label_color),
                        font_size: Some(label_font_size),
                        font_weight: self.series.label.font.weight.clone(),
                        dominant_baseline: Some("central".to_string()),
                        x: Some(text_x.max(0.0)),
                        y: Some(mid_y),
                        class: anim_class.clone(),
                        style: anim_style,
                        ..Default::default()
                    });
                }
                _ => {
                    // "right" (default): to the right of the widest edge, pulled
                    // back so the text ends inside the canvas. The widest stage
                    // is as wide as the funnel, so the unclamped position always
                    // falls outside it.
                    let x_edge = x_right_top.max(x_right_bot) + 5.0;
                    let mut text_x = x_edge;
                    if let Ok(b) =
                        measure_text_width_family(&self.font_family, label_font_size, &label_text)
                    {
                        text_x = text_x.min(funnel_width - b.width());
                    }
                    c.text(Text {
                        text: label_text,
                        font_family: Some(self.font_family.clone()),
                        font_color: Some(label_color),
                        font_size: Some(label_font_size),
                        font_weight: self.series.label.font.weight.clone(),
                        dominant_baseline: Some("central".to_string()),
                        x: Some(text_x.max(0.0)),
                        y: Some(mid_y),
                        class: anim_class.clone(),
                        style: anim_style,
                        ..Default::default()
                    });
                }
            }
        }

        let mut css = String::new();
        if let Some(ref anim) = self.animation {
            css.push_str(&format!(
                "@keyframes funnel-fade{{from{{opacity:0}}to{{opacity:1}}}} \
                 .funnel-anim{{animation:funnel-fade {}ms {} both}} {}",
                anim.duration,
                anim.safe_easing(),
                REDUCED_MOTION_STYLE,
            ));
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
    use super::FunnelChart;
    use crate::Series;

    fn make_series() -> Vec<Series> {
        vec![
            ("Impression", vec![60000.0]).into(),
            ("Click", vec![40000.0]).into(),
            ("Inquiry", vec![20000.0]).into(),
            ("Order", vec![8000.0]).into(),
            ("Re-order", vec![2000.0]).into(),
        ]
    }

    #[test]
    fn funnel_chart_basic() {
        let chart = FunnelChart::new(make_series());
        assert_snapshot!("funnel_chart/basic.svg", chart.svg().unwrap());
    }

    #[test]
    fn funnel_chart_inside_label() {
        let mut chart = FunnelChart::new(make_series());
        chart.title.text = "Conversion Funnel".to_string();
        chart.series_label_position = Some("inside".to_string());
        assert_snapshot!("funnel_chart/inside_label.svg", chart.svg().unwrap());
    }

    #[test]
    fn funnel_chart_basic_json() {
        let chart = FunnelChart::from_json(
            r##"{
                "title_text": "Funnel Chart",
                "series_label_position": "inside",
                "funnel_gap": 4,
                "series_list": [
                    {"name": "Impression", "data": [60000]},
                    {"name": "Click",      "data": [40000]},
                    {"name": "Inquiry",    "data": [20000]},
                    {"name": "Order",      "data": [8000]},
                    {"name": "Re-order",   "data": [2000]}
                ]
            }"##,
        )
        .unwrap();
        assert_snapshot!("funnel_chart/basic_json.svg", chart.svg().unwrap());
    }

    #[test]
    fn funnel_chart_animation() {
        let mut chart = FunnelChart::new(make_series());
        chart.animation = Some(super::AnimationConfig {
            duration: 800,
            easing: "ease-in".to_string(),
            delay: 0,
        });
        let svg = chart.svg().unwrap();
        assert!(
            svg.contains("funnel-fade"),
            "missing @keyframes funnel-fade"
        );
        assert!(
            svg.contains(r#"class="funnel-anim""#),
            "missing class on trapezoid"
        );
        assert!(svg.contains("800ms ease-in"), "missing duration/easing");
    }

    #[test]
    fn funnel_inside_label_contrasts_with_slice_fill() {
        let chart = FunnelChart::from_json(
            r##"{
                "theme": "grafana",
                "legend_show": false,
                "series_label_position": "inside",
                "series_list": [
                    {"name": "WideLight", "data": [100000]},
                    {"name": "WideDark", "data": [90000]},
                    {"name": "TinyOverflowingStageName", "data": [1000]}
                ],
                "series_colors": ["#EAB839", "#1F78C1", "#7EB26D"]
            }"##,
        )
        .unwrap();
        let svg = chart.svg().unwrap();
        assert!(
            svg.contains("fill=\"#1E1E1E\">WideLight: 100000"),
            "light slice inside text should be dark: {svg}"
        );
        assert!(
            svg.contains("fill=\"#FFF\">WideDark: 90000"),
            "dark slice inside text should be white: {svg}"
        );
        // Grafana label color is #D8D9DA; narrow overflowing label stays in theme color.
        assert!(
            svg.contains("fill=\"#D8D9DA\">TinyOverflowingStageName: 1000"),
            "overflowing narrow slice should keep theme label color: {svg}"
        );
    }
}
