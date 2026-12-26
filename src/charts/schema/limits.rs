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
use super::validate::{ValidationIssue, params, validate_chart_json_collect};
use crate::charts::codec::MAX_VALIDATION_ISSUES;
use crate::charts::diagram_frontend::DiagramCheckMode;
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
    max_hits: usize,
    hits: &mut usize,
    on_hit: &mut impl FnMut(&'static str, ValidationIssue),
) {
    for side in ["width", "height"] {
        if *hits >= max_hits {
            break;
        }
        if let Some(n) = obj.get(side).and_then(|v| v.as_f64())
            && n > limits.max_canvas_side as f64
        {
            let path = format_child_field(child_index, side);
            *hits += 1;
            on_hit(
                "max_canvas_side",
                ValidationIssue {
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
                },
            );
        }
    }
}

fn check_source_limit(
    obj: &serde_json::Map<String, serde_json::Value>,
    child_index: Option<usize>,
    chart_type: &str,
    limits: &RenderLimits,
    max_hits: usize,
    hits: &mut usize,
    on_hit: &mut impl FnMut(&'static str, ValidationIssue),
) {
    if *hits >= max_hits {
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
        *hits += 1;
        on_hit(
            field_name,
            ValidationIssue {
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
            },
        );
    }
}

fn collect_limit_hits(
    chart_type: Option<&str>,
    value: &serde_json::Value,
    limits: &RenderLimits,
    max_hits: usize,
    skip_nesting: bool,
    mut on_hit: impl FnMut(&'static str, ValidationIssue),
) {
    if max_hits == 0 {
        return;
    }
    let mut hits = 0usize;
    if let Some(obj) = value.as_object() {
        check_canvas_sides(obj, None, limits, max_hits, &mut hits, &mut on_hit);
        if let Some(ct) = chart_type {
            check_source_limit(obj, None, ct, limits, max_hits, &mut hits, &mut on_hit);
            if ct == "multi"
                && let Some(children) = obj.get("child_charts").and_then(|v| v.as_array())
            {
                for (i, child) in children.iter().enumerate() {
                    if hits >= max_hits {
                        break;
                    }
                    if let Some(child_obj) = child.as_object() {
                        check_canvas_sides(
                            child_obj,
                            Some(i),
                            limits,
                            max_hits,
                            &mut hits,
                            &mut on_hit,
                        );
                        if let Some(child_type) = child_obj.get("type").and_then(|v| v.as_str()) {
                            check_source_limit(
                                child_obj,
                                Some(i),
                                child_type,
                                limits,
                                max_hits,
                                &mut hits,
                                &mut on_hit,
                            );
                        }
                    }
                }
            }
        }
    }

    if hits < max_hits {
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
        if depth_exceeded && !skip_nesting {
            hits += 1;
            on_hit(
                "max_nesting_depth",
                ValidationIssue {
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
                },
            );
        }
        if points > limits.max_data_points && hits < max_hits {
            on_hit(
                "max_data_points",
                ValidationIssue {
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
                },
            );
        }
    }
}

pub(crate) fn check_limits(
    chart_type: &str,
    value: &serde_json::Value,
    limits: &RenderLimits,
    issues: &mut Vec<ValidationIssue>,
    limit: usize,
) {
    let remaining = limit.saturating_sub(issues.len());
    if remaining == 0 {
        return;
    }
    let skip_nesting = issues
        .iter()
        .any(|i| i.feature == Some("limit.max_nesting_depth"));
    collect_limit_hits(
        Some(chart_type),
        value,
        limits,
        remaining,
        skip_nesting,
        |_, issue| issues.push(issue),
    );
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

/// Checks JSON envelope bounds (`max_canvas_side`, `max_*_source`,
/// `max_nesting_depth`, `max_data_points`) against `limits`, mapping any
/// violation via [`fail_typed_limit`](crate::charts::limits::fail_typed_limit).
pub(crate) fn check_json_value_envelope(
    chart_type: Option<&str>,
    value: &serde_json::Value,
    limits: &RenderLimits,
) -> Result<()> {
    let mut hit: Option<(&'static str, String)> = None;
    collect_limit_hits(chart_type, value, limits, 1, false, |limit_name, issue| {
        if hit.is_none() {
            hit = Some((limit_name, issue.message));
        }
    });
    if let Some((limit_name, message)) = hit {
        return Err(crate::charts::limits::fail_typed_limit(limit_name, message));
    }
    Ok(())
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
    let _guard = crate::charts::limits::LimitsGuard::enter_independent(limits);
    validate_chart_json_with_limits_and_mode(chart_type, options, limits, DiagramCheckMode::Full)
}

pub(crate) fn validate_chart_json_with_limits_and_mode(
    chart_type: &str,
    options: &serde_json::Value,
    limits: &RenderLimits,
    diagram_mode: DiagramCheckMode,
) -> Result<Vec<ValidationIssue>> {
    let _guard = crate::charts::limits::LimitsGuard::enter(limits);
    let (mut issues, limit_items) =
        validate_chart_json_collect(chart_type, options, Some(limits), diagram_mode)?;
    if issues.len() < MAX_VALIDATION_ISSUES {
        check_limits(
            chart_type,
            options,
            limits,
            &mut issues,
            MAX_VALIDATION_ISSUES,
        );
    }
    if issues.len() < MAX_VALIDATION_ISSUES && !limit_items.is_empty() {
        let mut usage = crate::charts::limits::current_usage();
        for (child_idx, item) in &limit_items {
            if issues.len() >= MAX_VALIDATION_ISSUES {
                break;
            }
            match item {
                crate::charts::entry::LimitItem::Core(child) => {
                    let mut diags = Vec::new();
                    let reported_nesting = issues.iter().any(|i| {
                        i.feature == Some("limit.max_nesting_depth")
                            && match child_idx {
                                Some(idx) => i.path.starts_with(&format!("child_charts[{idx}].")),
                                None => !i.path.starts_with("child_charts["),
                            }
                    });
                    let remaining = MAX_VALIDATION_ISSUES - issues.len();
                    let mut acc = crate::charts::limits::LimitAccountant::Validation {
                        limits,
                        usage,
                        issues: &mut diags,
                        max_issues: remaining,
                        child_index: *child_idx,
                        reported_nesting,
                    };
                    let _ = child.account_limits(&mut acc);
                    if let crate::charts::limits::LimitAccountant::Validation {
                        usage: updated,
                        ..
                    } = acc
                    {
                        usage = updated;
                    }
                    for diag in diags {
                        if issues.len() >= MAX_VALIDATION_ISSUES {
                            break;
                        }
                        if diag.feature
                            == Some(crate::charts::error_codes::FeatureTag::LimitMaxCanvasSide)
                            && issues.iter().any(|i| {
                                i.path == diag.path && i.feature == Some("limit.max_canvas_side")
                            })
                        {
                            continue;
                        }
                        issues.push(diag.into_validation_issue());
                    }
                }
                crate::charts::entry::LimitItem::Diagram { lang, source, path } => {
                    let (diag_issues, updated) =
                        crate::charts::limits::with_seeded_ledger(limits, usage, || {
                            let mut out = Vec::new();
                            lang.validate_for_schema(
                                source,
                                path.clone(),
                                Some(limits),
                                diagram_mode,
                                &mut out,
                            );
                            out
                        });
                    usage = updated;
                    for issue in diag_issues {
                        if issues.len() >= MAX_VALIDATION_ISSUES {
                            break;
                        }
                        issues.push(issue);
                    }
                }
            }
        }
    }
    issues.truncate(MAX_VALIDATION_ISSUES);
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
    check_limits(chart_type, &value, limits, &mut limit_issues, 1);
    if let Some(issue) = limit_issues.into_iter().next() {
        if issue.feature == Some("limit.max_nesting_depth") {
            return Err(Error::LimitExceeded {
                limit: "max_nesting_depth",
                message: issue.message,
            });
        }
        return Err(params(issue.message));
    }
    let _guard = crate::charts::limits::LimitsGuard::enter_independent(limits);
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
    check_limits(chart_type, options, limits, &mut limit_issues, 1);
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
    let _guard = crate::charts::limits::LimitsGuard::enter_independent(limits);
    let svg = render_chart_from_value(chart_type, options)?;
    crate::charts::limits::check_svg_bytes(&svg)?;
    Ok(svg)
}
