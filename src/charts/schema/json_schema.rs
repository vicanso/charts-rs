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

use super::catalog::{CHILD_CHART_TYPES, chart_example, chart_schema_meta};
use super::tables::*;
use super::validate::join;
use crate::charts::error::Result;
use crate::charts::theme::list_themes;

fn margin_schema() -> serde_json::Value {
    let mut props = serde_json::Map::new();
    for field in MARGIN_FIELDS {
        props.insert(
            field.name.to_string(),
            serde_json::json!({
                "type": "number",
                "description": format!("{} margin in pixels.", field.name),
            }),
        );
    }
    serde_json::json!({
        "oneOf": [
            {"type": "number"},
            {
                "type": "object",
                "properties": props,
                "additionalProperties": false
            }
        ]
    })
}

fn scale_schema() -> serde_json::Value {
    serde_json::json!({
        "oneOf": [
            {"type": "string", "enum": ["linear", "log", "log2", "log10"]},
            {
                "type": "object",
                "properties": {
                    "type": {
                        "type": "string",
                        "enum": ["log", "linear"],
                        "description": "Axis scale type."
                    },
                    "base": {
                        "type": "number",
                        "exclusiveMinimum": 0,
                        "description": "Logarithm base when `type` is \"log\"."
                    }
                },
                "additionalProperties": false
            }
        ]
    })
}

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

pub(super) const COMMON_ESSENTIAL: &[&str] =
    &["theme", "width", "height", "title_text", "sub_title_text"];
const Y_AXIS_ESSENTIAL: &[&str] = &[
    "y_axis_configs.axis_title",
    "y_axis_configs.axis_formatter",
    "y_axis_configs.axis_min",
    "y_axis_configs.axis_max",
];

