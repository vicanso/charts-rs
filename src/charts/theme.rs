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

use super::color::Color;
use super::common::{
    Align, FontConfig, GridConfig, LegendConfig, SeriesConfig, SeriesLabelConfig, TextConfig,
    TitleConfig, XAxisConfig, YAxisConfig,
};
use super::font::DEFAULT_FONT_FAMILY;
use super::util::Box;
use arc_swap::ArcSwap;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::LazyLock;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

/// Default canvas width.
pub static DEFAULT_WIDTH: f32 = 600.0;
/// Default canvas height.
pub static DEFAULT_HEIGHT: f32 = 400.0;

/// Default height reserved for the title row.
pub static DEFAULT_TITLE_HEIGHT: f32 = 30.0;
/// Default height reserved for the sub-title row.
pub static DEFAULT_SUB_TITLE_HEIGHT: f32 = 20.0;

/// Default height reserved for the x axis block.
pub static DEFAULT_X_AXIS_HEIGHT: f32 = 30.0;
/// Default gap between the x axis line and its labels.
pub static DEFAULT_X_AXIS_NAME_GAP: f32 = 5.0;

/// Default width reserved for a y axis block.
pub static DEFAULT_Y_AXIS_WIDTH: f32 = 40.0;
/// Default gap between a y axis line and its labels.
pub static DEFAULT_Y_AXIS_NAME_GAP: f32 = 8.0;
/// Default number of intervals a y axis splits into.
pub static DEFAULT_Y_AXIS_SPLIT_NUMBER: usize = 6;
/// Default font size.
pub static DEFAULT_FONT_SIZE: f32 = 14.0;

/// Default stroke width of series lines.
pub static DEFAULT_SERIES_STROKE_WIDTH: f32 = 2.0;

/// The "light" theme name (the default theme).
pub static THEME_LIGHT: &str = "light";
/// The "dark" theme name.
pub static THEME_DARK: &str = "dark";
/// The "ant" theme name.
pub static THEME_ANT: &str = "ant";
/// The "vintage" theme name.
pub static THEME_VINTAGE: &str = "vintage";
/// The "shine" theme name.
pub static THEME_SHINE: &str = "shine";
/// The "walden" theme name.
pub static THEME_WALDEN: &str = "walden";
/// The "westeros" theme name.
pub static THEME_WESTEROS: &str = "westeros";
/// The "chalk" theme name.
pub static THEME_CHALK: &str = "chalk";
/// The "grafana" theme name.
pub static THEME_GRAFANA: &str = "grafana";
/// The "shadcn" theme name.
pub static THEME_SHADCN: &str = "shadcn";

/// All built-in theme names in canonical order.
const BUILTIN_THEMES: &[&str] = &[
    "light", "dark", "ant", "grafana", "vintage", "walden", "westeros", "chalk", "shine", "shadcn",
];

// Internal alias for the default theme name.
static LIGHT_THEME_NAME: &str = THEME_LIGHT;

/// A named set of chart defaults (sizes, fonts, colors, palette). Charts copy
/// these values in `fill_theme` before user options are applied; custom themes
/// are registered with [`add_theme`] and referenced by name.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]

pub struct Theme {
    /// Whether this is a light theme.
    pub is_light: bool,
    /// Default font family.
    pub font_family: String,
    /// Default chart margin.
    pub margin: Box,
    /// Default canvas width.
    pub width: f32,
    /// Default canvas height.
    pub height: f32,
    /// Default background color.
    pub background_color: Color,

    /// Defaults of the title.
    pub title: TitleConfig,
    /// Defaults of the sub-title.
    pub sub_title: TitleConfig,
    /// Defaults of the legend.
    pub legend: LegendConfig,
    /// Defaults of the x axis. Its `data` are the labels of a chart: what a
    /// theme has there is not used.
    pub x_axis: XAxisConfig,
    /// Defaults of every y axis.
    pub y_axis: YAxisConfig,
    /// Defaults of the grid lines.
    pub grid: GridConfig,
    /// Defaults of the series. Without a `symbol`, the points of a line are
    /// circles of the stroke width, filled with the background color.
    pub series: SeriesConfig,

    /// Texts written over every chart of the theme: a copyright line, a
    /// watermark. The `texts` of a chart's options stand in for them.
    #[serde(default)]
    pub texts: Vec<TextConfig>,

    /// Default table header background color.
    pub table_header_color: Color,
    /// Default table body background colors.
    pub table_body_colors: Vec<Color>,
    /// Default table border color.
    pub table_border_color: Color,
}

