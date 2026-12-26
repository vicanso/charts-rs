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
use super::color::*;
use super::common::*;
use super::component::*;
use super::theme::{get_default_theme_name, get_theme};
use super::util::*;
use serde::{Deserialize, Serialize};

/// How the four prices of a period are drawn.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CandlestickStyle {
    /// A candle: a body from the open to the close, on a wick from the
    /// lowest to the highest price.
    #[default]
    Candle,
    /// An OHLC bar: a line from the lowest to the highest price, with a
    /// tick to its left at the open and one to its right at the close.
    Ohlc,
}

/// A candlestick (OHLC) chart for financial data.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CandlestickChart {
    /// The shared chart options (size, series, title/legend, axes); exposed
    /// directly on the chart through `Deref`, e.g. `chart.title.text`.
    pub base: ChartBase,
    // [open price1, close price1, lowest price1, highest price1, open price2, close price2, ...]

    // title

    // sub title

    // legend

    // x axis

    // y axis
    /// Y axis configurations; one per axis, up to two.
    pub y_axis_configs: Vec<YAxisConfig>,

    // grid

    // series
    /// Fill color of rising candles.
    pub candlestick_up_color: Color,
    /// Border color of rising candles.
    pub candlestick_up_border_color: Color,
    /// Fill color of falling candles.
    pub candlestick_down_color: Color,
    /// Border color of falling candles.
    pub candlestick_down_border_color: Color,
    /// Draws candles (the default) or OHLC bars.
    pub candlestick_style: CandlestickStyle,
}

impl std::ops::Deref for CandlestickChart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}
impl std::ops::DerefMut for CandlestickChart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

codec::define_object_spec! {
    pub(crate) static SPEC: ObjectSpec<CandlestickChart> {
        doc_section: "",
        finish: |t, _, _| t.fill_default(),
        fields: [
            "candlestick_up_color" => ValueShape::Color, default = DefaultMeta::Str("#EC0000"), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.candlestick_up_color = c; } },
            "candlestick_up_border_color" => ValueShape::Color, default = DefaultMeta::Str("#8A0000"), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.candlestick_up_border_color = c; } },
            "candlestick_down_color" => ValueShape::Color, default = DefaultMeta::Str("#00DA3C"), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.candlestick_down_color = c; } },
            "candlestick_down_border_color" => ValueShape::Color, default = DefaultMeta::Str("#008F28"), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.candlestick_down_border_color = c; } },
            "candlestick_style" => ValueShape::Enum(&["candle", "ohlc"]), default = DefaultMeta::Str("candle"), essential = EssentialMask::NONE
                => |t, v, _| {
                    if let Some(s) = v.as_str() {
                        t.candlestick_style = if s.eq_ignore_ascii_case("ohlc") {
                            CandlestickStyle::Ohlc
                        } else {
                            CandlestickStyle::Candle
                        };
                    }
                },
        ]
    }
}

impl codec::CoreChartCodec for CandlestickChart {
    const SPEC: &'static ObjectSpec<Self> = &SPEC;
    fn base_and_y_axis_mut(&mut self) -> (&mut ChartBase, &mut Vec<YAxisConfig>) {
        (&mut self.base, &mut self.y_axis_configs)
    }
}

