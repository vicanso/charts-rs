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

use super::catalog::{chart_schema_meta, render_chart_from_value};
use super::tables::MAX_VALIDATION_ISSUES;
use super::validate::{ValidationIssue, params, validate_chart_json_inner};
use crate::charts::diagram_lang::DiagramLanguage;
use crate::charts::error::{Error, Result};

/// Resource bounds enforced by [`render_chart_from_json_with_limits`],
/// [`render_chart_from_value_with_limits`],
/// [`validate_chart_json_with_limits`], [`render_diagram_with_limits`](crate::render_diagram_with_limits),
/// and [`validate_diagram_with_limits`](crate::validate_diagram_with_limits).
///
/// Designed for HTTP / MCP servers rendering untrusted JSON payloads and diagrams.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct RenderLimits {
    /// Maximum accepted JSON payload size in bytes (default: 1 MiB).
    pub max_json_bytes: usize,
    /// Maximum accepted canvas `width` or `height` in pixels (default: 8192).
    pub max_canvas_side: f32,
    /// Maximum total elements across all JSON arrays (default: 100,000).
    pub max_data_points: usize,
    /// Maximum Mermaid `source` string length in bytes (default: 64 KiB).
    pub max_mermaid_source: usize,
    /// Maximum Graphviz DOT `source` string length in bytes (default: 64 KiB).
    pub max_dot_source: usize,
    /// Maximum WaveDrom `source` string length in bytes (default: 64 KiB).
    pub max_wavedrom_source: usize,
    /// Maximum svgbob `source` string length in bytes (default: 64 KiB).
    pub max_svgbob_source: usize,
    /// Maximum C4 diagram `source` string length in bytes (default: 64 KiB).
    pub max_c4_source: usize,
    /// Maximum DBML `source` string length in bytes (default: 64 KiB).
    pub max_dbml_source: usize,
    /// Maximum PlantUML `source` string length in bytes (default: 64 KiB).
    pub max_plantuml_source: usize,
    /// Maximum D2 `source` string length in bytes (default: 64 KiB).
    pub max_d2_source: usize,
    /// Maximum diagram `source` string length in bytes for
    /// [`render_diagram_with_limits`](crate::render_diagram_with_limits) and
    /// [`validate_diagram_with_limits`](crate::validate_diagram_with_limits)
    /// (default: 64 KiB).
    pub max_diagram_source: usize,
    /// Maximum total nodes/items across charts, source transpilers, and diagram
    /// languages (default: 2,000). Accumulated across `multi` children.
    pub max_nodes: usize,
    /// Maximum total edges/links across charts, source transpilers, and diagram
    /// languages (default: 8,000). Accumulated across `multi` children.
    pub max_edges: usize,
    /// Maximum hierarchical nesting depth across JSON trees, containers,
    /// subgraphs, states, and structured inputs (default: 64).
    pub max_nesting_depth: usize,
    /// Deterministic computational work budget (step units, never wall-clock)
    /// shared across layout optimization and density estimation (default: 2,000,000).
    pub max_layout_work: u64,
    /// Maximum rendered SVG string byte length allowed from `_with_limits`
    /// renderers (default: 16 MiB).
    pub max_svg_bytes: usize,
}

impl Default for RenderLimits {
    fn default() -> Self {
        Self {
            max_json_bytes: 1024 * 1024,
            max_canvas_side: 8192.0,
            max_data_points: 100_000,
            max_mermaid_source: 64 * 1024,
            max_dot_source: 64 * 1024,
            max_wavedrom_source: 64 * 1024,
            max_svgbob_source: 64 * 1024,
            max_c4_source: 64 * 1024,
            max_dbml_source: 64 * 1024,
            max_plantuml_source: 64 * 1024,
            max_d2_source: 64 * 1024,
            max_diagram_source: 64 * 1024,
            max_nodes: 2_000,
            max_edges: 8_000,
            max_nesting_depth: 64,
            max_layout_work: 2_000_000,
            max_svg_bytes: 16 * 1024 * 1024,
        }
    }
}

