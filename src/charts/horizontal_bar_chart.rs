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

use super::base::{BarPlotSpec, ChartBase, Orientation, render_bar_plot};
use super::canvas;
use super::codec::{self, DefaultMeta, EssentialMask, ObjectSpec, ValueShape, scalars};
use super::common::*;
use super::theme::{get_default_theme_name, get_theme};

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
    /// Corner radius of the bars.
    pub radius: Option<f32>,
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
            "radius" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.radius = scalars::parse_f32(v); },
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

impl super::adaptive::CoreChartHost for HorizontalBarChart {
    fn render_canvas(&self) -> canvas::Result<canvas::Canvas> {
        self.canvas()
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

    /// Renders the chart to an SVG string.
    pub fn svg(&self) -> canvas::Result<String> {
        super::adaptive::render_adaptive_svg(self)
    }
    /// Lays the chart out on a canvas, whose components [`svg`](Self::svg)
    /// serialises: a renderer other than SVG draws them from here.
    pub fn canvas(&self) -> canvas::Result<canvas::Canvas> {
        render_bar_plot(
            &self.base,
            &self.y_axis_configs,
            BarPlotSpec {
                orientation: Orientation::Horizontal,
                radius: self.radius,
                series_label_position: self.series_label_position.clone(),
                bar_style: self.bar_style,
            },
        )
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