impl CandlestickChart {
    fn fill_default(&mut self) {
        if self.candlestick_up_color.is_zero() {
            self.candlestick_up_color = (236, 0, 0).into();
        }
        if self.candlestick_up_border_color.is_zero() {
            self.candlestick_up_border_color = (138, 0, 0).into();
        }
        if self.candlestick_down_color.is_zero() {
            self.candlestick_down_color = (0, 218, 60).into();
        }
        if self.candlestick_down_border_color.is_zero() {
            self.candlestick_down_border_color = (0, 143, 40).into();
        }
    }
    /// Creates a candlestick chart from json.
    pub fn from_json(data: &str) -> canvas::Result<CandlestickChart> {
        let value: serde_json::Value = serde_json::from_str(data)?;
        Self::from_value_checked(&value, false)
    }
    #[allow(dead_code)]
    pub(crate) fn from_value(value: &serde_json::Value) -> canvas::Result<CandlestickChart> {
        Self::from_value_checked(value, false)
    }
    pub(crate) fn from_value_checked(
        value: &serde_json::Value,
        _prevalidated: bool,
    ) -> canvas::Result<CandlestickChart> {
        codec::decode_core(value, &[&codec::shared::ENVELOPE_META])
    }
    /// Creates a candlestick chart with custom theme.
    pub fn new_with_theme(
        mut series_list: Vec<Series>,
        x_axis_data: Vec<String>,
        theme: &str,
    ) -> CandlestickChart {
        // set the index of series
        series_list
            .iter_mut()
            .enumerate()
            .for_each(|(index, item)| {
                item.index = Some(index);
            });
        let mut c = CandlestickChart {
            ..Default::default()
        };
        c.series_list = series_list;
        c.x_axis.data = x_axis_data;
        let theme = get_theme(theme);
        c.base.fill_theme(theme, &mut c.y_axis_configs);
        c.fill_default();
        c
    }
    /// Creates a candlestick chart with default theme.
    pub fn new(series_list: Vec<Series>, x_axis_data: Vec<String>) -> CandlestickChart {
        CandlestickChart::new_with_theme(series_list, x_axis_data, &get_default_theme_name())
    }
    /// Converts candlestick chart to svg.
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
        let c = self.new_canvas();
        // Candles sit in evenly spaced slots (trading days), never on a
        // continuous axis.
        // The lines drawn over the candles, which may have markers.
        let lines: Vec<&Series> = self
            .series_list
            .iter()
            .filter(|series| series.category == Some(SeriesCategory::Line))
            .collect();
        let layout = self.layout_cartesian(c, &self.y_axis_configs, XAxisMode::Category, &lines);
        let c = layout.canvas.clone();
        let left_y_axis_width = layout.left_width;
        let left_y_axis_values = &layout.left;
        let axis_width = layout.axis_width;
        let axis_height = layout.axis_height;
        if axis_width <= 0.0 || axis_height <= 0.0 {
            return Ok(c);
        }
        let x_axis_height = if self.x_axis.hidden {
            0.0
        } else {
            self.x_axis.height
        };
        // `.max(1)` guards against an empty `x_axis.data` producing `inf`/`NaN`
        // coordinates (division by zero).
        let chunk_width = axis_width / self.x_axis.data.len().max(1) as f32;
        let show_css_tip = self.tooltip.show && !self.tooltip.title_only;
        let mut has_candle_anim = false;
        let half_chunk_width = chunk_width / 2.0;
        for series in self.series_list.iter() {
            if series.category.is_some() {
                continue;
            }
            // split the series point to chunk
            // [open, close, lowest, highest]
            let data = series.data_values();
            let chunks = data.chunks(4);

            for (index, chunk) in chunks.enumerate() {
                // A candle with a missing component has no shape; skip it
                // rather than projecting the sentinel to infinity.
                if chunk.len() != 4 || chunk.contains(&NIL_VALUE) {
                    continue;
                }

                let open = left_y_axis_values.get_offset_height(chunk[0], axis_height);
                let close = left_y_axis_values.get_offset_height(chunk[1], axis_height);
                let lowest = left_y_axis_values.get_offset_height(chunk[2], axis_height);
                let highest = left_y_axis_values.get_offset_height(chunk[3], axis_height);
                let mut fill = self.candlestick_up_color;
                let mut border_color = self.candlestick_up_border_color;
                // fall
                if chunk[0] > chunk[1] {
                    fill = self.candlestick_down_color;
                    border_color = self.candlestick_down_border_color;
                } else if chunk[0] == chunk[1] {
                    border_color = Color::transparent();
                }

                let anim_class = self.animation.as_ref().map(|_| {
                    has_candle_anim = true;
                    "candle-anim".to_string()
                });
                let anim_style = self.animation.as_ref().map(|a| a.delay_style(index));

                let line_left = half_chunk_width + chunk_width * index as f32 - 1.0;
                let is_ohlc = self.candlestick_style == CandlestickStyle::Ohlc;
                // The lines of an OHLC bar carry it alone: a little stronger.
                let line_width = if is_ohlc { 1.5 } else { 1.0 };
                c.child(Box {
                    left: left_y_axis_width,
                    ..Default::default()
                })
                .line(Line {
                    color: Some(fill),
                    stroke_width: line_width,
                    left: line_left,
                    top: lowest.min(highest),
                    right: line_left,
                    bottom: lowest.max(highest),
                    class: anim_class.clone(),
                    style: anim_style.clone(),
                    ..Default::default()
                });

                let category = self.x_axis.data.get(index).cloned().unwrap_or_default();
                let tooltip_text = self.tooltip.show.then(|| {
                    format!(
                        "{}: {} / {} / {} / {}",
                        category,
                        format_float(chunk[0]),
                        format_float(chunk[1]),
                        format_float(chunk[2]),
                        format_float(chunk[3])
                    )
                });
                let mut candle_c = c.child(Box {
                    left: left_y_axis_width,
                    ..Default::default()
                });
                let rect_left = half_chunk_width / 2.0 + chunk_width * index as f32 - 1.0;
                let rect_top = open.min(close);
                if is_ohlc {
                    // The open to the left of the line, the close to its right.
                    for (from, to, price) in [
                        (rect_left, line_left, open),
                        (line_left, rect_left + half_chunk_width, close),
                    ] {
                        candle_c.line(Line {
                            color: Some(fill),
                            stroke_width: line_width,
                            left: from,
                            top: price,
                            right: to,
                            bottom: price,
                            class: anim_class.clone(),
                            style: anim_style.clone(),
                            ..Default::default()
                        });
                    }
                }
                // An OHLC bar has no body: an unpainted box around it takes
                // the hover and tells its prices.
                let (body_fill, body_border, body_top, body_height, body_style, body_class) =
                    if is_ohlc {
                        (
                            Color::transparent(),
                            Color::transparent(),
                            highest.min(lowest),
                            (highest - lowest).abs().max(1.0),
                            Some("pointer-events:all".to_string()),
                            show_css_tip.then(|| "ct-trigger".to_string()),
                        )
                    } else {
                        let mut classes: Vec<&str> = vec![];
                        if self.animation.is_some() {
                            classes.push("candle-anim");
                        }
                        if show_css_tip {
                            classes.push("ct-trigger");
                        }
                        (
                            fill,
                            border_color,
                            rect_top,
                            (open.max(close) - open.min(close)).max(1.0),
                            anim_style,
                            (!classes.is_empty()).then(|| classes.join(" ")),
                        )
                    };
                candle_c.rect(Rect {
                    color: Some(body_border),
                    fill: Some(body_fill.into()),
                    left: rect_left,
                    top: body_top,
                    width: half_chunk_width,
                    height: body_height,
                    style: body_style,
                    title: tooltip_text.clone(),
                    class: body_class,
                    dataset: vec![
                        ("series".to_string(), series.name.clone()),
                        ("category".to_string(), category),
                        ("open".to_string(), format_float(chunk[0])),
                        ("close".to_string(), format_float(chunk[1])),
                        ("low".to_string(), format_float(chunk[2])),
                        ("high".to_string(), format_float(chunk[3])),
                    ],
                    ..Default::default()
                });
                if show_css_tip && let Some(text) = tooltip_text {
                    candle_c.text(Text {
                        text,
                        class: Some("ct-tip".to_string()),
                        font_weight: self.tooltip.font.weight.clone(),
                        font_family: Some(self.font_family.clone()),
                        font_color: Some(self.tooltip_font_color(self.series.label.font.color)),
                        font_size: Some(self.tooltip_font_size(self.series.label.font.size)),
                        x: Some(rect_left + half_chunk_width / 2.0),
                        y: Some(highest.min(lowest)),
                        dy: Some(-6.0),
                        text_anchor: Some("middle".to_string()),
                        ..Default::default()
                    });
                }
            }
        }
        let mut line_series_list = vec![];
        self.series_list.iter().for_each(|item| {
            if let Some(ref cat) = item.category
                && *cat == SeriesCategory::Line
            {
                line_series_list.push(item);
            }
        });

