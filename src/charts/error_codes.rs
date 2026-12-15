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

//! Machine-readable error code and feature tag registries (`R-34`).
//!
//! [`error_codes`] and [`feature_tags`] provide the stable semver-governed
//! contract used by callers and hosted MCP servers to aggregate diagnostics
//! without persisting raw user input.

/// Metadata describing one machine-readable error code emitted by `charts-rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[non_exhaustive]
pub struct CodeInfo {
    /// Stable lowercase `snake_case` error code string.
    pub code: &'static str,
    /// High-level diagnostic category (`"core"`, `"validation"`, `"diagram"`, `"raster"`, `"pdf"`, `"source"`).
    pub category: &'static str,
    /// Concise explanation of when this code is emitted.
    pub description: &'static str,
    /// Version in which this code was retired, if ever.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retired_in: Option<&'static str>,
}

/// Metadata describing one stable `feature` tag emitted on
/// [`ValidationIssue`](crate::ValidationIssue) and
/// [`DiagramIssue`](crate::DiagramIssue).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[non_exhaustive]
pub struct FeatureTagInfo {
    /// Stable `<domain>.<construct>` lowercase `snake_case` tag.
    pub tag: &'static str,
    /// Leading domain prefix (such as `"mermaid"`, `"plantuml"`, `"limit"`).
    pub domain: &'static str,
    /// Concise explanation of the construct or limit identified by this tag.
    pub description: &'static str,
    /// Version in which an unsupported construct became supported and stopped
    /// emitting this rejection tag, if applicable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retired_in: Option<&'static str>,
}

const fn code(code: &'static str, category: &'static str, description: &'static str) -> CodeInfo {
    CodeInfo {
        code,
        category,
        description,
        retired_in: None,
    }
}

const fn tag(tag: &'static str, domain: &'static str, description: &'static str) -> FeatureTagInfo {
    FeatureTagInfo {
        tag,
        domain,
        description,
        retired_in: None,
    }
}

const fn retired_tag(
    tag: &'static str,
    domain: &'static str,
    description: &'static str,
    retired_in: &'static str,
) -> FeatureTagInfo {
    FeatureTagInfo {
        tag,
        domain,
        description,
        retired_in: Some(retired_in),
    }
}

