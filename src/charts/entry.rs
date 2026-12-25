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

//! Outer internal seam unifying all 33 default (and up to 41 feature-gated)
//! chart entries, static schema registry tables, universal frame projection,
//! `MultiChart` child decoding/placement/measurement, and typed rendering.

use std::sync::Arc;

#[cfg(feature = "c4")]
use super::C4Chart;
#[cfg(feature = "d2")]
use super::D2Chart;
#[cfg(feature = "dbml")]
use super::DbmlChart;
#[cfg(feature = "dot")]
use super::DotChart;
#[cfg(feature = "mermaid")]
use super::MermaidChart;
#[cfg(feature = "plantuml")]
use super::PlantUmlChart;
#[cfg(feature = "svgbob")]
use super::SvgbobChart;
#[cfg(feature = "wavedrom")]
use super::WaveDromChart;
use super::common::{AnimationConfig, SketchConfig};
use super::diagram_frontend::{RenderPayload, RenderedEntry};
use super::diagram_lang::DiagramLanguage;
use super::error::{Error, Result};
use super::params::{get_f32_from_value, get_usize_from_value};
use super::schema::*;
use super::theme::Theme;
use super::{
    BarChart, BoxPlotChart, BulletChart, CalendarChart, CandlestickChart, ChildChart, ChordChart,
    FunnelChart, GanttChart, GaugeChart, GraphChart, HeatmapChart, HistogramChart,
    HorizontalBarChart, LineChart, LinesChart, MapChart, MultiChart, ParallelChart, PieChart,
    PolarBarChart, RadarChart, SankeyChart, ScatterChart, StatChart, SunburstChart, TableChart,
    ThemeRiverChart, TimelineChart, TreeChart, TreemapChart, VennChart, WaterfallChart,
    WordCloudChart,
};

#[derive(Clone, Copy)]
enum EntryMetaText {
    Core {
        title: &'static str,
        description: &'static str,
    },
    #[cfg_attr(
        not(any(
            feature = "mermaid",
            feature = "dot",
            feature = "dbml",
            feature = "wavedrom",
            feature = "svgbob",
            feature = "plantuml",
            feature = "c4",
            feature = "d2"
        )),
        allow(dead_code)
    )]
    Diagram(DiagramLanguage),
}

/// Static descriptor for a single public chart type name.
pub(crate) struct ChartEntrySpec {
    pub(crate) name: &'static str,
    text: EntryMetaText,
    pub(crate) tables: &'static [&'static [Field]],
    pub(crate) required: &'static [&'static str],
}

impl ChartEntrySpec {
    pub(crate) fn title(&self) -> &'static str {
        match self.text {
            EntryMetaText::Core { title, .. } => title,
            EntryMetaText::Diagram(lang) => lang.spec().schema_title,
        }
    }

    pub(crate) fn description(&self) -> &'static str {
        match self.text {
            EntryMetaText::Core { description, .. } => description,
            EntryMetaText::Diagram(lang) => lang.spec().schema_description,
        }
    }
}