fn count_data_points(
    value: &serde_json::Value,
    max: usize,
    depth: usize,
    max_depth: usize,
    count: &mut usize,
    depth_exceeded: &mut bool,
) {
    if *count > max || *depth_exceeded {
        return;
    }
    if depth > max_depth {
        *depth_exceeded = true;
        return;
    }
    match value {
        serde_json::Value::Array(items) => {
            *count = count.saturating_add(items.len());
            if *count > max {
                return;
            }
            for item in items {
                count_data_points(item, max, depth + 1, max_depth, count, depth_exceeded);
                if *count > max || *depth_exceeded {
                    return;
                }
            }
        }
        serde_json::Value::Object(map) => {
            for v in map.values() {
                count_data_points(v, max, depth + 1, max_depth, count, depth_exceeded);
                if *count > max || *depth_exceeded {
                    return;
                }
            }
        }
        _ => {}
    }
}

fn format_child_field(child_index: Option<usize>, field: &str) -> String {
    match child_index {
        Some(i) => format!("child_charts[{i}].{field}"),
        None => field.to_string(),
    }
}

fn check_canvas_sides(
    obj: &serde_json::Map<String, serde_json::Value>,
    child_index: Option<usize>,
    limits: &RenderLimits,
    issues: &mut Vec<ValidationIssue>,
    limit: usize,
) {
    for side in ["width", "height"] {
        if issues.len() >= limit {
            break;
        }
        if let Some(n) = obj.get(side).and_then(|v| v.as_f64())
            && n > limits.max_canvas_side as f64
        {
            let path = format_child_field(child_index, side);
            issues.push(ValidationIssue {
                code: "limit_exceeded",
                path: path.clone(),
                message: format!(
                    "field `{path}` ({n}) exceeds max_canvas_side ({})",
                    limits.max_canvas_side
                ),
                expected: Some(format!("<= {}", limits.max_canvas_side)),
                suggestion: None,
                line: None,
                feature: Some("limit.max_canvas_side"),
            });
        }
    }
}

fn check_source_limit(
    obj: &serde_json::Map<String, serde_json::Value>,
    child_index: Option<usize>,
    chart_type: &str,
    limits: &RenderLimits,
    issues: &mut Vec<ValidationIssue>,
    limit: usize,
) {
    if issues.len() >= limit {
        return;
    }
    let Some(lang) = DiagramLanguage::from_chart_type(chart_type) else {
        return;
    };
    let label = lang.spec().short_label;
    let (max_bytes, field_name) = limits.effective_diagram_source_limit(lang);
    if let Some(src) = obj.get("source").and_then(|v| v.as_str())
        && src.len() > max_bytes
    {
        issues.push(ValidationIssue {
            code: "limit_exceeded",
            path: format_child_field(child_index, "source"),
            message: format!(
                "{label} source ({} bytes) exceeds {field_name} ({max_bytes})",
                src.len()
            ),
            expected: Some(format!("<= {max_bytes} bytes")),
            suggestion: None,
            line: None,
            feature: Some("limit.max_source_bytes"),
        });
    }
}

struct StructuralUsage {
    nodes: usize,
    edges: usize,
    work: u64,
}

