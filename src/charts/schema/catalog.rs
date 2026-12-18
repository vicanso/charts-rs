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

use super::tables::*;
use super::validate::params;
#[cfg(feature = "c4")]
use crate::charts::C4Chart;
#[cfg(feature = "d2")]
use crate::charts::D2Chart;
#[cfg(feature = "dbml")]
use crate::charts::DbmlChart;
#[cfg(feature = "dot")]
use crate::charts::DotChart;
#[cfg(feature = "mermaid")]
use crate::charts::MermaidChart;
#[cfg(feature = "plantuml")]
use crate::charts::PlantUmlChart;
#[cfg(feature = "svgbob")]
use crate::charts::SvgbobChart;
#[cfg(feature = "wavedrom")]
use crate::charts::WaveDromChart;
use crate::charts::error::{Error, Result};
use crate::charts::{
    BarChart, BoxPlotChart, BulletChart, CalendarChart, CandlestickChart, ChordChart, FunnelChart,
    GanttChart, GaugeChart, GraphChart, HeatmapChart, HistogramChart, HorizontalBarChart,
    LineChart, LinesChart, MapChart, MultiChart, ParallelChart, PieChart, PolarBarChart,
    RadarChart, SankeyChart, ScatterChart, StatChart, SunburstChart, TableChart, ThemeRiverChart,
    TimelineChart, TreeChart, TreemapChart, VennChart, WaterfallChart, WordCloudChart,
};

/// All supported chart type names accepted by [`chart_json_schema`](super::chart_json_schema) and
/// [`render_chart_from_json`].
pub(super) const CHART_TYPES: &[&str] = &[
    "bar",
    "box_plot",
    "bullet",
    #[cfg(feature = "c4")]
    "c4",
    "calendar",
    "candlestick",
    "chord",
    #[cfg(feature = "d2")]
    "d2",
    #[cfg(feature = "dbml")]
    "dbml",
    #[cfg(feature = "dot")]
    "dot",
    "funnel",
    "gantt",
    "gauge",
    "graph",
    "heatmap",
    "histogram",
    "horizontal_bar",
    "line",
    "lines",
    "map",
    #[cfg(feature = "mermaid")]
    "mermaid",
    "multi",
    "parallel",
    "pie",
    #[cfg(feature = "plantuml")]
    "plantuml",
    "polar_bar",
    "radar",
    "sankey",
    "scatter",
    "stat",
    "sunburst",
    #[cfg(feature = "svgbob")]
    "svgbob",
    "table",
    "theme_river",
    "timeline",
    "tree",
    "treemap",
    "venn",
    "waterfall",
    #[cfg(feature = "wavedrom")]
    "wavedrom",
    "word_cloud",
];

/// All chart types that can be nested inside a `multi` chart's `child_charts`.
pub(super) const CHILD_CHART_TYPES: &[&str] = &[
    "bar",
    "box_plot",
    "bullet",
    #[cfg(feature = "c4")]
    "c4",
    "calendar",
    "candlestick",
    "chord",
    #[cfg(feature = "d2")]
    "d2",
    #[cfg(feature = "dbml")]
    "dbml",
    #[cfg(feature = "dot")]
    "dot",
    "funnel",
    "gantt",
    "gauge",
    "graph",
    "heatmap",
    "histogram",
    "horizontal_bar",
    "line",
    "lines",
    "map",
    #[cfg(feature = "mermaid")]
    "mermaid",
    "parallel",
    "pie",
    #[cfg(feature = "plantuml")]
    "plantuml",
    "polar_bar",
    "radar",
    "sankey",
    "scatter",
    "stat",
    "sunburst",
    #[cfg(feature = "svgbob")]
    "svgbob",
    "table",
    "theme_river",
    "timeline",
    "tree",
    "treemap",
    "venn",
    "waterfall",
    #[cfg(feature = "wavedrom")]
    "wavedrom",
    "word_cloud",
];

/// Returns all supported chart type names in alphabetical order.
///
/// Includes the 32 core chart types plus `"multi"` composition (33 default
/// names), plus `"mermaid"`, `"dot"`, `"dbml"`, `"wavedrom"`, `"svgbob"`,
/// `"plantuml"`, `"c4"`, and `"d2"` when those optional features are enabled.
/// Every returned name is accepted by [`chart_json_schema`](super::chart_json_schema) and
/// [`render_chart_from_json`].
pub fn list_chart_types() -> &'static [&'static str] {
    CHART_TYPES
}