fn build_light_theme() -> Theme {
    let x_axis_color = (110, 112, 121).into();
    let font_color: Color = (70, 70, 70).into();
    Theme {
        is_light: true,
        font_family: DEFAULT_FONT_FAMILY.to_string(),
        margin: (5.0).into(),
        width: DEFAULT_WIDTH,
        height: DEFAULT_HEIGHT,
        background_color: Color::white(),
        title: TitleConfig {
            font: FontConfig {
                size: 18.0,
                color: font_color,
                weight: Some("bold".to_string()),
            },
            margin: None,
            align: Align::Center,
            height: DEFAULT_TITLE_HEIGHT,
            ..Default::default()
        },
        sub_title: TitleConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: font_color,
                ..Default::default()
            },
            margin: None,
            align: Align::Center,
            height: DEFAULT_SUB_TITLE_HEIGHT,
            ..Default::default()
        },
        legend: LegendConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: font_color,
                ..Default::default()
            },
            align: Align::Center,
            margin: None,
            ..Default::default()
        },
        x_axis: XAxisConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: x_axis_color,
                ..Default::default()
            },
            stroke_color: x_axis_color,
            name_gap: DEFAULT_X_AXIS_NAME_GAP,
            height: DEFAULT_X_AXIS_HEIGHT,
            ..Default::default()
        },
        y_axis: YAxisConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: x_axis_color,
                ..Default::default()
            },
            stroke_color: Color::transparent(),
            split_number: DEFAULT_Y_AXIS_SPLIT_NUMBER,
            name_gap: DEFAULT_Y_AXIS_NAME_GAP,
            ..Default::default()
        },
        grid: GridConfig {
            stroke_color: (224, 230, 242).into(),
            stroke_width: 1.0,
            ..Default::default()
        },
        series: SeriesConfig {
            label: SeriesLabelConfig {
                font: FontConfig {
                    size: DEFAULT_FONT_SIZE,
                    color: font_color,
                    ..Default::default()
                },
                ..Default::default()
            },
            stroke_width: DEFAULT_SERIES_STROKE_WIDTH,
            colors: vec![
                "#5470c6".into(),
                "#91cc75".into(),
                "#fac858".into(),
                "#ee6666".into(),
                "#73c0de".into(),
                "#3ba272".into(),
                "#fc8452".into(),
                "#9a60b4".into(),
                "#ea7ccc".into(),
            ],
            ..Default::default()
        },
        texts: vec![],
        table_header_color: (242, 243, 245).into(),
        table_body_colors: vec![(255, 255, 255).into()],
        table_border_color: (229, 230, 235).into(),
    }
}

fn build_dark_theme() -> Theme {
    let x_axis_color = (185, 184, 206).into();
    let bg_color = (16, 12, 42).into();

    let font_color: Color = (238, 238, 238).into();
    Theme {
        is_light: false,
        font_family: DEFAULT_FONT_FAMILY.to_string(),
        margin: (5.0).into(),
        width: DEFAULT_WIDTH,
        height: DEFAULT_HEIGHT,
        background_color: bg_color,
        title: TitleConfig {
            font: FontConfig {
                size: 18.0,
                color: font_color,
                weight: Some("bold".to_string()),
            },
            margin: None,
            align: Align::Center,
            height: DEFAULT_TITLE_HEIGHT,
            ..Default::default()
        },
        sub_title: TitleConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: font_color,
                ..Default::default()
            },
            margin: None,
            align: Align::Center,
            height: DEFAULT_SUB_TITLE_HEIGHT,
            ..Default::default()
        },
        legend: LegendConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: font_color,
                ..Default::default()
            },
            align: Align::Center,
            margin: None,
            ..Default::default()
        },
        x_axis: XAxisConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: x_axis_color,
                ..Default::default()
            },
            stroke_color: x_axis_color,
            name_gap: DEFAULT_X_AXIS_NAME_GAP,
            height: DEFAULT_X_AXIS_HEIGHT,
            ..Default::default()
        },
        y_axis: YAxisConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: x_axis_color,
                ..Default::default()
            },
            stroke_color: Color::transparent(),
            split_number: DEFAULT_Y_AXIS_SPLIT_NUMBER,
            name_gap: DEFAULT_Y_AXIS_NAME_GAP,
            ..Default::default()
        },
        grid: GridConfig {
            stroke_color: (71, 71, 83).into(),
            stroke_width: 1.0,
            ..Default::default()
        },
        series: SeriesConfig {
            label: SeriesLabelConfig {
                font: FontConfig {
                    size: DEFAULT_FONT_SIZE,
                    color: font_color,
                    ..Default::default()
                },
                ..Default::default()
            },
            stroke_width: DEFAULT_SERIES_STROKE_WIDTH,
            colors: vec![
                "#5470c6".into(),
                "#91cc75".into(),
                "#fac858".into(),
                "#ee6666".into(),
                "#73c0de".into(),
                "#3ba272".into(),
                "#fc8452".into(),
                "#9a60b4".into(),
                "#ea7ccc".into(),
            ],
            ..Default::default()
        },
        texts: vec![],
        table_header_color: bg_color,
        table_body_colors: vec![bg_color.with_alpha(230)],
        table_border_color: (100, 100, 100).into(),
    }
}

