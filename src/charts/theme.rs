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

static LIGHT_THEME: LazyLock<Theme> = LazyLock::new(|| {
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
});

static DARK_THEME: LazyLock<Theme> = LazyLock::new(|| {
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
});

static ANT_THEME: LazyLock<Theme> = LazyLock::new(|| {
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
});

static VINTAGE_THEME: LazyLock<Theme> = LazyLock::new(|| {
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
});

static SHINE_THEME: LazyLock<Theme> = LazyLock::new(|| {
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
});

static WALDEN_THEME: LazyLock<Theme> = LazyLock::new(|| {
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
});

static WESTEROS_THEME: LazyLock<Theme> = LazyLock::new(|| {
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
});

static CHALK_THEME: LazyLock<Theme> = LazyLock::new(|| {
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
});

static GRAFANA_THEME: LazyLock<Theme> = LazyLock::new(|| {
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
});

static SHADCN_THEME: LazyLock<Theme> = LazyLock::new(|| {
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
});

type Themes = HashMap<String, Arc<Theme>>;
static LIGHT_THEME_ARC: LazyLock<Arc<Theme>> = LazyLock::new(|| Arc::new(LIGHT_THEME.clone()));
static THEME_MAP: LazyLock<ArcSwap<Themes>> = LazyLock::new(|| {
    let mut m = HashMap::new();
    m.insert("dark".to_string(), Arc::new(DARK_THEME.clone()));
    m.insert("ant".to_string(), Arc::new(ANT_THEME.clone()));
    m.insert("grafana".to_string(), Arc::new(GRAFANA_THEME.clone()));
    m.insert("vintage".to_string(), Arc::new(VINTAGE_THEME.clone()));
    m.insert("shine".to_string(), Arc::new(SHINE_THEME.clone()));
    m.insert("walden".to_string(), Arc::new(WALDEN_THEME.clone()));
    m.insert("westeros".to_string(), Arc::new(WESTEROS_THEME.clone()));
    m.insert("chalk".to_string(), Arc::new(CHALK_THEME.clone()));
    m.insert("shadcn".to_string(), Arc::new(SHADCN_THEME.clone()));
    m.insert("light".to_string(), Arc::clone(&LIGHT_THEME_ARC));
    ArcSwap::from_pointee(m)
});

static THEME_GENERATION: AtomicU64 = AtomicU64::new(0);

/// Add theme of charts
pub fn add_theme(name: &str, data: Theme) {
    let data = Arc::new(data);
    // Added to the themes as they are when the new set is swapped in: one
    // added from another thread at the same time is kept, not written over.
    THEME_MAP.rcu(|themes| {
        let mut m: Themes = (**themes).clone();
        m.insert(name.to_string(), data.clone());
        m
    });
    THEME_GENERATION.fetch_add(1, Ordering::Release);
}

#[inline]
pub(crate) fn theme_generation() -> u64 {
    THEME_GENERATION.load(Ordering::Acquire)
}

pub(crate) fn theme_registry_digest() -> (u64, u64) {
    let _ = &*THEME_MAP;
    // Read generation before snapshot so a concurrent write never tags stale
    // data with a newer generation.
    let generation = theme_generation();
    let themes = THEME_MAP.load();
    let mut entries: Vec<(&str, &Arc<Theme>)> =
        themes.iter().map(|(k, v)| (k.as_str(), v)).collect();
    entries.sort_unstable_by(|a, b| a.0.cmp(b.0));
    let mut w = super::fingerprint::DigestWriter::new();
    for (name, theme) in entries {
        w.write_str(name);
        let bytes = serde_json::to_vec(theme.as_ref()).unwrap_or_default();
        w.write_bytes(&bytes);
    }
    (generation, w.finish())
}

/// Get the theme of charts
pub fn get_theme(theme: &str) -> Arc<Theme> {
    if let Some(theme) = THEME_MAP.load().get(theme) {
        Arc::clone(theme)
    } else {
        Arc::clone(&LIGHT_THEME_ARC)
    }
}