/// All registered error codes in alphabetical order.
static ERROR_CODES: &[CodeInfo] = &[
    code(
        "ambiguous_diagram",
        "diagram",
        "WaveDrom input contains both `signal` and `reg` root keys or ambiguous mode.",
    ),
    code(
        "c4_syntax",
        "validation",
        "C4 diagram `source` failed syntax validation inside chart JSON validation.",
    ),
    code(
        "d2_syntax",
        "validation",
        "D2 diagram `source` failed syntax validation inside chart JSON validation.",
    ),
    code(
        "dark_theme_incompatible",
        "core",
        "Light and dark passes produced incompatible geometry or SVG DOM trees for `dark_theme`.",
    ),
    code(
        "dbml_syntax",
        "validation",
        "DBML diagram `source` failed syntax validation inside chart JSON validation.",
    ),
    code(
        "dot",
        "diagram",
        "Graphviz DOT parser or renderer error returned from `Error::Dot`.",
    ),
    code(
        "dot_syntax",
        "validation",
        "Graphviz DOT `source` failed syntax validation inside chart JSON validation.",
    ),
    code(
        "duplicate_id",
        "diagram",
        "Duplicate element or boundary identifier in a C4 diagram.",
    ),
    code(
        "empty_diagram",
        "diagram",
        "Diagram parsed cleanly into zero renderable elements or lanes.",
    ),
    code(
        "empty_input",
        "diagram",
        "Input string is empty or contains only whitespace/comments.",
    ),
    code(
        "feature_disabled",
        "diagram",
        "Requested diagram language or integration requires an uncompiled Cargo feature.",
    ),
    code(
        "font_not_found",
        "core",
        "Requested font family is missing from the font registry.",
    ),
    code(
        "grid_too_large",
        "diagram",
        "svgbob ASCII grid dimensions or byte size exceed bounds.",
    ),
    code(
        "ignored_skinparam",
        "diagram",
        "Non-allowlisted PlantUML `skinparam` directive was ignored with a warning.",
    ),
    code(
        "image_encode",
        "raster",
        "Raster image encoder (`png`/`jpeg`/`webp`/`avif`) failed.",
    ),
    code(
        "image_raw",
        "raster",
        "RGBA pixel buffer length does not match target image dimensions.",
    ),
    code(
        "image_size",
        "raster",
        "Raster target width or height is zero or invalid.",
    ),
    code(
        "invalid_bitfield",
        "diagram",
        "WaveDrom register `reg` field definition or bit width is invalid.",
    ),
    code(
        "invalid_cargo_metadata",
        "source",
        "`cargo metadata` JSON is missing required workspace or package fields.",
    ),
    code(
        "invalid_character",
        "diagram",
        "svgbob input contains disallowed control characters.",
    ),
    code(
        "invalid_color",
        "validation",
        "Color value is not a valid hex string, CSS `rgb()`/`rgba()`, or named color.",
    ),
    code(
        "invalid_config",
        "diagram",
        "WaveDrom `config` object contains invalid properties or values.",
    ),
    code(
        "invalid_constraint",
        "diagram",
        "D2 `sql_table` or `class` member constraint is not supported.",
    ),
    code(
        "invalid_data",
        "diagram",
        "WaveDrom `data` array or wave data mapping is malformed.",
    ),
    code(
        "invalid_dimensions",
        "diagram",
        "svgbob computed SVG canvas dimensions are zero or non-finite.",
    ),
    code(
        "invalid_direction",
        "diagram",
        "D2 `direction` value is not one of `up`, `down`, `left`, `right`.",
    ),
    code(
        "invalid_edge",
        "diagram",
        "WaveDrom `edge` specification has an invalid operator or node label.",
    ),
    code(
        "invalid_enum",
        "validation",
        "JSON string value is outside the allowed enumeration for that field.",
    ),
    code(
        "invalid_group",
        "diagram",
        "WaveDrom signal group nesting or array structure is invalid.",
    ),
    code(
        "invalid_json",
        "source",
        "JSON-based source-format input failed `serde_json` parsing.",
    ),
    code(
        "invalid_openapi",
        "source",
        "OpenAPI JSON document is missing expected version or schema objects.",
    ),
    code(
        "invalid_option",
        "diagram",
        "Diagram render option (such as `width` or `height`) is non-finite or negative.",
    ),
    code(
        "invalid_package_lock",
        "source",
        "npm `package-lock.json` is malformed or missing dependency metadata.",
    ),
    code(
        "invalid_root",
        "diagram",
        "WaveDrom root JSON5 value is not an object.",
    ),
    code(
        "invalid_schema",
        "source",
        "JSON Schema root document is not a valid schema object.",
    ),
    code(
        "invalid_shape",
        "diagram",
        "D2 `shape` property value is outside the supported shape set.",
    ),
    code(
        "invalid_style",
        "diagram",
        "D2 `style.*` property key or value is invalid or unsupported.",
    ),
    code(
        "invalid_type",
        "validation",
        "JSON or WaveDrom field has an unexpected value type.",
    ),
    code(
        "invalid_wave_token",
        "diagram",
        "WaveDrom `wave` waveform string contains an unrecognized cycle character.",
    ),
    code(
        "io",
        "core",
        "Underlying filesystem I/O error (for example reading a font file).",
    ),
    code(
        "json",
        "core",
        "Malformed JSON syntax (`serde_json::Error`).",
    ),
    code(
        "language_mismatch",
        "diagram",
        "Input syntax clearly belongs to a different `DiagramLanguage` than requested.",
    ),
    code(
        "legacy_activity_unsupported",
        "diagram",
        "PlantUML legacy `(*) -->` activity syntax is outside the supported subset.",
    ),
    code(
        "limit_exceeded",
        "validation",
        "Input, structural, layout, output, or raster pixel bound was exceeded.",
    ),
    code(
        "mermaid",
        "diagram",
        "Mermaid parser or renderer error returned from `Error::Mermaid`.",
    ),
    code(
        "mermaid_syntax",
        "validation",
        "Mermaid `source` failed syntax validation inside chart JSON validation.",
    ),
    code(
        "missing_diagram_body",
        "diagram",
        "WaveDrom root object contains neither `signal` nor `reg`.",
    ),
    code(
        "missing_required",
        "validation",
        "Required JSON field is missing or null.",
    ),
    code(
        "nesting_limit",
        "diagram",
        "Input nesting depth (such as WaveDrom JSON5 nesting) exceeded limit.",
    ),
    code(
        "no_definitions",
        "source",
        "Schema input (`graphql_sdl`/`json_schema`/`protobuf`) defines no types.",
    ),
    code(
        "no_outline_items",
        "source",
        "Markdown outline contains no headings or list items to transpile.",
    ),
    code(
        "no_packages",
        "source",
        "Dependency graph input contains no packages.",
    ),
    code(
        "no_schemas",
        "source",
        "OpenAPI document contains no `components.schemas` or `definitions`.",
    ),
    code(
        "no_tables",
        "source",
        "SQL DDL input contains no `CREATE TABLE` statements.",
    ),
    code(
        "out_of_range",
        "validation",
        "Numeric JSON field is outside its valid bounds.",
    ),
    code(
        "params",
        "core",
        "Invalid chart parameter, unknown chart type, or JSON limit error.",
    ),
    code(
        "parse_font",
        "core",
        "Font binary failed `ttf-parser` header/table parsing.",
    ),
    code(
        "pdf_encode",
        "pdf",
        "Vector PDF export (`svg_to_pdf*`) failed while parsing SVG or serializing PDF.",
    ),
    code(
        "plantuml_syntax",
        "validation",
        "PlantUML `source` failed syntax validation inside chart JSON validation.",
    ),
    code(
        "svg_parse",
        "raster",
        "SVG markup failed `usvg` parsing prior to rasterization.",
    ),
    code(
        "svgbob_syntax",
        "validation",
        "svgbob `source` failed syntax validation inside chart JSON validation.",
    ),
    code(
        "syntax_error",
        "diagram",
        "Diagram or source input failed syntactic parsing.",
    ),
    code(
        "unbalanced_brace",
        "diagram",
        "C4 Structurizr or macro input has unmatched `{` or `}` delimiters.",
    ),
    code(
        "undefined_node",
        "diagram",
        "WaveDrom `edge` references an undeclared node glyph.",
    ),
    code(
        "unknown_edge",
        "diagram",
        "D2 edge declaration references an invalid or malformed endpoint.",
    ),
    code(
        "unknown_element",
        "diagram",
        "C4 relationship or view references an undeclared element identifier.",
    ),
    code(
        "unknown_field",
        "validation",
        "JSON or WaveDrom object contains an unrecognized field key.",
    ),
    code(
        "unknown_map",
        "validation",
        "`geo_json` string names a map not registered with `register_geo_json`.",
    ),
    code(
        "unknown_theme",
        "validation",
        "`theme` names a theme not built in or registered with `add_theme`.",
    ),
    code(
        "unrenderable_grid",
        "diagram",
        "svgbob input produced no renderable geometric elements.",
    ),
    code(
        "unsafe_import",
        "diagram",
        "D2 external `@import` or `@file` directive was rejected for sandbox safety.",
    ),
    code(
        "unsafe_include",
        "diagram",
        "Local filesystem or URL `!include` / `extends` directive was rejected.",
    ),
    code(
        "unsupported_preprocessor",
        "diagram",
        "General PlantUML preprocessor directive (`!define`, `!if`, etc.) is unsupported.",
    ),
    code(
        "unsupported_skin",
        "diagram",
        "WaveDrom `config.skin` value is not in the supported skin set.",
    ),
    code(
        "unsupported_syntax",
        "diagram",
        "Valid diagram construct lies outside the declared supported subset.",
    ),
    code(
        "wavedrom_syntax",
        "validation",
        "WaveDrom `source` failed syntax validation inside chart JSON validation.",
    ),
    code(
        "yaml_unsupported",
        "source",
        "YAML OpenAPI input was rejected because `open_api` accepts JSON only.",
    ),
];