fn check_child_structural_limits(
    chart_type: &str,
    obj: &serde_json::Map<String, serde_json::Value>,
    child_index: Option<usize>,
    limits: &RenderLimits,
    usage: &mut StructuralUsage,
    issues: &mut Vec<ValidationIssue>,
    limit: usize,
) {
    use std::collections::HashSet;

    match chart_type {
        "graph" => {
            let mut names: HashSet<&str> = HashSet::new();
            if let Some(nodes) = obj.get("nodes").and_then(|v| v.as_array()) {
                for node in nodes {
                    if let Some(name) = node.get("name").and_then(|v| v.as_str())
                        && !name.is_empty()
                    {
                        names.insert(name);
                    }
                }
            }
            let mut edges = 0usize;
            if let Some(links) = obj.get("links").and_then(|v| v.as_array()) {
                for link in links {
                    if let (Some(src), Some(dst)) = (
                        link.get("source").and_then(|v| v.as_str()),
                        link.get("target").and_then(|v| v.as_str()),
                    ) && !src.is_empty()
                        && !dst.is_empty()
                    {
                        names.insert(src);
                        names.insert(dst);
                        if src != dst {
                            edges += 1;
                        }
                    }
                }
            }
            usage.nodes = usage.nodes.saturating_add(names.len());
            usage.edges = usage.edges.saturating_add(edges);
            if usage.nodes > limits.max_nodes && issues.len() < limit {
                let field = if obj.contains_key("nodes") {
                    "nodes"
                } else {
                    "links"
                };
                issues.push(ValidationIssue {
                    code: "limit_exceeded",
                    path: format_child_field(child_index, field),
                    message: format!(
                        "node count ({}) exceeds max_nodes ({})",
                        usage.nodes, limits.max_nodes
                    ),
                    expected: Some(format!("<= {}", limits.max_nodes)),
                    suggestion: None,
                    line: None,
                    feature: Some("limit.max_nodes"),
                });
            }
            if usage.edges > limits.max_edges && issues.len() < limit {
                issues.push(ValidationIssue {
                    code: "limit_exceeded",
                    path: format_child_field(child_index, "links"),
                    message: format!(
                        "edge count ({}) exceeds max_edges ({})",
                        usage.edges, limits.max_edges
                    ),
                    expected: Some(format!("<= {}", limits.max_edges)),
                    suggestion: None,
                    line: None,
                    feature: Some("limit.max_edges"),
                });
            }
        }
        "sankey" => {
            let mut names: HashSet<&str> = HashSet::new();
            if let Some(nodes) = obj.get("nodes").and_then(|v| v.as_array()) {
                for node in nodes {
                    if let Some(name) = node.get("name").and_then(|v| v.as_str())
                        && !name.is_empty()
                    {
                        names.insert(name);
                    }
                }
            }
            let mut edges = 0usize;
            if let Some(links) = obj.get("links").and_then(|v| v.as_array()) {
                for link in links {
                    if let (Some(src), Some(dst), Some(val)) = (
                        link.get("source").and_then(|v| v.as_str()),
                        link.get("target").and_then(|v| v.as_str()),
                        link.get("value").and_then(|v| v.as_f64()),
                    ) && !src.is_empty()
                        && !dst.is_empty()
                        && src != dst
                        && val.is_finite()
                        && val > 0.0
                    {
                        names.insert(src);
                        names.insert(dst);
                        edges += 1;
                    }
                }
            }
            usage.nodes = usage.nodes.saturating_add(names.len());
            usage.edges = usage.edges.saturating_add(edges);
            if usage.nodes > limits.max_nodes && issues.len() < limit {
                let field = if obj.contains_key("nodes") {
                    "nodes"
                } else {
                    "links"
                };
                issues.push(ValidationIssue {
                    code: "limit_exceeded",
                    path: format_child_field(child_index, field),
                    message: format!(
                        "node count ({}) exceeds max_nodes ({})",
                        usage.nodes, limits.max_nodes
                    ),
                    expected: Some(format!("<= {}", limits.max_nodes)),
                    suggestion: None,
                    line: None,
                    feature: Some("limit.max_nodes"),
                });
            }
            if usage.edges > limits.max_edges && issues.len() < limit {
                issues.push(ValidationIssue {
                    code: "limit_exceeded",
                    path: format_child_field(child_index, "links"),
                    message: format!(
                        "edge count ({}) exceeds max_edges ({})",
                        usage.edges, limits.max_edges
                    ),
                    expected: Some(format!("<= {}", limits.max_edges)),
                    suggestion: None,
                    line: None,
                    feature: Some("limit.max_edges"),
                });
            }
        }
        "chord" => {
            let mut names: HashSet<&str> = HashSet::new();
            if let Some(nodes) = obj.get("nodes").and_then(|v| v.as_array()) {
                for node in nodes {
                    if let Some(name) = node.get("name").and_then(|v| v.as_str())
                        && !name.is_empty()
                    {
                        names.insert(name);
                    }
                }
            }
            let mut edges = 0usize;
            if let Some(links) = obj.get("links").and_then(|v| v.as_array()) {
                for link in links {
                    if let (Some(src), Some(dst), Some(val)) = (
                        link.get("source").and_then(|v| v.as_str()),
                        link.get("target").and_then(|v| v.as_str()),
                        link.get("value").and_then(|v| v.as_f64()),
                    ) && !src.is_empty()
                        && !dst.is_empty()
                        && val.is_finite()
                        && val > 0.0
                    {
                        names.insert(src);
                        names.insert(dst);
                        edges += 1;
                    }
                }
            }
            let v = names.len();
            usage.nodes = usage.nodes.saturating_add(v);
            usage.edges = usage.edges.saturating_add(edges);
            let work = (v as u64)
                .saturating_mul(edges as u64)
                .saturating_add((v as u64).saturating_mul(v as u64))
                .saturating_add(edges as u64);
            usage.work = usage.work.saturating_add(work);
            if usage.nodes > limits.max_nodes && issues.len() < limit {
                issues.push(ValidationIssue {
                    code: "limit_exceeded",
                    path: format_child_field(child_index, "nodes"),
                    message: format!(
                        "node count ({}) exceeds max_nodes ({})",
                        usage.nodes, limits.max_nodes
                    ),
                    expected: Some(format!("<= {}", limits.max_nodes)),
                    suggestion: None,
                    line: None,
                    feature: Some("limit.max_nodes"),
                });
            }
            if usage.edges > limits.max_edges && issues.len() < limit {
                issues.push(ValidationIssue {
                    code: "limit_exceeded",
                    path: format_child_field(child_index, "links"),
                    message: format!(
                        "edge count ({}) exceeds max_edges ({})",
                        usage.edges, limits.max_edges
                    ),
                    expected: Some(format!("<= {}", limits.max_edges)),
                    suggestion: None,
                    line: None,
                    feature: Some("limit.max_edges"),
                });
            }
            if usage.work > limits.max_layout_work && issues.len() < limit {
                issues.push(ValidationIssue {
                    code: "limit_exceeded",
                    path: format_child_field(child_index, "links"),
                    message: format!(
                        "chord layout work ({}) exceeds max_layout_work ({})",
                        usage.work, limits.max_layout_work
                    ),
                    expected: Some(format!("<= {}", limits.max_layout_work)),
                    suggestion: None,
                    line: None,
                    feature: Some("limit.max_layout_work"),
                });
            }
        }
        "tree" | "treemap" | "sunburst" => {
            if let Some(roots) = obj.get("series_data").and_then(|v| v.as_array()) {
                let mut stack: Vec<(&serde_json::Value, usize)> =
                    roots.iter().rev().map(|r| (r, 0)).collect();
                let mut node_count = 0usize;
                let mut reported_nesting = issues
                    .iter()
                    .any(|i| i.feature == Some("limit.max_nesting_depth"));
                while let Some((node, depth)) = stack.pop() {
                    if depth > limits.max_nesting_depth {
                        if !reported_nesting && issues.len() < limit {
                            issues.push(ValidationIssue {
                                code: "limit_exceeded",
                                path: format_child_field(child_index, "series_data"),
                                message: format!(
                                    "nesting depth ({depth}) exceeds max_nesting_depth ({})",
                                    limits.max_nesting_depth
                                ),
                                expected: Some(format!("<= {}", limits.max_nesting_depth)),
                                suggestion: None,
                                line: None,
                                feature: Some("limit.max_nesting_depth"),
                            });
                            reported_nesting = true;
                        }
                        continue;
                    }
                    node_count = node_count.saturating_add(1);
                    if usage.nodes.saturating_add(node_count) > limits.max_nodes {
                        break;
                    }
                    if let Some(children) = node.get("children").and_then(|v| v.as_array()) {
                        for child in children.iter().rev() {
                            stack.push((child, depth + 1));
                        }
                    }
                }
                usage.nodes = usage.nodes.saturating_add(node_count);
                if usage.nodes > limits.max_nodes && issues.len() < limit {
                    issues.push(ValidationIssue {
                        code: "limit_exceeded",
                        path: format_child_field(child_index, "series_data"),
                        message: format!(
                            "node count ({}) exceeds max_nodes ({})",
                            usage.nodes, limits.max_nodes
                        ),
                        expected: Some(format!("<= {}", limits.max_nodes)),
                        suggestion: None,
                        line: None,
                        feature: Some("limit.max_nodes"),
                    });
                }
            } else if chart_type == "sunburst"
                && let Some(folded) = obj.get("folded").and_then(|v| v.as_str())
            {
                let stats = crate::charts::sunburst_chart::folded_structural_stats(folded);
                if stats.max_depth > limits.max_nesting_depth && issues.len() < limit {
                    issues.push(ValidationIssue {
                        code: "limit_exceeded",
                        path: format_child_field(child_index, "folded"),
                        message: format!(
                            "nesting depth ({}) exceeds max_nesting_depth ({})",
                            stats.max_depth, limits.max_nesting_depth
                        ),
                        expected: Some(format!("<= {}", limits.max_nesting_depth)),
                        suggestion: None,
                        line: None,
                        feature: Some("limit.max_nesting_depth"),
                    });
                }
                usage.nodes = usage
                    .nodes
                    .saturating_add(stats.line_count.max(stats.node_count));
                if usage.nodes > limits.max_nodes && issues.len() < limit {
                    issues.push(ValidationIssue {
                        code: "limit_exceeded",
                        path: format_child_field(child_index, "folded"),
                        message: format!(
                            "node count ({}) exceeds max_nodes ({})",
                            usage.nodes, limits.max_nodes
                        ),
                        expected: Some(format!("<= {}", limits.max_nodes)),
                        suggestion: None,
                        line: None,
                        feature: Some("limit.max_nodes"),
                    });
                }
            } else if chart_type == "treemap"
                && let Some(series) = obj.get("series_list").and_then(|v| v.as_array())
            {
                usage.nodes = usage.nodes.saturating_add(series.len());
                if usage.nodes > limits.max_nodes && issues.len() < limit {
                    issues.push(ValidationIssue {
                        code: "limit_exceeded",
                        path: format_child_field(child_index, "series_list"),
                        message: format!(
                            "node count ({}) exceeds max_nodes ({})",
                            usage.nodes, limits.max_nodes
                        ),
                        expected: Some(format!("<= {}", limits.max_nodes)),
                        suggestion: None,
                        line: None,
                        feature: Some("limit.max_nodes"),
                    });
                }
            }
        }
        "word_cloud" => {
            let count = obj
                .get("words")
                .and_then(|v| v.as_array())
                .map(|words| {
                    words
                        .iter()
                        .filter(|w| {
                            w.get("name")
                                .and_then(|n| n.as_str())
                                .is_some_and(|s| !s.trim().is_empty())
                                && w.get("value")
                                    .and_then(|v| v.as_f64())
                                    .is_some_and(|v| v.is_finite() && v > 0.0)
                        })
                        .count()
                })
                .unwrap_or(0);
            usage.nodes = usage.nodes.saturating_add(count);
            if usage.nodes > limits.max_nodes && issues.len() < limit {
                issues.push(ValidationIssue {
                    code: "limit_exceeded",
                    path: format_child_field(child_index, "words"),
                    message: format!(
                        "node count ({}) exceeds max_nodes ({})",
                        usage.nodes, limits.max_nodes
                    ),
                    expected: Some(format!("<= {}", limits.max_nodes)),
                    suggestion: None,
                    line: None,
                    feature: Some("limit.max_nodes"),
                });
            }
        }
        "histogram" => {
            if let Some(bins) = obj.get("bin_count").and_then(|v| v.as_u64()) {
                let capped = (bins as usize).min(1000);
                usage.nodes = usage.nodes.saturating_add(capped);
                if usage.nodes > limits.max_nodes && issues.len() < limit {
                    issues.push(ValidationIssue {
                        code: "limit_exceeded",
                        path: format_child_field(child_index, "bin_count"),
                        message: format!(
                            "node count ({}) exceeds max_nodes ({})",
                            usage.nodes, limits.max_nodes
                        ),
                        expected: Some(format!("<= {}", limits.max_nodes)),
                        suggestion: None,
                        line: None,
                        feature: Some("limit.max_nodes"),
                    });
                }
            }
        }
        "scatter" => {
            if let Some(contour) = obj.get("contour").and_then(|v| v.as_object()) {
                let raw_levels =
                    contour.get("levels").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                let raw_grid = contour
                    .get("grid_size")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) as usize;
                let levels = if raw_levels == 0 {
                    4
                } else {
                    raw_levels.min(8)
                };
                let cells = if raw_grid == 0 {
                    64
                } else {
                    raw_grid.clamp(16, 128)
                };
                let stride = if obj.get("bubble").and_then(|v| v.as_bool()).unwrap_or(false) {
                    3usize
                } else {
                    2usize
                };
                if let Some(series_list) = obj.get("series_list").and_then(|v| v.as_array()) {
                    let mut scatter_work = 0u64;
                    let grid_pts = ((cells + 1) * (cells + 1)) as u64;
                    let trace_work = (levels * cells * cells) as u64;
                    for s in series_list {
                        if let Some(data) = s.get("data").and_then(|v| v.as_array()) {
                            let mut samples = 0u64;
                            for chunk in data.chunks_exact(stride) {
                                if chunk[0].as_f64().is_some_and(f64::is_finite)
                                    && chunk[1].as_f64().is_some_and(f64::is_finite)
                                {
                                    samples += 1;
                                }
                            }
                            if samples >= 8 {
                                scatter_work = scatter_work
                                    .saturating_add(samples.saturating_mul(grid_pts))
                                    .saturating_add(trace_work);
                            }
                        }
                    }
                    usage.work = usage.work.saturating_add(scatter_work);
                    if usage.work > limits.max_layout_work && issues.len() < limit {
                        issues.push(ValidationIssue {
                            code: "limit_exceeded",
                            path: format_child_field(child_index, "contour"),
                            message: format!(
                                "scatter 2D KDE work ({}) exceeds max_layout_work ({})",
                                usage.work, limits.max_layout_work
                            ),
                            expected: Some(format!("<= {}", limits.max_layout_work)),
                            suggestion: None,
                            line: None,
                            feature: Some("limit.max_layout_work"),
                        });
                    }
                }
            }
        }
        "box_plot" => {
            let uses_kde = obj
                .get("box_style")
                .and_then(|v| v.as_str())
                .is_some_and(|s| {
                    s.eq_ignore_ascii_case("violin") || s.eq_ignore_ascii_case("ridgeline")
                });
            let mut kde_work = 0u64;
            if let Some(vseries) = obj.get("violin_series").and_then(|v| v.as_array()) {
                for vs in vseries {
                    if let Some(rows) = vs.get("data").and_then(|v| v.as_array()) {
                        for row in rows {
                            if let Some(vals) = row.as_array() {
                                let count = vals
                                    .iter()
                                    .filter(|x| x.as_f64().is_some_and(f64::is_finite))
                                    .count() as u64;
                                if count >= 2 {
                                    kde_work = kde_work.saturating_add(count.saturating_mul(65));
                                }
                            }
                        }
                    }
                }
            }
            if uses_kde && let Some(bseries) = obj.get("box_series").and_then(|v| v.as_array()) {
                for bs in bseries {
                    if let Some(rows) = bs.get("data").and_then(|v| v.as_array()) {
                        kde_work =
                            kde_work.saturating_add((rows.len() as u64).saturating_mul(9 * 65));
                    }
                }
            }
            usage.work = usage.work.saturating_add(kde_work);
            if usage.work > limits.max_layout_work && issues.len() < limit {
                let field = if obj
                    .get("violin_series")
                    .and_then(|v| v.as_array())
                    .is_some_and(|a| !a.is_empty())
                {
                    "violin_series"
                } else {
                    "box_series"
                };
                issues.push(ValidationIssue {
                    code: "limit_exceeded",
                    path: format_child_field(child_index, field),
                    message: format!(
                        "violin 1D KDE work ({}) exceeds max_layout_work ({})",
                        usage.work, limits.max_layout_work
                    ),
                    expected: Some(format!("<= {}", limits.max_layout_work)),
                    suggestion: None,
                    line: None,
                    feature: Some("limit.max_layout_work"),
                });
            }
        }
        "venn" => {
            if let Some(data_val) = obj.get("data") {
                let (entries, sets, _) = crate::charts::venn_chart::inspect_venn_json(data_val);
                let count = entries.max(sets);
                usage.nodes = usage.nodes.saturating_add(count);
                if usage.nodes > limits.max_nodes && issues.len() < limit {
                    issues.push(ValidationIssue {
                        code: "limit_exceeded",
                        path: format_child_field(child_index, "data"),
                        message: format!(
                            "node count ({}) exceeds max_nodes ({})",
                            usage.nodes, limits.max_nodes
                        ),
                        expected: Some(format!("<= {}", limits.max_nodes)),
                        suggestion: None,
                        line: None,
                        feature: Some("limit.max_nodes"),
                    });
                }
            }
        }
        _ => {}
    }
}

