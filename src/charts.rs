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

/// Compares `$actual` with the snapshot file `asset/$path`.
///
/// Run the suite with `UPDATE_SNAPSHOTS=1` to rewrite the snapshots from the
/// current output instead of comparing, then review `git diff asset/`.
#[cfg(test)]
macro_rules! assert_snapshot {
    ($path:literal, $actual:expr $(,)?) => {{
        let actual: &str = &$actual;
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/asset/", $path);
        if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
            std::fs::write(file, actual).expect("write snapshot");
        } else {
            pretty_assertions::assert_eq!(
                include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/asset/", $path)),
                actual
            );
        }
    }};
}

/// Writes a generated file under `asset/` only when `UPDATE_SNAPSHOTS=1` is
/// set, so a plain test run never dirties the checked-in preview images.
#[cfg(test)]
#[allow(dead_code)]
pub(crate) fn save_test_asset(path: &str, data: &[u8]) {
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
        let file = format!("{}/asset/{}", env!("CARGO_MANIFEST_DIR"), path);
        std::fs::write(file, data).expect("write asset");
    }
}

mod adaptive;
mod bar_chart;
mod base;
mod box_plot_chart;
mod bullet_chart;
#[cfg(feature = "c4")]
mod c4;
mod calendar_chart;
mod candlestick_chart;
mod canvas;
mod chord_chart;
pub(crate) mod codec;
mod color;
mod common;
mod compact;
mod component;
#[cfg(feature = "d2")]
mod d2;
#[cfg(feature = "dbml")]
mod dbml;
pub(crate) mod diag;
#[cfg(any(
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "wavedrom",
    feature = "svgbob",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
pub(crate) mod diagram;
pub(crate) mod diagram_frontend;
mod diagram_lang;
#[cfg(feature = "dot")]
mod dot;
#[cfg(feature = "raster")]
mod encoder;
pub(crate) mod entry;
mod env;
mod error;
mod error_codes;
mod fingerprint;
mod font;
mod funnel_chart;
mod gantt_chart;
mod gauge_chart;
mod graph_chart;
mod heatmap_chart;
mod histogram_chart;
mod horizontal_bar_chart;
mod kde;
pub(crate) mod layout;
pub(crate) mod limits;
mod line_chart;
mod lines_chart;
mod map_chart;
mod markdown;
#[cfg(feature = "mermaid")]
mod mermaid;
mod multi_chart;
mod parallel_chart;
mod path;
#[cfg(feature = "pdf")]
mod pdf;
mod pie_chart;
#[cfg(feature = "plantuml")]
mod plantuml;
mod polar_bar_chart;
mod radar_chart;
mod sankey_chart;
mod scatter_chart;
mod scatter_solver;
mod schema;
mod schema_doc;
mod sketch;
#[cfg(feature = "sources")]
mod sources;
mod stat_chart;
mod sunburst_chart;
#[cfg(feature = "svgbob")]
mod svgbob;
mod table_chart;
mod theme;
mod theme_river_chart;
mod timeline_chart;
mod tree_chart;
mod treemap_chart;
mod util;
mod venn_chart;
mod waterfall_chart;
#[cfg(feature = "wavedrom")]
mod wavedrom;
mod word_cloud_chart;
mod x_axis;

pub use bar_chart::BarChart;
pub use base::ChartBase;
pub use box_plot_chart::{BoxPlotChart, BoxPlotSeries, ViolinSeries};
pub use bullet_chart::{Bullet, BulletChart};
pub use canvas::Canvas;
pub use color::Color;
pub use common::{
    Align, AnimationConfig, AxisLabelOverflow, AxisScale, AxisType, BarStyle, BoxPlotStyle,
    EndLabelPosition, Fill, FontConfig, GridConfig, IcicleOrient, LegendConfig, LineStep, MarkArea,
    MarkLine, MarkLineCategory, MarkPoint, MarkPointCategory, Position, Series, SeriesBand,
    SeriesCategory, SeriesConfig, SeriesLabel, SeriesLabelConfig, SketchConfig, SunburstLayout,
    Symbol, TextConfig, TitleConfig, TooltipConfig, XAxisConfig, YAxisConfig,
};
pub use compact::compact_svg;
pub use component::{
    Arrow, Axis, Bubble, Circle, Component, Grid, Legend, LegendCategory, Line, Pie, Polygon,
    Polyline, RawPath, Rect, Ribbon, Sector, Shape, SmoothBand, SmoothLine, SmoothLineFill,
    StraightLine, StraightLineFill, Text, TextSpan, svg_with_accessibility,
};
#[cfg(feature = "raster")]
pub use encoder::*;
pub use error::{Error, Result};
pub use error_codes::{CodeInfo, FeatureTagInfo, error_codes, feature_tags};
pub use fingerprint::render_fingerprint;
#[cfg(feature = "pdf")]
pub use pdf::*;