/// All registered `feature` tags in alphabetical order.
static FEATURE_TAGS: &[FeatureTagInfo] = &[
    tag(
        "c4.unsafe_include",
        "c4",
        "External C4 `!include` or Structurizr `workspace extends` reference rejected.",
    ),
    tag(
        "c4.unsupported_syntax",
        "c4",
        "C4 Structurizr or macro directive outside the supported static subset.",
    ),
    tag(
        "c4.unsupported_view",
        "c4",
        "Structurizr view statement outside the supported view types.",
    ),
    tag(
        "chart.feature_disabled",
        "chart",
        "Chart or diagram language requires an optional Cargo feature not enabled in this build.",
    ),
    tag(
        "chart.unknown_type",
        "chart",
        "`MultiChart` child specifies an unrecognized chart type.",
    ),
    tag(
        "d2.layers",
        "d2",
        "D2 multi-board `layers` block rejected (outside supported subset).",
    ),
    tag(
        "d2.scenarios",
        "d2",
        "D2 multi-board `scenarios` block rejected (outside supported subset).",
    ),
    tag(
        "d2.steps",
        "d2",
        "D2 multi-board `steps` block rejected (outside supported subset).",
    ),
    tag(
        "d2.unsafe_import",
        "d2",
        "D2 `@import` or `@file` external file reference rejected.",
    ),
    tag(
        "d2.unsupported_constraint",
        "d2",
        "D2 `sql_table` or `class` constraint outside supported subset.",
    ),
    tag(
        "d2.unsupported_shape",
        "d2",
        "D2 `shape` value outside the supported shape list.",
    ),
    tag(
        "d2.unsupported_style",
        "d2",
        "D2 `style.*` property or value outside supported subset.",
    ),
    tag(
        "d2.unsupported_syntax",
        "d2",
        "D2 spread (`...`), glob selector (`*`/`&`), or other unsupported construct.",
    ),
    tag(
        "d2.vars",
        "d2",
        "D2 `vars` block or `${...}` variable substitution rejected.",
    ),
    tag(
        "dbml.records",
        "dbml",
        "DBML `Records` data block rejected (schema definitions only).",
    ),
    tag(
        "dbml.table_partial",
        "dbml",
        "DBML `TablePartial` or `~partial` reuse rejected.",
    ),
    tag(
        "dbml.unsupported_syntax",
        "dbml",
        "Other DBML construct or setting outside the supported subset.",
    ),
    tag(
        "dot.unsupported_syntax",
        "dot",
        "Graphviz DOT construct outside the supported pure-Rust subset.",
    ),
    tag(
        "graphql_sdl.unsupported_syntax",
        "graphql_sdl",
        "GraphQL SDL statement outside supported schema definitions.",
    ),
    tag(
        "limit.max_canvas_side",
        "limit",
        "Canvas `width` or `height` exceeds `RenderLimits::max_canvas_side`.",
    ),
    tag(
        "limit.max_data_points",
        "limit",
        "Total JSON array elements exceed `RenderLimits::max_data_points`.",
    ),
    tag(
        "limit.max_edges",
        "limit",
        "Diagram or chart edge/link count exceeds `RenderLimits::max_edges`.",
    ),
    tag(
        "limit.max_json_bytes",
        "limit",
        "Input JSON byte length exceeds `RenderLimits::max_json_bytes`.",
    ),
    tag(
        "limit.max_layout_work",
        "limit",
        "Constructive layout or density computation exceeds `RenderLimits::max_layout_work`.",
    ),
    tag(
        "limit.max_nesting_depth",
        "limit",
        "Input or container nesting depth exceeds `RenderLimits::max_nesting_depth`.",
    ),
    tag(
        "limit.max_nodes",
        "limit",
        "Diagram or chart node/item count exceeds `RenderLimits::max_nodes`.",
    ),
    tag(
        "limit.max_page_size",
        "limit",
        "PDF page width or height exceeds `PdfOptions::max_page_size`.",
    ),
    tag(
        "limit.max_pixels",
        "limit",
        "Raster pixel output exceeds `RasterOptions::max_pixels`.",
    ),
    tag(
        "limit.max_source_bytes",
        "limit",
        "Diagram source byte length exceeds `RenderLimits::max_*_source`.",
    ),
    tag(
        "limit.max_svg_bytes",
        "limit",
        "Rendered SVG byte size exceeds `RenderLimits::max_svg_bytes`.",
    ),
    tag(
        "mermaid.c4_disabled",
        "mermaid",
        "Mermaid `C4*` header used when the `c4` feature is disabled.",
    ),
    retired_tag(
        "mermaid.journey",
        "mermaid",
        "Historical tag for Mermaid `journey` rejections; supported since v2.8.0.",
        "2.8.0",
    ),
    retired_tag(
        "mermaid.requirement_diagram",
        "mermaid",
        "Historical tag for Mermaid `requirementDiagram` rejections; supported since v2.8.0.",
        "2.8.0",
    ),
    tag(
        "mermaid.unsupported_syntax",
        "mermaid",
        "Other Mermaid diagram type or syntax outside the supported subset.",
    ),
    tag(
        "mermaid.zenuml",
        "mermaid",
        "Mermaid `zenuml` diagram type rejected (non-goal).",
    ),
    tag(
        "open_api.yaml_input",
        "open_api",
        "YAML OpenAPI specification rejected (`open_api` requires JSON).",
    ),
    tag(
        "plantuml.archimate",
        "plantuml",
        "PlantUML `archimate` or `@startarchimate` diagram rejected.",
    ),
    tag(
        "plantuml.ditaa_dot",
        "plantuml",
        "PlantUML `ditaa` or `@startditaa` diagram rejected (use `svgbob`).",
    ),
    tag(
        "plantuml.ebnf_regex",
        "plantuml",
        "PlantUML `regex`/`ebnf` or `@startregex`/`@startebnf` diagram rejected.",
    ),
    tag(
        "plantuml.ignored_skinparam",
        "plantuml",
        "Non-allowlisted PlantUML `skinparam` key ignored with warning.",
    ),
    tag(
        "plantuml.json_yaml",
        "plantuml",
        "PlantUML `@startjson` or `@startyaml` diagram rejected (use `sources`).",
    ),
    tag(
        "plantuml.legacy_activity",
        "plantuml",
        "Legacy PlantUML `(*) -->` activity diagram syntax rejected.",
    ),
    tag(
        "plantuml.nwdiag",
        "plantuml",
        "PlantUML `nwdiag` or `@startnwdiag` diagram rejected.",
    ),
    tag(
        "plantuml.preprocessor_define",
        "plantuml",
        "PlantUML `!define`, `!procedure`, `!if`, or `!theme` preprocessor rejected.",
    ),
    tag(
        "plantuml.salt",
        "plantuml",
        "PlantUML `salt` or `@startsalt` UI wireframe rejected.",
    ),
    tag(
        "plantuml.timing",
        "plantuml",
        "PlantUML timing keywords (`robust`/`concise`/`clock`/`binary`/`analog`) rejected.",
    ),
    tag(
        "plantuml.unsafe_include",
        "plantuml",
        "PlantUML local file or URL `!include` directive rejected.",
    ),
    tag(
        "plantuml.unsupported_syntax",
        "plantuml",
        "Other PlantUML block header, `<style>`, or statement outside subset.",
    ),
    tag(
        "protobuf.unsupported_syntax",
        "protobuf",
        "Protobuf `.proto` construct outside supported subset.",
    ),
    tag(
        "sql_ddl.unsupported_syntax",
        "sql_ddl",
        "Non-DDL or unsupported SQL statement rejected by `sql_ddl` transpiler.",
    ),
    tag(
        "svgbob.grid_too_large",
        "svgbob",
        "svgbob ASCII art grid rows, columns, cells, or bytes exceeded bounds.",
    ),
    tag(
        "wavedrom.assign",
        "wavedrom",
        "WaveDrom `assign` combinational schematic rejected.",
    ),
    tag(
        "wavedrom.unsupported_skin",
        "wavedrom",
        "WaveDrom `config.skin` value outside supported skin names.",
    ),
    tag(
        "wavedrom.unsupported_syntax",
        "wavedrom",
        "WaveDrom JsonML array markup or unsupported syntax rejected.",
    ),
];