fn build_ant_theme() -> Theme {
    let x_axis_color = (110, 112, 121).into();

    let font_color: Color = (70, 70, 70).into();
    Theme {
        is_light: true,
        font_family: DEFAULT_FONT_FAMILY.to_string(),
        margin: (5.0).into(),
        width: DEFAULT_WIDTH,
        height: DEFAULT_HEIGHT,
        background_color: Color::white(),
        title: TitleConfig {
            font: FontConfig {
                size: 18.0,
                color: font_color,
                weight: Some("bold".to_string()),
            },
            margin: None,
            align: Align::Center,
            height: DEFAULT_TITLE_HEIGHT,
            ..Default::default()
        },
        sub_title: TitleConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: font_color,
                ..Default::default()
            },
            margin: None,
            align: Align::Center,
            height: DEFAULT_SUB_TITLE_HEIGHT,
            ..Default::default()
        },
        legend: LegendConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: font_color,
                ..Default::default()
            },
            align: Align::Center,
            margin: None,
            ..Default::default()
        },
        x_axis: XAxisConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: x_axis_color,
                ..Default::default()
            },
            stroke_color: x_axis_color,
            name_gap: DEFAULT_X_AXIS_NAME_GAP,
            height: DEFAULT_X_AXIS_HEIGHT,
            ..Default::default()
        },
        y_axis: YAxisConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: x_axis_color,
                ..Default::default()
            },
            stroke_color: Color::transparent(),
            split_number: DEFAULT_Y_AXIS_SPLIT_NUMBER,
            name_gap: DEFAULT_Y_AXIS_NAME_GAP,
            ..Default::default()
        },
        grid: GridConfig {
            stroke_color: (224, 230, 242).into(),
            stroke_width: 1.0,
            ..Default::default()
        },
        series: SeriesConfig {
            label: SeriesLabelConfig {
                font: FontConfig {
                    size: DEFAULT_FONT_SIZE,
                    color: font_color,
                    ..Default::default()
                },
                ..Default::default()
            },
            stroke_width: DEFAULT_SERIES_STROKE_WIDTH,
            colors: vec![
                "#5b8ff9".into(),
                "#5ad8a6".into(),
                "#5d7092".into(),
                "#f6bd16".into(),
                "#6f5ef9".into(),
                "#6dc8ec".into(),
                "#945fb9".into(),
                "#ff9845".into(),
            ],
            ..Default::default()
        },
        texts: vec![],
        table_header_color: (250, 250, 250).into(),
        table_body_colors: vec![(255, 255, 255).into()],
        table_border_color: (239, 239, 244).into(),
    }
}

fn build_vintage_theme() -> Theme {
    let x_axis_color = (0, 0, 0).into();

    let font_color: Color = (51, 51, 51).into();
    Theme {
        is_light: true,
        font_family: DEFAULT_FONT_FAMILY.to_string(),
        margin: (5.0).into(),
        width: DEFAULT_WIDTH,
        height: DEFAULT_HEIGHT,
        background_color: (254, 248, 239).into(),
        title: TitleConfig {
            font: FontConfig {
                size: 18.0,
                color: font_color,
                weight: Some("bold".to_string()),
            },
            margin: None,
            align: Align::Center,
            height: DEFAULT_TITLE_HEIGHT,
            ..Default::default()
        },
        sub_title: TitleConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: font_color,
                ..Default::default()
            },
            margin: None,
            align: Align::Center,
            height: DEFAULT_SUB_TITLE_HEIGHT,
            ..Default::default()
        },
        legend: LegendConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: font_color,
                ..Default::default()
            },
            align: Align::Center,
            margin: None,
            ..Default::default()
        },
        x_axis: XAxisConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: x_axis_color,
                ..Default::default()
            },
            stroke_color: x_axis_color,
            name_gap: DEFAULT_X_AXIS_NAME_GAP,
            height: DEFAULT_X_AXIS_HEIGHT,
            ..Default::default()
        },
        y_axis: YAxisConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: x_axis_color,
                ..Default::default()
            },
            stroke_color: Color::transparent(),
            split_number: DEFAULT_Y_AXIS_SPLIT_NUMBER,
            name_gap: DEFAULT_Y_AXIS_NAME_GAP,
            ..Default::default()
        },
        grid: GridConfig {
            stroke_color: (224, 230, 242).into(),
            stroke_width: 1.0,
            ..Default::default()
        },
        series: SeriesConfig {
            label: SeriesLabelConfig {
                font: FontConfig {
                    size: DEFAULT_FONT_SIZE,
                    color: font_color,
                    ..Default::default()
                },
                ..Default::default()
            },
            stroke_width: DEFAULT_SERIES_STROKE_WIDTH,
            colors: vec![
                "#d87c7c".into(),
                "#919e8b".into(),
                "#d7ab82".into(),
                "#6e7074".into(),
                "#61a0a8".into(),
                "#efa18d".into(),
                "#787464".into(),
                "#cc7e63".into(),
                "#724e58".into(),
                "#4b565b".into(),
            ],
            ..Default::default()
        },
        texts: vec![],
        table_header_color: (250, 250, 250).into(),
        table_body_colors: vec![(255, 255, 255).into()],
        table_border_color: (239, 239, 244).into(),
    }
}

