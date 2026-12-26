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

/// One radar axis: its name and the values at the center and the rim.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RadarIndicator {
    /// Name of the indicator axis.
    pub name: String,
    /// Value at the center of this axis. A value below it is drawn at the
    /// center. Default 0, so an axis that only sets `max` is unchanged.
    pub min: f32,
    /// Value at the outer end of this axis. Raised to the largest finite
    /// value of the data when that is larger.
    pub max: f32,
}
impl From<(&str, f32)> for RadarIndicator {
    fn from(val: (&str, f32)) -> Self {
        RadarIndicator {
            name: val.0.to_string(),
            max: val.1,
            min: 0.0,
        }
    }
}

/// The web of a radar chart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RadarShape {
    /// Concentric polygons, one side per indicator.
    #[default]
    Polygon,
    /// Concentric circles. The spokes stay straight lines.
    Circle,
}

codec::define_object_spec! {
    static INDICATOR_SPEC: ObjectSpec<RadarIndicator> {
        doc_section: "indicators",
        fields: [
            "name" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.name = s; } },
            "min" => ValueShape::Number, default = DefaultMeta::Int(0), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.min = n; } },
            "max" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.max = n; } },
        ]
    }
}

codec::define_object_spec! {
    pub(crate) static SPEC: ObjectSpec<RadarChart> {
        doc_section: "",
        finish: |t, obj, ctx| {
            if obj.get("series_fill").is_none() {
                t.series.fill = true;
            }
            if obj.get("series_symbol").is_none() && ctx.light_theme().series.symbol.is_none() {
                t.series.symbol = None;
            }
        },
        fields: [
            "indicators" => ValueShape::ArrayOf(&INDICATOR_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Radar)
                => |t, v, ctx| {
                    if let Some(items) = codec::evaluate_array_of(&INDICATOR_SPEC, RadarIndicator::default, v, ctx) {
                        t.indicators = items.into_iter().filter(|i| !i.name.is_empty()).collect();
                    }
                },
            "split_number" => ValueShape::Count, default = DefaultMeta::Int(5), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_usize(v) { t.split_number = n; } },
            "shape" => ValueShape::Enum(&["polygon", "circle"]), default = DefaultMeta::Str("polygon"), essential = EssentialMask::bit(ChartId::Radar)
                => |t, v, _| {
                    if v.as_str().is_some_and(|s| s.eq_ignore_ascii_case("circle")) {
                        t.shape = RadarShape::Circle;
                    }
                },
        ]
    }
}

impl codec::CoreChartCodec for RadarChart {
    const SPEC: &'static ObjectSpec<Self> = &SPEC;
    fn base_and_y_axis_mut(&mut self) -> (&mut ChartBase, &mut Vec<YAxisConfig>) {
        (&mut self.base, &mut self.y_axis_configs)
    }
}

/// A radar chart plotting each series against a ring of indicators.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RadarChart {
    /// The shared chart options (size, series, title/legend, axes); exposed
    /// directly on the chart through `Deref`, e.g. `chart.title.text`.
    pub base: ChartBase,
    // x axis

    // y axis
    /// Y axis configurations; one per axis, up to two.
    pub y_axis_configs: Vec<YAxisConfig>,

    // grid

    // series

    // indicators
    /// The indicator axes of the radar.
    pub indicators: Vec<RadarIndicator>,
    /// Number of concentric rings of the web; 0 means the default of 5.
    pub split_number: usize,
    /// `polygon` (the default) or `circle`.
    pub shape: RadarShape,
    /// When `true`, shifts the vertical center so the actual polygon + axis
    /// label bounding box is vertically centered (compensating for odd-sided
    /// polygons like pentagons whose bottom edge is closer than `r`).
    /// Default: false.
    pub visual_center: bool,
}

impl std::ops::Deref for RadarChart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}
impl std::ops::DerefMut for RadarChart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