/// Returns all registered machine-readable error codes in alphabetical order.
pub fn error_codes() -> &'static [CodeInfo] {
    ERROR_CODES
}

/// Returns all registered `feature` construct/limit tags in alphabetical order.
pub fn feature_tags() -> &'static [FeatureTagInfo] {
    FEATURE_TAGS
}

/// Maps a `(language, code, message)` diagnostic emitted by diagram front-ends
/// into a stable static `feature` tag when one applies.
#[allow(dead_code)]
pub(crate) fn classify_diagram_feature(
    language: &str,
    code: &str,
    message: &str,
) -> Option<&'static str> {
    if code == "feature_disabled" {
        if language == "mermaid" && message.contains("C4") {
            return Some("mermaid.c4_disabled");
        }
        return Some("chart.feature_disabled");
    }
    if code == "limit_exceeded" {
        return classify_limit_feature(message);
    }
    if code == "nesting_limit" {
        return Some("limit.max_nesting_depth");
    }
    if code == "grid_too_large" {
        return Some("svgbob.grid_too_large");
    }
    if code == "yaml_unsupported" {
        return Some("open_api.yaml_input");
    }
    if code == "ignored_skinparam" {
        return Some("plantuml.ignored_skinparam");
    }
    if code == "legacy_activity_unsupported" {
        return Some("plantuml.legacy_activity");
    }
    if code == "unsupported_skin" {
        return Some("wavedrom.unsupported_skin");
    }
    if code == "unsafe_include" {
        return match language {
            "plantuml" => Some("plantuml.unsafe_include"),
            "c4" => Some("c4.unsafe_include"),
            _ => None,
        };
    }
    if code == "unsafe_import" {
        return (language == "d2").then_some("d2.unsafe_import");
    }
    if code == "unsupported_preprocessor" {
        return match language {
            "plantuml" => Some("plantuml.preprocessor_define"),
            "c4" => Some("c4.unsupported_syntax"),
            _ => None,
        };
    }

    match language {
        "mermaid" => classify_mermaid_feature(code, message),
        "plantuml" if code == "unsupported_syntax" => Some(classify_plantuml_unsupported(message)),
        "d2" => classify_d2_feature(code, message),
        "c4" if code == "unsupported_syntax" => Some(classify_c4_unsupported(message)),
        "dbml" if code == "unsupported_syntax" => Some(classify_dbml_unsupported(message)),
        "wavedrom" if code == "unsupported_syntax" => Some(classify_wavedrom_unsupported(message)),
        "dot" if code == "unsupported_syntax" => Some("dot.unsupported_syntax"),
        "sql_ddl" if code == "unsupported_syntax" => Some("sql_ddl.unsupported_syntax"),
        "graphql_sdl" if code == "unsupported_syntax" => Some("graphql_sdl.unsupported_syntax"),
        "protobuf" if code == "unsupported_syntax" => Some("protobuf.unsupported_syntax"),
        _ => None,
    }
}