        let y_axis_values_list = vec![left_y_axis_values];
        let max_height = c.height() - x_axis_height;
        let (line_series_labels_list, line_anim_css) = self.render_line(
            c.child(Box {
                left: left_y_axis_width,
                ..Default::default()
            }),
            &line_series_list,
            &y_axis_values_list,
            max_height,
            axis_height,
            self.x_axis.data.len(),
            None,
            self.animation.as_ref(),
            false,
        );

        self.render_series_label(
            c.child(Box {
                left: left_y_axis_width,
                ..Default::default()
            }),
            line_series_labels_list,
        );

        let all_series: Vec<&Series> = self.series_list.iter().collect();
        self.render_mark_line(
            c.child(Box {
                left: left_y_axis_width,
                ..Default::default()
            }),
            &all_series,
            &y_axis_values_list,
            max_height,
        );

        let mut css = String::new();
        if let Some(ref anim) = self.animation {
            if has_candle_anim {
                css.push_str(&format!(
                    "@keyframes candle-in{{from{{opacity:0}}to{{opacity:1}}}} \
                     .candle-anim{{animation:candle-in {}ms {} both}}",
                    anim.duration,
                    anim.safe_easing()
                ));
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
    use super::CandlestickChart;
    use crate::SeriesCategory;
    #[test]
    fn candlestick_chart_basic() {
        let candlestick_chart = CandlestickChart::new(
            vec![
                (
                    "",
                    vec![
                        20.0, 34.0, 10.0, 38.0, 40.0, 35.0, 30.0, 50.0, 31.0, 38.0, 33.0, 44.0,
                        38.0, 15.0, 5.0, 42.0,
                    ],
                )
                    .into(),
            ],
            vec![
                "2017-10-24".to_string(),
                "2017-10-25".to_string(),
                "2017-10-26".to_string(),
                "2017-10-27".to_string(),
            ],
        );
        assert_snapshot!(
            "candlestick_chart/basic.svg",
            candlestick_chart.svg().unwrap()
        );
    }

    #[test]
    fn candlestick_chart_no_axis() {
        let mut candlestick_chart = CandlestickChart::new(
            vec![
                (
                    "",
                    vec![
                        20.0, 34.0, 10.0, 38.0, 40.0, 35.0, 30.0, 50.0, 31.0, 38.0, 33.0, 44.0,
                        38.0, 15.0, 5.0, 42.0,
                    ],
                )
                    .into(),
            ],
            vec![
                "2017-10-24".to_string(),
                "2017-10-25".to_string(),
                "2017-10-26".to_string(),
                "2017-10-27".to_string(),
            ],
        );
        candlestick_chart.x_axis.hidden = true;
        candlestick_chart.y_axis_hidden = true;
        assert_snapshot!(
            "candlestick_chart/no_axis.svg",
            candlestick_chart.svg().unwrap()
        );
    }

    #[test]
    fn candlestick_chart_sh() {
        let mut candlestick_chart = CandlestickChart::new(
            vec![
                // start at sixth point
                (
                    "MA5",
                    vec![
                        2352.93, 2378.48, 2394.81, 2409.64, 2420.04, 2426.66, 2429.33, 2428.01,
                        2417.97, 2410.51, 2391.99, 2368.35, 2349.20, 2331.29, 2314.49, 2322.42,
                        2331.49, 2321.01, 2327.60, 2334.39, 2326.13, 2317.95, 2325.39, 2317.45,
                        2300.81, 2290.01, 2281.96, 2267.85, 2262.02, 2272.7, 2283.49, 2293.46,
                        2310.80, 2318.85, 2315.63, 2298.04, 2279.71, 2261.25, 2247.26, 2232.06,
                        2227.12, 2224.95, 2223.30, 2221.66, 2217.96, 2212.03, 2205.85, 2199.38,
                        2194.99, 2202.56, 2214.61, 2212.55, 2217.45, 2217.79, 2204.45,
                    ],
                )
                    .into(),
                (
                    "日K",
                    vec![
                        2320.26, 2320.26, 2287.3, 2362.94, 2300.0, 2291.3, 2288.26, 2308.38,
                        2295.35, 2346.5, 2295.35, 2346.92, 2347.22, 2358.98, 2337.35, 2363.8,
                        2360.75, 2382.48, 2347.89, 2383.76, 2383.43, 2385.42, 2371.23, 2391.82,
                        2377.41, 2419.02, 2369.57, 2421.15, 2425.92, 2428.15, 2417.58, 2440.38,
                        2411.0, 2433.13, 2403.3, 2437.42, 2432.68, 2434.48, 2427.7, 2441.73,
                        2430.69, 2418.53, 2394.22, 2433.89, 2416.62, 2432.4, 2414.4, 2443.03,
                        2441.91, 2421.56, 2415.43, 2444.8, 2420.26, 2382.91, 2373.53, 2427.07,
                        2383.49, 2397.18, 2370.61, 2397.94, 2378.82, 2325.95, 2309.17, 2378.82,
                        2322.94, 2314.16, 2308.76, 2330.88, 2320.62, 2325.82, 2315.01, 2338.78,
                        2313.74, 2293.34, 2289.89, 2340.71, 2297.77, 2313.22, 2292.03, 2324.63,
                        2322.32, 2365.59, 2308.92, 2366.16, 2364.54, 2359.51, 2330.86, 2369.65,
                        2332.08, 2273.4, 2259.25, 2333.54, 2274.81, 2326.31, 2270.1, 2328.14,
                        2333.61, 2347.18, 2321.6, 2351.44, 2340.44, 2324.29, 2304.27, 2352.02,
                        2326.42, 2318.61, 2314.59, 2333.67, 2314.68, 2310.59, 2296.58, 2320.96,
                        2309.16, 2286.6, 2264.83, 2333.29, 2282.17, 2263.97, 2253.25, 2286.33,
                        2255.77, 2270.28, 2253.31, 2276.22, 2269.31, 2278.4, 2250.0, 2312.08,
                        2267.29, 2240.02, 2239.21, 2276.05, 2244.26, 2257.43, 2232.02, 2261.31,
                        2257.74, 2317.37, 2257.42, 2317.86, 2318.21, 2324.24, 2311.6, 2330.81,
                        2321.4, 2328.28, 2314.97, 2332.0, 2334.74, 2326.72, 2319.91, 2344.89,
                        2318.58, 2297.67, 2281.12, 2319.99, 2299.38, 2301.26, 2289.0, 2323.48,
                        2273.55, 2236.3, 2232.91, 2273.55, 2238.49, 2236.62, 2228.81, 2246.87,
                        2229.46, 2234.4, 2227.31, 2243.95, 2234.9, 2227.74, 2220.44, 2253.42,
                        2232.69, 2225.29, 2217.25, 2241.34, 2196.24, 2211.59, 2180.67, 2212.59,
                        2215.47, 2225.77, 2215.47, 2234.73, 2224.93, 2226.13, 2212.56, 2233.04,
                        2236.98, 2219.55, 2217.26, 2242.48, 2218.09, 2206.78, 2204.44, 2226.26,
                        2199.91, 2181.94, 2177.39, 2204.99, 2169.63, 2194.85, 2165.78, 2196.43,
                        2195.03, 2193.8, 2178.47, 2197.51, 2181.82, 2197.6, 2175.44, 2206.03,
                        2201.12, 2244.64, 2200.58, 2250.11, 2236.4, 2242.17, 2232.26, 2245.12,
                        2242.62, 2184.54, 2182.81, 2242.62, 2187.35, 2218.32, 2184.11, 2226.12,
                        2213.19, 2199.31, 2191.85, 2224.63, 2203.89, 2177.91, 2173.86, 2210.58,
                    ],
                )
                    .into(),
            ],
            vec![
                "2013/1/24".to_string(),
                "2013/1/25".to_string(),
                "2013/1/28".to_string(),
                "2013/1/29".to_string(),
                "2013/1/30".to_string(),
                "2013/1/31".to_string(),
                "2013/2/1".to_string(),
                "2013/2/4".to_string(),
                "2013/2/5".to_string(),
                "2013/2/6".to_string(),
                "2013/2/7".to_string(),
                "2013/2/8".to_string(),
                "2013/2/18".to_string(),
                "2013/2/19".to_string(),
                "2013/2/20".to_string(),
                "2013/2/21".to_string(),
                "2013/2/22".to_string(),
                "2013/2/25".to_string(),
                "2013/2/26".to_string(),
                "2013/2/27".to_string(),
                "2013/2/28".to_string(),
                "2013/3/1".to_string(),
                "2013/3/4".to_string(),
                "2013/3/5".to_string(),
                "2013/3/6".to_string(),
                "2013/3/7".to_string(),
                "2013/3/8".to_string(),
                "2013/3/11".to_string(),
                "2013/3/12".to_string(),
                "2013/3/13".to_string(),
                "2013/3/14".to_string(),
                "2013/3/15".to_string(),
                "2013/3/18".to_string(),
                "2013/3/18".to_string(),
                "2013/3/20".to_string(),
                "2013/3/21".to_string(),
                "2013/3/22".to_string(),
                "2013/3/25".to_string(),
                "2013/3/26".to_string(),
                "2013/3/27".to_string(),
                "2013/3/28".to_string(),
                "2013/3/29".to_string(),
                "2013/4/1".to_string(),
                "2013/4/2".to_string(),
                "2013/4/3".to_string(),
                "2013/4/8".to_string(),
                "2013/4/9".to_string(),
                "2013/4/10".to_string(),
                "2013/4/11".to_string(),
                "2013/4/12".to_string(),
                "2013/4/15".to_string(),
                "2013/4/16".to_string(),
                "2013/4/17".to_string(),
                "2013/4/18".to_string(),
                "2013/4/19".to_string(),
                "2013/4/22".to_string(),
                "2013/4/23".to_string(),
                "2013/4/24".to_string(),
                "2013/4/25".to_string(),
                "2013/4/26".to_string(),
            ],
        );
        candlestick_chart.series_list[0].category = Some(SeriesCategory::Line);
        candlestick_chart.series_list[0].start_index = 5;
        candlestick_chart.y_axis_configs[0].min = Some(2100.0);
        candlestick_chart.y_axis_configs[0].max = Some(2460.0);
        candlestick_chart.y_axis_configs[0].formatter = Some("{t}".to_string());
        assert_snapshot!("candlestick_chart/sh.svg", candlestick_chart.svg().unwrap());
    }

    // An empty `x_axis.data` previously divided by zero (`chunk_width`),
    // producing `inf`/`NaN` rect and line coordinates.
    #[test]
    fn empty_x_axis_no_nan() {
        let chart = CandlestickChart::from_json(
            r#"{"series_list":[{"name":"A","data":[20,34,10,38]}],"x_axis_data":[]}"#,
        )
        .unwrap();
        let svg = chart.svg().unwrap();
        assert!(!svg.contains("NaN"), "empty x_axis must not emit NaN");
        assert!(!svg.contains("inf"), "empty x_axis must not emit inf");
    }
}
