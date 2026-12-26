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
use super::codec::{self, ChartId, DefaultMeta, EssentialMask, ObjectSpec, ValueShape, scalars};
use super::common::*;
use super::component::*;
use super::theme::{get_default_theme_name, get_theme};

/// A line chart. Supports smooth curves, area fill, stacking and mark
/// points/lines, as well as endpoint series labels for slope charts.
#[derive(Clone, Debug, PartialEq)]
pub struct LineChart {
    /// The shared chart options (size, series, title/legend, axes); exposed
    /// directly on the chart through `Deref`, e.g. `chart.title.text`.
    pub base: ChartBase,
    // x axis

    // y axis
    /// Y axis configurations; one per axis, up to two.
    pub y_axis_configs: Vec<YAxisConfig>,
    // grid

    // series
    /// Draws inline series labels at line endpoints (`None` default, `End`,
    /// `Start`, or `Both` for slope charts).
    pub end_label: EndLabelPosition,
    /// Template for endpoint labels supporting `{a}`, `{b}`, `{c}`, and `{t}`;
    /// when `None`, formats as `"{series} {value}"`.
    pub end_label_formatter: Option<String>,
    /// Separates vertically colliding endpoint labels and adds leader lines
    /// (default: `true`).
    pub end_label_avoid_overlap: bool,
}

impl Default for LineChart {
    fn default() -> Self {
        Self {
            base: ChartBase::default(),
            y_axis_configs: Vec::new(),
            end_label: EndLabelPosition::default(),
            end_label_formatter: None,
            end_label_avoid_overlap: true,
        }
    }
}

impl std::ops::Deref for LineChart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}
impl std::ops::DerefMut for LineChart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

codec::define_object_spec! {
    pub(crate) static SPEC: ObjectSpec<LineChart> {
        doc_section: "",
        fields: [
            "end_label" => ValueShape::Enum(&["none", "end", "start", "both"]), default = DefaultMeta::Str("none"), essential = EssentialMask::bit(ChartId::Line)
                => |t, v, _| {
                    if let Some(s) = v.as_str() {
                        t.end_label = match s.to_ascii_lowercase().as_str() {
                            "end" => EndLabelPosition::End,
                            "start" => EndLabelPosition::Start,
                            "both" => EndLabelPosition::Both,
                            _ => EndLabelPosition::None,
                        };
                    }
                },
            "end_label_formatter" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Line)
                => |t, v, _| { t.end_label_formatter = scalars::parse_string(v); },
            "end_label_avoid_overlap" => ValueShape::Bool, default = DefaultMeta::Bool(true), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.end_label_avoid_overlap = b; } },
        ]
    }
}

impl codec::CoreChartCodec for LineChart {
    const SPEC: &'static ObjectSpec<Self> = &SPEC;
    fn base_and_y_axis_mut(&mut self) -> (&mut ChartBase, &mut Vec<YAxisConfig>) {
        (&mut self.base, &mut self.y_axis_configs)
    }
}

