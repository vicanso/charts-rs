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
use super::canvas::Canvas;
use super::codec::{self, ChartId, ObjectMeta, scalars};
use super::common::{AnimationConfig, SketchConfig};
use super::diag::{Diag, DiagResult};
use super::diagram_frontend::DiagramCheckMode;
use super::diagram_lang::DiagramLanguage;
use super::error::{Error, Result};
use super::error_codes::{ErrorCode, FeatureTag};
use super::limits::LimitAccountant;
use super::schema::{RenderLimits, ValidationIssue};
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
    pub(crate) chart_id: ChartId,
    text: EntryMetaText,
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

    pub(crate) fn metas(&self) -> &'static [&'static ObjectMeta] {
        self.chart_id.metas()
    }
}

impl ChartId {
    pub(crate) fn metas(self) -> &'static [&'static ObjectMeta] {
        macro_rules! core_metas {
            ($mod_ident:ident) => {
                const {
                    &[
                        &codec::shared::BASE_SPEC.meta,
                        &super::$mod_ident::SPEC.meta,
                    ]
                }
            };
        }
        match self {
            Self::Bar => core_metas!(bar_chart),
            Self::BoxPlot => core_metas!(box_plot_chart),
            Self::Bullet => core_metas!(bullet_chart),
            Self::C4
            | Self::D2
            | Self::Dbml
            | Self::Dot
            | Self::PlantUml
            | Self::Svgbob
            | Self::WaveDrom => const { &[&super::diagram_frontend::DIAGRAM_OBJECT_SPEC.meta] },
            Self::Calendar => core_metas!(calendar_chart),
            Self::Candlestick => core_metas!(candlestick_chart),
            Self::Chord => core_metas!(chord_chart),
            Self::Funnel => core_metas!(funnel_chart),
            Self::Gantt => core_metas!(gantt_chart),
            Self::Gauge => core_metas!(gauge_chart),
            Self::Graph => core_metas!(graph_chart),
            Self::Heatmap => core_metas!(heatmap_chart),
            Self::Histogram => core_metas!(histogram_chart),
            Self::HorizontalBar => core_metas!(horizontal_bar_chart),
            Self::Line => core_metas!(line_chart),
            Self::Lines => core_metas!(lines_chart),
            Self::Map => core_metas!(map_chart),
            Self::Mermaid => const { &[&super::diagram_frontend::MERMAID_OBJECT_SPEC.meta] },
            Self::Multi => const { &[&super::multi_chart::SPEC.meta] },
            Self::Parallel => core_metas!(parallel_chart),
            Self::Pie => core_metas!(pie_chart),
            Self::PolarBar => core_metas!(polar_bar_chart),
            Self::Radar => core_metas!(radar_chart),
            Self::Sankey => core_metas!(sankey_chart),
            Self::Scatter => core_metas!(scatter_chart),
            Self::Stat => core_metas!(stat_chart),
            Self::Sunburst => core_metas!(sunburst_chart),
            Self::Table => const { &[&super::table_chart::SPEC.meta] },
            Self::ThemeRiver => core_metas!(theme_river_chart),
            Self::Timeline => core_metas!(timeline_chart),
            Self::Tree => core_metas!(tree_chart),
            Self::Treemap => core_metas!(treemap_chart),
            Self::Venn => core_metas!(venn_chart),
            Self::Waterfall => core_metas!(waterfall_chart),
            Self::WordCloud => core_metas!(word_cloud_chart),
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
        core($name:literal, $id:expr, $title:literal, $desc:literal, $req:expr),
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
                    chart_id: $id,
                    text: EntryMetaText::Core { title: $title, description: $desc },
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
        diagram($name:literal, $id:expr, $lang:expr),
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
                    chart_id: $id,
                    text: EntryMetaText::Diagram($lang),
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
        multi($name:literal, $id:expr, $title:literal, $desc:literal, $req:expr),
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
                    chart_id: $id,
                    text: EntryMetaText::Core { title: $title, description: $desc },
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
        ChartId::Bar,
        "Bar chart options",
        "Vertical bar chart (supports grouped, stacked, percent-stacked, bar+line mixin, and error bars).",
        &[]
    ),
    core(
        "box_plot",
        ChartId::BoxPlot,
        "Box plot chart options",
        "Box-and-whisker or violin plot showing distribution quartiles and kernel density contours via `box_series` or `violin_series`.",
        &[]
    ),
    core(
        "bullet",
        ChartId::Bullet,
        "Bullet chart options",
        "Compact KPI bullet chart comparing actual values against targets and qualitative ranges via `bullets`.",
        &[]
    ),
    #[cfg(feature = "c4")]
    diagram("c4", ChartId::C4, DiagramLanguage::C4),
    core(
        "calendar",
        ChartId::Calendar,
        "Calendar heatmap chart options",
        "GitHub-style daily calendar heatmap over a date range (`start_date`, `end_date`, `data`).",
        &[]
    ),
    core(
        "candlestick",
        ChartId::Candlestick,
        "Candlestick chart options",
        "Financial OHLC candlestick or bar chart (`series_list` with 4-value `[open, close, low, high]` chunks).",
        &[]
    ),
    core(
        "chord",
        ChartId::Chord,
        "Chord diagram options",
        "Circular chord diagram showing flows between `nodes` via weighted `links`.",
        &[]
    ),
    #[cfg(feature = "d2")]
    diagram("d2", ChartId::D2, DiagramLanguage::D2),
    #[cfg(feature = "dbml")]
    diagram("dbml", ChartId::Dbml, DiagramLanguage::Dbml),
    #[cfg(feature = "dot")]
    diagram("dot", ChartId::Dot, DiagramLanguage::Dot),
    core(
        "funnel",
        ChartId::Funnel,
        "Funnel chart options",
        "Conversion funnel chart displaying staged values from `series_list`.",
        &[]
    ),
    core(
        "gantt",
        ChartId::Gantt,
        "Gantt chart options",
        "Project schedule timeline rendering `tasks` with start/end dates, rows, progress, and an optional `now` marker.",
        &[]
    ),
    core(
        "gauge",
        ChartId::Gauge,
        "Gauge chart options",
        "Dial/arc gauge chart with configurable min/max, thresholds, pointer, and optional multi-ring mode.",
        &[]
    ),
    core(
        "graph",
        ChartId::Graph,
        "Graph chart options",
        "Network graph with force-directed or circular layout defined by `nodes` and `links`.",
        &[]
    ),
    core(
        "heatmap",
        ChartId::Heatmap,
        "Heatmap chart options",
        "2D matrix heatmap or punch-card chart configured via `x_axis_data`, `y_axis_data`, and `series`.",
        &[]
    ),
    core(
        "histogram",
        ChartId::Histogram,
        "Histogram chart options",
        "Frequency distribution histogram with configurable `bin_count`, `bin_width`, and `percent` mode.",
        &[]
    ),
    core(
        "horizontal_bar",
        ChartId::HorizontalBar,
        "Horizontal bar chart options",
        "Horizontal bar chart with category labels on the y-axis and values on the x-axis.",
        &[]
    ),
    core(
        "line",
        ChartId::Line,
        "Line chart options",
        "Line and area chart supporting smooth curves, step lines, slope-chart endpoint labels, confidence bands, time/value x-axes, and mark lines/points/areas.",
        &[]
    ),
    core(
        "lines",
        ChartId::Lines,
        "Lines flow chart options",
        "Origin-destination curved flow lines, optionally overlaid on a `geo_json` map.",
        &[]
    ),
    core(
        "map",
        ChartId::Map,
        "Choropleth map chart options",
        "Geographic choropleth map rendered from a `geo_json` document and region `data`, with optional geo-scatter or bubble `points`.",
        &[]
    ),
    #[cfg(feature = "mermaid")]
    diagram("mermaid", ChartId::Mermaid, DiagramLanguage::Mermaid),
    multi(
        "multi",
        ChartId::Multi,
        "Multi-chart composition options",
        "Composes multiple `child_charts` vertically or at explicit `(x, y)` coordinates into a single SVG.",
        &[]
    ),
    core(
        "parallel",
        ChartId::Parallel,
        "Parallel coordinates chart options",
        "Multi-dimensional parallel coordinates chart plotting `series_list` across `x_axis_data` dimensions.",
        &[]
    ),
    core(
        "pie",
        ChartId::Pie,
        "Pie / donut chart options",
        "Pie, donut, half-pie, nested-ring, or Nightingale rose chart.",
        &[]
    ),
    #[cfg(feature = "plantuml")]
    diagram("plantuml", ChartId::PlantUml, DiagramLanguage::PlantUml),
    core(
        "polar_bar",
        ChartId::PolarBar,
        "Polar bar chart options",
        "Radial or angular bar chart plotted in polar coordinates.",
        &[]
    ),
    core(
        "radar",
        ChartId::Radar,
        "Radar chart options",
        "Spider/radar chart plotting `series_list` across polygon or circular `indicators`.",
        &[]
    ),
    core(
        "sankey",
        ChartId::Sankey,
        "Sankey diagram options",
        "Directed flow diagram showing weighted `links` between `nodes`.",
        &[]
    ),
    core(
        "scatter",
        ChartId::Scatter,
        "Scatter / bubble chart options",
        "Scatter and bubble plot supporting regression lines, marginal histograms, and density contours.",
        &[]
    ),
    core(
        "stat",
        ChartId::Stat,
        "Stat (KPI card) chart options",
        "Grid of KPI cards showing primary values, period-over-period deltas, and optional sparklines.",
        &[]
    ),
    core(
        "sunburst",
        ChartId::Sunburst,
        "Sunburst chart options",
        "Hierarchical radial sunburst chart rendered from recursive `series_data` nodes.",
        &[]
    ),
    #[cfg(feature = "svgbob")]
    diagram("svgbob", ChartId::Svgbob, DiagramLanguage::Svgbob),
    core(
        "table",
        ChartId::Table,
        "Table chart options",
        "Styled SVG data table with optional column spans, cell styles, and inline sparklines.",
        &[]
    ),
    core(
        "theme_river",
        ChartId::ThemeRiver,
        "Theme river chart options",
        "Stacked streamgraph / theme river chart showing evolution of categories over time.",
        &[]
    ),
    core(
        "timeline",
        ChartId::Timeline,
        "Timeline chart options",
        "Horizontal milestone and roadmap timeline with optional section bands and stacked event cards per period.",
        &[]
    ),
    core(
        "tree",
        ChartId::Tree,
        "Tree chart options",
        "Hierarchical orthogonal or radial tree diagram rendered from recursive `series_data`.",
        &[]
    ),
    core(
        "treemap",
        ChartId::Treemap,
        "Treemap chart options",
        "Nested rectangular treemap rendered from `series_data` or flat `series_list`.",
        &[]
    ),
    core(
        "venn",
        ChartId::Venn,
        "Venn diagram options",
        "Area-proportional or classic equal-radius 1–3 set Venn diagram via `data`.",
        &[]
    ),
    core(
        "waterfall",
        ChartId::Waterfall,
        "Waterfall chart options",
        "Cumulative bridge / waterfall chart showing positive, negative, and total steps via `data`.",
        &[]
    ),
    #[cfg(feature = "wavedrom")]
    diagram("wavedrom", ChartId::WaveDrom, DiagramLanguage::WaveDrom),
    core(
        "word_cloud",
        ChartId::WordCloud,
        "Word cloud chart options",
        "Deterministic spiral word cloud sizing words from `words` by weight.",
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
    pub(crate) retain_transparent: &'a mut bool,
}

#[allow(dead_code)]
pub(crate) struct InheritedMultiOpts<'a> {
    pub(crate) theme: Option<&'a serde_json::Value>,
    pub(crate) sketch: Option<&'a serde_json::Value>,
    pub(crate) animation: Option<&'a serde_json::Value>,
    pub(crate) text_as_paths: Option<&'a serde_json::Value>,
}