/// The keys of [`SchemaLevel::Essential`], besides [`COMMON_ESSENTIAL`]: a
/// path names a key with everything inside it, `a.b` names `b` inside `a`
/// (and only the keys so named of `a`).
pub(super) fn essential_paths(
    chart_type: &str,
) -> (bool, &'static [&'static str], &'static [&'static str]) {
    // (takes the common essential keys, takes the y axis keys, own keys)
    match chart_type {
        "bar" => (
            true,
            Y_AXIS_ESSENTIAL,
            &[
                "x_axis_data",
                "x_axis_title",
                "legend_show",
                "stack_percent",
                "series_list.name",
                "series_list.data",
                "series_list.stack",
                "series_list.label_show",
                "series_list.category",
                "series_list.y_axis_index",
            ],
        ),
        "horizontal_bar" => (
            true,
            &[],
            &[
                "x_axis_data",
                "legend_show",
                "series_list.name",
                "series_list.data",
                "series_list.stack",
                "series_list.label_show",
            ],
        ),
        "line" => (
            true,
            Y_AXIS_ESSENTIAL,
            &[
                "x_axis_data",
                "x_axis_type",
                "x_axis_values",
                "x_axis_title",
                "legend_show",
                "series_list.name",
                "series_list.data",
                "series_list.smooth",
                "series_list.fill",
                "series_list.label_show",
                "series_list.y_axis_index",
                "end_label",
                "end_label_formatter",
            ],
        ),
        "pie" => (
            true,
            &[],
            &[
                "legend_show",
                "radius",
                "inner_radius",
                "rose_type",
                "series_label_position",
                "series_list.name",
                "series_list.data",
                "series_list.ring",
            ],
        ),
        "radar" => (
            true,
            &[],
            &[
                "legend_show",
                "indicators",
                "shape",
                "series_list.name",
                "series_list.data",
            ],
        ),
        "scatter" => (
            true,
            &["y_axis_configs.axis_title"],
            &[
                "legend_show",
                "x_axis_title",
                "bubble",
                "regression",
                "series_list.name",
                "series_list.data",
            ],
        ),
        "candlestick" => (
            true,
            &[],
            &["x_axis_data", "series_list.name", "series_list.data"],
        ),
        "table" => (true, &[], &["data", "text_aligns", "spans"]),
        "heatmap" => (true, &[], &["x_axis_data", "y_axis_data", "series"]),
        "funnel" => (
            true,
            &[],
            &[
                "legend_show",
                "series_label_position",
                "series_list.name",
                "series_list.data",
            ],
        ),
        "waterfall" => (true, &[], &["x_axis_data", "data", "label_show"]),
        // As large as its cells: no `width` / `height`.
        "calendar" => (
            false,
            &[],
            &[
                "theme",
                "title_text",
                "sub_title_text",
                "start_date",
                "end_date",
                "data",
                "min_color",
                "max_color",
            ],
        ),
        "gauge" => (
            true,
            &[],
            &[
                "min",
                "max",
                "value_formatter",
                "thresholds",
                "colors",
                "multi_ring",
                "series_list.name",
                "series_list.data",
            ],
        ),
        "bullet" => (true, &[], &["bullets", "label_show"]),
        "stat" => (
            true,
            &[],
            &[
                "items",
                "items.label",
                "items.value",
                "items.unit",
                "items.delta",
                "items.sparkline",
                "columns",
            ],
        ),
        "treemap" => (true, &[], &["series_data"]),
        "venn" => (true, &[], &["data", "proportional", "label_show"]),
        "box_plot" => (
            true,
            &[],
            &[
                "x_axis_data",
                "legend_show",
                "box_series",
                "violin_series",
                "box_style",
            ],
        ),
        "sunburst" => (
            true,
            &[],
            &[
                "series_data",
                "folded",
                "layout",
                "icicle_orient",
                "inner_radius",
            ],
        ),
        "sankey" => (true, &[], &["nodes", "links", "orient"]),
        "tree" => (true, &[], &["series_data", "orient", "layout"]),
        "graph" => (true, &[], &["nodes", "links", "categories", "layout"]),
        "parallel" | "theme_river" => (
            true,
            &[],
            &[
                "x_axis_data",
                "legend_show",
                "series_list.name",
                "series_list.data",
            ],
        ),
        "timeline" => (
            true,
            &[],
            &[
                "periods",
                "periods.label",
                "periods.events",
                "periods.section",
            ],
        ),
        "word_cloud" => (
            true,
            &[],
            &["words", "min_font_size", "max_font_size", "rotation_angles"],
        ),
        "histogram" => (
            true,
            &[],
            &[
                "bin_count",
                "bin_width",
                "x_axis_title",
                "x_axis_min",
                "x_axis_max",
                "series_list.name",
                "series_list.data",
            ],
        ),
        "polar_bar" => (
            true,
            &[],
            &[
                "x_axis_data",
                "legend_show",
                "category_axis",
                "series_list.name",
                "series_list.data",
                "series_list.stack",
                "series_list.label_show",
            ],
        ),
        "chord" => (true, &[], &["nodes", "links"]),
        "gantt" => (true, &[], &["tasks", "now"]),
        "lines" => (true, &[], &["lines", "curveness", "geo_json"]),
        "map" => (
            true,
            &[],
            &[
                "geo_json",
                "data",
                "colors",
                "thresholds",
                "label_show",
                "points",
                "point_label_show",
            ],
        ),
        "mermaid" => (
            false,
            &[],
            &[
                "source",
                "theme",
                "width",
                "height",
                "title_text",
                "allow_links",
                "theme_variables",
            ],
        ),
        "dot" => (
            false,
            &[],
            &[
                "source",
                "theme",
                "width",
                "height",
                "background_color",
                "font_family",
                "title_text",
                "sub_title_text",
                "allow_links",
            ],
        ),
        "wavedrom" | "svgbob" | "c4" | "dbml" | "plantuml" | "d2" => (
            false,
            &[],
            &[
                "source",
                "theme",
                "width",
                "height",
                "background_color",
                "font_family",
                "title_text",
                "sub_title_text",
                "allow_links",
            ],
        ),
        "multi" => (
            false,
            &[],
            &[
                "theme",
                "gap",
                "child_charts",
                "align_plots",
                "columns",
                "row_gap",
                "column_gap",
            ],
        ),
        _ => (true, &[], &[]),
    }
}

/// What a property should hold to be accepted by [`Color::parse`](crate::Color::parse).
const COLOR_PATTERN: &str =
    r"^\s*(#([0-9a-fA-F]{3,4}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})|rgba?\([^)]*\)|[Tt]ransparent)\s*$";

/// Which keys of an object the schema lists.
#[derive(Clone, Copy)]
enum Filter {
    /// Every key.
    All,
    /// The keys named by the essential paths, under this dotted path.
    Essential,
}

struct SchemaBuilder<'a> {
    chart_type: &'a str,
    level: SchemaLevel,
    essential: Vec<&'static str>,
    uses_tree_node: bool,
}