impl LineChart {
    /// Creates a line chart from json.
    pub fn from_json(data: &str) -> canvas::Result<LineChart> {
        let value: serde_json::Value = serde_json::from_str(data)?;
        Self::from_value_checked(&value, false)
    }
    #[allow(dead_code)]
    pub(crate) fn from_value(value: &serde_json::Value) -> canvas::Result<LineChart> {
        Self::from_value_checked(value, false)
    }
    pub(crate) fn from_value_checked(
        value: &serde_json::Value,
        _prevalidated: bool,
    ) -> canvas::Result<LineChart> {
        codec::decode_core(value, &[&codec::shared::ENVELOPE_META])
    }
    /// Creates a line chart with custom theme.
    pub fn new_with_theme(
        series_list: Vec<Series>,
        x_axis_data: Vec<String>,
        theme: &str,
    ) -> LineChart {
        let mut base = ChartBase::default();
        let mut y_axis_configs = Vec::new();
        base.fill_theme(get_theme(theme), &mut y_axis_configs);
        base.series_list = series_list;
        base.x_axis.data = x_axis_data;
        LineChart {
            base,
            y_axis_configs,
            ..Default::default()
        }
    }
    /// Creates a line chart with default theme.
    pub fn new(series_list: Vec<Series>, x_axis_data: Vec<String>) -> LineChart {
        LineChart::new_with_theme(series_list, x_axis_data, &get_default_theme_name())
    }
    /// Converts line chart to svg.
    pub(crate) fn to_dark_pass(&self, dark: &std::sync::Arc<super::theme::Theme>) -> Self {
        let light = self.resolved_light_theme();
        let mut dc = self.clone();
        dc.base
            .apply_dark_theme_delta(&mut dc.y_axis_configs, &light, dark);
        dc
    }
    /// Converts line chart to svg.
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
        // Shares of the stacks: the same chart, drawn from their percentages.
        if self.stack_percent {
            let mut chart = self.clone();
            chart.base.apply_stack_percent(&mut chart.y_axis_configs);
            return chart.canvas();
        }
        if self.end_label != EndLabelPosition::None
            && (self.grid.left.is_none() || self.grid.right.is_none())
        {
            let mut adjusted = self.clone();
            let series_refs: Vec<&Series> = self.series_list.iter().collect();
            adjusted.base.reserve_line_end_label_margins(
                &series_refs,
                self.end_label,
                self.end_label_formatter.as_deref(),
            );
            if adjusted.grid != self.grid {
                return adjusted.canvas();
            }
        }
        let c = self.new_canvas();
        let line_series_list: Vec<&Series> = self.series_list.iter().collect();
        let layout = self.layout_cartesian(
            c,
            &self.y_axis_configs,
            XAxisMode::Points,
            &line_series_list,
        );
        let c = layout.canvas.clone();
        let axis_height = layout.axis_height;