macro_rules! chart_catalog_specs {
    (
        @build
        types: [ $($t:tt)* ]
        children: [ $($ch:tt)* ]
        entries: [ $($e:tt)* ]
    ) => {
        pub(crate) const CHART_TYPES: &[&str] = &[ $($t)* ];
        pub(crate) const CHILD_CHART_TYPES: &[&str] = &[ $($ch)* ];
        pub(crate) static CHART_ENTRIES: &[ChartEntrySpec] = &[ $($e)* ];
    };
    (
        @build
        types: [ $($t:tt)* ]
        children: [ $($ch:tt)* ]
        entries: [ $($e:tt)* ]
        $(#[$meta:meta])*
        core($name:literal, $title:literal, $desc:literal, $tables:expr, $req:expr),
        $($rest:tt)*
    ) => {
        chart_catalog_specs! {
            @build
            types: [ $($t)* $(#[$meta])* $name, ]
            children: [ $($ch)* $(#[$meta])* $name, ]
            entries: [
                $($e)*
                $(#[$meta])*
                ChartEntrySpec {
                    name: $name,
                    text: EntryMetaText::Core { title: $title, description: $desc },
                    tables: $tables,
                    required: $req,
                },
            ]
            $($rest)*
        }
    };
    (
        @build
        types: [ $($t:tt)* ]
        children: [ $($ch:tt)* ]
        entries: [ $($e:tt)* ]
        $(#[$meta:meta])*
        diagram($name:literal, $lang:expr, $tables:expr),
        $($rest:tt)*
    ) => {
        chart_catalog_specs! {
            @build
            types: [ $($t)* $(#[$meta])* $name, ]
            children: [ $($ch)* $(#[$meta])* $name, ]
            entries: [
                $($e)*
                $(#[$meta])*
                ChartEntrySpec {
                    name: $name,
                    text: EntryMetaText::Diagram($lang),
                    tables: $tables,
                    required: &["source"],
                },
            ]
            $($rest)*
        }
    };
    (
        @build
        types: [ $($t:tt)* ]
        children: [ $($ch:tt)* ]
        entries: [ $($e:tt)* ]
        $(#[$meta:meta])*
        multi($name:literal, $title:literal, $desc:literal, $tables:expr, $req:expr),
        $($rest:tt)*
    ) => {
        chart_catalog_specs! {
            @build
            types: [ $($t)* $(#[$meta])* $name, ]
            children: [ $($ch)* ]
            entries: [
                $($e)*
                $(#[$meta])*
                ChartEntrySpec {
                    name: $name,
                    text: EntryMetaText::Core { title: $title, description: $desc },
                    tables: $tables,
                    required: $req,
                },
            ]
            $($rest)*
        }
    };
    ( $($items:tt)* ) => {
        chart_catalog_specs! {
            @build
            types: []
            children: []
            entries: []
            $($items)*
        }
    };
}

chart_catalog_specs! {
    core(
        "bar",
        "Bar chart options",
        "Vertical bar chart (supports grouped, stacked, percent-stacked, bar+line mixin, and error bars).",
        &[BASE_FIELDS, BAR_FIELDS],
        &[]
    ),
    core(
        "box_plot",
        "Box plot chart options",
        "Box-and-whisker or violin plot showing distribution quartiles and kernel density contours via `box_series` or `violin_series`.",
        &[BASE_FIELDS, BOX_PLOT_FIELDS],
        &[]
    ),
    core(
        "bullet",
        "Bullet chart options",
        "Compact KPI bullet chart comparing actual values against targets and qualitative ranges via `bullets`.",
        &[BASE_FIELDS, BULLET_FIELDS],
        &[]
    ),
    #[cfg(feature = "c4")]
    diagram("c4", DiagramLanguage::C4, &[C4_FIELDS]),
    core(
        "calendar",
        "Calendar heatmap chart options",
        "GitHub-style daily calendar heatmap over a date range (`start_date`, `end_date`, `data`).",
        &[BASE_FIELDS, CALENDAR_FIELDS],
        &[]
    ),
    core(
        "candlestick",
        "Candlestick chart options",
        "Financial OHLC candlestick or bar chart (`series_list` with 4-value `[open, close, low, high]` chunks).",
        &[BASE_FIELDS, CANDLESTICK_FIELDS],
        &[]
    ),
    core(
        "chord",
        "Chord diagram options",
        "Circular chord diagram showing flows between `nodes` via weighted `links`.",
        &[BASE_FIELDS, CHORD_FIELDS],
        &[]
    ),
    #[cfg(feature = "d2")]
    diagram("d2", DiagramLanguage::D2, &[D2_FIELDS]),
    #[cfg(feature = "dbml")]
    diagram("dbml", DiagramLanguage::Dbml, &[DBML_FIELDS]),
    #[cfg(feature = "dot")]
    diagram("dot", DiagramLanguage::Dot, &[DOT_FIELDS]),
    core(
        "funnel",
        "Funnel chart options",
        "Conversion funnel chart displaying staged values from `series_list`.",
        &[BASE_FIELDS, FUNNEL_FIELDS],
        &[]
    ),
    core(
        "gantt",
        "Gantt chart options",
        "Project schedule timeline rendering `tasks` with start/end dates, rows, progress, and an optional `now` marker.",
        &[BASE_FIELDS, GANTT_FIELDS],
        &[]
    ),
    core(
        "gauge",
        "Gauge chart options",
        "Dial/arc gauge chart with configurable min/max, thresholds, pointer, and optional multi-ring mode.",
        &[BASE_FIELDS, GAUGE_FIELDS],
        &[]
    ),
    core(
        "graph",
        "Graph chart options",
        "Network graph with force-directed or circular layout defined by `nodes` and `links`.",
        &[BASE_FIELDS, GRAPH_FIELDS],
        &[]
    ),
    core(
        "heatmap",
        "Heatmap chart options",
        "2D matrix heatmap or punch-card chart configured via `x_axis_data`, `y_axis_data`, and `series`.",
        &[BASE_FIELDS, HEATMAP_FIELDS],
        &[]
    ),
    core(
        "histogram",
        "Histogram chart options",
        "Frequency distribution histogram with configurable `bin_count`, `bin_width`, and `percent` mode.",
        &[BASE_FIELDS, HISTOGRAM_FIELDS],
        &[]
    ),
    core(
        "horizontal_bar",
        "Horizontal bar chart options",
        "Horizontal bar chart with category labels on the y-axis and values on the x-axis.",
        &[BASE_FIELDS, HORIZONTAL_BAR_FIELDS],
        &[]
    ),
    core(
        "line",
        "Line chart options",
        "Line and area chart supporting smooth curves, step lines, slope-chart endpoint labels, confidence bands, time/value x-axes, and mark lines/points/areas.",
        &[BASE_FIELDS, LINE_FIELDS],
        &[]
    ),
    core(
        "lines",
        "Lines flow chart options",
        "Origin-destination curved flow lines, optionally overlaid on a `geo_json` map.",
        &[BASE_FIELDS, LINES_FIELDS],
        &[]
    ),
    core(
        "map",
        "Choropleth map chart options",
        "Geographic choropleth map rendered from a `geo_json` document and region `data`, with optional geo-scatter or bubble `points`.",
        &[BASE_FIELDS, MAP_FIELDS],
        &[]
    ),
    #[cfg(feature = "mermaid")]
    diagram("mermaid", DiagramLanguage::Mermaid, &[MERMAID_FIELDS]),
    multi(
        "multi",
        "Multi-chart composition options",
        "Composes multiple `child_charts` vertically or at explicit `(x, y)` coordinates into a single SVG.",
        &[MULTI_FIELDS],
        &[]
    ),
    core(
        "parallel",
        "Parallel coordinates chart options",
        "Multi-dimensional parallel coordinates chart plotting `series_list` across `x_axis_data` dimensions.",
        &[BASE_FIELDS],
        &[]
    ),
    core(
        "pie",
        "Pie / donut chart options",
        "Pie, donut, half-pie, nested-ring, or Nightingale rose chart.",
        &[BASE_FIELDS, PIE_FIELDS],
        &[]
    ),
    #[cfg(feature = "plantuml")]
    diagram("plantuml", DiagramLanguage::PlantUml, &[PLANTUML_FIELDS]),
    core(
        "polar_bar",
        "Polar bar chart options",
        "Radial or angular bar chart plotted in polar coordinates.",
        &[BASE_FIELDS, POLAR_BAR_FIELDS],
        &[]
    ),
    core(
        "radar",
        "Radar chart options",
        "Spider/radar chart plotting `series_list` across polygon or circular `indicators`.",
        &[BASE_FIELDS, RADAR_FIELDS],
        &[]
    ),
    core(
        "sankey",
        "Sankey diagram options",
        "Directed flow diagram showing weighted `links` between `nodes`.",
        &[BASE_FIELDS, SANKEY_FIELDS],
        &[]
    ),
    core(
        "scatter",
        "Scatter / bubble chart options",
        "Scatter and bubble plot supporting regression lines, marginal histograms, and density contours.",
        &[BASE_FIELDS, SCATTER_FIELDS],
        &[]
    ),
    core(
        "stat",
        "Stat (KPI card) chart options",
        "Grid of KPI cards showing primary values, period-over-period deltas, and optional sparklines.",
        &[BASE_FIELDS, STAT_FIELDS],
        &[]
    ),
    core(
        "sunburst",
        "Sunburst chart options",
        "Hierarchical radial sunburst chart rendered from recursive `series_data` nodes.",
        &[BASE_FIELDS, SUNBURST_FIELDS],
        &[]
    ),
    #[cfg(feature = "svgbob")]
    diagram("svgbob", DiagramLanguage::Svgbob, &[SVGBOB_FIELDS]),
    core(
        "table",
        "Table chart options",
        "Styled SVG data table with optional column spans, cell styles, and inline sparklines.",
        &[TABLE_FIELDS],
        &[]
    ),
    core(
        "theme_river",
        "Theme river chart options",
        "Stacked streamgraph / theme river chart showing evolution of categories over time.",
        &[BASE_FIELDS, THEME_RIVER_FIELDS],
        &[]
    ),
    core(
        "timeline",
        "Timeline chart options",
        "Horizontal milestone and roadmap timeline with optional section bands and stacked event cards per period.",
        &[BASE_FIELDS, TIMELINE_FIELDS],
        &[]
    ),
    core(
        "tree",
        "Tree chart options",
        "Hierarchical orthogonal or radial tree diagram rendered from recursive `series_data`.",
        &[BASE_FIELDS, TREE_FIELDS],
        &[]
    ),
    core(
        "treemap",
        "Treemap chart options",
        "Nested rectangular treemap rendered from `series_data` or flat `series_list`.",
        &[BASE_FIELDS, TREEMAP_FIELDS],
        &[]
    ),
    core(
        "venn",
        "Venn diagram options",
        "Area-proportional or classic equal-radius 1–3 set Venn diagram via `data`.",
        &[BASE_FIELDS, VENN_FIELDS],
        &[]
    ),
    core(
        "waterfall",
        "Waterfall chart options",
        "Cumulative bridge / waterfall chart showing positive, negative, and total steps via `data`.",
        &[BASE_FIELDS, WATERFALL_FIELDS],
        &[]
    ),
    #[cfg(feature = "wavedrom")]
    diagram("wavedrom", DiagramLanguage::WaveDrom, &[WAVEDROM_FIELDS]),
    core(
        "word_cloud",
        "Word cloud chart options",
        "Deterministic spiral word cloud sizing words from `words` by weight.",
        &[BASE_FIELDS, WORD_CLOUD_FIELDS],
        &[]
    ),
}

pub(crate) fn unknown_chart_type(chart_type: &str) -> Error {
    Error::Params {
        message: format!(
            "unknown chart type `{chart_type}`; valid types: {}",
            CHART_TYPES.join(", ")
        ),
    }
}

pub(crate) fn lookup_chart_entry(chart_type: &str) -> Result<&'static ChartEntrySpec> {
    CHART_ENTRIES
        .binary_search_by_key(&chart_type, |entry| entry.name)
        .map(|idx| &CHART_ENTRIES[idx])
        .map_err(|_| unknown_chart_type(chart_type))
}

/// Read-only universal canvas/frame fields shared across all 40 leaf charts.
pub(crate) struct FrameView<'a> {
    pub(crate) x: f32,
    #[allow(dead_code)]
    pub(crate) y: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
    #[allow(dead_code)]
    pub(crate) compact: bool,
    pub(crate) text_as_paths: bool,
    pub(crate) dark_theme: &'a Option<Arc<Theme>>,
    pub(crate) sketch: &'a Option<SketchConfig>,
    pub(crate) explicit_sketch: bool,
    pub(crate) animation: &'a Option<AnimationConfig>,
    pub(crate) explicit_animation: bool,
}

/// Mutable universal canvas/frame fields shared across all 40 leaf charts.
pub(crate) struct FrameMut<'a> {
    pub(crate) x: &'a mut f32,
    pub(crate) y: &'a mut f32,
    pub(crate) width: &'a mut f32,
    #[allow(dead_code)]
    pub(crate) height: &'a mut f32,
    pub(crate) compact: &'a mut bool,
    pub(crate) text_as_paths: &'a mut bool,
    pub(crate) dark_theme: &'a mut Option<Arc<Theme>>,
    pub(crate) sketch: &'a mut Option<SketchConfig>,
    #[allow(dead_code)]
    pub(crate) explicit_sketch: &'a mut bool,
    pub(crate) animation: &'a mut Option<AnimationConfig>,
    #[allow(dead_code)]
    pub(crate) explicit_animation: &'a mut bool,
}

/// Top-level `MultiChart` JSON options inherited by child charts when absent.
pub(crate) struct InheritedMultiOpts<'a> {
    pub(crate) theme: Option<&'a serde_json::Value>,
    pub(crate) sketch: Option<&'a serde_json::Value>,
    pub(crate) animation: Option<&'a serde_json::Value>,
    pub(crate) text_as_paths: Option<&'a serde_json::Value>,
}

/// Rendered child output along with its right/bottom canvas extent.
pub(crate) struct PlacedChildSvg {
    pub(crate) svg: String,
    pub(crate) right: f32,
    pub(crate) bottom: f32,
}

macro_rules! for_each_leaf_chart {
    ($child:expr, $ident:ident, $body:expr) => {
        match $child {
            ChildChart::Bar($ident, _) => $body,
            ChildChart::Candlestick($ident, _) => $body,
            ChildChart::HorizontalBar($ident, _) => $body,
            ChildChart::Line($ident, _) => $body,
            ChildChart::Pie($ident, _) => $body,
            ChildChart::Radar($ident, _) => $body,
            ChildChart::Scatter($ident, _) => $body,
            ChildChart::Heatmap($ident, _) => $body,
            ChildChart::Funnel($ident, _) => $body,
            ChildChart::Waterfall($ident, _) => $body,
            ChildChart::Calendar($ident, _) => $body,
            ChildChart::Gauge($ident, _) => $body,
            ChildChart::Treemap($ident, _) => $body,
            ChildChart::Venn($ident, _) => $body,
            ChildChart::BoxPlot($ident, _) => $body,
            ChildChart::Sunburst($ident, _) => $body,
            ChildChart::Sankey($ident, _) => $body,
            ChildChart::Tree($ident, _) => $body,
            ChildChart::Graph($ident, _) => $body,
            ChildChart::Parallel($ident, _) => $body,
            ChildChart::ThemeRiver($ident, _) => $body,
            ChildChart::Histogram($ident, _) => $body,
            ChildChart::PolarBar($ident, _) => $body,
            ChildChart::Chord($ident, _) => $body,
            ChildChart::Gantt($ident, _) => $body,
            ChildChart::Map($ident, _) => $body,
            ChildChart::Lines($ident, _) => $body,
            ChildChart::Bullet($ident, _) => $body,
            ChildChart::Stat($ident, _) => $body,
            ChildChart::Timeline($ident, _) => $body,
            ChildChart::WordCloud($ident, _) => $body,
            ChildChart::Table($ident, _) => $body,
            #[cfg(feature = "mermaid")]
            ChildChart::Mermaid($ident, _) => $body,
            #[cfg(feature = "dot")]
            ChildChart::Dot($ident, _) => $body,
            #[cfg(feature = "wavedrom")]
            ChildChart::WaveDrom($ident, _) => $body,
            #[cfg(feature = "svgbob")]
            ChildChart::Svgbob($ident, _) => $body,
            #[cfg(feature = "c4")]
            ChildChart::C4($ident, _) => $body,
            #[cfg(feature = "dbml")]
            ChildChart::Dbml($ident, _) => $body,
            #[cfg(feature = "plantuml")]
            ChildChart::PlantUml($ident, _) => $body,
            #[cfg(feature = "d2")]
            ChildChart::D2($ident, _) => $body,
        }
    };
}

macro_rules! for_each_leaf_pair {
    ($child:expr, $pos:ident, $ident:ident, $body:expr) => {
        match $child {
            ChildChart::Bar($ident, $pos) => $body,
            ChildChart::Candlestick($ident, $pos) => $body,
            ChildChart::HorizontalBar($ident, $pos) => $body,
            ChildChart::Line($ident, $pos) => $body,
            ChildChart::Pie($ident, $pos) => $body,
            ChildChart::Radar($ident, $pos) => $body,
            ChildChart::Scatter($ident, $pos) => $body,
            ChildChart::Heatmap($ident, $pos) => $body,
            ChildChart::Funnel($ident, $pos) => $body,
            ChildChart::Waterfall($ident, $pos) => $body,
            ChildChart::Calendar($ident, $pos) => $body,
            ChildChart::Gauge($ident, $pos) => $body,
            ChildChart::Treemap($ident, $pos) => $body,
            ChildChart::Venn($ident, $pos) => $body,
            ChildChart::BoxPlot($ident, $pos) => $body,
            ChildChart::Sunburst($ident, $pos) => $body,
            ChildChart::Sankey($ident, $pos) => $body,
            ChildChart::Tree($ident, $pos) => $body,
            ChildChart::Graph($ident, $pos) => $body,
            ChildChart::Parallel($ident, $pos) => $body,
            ChildChart::ThemeRiver($ident, $pos) => $body,
            ChildChart::Histogram($ident, $pos) => $body,
            ChildChart::PolarBar($ident, $pos) => $body,
            ChildChart::Chord($ident, $pos) => $body,
            ChildChart::Gantt($ident, $pos) => $body,
            ChildChart::Map($ident, $pos) => $body,
            ChildChart::Lines($ident, $pos) => $body,
            ChildChart::Bullet($ident, $pos) => $body,
            ChildChart::Stat($ident, $pos) => $body,
            ChildChart::Timeline($ident, $pos) => $body,
            ChildChart::WordCloud($ident, $pos) => $body,
            ChildChart::Table($ident, $pos) => $body,
            #[cfg(feature = "mermaid")]
            ChildChart::Mermaid($ident, $pos) => $body,
            #[cfg(feature = "dot")]
            ChildChart::Dot($ident, $pos) => $body,
            #[cfg(feature = "wavedrom")]
            ChildChart::WaveDrom($ident, $pos) => $body,
            #[cfg(feature = "svgbob")]
            ChildChart::Svgbob($ident, $pos) => $body,
            #[cfg(feature = "c4")]
            ChildChart::C4($ident, $pos) => $body,
            #[cfg(feature = "dbml")]
            ChildChart::Dbml($ident, $pos) => $body,
            #[cfg(feature = "plantuml")]
            ChildChart::PlantUml($ident, $pos) => $body,
            #[cfg(feature = "d2")]
            ChildChart::D2($ident, $pos) => $body,
        }
    };
}

macro_rules! map_each_leaf {
    ($child:expr, $pos:ident, $ident:ident, $map:expr) => {
        match $child {
            ChildChart::Bar($ident, $pos) => ChildChart::Bar($map, *$pos),
            ChildChart::Candlestick($ident, $pos) => ChildChart::Candlestick($map, *$pos),
            ChildChart::HorizontalBar($ident, $pos) => ChildChart::HorizontalBar($map, *$pos),
            ChildChart::Line($ident, $pos) => ChildChart::Line($map, *$pos),
            ChildChart::Pie($ident, $pos) => ChildChart::Pie($map, *$pos),
            ChildChart::Radar($ident, $pos) => ChildChart::Radar($map, *$pos),
            ChildChart::Scatter($ident, $pos) => ChildChart::Scatter($map, *$pos),
            ChildChart::Heatmap($ident, $pos) => ChildChart::Heatmap($map, *$pos),
            ChildChart::Funnel($ident, $pos) => ChildChart::Funnel($map, *$pos),
            ChildChart::Waterfall($ident, $pos) => ChildChart::Waterfall($map, *$pos),
            ChildChart::Calendar($ident, $pos) => ChildChart::Calendar($map, *$pos),
            ChildChart::Gauge($ident, $pos) => ChildChart::Gauge($map, *$pos),
            ChildChart::Treemap($ident, $pos) => ChildChart::Treemap($map, *$pos),
            ChildChart::Venn($ident, $pos) => ChildChart::Venn($map, *$pos),
            ChildChart::BoxPlot($ident, $pos) => ChildChart::BoxPlot($map, *$pos),
            ChildChart::Sunburst($ident, $pos) => ChildChart::Sunburst($map, *$pos),
            ChildChart::Sankey($ident, $pos) => ChildChart::Sankey($map, *$pos),
            ChildChart::Tree($ident, $pos) => ChildChart::Tree($map, *$pos),
            ChildChart::Graph($ident, $pos) => ChildChart::Graph($map, *$pos),
            ChildChart::Parallel($ident, $pos) => ChildChart::Parallel($map, *$pos),
            ChildChart::ThemeRiver($ident, $pos) => ChildChart::ThemeRiver($map, *$pos),
            ChildChart::Histogram($ident, $pos) => ChildChart::Histogram($map, *$pos),
            ChildChart::PolarBar($ident, $pos) => ChildChart::PolarBar($map, *$pos),
            ChildChart::Chord($ident, $pos) => ChildChart::Chord($map, *$pos),
            ChildChart::Gantt($ident, $pos) => ChildChart::Gantt($map, *$pos),
            ChildChart::Map($ident, $pos) => ChildChart::Map($map, *$pos),
            ChildChart::Lines($ident, $pos) => ChildChart::Lines($map, *$pos),
            ChildChart::Bullet($ident, $pos) => ChildChart::Bullet($map, *$pos),
            ChildChart::Stat($ident, $pos) => ChildChart::Stat($map, *$pos),
            ChildChart::Timeline($ident, $pos) => ChildChart::Timeline($map, *$pos),
            ChildChart::WordCloud($ident, $pos) => ChildChart::WordCloud($map, *$pos),
            ChildChart::Table($ident, $pos) => ChildChart::Table($map, *$pos),
            #[cfg(feature = "mermaid")]
            ChildChart::Mermaid($ident, $pos) => ChildChart::Mermaid($map, *$pos),
            #[cfg(feature = "dot")]
            ChildChart::Dot($ident, $pos) => ChildChart::Dot($map, *$pos),
            #[cfg(feature = "wavedrom")]
            ChildChart::WaveDrom($ident, $pos) => ChildChart::WaveDrom($map, *$pos),
            #[cfg(feature = "svgbob")]
            ChildChart::Svgbob($ident, $pos) => ChildChart::Svgbob($map, *$pos),
            #[cfg(feature = "c4")]
            ChildChart::C4($ident, $pos) => ChildChart::C4($map, *$pos),
            #[cfg(feature = "dbml")]
            ChildChart::Dbml($ident, $pos) => ChildChart::Dbml($map, *$pos),
            #[cfg(feature = "plantuml")]
            ChildChart::PlantUml($ident, $pos) => ChildChart::PlantUml($map, *$pos),
            #[cfg(feature = "d2")]
            ChildChart::D2($ident, $pos) => ChildChart::D2($map, *$pos),
        }
    };
}

impl ChildChart {
    pub(crate) fn position(&self) -> Option<(f32, f32)> {
        for_each_leaf_pair!(self, pos, _c, *pos)
    }

    pub(crate) fn frame(&self) -> FrameView<'_> {
        for_each_leaf_chart!(self, c, {
            FrameView {
                x: c.x,
                y: c.y,
                width: c.width,
                height: c.height,
                compact: c.compact,
                text_as_paths: c.text_as_paths,
                dark_theme: &c.dark_theme,
                sketch: &c.sketch,
                explicit_sketch: c.explicit_sketch,
                animation: &c.animation,
                explicit_animation: c.explicit_animation,
            }
        })
    }

    pub(crate) fn frame_mut(&mut self) -> FrameMut<'_> {
        for_each_leaf_chart!(self, c, {
            let b: &mut super::base::ChartBase = &mut *c;
            FrameMut {
                x: &mut b.x,
                y: &mut b.y,
                width: &mut b.width,
                height: &mut b.height,
                compact: &mut b.compact,
                text_as_paths: &mut b.text_as_paths,
                dark_theme: &mut b.dark_theme,
                sketch: &mut b.sketch,
                explicit_sketch: &mut b.explicit_sketch,
                animation: &mut b.animation,
                explicit_animation: &mut b.explicit_animation,
            }
        })
    }

    pub(crate) fn resolved_light_theme(&self) -> Arc<Theme> {
        for_each_leaf_chart!(self, c, c.resolved_light_theme())
    }

    pub(crate) fn clear_adaptive_and_compact(&mut self) {
        let f = self.frame_mut();
        *f.dark_theme = None;
        *f.compact = false;
    }

    pub(crate) fn target_dark_theme<'a>(
        &'a self,
        root_dark: Option<&'a Arc<Theme>>,
    ) -> Option<&'a Arc<Theme>> {
        self.frame().dark_theme.as_ref().or(root_dark)
    }

    pub(crate) fn check_dark_theme_compatible(&self, root_dark: Option<&Arc<Theme>>) -> Result<()> {
        if let Some(dark) = self.target_dark_theme(root_dark) {
            let light = self.resolved_light_theme();
            super::adaptive::check_themes_geometry_compatible(&light, dark)?;
        }
        Ok(())
    }

    pub(crate) fn to_dark_pass(&self, root_dark: Option<&Arc<Theme>>) -> Self {
        let Some(dark) = self.target_dark_theme(root_dark) else {
            let mut cloned = self.clone();
            cloned.clear_adaptive_and_compact();
            return cloned;
        };
        let mut out = map_each_leaf!(self, pos, c, c.to_dark_pass(dark));
        out.clear_adaptive_and_compact();
        out
    }

    pub(crate) fn with_inherited_options<'a>(
        &'a self,
        sketch: &Option<SketchConfig>,
        animation: &Option<AnimationConfig>,
        text_as_paths: bool,
    ) -> std::borrow::Cow<'a, Self> {
        let f = self.frame();
        let needs_sketch = sketch.is_some() && !f.explicit_sketch && f.sketch.is_none();
        let needs_animation = animation.is_some() && !f.explicit_animation && f.animation.is_none();
        let needs_paths = text_as_paths && !f.text_as_paths;
        if needs_sketch || needs_animation || needs_paths {
            let mut cloned = self.clone();
            let cf = cloned.frame_mut();
            if let Some(sk) = sketch
                && needs_sketch
            {
                *cf.sketch = Some(sk.clone());
            }
            if let Some(anim) = animation
                && needs_animation
            {
                *cf.animation = Some(anim.clone());
            }
            if needs_paths {
                *cf.text_as_paths = true;
            }
            return std::borrow::Cow::Owned(cloned);
        }
        std::borrow::Cow::Borrowed(self)
    }

    pub(crate) fn measure_plot_edges(&self, margin_left: f32) -> Option<(f32, f32)> {
        macro_rules! cartesian_edges {
            ($c:expr) => {{
                let x = $c.x.max(margin_left);
                let canvas = super::limits::with_measurement_pass(|| $c.canvas()).ok()?;
                canvas.plot_edges().map(|(left, right)| {
                    let left = left.max($c.grid.left.unwrap_or_default());
                    let right = right.max($c.grid.right.unwrap_or_default());
                    (x + left, x + $c.width - right)
                })
            }};
        }
        match self {
            ChildChart::Bar(c, None) => cartesian_edges!(c),
            ChildChart::Line(c, None) => cartesian_edges!(c),
            ChildChart::Candlestick(c, None) => cartesian_edges!(c),
            ChildChart::Histogram(c, None) => cartesian_edges!(c),
            ChildChart::Scatter(c, None) => cartesian_edges!(c),
            ChildChart::BoxPlot(c, None) => cartesian_edges!(c),
            ChildChart::Waterfall(c, None) => cartesian_edges!(c),
            _ => None,
        }
    }

    pub(crate) fn measure_natural_size(
        &self,
        sketch: &Option<SketchConfig>,
    ) -> Result<(f32, Option<(f32, f32)>)> {
        super::limits::with_measurement_pass(|| {
            let width = self.frame().width;
            if width > 0.0 {
                return Ok((width, None));
            }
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
            {
                let item = self.with_inherited_options(sketch, &None, false);
                match item.as_ref() {
                    #[cfg(feature = "mermaid")]
                    ChildChart::Mermaid(c, _) => {
                        let (_, w, h) = c.render()?;
                        return Ok((w, Some((w, h))));
                    }
                    #[cfg(feature = "dot")]
                    ChildChart::Dot(c, _) => {
                        let (_, w, h) = c.render()?;
                        return Ok((w, Some((w, h))));
                    }
                    #[cfg(feature = "wavedrom")]
                    ChildChart::WaveDrom(c, _) => {
                        let (_, w, h) = c.render()?;
                        return Ok((w, Some((w, h))));
                    }
                    #[cfg(feature = "svgbob")]
                    ChildChart::Svgbob(c, _) => {
                        let (_, w, h) = c.render()?;
                        return Ok((w, Some((w, h))));
                    }
                    #[cfg(feature = "c4")]
                    ChildChart::C4(c, _) => {
                        let (_, w, h) = c.render()?;
                        return Ok((w, Some((w, h))));
                    }
                    #[cfg(feature = "dbml")]
                    ChildChart::Dbml(c, _) => {
                        let (_, w, h) = c.render()?;
                        return Ok((w, Some((w, h))));
                    }
                    #[cfg(feature = "plantuml")]
                    ChildChart::PlantUml(c, _) => {
                        let (_, w, h) = c.render()?;
                        return Ok((w, Some((w, h))));
                    }
                    #[cfg(feature = "d2")]
                    ChildChart::D2(c, _) => {
                        let (_, w, h) = c.render()?;
                        return Ok((w, Some((w, h))));
                    }
                    _ => {}
                }
            }
            let _ = sketch;
            Ok((width, None))
        })
    }

    pub(crate) fn measure_height(
        &self,
        width: f32,
        sketch: &Option<SketchConfig>,
        text_as_paths: bool,
        cached_natural: Option<(f32, f32)>,
    ) -> Result<f32> {
        #[cfg(not(any(
            feature = "mermaid",
            feature = "dot",
            feature = "dbml",
            feature = "wavedrom",
            feature = "svgbob",
            feature = "plantuml",
            feature = "c4",
            feature = "d2"
        )))]
        let _ = cached_natural;
        super::limits::with_measurement_pass(|| {
            let item = self.with_inherited_options(sketch, &None, text_as_paths);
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
            macro_rules! diagram_height {
                ($c:expr, $lang:expr) => {{
                    if let Some((cw, ch)) = cached_natural {
                        if !text_as_paths && (width - cw).abs() <= 1e-3 {
                            return Ok(ch);
                        }
                        if $lang.spec().pure_viewbox_scale && $c.height <= 0.0 && cw > 0.0 {
                            return Ok((ch * (width / cw)).max(1.0));
                        }
                    }
                    let mut c = $c.clone();
                    c.width = width;
                    let (_, _, height) = c.render()?;
                    Ok(height)
                }};
            }
            match item.as_ref() {
                ChildChart::Timeline(c, _) => {
                    if (c.height - c.natural_height()).abs() < 0.5 {
                        let mut c = c.clone();
                        c.width = width;
                        Ok(c.natural_height())
                    } else {
                        Ok(c.height)
                    }
                }
                ChildChart::Table(c, _) => {
                    let mut c = c.clone();
                    c.width = width;
                    let (_, height) = c.layout()?;
                    Ok(height)
                }
                #[cfg(feature = "mermaid")]
                ChildChart::Mermaid(c, _) => diagram_height!(c, DiagramLanguage::Mermaid),
                #[cfg(feature = "dot")]
                ChildChart::Dot(c, _) => diagram_height!(c, DiagramLanguage::Dot),
                #[cfg(feature = "wavedrom")]
                ChildChart::WaveDrom(c, _) => diagram_height!(c, DiagramLanguage::WaveDrom),
                #[cfg(feature = "svgbob")]
                ChildChart::Svgbob(c, _) => diagram_height!(c, DiagramLanguage::Svgbob),
                #[cfg(feature = "c4")]
                ChildChart::C4(c, _) => diagram_height!(c, DiagramLanguage::C4),
                #[cfg(feature = "dbml")]
                ChildChart::Dbml(c, _) => diagram_height!(c, DiagramLanguage::Dbml),
                #[cfg(feature = "plantuml")]
                ChildChart::PlantUml(c, _) => diagram_height!(c, DiagramLanguage::PlantUml),
                #[cfg(feature = "d2")]
                ChildChart::D2(c, _) => diagram_height!(c, DiagramLanguage::D2),
                other => Ok(other.frame().height),
            }
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_placed(
        &self,
        x: f32,
        y: f32,
        width: Option<f32>,
        aligned_frame: Option<(f32, f32)>,
        sketch: &Option<SketchConfig>,
        animation: &Option<AnimationConfig>,
        text_as_paths: bool,
    ) -> Result<PlacedChildSvg> {
        let mut placed = self
            .with_inherited_options(sketch, animation, text_as_paths)
            .into_owned();
        {
            let f = placed.frame_mut();
            *f.x = x;
            *f.y = y;
        }
        if let Some(w) = width {
            match &mut placed {
                ChildChart::Timeline(c, _) => {
                    let auto_height = (c.height - c.natural_height()).abs() < 0.5;
                    c.width = w;
                    if auto_height {
                        c.height = c.natural_height();
                    }
                }
                _ => {
                    *placed.frame_mut().width = w;
                }
            }
        }
        if let Some((left, right)) = aligned_frame {
            macro_rules! align_grid {
                ($c:expr) => {{
                    $c.grid.left = Some(left - $c.x);
                    $c.grid.right = Some($c.x + $c.width - right);
                }};
            }
            match &mut placed {
                ChildChart::Bar(c, _) => align_grid!(c),
                ChildChart::Line(c, _) => align_grid!(c),
                ChildChart::Candlestick(c, _) => align_grid!(c),
                ChildChart::Histogram(c, _) => align_grid!(c),
                ChildChart::Scatter(c, _) => align_grid!(c),
                ChildChart::BoxPlot(c, _) => align_grid!(c),
                ChildChart::Waterfall(c, _) => align_grid!(c),
                _ => {}
            }
        }
        let rendered = ChartEntry::render_leaf(&placed)?;
        Ok(PlacedChildSvg {
            svg: rendered.payload.into_svg()?,
            right: x + rendered.width,
            bottom: y + rendered.height,
        })
    }

    pub(crate) fn decode_leaf_checked(
        chart_type: &str,
        value: &serde_json::Value,
        prevalidated: bool,
        position: Option<(f32, f32)>,
    ) -> Result<Self> {
        match chart_type {
            "bar" => Ok(ChildChart::Bar(
                BarChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "box_plot" => Ok(ChildChart::BoxPlot(
                BoxPlotChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "bullet" => Ok(ChildChart::Bullet(
                BulletChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            #[cfg(feature = "c4")]
            "c4" => Ok(ChildChart::C4(
                C4Chart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "calendar" => Ok(ChildChart::Calendar(
                CalendarChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "candlestick" => Ok(ChildChart::Candlestick(
                CandlestickChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "chord" => Ok(ChildChart::Chord(
                ChordChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            #[cfg(feature = "d2")]
            "d2" => Ok(ChildChart::D2(
                D2Chart::from_value_checked(value, prevalidated)?,
                position,
            )),
            #[cfg(feature = "dbml")]
            "dbml" => Ok(ChildChart::Dbml(
                DbmlChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            #[cfg(feature = "dot")]
            "dot" => Ok(ChildChart::Dot(
                DotChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "funnel" => Ok(ChildChart::Funnel(
                FunnelChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "gantt" => Ok(ChildChart::Gantt(
                GanttChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "gauge" => Ok(ChildChart::Gauge(
                GaugeChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "graph" => Ok(ChildChart::Graph(
                GraphChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "heatmap" => Ok(ChildChart::Heatmap(
                HeatmapChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "histogram" => Ok(ChildChart::Histogram(
                HistogramChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "horizontal_bar" => Ok(ChildChart::HorizontalBar(
                HorizontalBarChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "line" => Ok(ChildChart::Line(
                LineChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "lines" => Ok(ChildChart::Lines(
                LinesChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "map" => Ok(ChildChart::Map(
                MapChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            #[cfg(feature = "mermaid")]
            "mermaid" => Ok(ChildChart::Mermaid(
                MermaidChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "parallel" => Ok(ChildChart::Parallel(
                ParallelChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "pie" => Ok(ChildChart::Pie(
                PieChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            #[cfg(feature = "plantuml")]
            "plantuml" => Ok(ChildChart::PlantUml(
                PlantUmlChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "polar_bar" => Ok(ChildChart::PolarBar(
                PolarBarChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "radar" => Ok(ChildChart::Radar(
                RadarChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "sankey" => Ok(ChildChart::Sankey(
                SankeyChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "scatter" => Ok(ChildChart::Scatter(
                ScatterChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "stat" => Ok(ChildChart::Stat(
                StatChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "sunburst" => Ok(ChildChart::Sunburst(
                SunburstChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            #[cfg(feature = "svgbob")]
            "svgbob" => Ok(ChildChart::Svgbob(
                SvgbobChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "table" => Ok(ChildChart::Table(
                TableChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "theme_river" => Ok(ChildChart::ThemeRiver(
                ThemeRiverChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "timeline" => Ok(ChildChart::Timeline(
                TimelineChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "tree" => Ok(ChildChart::Tree(
                TreeChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "treemap" => Ok(ChildChart::Treemap(
                TreemapChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "venn" => Ok(ChildChart::Venn(
                VennChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "waterfall" => Ok(ChildChart::Waterfall(
                WaterfallChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            #[cfg(feature = "wavedrom")]
            "wavedrom" => Ok(ChildChart::WaveDrom(
                WaveDromChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            "word_cloud" => Ok(ChildChart::WordCloud(
                WordCloudChart::from_value_checked(value, prevalidated)?,
                position,
            )),
            _ => Err(unknown_chart_type(chart_type)),
        }
    }

    pub(crate) fn from_multi_child_value(
        index: usize,
        item: &serde_json::Value,
        inherited: &InheritedMultiOpts<'_>,
        prevalidated: bool,
    ) -> Result<(Self, usize, usize)> {
        let Some(orig_obj) = item.as_object() else {
            return Err(Error::Params {
                message: format!("field `child_charts[{index}]` must be an object"),
            });
        };

        let child_type = match orig_obj.get("type") {
            None | Some(serde_json::Value::Null) => "bar",
            Some(serde_json::Value::String(s)) if s.is_empty() => "bar",
            Some(serde_json::Value::String(s)) => {
                if s == "multi" || !CHILD_CHART_TYPES.contains(&s.as_str()) {
                    return Err(Error::Params {
                        message: format!(
                            "unsupported child chart type `{s}` at `child_charts[{index}].type`; valid types: {}",
                            CHILD_CHART_TYPES.join(", ")
                        ),
                    });
                }
                s.as_str()
            }
            Some(_) => {
                return Err(Error::Params {
                    message: format!("field `child_charts[{index}].type` must be a string"),
                });
            }
        };

        let child_spec = lookup_chart_entry(child_type)?;
        if !prevalidated {
            super::schema::validate_multi_child(item, child_spec.tables, index)?;
            for &req in child_spec.required {
                if orig_obj.get(req).is_none_or(serde_json::Value::is_null) {
                    return Err(Error::Params {
                        message: format!("missing required field `child_charts[{index}].{req}`"),
                    });
                }
            }
        }

        let mut x = 0.0;
        let mut y = 0.0;
        let mut exists_position = false;
        if let Some(v) = get_f32_from_value(item, "x") {
            x = v;
            exists_position = true;
        }
        if let Some(v) = get_f32_from_value(item, "y") {
            y = v;
            exists_position = true;
        }
        let position = exists_position.then_some((x, y));

        let col_span = get_usize_from_value(item, "col_span").unwrap_or(1);
        let row_span = get_usize_from_value(item, "row_span").unwrap_or(1);

        let mut child_map = orig_obj.clone();
        // Placement keys belong to MultiChart, not to the child chart.
        for field in CHILD_CHART_FIELDS {
            child_map.remove(field.name);
        }
        if let Some(theme) = inherited.theme
            && !child_map.contains_key("theme")
        {
            child_map.insert("theme".to_string(), theme.clone());
        }
        if let Some(sk) = inherited.sketch
            && !child_map.contains_key("sketch")
        {
            child_map.insert("sketch".to_string(), sk.clone());
        }
        if let Some(anim) = inherited.animation
            && !child_map.contains_key("animation")
        {
            child_map.insert("animation".to_string(), anim.clone());
        }
        if let Some(tap) = inherited.text_as_paths
            && !child_map.contains_key("text_as_paths")
        {
            child_map.insert("text_as_paths".to_string(), tap.clone());
        }

        let child_val = serde_json::Value::Object(child_map);
        let child =
            Self::decode_leaf_checked(child_type, &child_val, true, position).map_err(|err| {
                match err {
                    Error::Params { message }
                        if !message.contains(&format!("child_charts[{index}]")) =>
                    {
                        Error::Params {
                            message: format!("child_charts[{index}]: {message}"),
                        }
                    }
                    other => other,
                }
            })?;
        Ok((child, col_span, row_span))
    }
}

/// Concrete parsed entry behind the outer chart seam (zero heap-allocated trait objects).
pub(crate) enum ChartEntry {
    Leaf(std::boxed::Box<ChildChart>),
    Multi(std::boxed::Box<MultiChart>),
}

impl ChartEntry {
    pub(crate) fn from_value_checked(
        chart_type: &str,
        options: &serde_json::Value,
        prevalidated: bool,
    ) -> Result<Self> {
        lookup_chart_entry(chart_type)?;
        if chart_type == "multi" {
            return Ok(Self::Multi(std::boxed::Box::new(
                MultiChart::from_value_checked(options, prevalidated)?,
            )));
        }
        Ok(Self::Leaf(std::boxed::Box::new(
            ChildChart::decode_leaf_checked(chart_type, options, prevalidated, None)?,
        )))
    }

    pub(crate) fn from_value(chart_type: &str, options: &serde_json::Value) -> Result<Self> {
        Self::from_value_checked(chart_type, options, false)
    }

    pub(crate) fn render_leaf(child: &ChildChart) -> Result<RenderedEntry> {
        macro_rules! render_core {
            ($c:expr) => {{
                let payload = if $c.dark_theme.is_none() || super::adaptive::in_dual_pass_mode() {
                    RenderPayload::Scene($c.canvas()?)
                } else {
                    RenderPayload::Svg($c.svg()?)
                };
                Ok(RenderedEntry {
                    payload,
                    width: $c.width,
                    height: $c.height,
                })
            }};
        }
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
        macro_rules! render_diagram {
            ($c:expr) => {{
                let (svg, width, height) = $c.render()?;
                Ok(RenderedEntry {
                    payload: RenderPayload::Svg(svg),
                    width,
                    height,
                })
            }};
        }

        match child {
            ChildChart::Bar(c, _) => render_core!(c),
            ChildChart::Candlestick(c, _) => render_core!(c),
            ChildChart::HorizontalBar(c, _) => render_core!(c),
            ChildChart::Line(c, _) => render_core!(c),
            ChildChart::Pie(c, _) => render_core!(c),
            ChildChart::Radar(c, _) => render_core!(c),
            ChildChart::Scatter(c, _) => render_core!(c),
            ChildChart::Heatmap(c, _) => render_core!(c),
            ChildChart::Funnel(c, _) => render_core!(c),
            ChildChart::Waterfall(c, _) => render_core!(c),
            ChildChart::Calendar(c, _) => render_core!(c),
            ChildChart::Gauge(c, _) => render_core!(c),
            ChildChart::Treemap(c, _) => render_core!(c),
            ChildChart::Venn(c, _) => render_core!(c),
            ChildChart::BoxPlot(c, _) => render_core!(c),
            ChildChart::Sunburst(c, _) => render_core!(c),
            ChildChart::Sankey(c, _) => render_core!(c),
            ChildChart::Tree(c, _) => render_core!(c),
            ChildChart::Graph(c, _) => render_core!(c),
            ChildChart::Parallel(c, _) => render_core!(c),
            ChildChart::ThemeRiver(c, _) => render_core!(c),
            ChildChart::Histogram(c, _) => render_core!(c),
            ChildChart::PolarBar(c, _) => render_core!(c),
            ChildChart::Chord(c, _) => render_core!(c),
            ChildChart::Gantt(c, _) => render_core!(c),
            ChildChart::Map(c, _) => render_core!(c),
            ChildChart::Lines(c, _) => render_core!(c),
            ChildChart::Bullet(c, _) => render_core!(c),
            ChildChart::Stat(c, _) => render_core!(c),
            ChildChart::Timeline(c, _) => render_core!(c),
            ChildChart::WordCloud(c, _) => render_core!(c),
            ChildChart::Table(c, _) => {
                if c.dark_theme.is_none() || super::adaptive::in_dual_pass_mode() {
                    let (canvas, height) = c.layout()?;
                    Ok(RenderedEntry {
                        payload: RenderPayload::Scene(canvas),
                        width: c.width,
                        height,
                    })
                } else {
                    let (svg, height) = c.render()?;
                    Ok(RenderedEntry {
                        payload: RenderPayload::Svg(svg),
                        width: c.width,
                        height,
                    })
                }
            }
            #[cfg(feature = "mermaid")]
            ChildChart::Mermaid(c, _) => render_diagram!(c),
            #[cfg(feature = "dot")]
            ChildChart::Dot(c, _) => render_diagram!(c),
            #[cfg(feature = "wavedrom")]
            ChildChart::WaveDrom(c, _) => render_diagram!(c),
            #[cfg(feature = "svgbob")]
            ChildChart::Svgbob(c, _) => render_diagram!(c),
            #[cfg(feature = "c4")]
            ChildChart::C4(c, _) => render_diagram!(c),
            #[cfg(feature = "dbml")]
            ChildChart::Dbml(c, _) => render_diagram!(c),
            #[cfg(feature = "plantuml")]
            ChildChart::PlantUml(c, _) => render_diagram!(c),
            #[cfg(feature = "d2")]
            ChildChart::D2(c, _) => render_diagram!(c),
        }
    }

    pub(crate) fn render_sized(&self) -> Result<RenderedEntry> {
        match self {
            Self::Leaf(child) => Self::render_leaf(child),
            Self::Multi(multi) => Ok(RenderedEntry {
                payload: RenderPayload::Svg(multi.svg()?),
                width: multi.width.unwrap_or(0.0),
                height: 0.0,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chart_catalog_specs_are_sorted_and_consistent() {
        assert_eq!(CHART_TYPES.len(), CHART_ENTRIES.len());
        for (i, (&slug, entry)) in CHART_TYPES.iter().zip(CHART_ENTRIES.iter()).enumerate() {
            assert_eq!(slug, entry.name);
            if i > 0 {
                assert!(
                    CHART_TYPES[i - 1] < slug,
                    "CHART_TYPES not strictly sorted: {} >= {slug}",
                    CHART_TYPES[i - 1]
                );
            }
            let looked = lookup_chart_entry(slug).unwrap();
            assert_eq!(looked.name, slug);
            assert!(!looked.title().is_empty());
            assert!(!looked.description().is_empty());
        }
        let expected_children: Vec<&str> = CHART_TYPES
            .iter()
            .copied()
            .filter(|&name| name != "multi")
            .collect();
        assert_eq!(CHILD_CHART_TYPES, expected_children.as_slice());
    }
}