#[allow(dead_code)]
fn classify_limit_feature(message: &str) -> Option<&'static str> {
    if message.contains("max_json_bytes") {
        Some("limit.max_json_bytes")
    } else if message.contains("max_canvas_side") {
        Some("limit.max_canvas_side")
    } else if message.contains("max_data_points") {
        Some("limit.max_data_points")
    } else if message.contains("max_diagram_source")
        || message.contains("_source")
        || message.contains("maximum allowed size")
    {
        Some("limit.max_source_bytes")
    } else if message.contains("max_layout_work") {
        Some("limit.max_layout_work")
    } else if message.contains("max_svg_bytes") {
        Some("limit.max_svg_bytes")
    } else if message.contains("max_pixels") {
        Some("limit.max_pixels")
    } else if message.contains("max_nesting_depth")
        || message.contains("subgraph depth")
        || message.contains("nesting")
    {
        Some("limit.max_nesting_depth")
    } else if message.contains("max_edges") || message.contains("edge count") {
        Some("limit.max_edges")
    } else if message.contains("max_nodes")
        || message.contains("node count")
        || message.contains("lane count")
        || message.contains("cycle span")
        || message.contains("bitfield")
        || message.contains("config.bits")
        || message.contains("packages")
        || message.contains("module nodes")
    {
        Some("limit.max_nodes")
    } else {
        None
    }
}

