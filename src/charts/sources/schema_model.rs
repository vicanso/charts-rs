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

//! Shared object-schema -> Mermaid `classDiagram` builder used by `OpenApi`
//! and `JsonSchema` transpilers.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde_json::{Map, Value};

use super::SourceFormat;
use super::common::{
    IdRegistry, charge_source_edges, charge_source_nodes, check_source_nesting,
    escape_mermaid_quoted, sanitize_class_field_type,
};
use crate::Result;

#[derive(Clone, Debug)]
struct SchemaField {
    name: String,
    ty: String,
    required: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum RelKind {
    Inherit,
    Assoc,
    DashedAssoc,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct SchemaEdge {
    from: String,
    to: String,
    kind: RelKind,
    label: Option<String>,
    card_left: Option<&'static str>,
    card_right: Option<&'static str>,
}

#[derive(Clone, Debug, Default)]
struct ClassSpec {
    display_name: String,
    annotation: Option<&'static str>,
    fields: Vec<SchemaField>,
    enum_values: Vec<String>,
}

pub(crate) struct ClassModel {
    format: SourceFormat,
    classes: BTreeMap<String, ClassSpec>,
    edges: BTreeSet<SchemaEdge>,
    root_name: Option<String>,
}

impl ClassModel {
    pub(crate) fn new(format: SourceFormat) -> Self {
        Self {
            format,
            classes: BTreeMap::new(),
            edges: BTreeSet::new(),
            root_name: None,
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.classes.is_empty()
    }

    fn ensure_class(&mut self, name: &str) -> Result<&mut ClassSpec> {
        if !self.classes.contains_key(name) {
            charge_source_nodes(self.format, Some(1), 1, "schema class")?;
        }
        Ok(self
            .classes
            .entry(name.to_string())
            .or_insert_with(|| ClassSpec {
                display_name: name.to_string(),
                ..Default::default()
            }))
    }

    fn insert_edge(&mut self, edge: SchemaEdge) -> Result<()> {
        if self.edges.insert(edge) {
            charge_source_edges(self.format, Some(1), 1, "schema relation")?;
        }
        Ok(())
    }

    pub(crate) fn add_schema_object(
        &mut self,
        class_name: &str,
        schema: &Value,
        inline_depth: usize,
    ) -> Result<()> {
        self.add_schema_object_inner(class_name, schema, inline_depth, 0)
    }

    fn add_schema_object_inner(
        &mut self,
        class_name: &str,
        schema: &Value,
        inline_depth: usize,
        recursion_depth: usize,
    ) -> Result<()> {
        self.ensure_class(class_name)?;
        let Some(obj) = schema.as_object() else {
            return Ok(());
        };

        // Enum-only schema
        if let Some(arr) = obj.get("enum").and_then(Value::as_array)
            && !obj.contains_key("properties")
        {
            let spec = self.ensure_class(class_name)?;
            spec.annotation = Some("<<enumeration>>");
            for item in arr {
                let text = match item {
                    Value::String(s) => s.clone(),
                    Value::Number(n) => n.to_string(),
                    Value::Bool(b) => b.to_string(),
                    Value::Null => "null".to_string(),
                    _ => continue,
                };
                spec.enum_values.push(sanitize_class_field_type(&text));
            }
            return Ok(());
        }

        let mut required_names: BTreeSet<String> = BTreeSet::new();
        collect_required(obj, &mut required_names);

        let mut merged_props: BTreeMap<String, &Value> = BTreeMap::new();
        if let Some(props) = obj.get("properties").and_then(Value::as_object) {
            for (k, v) in props {
                merged_props.insert(k.clone(), v);
            }
        }

        // Compose `allOf` bases and inline property blocks.
        if let Some(all_of) = obj.get("allOf").and_then(Value::as_array) {
            for entry in all_of {
                if let Some(ref_str) = entry.get("$ref").and_then(Value::as_str) {
                    let target = self.resolve_ref_name(ref_str);
                    self.ensure_class(&target)?;
                    self.insert_edge(SchemaEdge {
                        from: target,
                        to: class_name.to_string(),
                        kind: RelKind::Inherit,
                        label: None,
                        card_left: None,
                        card_right: None,
                    })?;
                } else if let Some(entry_obj) = entry.as_object() {
                    collect_required(entry_obj, &mut required_names);
                    if let Some(props) = entry_obj.get("properties").and_then(Value::as_object) {
                        for (k, v) in props {
                            merged_props.entry(k.clone()).or_insert(v);
                        }
                    }
                }
            }
        }

        for kw in ["oneOf", "anyOf"] {
            if let Some(variants) = obj.get(kw).and_then(Value::as_array) {
                for variant in variants {
                    if let Some(ref_str) = variant.get("$ref").and_then(Value::as_str) {
                        let target = self.resolve_ref_name(ref_str);
                        self.ensure_class(&target)?;
                        self.insert_edge(SchemaEdge {
                            from: class_name.to_string(),
                            to: target,
                            kind: RelKind::DashedAssoc,
                            label: Some(kw.to_string()),
                            card_left: None,
                            card_right: None,
                        })?;
                    }
                }
            }
        }

        if let Some(ref_str) = obj.get("$ref").and_then(Value::as_str) {
            let target = self.resolve_ref_name(ref_str);
            self.ensure_class(&target)?;
            self.insert_edge(SchemaEdge {
                from: class_name.to_string(),
                to: target,
                kind: RelKind::DashedAssoc,
                label: Some("ref".to_string()),
                card_left: None,
                card_right: None,
            })?;
        }

        // Handle top-level array schema (e.g. root JSON Schema of type array)
        if merged_props.is_empty()
            && is_array_schema(obj)
            && let Some(items) = obj.get("items")
        {
            let elem_ty = self.resolve_type_and_edges(
                class_name,
                "items",
                items,
                true,
                inline_depth,
                recursion_depth,
            )?;
            let spec = self.ensure_class(class_name)?;
            spec.fields.push(SchemaField {
                name: "items".to_string(),
                ty: format!("List~{elem_ty}~"),
                required: true,
            });
            return Ok(());
        }

        for (prop_name, prop_schema) in merged_props {
            let is_req = required_names.contains(&prop_name);
            let ty = self.resolve_type_and_edges(
                class_name,
                &prop_name,
                prop_schema,
                false,
                inline_depth,
                recursion_depth,
            )?;
            let spec = self.ensure_class(class_name)?;
            spec.fields.push(SchemaField {
                name: prop_name,
                ty,
                required: is_req,
            });
        }

        // If schema has no properties, edges, or enum values, record its primitive type if present.
        let needs_fallback = self
            .classes
            .get(class_name)
            .is_some_and(|c| c.fields.is_empty() && c.enum_values.is_empty());
        if needs_fallback && let Some(scalar_ty) = describe_scalar_type(obj) {
            let spec = self.ensure_class(class_name)?;
            spec.annotation = Some("<<type>>");
            spec.fields.push(SchemaField {
                name: "value".to_string(),
                ty: scalar_ty,
                required: true,
            });
        }
        Ok(())
    }

    pub(crate) fn set_root_name(&mut self, root_name: &str) {
        self.root_name = Some(root_name.to_string());
    }

    fn resolve_ref_name(&self, raw_ref: &str) -> String {
        if raw_ref == "#" {
            return self.root_name.clone().unwrap_or_else(|| "Root".to_string());
        }
        if let Some(after) = raw_ref.strip_prefix("#/components/schemas/") {
            return after.split('/').next().unwrap_or(after).to_string();
        }
        if let Some(after) = raw_ref.strip_prefix("#/definitions/") {
            return after.split('/').next().unwrap_or(after).to_string();
        }
        if let Some(after) = raw_ref.strip_prefix("#/$defs/") {
            return after.split('/').next().unwrap_or(after).to_string();
        }
        let seg = raw_ref
            .rsplit('/')
            .next()
            .unwrap_or(raw_ref)
            .trim_start_matches('#');
        if seg.is_empty() {
            "RefType".to_string()
        } else {
            seg.to_string()
        }
    }

    fn resolve_type_and_edges(
        &mut self,
        owner: &str,
        prop_name: &str,
        schema: &Value,
        in_array: bool,
        inline_depth: usize,
        recursion_depth: usize,
    ) -> Result<String> {
        check_source_nesting(self.format, Some(1), recursion_depth, "schema type")?;
        let Some(obj) = schema.as_object() else {
            if schema.as_bool() == Some(true) {
                return Ok("any".to_string());
            }
            return Ok("unknown".to_string());
        };

        if let Some(ref_str) = obj.get("$ref").and_then(Value::as_str) {
            let target = self.resolve_ref_name(ref_str);
            self.ensure_class(&target)?;
            self.insert_edge(SchemaEdge {
                from: owner.to_string(),
                to: target.clone(),
                kind: RelKind::Assoc,
                label: Some(prop_name.to_string()),
                card_left: Some("1"),
                card_right: Some(if in_array { "*" } else { "0..1" }),
            })?;
            return Ok(target);
        }

        // Array schema
        if is_array_schema(obj)
            && let Some(items) = obj.get("items")
        {
            let inner = self.resolve_type_and_edges(
                owner,
                prop_name,
                items,
                true,
                inline_depth,
                recursion_depth + 1,
            )?;
            return Ok(format!("List~{inner}~"));
        }

        // Composed unions (`oneOf` / `anyOf` / `allOf`)
        for kw in ["oneOf", "anyOf", "allOf"] {
            if let Some(variants) = obj.get(kw).and_then(Value::as_array) {
                let mut parts = Vec::new();
                for v in variants {
                    if v.get("type").and_then(Value::as_str) == Some("null") {
                        parts.push("null".to_string());
                    } else if let Some(ref_str) = v.get("$ref").and_then(Value::as_str) {
                        let target = self.resolve_ref_name(ref_str);
                        self.ensure_class(&target)?;
                        self.insert_edge(SchemaEdge {
                            from: owner.to_string(),
                            to: target.clone(),
                            kind: if kw == "allOf" && !in_array {
                                RelKind::Assoc
                            } else {
                                RelKind::DashedAssoc
                            },
                            label: Some(prop_name.to_string()),
                            card_left: Some("1"),
                            card_right: Some(if in_array { "*" } else { "0..1" }),
                        })?;
                        parts.push(target);
                    } else if let Some(scalar) = v.as_object().and_then(describe_scalar_type) {
                        parts.push(scalar);
                    }
                }
                if !parts.is_empty() {
                    return Ok(parts.join(" | "));
                }
            }
        }

        // Map (`additionalProperties: { ... }`)
        if let Some(addl) = obj.get("additionalProperties")
            && addl.is_object()
        {
            let val_ty = self.resolve_type_and_edges(
                owner,
                prop_name,
                addl,
                true,
                inline_depth,
                recursion_depth + 1,
            )?;
            return Ok(format!("Map~string, {val_ty}~"));
        }

        // Inline nested object with properties -> extract child class up to depth 2
        if obj
            .get("properties")
            .and_then(Value::as_object)
            .is_some_and(|p| !p.is_empty())
        {
            if inline_depth < 2 {
                let sub_name = format!("{}_{}", owner, prop_name);
                self.add_schema_object_inner(
                    &sub_name,
                    schema,
                    inline_depth + 1,
                    recursion_depth + 1,
                )?;
                self.insert_edge(SchemaEdge {
                    from: owner.to_string(),
                    to: sub_name.clone(),
                    kind: RelKind::Assoc,
                    label: Some(prop_name.to_string()),
                    card_left: Some("1"),
                    card_right: Some(if in_array { "*" } else { "1" }),
                })?;
                return Ok(sub_name);
            }
            return Ok("object".to_string());
        }

        if let Some(arr) = obj.get("enum").and_then(Value::as_array) {
            let vals: Vec<String> = arr
                .iter()
                .take(4)
                .filter_map(|v| match v {
                    Value::String(s) => Some(s.clone()),
                    Value::Number(n) => Some(n.to_string()),
                    _ => None,
                })
                .collect();
            if !vals.is_empty() {
                let suffix = if arr.len() > 4 { ", ..." } else { "" };
                return Ok(format!("enum[{}{suffix}]", vals.join(" | ")));
            }
        }

        Ok(describe_scalar_type(obj).unwrap_or_else(|| "any".to_string()))
    }

    pub(crate) fn to_mermaid_class_diagram(&self) -> String {
        let mut ids = IdRegistry::default();
        let mut class_ids = BTreeMap::new();
        for name in self.classes.keys() {
            class_ids.insert(name.clone(), ids.intern_mermaid(name, "Class"));
        }

        let mut out = String::from("classDiagram\n");
        for (name, spec) in &self.classes {
            let id = &class_ids[name];
            let display = escape_mermaid_quoted(&spec.display_name, 64).replace(['[', ']'], "_");
            if id == &spec.display_name {
                let _ = writeln!(out, "    class {id} {{");
            } else {
                let _ = writeln!(out, "    class {id}[\"{display}\"] {{");
            }
            if let Some(ann) = spec.annotation {
                let _ = writeln!(out, "        {ann}");
            }
            for val in &spec.enum_values {
                let _ = writeln!(out, "        {val}");
            }
            for field in &spec.fields {
                let fname = sanitize_class_field_type(&field.name);
                let ftype = sanitize_class_field_type(&field.ty);
                if field.required {
                    let _ = writeln!(out, "        +{fname}*: {ftype}");
                } else {
                    let _ = writeln!(out, "        +{fname}?: {ftype}");
                }
            }
            out.push_str("    }\n");
        }

        for edge in &self.edges {
            let from_id = &class_ids[&edge.from];
            let to_id = &class_ids[&edge.to];
            let arrow = match edge.kind {
                RelKind::Inherit => "<|--",
                RelKind::Assoc => "-->",
                RelKind::DashedAssoc => "..>",
            };
            let _ = write!(out, "    {from_id}");
            if let Some(cl) = edge.card_left {
                let _ = write!(out, " \"{cl}\"");
            }
            let _ = write!(out, " {arrow}");
            if let Some(cr) = edge.card_right {
                let _ = write!(out, " \"{cr}\"");
            }
            let _ = write!(out, " {to_id}");
            if let Some(lbl) = &edge.label {
                let safe_lbl = escape_mermaid_quoted(lbl, 40);
                if !safe_lbl.is_empty() {
                    let _ = write!(out, " : \"{safe_lbl}\"");
                }
            }
            out.push('\n');
        }

        out
    }
}

fn collect_required(obj: &Map<String, Value>, out: &mut BTreeSet<String>) {
    if let Some(req) = obj.get("required").and_then(Value::as_array) {
        for item in req {
            if let Some(s) = item.as_str() {
                out.insert(s.to_string());
            }
        }
    }
}

fn is_array_schema(obj: &Map<String, Value>) -> bool {
    match obj.get("type") {
        Some(Value::String(t)) => t == "array",
        Some(Value::Array(arr)) => arr.iter().any(|v| v.as_str() == Some("array")),
        _ => obj.contains_key("items"),
    }
}

fn describe_scalar_type(obj: &Map<String, Value>) -> Option<String> {
    let fmt = obj.get("format").and_then(Value::as_str);
    match obj.get("type") {
        Some(Value::String(t)) => Some(match fmt {
            Some(f) if !f.is_empty() => format!("{t}~{f}~"),
            _ => t.clone(),
        }),
        Some(Value::Array(arr)) => {
            let parts: Vec<&str> = arr.iter().filter_map(Value::as_str).collect();
            if parts.is_empty() {
                None
            } else {
                Some(parts.join(" | "))
            }
        }
        _ => {
            if obj.contains_key("properties") {
                Some("object".to_string())
            } else {
                None
            }
        }
    }
}
