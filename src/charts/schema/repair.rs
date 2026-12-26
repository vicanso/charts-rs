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

use super::catalog::chart_schema_meta;
use super::limits::{RenderLimits, validate_chart_json_with_limits};
use super::validate::{ValidationIssue, validate_chart_json};
use crate::charts::codec::{ActiveRegistryLookup, MAX_VALIDATION_ISSUES, repair_chart};
use crate::charts::error::Result;

/// One deterministic, non-ambiguous fix applied by [`repair_chart_json`] or
/// [`repair_diagram`](crate::repair_diagram).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[non_exhaustive]
pub struct AppliedFix {
    /// Stable lowercase `snake_case` fix category:
    /// - JSON (`"rename_field"`, `"number_from_string"`, `"bool_from_string"`,
    ///   `"normalize_enum_case"`, `"prepend_color_hash"`)
    /// - Diagram source (`"strip_bom"`, `"normalize_crlf"`,
    ///   `"strip_markdown_fence"`)
    pub code: &'static str,
    /// Dotted/indexed JSON field path where the fix occurred (for JSON repairs).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// 1-based line number where the fix occurred (for diagram source repairs).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    /// Original key or value representation before repair.
    pub from: String,
    /// Repaired key or value representation after repair.
    pub to: String,
    /// Concise human-readable description of the applied fix.
    pub message: String,
}

impl AppliedFix {
    pub(crate) fn json(
        fix_code: &'static str,
        path: String,
        from: String,
        to: String,
        message: String,
    ) -> Self {
        Self {
            code: fix_code,
            path: Some(path),
            line: None,
            from,
            to,
            message,
        }
    }

    pub(crate) fn diagram(
        fix_code: &'static str,
        line: Option<usize>,
        from: String,
        to: String,
        message: String,
    ) -> Self {
        Self {
            code: fix_code,
            path: None,
            line,
            from,
            to,
            message,
        }
    }
}

/// Configuration controlling [`repair_chart_json_with_options`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RepairOptions {
    /// Maximum number of fixes to apply in a single call (default: `50`).
    pub max_fixes: usize,
    /// Whether to apply diagram source repairs (`strip_bom`, `normalize_crlf`,
    /// `strip_markdown_fence`) to `"source"` fields on diagram charts and
    /// `"multi"` diagram children (default: `true`).
    pub repair_diagram_source: bool,
}

impl Default for RepairOptions {
    fn default() -> Self {
        Self {
            max_fixes: MAX_VALIDATION_ISSUES,
            repair_diagram_source: true,
        }
    }
}

/// Outcome returned by [`repair_chart_json`], [`repair_chart_json_with_limits`],
/// and [`repair_chart_json_with_options`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[non_exhaustive]
pub struct RepairOutcome {
    /// Repaired JSON options document (identical to input when no fixes applied).
    pub value: serde_json::Value,
    /// Deterministic fixes applied in traversal order.
    pub applied_fixes: Vec<AppliedFix>,
    /// Remaining validation issues after applying fixes (empty iff `value` is valid).
    pub remaining: Vec<ValidationIssue>,
}

/// Applies deterministic, non-ambiguous repairs to JSON chart `options` without
/// touching the global theme/map registries and returns the repaired document,
/// applied fixes, and remaining validation issues.
///
/// Default render entrypoints such as [`render_chart_from_value`](super::render_chart_from_value) never invoke
/// this repair pass automatically.
pub fn repair_chart_json(chart_type: &str, options: &serde_json::Value) -> Result<RepairOutcome> {
    repair_chart_json_with_options(chart_type, options, &RepairOptions::default(), None)
}

/// Like [`repair_chart_json`], validating the repaired document against `limits`.
pub fn repair_chart_json_with_limits(
    chart_type: &str,
    options: &serde_json::Value,
    limits: &RenderLimits,
) -> Result<RepairOutcome> {
    repair_chart_json_with_options(chart_type, options, &RepairOptions::default(), Some(limits))
}

/// Applies deterministic, non-ambiguous repairs to JSON chart `options` using
/// explicit [`RepairOptions`] and optional [`RenderLimits`](super::RenderLimits).
pub fn repair_chart_json_with_options(
    chart_type: &str,
    options: &serde_json::Value,
    repair_options: &RepairOptions,
    limits: Option<&RenderLimits>,
) -> Result<RepairOutcome> {
    let scoped_limits = if limits.is_none() && !crate::charts::limits::is_active() {
        crate::charts::env::active_default_limits()
    } else {
        None
    };
    let effective_limits = limits.or(scoped_limits.as_deref());
    let meta = chart_schema_meta(chart_type)?;
    let _guard = effective_limits.map(crate::charts::limits::LimitsGuard::enter_independent);
    let registry = ActiveRegistryLookup;
    let (repaired, fixes) = repair_chart(
        chart_type,
        meta.metas,
        options,
        repair_options,
        &registry,
        |ct| Ok(chart_schema_meta(ct)?.metas),
    );
    let remaining = match effective_limits {
        Some(lim) => validate_chart_json_with_limits(chart_type, &repaired, lim)?,
        None => validate_chart_json(chart_type, &repaired)?,
    };

    Ok(RepairOutcome {
        value: repaired,
        applied_fixes: fixes,
        remaining,
    })
}
