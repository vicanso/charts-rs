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

//! Transpiler from JSON Schema (Draft 4/7/2019-09/2020-12) to Mermaid
//! `classDiagram`.

use serde_json::Value;

use super::SourceFormat;
use super::common::{check_json_depth, diagram_err, json_parse_err, prepare_input};
use super::schema_model::ClassModel;
use crate::Result;

/// Transpiles a JSON Schema document (root object plus `$defs` / `definitions`)
/// into Mermaid `classDiagram`.
pub(crate) fn transpile(input: &str) -> Result<String> {
    let clean = prepare_input(SourceFormat::JsonSchema, input)?;
    let doc: Value = serde_json::from_str(clean).map_err(|err| {
        json_parse_err(
            SourceFormat::JsonSchema,
            &err,
            "Provide a valid JSON Schema object.",
        )
    })?;
    check_json_depth(SourceFormat::JsonSchema, &doc)?;

    let Some(root) = doc.as_object() else {
        return Err(diagram_err(
            SourceFormat::JsonSchema,
            Some(1),
            "invalid_schema",
            "JSON Schema root must be a JSON object",
            "Wrap your schema in `{ ... }` with `properties`, `$defs`, or `definitions`.",
        ));
    };

    let has_schema_keywords = [
        "$schema",
        "$id",
        "$defs",
        "definitions",
        "properties",
        "type",
        "allOf",
        "oneOf",
        "anyOf",
        "$ref",
        "items",
        "enum",
    ]
    .iter()
    .any(|kw| root.contains_key(*kw));

    if !has_schema_keywords {
        return Err(diagram_err(
            SourceFormat::JsonSchema,
            Some(1),
            "invalid_schema",
            "JSON object does not contain recognizable JSON Schema keywords",
            "Include JSON Schema keywords such as `properties`, `$defs`, `definitions`, `type`, or `$schema`.",
        ));
    }

    let root_name = root
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Root")
        .to_string();

    let mut model = ClassModel::new(SourceFormat::JsonSchema);
    model.set_root_name(&root_name);

    let root_has_body = root.contains_key("properties")
        || root.contains_key("allOf")
        || root.contains_key("oneOf")
        || root.contains_key("anyOf")
        || root.contains_key("$ref")
        || root.contains_key("enum")
        || root.contains_key("items")
        || root.contains_key("type");

    if root_has_body {
        model.add_schema_object(&root_name, &doc, 0)?;
    }

    for defs_key in ["$defs", "definitions"] {
        if let Some(defs) = root.get(defs_key).and_then(Value::as_object) {
            for (name, schema) in defs {
                model.add_schema_object(name, schema, 0)?;
            }
        }
    }

    if model.is_empty() {
        return Err(diagram_err(
            SourceFormat::JsonSchema,
            Some(1),
            "no_definitions",
            "JSON Schema contains no properties or definitions to visualize",
            "Add `properties`, `type`, `$defs`, or `definitions` to the schema.",
        ));
    }

    Ok(model.to_mermaid_class_diagram())
}