/// Laid-out child canvas along with its right/bottom canvas extent.
pub(crate) struct PlacedChildCanvas {
    pub(crate) canvas: Canvas,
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
                retain_transparent: &mut b.retain_transparent,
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
                        let (_, w, h) = c.layout_canvas()?;
                        return Ok((w, Some((w, h))));
                    }
                    #[cfg(feature = "dot")]
                    ChildChart::Dot(c, _) => {
                        let (_, w, h) = c.layout_canvas()?;
                        return Ok((w, Some((w, h))));
                    }
                    #[cfg(feature = "wavedrom")]
                    ChildChart::WaveDrom(c, _) => {
                        let (_, w, h) = c.layout_canvas()?;
                        return Ok((w, Some((w, h))));
                    }
                    #[cfg(feature = "svgbob")]
                    ChildChart::Svgbob(c, _) => {
                        let (_, w, h) = c.layout_canvas()?;
                        return Ok((w, Some((w, h))));
                    }
                    #[cfg(feature = "c4")]
                    ChildChart::C4(c, _) => {
                        let (_, w, h) = c.layout_canvas()?;
                        return Ok((w, Some((w, h))));
                    }
                    #[cfg(feature = "dbml")]
                    ChildChart::Dbml(c, _) => {
                        let (_, w, h) = c.layout_canvas()?;
                        return Ok((w, Some((w, h))));
                    }
                    #[cfg(feature = "plantuml")]
                    ChildChart::PlantUml(c, _) => {
                        let (_, w, h) = c.layout_canvas()?;
                        return Ok((w, Some((w, h))));
                    }
                    #[cfg(feature = "d2")]
                    ChildChart::D2(c, _) => {
                        let (_, w, h) = c.layout_canvas()?;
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
                    let (_, _, height) = c.layout_canvas()?;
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
    pub(crate) fn layout_placed(
        &self,
        x: f32,
        y: f32,
        width: Option<f32>,
        aligned_frame: Option<(f32, f32)>,
        sketch: &Option<SketchConfig>,
        animation: &Option<AnimationConfig>,
        text_as_paths: bool,
        retain_transparent: bool,
    ) -> Result<PlacedChildCanvas> {
        let mut placed = self
            .with_inherited_options(sketch, animation, text_as_paths)
            .into_owned();
        {
            let f = placed.frame_mut();
            *f.x = x;
            *f.y = y;
            *f.retain_transparent = retain_transparent;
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
        let (canvas, out_w, out_h) = ChartEntry::layout_leaf(&placed)?;
        Ok(PlacedChildCanvas {
            canvas,
            right: x + out_w,
            bottom: y + out_h,
        })
    }

    pub(crate) fn account_limits(&self, acc: &mut LimitAccountant<'_>) -> DiagResult<()> {
        match self {
            Self::BoxPlot(c, _) => c.account_limits(acc),
            Self::Chord(c, _) => c.account_limits(acc),
            Self::Graph(c, _) => c.account_limits(acc),
            Self::Histogram(c, _) => c.account_limits(acc),
            Self::Sankey(c, _) => c.account_limits(acc),
            Self::Scatter(c, _) => c.account_limits(acc),
            Self::Sunburst(c, _) => c.account_limits(acc),
            Self::Tree(c, _) => c.account_limits(acc),
            Self::Treemap(c, _) => c.account_limits(acc),
            Self::Venn(c, _) => c.account_limits(acc),
            Self::WordCloud(c, _) => c.account_limits(acc),
            _ => Ok(()),
        }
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

    pub(crate) fn collect_leaf<'doc>(
        chart_type: &str,
        value: &'doc serde_json::Value,
        ctx: &mut codec::EvalCtx<'doc, '_>,
        required: &[&'static str],
        extra_metas: &[&'static ObjectMeta],
        position: Option<(f32, f32)>,
        need_chart: bool,
    ) -> Result<Option<Self>> {
        macro_rules! collect_core {
            ($ty:ty, $variant:ident) => {{
                let (opt, _) = codec::collect_core::<$ty>(value, ctx, extra_metas);
                Ok(if need_chart {
                    opt.map(|c| ChildChart::$variant(c, position))
                } else {
                    None
                })
            }};
        }
        match chart_type {
            "bar" => collect_core!(BarChart, Bar),
            "box_plot" => collect_core!(BoxPlotChart, BoxPlot),
            "bullet" => collect_core!(BulletChart, Bullet),
            "calendar" => collect_core!(CalendarChart, Calendar),
            "candlestick" => collect_core!(CandlestickChart, Candlestick),
            "chord" => collect_core!(ChordChart, Chord),
            "funnel" => collect_core!(FunnelChart, Funnel),
            "gantt" => collect_core!(GanttChart, Gantt),
            "gauge" => collect_core!(GaugeChart, Gauge),
            "graph" => collect_core!(GraphChart, Graph),
            "heatmap" => collect_core!(HeatmapChart, Heatmap),
            "histogram" => collect_core!(HistogramChart, Histogram),
            "horizontal_bar" => collect_core!(HorizontalBarChart, HorizontalBar),
            "line" => collect_core!(LineChart, Line),
            "lines" => collect_core!(LinesChart, Lines),
            "map" => collect_core!(MapChart, Map),
            "parallel" => collect_core!(ParallelChart, Parallel),
            "pie" => collect_core!(PieChart, Pie),
            "polar_bar" => collect_core!(PolarBarChart, PolarBar),
            "radar" => collect_core!(RadarChart, Radar),
            "sankey" => collect_core!(SankeyChart, Sankey),
            "scatter" => collect_core!(ScatterChart, Scatter),
            "stat" => collect_core!(StatChart, Stat),
            "sunburst" => collect_core!(SunburstChart, Sunburst),
            "theme_river" => collect_core!(ThemeRiverChart, ThemeRiver),
            "timeline" => collect_core!(TimelineChart, Timeline),
            "tree" => collect_core!(TreeChart, Tree),
            "treemap" => collect_core!(TreemapChart, Treemap),
            "venn" => collect_core!(VennChart, Venn),
            "waterfall" => collect_core!(WaterfallChart, Waterfall),
            "word_cloud" => collect_core!(WordCloudChart, WordCloud),
            "table" => {
                let mut t = TableChart::new_with_theme(vec![], "");
                let _ = codec::evaluate_object_only(
                    &mut t,
                    &super::table_chart::SPEC,
                    TableChart::init_theme_for_codec,
                    |c, dark| c.dark_theme = dark,
                    value,
                    ctx,
                    required,
                    extra_metas,
                );
                Ok((need_chart && value.is_object()).then_some(ChildChart::Table(t, position)))
            }
            _ => {
                if let Some(lang) = DiagramLanguage::from_chart_type(chart_type)
                    && lang.spec().is_enabled
                {
                    let _ = super::diagram_frontend::evaluate_diagram_options(
                        lang,
                        value,
                        ctx,
                        required,
                        extra_metas,
                    );
                    Ok(None)
                } else {
                    Err(unknown_chart_type(chart_type))
                }
            }
        }
    }
}

pub(crate) type LimitChild = (Option<usize>, ChildChart);
pub(crate) type CollectOutcome = (Vec<ValidationIssue>, Vec<LimitChild>);

pub(crate) fn collect_multi_children<'doc>(
    mut multi: Option<&mut MultiChart>,
    obj: &'doc serde_json::Map<String, serde_json::Value>,
    ctx: &mut codec::EvalCtx<'doc, '_>,
    limits: Option<&RenderLimits>,
    diagram_mode: DiagramCheckMode,
    mut diagram_issues: Option<&mut Vec<ValidationIssue>>,
    mut limit_children: Option<&mut Vec<LimitChild>>,
) {
    let Some(values) = obj.get("child_charts").and_then(|v| v.as_array()) else {
        return;
    };
    let inherited = InheritedMultiOpts {
        theme: obj.get("theme"),
        sketch: obj.get("sketch").filter(|v| !v.is_null()),
        animation: obj.get("animation").filter(|v| !v.is_null()),
        text_as_paths: obj.get("text_as_paths").filter(|v| !v.is_null()),
    };

    let flush_diags = |ctx: &mut codec::EvalCtx<'_, '_>,
                       out_opt: Option<&mut Vec<ValidationIssue>>| {
        if let Some(out) = out_opt {
            for diag in ctx.diags.drain(..) {
                if out.len() < codec::MAX_VALIDATION_ISSUES {
                    out.push(diag.into_validation_issue());
                }
            }
            ctx.limit = codec::MAX_VALIDATION_ISSUES.saturating_sub(out.len());
        }
    };

    for (index, item) in values.iter().enumerate() {
        let total_issues = ctx.diags.len() + diagram_issues.as_ref().map_or(0, |v| v.len());
        if total_issues >= codec::MAX_VALIDATION_ISSUES || ctx.is_full() {
            break;
        }
        ctx.path.push(codec::PathPart::Key("child_charts"));
        ctx.path.push(codec::PathPart::Index(index));
        let Some(orig_obj) = item.as_object() else {
            let path = ctx.current_path();
            ctx.push_diag(
                Diag::params(
                    ErrorCode::InvalidType,
                    path.clone(),
                    format!("{path} must be a JSON object"),
                )
                .with_expected("a JSON object"),
            );
            ctx.path.pop();
            ctx.path.pop();
            if ctx.mode == codec::DecodeMode::FailFast {
                return;
            }
            flush_diags(ctx, diagram_issues.as_deref_mut());
            continue;
        };

        let child_type = match orig_obj.get("type") {
            None | Some(serde_json::Value::Null) => "bar",
            Some(serde_json::Value::String(s)) if s.is_empty() => "bar",
            Some(serde_json::Value::String(s)) => {
                if s == "multi" || !CHILD_CHART_TYPES.contains(&s.as_str()) {
                    ctx.path.push(codec::PathPart::Key("type"));
                    let type_path = ctx.current_path();
                    ctx.path.pop();
                    let valid = CHILD_CHART_TYPES.join(", ");
                    let feature = if DiagramLanguage::from_chart_type(s.as_str()).is_some() {
                        FeatureTag::ChartFeatureDisabled
                    } else {
                        FeatureTag::ChartUnknownType
                    };
                    ctx.push_diag(
                        Diag::params(
                            ErrorCode::InvalidEnum,
                            type_path.clone(),
                            format!(
                                "unknown chart type `{s}` in `{type_path}`; must be one of {valid}"
                            ),
                        )
                        .with_expected(valid)
                        .with_feature(feature),
                    );
                    ctx.path.pop();
                    ctx.path.pop();
                    if ctx.mode == codec::DecodeMode::FailFast {
                        return;
                    }
                    flush_diags(ctx, diagram_issues.as_deref_mut());
                    continue;
                }
                s.as_str()
            }
            Some(_) => {
                ctx.path.push(codec::PathPart::Key("type"));
                ctx.push_expect(ErrorCode::InvalidType, || "a string".to_string());
                ctx.path.pop();
                ctx.path.pop();
                ctx.path.pop();
                if ctx.mode == codec::DecodeMode::FailFast {
                    return;
                }
                flush_diags(ctx, diagram_issues.as_deref_mut());
                continue;
            }
        };

        let Ok(child_spec) = lookup_chart_entry(child_type) else {
            ctx.path.pop();
            ctx.path.pop();
            continue;
        };

        let before = ctx.diags.len();
        let collect_for_limits = limit_children.is_some();
        let decoded = ChildChart::collect_leaf(
            child_type,
            item,
            ctx,
            child_spec.required,
            &[
                &codec::shared::CHILD_CHART_EXTRA_META,
                &codec::shared::ENVELOPE_META,
            ],
            None,
            collect_for_limits,
        );
        if ctx.mode == codec::DecodeMode::FailFast && ctx.diags.len() > before {
            ctx.path.pop();
            ctx.path.pop();
            return;
        }

        flush_diags(ctx, diagram_issues.as_deref_mut());
        if let Some(out) = diagram_issues.as_deref_mut() {
            if out.len() < codec::MAX_VALIDATION_ISSUES
                && let Some(lang) = DiagramLanguage::from_chart_type(child_type)
                && let Some(src) = orig_obj.get("source").and_then(|v| v.as_str())
            {
                ctx.path.push(codec::PathPart::Key("source"));
                let src_path = ctx.current_path();
                ctx.path.pop();
                lang.validate_for_schema(src, src_path, limits, diagram_mode, out);
            }
            ctx.limit = codec::MAX_VALIDATION_ISSUES.saturating_sub(out.len());
        }

        if let Some(lc) = limit_children.as_deref_mut()
            && let Ok(Some(ch)) = decoded
        {
            lc.push((Some(index), ch));
        }

        if let Some(mc) = multi.as_deref_mut()
            && ctx.mode == codec::DecodeMode::FailFast
        {
            let mut x = 0.0;
            let mut y = 0.0;
            let mut exists_position = false;
            if let Some(v) = item.get("x").and_then(scalars::parse_f32) {
                x = v;
                exists_position = true;
            }
            if let Some(v) = item.get("y").and_then(scalars::parse_f32) {
                y = v;
                exists_position = true;
            }
            let position = exists_position.then_some((x, y));
            let col_span = item
                .get("col_span")
                .and_then(scalars::parse_usize)
                .unwrap_or(1);
            let row_span = item
                .get("row_span")
                .and_then(scalars::parse_usize)
                .unwrap_or(1);

            let mut child_map = orig_obj.clone();
            for field in codec::shared::CHILD_CHART_EXTRA_META.fields {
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
            match ChildChart::decode_leaf_checked(child_type, &child_val, true, position) {
                Ok(child) => mc.add_with_span(child, col_span, row_span),
                Err(err) => {
                    let message = match err {
                        Error::Params { message }
                            if !message.contains(&format!("child_charts[{index}]")) =>
                        {
                            format!("child_charts[{index}]: {message}")
                        }
                        other => other.to_string(),
                    };
                    ctx.push_diag(Diag::params(
                        ErrorCode::Params,
                        format!("child_charts[{index}]"),
                        message,
                    ));
                    ctx.path.pop();
                    ctx.path.pop();
                    return;
                }
            }
        }

        ctx.path.pop();
        ctx.path.pop();
    }
}

/// Concrete parsed entry behind the outer chart seam (zero heap-allocated trait objects).
pub(crate) enum ChartEntry {
    Leaf(std::boxed::Box<ChildChart>),
    Multi(std::boxed::Box<MultiChart>),
}

impl ChartEntry {
    pub(crate) fn decode_collect(
        chart_type: &str,
        options: &serde_json::Value,
        limits: Option<&RenderLimits>,
        diagram_mode: DiagramCheckMode,
    ) -> Result<CollectOutcome> {
        let entry = lookup_chart_entry(chart_type)?;
        let registry = codec::GlobalRegistryLookup;
        let mut ctx = codec::EvalCtx::new(codec::DecodeMode::Collect, &registry);
        if chart_type == "multi" {
            let mut mc = MultiChart::new();
            codec::evaluate_object_only(
                &mut mc,
                &super::multi_chart::SPEC,
                MultiChart::init_theme_for_codec,
                |t, dark| t.dark_theme = dark,
                options,
                &mut ctx,
                entry.required,
                &[&codec::shared::ENVELOPE_META],
            );
            let mut issues: Vec<ValidationIssue> = ctx
                .diags
                .drain(..)
                .map(Diag::into_validation_issue)
                .collect();
            let mut limit_children = Vec::new();
            if issues.len() < codec::MAX_VALIDATION_ISSUES
                && let Some(obj) = options.as_object()
            {
                ctx.limit = codec::MAX_VALIDATION_ISSUES - issues.len();
                collect_multi_children(
                    None,
                    obj,
                    &mut ctx,
                    limits,
                    diagram_mode,
                    Some(&mut issues),
                    Some(&mut limit_children),
                );
            }
            issues.truncate(codec::MAX_VALIDATION_ISSUES);
            return Ok((issues, limit_children));
        }

        let decoded = ChildChart::collect_leaf(
            chart_type,
            options,
            &mut ctx,
            entry.required,
            &[&codec::shared::ENVELOPE_META],
            None,
            true,
        )?;
        let mut issues: Vec<ValidationIssue> = ctx
            .diags
            .into_iter()
            .map(Diag::into_validation_issue)
            .collect();
        if let Some(lang) = DiagramLanguage::from_chart_type(chart_type)
            && issues.len() < codec::MAX_VALIDATION_ISSUES
            && let Some(src) = options.get("source").and_then(|v| v.as_str())
        {
            lang.validate_for_schema(src, "source".to_string(), limits, diagram_mode, &mut issues);
        }
        issues.truncate(codec::MAX_VALIDATION_ISSUES);
        let limit_children = decoded.into_iter().map(|c| (None, c)).collect();
        Ok((issues, limit_children))
    }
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

    pub(crate) fn layout_leaf(child: &ChildChart) -> Result<(Canvas, f32, f32)> {
        macro_rules! layout_core {
            ($c:expr) => {{ Ok(($c.canvas()?, $c.width, $c.height)) }};
        }

        match child {
            ChildChart::Bar(c, _) => layout_core!(c),
            ChildChart::Candlestick(c, _) => layout_core!(c),
            ChildChart::HorizontalBar(c, _) => layout_core!(c),
            ChildChart::Line(c, _) => layout_core!(c),
            ChildChart::Pie(c, _) => layout_core!(c),
            ChildChart::Radar(c, _) => layout_core!(c),
            ChildChart::Scatter(c, _) => layout_core!(c),
            ChildChart::Heatmap(c, _) => layout_core!(c),
            ChildChart::Funnel(c, _) => layout_core!(c),
            ChildChart::Waterfall(c, _) => layout_core!(c),
            ChildChart::Calendar(c, _) => layout_core!(c),
            ChildChart::Gauge(c, _) => layout_core!(c),
            ChildChart::Treemap(c, _) => layout_core!(c),
            ChildChart::Venn(c, _) => layout_core!(c),
            ChildChart::BoxPlot(c, _) => layout_core!(c),
            ChildChart::Sunburst(c, _) => layout_core!(c),
            ChildChart::Sankey(c, _) => layout_core!(c),
            ChildChart::Tree(c, _) => layout_core!(c),
            ChildChart::Graph(c, _) => layout_core!(c),
            ChildChart::Parallel(c, _) => layout_core!(c),
            ChildChart::ThemeRiver(c, _) => layout_core!(c),
            ChildChart::Histogram(c, _) => layout_core!(c),
            ChildChart::PolarBar(c, _) => layout_core!(c),
            ChildChart::Chord(c, _) => layout_core!(c),
            ChildChart::Gantt(c, _) => layout_core!(c),
            ChildChart::Map(c, _) => layout_core!(c),
            ChildChart::Lines(c, _) => layout_core!(c),
            ChildChart::Bullet(c, _) => layout_core!(c),
            ChildChart::Stat(c, _) => layout_core!(c),
            ChildChart::Timeline(c, _) => layout_core!(c),
            ChildChart::WordCloud(c, _) => layout_core!(c),
            ChildChart::Table(c, _) => {
                let (canvas, height) = c.layout()?;
                Ok((canvas, c.width, height))
            }
            #[cfg(feature = "mermaid")]
            ChildChart::Mermaid(c, _) => c.layout_canvas(),
            #[cfg(feature = "dot")]
            ChildChart::Dot(c, _) => c.layout_canvas(),
            #[cfg(feature = "wavedrom")]
            ChildChart::WaveDrom(c, _) => c.layout_canvas(),
            #[cfg(feature = "svgbob")]
            ChildChart::Svgbob(c, _) => c.layout_canvas(),
            #[cfg(feature = "c4")]
            ChildChart::C4(c, _) => c.layout_canvas(),
            #[cfg(feature = "dbml")]
            ChildChart::Dbml(c, _) => c.layout_canvas(),
            #[cfg(feature = "plantuml")]
            ChildChart::PlantUml(c, _) => c.layout_canvas(),
            #[cfg(feature = "d2")]
            ChildChart::D2(c, _) => c.layout_canvas(),
        }
    }

    pub(crate) fn svg(&self) -> Result<String> {
        match self {
            Self::Leaf(child) => for_each_leaf_chart!(child.as_ref(), c, c.svg()),
            Self::Multi(multi) => multi.svg(),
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