fn build_shine_theme() -> Theme {
    let x_axis_color = (0, 0, 0).into();

    let font_color: Color = (51, 51, 51).into();
    Theme {
        is_light: true,
        font_family: DEFAULT_FONT_FAMILY.to_string(),
        margin: (5.0).into(),
        width: DEFAULT_WIDTH,
        height: DEFAULT_HEIGHT,
        background_color: (255, 255, 255).into(),
        title: TitleConfig {
            font: FontConfig {
                size: 18.0,
                color: font_color,
                weight: Some("bold".to_string()),
            },
            margin: None,
            align: Align::Center,
            height: DEFAULT_TITLE_HEIGHT,
            ..Default::default()
        },
        sub_title: TitleConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: font_color,
                ..Default::default()
            },
            margin: None,
            align: Align::Center,
            height: DEFAULT_SUB_TITLE_HEIGHT,
            ..Default::default()
        },
        legend: LegendConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: font_color,
                ..Default::default()
            },
            align: Align::Center,
            margin: None,
            ..Default::default()
        },
        x_axis: XAxisConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: x_axis_color,
                ..Default::default()
            },
            stroke_color: x_axis_color,
            name_gap: DEFAULT_X_AXIS_NAME_GAP,
            height: DEFAULT_X_AXIS_HEIGHT,
            ..Default::default()
        },
        y_axis: YAxisConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: x_axis_color,
                ..Default::default()
            },
            stroke_color: Color::transparent(),
            split_number: DEFAULT_Y_AXIS_SPLIT_NUMBER,
            name_gap: DEFAULT_Y_AXIS_NAME_GAP,
            ..Default::default()
        },
        grid: GridConfig {
            stroke_color: (224, 230, 242).into(),
            stroke_width: 1.0,
            ..Default::default()
        },
        series: SeriesConfig {
            label: SeriesLabelConfig {
                font: FontConfig {
                    size: DEFAULT_FONT_SIZE,
                    color: font_color,
                    ..Default::default()
                },
                ..Default::default()
            },
            stroke_width: DEFAULT_SERIES_STROKE_WIDTH,
            colors: vec![
                "#c12e34".into(),
                "#e6b600".into(),
                "#0098d9".into(),
                "#2b821d".into(),
                "#005eaa".into(),
                "#339ca8".into(),
                "#cda819".into(),
                "#32a487".into(),
            ],
            ..Default::default()
        },
        texts: vec![],
        table_header_color: (250, 250, 250).into(),
        table_body_colors: vec![(255, 255, 255).into()],
        table_border_color: (239, 239, 244).into(),
    }
}

fn build_walden_theme() -> Theme {
    let x_axis_color = (110, 112, 121).into();

    let font_color: Color = (70, 70, 70).into();
    Theme {
        is_light: true,
        font_family: DEFAULT_FONT_FAMILY.to_string(),
        margin: (5.0).into(),
        width: DEFAULT_WIDTH,
        height: DEFAULT_HEIGHT,
        background_color: Color::white(),
        title: TitleConfig {
            font: FontConfig {
                size: 18.0,
                color: font_color,
                weight: Some("bold".to_string()),
            },
            margin: None,
            align: Align::Center,
            height: DEFAULT_TITLE_HEIGHT,
            ..Default::default()
        },
        sub_title: TitleConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: font_color,
                ..Default::default()
            },
            margin: None,
            align: Align::Center,
            height: DEFAULT_SUB_TITLE_HEIGHT,
            ..Default::default()
        },
        legend: LegendConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: font_color,
                ..Default::default()
            },
            align: Align::Center,
            margin: None,
            ..Default::default()
        },
        x_axis: XAxisConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: x_axis_color,
                ..Default::default()
            },
            stroke_color: x_axis_color,
            name_gap: DEFAULT_X_AXIS_NAME_GAP,
            height: DEFAULT_X_AXIS_HEIGHT,
            ..Default::default()
        },
        y_axis: YAxisConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: x_axis_color,
                ..Default::default()
            },
            stroke_color: Color::transparent(),
            split_number: DEFAULT_Y_AXIS_SPLIT_NUMBER,
            name_gap: DEFAULT_Y_AXIS_NAME_GAP,
            ..Default::default()
        },
        grid: GridConfig {
            stroke_color: (224, 230, 242).into(),
            stroke_width: 1.0,
            ..Default::default()
        },
        series: SeriesConfig {
            label: SeriesLabelConfig {
                font: FontConfig {
                    size: DEFAULT_FONT_SIZE,
                    color: font_color,
                    ..Default::default()
                },
                ..Default::default()
            },
            stroke_width: DEFAULT_SERIES_STROKE_WIDTH,
            colors: vec![
                "#3fb1e3".into(),
                "#6be6c1".into(),
                "#626c91".into(),
                "#a0a7e6".into(),
                "#c4ebad".into(),
                "#96dee8".into(),
            ],
            ..Default::default()
        },
        texts: vec![],
        table_header_color: (250, 250, 250).into(),
        table_body_colors: vec![(255, 255, 255).into()],
        table_border_color: (239, 239, 244).into(),
    }
}