impl RadarChart {
    /// Creates a radar chart from json.
    pub fn from_json(data: &str) -> canvas::Result<RadarChart> {
        let value: serde_json::Value = serde_json::from_str(data)?;
        Self::from_value_checked(&value, false)
    }
    #[allow(dead_code)]
    pub(crate) fn from_value(value: &serde_json::Value) -> canvas::Result<RadarChart> {
        Self::from_value_checked(value, false)
    }
    pub(crate) fn from_value_checked(
        data: &serde_json::Value,
        _prevalidated: bool,
    ) -> canvas::Result<RadarChart> {
        codec::decode_core(data, &[&codec::shared::ENVELOPE_META])
    }
    #[cfg_attr(not(feature = "mermaid"), allow(dead_code))]
    pub(crate) fn new_with_resolved_theme(
        series_list: Vec<Series>,
        indicators: Vec<RadarIndicator>,
        theme: std::sync::Arc<super::theme::Theme>,
    ) -> RadarChart {
        let mut r = RadarChart {
            indicators,
            ..Default::default()
        };
        r.series_list = series_list;
        let theme_symbol = theme.series.symbol.clone();
        r.base.fill_theme(theme, &mut r.y_axis_configs);
        r.series.fill = true;
        if theme_symbol.is_none() {
            r.series.symbol = None;
        }
        r
    }
    /// Creates a radar chart with custom theme.
    pub fn new_with_theme(
        series_list: Vec<Series>,
        indicators: Vec<RadarIndicator>,
        theme: &str,
    ) -> RadarChart {
        Self::new_with_resolved_theme(series_list, indicators, get_theme(theme))
    }
    /// Creates a radar chart with default theme.
    pub fn new(series_list: Vec<Series>, indicators: Vec<RadarIndicator>) -> RadarChart {
        RadarChart::new_with_theme(series_list, indicators, &get_default_theme_name())
    }
    /// Converts bar chart to svg.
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
        if self.indicators.len() < 3 {
            return Err(canvas::Error::Params {
                message: "The count of indicator should be >= 3".to_string(),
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

        let mut max_values: Vec<f32> = vec![0.0; self.indicators.len()];
        for series in self.series_list.iter() {
            for (index, item) in series.iter_values().enumerate() {
                // A missing point is `NIL_VALUE` and must not become the max.
                if index < max_values.len() && item != NIL_VALUE && item > max_values[index] {
                    max_values[index] = item
                }
            }
        }

        let mut indicators = self.indicators.clone();
        for (index, item) in indicators.iter_mut().enumerate() {
            if item.max < max_values[index] {
                item.max = max_values[index];
            }
        }

        let offset = 40.0;
        // The web fits the shorter side so its labels stay inside a canvas
        // that is taller than wide.
        let r = (c.width().min(c.height()) / 2.0 - offset).max(1.0);
        let angle = 360.0 / indicators.len() as f32;
        let cx = c.width() / 2.0;
        let cy = if self.visual_center {
            let label_h = self.series.label.font.size.max(12.0);
            let (mut min_dy, mut max_dy) = if self.shape == RadarShape::Circle {
                (-r, r)
            } else {
                (f32::INFINITY, f32::NEG_INFINITY)
            };
            for index in 0..indicators.len() {
                let current_angle = angle * index as f32;
                let dy = get_pie_point(0.0, 0.0, r, current_angle).y;
                min_dy = min_dy.min(dy);
                max_dy = max_dy.max(dy);
                if current_angle < 10.0 || (360.0 - current_angle) < 10.0 {
                    min_dy = min_dy.min(dy - 5.0 - label_h);
                } else if (current_angle - 180.0).abs() < 10.0 {
                    max_dy = max_dy.max(dy + label_h);
                } else if dy > 0.0 {
                    max_dy = max_dy.max(dy + label_h * 0.5);
                }
            }
            if min_dy.is_finite() && max_dy.is_finite() {
                c.height() / 2.0 - (min_dy + max_dy) / 2.0
            } else {
                c.height() / 2.0
            }
        } else {
            c.height() / 2.0
        };
        let round_count = if self.split_number == 0 {
            5
        } else {
            self.split_number
        };
        for i in 1..=round_count {
            let ir = r / round_count as f32 * i as f32;
            if self.shape == RadarShape::Circle {
                c.circle(Circle {
                    stroke_color: Some(self.grid.stroke_color),
                    stroke_width: self.grid.stroke_width,
                    stroke_dash_array: self.grid.stroke_dash_array.clone(),
                    cx,
                    cy,
                    r: ir,
                    ..Default::default()
                });
            } else {
                let mut points = vec![];
                for index in 0..indicators.len() {
                    points.push(get_pie_point(cx, cy, ir, angle * index as f32));
                }
                c.straight_line(StraightLine {
                    color: Some(self.grid.stroke_color),
                    points,
                    stroke_width: self.grid.stroke_width,
                    stroke_dash_array: self.grid.stroke_dash_array.clone(),
                    symbol: None,
                    close: true,
                    ..Default::default()
                });
            }
        }
        for (index, item) in indicators.iter().enumerate() {
            let current_angle = angle * index as f32;
            let p = get_pie_point(cx, cy, r, current_angle);
            let mut x = p.x;
            let mut y = p.y;
            let x_offset = 3.0;
            if let Ok(measurement) = measure_text_width_family(
                &self.font_family,
                self.series.label.font.size,
                &item.name,
            ) {
                if current_angle < 10.0 || (360.0 - current_angle) < 10.0 {
                    y -= 5.0;
                } else if (current_angle - 180.0).abs() < 10.0 {
                    y += measurement.height();
                } else if p.y > cy {
                    let x_angle = if current_angle <= 180.0 {
                        current_angle - 90.0
                    } else {
                        270.0 - current_angle
                    };
                    let y_offset = (x_angle / 180.0).cos() * (measurement.height() / 2.0);
                    y += y_offset;
                }

                if current_angle == 0.0 || current_angle == 180.0 {
                    x -= measurement.width() / 2.0;
                } else if current_angle < 180.0 {
                    x += x_offset;
                } else {
                    x -= measurement.width() + x_offset;
                }
            }
            c.text(Text {
                text: item.name.clone(),
                font_size: Some(self.series.label.font.size),
                font_family: Some(self.font_family.clone()),
                font_color: Some(self.series.label.font.color),
                x: Some(x),
                y: Some(y),
                ..Default::default()
            });
            c.child(Box::default()).line(Line {
                color: Some(self.grid.stroke_color),
                stroke_width: self.grid.stroke_width,
                stroke_dash_array: self.grid.stroke_dash_array.clone(),
                left: p.x,
                top: p.y,
                right: cx,
                bottom: cy,
                ..Default::default()
            });
        }

        let emit_hits = self.tooltip.show || self.tooltip.title_only;
        let emit_css_tips = self.tooltip.show && !self.tooltip.title_only;
        let mut label_positions = vec![];
        let mut hit_points = vec![];
        for (index, series) in self.series_list.iter().enumerate() {
            let color = get_color(&self.series.colors, series.index.unwrap_or(index));
            let mut points = vec![];
            for (i, (item, value)) in indicators.iter().zip(series.iter_values()).enumerate() {
                let ir = indicator_radius(item.min, item.max, value, r);
                let p = get_pie_point(cx, cy, ir, angle * i as f32);
                if series.label_show {
                    let label = format_series_label(
                        &self.series.label.formatter,
                        value,
                        &series.name,
                        &item.name,
                    );
                    label_positions.push((index, p, label));
                }
                if emit_hits && value.is_finite() && value != NIL_VALUE {
                    let val_str = format_float(value);
                    let tip = if series.name.is_empty() {
                        format!("{}: {val_str}", item.name)
                    } else {
                        format!("{} ({}): {val_str}", series.name, item.name)
                    };
                    let dataset = vec![
                        ("series".to_string(), series.name.clone()),
                        ("indicator".to_string(), item.name.clone()),
                        ("value".to_string(), val_str),
                    ];
                    hit_points.push((index, p, tip, dataset));
                }
                points.push(p);
            }
            let fill = if series.fill.unwrap_or(self.series.fill) {
                Some(color.with_alpha(self.fill_alpha(50)))
            } else {
                None
            };
            // A series symbol wins, then the chart-wide one. `Symbol::None`
            // draws nothing. With neither set, each vertex keeps the circle
            // of radius 2 the radar has always drawn.
            let symbol = series
                .symbol
                .clone()
                .or_else(|| self.series.symbol.clone())
                .unwrap_or(Symbol::Circle(2.0, None));
            c.straight_line(StraightLine {
                color: Some(color),
                fill,
                points,
                stroke_width: self.series.stroke_width,
                symbol: Some(symbol),
                stroke_dash_array: series.stroke_dash_array.clone(),
                close: true,
                class: self.animation.as_ref().map(|_| "radar-anim".to_string()),
                style: self.animation.as_ref().map(|a| a.delay_style(index)),
                ..Default::default()
            });
        }
        for (series_idx, point, text) in label_positions {
            let mut dx = None;
            if let Ok(value) =
                measure_text_width_family(&self.font_family, self.series.label.font.size, &text)
            {
                dx = Some(-value.width() / 2.0);
            }
            c.text(Text {
                text,
                dy: Some(-8.0),
                dx,
                font_family: Some(self.font_family.clone()),
                font_color: Some(self.series.label.font.color),
                font_size: Some(self.series.label.font.size),
                font_weight: self.series.label.font.weight.clone(),
                x: Some(point.x),
                y: Some(point.y),
                class: self.animation.as_ref().map(|_| "radar-anim".to_string()),
                style: self.animation.as_ref().map(|a| a.delay_style(series_idx)),
                ..Default::default()
            });
        }
        for (series_idx, p, tip, dataset) in hit_points {
            let class = match (self.animation.is_some(), emit_css_tips) {
                (true, true) => Some("radar-anim ct-trigger".to_string()),
                (true, false) => Some("radar-anim".to_string()),
                (false, true) => Some("ct-trigger".to_string()),
                (false, false) => None,
            };
            let style = self.animation.as_ref().map(|a| a.delay_style(series_idx));
            c.circle(Circle {
                cx: p.x,
                cy: p.y,
                r: 5.0,
                fill: Some(Color::transparent()),
                stroke_width: 0.0,
                class,
                style,
                title: Some(tip.clone()),
                dataset,
                ..Default::default()
            });
            if emit_css_tips {
                c.text_unmeasured(Text {
                    text: tip,
                    class: Some("ct-tip".to_string()),
                    x: Some(p.x),
                    y: Some(p.y),
                    dy: Some(-8.0),
                    text_anchor: Some("middle".to_string()),
                    font_family: Some(self.font_family.clone()),
                    font_color: Some(self.tooltip_font_color(self.series.label.font.color)),
                    font_size: Some(self.tooltip_font_size(self.series.label.font.size)),
                    font_weight: self.tooltip.font.weight.clone(),
                    ..Default::default()
                });
            }
        }

        let mut css = String::new();
        if let Some(ref anim) = self.animation {
            css.push_str(&format!(
                "@keyframes radar-in{{from{{opacity:0}}to{{opacity:1}}}}\
                 .radar-anim{{animation:radar-in {}ms {} both}}{}",
                anim.duration,
                anim.safe_easing(),
                REDUCED_MOTION_STYLE,
            ));
        }
        if emit_css_tips {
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

/// Radius of one value. The center is `min` and the rim is `max`. A missing
/// value, a range that does not open upwards, or a value below `min` sits at
/// the center; a value above `max` sits on the rim.
fn indicator_radius(min: f32, max: f32, value: f32, radius: f32) -> f32 {
    if !min.is_finite() || !max.is_finite() || !value.is_finite() || value == NIL_VALUE {
        return 0.0;
    }
    let span = f64::from(max) - f64::from(min);
    if !span.is_finite() || span <= 0.0 {
        0.0
    } else {
        (((f64::from(value) - f64::from(min)) / span).clamp(0.0, 1.0) as f32) * radius
    }
}

#[cfg(test)]
mod tests {
    use super::RadarChart;
    use crate::Series;

    #[test]
    fn radar_basic() {
        let radar_chart = RadarChart::new(
            vec![
                (
                    "Allocated Budget",
                    vec![4200.0, 3000.0, 20000.0, 35000.0, 50000.0, 18000.0],
                )
                    .into(),
                (
                    "Actual Spending",
                    vec![5000.0, 14000.0, 28000.0, 26000.0, 42000.0, 21000.0],
                )
                    .into(),
            ],
            vec![
                ("Sales", 6500.0).into(),
                ("Administration", 16000.0).into(),
                ("Information Technology", 30000.0).into(),
                ("Customer Support", 38000.0).into(),
                ("Development", 52000.0).into(),
                ("Marketing", 25000.0).into(),
            ],
        );
        assert_snapshot!("radar_chart/basic.svg", radar_chart.svg().unwrap());
    }

    #[test]
    fn radar_seven_basic() {
        let radar_chart = RadarChart::new(
            vec![
                Series::new(
                    "Allocated Budget".to_string(),
                    vec![4200.0, 3000.0, 20000.0, 35000.0, 50000.0, 18000.0, 9000.0],
                ),
                Series::new(
                    "Actual Spending".to_string(),
                    vec![5000.0, 14000.0, 28000.0, 26000.0, 42000.0, 21000.0, 7000.0],
                ),
            ],
            vec![
                ("Sales", 6500.0).into(),
                ("Administration", 16000.0).into(),
                ("Information Technology", 30000.0).into(),
                ("Customer Support", 38000.0).into(),
                ("Development", 52000.0).into(),
                ("Marketing", 25000.0).into(),
                ("Online", 10000.0).into(),
            ],
        );

        assert_snapshot!("radar_chart/seven_points.svg", radar_chart.svg().unwrap());
    }

    #[test]
    fn radar_five_points() {
        let radar_chart = RadarChart::new(
            vec![
                Series::new(
                    "Allocated Budget".to_string(),
                    vec![4200.0, 3000.0, 20000.0, 35000.0, 50000.0],
                ),
                Series::new(
                    "Actual Spending".to_string(),
                    vec![5000.0, 14000.0, 28000.0, 26000.0, 42000.0],
                ),
            ],
            vec![
                ("Sales", 6500.0).into(),
                ("Administration", 16000.0).into(),
                ("Information Technology", 30000.0).into(),
                ("Customer Support", 38000.0).into(),
                ("Development", 52000.0).into(),
            ],
        );

        assert_snapshot!("radar_chart/five_points.svg", radar_chart.svg().unwrap());
    }

    #[test]
    fn radar_four_points() {
        let radar_chart = RadarChart::new(
            vec![
                Series::new(
                    "Allocated Budget".to_string(),
                    vec![4200.0, 3000.0, 20000.0, 35000.0],
                ),
                Series::new(
                    "Actual Spending".to_string(),
                    vec![5000.0, 14000.0, 28000.0, 26000.0],
                ),
            ],
            vec![
                ("Sales", 6500.0).into(),
                ("Administration", 16000.0).into(),
                ("Information Technology", 30000.0).into(),
                ("Customer Support", 38000.0).into(),
            ],
        );

        assert_snapshot!("radar_chart/four_points.svg", radar_chart.svg().unwrap());
    }

    #[test]
    fn radar_three_points() {
        let mut radar_chart = RadarChart::new(
            vec![
                Series::new(
                    "Allocated Budget".to_string(),
                    vec![4200.0, 3000.0, 20000.0],
                ),
                Series::new(
                    "Actual Spending".to_string(),
                    vec![5000.0, 14000.0, 28000.0],
                ),
            ],
            vec![
                ("Sales", 6500.0).into(),
                ("Administration", 16000.0).into(),
                ("Information Technology", 30000.0).into(),
            ],
        );
        radar_chart.series_list[0].label_show = true;

        assert_snapshot!("radar_chart/three_points.svg", radar_chart.svg().unwrap());
    }

    // A missing point (`f32::MIN` / `NIL_VALUE`) must collapse to the center
    // rather than leaking the sentinel into the polygon as a huge coordinate.
    #[test]
    fn radar_missing_point_no_overflow() {
        let radar_chart = RadarChart::new(
            vec![Series::new(
                "A".to_string(),
                vec![f32::MIN, 3000.0, 20000.0],
            )],
            vec![
                ("Sales", 6500.0).into(),
                ("Admin", 16000.0).into(),
                ("IT", 30000.0).into(),
            ],
        );
        let svg = radar_chart.svg().unwrap();
        assert!(!svg.contains("NaN"));
        // Valid coordinates are ≤ 3-4 digits; a run of 7+ digits means the
        // overflowed sentinel leaked into a coordinate.
        let mut run = 0;
        let mut max_run = 0;
        for b in svg.bytes() {
            if b.is_ascii_digit() {
                run += 1;
                max_run = max_run.max(run);
            } else {
                run = 0;
            }
        }
        assert!(max_run < 7, "overflowed radar coordinate leaked into SVG");
    }

    #[test]
    fn circle_web_scales_from_min_and_fill_is_per_series() {
        let chart = RadarChart::from_json(
            r###"{
                "shape": "circle",
                "indicators": [
                    {"name": "Sales", "min": 1000, "max": 6500},
                    {"name": "Administration", "max": 16000},
                    {"name": "Information Technology", "max": 30000},
                    {"name": "Customer Support", "max": 38000},
                    {"name": "Development", "max": 52000}
                ],
                "series_list": [
                    {
                        "name": "Allocated Budget",
                        "data": [4200.0, 3000.0, 20000.0, 35000.0, 50000.0],
                        "label_show": true
                    },
                    {
                        "name": "Actual Spending",
                        "data": [5000.0, 14000.0, 28000.0, 26000.0, 42000.0],
                        "fill": false,
                        "label_show": true
                    }
                ]
            }"###,
        )
        .unwrap();
        assert_eq!(super::RadarShape::Circle, chart.shape);
        assert_eq!(5, chart.indicators.len());
        assert_eq!(1000.0, chart.indicators[0].min);
        assert_eq!(0.0, chart.indicators[1].min);

        let svg = chart.svg().unwrap();
        let grid_circles = |svg: &str| {
            svg.split("<g stroke=\"#E0E6F2\"")
                .nth(1)
                .and_then(|rest| rest.split("</g>").next())
                .map(|g| g.matches("<circle ").count())
                .unwrap_or(0)
        };
        assert_eq!(5, grid_circles(&svg), "{svg}");
        let mut polygon = chart.clone();
        polygon.shape = super::RadarShape::Polygon;
        assert_eq!(0, grid_circles(&polygon.svg().unwrap()));

        // Five axes, so each series polygon has five vertices. Sales starts
        // at 1000 rather than 0, and the outline series is not filled.
        let vertices = |path: &str| {
            let d_start = path.find("d=\"").unwrap() + 3;
            let d = &path[d_start..d_start + path[d_start..].find('"').unwrap()];
            // Count coordinate tokens across M/L/l/H/h/V/v before z.
            let b = d.as_bytes();
            let mut i = 0;
            let mut cmd = b'M';
            let mut count = 0usize;
            let next_num = |i: &mut usize| -> bool {
                while *i < b.len() && (b[*i] == b' ' || b[*i] == b',') {
                    *i += 1;
                }
                if *i >= b.len() || b[*i].is_ascii_alphabetic() {
                    return false;
                }
                if b[*i] == b'-' || b[*i] == b'+' {
                    *i += 1;
                }
                let mut saw_dot = false;
                while *i < b.len() {
                    if b[*i].is_ascii_digit() {
                        *i += 1;
                    } else if b[*i] == b'.' && !saw_dot {
                        saw_dot = true;
                        *i += 1;
                    } else {
                        break;
                    }
                }
                true
            };
            while i < b.len() {
                while i < b.len() && (b[i] == b' ' || b[i] == b',') {
                    i += 1;
                }
                if i >= b.len() {
                    break;
                }
                if b[i].is_ascii_alphabetic() {
                    cmd = b[i];
                    i += 1;
                    if cmd == b'z' || cmd == b'Z' {
                        break;
                    }
                    continue;
                }
                match cmd {
                    b'M' | b'm' | b'L' | b'l' => {
                        if next_num(&mut i) && next_num(&mut i) {
                            count += 1;
                        }
                    }
                    b'H' | b'h' | b'V' | b'v' => {
                        if next_num(&mut i) {
                            count += 1;
                        }
                    }
                    _ => break,
                }
            }
            count
        };
        let groups: Vec<&str> = svg.split("<g stroke-width=\"2\"").skip(1).collect();
        assert_eq!(2, groups.len(), "{svg}");
        let paths: Vec<&str> = svg.split("<path ").skip(1).collect();
        assert_eq!(2, paths.len(), "{svg}");
        assert_eq!(5, vertices(paths[0]), "{}", paths[0]);
        assert!(paths[0].contains("fill-opacity"), "{}", paths[0]);
        assert_eq!(5, vertices(paths[1]), "{}", paths[1]);
        assert!(
            groups[1]
                .split('>')
                .next()
                .unwrap()
                .contains("fill=\"none\""),
            "{}",
            groups[1]
        );
        assert!(!paths[1].contains("fill-opacity"), "{}", paths[1]);
        // Sales is the top spoke. 4200 on a scale from 1000 to 6500 is not
        // the same place as 4200 on a scale from 0.
        let spoke = svg
            .split("<line ")
            .skip(1)
            .map(|tag| &tag[..tag.find('>').unwrap()])
            .find(|line| line.contains("stroke=\"#E0E6F2\""))
            .unwrap();
        let attr = |name: &str| {
            let key = format!("{name}=\"");
            let start = spoke.find(&key).unwrap() + key.len();
            let end = start + spoke[start..].find('"').unwrap();
            spoke[start..end].parse::<f32>().unwrap()
        };
        let (y1, y2) = (attr("y1"), attr("y2"));
        let d0_start = paths[0].find("d=\"").unwrap() + 3;
        let d0 = &paths[0][d0_start..d0_start + paths[0][d0_start..].find('"').unwrap()];
        let after_m = d0.strip_prefix('M').unwrap();
        let coords_end = after_m
            .find(|c: char| c.is_ascii_alphabetic())
            .unwrap_or(after_m.len());
        let vertex_y = after_m[..coords_end]
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse::<f32>()
            .unwrap();
        let ratio = (y2 - vertex_y) / (y2 - y1);
        let expected = (4200.0 - 1000.0) / (6500.0 - 1000.0);
        assert!(
            (ratio - expected).abs() < 0.02,
            "sales vertex ratio {ratio}, expected {expected}"
        );
        for value in [
            "4200", "3000", "20000", "35000", "50000", "5000", "14000", "28000", "26000", "42000",
        ] {
            assert!(svg.contains(&format!(">{value}<")), "missing label {value}");
        }

        let mut unfilled = chart.clone();
        unfilled.series.fill = false;
        let unfilled = unfilled.svg().unwrap();
        let paths: Vec<&str> = unfilled.split("<path ").skip(1).collect();
        assert!(paths[0].contains("fill=\"none\""), "{}", paths[0]);

        assert_eq!(
            0.0,
            super::indicator_radius(0.0, 10.0, super::NIL_VALUE, 40.0)
        );
        assert_eq!(0.0, super::indicator_radius(5.0, 5.0, 5.0, 40.0));
        assert_eq!(20.0, super::indicator_radius(0.0, 10.0, 5.0, 40.0));

        assert_snapshot!("radar_chart/circle.svg", svg);
    }

    #[test]
    fn radar_symbol_and_dash_follow_the_series() {
        let mut chart = RadarChart::new(
            vec![
                ("Filled", vec![1.0, 2.0, 3.0]).into(),
                ("Line", vec![3.0, 2.0, 1.0]).into(),
            ],
            vec![("x", 5.0).into(), ("y", 5.0).into(), ("z", 5.0).into()],
        );
        chart.legend.show = Some(false);
        let plain = chart.svg().unwrap();
        assert_eq!(6, plain.matches("r=\"2\"").count(), "{plain}");

        chart.series.symbol = Some(super::Symbol::None);
        let bare = chart.svg().unwrap();
        assert!(!bare.contains("r=\"2\""), "{bare}");

        chart.series.symbol = None;
        chart.series_list[0].symbol = Some(super::Symbol::Circle(6.0, None));
        chart.series_list[1].symbol = Some(super::Symbol::None);
        chart.series_list[1].stroke_dash_array = Some("4,2".into());
        let svg = chart.svg().unwrap();
        assert_eq!(3, svg.matches("r=\"6\"").count(), "{svg}");
        assert!(!svg.contains("r=\"2\""), "{svg}");
        let paths: Vec<&str> = svg
            .split("<path ")
            .skip(1)
            .filter(|path| path.contains("stroke-width=\"2\""))
            .collect();
        assert_eq!(2, paths.len(), "{svg}");
        assert!(!paths[0].contains("stroke-dasharray"), "{}", paths[0]);
        assert!(
            paths[1].contains("stroke-dasharray=\"4,2\""),
            "{}",
            paths[1]
        );
    }

    #[test]
    fn radar_tooltip_title_only_and_animation() {
        let mut chart = RadarChart::new(
            vec![
                Series::new("A".to_string(), vec![f32::MIN, 3000.0, 20000.0]),
                Series::new("B".to_string(), vec![4000.0, 5000.0, 15000.0]),
            ],
            vec![
                ("Sales", 6500.0).into(),
                ("Admin", 16000.0).into(),
                ("IT", 30000.0).into(),
            ],
        );
        let plain = chart.svg().unwrap();
        assert!(!plain.contains("<title>"));
        assert!(!plain.contains("ct-tip"));
        assert!(!plain.contains("radar-anim"));

        // Normal hover tooltip + animation (missing NIL_VALUE skipped).
        chart.tooltip.show = true;
        chart.animation = Some(Default::default());
        let svg = chart.svg().unwrap();
        assert!(!svg.contains("A (Sales):"), "{svg}");
        assert!(svg.contains("<title>A (Admin): 3000</title>"), "{svg}");
        assert!(svg.contains("<title>B (Sales): 4000</title>"), "{svg}");
        assert!(svg.contains(r#"class="radar-anim ct-trigger""#), "{svg}");
        assert!(svg.contains(r#"class="ct-tip""#), "{svg}");
        assert!(svg.contains(".ct-trigger:hover+.ct-tip"), "{svg}");
        assert!(svg.contains("@keyframes radar-in"), "{svg}");
        assert!(
            svg.contains("@media (prefers-reduced-motion:reduce)"),
            "{svg}"
        );

        // `title_only` emits `<title>` on hit circles without `.ct-trigger`, `.ct-tip`, or `TOOLTIP_STYLE`.
        chart.tooltip.title_only = true;
        let title_only_svg = chart.svg().unwrap();
        assert!(title_only_svg.contains("<title>A (Admin): 3000</title>"));
        assert!(!title_only_svg.contains("ct-trigger"), "{title_only_svg}");
        assert!(!title_only_svg.contains("ct-tip"), "{title_only_svg}");
        assert!(
            !title_only_svg.contains(".ct-trigger:hover+.ct-tip"),
            "{title_only_svg}"
        );
        assert!(title_only_svg.contains("@keyframes radar-in"));
    }
}