pub(crate) fn check_limits(
    chart_type: &str,
    value: &serde_json::Value,
    limits: &RenderLimits,
    issues: &mut Vec<ValidationIssue>,
    limit: usize,
    validate_structural: bool,
) {
    if let Some(obj) = value.as_object() {
        check_canvas_sides(obj, None, limits, issues, limit);
        check_source_limit(obj, None, chart_type, limits, issues, limit);
        if chart_type == "multi"
            && let Some(children) = obj.get("child_charts").and_then(|v| v.as_array())
        {
            for (i, child) in children.iter().enumerate() {
                if issues.len() >= limit {
                    break;
                }
                if let Some(child_obj) = child.as_object() {
                    check_canvas_sides(child_obj, Some(i), limits, issues, limit);
                    if let Some(child_type) = child_obj.get("type").and_then(|v| v.as_str()) {
                        check_source_limit(child_obj, Some(i), child_type, limits, issues, limit);
                    }
                }
            }
        }
    }

    if issues.len() < limit {
        let mut points = 0usize;
        let mut depth_exceeded = false;
        let max_json_depth = limits.max_nesting_depth.saturating_mul(2).saturating_add(8);
        count_data_points(
            value,
            limits.max_data_points,
            0,
            max_json_depth,
            &mut points,
            &mut depth_exceeded,
        );
        if depth_exceeded
            && !issues
                .iter()
                .any(|i| i.feature == Some("limit.max_nesting_depth"))
        {
            issues.push(ValidationIssue {
                code: "limit_exceeded",
                path: String::new(),
                message: format!(
                    "nesting depth exceeds max_nesting_depth ({})",
                    limits.max_nesting_depth
                ),
                expected: Some(format!("<= {}", limits.max_nesting_depth)),
                suggestion: None,
                line: None,
                feature: Some("limit.max_nesting_depth"),
            });
        }
        if points > limits.max_data_points && issues.len() < limit {
            issues.push(ValidationIssue {
                code: "limit_exceeded",
                path: String::new(),
                message: format!(
                    "total array elements exceed max_data_points ({})",
                    limits.max_data_points
                ),
                expected: Some(format!("<= {}", limits.max_data_points)),
                suggestion: None,
                line: None,
                feature: Some("limit.max_data_points"),
            });
        }
    }

    if validate_structural
        && issues.len() < limit
        && let Some(obj) = value.as_object()
    {
        let (nodes, edges, work) = crate::charts::limits::current_usage();
        let mut usage = StructuralUsage { nodes, edges, work };
        if chart_type == "multi" {
            if let Some(children) = obj.get("child_charts").and_then(|v| v.as_array()) {
                for (i, child) in children.iter().enumerate() {
                    if issues.len() >= limit {
                        break;
                    }
                    if let Some(child_obj) = child.as_object() {
                        let child_type = match child_obj.get("type").and_then(|v| v.as_str()) {
                            None | Some("") => "bar",
                            Some(s) => s,
                        };
                        check_child_structural_limits(
                            child_type,
                            child_obj,
                            Some(i),
                            limits,
                            &mut usage,
                            issues,
                            limit,
                        );
                    }
                }
            }
        } else {
            check_child_structural_limits(chart_type, obj, None, limits, &mut usage, issues, limit);
        }
    }
}