fn build_westeros_theme() -> Theme {
    let x_axis_color = (110, 112, 121).into();

    let font_color: Color = (70, 70, 70).into();
    Theme {
        is_light: true,
        font_family: DEFAULT_FONT_FAMILY.to_string(),
        margin: (5.0).into(),
        width: DEFAULT_WIDTH,
        height: DEFAULT_HEIGHT,
        background_color: Color::white(),
        title: TitleConfig {
            font: FontConfig {
                size: 18.0,
                color: font_color,
                weight: Some("bold".to_string()),
            },
            margin: None,
            align: Align::Center,
            height: DEFAULT_TITLE_HEIGHT,
            ..Default::default()
        },
        sub_title: TitleConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: font_color,
                ..Default::default()
            },
            margin: None,
            align: Align::Center,
            height: DEFAULT_SUB_TITLE_HEIGHT,
            ..Default::default()
        },
        legend: LegendConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: font_color,
                ..Default::default()
            },
            align: Align::Center,
            margin: None,
            ..Default::default()
        },
        x_axis: XAxisConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: x_axis_color,
                ..Default::default()
            },
            stroke_color: x_axis_color,
            name_gap: DEFAULT_X_AXIS_NAME_GAP,
            height: DEFAULT_X_AXIS_HEIGHT,
            ..Default::default()
        },
        y_axis: YAxisConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: x_axis_color,
                ..Default::default()
            },
            stroke_color: Color::transparent(),
            split_number: DEFAULT_Y_AXIS_SPLIT_NUMBER,
            name_gap: DEFAULT_Y_AXIS_NAME_GAP,
            ..Default::default()
        },
        grid: GridConfig {
            stroke_color: (224, 230, 242).into(),
            stroke_width: 1.0,
            ..Default::default()
        },
        series: SeriesConfig {
            label: SeriesLabelConfig {
                font: FontConfig {
                    size: DEFAULT_FONT_SIZE,
                    color: font_color,
                    ..Default::default()
                },
                ..Default::default()
            },
            stroke_width: DEFAULT_SERIES_STROKE_WIDTH,
            colors: vec![
                "#516b91".into(),
                "#59c4e6".into(),
                "#edafda".into(),
                "#93b7e3".into(),
                "#a5e7f0".into(),
                "#cbb0e3".into(),
            ],
            ..Default::default()
        },
        texts: vec![],
        table_header_color: (250, 250, 250).into(),
        table_body_colors: vec![(255, 255, 255).into()],
        table_border_color: (239, 239, 244).into(),
    }
}

fn build_chalk_theme() -> Theme {
    let x_axis_color = (170, 170, 170).into();

    let font_color: Color = (255, 255, 255).into();
    let bg_color: Color = (41, 52, 65).into();
    Theme {
        is_light: false,
        font_family: DEFAULT_FONT_FAMILY.to_string(),
        margin: (5.0).into(),
        width: DEFAULT_WIDTH,
        height: DEFAULT_HEIGHT,
        background_color: bg_color,
        title: TitleConfig {
            font: FontConfig {
                size: 18.0,
                color: font_color,
                weight: Some("bold".to_string()),
            },
            margin: None,
            align: Align::Center,
            height: DEFAULT_TITLE_HEIGHT,
            ..Default::default()
        },
        sub_title: TitleConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: font_color,
                ..Default::default()
            },
            margin: None,
            align: Align::Center,
            height: DEFAULT_SUB_TITLE_HEIGHT,
            ..Default::default()
        },
        legend: LegendConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: font_color,
                ..Default::default()
            },
            align: Align::Center,
            margin: None,
            ..Default::default()
        },
        x_axis: XAxisConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: x_axis_color,
                ..Default::default()
            },
            stroke_color: x_axis_color,
            name_gap: DEFAULT_X_AXIS_NAME_GAP,
            height: DEFAULT_X_AXIS_HEIGHT,
            ..Default::default()
        },
        y_axis: YAxisConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: x_axis_color,
                ..Default::default()
            },
            stroke_color: Color::transparent(),
            split_number: DEFAULT_Y_AXIS_SPLIT_NUMBER,
            name_gap: DEFAULT_Y_AXIS_NAME_GAP,
            ..Default::default()
        },
        grid: GridConfig {
            stroke_color: (41, 52, 65, 0).into(),
            stroke_width: 1.0,
            ..Default::default()
        },
        series: SeriesConfig {
            label: SeriesLabelConfig {
                font: FontConfig {
                    size: DEFAULT_FONT_SIZE,
                    color: font_color,
                    ..Default::default()
                },
                ..Default::default()
            },
            stroke_width: DEFAULT_SERIES_STROKE_WIDTH,
            colors: vec![
                "#fc97af".into(),
                "#87f7cf".into(),
                "#f7f494".into(),
                "#72ccff".into(),
                "#f7c5a0".into(),
                "#d4a4eb".into(),
                "#d2f5a6".into(),
                "#76f2f2".into(),
            ],
            ..Default::default()
        },
        texts: vec![],
        table_header_color: bg_color,
        table_body_colors: vec![bg_color.with_alpha(230)],
        table_border_color: (100, 100, 100).into(),
    }
}