fn unknown_chart_type(chart_type: &str) -> Error {
    params(format!(
        "unknown chart type `{chart_type}`; valid types: {}",
        list_chart_types().join(", ")
    ))
}

pub(super) struct ChartSchemaMeta {
    pub(super) title: &'static str,
    pub(super) description: &'static str,
    tables: [&'static [Field]; 2],
    table_count: usize,
    pub(super) required: &'static [&'static str],
}

impl ChartSchemaMeta {
    pub(super) fn tables(&self) -> &[&'static [Field]] {
        &self.tables[..self.table_count]
    }
}

pub(super) fn chart_schema_meta(chart_type: &str) -> Result<ChartSchemaMeta> {
    let meta = match chart_type {
        "bar" => ChartSchemaMeta {
            title: "Bar chart options",
            description: "Vertical bar chart (supports grouped, stacked, percent-stacked, bar+line mixin, and error bars).",
            tables: [BASE_FIELDS, BAR_FIELDS],
            table_count: 2,
            required: &[],
        },
        "box_plot" => ChartSchemaMeta {
            title: "Box plot chart options",
            description: "Box-and-whisker or violin plot showing distribution quartiles and kernel density contours via `box_series` or `violin_series`.",
            tables: [BASE_FIELDS, BOX_PLOT_FIELDS],
            table_count: 2,
            required: &[],
        },
        "bullet" => ChartSchemaMeta {
            title: "Bullet chart options",
            description: "Compact KPI bullet chart comparing actual values against targets and qualitative ranges via `bullets`.",
            tables: [BASE_FIELDS, BULLET_FIELDS],
            table_count: 2,
            required: &[],
        },
        "calendar" => ChartSchemaMeta {
            title: "Calendar heatmap chart options",
            description: "GitHub-style daily calendar heatmap over a date range (`start_date`, `end_date`, `data`).",
            tables: [BASE_FIELDS, CALENDAR_FIELDS],
            table_count: 2,
            required: &[],
        },
        "candlestick" => ChartSchemaMeta {
            title: "Candlestick chart options",
            description: "Financial OHLC candlestick or bar chart (`series_list` with 4-value `[open, close, low, high]` chunks).",
            tables: [BASE_FIELDS, CANDLESTICK_FIELDS],
            table_count: 2,
            required: &[],
        },
        "chord" => ChartSchemaMeta {
            title: "Chord diagram options",
            description: "Circular chord diagram showing flows between `nodes` via weighted `links`.",
            tables: [BASE_FIELDS, CHORD_FIELDS],
            table_count: 2,
            required: &[],
        },
        "funnel" => ChartSchemaMeta {
            title: "Funnel chart options",
            description: "Conversion funnel chart displaying staged values from `series_list`.",
            tables: [BASE_FIELDS, FUNNEL_FIELDS],
            table_count: 2,
            required: &[],
        },
        "gantt" => ChartSchemaMeta {
            title: "Gantt chart options",
            description: "Project schedule timeline rendering `tasks` with start/end dates, rows, progress, and an optional `now` marker.",
            tables: [BASE_FIELDS, GANTT_FIELDS],
            table_count: 2,
            required: &[],
        },
        "gauge" => ChartSchemaMeta {
            title: "Gauge chart options",
            description: "Dial/arc gauge chart with configurable min/max, thresholds, pointer, and optional multi-ring mode.",
            tables: [BASE_FIELDS, GAUGE_FIELDS],
            table_count: 2,
            required: &[],
        },
        "graph" => ChartSchemaMeta {
            title: "Graph chart options",
            description: "Network graph with force-directed or circular layout defined by `nodes` and `links`.",
            tables: [BASE_FIELDS, GRAPH_FIELDS],
            table_count: 2,
            required: &[],
        },
        "heatmap" => ChartSchemaMeta {
            title: "Heatmap chart options",
            description: "2D matrix heatmap or punch-card chart configured via `x_axis_data`, `y_axis_data`, and `series`.",
            tables: [BASE_FIELDS, HEATMAP_FIELDS],
            table_count: 2,
            required: &[],
        },
        "histogram" => ChartSchemaMeta {
            title: "Histogram chart options",
            description: "Frequency distribution histogram with configurable `bin_count`, `bin_width`, and `percent` mode.",
            tables: [BASE_FIELDS, HISTOGRAM_FIELDS],
            table_count: 2,
            required: &[],
        },
        "horizontal_bar" => ChartSchemaMeta {
            title: "Horizontal bar chart options",
            description: "Horizontal bar chart with category labels on the y-axis and values on the x-axis.",
            tables: [BASE_FIELDS, HORIZONTAL_BAR_FIELDS],
            table_count: 2,
            required: &[],
        },
        "line" => ChartSchemaMeta {
            title: "Line chart options",
            description: "Line and area chart supporting smooth curves, step lines, slope-chart endpoint labels, confidence bands, time/value x-axes, and mark lines/points/areas.",
            tables: [BASE_FIELDS, LINE_FIELDS],
            table_count: 2,
            required: &[],
        },
        "lines" => ChartSchemaMeta {
            title: "Lines flow chart options",
            description: "Origin-destination curved flow lines, optionally overlaid on a `geo_json` map.",
            tables: [BASE_FIELDS, LINES_FIELDS],
            table_count: 2,
            required: &[],
        },
        "map" => ChartSchemaMeta {
            title: "Choropleth map chart options",
            description: "Geographic choropleth map rendered from a `geo_json` document and region `data`, with optional geo-scatter or bubble `points`.",
            tables: [BASE_FIELDS, MAP_FIELDS],
            table_count: 2,
            required: &[],
        },
        #[cfg(feature = "mermaid")]
        "mermaid" => ChartSchemaMeta {
            title: "Mermaid diagram options",
            description: "Pure-Rust Mermaid diagram renderer supporting 21 diagram types from a Mermaid `source` string.",
            tables: [MERMAID_FIELDS, &[]],
            table_count: 1,
            required: &["source"],
        },
        #[cfg(feature = "dot")]
        "dot" => ChartSchemaMeta {
            title: "Graphviz DOT diagram options",
            description: "Pure-Rust Graphviz DOT diagram renderer supporting `digraph` (layered Sugiyama) and `graph` (force/circular) from a DOT `source` string.",
            tables: [DOT_FIELDS, &[]],
            table_count: 1,
            required: &["source"],
        },
        #[cfg(feature = "wavedrom")]
        "wavedrom" => ChartSchemaMeta {
            title: "WaveDrom diagram options",
            description: "Pure-Rust WaveDrom timing waveform (`signal`) and register bitfield (`reg`) renderer from a WaveDrom JSON/JSON5 `source` string.",
            tables: [WAVEDROM_FIELDS, &[]],
            table_count: 1,
            required: &["source"],
        },
        #[cfg(feature = "svgbob")]
        "svgbob" => ChartSchemaMeta {
            title: "svgbob ASCII diagram options",
            description: "Pure-Rust svgbob ASCII and Unicode box-drawing diagram renderer from an ASCII art `source` string.",
            tables: [SVGBOB_FIELDS, &[]],
            table_count: 1,
            required: &["source"],
        },
        #[cfg(feature = "c4")]
        "c4" => ChartSchemaMeta {
            title: "C4 architecture diagram options",
            description: "Pure-Rust C4 architecture diagram renderer supporting Structurizr DSL (`workspace`), Mermaid C4 (`C4Context`..`C4Deployment`), and PlantUML C4 from a `source` string.",
            tables: [C4_FIELDS, &[]],
            table_count: 1,
            required: &["source"],
        },
        #[cfg(feature = "dbml")]
        "dbml" => ChartSchemaMeta {
            title: "DBML ER diagram options",
            description: "Pure-Rust Database Markup Language (DBML) entity-relationship diagram renderer from a `source` string.",
            tables: [DBML_FIELDS, &[]],
            table_count: 1,
            required: &["source"],
        },
        #[cfg(feature = "plantuml")]
        "plantuml" => ChartSchemaMeta {
            title: "PlantUML subset diagram options",
            description: "Pure-Rust PlantUML diagram renderer supporting sequence, class, modern activity, state, component, mindmap, WBS, and gantt (plus PlantUML C4 when `c4` is enabled) from a `source` string.",
            tables: [PLANTUML_FIELDS, &[]],
            table_count: 1,
            required: &["source"],
        },
        #[cfg(feature = "d2")]
        "d2" => ChartSchemaMeta {
            title: "D2 diagram options",
            description: "Pure-Rust D2 declarative diagram renderer supporting nodes, nested containers, edges, `sql_table`, and `class` shapes from a `source` string.",
            tables: [D2_FIELDS, &[]],
            table_count: 1,
            required: &["source"],
        },
        "multi" => ChartSchemaMeta {
            title: "Multi-chart composition options",
            description: "Composes multiple `child_charts` vertically or at explicit `(x, y)` coordinates into a single SVG.",
            tables: [MULTI_FIELDS, &[]],
            table_count: 1,
            required: &[],
        },
        "parallel" => ChartSchemaMeta {
            title: "Parallel coordinates chart options",
            description: "Multi-dimensional parallel coordinates chart plotting `series_list` across `x_axis_data` dimensions.",
            tables: [BASE_FIELDS, &[]],
            table_count: 1,
            required: &[],
        },
        "pie" => ChartSchemaMeta {
            title: "Pie / donut chart options",
            description: "Pie, donut, half-pie, nested-ring, or Nightingale rose chart.",
            tables: [BASE_FIELDS, PIE_FIELDS],
            table_count: 2,
            required: &[],
        },
        "polar_bar" => ChartSchemaMeta {
            title: "Polar bar chart options",
            description: "Radial or angular bar chart plotted in polar coordinates.",
            tables: [BASE_FIELDS, POLAR_BAR_FIELDS],
            table_count: 2,
            required: &[],
        },
        "radar" => ChartSchemaMeta {
            title: "Radar chart options",
            description: "Spider/radar chart plotting `series_list` across polygon or circular `indicators`.",
            tables: [BASE_FIELDS, RADAR_FIELDS],
            table_count: 2,
            required: &[],
        },
        "sankey" => ChartSchemaMeta {
            title: "Sankey diagram options",
            description: "Directed flow diagram showing weighted `links` between `nodes`.",
            tables: [BASE_FIELDS, SANKEY_FIELDS],
            table_count: 2,
            required: &[],
        },
        "scatter" => ChartSchemaMeta {
            title: "Scatter / bubble chart options",
            description: "Scatter and bubble plot supporting regression lines, marginal histograms, and density contours.",
            tables: [BASE_FIELDS, SCATTER_FIELDS],
            table_count: 2,
            required: &[],
        },
        "stat" => ChartSchemaMeta {
            title: "Stat (KPI card) chart options",
            description: "Grid of KPI cards showing primary values, period-over-period deltas, and optional sparklines.",
            tables: [BASE_FIELDS, STAT_FIELDS],
            table_count: 2,
            required: &[],
        },
        "sunburst" => ChartSchemaMeta {
            title: "Sunburst chart options",
            description: "Hierarchical radial sunburst chart rendered from recursive `series_data` nodes.",
            tables: [BASE_FIELDS, SUNBURST_FIELDS],
            table_count: 2,
            required: &[],
        },
        "table" => ChartSchemaMeta {
            title: "Table chart options",
            description: "Styled SVG data table with optional column spans, cell styles, and inline sparklines.",
            tables: [TABLE_FIELDS, &[]],
            table_count: 1,
            required: &[],
        },
        "theme_river" => ChartSchemaMeta {
            title: "Theme river chart options",
            description: "Stacked streamgraph / theme river chart showing evolution of categories over time.",
            tables: [BASE_FIELDS, THEME_RIVER_FIELDS],
            table_count: 2,
            required: &[],
        },
        "timeline" => ChartSchemaMeta {
            title: "Timeline chart options",
            description: "Horizontal milestone and roadmap timeline with optional section bands and stacked event cards per period.",
            tables: [BASE_FIELDS, TIMELINE_FIELDS],
            table_count: 2,
            required: &[],
        },
        "tree" => ChartSchemaMeta {
            title: "Tree chart options",
            description: "Hierarchical orthogonal or radial tree diagram rendered from recursive `series_data`.",
            tables: [BASE_FIELDS, TREE_FIELDS],
            table_count: 2,
            required: &[],
        },
        "treemap" => ChartSchemaMeta {
            title: "Treemap chart options",
            description: "Nested rectangular treemap rendered from `series_data` or flat `series_list`.",
            tables: [BASE_FIELDS, TREEMAP_FIELDS],
            table_count: 2,
            required: &[],
        },
        "venn" => ChartSchemaMeta {
            title: "Venn diagram options",
            description: "Area-proportional or classic equal-radius 1–3 set Venn diagram via `data`.",
            tables: [BASE_FIELDS, VENN_FIELDS],
            table_count: 2,
            required: &[],
        },
        "waterfall" => ChartSchemaMeta {
            title: "Waterfall chart options",
            description: "Cumulative bridge / waterfall chart showing positive, negative, and total steps via `data`.",
            tables: [BASE_FIELDS, WATERFALL_FIELDS],
            table_count: 2,
            required: &[],
        },
        "word_cloud" => ChartSchemaMeta {
            title: "Word cloud chart options",
            description: "Deterministic spiral word cloud sizing words from `words` by weight.",
            tables: [BASE_FIELDS, WORD_CLOUD_FIELDS],
            table_count: 2,
            required: &[],
        },
        _ => return Err(unknown_chart_type(chart_type)),
    };
    Ok(meta)
}