impl SchemaBuilder<'_> {
    /// Whether `path` is listed, and which of its keys are, when it is.
    fn keep(&self, filter: Filter, path: &str) -> Option<Filter> {
        match filter {
            Filter::All => Some(Filter::All),
            Filter::Essential => {
                if self.essential.contains(&path) {
                    Some(Filter::All)
                } else if self
                    .essential
                    .iter()
                    .any(|e| e.strip_prefix(path).is_some_and(|r| r.starts_with('.')))
                {
                    Some(Filter::Essential)
                } else {
                    None
                }
            }
        }
    }

    fn object(
        &mut self,
        tables: &[&[Field]],
        parent: &str,
        filter: Filter,
    ) -> serde_json::Map<String, serde_json::Value> {
        let reference = crate::charts::schema_doc::reference();
        let mut properties = serde_json::Map::new();
        for field in tables.iter().flat_map(|t| t.iter()) {
            let path = join(parent, field.name);
            let Some(inner) = self.keep(filter, &path) else {
                continue;
            };
            let mut prop = self.property(field, &path, inner);
            let row = reference
                .row(self.chart_type, parent, field.name)
                .or_else(|| {
                    (tables.len() == 1 && std::ptr::eq(tables[0], SYMBOL_FIELDS))
                        .then(|| reference.row("base", "series_list.symbol", field.name))
                        .flatten()
                });
            if let Some(obj) = prop.as_object_mut()
                && let Some(row) = row
            {
                let mut description = crate::charts::schema_doc::plain(row.description);
                match parse_default(row.default) {
                    DocDefault::None => {}
                    DocDefault::Value(value) => {
                        obj.insert("default".to_string(), value);
                    }
                    DocDefault::Note(note) => {
                        description.push_str(&format!(" Default: {note}."));
                    }
                }
                obj.insert(
                    "description".to_string(),
                    serde_json::Value::String(description),
                );
            }
            properties.insert(field.name.to_string(), prop);
        }
        properties
    }

    fn object_schema(&mut self, fields: &[Field], path: &str, filter: Filter) -> serde_json::Value {
        let props = self.object(&[fields], path, filter);
        serde_json::json!({
            "type": "object",
            "properties": props,
            "additionalProperties": matches!(filter, Filter::Essential),
        })
    }

    fn property(&mut self, field: &Field, path: &str, filter: Filter) -> serde_json::Value {
        if self.chart_type == "multi" && field.name == "child_charts" {
            let reference = crate::charts::schema_doc::reference();
            let describe = |key: &str| {
                reference
                    .row("multi", "child_charts", key)
                    .map(|row| crate::charts::schema_doc::plain(row.description))
                    .unwrap_or_default()
            };
            let mut props = serde_json::Map::new();
            props.insert(
                "type".to_string(),
                serde_json::json!({
                    "type": "string",
                    "enum": CHILD_CHART_TYPES,
                    "default": "bar",
                    "description": describe("type"),
                }),
            );
            if self.level == SchemaLevel::Full {
                props.insert(
                    "x".to_string(),
                    serde_json::json!({"type": "number", "description": describe("x")}),
                );
                props.insert(
                    "y".to_string(),
                    serde_json::json!({"type": "number", "description": describe("y")}),
                );
            }
            props.insert(
                "col_span".to_string(),
                serde_json::json!({
                    "type": "integer",
                    "minimum": 0,
                    "maximum": MAX_COUNT,
                    "default": 1,
                    "description": describe("col_span"),
                }),
            );
            props.insert(
                "row_span".to_string(),
                serde_json::json!({
                    "type": "integer",
                    "minimum": 0,
                    "maximum": MAX_COUNT,
                    "default": 1,
                    "description": describe("row_span"),
                }),
            );
            return serde_json::json!({
                "type": "array",
                "items": {
                    "type": "object",
                    "description": "Options of a child chart of `type` (defaults to `bar`). Fetch that child type's schema with chart_json_schema_with(type, SchemaLevel::Essential) (or Full).",
                    "properties": props,
                    "additionalProperties": true
                }
            });
        }
        self.kind_schema(field.kind, path, filter)
    }

    fn kind_schema(&mut self, kind: Kind, path: &str, filter: Filter) -> serde_json::Value {
        let color = || serde_json::json!({"type": "string", "pattern": COLOR_PATTERN});
        match kind {
            Kind::Number => serde_json::json!({"type": "number"}),
            Kind::Size => serde_json::json!({"type": "number", "exclusiveMinimum": 0}),
            Kind::NonNegative => serde_json::json!({"type": "number", "minimum": 0}),
            Kind::Uint => serde_json::json!({"type": "integer", "minimum": 0}),
            Kind::Count => {
                serde_json::json!({"type": "integer", "minimum": 0, "maximum": MAX_COUNT})
            }
            Kind::Index => {
                serde_json::json!({"type": "integer", "minimum": 0, "maximum": MAX_INDEX})
            }
            Kind::IntRange(min, max) => {
                serde_json::json!({"type": "integer", "minimum": min, "maximum": max})
            }
            Kind::NumberRange(min, max) => {
                serde_json::json!({"type": "number", "minimum": min, "maximum": max})
            }
            Kind::Bool => serde_json::json!({"type": "boolean"}),
            Kind::Null => serde_json::json!({"type": "null"}),
            Kind::String => serde_json::json!({"type": "string"}),
            Kind::ThemeName => serde_json::json!({
                "type": "string",
                "enum": list_themes(),
            }),
            Kind::Theme => {
                let object_schema = if self.level == SchemaLevel::Essential {
                    serde_json::json!({
                        "type": "object",
                        "additionalProperties": true,
                    })
                } else {
                    self.object_schema(THEME_OBJECT_FIELDS, path, Filter::All)
                };
                serde_json::json!({
                    "oneOf": [
                        {
                            "type": "string",
                            "enum": list_themes(),
                        },
                        object_schema,
                    ]
                })
            }
            Kind::DarkTheme => {
                let object_schema = if self.level == SchemaLevel::Essential {
                    serde_json::json!({
                        "type": "object",
                        "additionalProperties": true,
                    })
                } else {
                    self.object_schema(DARK_THEME_OBJECT_FIELDS, path, Filter::All)
                };
                serde_json::json!({
                    "oneOf": [
                        {
                            "type": "string",
                            "enum": list_themes(),
                        },
                        object_schema,
                    ]
                })
            }
            Kind::Date => serde_json::json!({
                "type": "string",
                "format": "date",
                "pattern": r"^\d{4}-\d{1,2}-\d{1,2}$"
            }),
            Kind::Color => color(),
            Kind::Enum(values) => serde_json::json!({"type": "string", "enum": values}),
            Kind::Margin => margin_schema(),
            Kind::Scale => scale_schema(),
            Kind::GeoJson => serde_json::json!({
                "oneOf": [{"type": "object"}, {"type": "string"}]
            }),
            Kind::Array => serde_json::json!({"type": "array"}),
            Kind::Items(item) => serde_json::json!({
                "type": "array",
                "items": self.kind_schema(*item, path, filter),
            }),
            Kind::Tuple(items) => {
                let prefix: Vec<_> = items
                    .iter()
                    .map(|k| self.kind_schema(*k, path, filter))
                    .collect();
                serde_json::json!({
                    "type": "array",
                    "prefixItems": prefix,
                    "minItems": items.len(),
                    "maxItems": items.len(),
                    "items": false,
                })
            }
            Kind::AnyOf(variants) => {
                let schemas: Vec<_> = variants
                    .iter()
                    .map(|k| self.kind_schema(*k, path, filter))
                    .collect();
                serde_json::json!({"anyOf": schemas})
            }
            Kind::NumberArray => serde_json::json!({
                "type": "array",
                "items": {"type": ["number", "null"]}
            }),
            Kind::StringArray => serde_json::json!({
                "type": "array",
                "items": {"type": "string"}
            }),
            Kind::ColorArray => serde_json::json!({
                "type": "array",
                "items": {"anyOf": [color(), {"type": "null"}]}
            }),
            Kind::MarkValue => serde_json::json!({
                "oneOf": [
                    {"type": "number"},
                    {"type": "string", "enum": ["average", "min", "max"]}
                ]
            }),
            Kind::XValue => serde_json::json!({
                "type": ["number", "string"],
                "description": "Numeric x value or date / date-time string (e.g. \"2024-01-05\")."
            }),
            Kind::XValues => serde_json::json!({
                "type": "array",
                "items": {"type": ["number", "string", "null"]}
            }),
            Kind::Object(fields) => self.object_schema(fields, path, filter),
            Kind::ArrayOf(fields) if std::ptr::eq(fields, TREE_NODE_FIELDS) => {
                self.uses_tree_node = true;
                serde_json::json!({"type": "array", "items": {"$ref": "#/$defs/tree_node"}})
            }
            Kind::ArrayOf(fields) => {
                let items = self.object_schema(fields, path, filter);
                serde_json::json!({"type": "array", "items": items})
            }
            Kind::SelfArray => {
                self.uses_tree_node = true;
                serde_json::json!({"type": "array", "items": {"$ref": "#/$defs/tree_node"}})
            }
            Kind::ScalarMap => serde_json::json!({
                "type": "object",
                "additionalProperties": {"type": ["string", "number", "boolean"]}
            }),
        }
    }
}