fn build_grafana_theme() -> Theme {
    let x_axis_color = (185, 184, 206).into();

    let font_color: Color = (216, 217, 218).into();
    let bg_color = (31, 29, 29).into();
    Theme {
        is_light: false,
        font_family: DEFAULT_FONT_FAMILY.to_string(),
        margin: (5.0).into(),
        width: DEFAULT_WIDTH,
        height: DEFAULT_HEIGHT,
        background_color: bg_color,
        title: TitleConfig {
            font: FontConfig {
                size: 18.0,
                color: font_color,
                weight: Some("bold".to_string()),
            },
            margin: None,
            align: Align::Center,
            height: DEFAULT_TITLE_HEIGHT,
            ..Default::default()
        },
        sub_title: TitleConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: font_color,
                ..Default::default()
            },
            margin: None,
            align: Align::Center,
            height: DEFAULT_SUB_TITLE_HEIGHT,
            ..Default::default()
        },
        legend: LegendConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: font_color,
                ..Default::default()
            },
            align: Align::Center,
            margin: None,
            ..Default::default()
        },
        x_axis: XAxisConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: x_axis_color,
                ..Default::default()
            },
            stroke_color: x_axis_color,
            name_gap: DEFAULT_X_AXIS_NAME_GAP,
            height: DEFAULT_X_AXIS_HEIGHT,
            ..Default::default()
        },
        y_axis: YAxisConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: x_axis_color,
                ..Default::default()
            },
            stroke_color: Color::transparent(),
            split_number: DEFAULT_Y_AXIS_SPLIT_NUMBER,
            name_gap: DEFAULT_Y_AXIS_NAME_GAP,
            ..Default::default()
        },
        grid: GridConfig {
            stroke_color: (68, 67, 67).into(),
            stroke_width: 1.0,
            ..Default::default()
        },
        series: SeriesConfig {
            label: SeriesLabelConfig {
                font: FontConfig {
                    size: DEFAULT_FONT_SIZE,
                    color: font_color,
                    ..Default::default()
                },
                ..Default::default()
            },
            stroke_width: DEFAULT_SERIES_STROKE_WIDTH,
            colors: vec![
                "#7EB26D".into(),
                "#EAB839".into(),
                "#6ED0E0".into(),
                "#EF843C".into(),
                "#E24D42".into(),
                "#1F78C1".into(),
                "#705DA0".into(),
                "#508642".into(),
            ],
            ..Default::default()
        },
        texts: vec![],
        table_header_color: bg_color,
        table_body_colors: vec![bg_color.with_alpha(230)],
        table_border_color: (239, 239, 244).into(),
    }
}

fn build_shadcn_theme() -> Theme {
    let x_axis_color = (39, 39, 42).into();

    let font_color: Color = (161, 161, 170).into();
    let bg_color = (9, 9, 11).into();
    Theme {
        is_light: false,
        font_family: DEFAULT_FONT_FAMILY.to_string(),
        margin: (5.0).into(),
        width: DEFAULT_WIDTH,
        height: DEFAULT_HEIGHT,
        background_color: bg_color,
        title: TitleConfig {
            font: FontConfig {
                size: 18.0,
                color: font_color,
                weight: Some("bold".to_string()),
            },
            margin: None,
            align: Align::Center,
            height: DEFAULT_TITLE_HEIGHT,
            ..Default::default()
        },
        sub_title: TitleConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: font_color,
                ..Default::default()
            },
            margin: None,
            align: Align::Center,
            height: DEFAULT_SUB_TITLE_HEIGHT,
            ..Default::default()
        },
        legend: LegendConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: font_color,
                ..Default::default()
            },
            align: Align::Center,
            margin: None,
            ..Default::default()
        },
        x_axis: XAxisConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: font_color,
                ..Default::default()
            },
            stroke_color: x_axis_color,
            name_gap: DEFAULT_X_AXIS_NAME_GAP,
            height: DEFAULT_X_AXIS_HEIGHT,
            ..Default::default()
        },
        y_axis: YAxisConfig {
            font: FontConfig {
                size: DEFAULT_FONT_SIZE,
                color: font_color,
                ..Default::default()
            },
            stroke_color: Color::transparent(),
            split_number: DEFAULT_Y_AXIS_SPLIT_NUMBER,
            name_gap: DEFAULT_Y_AXIS_NAME_GAP,
            ..Default::default()
        },
        grid: GridConfig {
            stroke_color: (39, 39, 42).into(),
            stroke_width: 1.0,
            ..Default::default()
        },
        series: SeriesConfig {
            label: SeriesLabelConfig {
                font: FontConfig {
                    size: DEFAULT_FONT_SIZE,
                    color: font_color,
                    ..Default::default()
                },
                ..Default::default()
            },
            stroke_width: DEFAULT_SERIES_STROKE_WIDTH,
            colors: vec![
                "#2662d9".into(),
                "#e23670".into(),
                "#2eb88a".into(),
                "#e88c30".into(),
                "#af57db".into(),
                "#06b6d4".into(),
                "#3b86f7".into(),
                "#f17e92".into(),
            ],
            ..Default::default()
        },
        texts: vec![],
        table_header_color: bg_color.with_alpha(230),
        table_body_colors: vec![bg_color],
        table_border_color: (39, 39, 42).into(),
    }
}