/// Returns the example options of `chart_type` from the JSON reference
/// (`docs/json.md`): a document that renders as is, handy as a few-shot
/// example for an LLM. `Ok(None)` when the reference has none.
///
/// Returns [`Error::Params`] listing all valid chart types when `chart_type`
/// is unknown.
pub fn chart_example(chart_type: &str) -> Result<Option<serde_json::Value>> {
    chart_schema_meta(chart_type)?;
    Ok(crate::charts::schema_doc::reference()
        .example(chart_type)
        .and_then(|json| serde_json::from_str(json).ok()))
}

/// Parses a JSON options document for `chart_type` and renders it directly to
/// an SVG string.
///
/// Supports every chart type returned by [`list_chart_types`] (including
/// `"multi"`, `"mermaid"`, `"dot"`, `"dbml"`, `"wavedrom"`, `"svgbob"`,
/// `"plantuml"`, `"c4"`, and `"d2"` when their optional features are enabled).
/// Returns [`Error::Params`] listing all valid chart types when `chart_type` is
/// unknown.
pub fn render_chart_from_json(chart_type: &str, json: &str) -> Result<String> {
    match chart_type {
        "bar" => BarChart::from_json(json)?.svg(),
        "box_plot" => BoxPlotChart::from_json(json)?.svg(),
        "bullet" => BulletChart::from_json(json)?.svg(),
        #[cfg(feature = "c4")]
        "c4" => C4Chart::from_json(json)?.svg(),
        "calendar" => CalendarChart::from_json(json)?.svg(),
        "candlestick" => CandlestickChart::from_json(json)?.svg(),
        "chord" => ChordChart::from_json(json)?.svg(),
        #[cfg(feature = "d2")]
        "d2" => D2Chart::from_json(json)?.svg(),
        #[cfg(feature = "dbml")]
        "dbml" => DbmlChart::from_json(json)?.svg(),
        #[cfg(feature = "dot")]
        "dot" => DotChart::from_json(json)?.svg(),
        "funnel" => FunnelChart::from_json(json)?.svg(),
        "gantt" => GanttChart::from_json(json)?.svg(),
        "gauge" => GaugeChart::from_json(json)?.svg(),
        "graph" => GraphChart::from_json(json)?.svg(),
        "heatmap" => HeatmapChart::from_json(json)?.svg(),
        "histogram" => HistogramChart::from_json(json)?.svg(),
        "horizontal_bar" => HorizontalBarChart::from_json(json)?.svg(),
        "line" => LineChart::from_json(json)?.svg(),
        "lines" => LinesChart::from_json(json)?.svg(),
        "map" => MapChart::from_json(json)?.svg(),
        #[cfg(feature = "mermaid")]
        "mermaid" => MermaidChart::from_json(json)?.svg(),
        "multi" => MultiChart::from_json(json)?.svg(),
        "parallel" => ParallelChart::from_json(json)?.svg(),
        "pie" => PieChart::from_json(json)?.svg(),
        #[cfg(feature = "plantuml")]
        "plantuml" => PlantUmlChart::from_json(json)?.svg(),
        "polar_bar" => PolarBarChart::from_json(json)?.svg(),
        "radar" => RadarChart::from_json(json)?.svg(),
        "sankey" => SankeyChart::from_json(json)?.svg(),
        "scatter" => ScatterChart::from_json(json)?.svg(),
        "stat" => StatChart::from_json(json)?.svg(),
        "sunburst" => SunburstChart::from_json(json)?.svg(),
        #[cfg(feature = "svgbob")]
        "svgbob" => SvgbobChart::from_json(json)?.svg(),
        "table" => TableChart::from_json(json)?.svg(),
        "theme_river" => ThemeRiverChart::from_json(json)?.svg(),
        "timeline" => TimelineChart::from_json(json)?.svg(),
        "tree" => TreeChart::from_json(json)?.svg(),
        "treemap" => TreemapChart::from_json(json)?.svg(),
        "venn" => VennChart::from_json(json)?.svg(),
        "waterfall" => WaterfallChart::from_json(json)?.svg(),
        #[cfg(feature = "wavedrom")]
        "wavedrom" => WaveDromChart::from_json(json)?.svg(),
        "word_cloud" => WordCloudChart::from_json(json)?.svg(),
        _ => Err(unknown_chart_type(chart_type)),
    }
}