/// Returns all built-in theme names in deterministic order.
///
/// Unlike [`list_theme_name`], this returns a static slice of the 10 built-in
/// themes without runtime themes registered via [`add_theme`].
pub fn list_themes() -> &'static [&'static str] {
    BUILTIN_THEMES
}

/// List the theme name
pub fn list_theme_name() -> Vec<String> {
    let mut names: Vec<String> = THEME_MAP.load().keys().cloned().collect();
    names.sort_unstable();
    names
}

/// Resolves a `"theme"` JSON value (theme name string, empty/null for the
/// default theme, or an inline override object `{"extends": ..., ...}`) into a
/// concrete [`Theme`] without touching the global theme registry.
pub fn resolve_theme_value(value: &serde_json::Value) -> super::error::Result<Theme> {
    match value {
        serde_json::Value::Null => Ok((*get_theme(&get_default_theme_name())).clone()),
        serde_json::Value::String(name) => {
            super::base::check_theme_name(name)?;
            let resolved_name = if name.is_empty() {
                get_default_theme_name()
            } else {
                name.clone()
            };
            Ok((*get_theme(&resolved_name)).clone())
        }
        serde_json::Value::Object(_) => {
            super::schema::validate(value, &[super::schema::THEME_OBJECT_FIELDS])?;
            let base_name = super::params::get_string_from_value(value, "extends")
                .filter(|s| !s.is_empty())
                .unwrap_or_else(get_default_theme_name);
            super::base::check_theme_name(&base_name)?;
            let mut theme = (*get_theme(&base_name)).clone();

            let explicit_is_light = super::params::get_bool_from_value(value, "is_light");
            if let Some(v) = explicit_is_light {
                theme.is_light = v;
            }
            if let Some(font_family) = super::params::get_string_from_value(value, "font_family") {
                theme.font_family = font_family;
            }
            if let Some(margin) = super::params::get_margin_from_value(value, "margin") {
                theme.margin = margin;
            }
            if let Some(width) = super::params::get_f32_from_value(value, "width") {
                theme.width = width;
            }
            if let Some(height) = super::params::get_f32_from_value(value, "height") {
                theme.height = height;
            }
            if let Some(bg) = super::params::get_color_from_value(value, "background_color") {
                theme.background_color = bg;
                if explicit_is_light.is_none() && !bg.is_transparent() {
                    theme.is_light = bg.is_light();
                }
            }

            super::base::apply_title_json(value, "title", &mut theme.title);
            super::base::apply_title_json(value, "sub_title", &mut theme.sub_title);
            super::base::apply_legend_json(value, &mut theme.legend);
            let _ = super::base::apply_x_axis_theme_json(value, &mut theme.x_axis);
            apply_y_axis_theme_json(value, &mut theme.y_axis);
            super::base::apply_grid_json(value, &mut theme.grid);
            super::base::apply_series_json(value, &mut theme.series);

            if let Some(texts) = super::params::get_texts_from_value(value, "texts") {
                theme.texts = texts;
            }
            if let Some(c) = super::params::get_color_from_value(value, "table_header_color") {
                theme.table_header_color = c;
            }
            if let Some(cs) = super::params::get_color_slice_from_value(value, "table_body_colors")
            {
                theme.table_body_colors = cs;
            }
            if let Some(c) = super::params::get_color_from_value(value, "table_border_color") {
                theme.table_border_color = c;
            }

            Ok(theme)
        }
        _ => Err(super::error::Error::Params {
            message: "field `theme` must be a theme name string or inline theme object".to_string(),
        }),
    }
}

