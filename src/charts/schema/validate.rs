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

use super::limits::RenderLimits;
use crate::charts::diagram_frontend::DiagramCheckMode;
use crate::charts::entry::ChartEntry;
use crate::charts::error::{Error, Result};

/// One validation issue reported by [`validate_chart_json`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[non_exhaustive]
pub struct ValidationIssue {
    /// Machine-readable issue category (`"unknown_field"`, `"invalid_type"`,
    /// `"invalid_enum"`, `"out_of_range"`, `"invalid_color"`,
    /// `"unknown_theme"`, `"missing_required"`, `"mermaid_syntax"`,
    /// `"dot_syntax"`, …).
    pub code: &'static str,
    /// Dotted/indexed field path (e.g. `"series_list[0].lable_show"`), or `""`
    /// for the root options object.
    pub path: String,
    /// Human-readable diagnostic message (matching `Error::Params`).
    pub message: String,
    /// Expected value shape or valid options, when applicable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    /// Suggested replacement path when an unknown key looks like a typo.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<String>,
    /// 1-based source line number for Mermaid syntax errors.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    /// Stable machine-readable construct or limit tag (e.g. `"mermaid.journey"`,
    /// `"plantuml.legacy_activity"`, `"limit.max_nodes"`), when applicable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub feature: Option<&'static str>,
}

pub(super) fn params(message: String) -> Error {
    Error::Params { message }
}

/// Validates a parsed JSON options document for `chart_type` without
/// rendering, returning all detected issues (up to 50) in a structured list.
///
/// An empty `Vec` means the document is valid. Returns `Err(Error::Params)`
/// when `chart_type` itself is unknown.
pub fn validate_chart_json(
    chart_type: &str,
    options: &serde_json::Value,
) -> Result<Vec<ValidationIssue>> {
    if !crate::charts::limits::is_active()
        && let Some(lim) = crate::charts::env::active_default_limits()
    {
        return super::limits::validate_chart_json_with_limits(chart_type, options, &lim);
    }
    validate_chart_json_with_mode(chart_type, options, None, DiagramCheckMode::Full)
}

pub(super) fn validate_chart_json_collect(
    chart_type: &str,
    options: &serde_json::Value,
    limits: Option<&RenderLimits>,
    diagram_mode: DiagramCheckMode,
) -> Result<crate::charts::entry::CollectOutcome> {
    ChartEntry::decode_collect(chart_type, options, limits, diagram_mode)
}

pub(crate) fn validate_chart_json_with_mode(
    chart_type: &str,
    options: &serde_json::Value,
    limits: Option<&RenderLimits>,
    diagram_mode: DiagramCheckMode,
) -> Result<Vec<ValidationIssue>> {
    validate_chart_json_collect(chart_type, options, limits, diagram_mode).map(|(issues, _)| issues)
}