/// Renders a pre-parsed JSON options value for `chart_type` directly to SVG.
///
/// Equivalent to serializing `options` and passing it to
/// [`render_chart_from_json`]. Returns [`Error::Params`] listing all valid
/// chart types when `chart_type` is unknown.
pub fn render_chart_from_value(chart_type: &str, options: &serde_json::Value) -> Result<String> {
    chart_schema_meta(chart_type)?;
    let json = serde_json::to_string(options)?;
    render_chart_from_json(chart_type, &json)
}

/// Catalog entry describing a chart type for discovery tools such as MCP
/// `list_chart_types`.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[non_exhaustive]
pub struct ChartInfo {
    /// Identifier passed to [`chart_json_schema_with`](super::chart_json_schema_with) and [`render_chart_from_json`].
    pub name: &'static str,
    /// Short human-readable title.
    pub title: &'static str,
    /// Concise description of the chart type.
    pub description: String,
    /// High-level group (`"core"` or `"diagram"`).
    pub category: &'static str,
    /// Workloads and data shapes this chart fits best.
    pub best_for: String,
    /// Situations where another chart or diagram type should be chosen instead.
    pub avoid_when: String,
    /// Enabled sibling chart types to consider instead (`list_chart_types` names).
    pub alternatives: Vec<&'static str>,
    /// Primary JSON keys carrying this chart's input data.
    pub primary_keys: Vec<&'static str>,
    /// Important JSON configuration keys (with dot notation for nested object/array fields).
    pub key_options: Vec<&'static str>,
    /// Concise usage hint or caveat.
    pub note: String,
    /// Minimal renderable JSON example from `docs/json.md`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub example: Option<serde_json::Value>,
}

