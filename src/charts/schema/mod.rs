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

//! Validation of the JSON chart options before they are parsed.
//!
//! Every `from_json` first runs its input through [`validate`] with the
//! field table of its chart type (plus the shared [`BASE_FIELDS`]). A
//! misspelt key, a value of the wrong type, an unknown enum value or an
//! out-of-range size is reported as [`Error::Params`] instead of being
//! silently ignored, which used to leave the caller with a default-looking
//! chart and no hint why.

mod catalog;
mod json_schema;
mod limits;
mod repair;
mod validate;

#[cfg(test)]
mod tests;

pub use catalog::{
    ChartInfo, DisambiguationRule, chart_catalog, chart_disambiguation_rules, chart_example,
    list_chart_types, render_chart_from_json, render_chart_from_value,
};
pub use json_schema::{SchemaLevel, chart_json_schema, chart_json_schema_with};
pub(crate) use limits::check_json_value_envelope;
pub use limits::{
    RenderLimits, render_chart_from_json_with_limits, render_chart_from_value_with_limits,
    validate_chart_json_with_limits,
};
pub use repair::{
    AppliedFix, RepairOptions, RepairOutcome, repair_chart_json, repair_chart_json_with_limits,
    repair_chart_json_with_options,
};
pub use validate::{ValidationIssue, validate_chart_json};

pub(crate) use crate::charts::codec::MAX_VALIDATION_ISSUES;
pub(crate) use limits::{serialized_json_len, validate_chart_json_with_limits_and_mode};
pub(crate) use validate::validate_chart_json_with_mode;
