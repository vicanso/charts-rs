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

//! Transpiler from OpenAPI 3.x / Swagger 2.0 JSON specifications to Mermaid
//! `classDiagram`. YAML OpenAPI input is explicitly rejected with a structured
//! `yaml_unsupported` error and conversion suggestion.

use serde_json::Value;

use super::SourceFormat;
use super::common::{
    check_json_depth, diagram_err, diagram_err_tagged, json_parse_err, prepare_input,
};
use super::schema_model::ClassModel;
use crate::Result;

fn looks_like_yaml_openapi(input: &str) -> Option<usize> {
    let mut first_non_empty: Option<(usize, &str)> = None;
    for (idx, line) in input.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if first_non_empty.is_none() {
            first_non_empty = Some((idx + 1, trimmed));
        }
        if trimmed == "---"
            || trimmed.starts_with("openapi:")
            || trimmed.starts_with("swagger:")
            || trimmed.starts_with("components:")
            || trimmed.starts_with("definitions:")
            || trimmed.starts_with("paths:")
        {
            return Some(idx + 1);
        }
    }
    if let Some((line_no, first)) = first_non_empty
        && !first.starts_with('{')
        && !first.starts_with('[')
        && (first.starts_with('#') || first.contains(": ") || first.ends_with(':'))
    {
        return Some(line_no);
    }
    None
}

fn yaml_unsupported_error(line: usize) -> crate::Error {
    diagram_err_tagged(
        SourceFormat::OpenApi,
        Some(line),
        crate::charts::error_codes::ErrorCode::YamlUnsupported,
        crate::charts::error_codes::FeatureTag::OpenApiYamlInput,
        "YAML OpenAPI input is not supported; OpenAPI transpiler accepts JSON only",
        "Convert YAML OpenAPI to JSON first (for example `yq -o=json spec.yaml` or `python3 -c 'import json,sys,yaml; print(json.dumps(yaml.safe_load(sys.stdin)))' < spec.yaml`) and pass the JSON string.",
    )
}

/// Transpiles OpenAPI 3.x (`components.schemas`) or Swagger 2.0 (`definitions`)
/// JSON into Mermaid `classDiagram`.
pub(crate) fn transpile(input: &str) -> Result<String> {
    let clean = prepare_input(SourceFormat::OpenApi, input)?;
    let trimmed = clean.trim_start();
    if !trimmed.starts_with('{')
        && !trimmed.starts_with('[')
        && let Some(line) = looks_like_yaml_openapi(clean)
    {
        return Err(yaml_unsupported_error(line));
    }

    let doc: Value = match serde_json::from_str(clean) {
        Ok(v) => v,
        Err(err) => {
            if let Some(line) = looks_like_yaml_openapi(clean) {
                return Err(yaml_unsupported_error(line));
            }
            return Err(json_parse_err(
                SourceFormat::OpenApi,
                &err,
                "Provide valid OpenAPI 3.x or Swagger 2.0 JSON (if you have YAML, convert YAML OpenAPI to JSON first).",
            ));
        }
    };
    check_json_depth(SourceFormat::OpenApi, &doc)?;

    let Some(root) = doc.as_object() else {
        return Err(diagram_err(
            SourceFormat::OpenApi,
            Some(1),
            "invalid_openapi",
            "OpenAPI root JSON value must be an object",
            "Provide an OpenAPI 3.x or Swagger 2.0 JSON object with `components.schemas` or `definitions`.",
        ));
    };

    let has_version_marker = root.contains_key("openapi") || root.contains_key("swagger");
    let v3_schemas = root
        .get("components")
        .and_then(|c| c.get("schemas"))
        .and_then(Value::as_object);
    let v2_defs = root.get("definitions").and_then(Value::as_object);

    let Some(schemas) = v3_schemas.or(v2_defs) else {
        let code = if has_version_marker {
            "no_schemas"
        } else {
            "invalid_openapi"
        };
        return Err(diagram_err(
            SourceFormat::OpenApi,
            Some(1),
            code,
            "OpenAPI document has no `components.schemas` (3.x) or `definitions` (2.0)",
            "Include `\"components\": { \"schemas\": { ... } }` (OpenAPI 3.x) or `\"definitions\": { ... }` (Swagger 2.0).",
        ));
    };

    if schemas.is_empty() {
        return Err(diagram_err(
            SourceFormat::OpenApi,
            Some(1),
            "no_schemas",
            "OpenAPI schemas map is empty",
            "Define at least one named schema inside `components.schemas` or `definitions`.",
        ));
    }

    let mut model = ClassModel::new(SourceFormat::OpenApi);
    for (name, schema) in schemas {
        model.add_schema_object(name, schema, 0)?;
    }

    if model.is_empty() {
        return Err(diagram_err(
            SourceFormat::OpenApi,
            Some(1),
            "no_schemas",
            "no renderable classes extracted from OpenAPI schemas",
            "Ensure schemas under `components.schemas` or `definitions` are valid JSON objects.",
        ));
    }

    Ok(model.to_mermaid_class_diagram())
}