/// What the default column of the reference says.
enum DocDefault {
    None,
    /// A JSON value: `` `600` ``, `` `"light"` ``, `` `[1, 3, 5]` ``, or a
    /// bare string such as `` `#EE6666` ``.
    Value(serde_json::Value),
    /// Words: `theme`, `auto`.
    Note(&'static str),
}

fn parse_default(cell: &'static str) -> DocDefault {
    let cell = cell.trim();
    if cell.is_empty() {
        return DocDefault::None;
    }
    match cell
        .strip_prefix('`')
        .and_then(|c| c.strip_suffix('`'))
        .filter(|c| !c.contains('`'))
    {
        Some(code) => match serde_json::from_str(code) {
            Ok(value) => DocDefault::Value(value),
            // Not JSON: a bare string such as `#EE6666`, unless it was meant
            // to be an object or an array.
            Err(_) if code.starts_with(['{', '[']) => DocDefault::Note(cell),
            Err(_) => DocDefault::Value(serde_json::Value::String(code.to_string())),
        },
        None if cell == "theme" => DocDefault::Note("from the theme"),
        None if cell == "auto" => DocDefault::Note("sized to the content"),
        None => DocDefault::Note(cell),
    }
}

/// Returns a Draft 2020-12 JSON Schema of every JSON option accepted by
/// `chart_type`; the same as [`chart_json_schema_with`] at
/// [`SchemaLevel::Full`].
///
/// Generated from the internal validation field tables and [`list_themes`](crate::list_themes),
/// so the schema stays in lockstep with `from_json`; the descriptions,
/// defaults and the example come from the JSON reference (`docs/json.md`).
/// Returns [`Error::Params`](crate::Error::Params) listing all valid chart types when `chart_type`
/// is unknown.
pub fn chart_json_schema(chart_type: &str) -> Result<serde_json::Value> {
    chart_json_schema_with(chart_type, SchemaLevel::Full)
}

/// Returns a Draft 2020-12 JSON Schema of the JSON options of `chart_type`
/// at the given [`SchemaLevel`].
///
/// Every property carries the `description` (and, where there is one, the
/// `default`) of the JSON reference, and the root carries the chart's
/// example in `examples`. Use [`SchemaLevel::Essential`] for the
/// `inputSchema` of an LLM tool and [`SchemaLevel::Full`] when the model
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
    let reference = crate::charts::schema_doc::reference();
    let mut builder = SchemaBuilder {
        chart_type,
        level,
        essential: vec![],
        uses_tree_node: false,
    };
    let filter = match level {
        SchemaLevel::Full => Filter::All,
        SchemaLevel::Essential => {
            let (common, y_axis, own) = essential_paths(chart_type);
            if common {
                builder.essential.extend_from_slice(COMMON_ESSENTIAL);
            }
            builder.essential.extend_from_slice(y_axis);
            builder.essential.extend_from_slice(own);
            Filter::Essential
        }
    };
    let properties = builder.object(meta.tables(), "", filter);

