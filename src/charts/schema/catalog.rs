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

use crate::charts::codec::{ChartId, ObjectMeta};
use crate::charts::entry::{CHART_TYPES, ChartEntry, lookup_chart_entry};
use crate::charts::error::Result;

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

pub(super) struct ChartSchemaMeta {
    pub(super) chart_id: ChartId,
    pub(super) title: &'static str,
    pub(super) description: &'static str,
    pub(super) metas: &'static [&'static ObjectMeta],
    pub(super) required: &'static [&'static str],
}

pub(super) fn chart_schema_meta(chart_type: &str) -> Result<ChartSchemaMeta> {
    let entry = lookup_chart_entry(chart_type)?;
    Ok(ChartSchemaMeta {
        chart_id: entry.chart_id,
        title: entry.title(),
        description: entry.description(),
        metas: entry.metas(),
        required: entry.required,
    })
}

/// Returns the example options of `chart_type` from the JSON reference
/// (`docs/json.md`): a document that renders as is, handy as a few-shot
/// example for an LLM. `Ok(None)` when the reference has none.
///
/// Returns [`Error::Params`](crate::Error::Params) listing all valid chart types when `chart_type`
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
/// Returns [`Error::Params`](crate::Error::Params) listing all valid chart types when `chart_type` is
/// unknown.
pub fn render_chart_from_json(chart_type: &str, json: &str) -> Result<String> {
    if !crate::charts::limits::is_active()
        && let Some(lim) = crate::charts::env::active_default_limits()
    {
        return super::render_chart_from_json_with_limits(chart_type, json, &lim);
    }
    lookup_chart_entry(chart_type)?;
    let value: serde_json::Value = serde_json::from_str(json)?;
    render_chart_from_value(chart_type, &value)
}

/// Renders a pre-parsed JSON options value for `chart_type` directly to SVG.
///
/// Equivalent to serializing `options` and passing it to
/// [`render_chart_from_json`]. Returns [`Error::Params`](crate::Error::Params) listing all valid
/// chart types when `chart_type` is unknown.
pub fn render_chart_from_value(chart_type: &str, options: &serde_json::Value) -> Result<String> {
    if !crate::charts::limits::is_active()
        && let Some(lim) = crate::charts::env::active_default_limits()
    {
        return super::render_chart_from_value_with_limits(chart_type, options, &lim);
    }
    ChartEntry::from_value(chart_type, options)?.svg()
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