fn apply_dark_theme_object_colors(value: &serde_json::Value, theme: &mut Theme) {
    let explicit_is_light = super::params::get_bool_from_value(value, "is_light");
    if let Some(v) = explicit_is_light {
        theme.is_light = v;
    }
    if let Some(bg) = super::params::get_color_from_value(value, "background_color") {
        theme.background_color = bg;
        if explicit_is_light.is_none() && !bg.is_transparent() {
            theme.is_light = bg.is_light();
        }
    }
    if let Some(c) = super::params::get_color_from_value(value, "title_font_color") {
        theme.title.font.color = c;
    }
    if let Some(c) = super::params::get_color_from_value(value, "sub_title_font_color") {
        theme.sub_title.font.color = c;
    }
    if let Some(c) = super::params::get_color_from_value(value, "legend_font_color") {
        theme.legend.font.color = c;
    }
    if let Some(c) = super::params::get_color_from_value(value, "x_axis_stroke_color") {
        theme.x_axis.stroke_color = c;
    }
    if let Some(c) = super::params::get_color_from_value(value, "x_axis_font_color") {
        theme.x_axis.font.color = c;
    }
    if let Some(c) = super::params::get_color_from_value(value, "y_axis_stroke_color") {
        theme.y_axis.stroke_color = c;
    }
    if let Some(c) = super::params::get_color_from_value(value, "y_axis_font_color") {
        theme.y_axis.font.color = c;
    }
    if let Some(c) = super::params::get_color_from_value(value, "grid_stroke_color") {
        theme.grid.stroke_color = c;
    }
    if let Some(cs) = super::params::get_color_slice_from_value(value, "series_colors") {
        theme.series.colors = cs;
    }
    if let Some(c) = super::params::get_color_from_value(value, "series_label_font_color") {
        theme.series.label.font.color = c;
    }
    if let Some(c) = super::params::get_color_from_value(value, "table_header_color") {
        theme.table_header_color = c;
    }
    if let Some(cs) = super::params::get_color_slice_from_value(value, "table_body_colors") {
        theme.table_body_colors = cs;
    }
    if let Some(c) = super::params::get_color_from_value(value, "table_border_color") {
        theme.table_border_color = c;
    }
}

fn copy_theme_colors(src: &Theme, dst: &mut Theme) {
    dst.is_light = src.is_light;
    dst.background_color = src.background_color;
    dst.title.font.color = src.title.font.color;
    dst.sub_title.font.color = src.sub_title.font.color;
    dst.legend.font.color = src.legend.font.color;
    dst.x_axis.stroke_color = src.x_axis.stroke_color;
    dst.x_axis.font.color = src.x_axis.font.color;
    dst.y_axis.stroke_color = src.y_axis.stroke_color;
    dst.y_axis.font.color = src.y_axis.font.color;
    dst.grid.stroke_color = src.grid.stroke_color;
    dst.series.colors = src.series.colors.clone();
    dst.series.label.font.color = src.series.label.font.color;
    dst.table_header_color = src.table_header_color;
    dst.table_body_colors = src.table_body_colors.clone();
    dst.table_border_color = src.table_border_color;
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
        serde_json::Value::Object(_) => {
            super::schema::validate(value, &[super::schema::DARK_THEME_OBJECT_FIELDS])?;
            let base_name = super::params::get_string_from_value(value, "extends")
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| THEME_DARK.to_string());
            super::base::check_theme_name(&base_name)?;
            let mut theme = (*get_theme(&base_name)).clone();
            apply_dark_theme_object_colors(value, &mut theme);
            Ok(theme)
        }
        _ => Err(super::error::Error::Params {
            message:
                "field `dark_theme` must be a theme name string or inline color override object"
                    .to_string(),
        }),
    }
}

/// Resolves the optional `"dark_theme"` key relative to `options`'s light
/// theme, checking theme geometry compatibility up front.
pub(crate) fn resolve_option_dark_theme(
    options: &serde_json::Value,
    light_theme: &Theme,
) -> super::error::Result<Option<Arc<Theme>>> {
    let light_base = match options.get("theme") {
        Some(obj @ serde_json::Value::Object(_)) => {
            let base_name = super::params::get_string_from_value(obj, "extends")
                .filter(|s| !s.is_empty())
                .unwrap_or_else(get_default_theme_name);
            Some(get_theme(&base_name))
        }
        _ => None,
    };

    match options.get("dark_theme") {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(name)) if name.is_empty() => Ok(None),
        Some(serde_json::Value::String(name)) => {
            super::base::check_theme_name(name)?;
            let dark = get_theme(name);
            let compare_light = light_base.as_deref().unwrap_or(light_theme);
            super::adaptive::check_themes_geometry_compatible(compare_light, &dark)?;
            if light_base.is_some() {
                let mut merged = light_theme.clone();
                copy_theme_colors(&dark, &mut merged);
                Ok(Some(Arc::new(merged)))
            } else {
                Ok(Some(dark))
            }
        }
        Some(val @ serde_json::Value::Object(_)) => {
            super::schema::validate(val, &[super::schema::DARK_THEME_OBJECT_FIELDS])?;
            let base_name = super::params::get_string_from_value(val, "extends")
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| THEME_DARK.to_string());
            super::base::check_theme_name(&base_name)?;
            let dark_base = get_theme(&base_name);
            let compare_light = light_base.as_deref().unwrap_or(light_theme);
            super::adaptive::check_themes_geometry_compatible(compare_light, &dark_base)?;
            let mut merged = light_theme.clone();
            copy_theme_colors(&dark_base, &mut merged);
            apply_dark_theme_object_colors(val, &mut merged);
            Ok(Some(Arc::new(merged)))
        }
        Some(_) => Err(super::error::Error::Params {
            message:
                "field `dark_theme` must be a theme name string or inline color override object"
                    .to_string(),
        }),
    }
}