#[allow(dead_code)]
fn classify_mermaid_feature(code: &str, message: &str) -> Option<&'static str> {
    let lower = message.to_ascii_lowercase();
    if lower.contains("c4 support is disabled") || lower.contains("enable the `c4` cargo feature") {
        return Some("mermaid.c4_disabled");
    }
    if lower.contains("unsupported mermaid diagram type `journey`") {
        return Some("mermaid.journey");
    }
    if lower.contains("unsupported mermaid diagram type `requirementdiagram`") {
        return Some("mermaid.requirement_diagram");
    }
    if lower.contains("unsupported mermaid diagram type `zenuml`") {
        return Some("mermaid.zenuml");
    }
    if code == "unsupported_syntax" || lower.starts_with("unsupported ") {
        return Some("mermaid.unsupported_syntax");
    }
    None
}

#[allow(dead_code)]
fn classify_plantuml_unsupported(message: &str) -> &'static str {
    if message.contains("timing diagram") {
        "plantuml.timing"
    } else if message.contains("`salt`") || message.contains("`@startsalt`") {
        "plantuml.salt"
    } else if message.contains("`nwdiag`") || message.contains("`@startnwdiag`") {
        "plantuml.nwdiag"
    } else if message.contains("`archimate`") || message.contains("`@startarchimate`") {
        "plantuml.archimate"
    } else if message.contains("`ditaa`") || message.contains("`@startditaa`") {
        "plantuml.ditaa_dot"
    } else if message.contains("regex") || message.contains("ebnf") {
        "plantuml.ebnf_regex"
    } else if message.contains("@startjson") || message.contains("@startyaml") {
        "plantuml.json_yaml"
    } else {
        "plantuml.unsupported_syntax"
    }
}

