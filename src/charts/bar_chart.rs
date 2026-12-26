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

use super::base::{ChartBase, XAxisMode};
use super::canvas;
use super::codec::{self, DefaultMeta, EssentialMask, ObjectSpec, ValueShape, scalars};
use super::common::*;
use super::component::*;
use super::theme::{get_default_theme_name, get_theme};

/// A vertical bar chart. Series can be individually switched to lines
/// (bar/line mix), stacked, and bound to one of two y axes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BarChart {
    /// The shared chart options (size, series, title/legend, axes); exposed
    /// directly on the chart through `Deref`, e.g. `chart.title.text`.
    pub base: ChartBase,

    /// Y axis configurations; one per axis, up to two.
    pub y_axis_configs: Vec<YAxisConfig>,

    /// Corner radius of the bars.
    pub radius: Option<f32>,
    /// Where the value labels of the bars go: above their end (`Top`, the
    /// default) or in the middle of the bar (`Inside`), which suits stacked
    /// bars.
    pub series_label_position: Option<Position>,
    /// How the bar series are drawn (`Bar`, `Lollipop`, or `Dumbbell`).
    pub bar_style: BarStyle,
}

impl std::ops::Deref for BarChart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}
impl std::ops::DerefMut for BarChart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

codec::define_object_spec! {
    pub(crate) static SPEC: ObjectSpec<BarChart> {
        doc_section: "",
        fields: [
            "radius" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.radius = scalars::parse_f32(v); },
            "series_label_position" => ValueShape::Enum(&["top", "inside"]), default = DefaultMeta::Str("top"), essential = EssentialMask::NONE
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

impl codec::CoreChartCodec for BarChart {
    const SPEC: &'static ObjectSpec<Self> = &SPEC;
    fn base_and_y_axis_mut(&mut self) -> (&mut ChartBase, &mut Vec<YAxisConfig>) {
        (&mut self.base, &mut self.y_axis_configs)
    }
}

impl BarChart {
    /// Creates a bar chart from json.
    pub fn from_json(data: &str) -> canvas::Result<BarChart> {
        let value: serde_json::Value = serde_json::from_str(data)?;
        Self::from_value_checked(&value, false)
    }
    #[allow(dead_code)]
    pub(crate) fn from_value(value: &serde_json::Value) -> canvas::Result<BarChart> {
        Self::from_value_checked(value, false)
    }
    pub(crate) fn from_value_checked(
        value: &serde_json::Value,
        _prevalidated: bool,
    ) -> canvas::Result<BarChart> {
        codec::decode_core(value, &[&codec::shared::ENVELOPE_META])
    }
    #[cfg_attr(not(feature = "mermaid"), allow(dead_code))]
    pub(crate) fn new_with_resolved_theme(
        mut series_list: Vec<Series>,
        x_axis_data: Vec<String>,
        theme: std::sync::Arc<super::theme::Theme>,
    ) -> BarChart {
        // bar chart supports line and bar,
        // so sets the index first
        series_list
            .iter_mut()
            .enumerate()
            .for_each(|(index, item)| {
                item.index = Some(index);
            });
        let mut b = BarChart {
            base: ChartBase {
                series_list,
                x_axis: XAxisConfig {
                    data: x_axis_data,
                    ..Default::default()
                },
                ..Default::default()
            },
            ..Default::default()
        };
        b.base.fill_theme(theme, &mut b.y_axis_configs);
        b
    }
    /// Creates a bar chart with custom theme.
    pub fn new_with_theme(
        series_list: Vec<Series>,
        x_axis_data: Vec<String>,
        theme: &str,
    ) -> BarChart {
        Self::new_with_resolved_theme(series_list, x_axis_data, get_theme(theme))
    }
    /// Creates a bar chart with default theme.
    pub fn new(series_list: Vec<Series>, x_axis_data: Vec<String>) -> BarChart {
        BarChart::new_with_theme(series_list, x_axis_data, &get_default_theme_name())
    }
    /// Converts bar chart to svg.
    pub(crate) fn to_dark_pass(&self, dark: &std::sync::Arc<super::theme::Theme>) -> Self {
        let light = self.resolved_light_theme();
        let mut dc = self.clone();
        dc.base
            .apply_dark_theme_delta(&mut dc.y_axis_configs, &light, dark);
        dc
    }
    /// Converts bar chart to svg.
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
            // A full stack leaves no room above its bars for their labels.
            if chart.series_label_position.is_none() {
                chart.series_label_position = Some(Position::Inside);
            }
            return chart.canvas();
        }
        let c = self.new_canvas();
        // Bars take a band around their x; a chart of lines only does not
        // need that room at the ends of a continuous axis.
        let has_bars = self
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
        // filter line and bar series points
        self.series_list.iter().for_each(|item| {
            if let Some(ref cat) = item.category
                && *cat == SeriesCategory::Line
            {
                line_series_list.push(item);
                return;
            }
            bar_series_list.push(item);
        });
        let layout = self.layout_cartesian(c, &self.y_axis_configs, x_mode, &line_series_list);
        let c = layout.canvas.clone();
        let (left_y_axis_values, right_y_axis_values) = (&layout.left, &layout.right);
        let axis_height = layout.axis_height;

        // bar point
        let max_height = layout.max_height;

        let y_axis_values_list = vec![left_y_axis_values, right_y_axis_values];
        let mut bar_series_labels_list = self.render_bar(
            layout.plot(),
            &bar_series_list,
            &y_axis_values_list,
            max_height,
            layout.x_count,
            layout.x.as_ref(),
            self.radius,
            self.animation.as_ref(),
            self.tooltip.show,
            self.series_label_position == Some(Position::Inside),
            self.bar_style,
        );

        let (mut line_series_labels_list, line_anim_css) = self.render_line(
            layout.plot(),
            &line_series_list,
            &y_axis_values_list,
            max_height,
            axis_height,
            layout.x_count,
            layout.x.as_ref(),
            self.animation.as_ref(),
            self.tooltip.show,
        );

        bar_series_labels_list.append(&mut line_series_labels_list);

        self.render_series_label(layout.plot(), bar_series_labels_list);

        let all_series: Vec<&Series> = self.series_list.iter().collect();
        self.render_mark_line(layout.plot(), &all_series, &y_axis_values_list, max_height);

        let mut css = String::new();
        if let Some(ref anim) = self.animation {
            if !bar_series_list.is_empty() {
                if self.bar_style == BarStyle::Bar {
                    css.push_str(&format!(
                        "@keyframes bar-grow{{from{{transform:scaleY(0)}}to{{transform:scaleY(1)}}}} \
                         .bar-anim{{transform-box:fill-box;transform-origin:center bottom;\
                         animation:bar-grow {}ms {} both}}",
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
        if self.tooltip.show && !self.tooltip.title_only {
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
    use super::BarChart;
    use crate::{
        Box, LegendCategory, NIL_VALUE, Series, SeriesCategory, THEME_ANT, THEME_DARK,
        THEME_GRAFANA,
    };
    #[test]
    fn bar_chart_basic() {
        let mut bar_chart = BarChart::new(
            vec![
                (
                    "Email & Instagram",
                    vec![120.0, 132.0, 101.0, 134.0, 90.0, 230.0, 210.0],
                )
                    .into(),
                (
                    "Union Ads",
                    vec![220.0, 182.0, 191.0, 234.0, 290.0, 330.0, 310.0],
                )
                    .into(),
                (
                    "Direct",
                    vec![320.0, 332.0, 301.0, 334.0, 390.0, 330.0, 320.0],
                )
                    .into(),
                (
                    "Search Engine",
                    vec![820.0, 932.0, 901.0, 934.0, 1290.0, 1330.0, 1320.0],
                )
                    .into(),
            ],
            vec![
                "Mon & Mo".to_string(),
                "Tue".to_string(),
                "Wed".to_string(),
                "Thu".to_string(),
                "Fri".to_string(),
                "Sat".to_string(),
                "Sun".to_string(),
            ],
        );
        bar_chart.y_axis_configs[0].width = Some(55.0);
        bar_chart.title.text = "Bar & Line Chart".to_string();
        bar_chart.legend.margin = Some(Box {
            top: 35.0,
            bottom: 10.0,
            ..Default::default()
        });
        bar_chart.legend.category = LegendCategory::RoundRect;
        bar_chart.y_axis_configs[0].formatter = Some("{c} ml".to_string());
        bar_chart.series_list[0].label_show = true;
        bar_chart.series_list[0].colors = Some(vec![None, Some("#a90000".into())]);
        assert_snapshot!("bar_chart/basic.svg", bar_chart.svg().unwrap());
    }
    #[test]
    fn bar_chart_basic_dark() {
        let mut bar_chart = BarChart::new_with_theme(
            vec![
                (
                    "Email",
                    vec![120.0, 132.0, 101.0, 134.0, 90.0, 230.0, 210.0],
                )
                    .into(),
                (
                    "Union Ads",
                    vec![220.0, 182.0, 191.0, 234.0, 290.0, 330.0, 310.0],
                )
                    .into(),
                (
                    "Direct",
                    vec![320.0, 332.0, 301.0, 334.0, 390.0, 330.0, 320.0],
                )
                    .into(),
                (
                    "Search Engine",
                    vec![820.0, 932.0, 901.0, 934.0, 1290.0, 1330.0, 1320.0],
                )
                    .into(),
            ],
            vec![
                "Mon".to_string(),
                "Tue".to_string(),
                "Wed".to_string(),
                "Thu".to_string(),
                "Fri".to_string(),
                "Sat".to_string(),
                "Sun".to_string(),
            ],
            THEME_DARK,
        );
        bar_chart.y_axis_configs[0].width = Some(55.0);
        bar_chart.title.text = "Bar Chart".to_string();
        bar_chart.legend.margin = Some(Box {
            top: 35.0,
            bottom: 10.0,
            ..Default::default()
        });
        bar_chart.radius = Some(5.0);
        bar_chart.y_axis_configs[0].formatter = Some("{c} ml".to_string());
        bar_chart.series_list[0].label_show = true;
        bar_chart.legend.category = LegendCategory::Circle;
        assert_snapshot!("bar_chart/basic_dark.svg", bar_chart.svg().unwrap());
    }

    #[test]
    fn bar_chart_basic_ant() {
        let mut bar_chart = BarChart::new_with_theme(
            vec![
                (
                    "Email",
                    vec![120.0, 132.0, 101.0, 134.0, 90.0, 230.0, 210.0],
                )
                    .into(),
                (
                    "Union Ads",
                    vec![220.0, 182.0, 191.0, 234.0, 290.0, 330.0, 310.0],
                )
                    .into(),
                (
                    "Direct",
                    vec![320.0, 332.0, 301.0, 334.0, 390.0, 330.0, 320.0],
                )
                    .into(),
                (
                    "Search Engine",
                    vec![820.0, 932.0, 901.0, 934.0, 1290.0, 1330.0, 1320.0],
                )
                    .into(),
            ],
            vec![
                "Mon".to_string(),
                "Tue".to_string(),
                "Wed".to_string(),
                "Thu".to_string(),
                "Fri".to_string(),
                "Sat".to_string(),
                "Sun".to_string(),
            ],
            THEME_ANT,
        );
        bar_chart.y_axis_configs[0].width = Some(55.0);
        bar_chart.title.text = "Bar Chart".to_string();
        bar_chart.legend.margin = Some(Box {
            top: 35.0,
            bottom: 10.0,
            ..Default::default()
        });
        bar_chart.y_axis_configs[0].formatter = Some("{c} ml".to_string());
        bar_chart.series_list[0].label_show = true;
        assert_snapshot!("bar_chart/basic_ant.svg", bar_chart.svg().unwrap());
    }

    #[test]
    fn bar_chart_basic_grafana() {
        let mut bar_chart = BarChart::new_with_theme(
            vec![
                (
                    "Email",
                    vec![120.0, 132.0, 101.0, 134.0, 90.0, 230.0, 210.0],
                )
                    .into(),
                (
                    "Union Ads",
                    vec![220.0, 182.0, 191.0, 234.0, 290.0, 330.0, 310.0],
                )
                    .into(),
                (
                    "Direct",
                    vec![320.0, 332.0, 301.0, 334.0, 390.0, 330.0, 320.0],
                )
                    .into(),
                (
                    "Search Engine",
                    vec![820.0, 932.0, 901.0, 934.0, 1290.0, 1330.0, 1320.0],
                )
                    .into(),
            ],
            vec![
                "Mon".to_string(),
                "Tue".to_string(),
                "Wed".to_string(),
                "Thu".to_string(),
                "Fri".to_string(),
                "Sat".to_string(),
                "Sun".to_string(),
            ],
            THEME_GRAFANA,
        );
        bar_chart.y_axis_configs[0].width = Some(55.0);
        bar_chart.title.text = "Bar Chart".to_string();
        bar_chart.legend.margin = Some(Box {
            top: 35.0,
            bottom: 10.0,
            ..Default::default()
        });
        bar_chart.y_axis_configs[0].formatter = Some("{c} ml".to_string());
        bar_chart.series_list[0].label_show = true;
        assert_snapshot!("bar_chart/basic_grafana.svg", bar_chart.svg().unwrap());
    }

    #[test]
    fn bar_chart_y_axis_min_max() {
        let mut bar_chart = BarChart::new_with_theme(
            vec![
                (
                    "Email",
                    vec![120.0, 132.0, 101.0, 134.0, 90.0, 230.0, 210.0],
                )
                    .into(),
                (
                    "Union Ads",
                    vec![220.0, 182.0, 191.0, 234.0, 290.0, 330.0, 310.0],
                )
                    .into(),
                (
                    "Direct",
                    vec![320.0, 332.0, 301.0, 334.0, 390.0, 330.0, 320.0],
                )
                    .into(),
                (
                    "Search Engine",
                    vec![820.0, 932.0, 901.0, 934.0, 1290.0, 1330.0, 1320.0],
                )
                    .into(),
            ],
            vec![
                "Mon".to_string(),
                "Tue".to_string(),
                "Wed".to_string(),
                "Thu".to_string(),
                "Fri".to_string(),
                "Sat".to_string(),
                "Sun".to_string(),
            ],
            THEME_GRAFANA,
        );
        bar_chart.y_axis_configs[0].width = Some(55.0);
        bar_chart.y_axis_configs[0].max = Some(1500.0);
        bar_chart.title.text = "Bar Chart".to_string();
        bar_chart.legend.margin = Some(Box {
            top: 35.0,
            bottom: 10.0,
            ..Default::default()
        });
        bar_chart.y_axis_configs[0].formatter = Some("{c} ml".to_string());
        bar_chart.series_list[0].label_show = true;
        assert_snapshot!("bar_chart/y_axis_min_max.svg", bar_chart.svg().unwrap());
    }

    #[test]
    fn bar_chart_line_mixin() {
        let mut bar_chart = BarChart::new(
            vec![
                (
                    "Email",
                    vec![120.0, 132.0, 101.0, 134.0, 90.0, 230.0, 210.0],
                )
                    .into(),
                (
                    "Union Ads",
                    vec![220.0, 182.0, 191.0, 234.0, 290.0, 330.0, 310.0],
                )
                    .into(),
                (
                    "Direct",
                    vec![320.0, 332.0, 301.0, 334.0, 390.0, 330.0, 320.0],
                )
                    .into(),
                (
                    "Search Engine",
                    vec![820.0, 932.0, 901.0, 934.0, 1290.0, 1330.0, 1320.0],
                )
                    .into(),
            ],
            vec![
                "Mon".to_string(),
                "Tue".to_string(),
                "Wed".to_string(),
                "Thu".to_string(),
                "Fri".to_string(),
                "Sat".to_string(),
                "Sun".to_string(),
            ],
        );
        bar_chart.series_list[0].category = Some(SeriesCategory::Line);
        bar_chart.y_axis_configs[0].width = Some(55.0);
        bar_chart.title.text = "Bar Chart".to_string();
        bar_chart.legend.margin = Some(Box {
            top: 35.0,
            bottom: 10.0,
            ..Default::default()
        });
        bar_chart.legend.category = LegendCategory::Rect;
        bar_chart.y_axis_configs[0].formatter = Some("{c} ml".to_string());
        bar_chart.series_list[0].label_show = true;
        bar_chart.series_list[3].label_show = true;

        assert_snapshot!("bar_chart/line_mixin.svg", bar_chart.svg().unwrap());

        #[cfg(feature = "jpeg")]
        {
            use crate::svg_to_jpeg;
            let buf = svg_to_jpeg(&bar_chart.svg().unwrap()).unwrap();
            crate::charts::save_test_asset("image/line_mixin.jpeg", &buf);
        }
    }

    #[test]
    fn bar_chart_two_y_axis() {
        let mut bar_chart = BarChart::new(
            vec![
                ("Evaporation", vec![2.0, 4.9, 7.0, 23.2, 25.6, 76.7, 135.6]).into(),
                (
                    "Precipitation",
                    vec![2.6, 5.9, 9.0, 26.4, 28.7, 70.7, 175.6],
                )
                    .into(),
                ("Temperature", vec![2.0, 2.2, 3.3, 4.5, 6.3, 10.2, 20.3]).into(),
            ],
            vec![
                "Mon".to_string(),
                "Tue".to_string(),
                "Wed".to_string(),
                "Thu".to_string(),
                "Fri".to_string(),
                "Sat".to_string(),
                "Sun".to_string(),
            ],
        );
        bar_chart.series_list[2].category = Some(SeriesCategory::Line);
        bar_chart.series_list[2].y_axis_index = 1;

        bar_chart.y_axis_configs[0].width = Some(55.0);
        bar_chart.title.text = "Bar Chart".to_string();
        bar_chart.legend.margin = Some(Box {
            top: 35.0,
            bottom: 10.0,
            ..Default::default()
        });
        bar_chart.legend.category = LegendCategory::Rect;
        bar_chart.y_axis_configs[0].formatter = Some("{c} ml".to_string());
        bar_chart
            .y_axis_configs
            .push(bar_chart.y_axis_configs[0].clone());
        bar_chart.y_axis_configs[1].formatter = Some("{c} °C".to_string());
        assert_snapshot!("bar_chart/two_y_axis.svg", bar_chart.svg().unwrap());
    }

    #[test]
    fn bar_chart_value_count_unequal() {
        let mut bar_chart = BarChart::new(
            vec![
                ("Email", vec![120.0, 132.0, 101.0, 134.0, 90.0, 230.0]).into(),
                (
                    "Union Ads",
                    vec![220.0, 182.0, 191.0, 234.0, 290.0, 330.0, 310.0],
                )
                    .into(),
                (
                    "Direct",
                    vec![320.0, 332.0, 301.0, 334.0, 390.0, 330.0, 320.0],
                )
                    .into(),
                (
                    "Search Engine",
                    vec![820.0, 932.0, 901.0, 934.0, 1290.0, 1330.0, 1320.0],
                )
                    .into(),
            ],
            vec![
                "Mon".to_string(),
                "Tue".to_string(),
                "Wed".to_string(),
                "Thu".to_string(),
                "Fri".to_string(),
                "Sat".to_string(),
                "Sun".to_string(),
            ],
        );
        bar_chart.y_axis_configs[0].width = Some(55.0);
        bar_chart.title.text = "Bar Chart".to_string();
        bar_chart.legend.margin = Some(Box {
            top: 35.0,
            bottom: 10.0,
            ..Default::default()
        });
        bar_chart.y_axis_configs[0].formatter = Some("{c} ml".to_string());
        bar_chart.series_list[0].label_show = true;
        bar_chart.series_list[0].start_index = 1;
        assert_snapshot!(
            "bar_chart/value_count_unequal.svg",
            bar_chart.svg().unwrap()
        );
    }

    #[test]
    fn bar_chart_nil_value() {
        let mut bar_chart = BarChart::new(
            vec![
                (
                    "Email",
                    vec![120.0, NIL_VALUE, 132.0, 101.0, 134.0, 90.0, 230.0],
                )
                    .into(),
                (
                    "Union Ads",
                    vec![220.0, 182.0, 191.0, NIL_VALUE, 290.0, 330.0, 310.0],
                )
                    .into(),
                (
                    "Direct",
                    vec![320.0, 332.0, 301.0, 334.0, 390.0, NIL_VALUE, 320.0],
                )
                    .into(),
                (
                    "Search Engine",
                    vec![NIL_VALUE, 932.0, 901.0, 934.0, 1290.0, 1330.0, 1320.0],
                )
                    .into(),
            ],
            vec![
                "Mon".to_string(),
                "Tue".to_string(),
                "Wed".to_string(),
                "Thu".to_string(),
                "Fri".to_string(),
                "Sat".to_string(),
                "Sun".to_string(),
            ],
        );
        bar_chart.y_axis_configs[0].width = Some(55.0);
        bar_chart.title.text = "Bar Chart".to_string();
        bar_chart.legend.margin = Some(Box {
            top: 35.0,
            bottom: 10.0,
            ..Default::default()
        });
        bar_chart.y_axis_configs[0].formatter = Some("{c} ml".to_string());
        bar_chart.series_list[0].label_show = true;
        assert_snapshot!("bar_chart/nil_value.svg", bar_chart.svg().unwrap());
    }

    // The nullable `Option<f32>` API must render identically to the legacy
    // `NIL_VALUE` sentinel path: `None` is equivalent to a missing point.
    #[test]
    fn bar_chart_nil_value_nullable_api() {
        let n = None;
        let mut bar_chart = BarChart::new(
            vec![
                (
                    "Email",
                    vec![
                        Some(120.0),
                        n,
                        Some(132.0),
                        Some(101.0),
                        Some(134.0),
                        Some(90.0),
                        Some(230.0),
                    ],
                )
                    .into(),
                (
                    "Union Ads",
                    vec![
                        Some(220.0),
                        Some(182.0),
                        Some(191.0),
                        n,
                        Some(290.0),
                        Some(330.0),
                        Some(310.0),
                    ],
                )
                    .into(),
                (
                    "Direct",
                    vec![
                        Some(320.0),
                        Some(332.0),
                        Some(301.0),
                        Some(334.0),
                        Some(390.0),
                        n,
                        Some(320.0),
                    ],
                )
                    .into(),
                Series::new_nullable(
                    "Search Engine".to_string(),
                    vec![
                        n,
                        Some(932.0),
                        Some(901.0),
                        Some(934.0),
                        Some(1290.0),
                        Some(1330.0),
                        Some(1320.0),
                    ],
                ),
            ],
            vec![
                "Mon".to_string(),
                "Tue".to_string(),
                "Wed".to_string(),
                "Thu".to_string(),
                "Fri".to_string(),
                "Sat".to_string(),
                "Sun".to_string(),
            ],
        );
        bar_chart.y_axis_configs[0].width = Some(55.0);
        bar_chart.title.text = "Bar Chart".to_string();
        bar_chart.legend.margin = Some(Box {
            top: 35.0,
            bottom: 10.0,
            ..Default::default()
        });
        bar_chart.y_axis_configs[0].formatter = Some("{c} ml".to_string());
        bar_chart.series_list[0].label_show = true;
        assert_snapshot!("bar_chart/nil_value.svg", bar_chart.svg().unwrap());
    }

    #[test]
    fn bar_chart_no_axis() {
        let mut bar_chart = BarChart::new(
            vec![
                (
                    "Email",
                    vec![120.0, 132.0, 101.0, 134.0, 90.0, 230.0, 210.0],
                )
                    .into(),
                (
                    "Union Ads",
                    vec![220.0, 182.0, 191.0, 234.0, 290.0, 330.0, 310.0],
                )
                    .into(),
                (
                    "Direct",
                    vec![320.0, 332.0, 301.0, 334.0, 390.0, 330.0, 320.0],
                )
                    .into(),
                (
                    "Search Engine",
                    vec![820.0, 932.0, 901.0, 934.0, 1290.0, 1330.0, 1320.0],
                )
                    .into(),
            ],
            vec![
                "Mon".to_string(),
                "Tue".to_string(),
                "Wed".to_string(),
                "Thu".to_string(),
                "Fri".to_string(),
                "Sat".to_string(),
                "Sun".to_string(),
            ],
        );
        bar_chart.x_axis.hidden = true;
        bar_chart.y_axis_hidden = true;
        bar_chart.title.text = "Bar Chart".to_string();
        bar_chart.legend.margin = Some(Box {
            top: 35.0,
            bottom: 10.0,
            ..Default::default()
        });

        assert_snapshot!("bar_chart/no_axis.svg", bar_chart.svg().unwrap());
    }

    #[test]
    fn bar_chart_custom_label_formatter() {
        let mut bar_chart = BarChart::new(
            vec![("values", vec![0.0, 0.25, 0.5, 0.75, 1.0]).into()],
            vec!["1".into(), "2".into(), "3".into(), "4".into(), "5".into()],
        );

        bar_chart.series_list[0].label_show = true;
        bar_chart.series.label.formatter = "{:.1}".to_string();

        assert_snapshot!(
            "bar_chart/custom_label_formatter.svg",
            bar_chart.svg().unwrap()
        );
    }

    #[test]
    fn test_render_legend_center() {
        let bar_chart = BarChart::from_json(
            r###"{
  "legend_align": "center",
  "series_list": [
    {
      "name": "None",
      "label_show": true,
      "data": [
        44
      ]
    },
        {
      "name": "M1 - End of Inception",
      "label_show": true,
      "data": [
        78
      ]
    },
        {
      "name": "M2 - End of Elaboration",
      "label_show": true,
      "data": [
        26
      ]
    },
        {
      "name": "M3 - End of Construction",
      "label_show": true,
      "data": [
        3
      ]
    }
  ],
  "type": "bar",
  "x_axis_data": [
    "Milestones"
  ]
}"###,
        )
        .unwrap();
        assert_snapshot!("bar_chart/legend_center.svg", bar_chart.svg().unwrap());
    }

    #[test]
    fn bar_chart_animation() {
        let chart = BarChart::from_json(
            r###"{
                "width": 400, "height": 300,
                "series_list": [{"name": "A", "data": [10.0, 20.0, 30.0]}],
                "x_axis_data": ["Mon", "Tue", "Wed"],
                "animation": {"duration": 800, "easing": "ease-out", "delay": 50}
            }"###,
        )
        .unwrap();
        let svg = chart.svg().unwrap();
        assert!(svg.contains("bar-grow"), "missing @keyframes bar-grow");
        assert!(svg.contains(".bar-anim"), "missing .bar-anim class rule");
        assert!(
            svg.contains("transform-origin:center bottom"),
            "missing transform-origin"
        );
        assert!(svg.contains("800ms ease-out"), "missing duration/easing");
        assert!(
            svg.contains(r#"class="bar-anim""#),
            "missing class attr on bar"
        );
        assert!(
            svg.contains("animation-delay:0ms"),
            "missing delay for col 0"
        );
        assert!(
            svg.contains("animation-delay:50ms"),
            "missing delay for col 1"
        );
        assert!(
            svg.contains("animation-delay:100ms"),
            "missing delay for col 2"
        );
    }

    #[test]
    fn line_chart_animation() {
        use super::super::line_chart::LineChart;
        let chart = LineChart::from_json(
            r###"{
                "width": 400, "height": 300,
                "series_list": [
                    {"name": "A", "data": [10.0, 20.0]},
                    {"name": "B", "data": [15.0, 25.0]}
                ],
                "x_axis_data": ["Mon", "Tue"],
                "animation": {"duration": 1200, "easing": "linear", "delay": 200}
            }"###,
        )
        .unwrap();
        let svg = chart.svg().unwrap();
        assert!(
            svg.contains("@keyframes line-draw-0"),
            "missing @keyframes line-draw-0"
        );
        assert!(
            svg.contains("@keyframes line-draw-1"),
            "missing @keyframes line-draw-1"
        );
        assert!(
            svg.contains(".line-anim-0"),
            "missing .line-anim-0 class rule"
        );
        assert!(
            svg.contains(".line-anim-1"),
            "missing .line-anim-1 class rule"
        );
        assert!(
            svg.contains("0ms backwards"),
            "missing 0ms delay for series 0"
        );
        assert!(
            svg.contains("200ms backwards"),
            "missing 200ms delay for series 1"
        );
        assert!(
            !svg.contains("pathLength"),
            "pathLength must not be emitted"
        );
        assert!(
            svg.contains(r#"class="line-anim-0""#),
            "missing class attr on line"
        );
        assert!(
            svg.contains(super::super::common::REDUCED_MOTION_STYLE),
            "missing reduced-motion rule"
        );
    }

    #[test]
    fn bar_chart_tooltip() {
        let chart = BarChart::from_json(
            r#"{"tooltip_show": true, "series_list": [{"name": "A", "data": [1, 2]}], "x_axis_data": ["x", "y"]}"#,
        )
        .unwrap();
        let svg = chart.svg().unwrap();
        // Native <title> for accessibility.
        assert!(svg.contains("<title>A: 1</title>"), "missing bar title");
        // CSS hover tooltip: trigger class, hidden label, and reveal rule.
        assert!(
            svg.contains(r#"class="ct-trigger""#),
            "missing trigger class"
        );
        assert!(svg.contains(r#"class="ct-tip""#), "missing hover label");
        assert!(
            svg.contains(".ct-trigger:hover+.ct-tip"),
            "missing hover css rule"
        );
        // Off by default: byte-for-byte free of tooltip markup.
        let off = BarChart::from_json(
            r#"{"series_list": [{"name": "A", "data": [1, 2]}], "x_axis_data": ["x", "y"]}"#,
        )
        .unwrap();
        let off_svg = off.svg().unwrap();
        assert!(!off_svg.contains("<title>"));
        assert!(!off_svg.contains("ct-tip"));
        assert!(!off_svg.contains("ct-trigger"));
    }

    // An empty `series.colors` palette from JSON must not panic (previously
    // `index % colors.len()` divided by zero in `get_color`).
    #[test]
    fn empty_series_colors_no_panic() {
        let chart = BarChart::from_json(
            r###"{
                "series_colors": [],
                "series_list": [{"name": "A", "data": [1.0, 2.0]}],
                "x_axis_data": ["x", "y"]
            }"###,
        )
        .unwrap();
        assert!(chart.svg().is_ok(), "empty series_colors must not panic");
    }

    // A free-form string field that lands in an SVG attribute must be escaped,
    // not emitted as raw markup (XSS prevention).
    #[test]
    fn attribute_value_is_escaped() {
        let chart = BarChart::from_json(
            r###"{
                "title_text": "T",
                "title_font_weight": "bold\"><script>alert(1)</script>",
                "series_list": [{"name": "A", "data": [1.0, 2.0]}],
                "x_axis_data": ["x", "y"]
            }"###,
        )
        .unwrap();
        let svg = chart.svg().unwrap();
        assert!(
            !svg.contains("<script>"),
            "attribute value must not break out into raw markup"
        );
        assert!(
            svg.contains("&lt;script&gt;"),
            "payload should be entity-escaped"
        );
    }

    // A malicious `animation.easing` must not break out of the `<style>` block;
    // it falls back to the safe default keyword.
    #[test]
    fn animation_easing_is_sanitized() {
        let chart = BarChart::from_json(
            r###"{
                "series_list": [{"name": "A", "data": [1.0, 2.0]}],
                "x_axis_data": ["x", "y"],
                "animation": {"duration": 800, "easing": "ease}} </style><script>alert(1)</script>", "delay": 50}
            }"###,
        )
        .unwrap();
        let svg = chart.svg().unwrap();
        assert!(!svg.contains("<script>"), "no raw script tag");
        assert!(
            !svg.contains("alert(1)"),
            "malicious easing payload must not reach the output"
        );
        assert!(
            svg.contains("animation:bar-grow 800ms ease both"),
            "easing should fall back to the safe default"
        );
    }

    #[test]
    fn rotated_x_axis_labels_stay_within_canvas_height() {
        let mut chart = BarChart::new(
            vec![("Sales", vec![10.0, 20.0, 30.0]).into()],
            vec![
                "Wednesday".to_string(),
                "Thursday".to_string(),
                "Saturday".to_string(),
            ],
        );
        chart.x_axis.name_rotate = std::f32::consts::FRAC_PI_4;
        let svg = chart.svg().unwrap();
        // Ensure every rotated label's translate-y plus downward rotated half-projection
        // fits comfortably inside the canvas height.
        let font_size = chart.x_axis.font.size;
        let widest =
            crate::charts::measure_text_width_family(&chart.font_family, font_size, "Wednesday")
                .unwrap()
                .width();
        let downward = (widest / 2.0) * chart.x_axis.name_rotate.sin().abs()
            + font_size * 0.3 * chart.x_axis.name_rotate.cos().abs();
        let mut found = 0;
        for part in svg.split("translate(").skip(1) {
            if let Some(coords) = part.split(')').next()
                && let Some((_, y_str)) = coords.split_once(',')
                && let Ok(ty) = y_str.parse::<f32>()
            {
                found += 1;
                assert!(
                    ty + downward <= chart.height,
                    "rotated label extends past bottom: ty={ty}, downward={downward}, height={}",
                    chart.height
                );
            }
        }
        assert_eq!(found, 3, "expected 3 rotated x-axis labels");
    }
}