#[cfg(feature = "c4")]
pub use c4::{C4Chart, c4_to_svg, c4_to_svg_with_theme, c4_validate};
pub use calendar_chart::CalendarChart;
pub use candlestick_chart::{CandlestickChart, CandlestickStyle};
pub use chord_chart::{ChordChart, ChordLink, ChordNode};
#[cfg(feature = "d2")]
pub use d2::{D2Chart, d2_to_svg, d2_to_svg_with_theme, d2_validate};
#[cfg(feature = "dbml")]
pub use dbml::{DbmlChart, dbml_to_svg, dbml_to_svg_with_theme, dbml_validate};
pub use diagram_lang::{
    DiagramIssue, DiagramLanguage, DiagramLanguageInfo, DiagramRenderOptions, DiagramRepairOutcome,
    DiagramSeverity, DiagramValidation, diagram_to_svg, diagram_to_svg_with_theme,
    list_diagram_languages, render_diagram, render_diagram_with_limits, repair_diagram,
    repair_diagram_with_limits, validate_diagram, validate_diagram_with_limits,
};
#[cfg(feature = "dot")]
pub use dot::{DotChart, dot_to_svg, dot_to_svg_with_theme, dot_validate};
pub use env::ChartEnv;
pub use font::{
    DEFAULT_FONT_DATA, DEFAULT_FONT_FAMILY, add_font_buffers, add_font_files, add_fonts,
    get_font_families, measure_text_width_family,
};
pub use funnel_chart::FunnelChart;
pub use gantt_chart::{GanttChart, GanttTask};
pub use gauge_chart::GaugeChart;
pub use graph_chart::{GraphChart, GraphLink, GraphNode};
pub use heatmap_chart::{HeatmapChart, HeatmapData, HeatmapSeries, HeatmapSymbol};
pub use histogram_chart::HistogramChart;
pub use horizontal_bar_chart::HorizontalBarChart;
pub use line_chart::LineChart;
pub use lines_chart::{FlowLine, LinesChart};
pub use map_chart::{
    MapChart, MapPoint, MapProjection, MapRegion, list_geo_json, register_geo_json,
};
pub use markdown::{
    MarkdownImage, MarkdownIssue, MarkdownMode, MarkdownOptions, MarkdownOutput, render_markdown,
};
#[cfg(feature = "mermaid")]
pub use mermaid::{
    MermaidCapabilities, MermaidChart, mermaid_capabilities, mermaid_to_svg,
    mermaid_to_svg_with_theme, mermaid_validate,
};
pub use multi_chart::{ChildChart, MultiChart};
pub use parallel_chart::ParallelChart;
// Drawing helpers: public for compatibility, but not part of the documented
// chart API.
#[doc(hidden)]
pub use path::{QuadraticBezier, SmoothCurve};
pub use pie_chart::PieChart;
#[cfg(feature = "plantuml")]
pub use plantuml::{
    PlantUmlChart, plantuml_to_svg, plantuml_to_svg_with_theme, plantuml_validate,
    plantuml_validate_with_warnings,
};
pub use polar_bar_chart::{PolarAxis, PolarBarChart};
pub use radar_chart::{RadarChart, RadarIndicator, RadarShape};
pub use sankey_chart::{SankeyChart, SankeyLink, SankeyNode};
pub use scatter_chart::{DensityContour, MarginalHistogram, Regression, ScatterChart};
pub use schema::{
    AppliedFix, ChartInfo, DisambiguationRule, RenderLimits, RepairOptions, RepairOutcome,
    SchemaLevel, ValidationIssue, chart_catalog, chart_disambiguation_rules, chart_example,
    chart_json_schema, chart_json_schema_with, list_chart_types, render_chart_from_json,
    render_chart_from_json_with_limits, render_chart_from_value,
    render_chart_from_value_with_limits, repair_chart_json, repair_chart_json_with_limits,
    repair_chart_json_with_options, validate_chart_json, validate_chart_json_with_limits,
};
#[cfg(feature = "sources")]
pub use sources::{
    ConvertedDiagram, SourceFormat, SourceFormatInfo, convert_and_render_source,
    convert_and_render_source_with_limits, convert_source, convert_source_with_limits,
    list_source_formats,
};
pub use stat_chart::{StatChart, StatItem};
pub use sunburst_chart::{SunburstChart, SunburstData};
#[cfg(feature = "svgbob")]
pub use svgbob::{SvgbobChart, svgbob_to_svg, svgbob_to_svg_with_theme, svgbob_validate};
pub use table_chart::{
    SparklineType, TableBodyConfig, TableCellStyle, TableChart, TableHeaderConfig, TableSparkline,
};
pub use theme::Theme;
pub use theme::{
    THEME_ANT, THEME_CHALK, THEME_DARK, THEME_GRAFANA, THEME_LIGHT, THEME_SHADCN, THEME_SHINE,
    THEME_VINTAGE, THEME_WALDEN, THEME_WESTEROS, add_theme, get_theme, list_registered_themes,
    list_theme_name, list_themes, resolve_dark_theme_value, resolve_theme_value,
};
pub use theme_river_chart::ThemeRiverChart;
pub use timeline_chart::{TimelineChart, TimelinePeriod};
pub use tree_chart::{TreeChart, TreeData};
pub use treemap_chart::TreemapChart;
#[doc(hidden)]
pub use util::{AxisValues, convert_to_points, get_quadrant};
pub use util::{Box, Margin, NIL_VALUE, Point, format_string};
pub use venn_chart::{VennChart, VennData};
pub use waterfall_chart::{WaterfallChart, WaterfallData};
#[cfg(feature = "wavedrom")]
pub use wavedrom::{WaveDromChart, wavedrom_to_svg, wavedrom_to_svg_with_theme, wavedrom_validate};
pub use word_cloud_chart::{WordCloudChart, WordCloudItem};