        // line point
        let y_axis_values_list = layout.y_axis_values();
        let max_height = layout.max_height;
        let (series_labels_list, line_anim_css) = self.render_line(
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
        self.render_series_label(layout.plot(), series_labels_list);
        if self.end_label != EndLabelPosition::None {
            self.render_line_end_labels(
                &layout,
                &line_series_list,
                self.end_label,
                self.end_label_formatter.as_deref(),
                self.end_label_avoid_overlap,
            );
        }

        self.render_mark_line(
            layout.plot(),
            &line_series_list,
            &y_axis_values_list,
            max_height,
        );

        let mut css = line_anim_css;
        if !css.is_empty() {
            css.push(' ');
            css.push_str(REDUCED_MOTION_STYLE);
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
    use super::LineChart;
    use crate::{Align, Box, MarkLine, MarkLineCategory, MarkPoint, MarkPointCategory, NIL_VALUE};
    #[test]
    fn line_chart_basic() {
        let mut line_chart = LineChart::new(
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
        line_chart.series_list[0].stroke_dash_array = Some("4,2".to_string());
        line_chart.margin.right = 50.0;
        line_chart.title.text = "Stacked Area Chart".to_string();
        line_chart.sub_title.text = "Hello World".to_string();
        line_chart.legend.margin = Some(Box {
            top: 50.0,
            bottom: 10.0,
            ..Default::default()
        });
        line_chart.series_list[3].mark_lines = vec![MarkLine {
            category: MarkLineCategory::Average,
            ..Default::default()
        }];
        line_chart.series_list[3].label_show = true;
        line_chart.series_list[2].mark_points = vec![
            MarkPoint {
                category: MarkPointCategory::Max,
            },
            MarkPoint {
                category: MarkPointCategory::Min,
            },
        ];
        assert_snapshot!("line_chart/basic.svg", line_chart.svg().unwrap());
    }

    #[test]
    fn line_chart_nil_value() {
        let mut line_chart = LineChart::new(
            vec![
                (
                    "Email",
                    vec![120.0, NIL_VALUE, 101.0, 134.0, 90.0, 230.0, 210.0],
                )
                    .into(),
                (
                    "Union Ads",
                    vec![220.0, 182.0, 191.0, NIL_VALUE, 290.0, 330.0, 310.0],
                )
                    .into(),
                (
                    "Direct",
                    vec![320.0, 332.0, NIL_VALUE, 334.0, 390.0, 330.0, 320.0],
                )
                    .into(),
                (
                    "Search Engine",
                    vec![820.0, 932.0, 901.0, 934.0, 1290.0, NIL_VALUE, 1320.0],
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
        line_chart.title.text = "Stacked Area Chart".to_string();
        line_chart.sub_title.text = "Hello World".to_string();
        line_chart.legend.margin = Some(Box {
            top: 50.0,
            bottom: 10.0,
            ..Default::default()
        });
        line_chart.series_list[3].label_show = true;
        assert_snapshot!("line_chart/nil_value.svg", line_chart.svg().unwrap());
    }

    #[test]
    fn line_chart_align_left() {
        let mut line_chart = LineChart::new(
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
        line_chart.title.text = "Stacked Area Chart".to_string();
        line_chart.sub_title.text = "Hello World".to_string();
        line_chart.legend.margin = Some(Box {
            top: 50.0,
            bottom: 10.0,
            ..Default::default()
        });
        line_chart.x_axis.boundary_gap = Some(false);
        line_chart.margin = (5.0, 5.0, 15.0, 5.0).into();
        assert_snapshot!("line_chart/boundary_gap.svg", line_chart.svg().unwrap());
    }
    #[test]
    fn line_chart_fill() {
        let mut line_chart = LineChart::new(
            vec![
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
        line_chart.series.fill = true;
        line_chart.series.smooth = true;
        line_chart.title.text = "Stacked Area Chart".to_string();
        line_chart.sub_title.text = "Hello World".to_string();
        line_chart.legend.margin = Some(Box {
            top: 50.0,
            bottom: 10.0,
            ..Default::default()
        });
        assert_snapshot!("line_chart/smooth_fill.svg", line_chart.svg().unwrap());
    }
    #[test]
    fn line_chart_legend_align_right() {
        let mut line_chart = LineChart::new(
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
        line_chart.title.text = "Stacked Area Chart".to_string();
        line_chart.sub_title.text = "Hello World".to_string();
        line_chart.title.align = Align::Left;
        line_chart.legend.align = Align::Right;

        line_chart.x_axis.boundary_gap = Some(false);
        line_chart.margin = (5.0, 5.0, 15.0, 5.0).into();
        assert_snapshot!(
            "line_chart/legend_align_right.svg",
            line_chart.svg().unwrap()
        );
    }

    #[test]
    fn line_chart_two_y_axis() {
        let mut line_chart = LineChart::new(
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
        line_chart.title.text = "Stacked Area Chart".to_string();
        line_chart.sub_title.text = "Hello World".to_string();
        line_chart.legend.margin = Some(Box {
            top: 50.0,
            bottom: 10.0,
            ..Default::default()
        });
        line_chart.series_list[3].y_axis_index = 1;
        let mut y_axis_config = line_chart.y_axis_configs[0].clone();
        y_axis_config.font.color = "#ee6666".into();
        line_chart.y_axis_configs.push(y_axis_config);

        assert_snapshot!("line_chart/two_y_axis.svg", line_chart.svg().unwrap());
    }

    #[test]
    fn line_chart_value_count_unequal() {
        let mut line_chart = LineChart::new(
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
        line_chart.series_list[0].start_index = 1;
        line_chart.title.text = "Stacked Area Chart".to_string();
        line_chart.sub_title.text = "Hello World".to_string();
        line_chart.legend.margin = Some(Box {
            top: 50.0,
            bottom: 10.0,
            ..Default::default()
        });
        line_chart.series_list[3].label_show = true;
        assert_snapshot!(
            "line_chart/value_count_unequal.svg",
            line_chart.svg().unwrap()
        );
    }

    #[test]
    fn line_chart_no_axis() {
        let mut line_chart = LineChart::new(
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
        line_chart.series_list[0].stroke_dash_array = Some("4,2".to_string());
        line_chart.margin.right = 50.0;
        line_chart.title.text = "Stacked Area Chart".to_string();
        line_chart.sub_title.text = "Hello World".to_string();
        line_chart.legend.margin = Some(Box {
            top: 50.0,
            bottom: 10.0,
            ..Default::default()
        });
        line_chart.series_list[3].mark_lines = vec![MarkLine {
            category: MarkLineCategory::Average,
            ..Default::default()
        }];
        line_chart.series_list[3].label_show = true;
        line_chart.series_list[2].mark_points = vec![
            MarkPoint {
                category: MarkPointCategory::Max,
            },
            MarkPoint {
                category: MarkPointCategory::Min,
            },
        ];
        line_chart.x_axis.hidden = true;
        line_chart.y_axis_hidden = true;
        assert_snapshot!("line_chart/no_axis.svg", line_chart.svg().unwrap());
    }

    #[test]
    fn line_chart_small_value() {
        let mut line_chart = LineChart::new(
            vec![
                (
                    "latency",
                    vec![
                        1.12, 1.18, 1.65, 1.87, 1.92, 1.43, 1.65, 0.83, 0.65, 0.12, 1.1, 0.87,
                    ],
                )
                    .into(),
            ],
            vec![
                "01".to_string(),
                "02".to_string(),
                "03".to_string(),
                "04".to_string(),
                "05".to_string(),
                "06".to_string(),
                "07".to_string(),
                "08".to_string(),
                "09".to_string(),
                "10".to_string(),
                "11".to_string(),
                "12".to_string(),
            ],
        );
        line_chart.title.text = "Request Latency".to_string();
        line_chart.legend.margin = Some(Box {
            top: 50.0,
            bottom: 10.0,
            ..Default::default()
        });
        assert_snapshot!("line_chart/small_value.svg", line_chart.svg().unwrap());
    }

    #[test]
    fn line_chart_tooltip() {
        let chart = LineChart::from_json(
            r#"{"tooltip_show": true, "series_list": [{"name": "A", "data": [1, 2]}], "x_axis_data": ["x", "y"]}"#,
        )
        .unwrap();
        let svg = chart.svg().unwrap();
        assert!(svg.contains("<title>A: 1</title>"), "missing line title");
        assert!(svg.contains(r#"class="ct-tip""#), "missing hover label");
        assert!(
            svg.contains(".ct-trigger:hover+.ct-tip"),
            "missing hover css"
        );
        let off = LineChart::from_json(
            r#"{"series_list": [{"name": "A", "data": [1, 2]}], "x_axis_data": ["x", "y"]}"#,
        )
        .unwrap();
        let off_svg = off.svg().unwrap();
        assert!(!off_svg.contains("<title>"));
        assert!(!off_svg.contains("ct-tip"));
    }

    // Empty data + a mark line exercises three guards at once: the mark-line
    // average (`sum / 0`), the x-axis split (`axis_length / 0`), and the y-axis
    // value range (all-sentinel min/max). None may leak NaN/inf.
    #[test]
    fn empty_data_and_mark_line_no_nan() {
        let chart = LineChart::from_json(
            r#"{"series_list":[{"name":"A","data":[],"mark_lines":[{"category":"average"}]}],"x_axis_data":[]}"#,
        )
        .unwrap();
        let svg = chart.svg().unwrap();
        assert!(!svg.contains("NaN"), "empty data must not emit NaN");
        assert!(!svg.contains("inf"), "empty data must not emit inf");
    }
}