type Themes = HashMap<String, Arc<Theme>>;

#[derive(Debug)]
pub(crate) struct ThemeSlot {
    themes: Themes,
    digest: OnceLock<u64>,
}

impl Clone for ThemeSlot {
    fn clone(&self) -> Self {
        let digest = OnceLock::new();
        if let Some(&v) = self.digest.get() {
            let _ = digest.set(v);
        }
        Self {
            themes: self.themes.clone(),
            digest,
        }
    }
}

impl ThemeSlot {
    fn from_themes(themes: Themes) -> Self {
        Self {
            themes,
            digest: OnceLock::new(),
        }
    }

    pub(crate) fn insert(&mut self, name: impl Into<String>, data: Theme) {
        self.themes.insert(name.into(), Arc::new(data));
        self.digest = OnceLock::new();
    }

    pub(crate) fn get(&self, name: &str) -> Arc<Theme> {
        if let Some(theme) = self.themes.get(name) {
            Arc::clone(theme)
        } else if let Some(light) = self.themes.get(THEME_LIGHT) {
            Arc::clone(light)
        } else {
            Arc::clone(&LIGHT_THEME_ARC)
        }
    }

    pub(crate) fn list_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.themes.keys().cloned().collect();
        names.sort_unstable();
        names
    }

    pub(crate) fn digest(&self) -> u64 {
        *self.digest.get_or_init(|| {
            let mut entries: Vec<(&str, &Arc<Theme>)> =
                self.themes.iter().map(|(k, v)| (k.as_str(), v)).collect();
            entries.sort_unstable_by(|a, b| a.0.cmp(b.0));
            let mut w = super::fingerprint::DigestWriter::new();
            for (name, theme) in entries {
                w.write_str(name);
                w.write_json(theme.as_ref());
            }
            w.finish()
        })
    }
}

static LIGHT_THEME_ARC: LazyLock<Arc<Theme>> = LazyLock::new(|| Arc::new(build_light_theme()));
static BUILTIN_THEME_SLOT: LazyLock<Arc<ThemeSlot>> = LazyLock::new(|| {
    let mut m = HashMap::new();
    m.insert("dark".to_string(), Arc::new(build_dark_theme()));
    m.insert("ant".to_string(), Arc::new(build_ant_theme()));
    m.insert("grafana".to_string(), Arc::new(build_grafana_theme()));
    m.insert("vintage".to_string(), Arc::new(build_vintage_theme()));
    m.insert("shine".to_string(), Arc::new(build_shine_theme()));
    m.insert("walden".to_string(), Arc::new(build_walden_theme()));
    m.insert("westeros".to_string(), Arc::new(build_westeros_theme()));
    m.insert("chalk".to_string(), Arc::new(build_chalk_theme()));
    m.insert("shadcn".to_string(), Arc::new(build_shadcn_theme()));
    m.insert("light".to_string(), Arc::clone(&LIGHT_THEME_ARC));
    Arc::new(ThemeSlot::from_themes(m))
});

static GLOBAL_THEME_SLOT: LazyLock<ArcSwap<ThemeSlot>> =
    LazyLock::new(|| ArcSwap::from_pointee((**BUILTIN_THEME_SLOT).clone()));

static THEME_GENERATION: AtomicU64 = AtomicU64::new(0);

pub(crate) fn builtin_theme_slot() -> &'static Arc<ThemeSlot> {
    &BUILTIN_THEME_SLOT
}

pub(crate) fn snapshot_global_theme_slot() -> Arc<ThemeSlot> {
    let _ = &*GLOBAL_THEME_SLOT;
    if global_theme_generation() == 0 {
        return Arc::clone(builtin_theme_slot());
    }
    GLOBAL_THEME_SLOT.load_full()
}

pub(crate) fn insert_theme_cow(slot: &mut Arc<ThemeSlot>, name: impl Into<String>, data: Theme) {
    Arc::make_mut(slot).insert(name, data);
}

/// Add theme of charts
pub fn add_theme(name: &str, data: Theme) {
    let name = name.to_string();
    // Added to the themes as they are when the new set is swapped in: one
    // added from another thread at the same time is kept, not written over.
    GLOBAL_THEME_SLOT.rcu(|slot| {
        let mut next = (**slot).clone();
        next.insert(name.clone(), data.clone());
        next
    });
    THEME_GENERATION.fetch_add(1, Ordering::Release);
}

#[inline]
pub(crate) fn global_theme_generation() -> u64 {
    THEME_GENERATION.load(Ordering::Acquire)
}

pub(crate) fn global_theme_registry_digest() -> (u64, u64) {
    let _ = &*GLOBAL_THEME_SLOT;
    // Read generation before snapshot so a concurrent write never tags stale
    // data with a newer generation.
    let generation = global_theme_generation();
    let slot = GLOBAL_THEME_SLOT.load();
    (generation, slot.digest())
}