/// Behavior shared by every chart type, so mixed charts can be held and
/// rendered uniformly (e.g. `Vec<Box<dyn Chart>>`).
pub trait Chart {
    /// Renders the chart to an SVG string.
    fn svg(&self) -> Result<String>;
    /// Creates the chart from a JSON string.
    fn from_json(json: &str) -> Result<Self>
    where
        Self: Sized;

    #[doc(hidden)]
    fn chart_type_name() -> Option<&'static str>
    where
        Self: Sized,
    {
        None
    }

    #[doc(hidden)]
    fn from_json_value(value: &serde_json::Value, raw_json: &str) -> Result<Self>
    where
        Self: Sized,
    {
        let _ = value;
        Self::from_json(raw_json)
    }

    #[doc(hidden)]
    fn check_decoded_envelope(&self, _limits: &RenderLimits) -> Result<()>
    where
        Self: Sized,
    {
        Ok(())
    }
}

/// Renders any typed [`Chart`] (or `dyn Chart`) to an SVG string while
/// enforcing `limits` across all seven [`RenderLimits`] dimensions.
pub fn render_chart_with_limits<C: Chart + ?Sized>(
    chart: &C,
    limits: &RenderLimits,
) -> Result<String> {
    let guard = limits::LimitsGuard::enter_typed(limits);
    let svg = chart.svg()?;
    if guard.should_check_typed_svg_bytes() {
        limits::check_svg_bytes(&svg)?;
    }
    Ok(svg)
}

macro_rules! impl_chart {
    ($(($chart:ty, $slug:literal)),+ $(,)?) => {
        $(
            impl Chart for $chart {
                fn svg(&self) -> Result<String> {
                    <$chart>::svg(self)
                }
                fn from_json(json: &str) -> Result<Self> {
                    <$chart>::from_json(json)
                }
                fn chart_type_name() -> Option<&'static str> {
                    Some($slug)
                }
                fn from_json_value(value: &serde_json::Value, _raw_json: &str) -> Result<Self> {
                    <$chart>::from_value_checked(value, false)
                }
                fn check_decoded_envelope(&self, limits: &RenderLimits) -> Result<()> {
                    adaptive::AdaptiveSceneHost::check_typed_envelope(self, limits)
                }
            }
        )+
    };
}
impl_chart!(
    (BarChart, "bar"),
    (BoxPlotChart, "box_plot"),
    (BulletChart, "bullet"),
    (CalendarChart, "calendar"),
    (CandlestickChart, "candlestick"),
    (ChordChart, "chord"),
    (FunnelChart, "funnel"),
    (GanttChart, "gantt"),
    (GaugeChart, "gauge"),
    (GraphChart, "graph"),
    (HeatmapChart, "heatmap"),
    (HistogramChart, "histogram"),
    (HorizontalBarChart, "horizontal_bar"),
    (LineChart, "line"),
    (LinesChart, "lines"),
    (MapChart, "map"),
    (MultiChart, "multi"),
    (ParallelChart, "parallel"),
    (PieChart, "pie"),
    (PolarBarChart, "polar_bar"),
    (RadarChart, "radar"),
    (SankeyChart, "sankey"),
    (ScatterChart, "scatter"),
    (StatChart, "stat"),
    (SunburstChart, "sunburst"),
    (TableChart, "table"),
    (ThemeRiverChart, "theme_river"),
    (TimelineChart, "timeline"),
    (TreeChart, "tree"),
    (TreemapChart, "treemap"),
    (VennChart, "venn"),
    (WaterfallChart, "waterfall"),
    (WordCloudChart, "word_cloud"),
);