#[allow(dead_code)]
fn classify_d2_feature(code: &str, message: &str) -> Option<&'static str> {
    match code {
        "invalid_shape" => Some("d2.unsupported_shape"),
        "invalid_style" => Some("d2.unsupported_style"),
        "invalid_constraint" => Some("d2.unsupported_constraint"),
        "unsupported_syntax" => {
            if message.contains("`vars`") || message.contains("${...}") {
                Some("d2.vars")
            } else if message.contains("`layers`") {
                Some("d2.layers")
            } else if message.contains("`scenarios`") {
                Some("d2.scenarios")
            } else if message.contains("`steps`") {
                Some("d2.steps")
            } else {
                Some("d2.unsupported_syntax")
            }
        }
        _ => None,
    }
}

#[allow(dead_code)]
fn classify_c4_unsupported(message: &str) -> &'static str {
    if message.contains("view") {
        "c4.unsupported_view"
    } else {
        "c4.unsupported_syntax"
    }
}

#[allow(dead_code)]
fn classify_dbml_unsupported(message: &str) -> &'static str {
    if message.contains("TablePartial") || message.contains("~partial") {
        "dbml.table_partial"
    } else if message.contains("Records") {
        "dbml.records"
    } else {
        "dbml.unsupported_syntax"
    }
}

#[allow(dead_code)]
fn classify_wavedrom_unsupported(message: &str) -> &'static str {
    if message.contains("`assign`") {
        "wavedrom.assign"
    } else {
        "wavedrom.unsupported_syntax"
    }
}