struct CountingWriter(usize);

impl std::io::Write for CountingWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0 = self.0.saturating_add(buf.len());
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Counts serialized compact JSON bytes without allocating a string buffer.
pub(crate) fn serialized_json_len(value: &serde_json::Value) -> usize {
    let mut writer = CountingWriter(0);
    if serde_json::to_writer(&mut writer, value).is_err() {
        return usize::MAX;
    }
    writer.0
}

/// Like [`validate_chart_json`](super::validate_chart_json), plus [`RenderLimits`] enforcement
/// (`max_canvas_side`, `max_data_points`, `max_nodes`, `max_edges`,
/// `max_nesting_depth`, constructive `max_layout_work`, and `max_*_source`),
/// reporting violations with `code: "limit_exceeded"`.
pub fn validate_chart_json_with_limits(
    chart_type: &str,
    options: &serde_json::Value,
    limits: &RenderLimits,
) -> Result<Vec<ValidationIssue>> {
    let _guard = crate::charts::limits::LimitsGuard::enter(limits);
    let mut issues = validate_chart_json_inner(chart_type, options, Some(limits))?;
    if issues.len() < MAX_VALIDATION_ISSUES {
        check_limits(
            chart_type,
            options,
            limits,
            &mut issues,
            MAX_VALIDATION_ISSUES,
            true,
        );
        issues.truncate(MAX_VALIDATION_ISSUES);
    }
    Ok(issues)
}

