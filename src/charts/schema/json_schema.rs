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

use super::catalog::{chart_example, chart_schema_meta};
use crate::charts::codec::build_json_schema;
use crate::charts::error::Result;

/// How much of a chart's options [`chart_json_schema_with`] describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum SchemaLevel {
    /// The keys most charts of the type need: the data keys, the title, the
    /// theme and the size. A few hundred tokens instead of a few thousand,
    /// sized for the `inputSchema` of an MCP / LLM tool. Objects that list
    /// only some of their keys have `"additionalProperties": true`: every
    /// other documented key is still accepted (and validated) by
    /// `from_json`.
    Essential,
    /// Every accepted key, with `"additionalProperties": false`.
    #[default]
    Full,
}

/// Returns a Draft 2020-12 JSON Schema describing the options accepted by
/// `chart_type`'s `from_json` (in alphabetical key order: `"bar"`, …,
/// `"word_cloud"`, matching [`list_chart_types`](super::list_chart_types)).
///
/// Generated from the single-source declarative option codec and
/// [`list_themes`](crate::list_themes), with descriptions and defaults from the
/// JSON reference (`docs/json.md`). Every key listed here is both validated
/// and read when building a chart; unknown keys are disallowed
/// (`"additionalProperties": false`).
///
/// Returns [`Error::Params`](crate::Error::Params) listing all valid chart types when `chart_type`
/// is unknown.
///
/// For the `inputSchema` of an LLM tool, prefer
/// [`chart_json_schema_with`] with [`SchemaLevel::Essential`].
pub fn chart_json_schema(chart_type: &str) -> Result<serde_json::Value> {
    chart_json_schema_with(chart_type, SchemaLevel::Full)
}

/// Returns a Draft 2020-12 JSON Schema describing `chart_type`'s options
/// at `level`.
///
/// With [`SchemaLevel::Full`], identical to [`chart_json_schema`]. With
/// [`SchemaLevel::Essential`], only the chart's essential keys are listed
/// and `"additionalProperties"` is `true` so an LLM still gets a full
/// validation error if it guesses a key, and still succeeds when it
/// asks for more.
///
/// ```
/// use charts_rs::{SchemaLevel, chart_json_schema_with};
///
/// let schema = chart_json_schema_with("bar", SchemaLevel::Essential).unwrap();
/// assert!(schema["properties"]["series_list"].is_object());
/// assert!(schema["properties"].get("grid_stroke_color").is_none());
/// ```
pub fn chart_json_schema_with(chart_type: &str, level: SchemaLevel) -> Result<serde_json::Value> {
    let meta = chart_schema_meta(chart_type)?;
    let example = chart_example(chart_type)?;
    Ok(build_json_schema(
        meta.chart_id,
        meta.title,
        meta.description,
        meta.metas,
        meta.required,
        example,
        level,
    ))
}