macro_rules! impl_diagram_chart {
    ($feature:literal, $chart:ty, $slug:literal) => {
        #[cfg(feature = $feature)]
        impl Chart for $chart {
            fn svg(&self) -> Result<String> {
                <$chart>::svg(self)
            }
            fn from_json(json: &str) -> Result<Self> {
                <$chart>::from_json(json)
            }
            fn chart_type_name() -> Option<&'static str> {
                Some($slug)
            }
            fn from_json_value(value: &serde_json::Value, _raw_json: &str) -> Result<Self> {
                <$chart>::from_value_checked(value, false)
            }
        }
    };
}

impl_diagram_chart!("mermaid", MermaidChart, "mermaid");
impl_diagram_chart!("dot", DotChart, "dot");
impl_diagram_chart!("wavedrom", WaveDromChart, "wavedrom");
impl_diagram_chart!("svgbob", SvgbobChart, "svgbob");
impl_diagram_chart!("c4", C4Chart, "c4");
impl_diagram_chart!("dbml", DbmlChart, "dbml");
impl_diagram_chart!("plantuml", PlantUmlChart, "plantuml");
impl_diagram_chart!("d2", D2Chart, "d2");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chart_trait_type_names_match_list_chart_types() {
        let mut names = vec![
            BarChart::chart_type_name().unwrap(),
            BoxPlotChart::chart_type_name().unwrap(),
            BulletChart::chart_type_name().unwrap(),
            CalendarChart::chart_type_name().unwrap(),
            CandlestickChart::chart_type_name().unwrap(),
            ChordChart::chart_type_name().unwrap(),
            FunnelChart::chart_type_name().unwrap(),
            GanttChart::chart_type_name().unwrap(),
            GaugeChart::chart_type_name().unwrap(),
            GraphChart::chart_type_name().unwrap(),
            HeatmapChart::chart_type_name().unwrap(),
            HistogramChart::chart_type_name().unwrap(),
            HorizontalBarChart::chart_type_name().unwrap(),
            LineChart::chart_type_name().unwrap(),
            LinesChart::chart_type_name().unwrap(),
            MapChart::chart_type_name().unwrap(),
            MultiChart::chart_type_name().unwrap(),
            ParallelChart::chart_type_name().unwrap(),
            PieChart::chart_type_name().unwrap(),
            PolarBarChart::chart_type_name().unwrap(),
            RadarChart::chart_type_name().unwrap(),
            SankeyChart::chart_type_name().unwrap(),
            ScatterChart::chart_type_name().unwrap(),
            StatChart::chart_type_name().unwrap(),
            SunburstChart::chart_type_name().unwrap(),
            TableChart::chart_type_name().unwrap(),
            ThemeRiverChart::chart_type_name().unwrap(),
            TimelineChart::chart_type_name().unwrap(),
            TreeChart::chart_type_name().unwrap(),
            TreemapChart::chart_type_name().unwrap(),
            VennChart::chart_type_name().unwrap(),
            WaterfallChart::chart_type_name().unwrap(),
            WordCloudChart::chart_type_name().unwrap(),
        ];
        #[cfg(feature = "mermaid")]
        names.push(MermaidChart::chart_type_name().unwrap());
        #[cfg(feature = "dot")]
        names.push(DotChart::chart_type_name().unwrap());
        #[cfg(feature = "wavedrom")]
        names.push(WaveDromChart::chart_type_name().unwrap());
        #[cfg(feature = "svgbob")]
        names.push(SvgbobChart::chart_type_name().unwrap());
        #[cfg(feature = "c4")]
        names.push(C4Chart::chart_type_name().unwrap());
        #[cfg(feature = "dbml")]
        names.push(DbmlChart::chart_type_name().unwrap());
        #[cfg(feature = "plantuml")]
        names.push(PlantUmlChart::chart_type_name().unwrap());
        #[cfg(feature = "d2")]
        names.push(D2Chart::chart_type_name().unwrap());

        names.sort_unstable();
        assert_eq!(names.as_slice(), list_chart_types());
    }
}