/// Like [`render_chart_from_json`](super::render_chart_from_json), enforcing [`RenderLimits`] before,
/// during, and after rendering (including `max_svg_bytes`).
pub fn render_chart_from_json_with_limits(
    chart_type: &str,
    json: &str,
    limits: &RenderLimits,
) -> Result<String> {
    chart_schema_meta(chart_type)?;
    if json.len() > limits.max_json_bytes {
        return Err(params(format!(
            "JSON payload ({} bytes) exceeds max_json_bytes ({})",
            json.len(),
            limits.max_json_bytes
        )));
    }
    let value: serde_json::Value = serde_json::from_str(json)?;
    let mut limit_issues = Vec::new();
    check_limits(chart_type, &value, limits, &mut limit_issues, 1, false);
    if let Some(issue) = limit_issues.into_iter().next() {
        if issue.feature == Some("limit.max_nesting_depth") {
            return Err(Error::LimitExceeded {
                limit: "max_nesting_depth",
                message: issue.message,
            });
        }
        return Err(params(issue.message));
    }
    let _guard = crate::charts::limits::LimitsGuard::enter(limits);
    let svg = render_chart_from_value(chart_type, &value)?;
    crate::charts::limits::check_svg_bytes(&svg)?;
    Ok(svg)
}

/// Like [`render_chart_from_value`](super::render_chart_from_value), enforcing [`RenderLimits`] before,
/// during, and after rendering (including `max_svg_bytes`).
pub fn render_chart_from_value_with_limits(
    chart_type: &str,
    options: &serde_json::Value,
    limits: &RenderLimits,
) -> Result<String> {
    chart_schema_meta(chart_type)?;
    let mut limit_issues = Vec::new();
    check_limits(chart_type, options, limits, &mut limit_issues, 1, false);
    if let Some(issue) = limit_issues.into_iter().next() {
        if issue.feature == Some("limit.max_nesting_depth") {
            return Err(Error::LimitExceeded {
                limit: "max_nesting_depth",
                message: issue.message,
            });
        }
        return Err(params(issue.message));
    }
    let json_len = serialized_json_len(options);
    if json_len > limits.max_json_bytes {
        return Err(params(format!(
            "JSON payload ({json_len} bytes) exceeds max_json_bytes ({})",
            limits.max_json_bytes
        )));
    }
    let _guard = crate::charts::limits::LimitsGuard::enter(limits);
    let svg = render_chart_from_value(chart_type, options)?;
    crate::charts::limits::check_svg_bytes(&svg)?;
    Ok(svg)
}