/// Get the theme of charts
pub fn get_theme(theme: &str) -> Arc<Theme> {
    if let Some(resolved) = super::env::try_with_active_themes(|slot| slot.get(theme)) {
        return resolved;
    }
    GLOBAL_THEME_SLOT.load().get(theme)
}

/// Returns all built-in theme names in deterministic order.
///
/// Unlike [`list_registered_themes`] (and [`list_theme_name`]), this returns a
/// static slice of the 10 built-in themes without runtime themes registered via
/// [`add_theme`].
pub fn list_themes() -> &'static [&'static str] {
    BUILTIN_THEMES
}

/// Returns all currently registered theme names (the 10 built-in themes plus
/// any custom themes added via [`add_theme`]) in sorted order.
pub fn list_registered_themes() -> Vec<String> {
    if let Some(names) = super::env::try_with_active_themes(|slot| slot.list_names()) {
        return names;
    }
    GLOBAL_THEME_SLOT.load().list_names()
}

/// Historical alias for [`list_registered_themes`].
pub fn list_theme_name() -> Vec<String> {
    list_registered_themes()
}

/// Resolves a `"theme"` JSON value (theme name string, empty/null for the
/// default theme, or an inline override object `{"extends": ..., ...}`) into a
/// concrete [`Theme`] without touching the global theme registry.
pub fn resolve_theme_value(value: &serde_json::Value) -> super::error::Result<Theme> {
    match value {
        serde_json::Value::Null | serde_json::Value::String(_) | serde_json::Value::Object(_) => {
            let registry = super::codec::ActiveRegistryLookup;
            let mut ctx = super::codec::EvalCtx::new(super::codec::DecodeMode::FailFast, &registry);
            let resolved = super::codec::shared::resolve_theme_value_with_lookup(value, &mut ctx);
            ctx.take_first_error()?;
            Ok((*resolved.expect("resolved theme on Ok").0).clone())
        }
        _ => Err(super::error::Error::Params {
            message: "field `theme` must be a theme name string or inline theme object".to_string(),
        }),
    }
}

/// Resolves a `"dark_theme"` JSON value (theme name string or inline
/// color-only override object `{"extends": "dark", ...}`) into a [`Theme`]
/// without mutating the global registry.
pub fn resolve_dark_theme_value(value: &serde_json::Value) -> super::error::Result<Theme> {
    match value {
        serde_json::Value::Null => Ok((*get_theme(THEME_DARK)).clone()),
        serde_json::Value::String(name) => {
            super::base::check_theme_name(name)?;
            let resolved_name = if name.is_empty() {
                THEME_DARK
            } else {
                name.as_str()
            };
            Ok((*get_theme(resolved_name)).clone())
        }
        serde_json::Value::Object(obj) => {
            let base_name = match obj.get("extends") {
                None | Some(serde_json::Value::Null) => THEME_DARK.to_string(),
                Some(serde_json::Value::String(s)) => {
                    super::base::check_theme_name(s)?;
                    if s.is_empty() {
                        THEME_DARK.to_string()
                    } else {
                        s.clone()
                    }
                }
                Some(_) => {
                    return Err(super::error::Error::Params {
                        message: "field `extends` must be a string".to_string(),
                    });
                }
            };
            let mut theme = (*get_theme(&base_name)).clone();
            let registry = super::codec::ActiveRegistryLookup;
            let mut ctx = super::codec::EvalCtx::new(super::codec::DecodeMode::FailFast, &registry);
            super::codec::evaluate_object(
                &super::codec::shared::DARK_THEME_OBJECT_SPEC,
                &mut theme,
                value,
                &mut ctx,
                0,
            );
            ctx.take_first_error()?;
            Ok(theme)
        }
        _ => Err(super::error::Error::Params {
            message:
                "field `dark_theme` must be a theme name string or inline color override object"
                    .to_string(),
        }),
    }
}

/// Get default theme
pub fn get_default_theme_name() -> String {
    LIGHT_THEME_NAME.to_string()
}

#[cfg(test)]
mod tests {
    use super::{get_theme, list_themes};

    #[test]
    fn builtin_themes_have_consistent_luminance_and_visible_colors() {
        for &name in list_themes() {
            let theme = get_theme(name);
            assert_eq!(
                theme.is_light,
                theme.background_color.is_light(),
                "theme {name:?} is_light={} disagrees with background luminance",
                theme.is_light
            );
            let bg = theme.background_color;
            for (idx, c) in theme.series.colors.iter().enumerate() {
                let dr = c.r as f32 - bg.r as f32;
                let dg = c.g as f32 - bg.g as f32;
                let db = c.b as f32 - bg.b as f32;
                let dist = (dr * dr + dg * dg + db * db).sqrt();
                assert!(
                    dist >= 40.0,
                    "theme {name:?} series color[{idx}] ({}) has low contrast ({dist:.1}) against bg ({})",
                    c.hex(),
                    bg.hex()
                );
            }
        }
    }
}