/// Returns metadata and an example for every supported chart type in the same
/// alphabetical order as [`list_chart_types`].
pub fn chart_catalog() -> Vec<ChartInfo> {
    let reference = crate::charts::schema_doc::reference();
    let enabled = list_chart_types();
    enabled
        .iter()
        .map(|&name| {
            let meta = chart_schema_meta(name).expect("listed chart type has metadata");
            let description = reference
                .intro(name)
                .map(crate::charts::schema_doc::plain)
                .unwrap_or_else(|| meta.description.to_string());
            let example = chart_example(name).ok().flatten();
            let guide = reference.guide(name);
            ChartInfo {
                name,
                title: meta.title,
                description,
                category: guide.map_or("core", |g| g.category),
                best_for: guide
                    .map(|g| crate::charts::schema_doc::plain(g.best_for))
                    .unwrap_or_default(),
                avoid_when: guide
                    .map(|g| crate::charts::schema_doc::plain(g.avoid_when))
                    .unwrap_or_default(),
                alternatives: guide
                    .map(|g| {
                        g.alternatives
                            .iter()
                            .copied()
                            .filter(|alt| enabled.contains(alt))
                            .collect()
                    })
                    .unwrap_or_default(),
                primary_keys: guide.map_or_else(Vec::new, |g| g.primary_keys.clone()),
                key_options: guide.map_or_else(Vec::new, |g| g.key_options.clone()),
                note: guide
                    .map(|g| crate::charts::schema_doc::plain(g.note))
                    .unwrap_or_default(),
                example,
            }
        })
        .collect()
}

/// Disambiguation guidance across closely related chart or diagram types.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[non_exhaustive]
pub struct DisambiguationRule {
    /// Short topic heading grouping the candidate chart types.
    pub topic: &'static str,
    /// Enabled candidate chart types compared by this rule.
    pub chart_types: Vec<&'static str>,
    /// Concise rule explaining when to pick each candidate.
    pub rule: String,
}

/// Returns chart selection disambiguation rules parsed from `docs/json.md`,
/// filtered to chart types enabled in the current build.
pub fn chart_disambiguation_rules() -> Vec<DisambiguationRule> {
    let enabled = list_chart_types();
    crate::charts::schema_doc::reference()
        .disambiguations()
        .iter()
        .filter_map(|doc| {
            let chart_types: Vec<&'static str> = doc
                .chart_types
                .iter()
                .copied()
                .filter(|ct| enabled.contains(ct))
                .collect();
            if chart_types.len() < 2 {
                return None;
            }
            Some(DisambiguationRule {
                topic: doc.topic,
                chart_types,
                rule: crate::charts::schema_doc::plain(doc.rule),
            })
        })
        .collect()
}