fn apply_y_axis_theme_json(value: &serde_json::Value, target: &mut YAxisConfig) {
    if let Some(v) = super::params::get_f32_from_value(value, "y_axis_font_size") {
        target.font.size = v;
    }
    if let Some(v) = super::params::get_color_from_value(value, "y_axis_font_color") {
        target.font.color = v;
    }
    if let Some(v) = super::params::get_string_from_value(value, "y_axis_font_weight") {
        target.font.weight = Some(v);
    }
    if let Some(v) = super::params::get_color_from_value(value, "y_axis_stroke_color") {
        target.stroke_color = v;
    }
    if let Some(v) = super::params::get_f32_from_value(value, "y_axis_stroke_width") {
        target.stroke_width = Some(v);
    }
    if let Some(v) = super::params::get_f32_from_value(value, "y_axis_width") {
        target.width = Some(v);
    }
    if let Some(v) = super::params::get_usize_from_value(value, "y_axis_split_number") {
        target.split_number = v;
    }
    if let Some(v) = super::params::get_f32_from_value(value, "y_axis_name_gap") {
        target.name_gap = v;
    }
    if let Some(v) = super::params::get_align_from_value(value, "y_axis_name_align") {
        target.name_align = Some(v);
    }
    if let Some(v) = super::params::get_margin_from_value(value, "y_axis_margin") {
        target.margin = Some(v);
    }
    if let Some(v) = super::params::get_string_from_value(value, "y_axis_formatter") {
        target.formatter = Some(v);
    }
    if let Some(v) = super::params::get_usize_from_value(value, "y_axis_precision") {
        target.precision = Some(v);
    }
    if let Some(v) = super::params::get_f32_from_value(value, "y_axis_min") {
        target.min = Some(v);
    }
    if let Some(v) = super::params::get_f32_from_value(value, "y_axis_max") {
        target.max = Some(v);
    }
    if let Some(v) = super::params::get_axis_scale_from_value(value, "y_axis_scale") {
        target.scale = v;
    }
    if let Some(v) = super::params::get_string_from_value(value, "y_axis_title") {
        target.title = Some(v);
    }
    if let Some(v) = super::params::get_bool_from_value(value, "y_axis_inverse") {
        target.inverse = v;
    }
}

/// Resolves the `"theme"` key of a chart JSON options object without mutating
/// the global registry. Reuses the registry's `Arc<Theme>` when `"theme"` is a
/// string or omitted.
pub(crate) fn resolve_option_theme(
    options: &serde_json::Value,
) -> super::error::Result<Arc<Theme>> {
    match options.get("theme") {
        None | Some(serde_json::Value::Null) => Ok(get_theme(&get_default_theme_name())),
        Some(serde_json::Value::String(name)) => {
            super::base::check_theme_name(name)?;
            let default_name = get_default_theme_name();
            let resolved_name = if name.is_empty() {
                default_name.as_str()
            } else {
                name.as_str()
            };
            Ok(get_theme(resolved_name))
        }
        Some(other) => Ok(Arc::new(resolve_theme_value(other)?)),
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