    let mut description = reference
        .intro(chart_type)
        .map(crate::charts::schema_doc::plain)
        .unwrap_or_else(|| meta.description.to_string());
    if level == SchemaLevel::Essential {
        description.push_str(
            " Only the essential keys are listed; every other key of the full schema is accepted as well.",
        );
    }

    let mut root = serde_json::Map::new();
    root.insert(
        "$schema".to_string(),
        "https://json-schema.org/draft/2020-12/schema".into(),
    );
    root.insert("title".to_string(), meta.title.into());
    root.insert("description".to_string(), description.into());
    root.insert("type".to_string(), "object".into());
    root.insert(
        "properties".to_string(),
        serde_json::Value::Object(properties),
    );
    if !meta.required.is_empty() {
        root.insert("required".to_string(), serde_json::json!(meta.required));
    }
    root.insert(
        "additionalProperties".to_string(),
        serde_json::Value::Bool(level == SchemaLevel::Essential),
    );
    if let Some(example) = chart_example(chart_type)? {
        root.insert("examples".to_string(), serde_json::json!([example]));
    }
    if builder.uses_tree_node {
        let tree_props = builder.object(&[TREE_NODE_FIELDS], "series_data", Filter::All);
        root.insert(
            "$defs".to_string(),
            serde_json::json!({
                "tree_node": {
                    "type": "object",
                    "description": "Recursive hierarchical tree node.",
                    "properties": tree_props,
                    "additionalProperties": false
                }
            }),
        );
    }
    Ok(serde_json::Value::Object(root))
}
