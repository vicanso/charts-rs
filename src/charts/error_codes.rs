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

const fn str_eq(a: &str, b: &str) -> bool {
    let a = a.as_bytes();
    let b = b.as_bytes();
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

macro_rules! define_error_codes {
    (
        $( $variant:ident => ($code:literal, $cat:literal, $desc:literal) ),+ $(,)?
    ) => {
        /// Compile-time registry of every error code exported by `charts-rs`.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #[allow(dead_code)]
        pub(crate) enum ErrorCode {
            $( $variant ),+
        }

        impl ErrorCode {
            pub(crate) const fn as_str(self) -> &'static str {
                match self {
                    $( Self::$variant => $code ),+
                }
            }

            pub(crate) const fn try_from_str(s: &str) -> Option<Self> {
                $(
                    if str_eq(s, $code) {
                        return Some(Self::$variant);
                    }
                )+
                None
            }

            #[allow(dead_code)]
            pub(crate) const fn from_str_checked(s: &str) -> Self {
                match Self::try_from_str(s) {
                    Some(code) => code,
                    None => panic!("unknown ErrorCode literal"),
                }
            }
        }

        /// All registered error codes in alphabetical order.
        static ERROR_CODES: &[CodeInfo] = &[
            $( code($code, $cat, $desc) ),+
        ];
    };
}

macro_rules! build_feature_tag_items {
    (
        @step
        enums: [ $( $variant:ident => $e_tag:literal, )* ]
        infos: [ $( $info:expr, )* ]
    ) => {
        /// Active compile-time `feature` tags only; retired tags cannot be constructed.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #[allow(dead_code)]
        pub(crate) enum FeatureTag {
            $( $variant ),*
        }

        #[allow(dead_code)]
        impl FeatureTag {
            pub(crate) const ALL: &'static [Self] = &[ $( Self::$variant ),* ];

            pub(crate) const fn as_str(self) -> &'static str {
                match self {
                    $( Self::$variant => $e_tag ),*
                }
            }
        }

        /// All registered `feature` tags in alphabetical order.
        static FEATURE_TAGS: &[FeatureTagInfo] = &[
            $( $info ),*
        ];
    };
    (
        @step
        enums: [ $($enums:tt)* ]
        infos: [ $($infos:tt)* ]
        active $variant:ident ($tag:literal, $domain:literal, $desc:literal $(,)?) , $($rest:tt)*
    ) => {
        build_feature_tag_items!(
            @step
            enums: [ $($enums)* $variant => $tag, ]
            infos: [ $($infos)* tag($tag, $domain, $desc), ]
            $($rest)*
        );
    };
    (
        @step
        enums: [ $($enums:tt)* ]
        infos: [ $($infos:tt)* ]
        retired ($tag:literal, $domain:literal, $desc:literal, $since:literal $(,)?) , $($rest:tt)*
    ) => {
        build_feature_tag_items!(
            @step
            enums: [ $($enums)* ]
            infos: [ $($infos)* retired_tag($tag, $domain, $desc, $since), ]
            $($rest)*
        );
    };
}

macro_rules! define_feature_tags {
    ( $($body:tt)* ) => {
        build_feature_tag_items!(
            @step
            enums: []
            infos: []
            $($body)*
        );
    };
}

define_error_codes! {
    AmbiguousDiagram => (
        "ambiguous_diagram",
        "diagram",
        "WaveDrom input contains both `signal` and `reg` root keys or ambiguous mode."
    ),
    C4Syntax => (
        "c4_syntax",
        "validation",
        "C4 diagram `source` failed syntax validation inside chart JSON validation."
    ),
    D2Syntax => (
        "d2_syntax",
        "validation",
        "D2 diagram `source` failed syntax validation inside chart JSON validation."
    ),
    DarkThemeIncompatible => (
        "dark_theme_incompatible",
        "core",
        "Light and dark passes produced incompatible geometry or SVG DOM trees for `dark_theme`."
    ),
    DbmlSyntax => (
        "dbml_syntax",
        "validation",
        "DBML diagram `source` failed syntax validation inside chart JSON validation."
    ),
    Dot => (
        "dot",
        "diagram",
        "Graphviz DOT parser or renderer error returned from `Error::Dot`."
    ),
    DotSyntax => (
        "dot_syntax",
        "validation",
        "Graphviz DOT `source` failed syntax validation inside chart JSON validation."
    ),
    DuplicateId => (
        "duplicate_id",
        "diagram",
        "Duplicate element or boundary identifier in a C4 diagram."
    ),
    EmptyDiagram => (
        "empty_diagram",
        "diagram",
        "Diagram parsed cleanly into zero renderable elements or lanes."
    ),
    EmptyInput => (
        "empty_input",
        "diagram",
        "Input string is empty or contains only whitespace/comments."
    ),
    FeatureDisabled => (
        "feature_disabled",
        "diagram",
        "Requested diagram language or integration requires an uncompiled Cargo feature."
    ),
    FontNotFound => (
        "font_not_found",
        "core",
        "Requested font family is missing from the font registry."
    ),
    GridTooLarge => (
        "grid_too_large",
        "diagram",
        "svgbob ASCII grid dimensions or byte size exceed bounds."
    ),
    IgnoredSkinparam => (
        "ignored_skinparam",
        "diagram",
        "Non-allowlisted PlantUML `skinparam` directive was ignored with a warning."
    ),
    ImageEncode => (
        "image_encode",
        "raster",
        "Raster image encoder (`png`/`jpeg`/`webp`/`avif`) failed."
    ),
    ImageRaw => (
        "image_raw",
        "raster",
        "RGBA pixel buffer length does not match target image dimensions."
    ),
    ImageSize => (
        "image_size",
        "raster",
        "Raster target width or height is zero or invalid."
    ),
    InvalidBitfield => (
        "invalid_bitfield",
        "diagram",
        "WaveDrom register `reg` field definition or bit width is invalid."
    ),
    InvalidCargoMetadata => (
        "invalid_cargo_metadata",
        "source",
        "`cargo metadata` JSON is missing required workspace or package fields."
    ),
    InvalidCharacter => (
        "invalid_character",
        "diagram",
        "svgbob input contains disallowed control characters."
    ),
    InvalidColor => (
        "invalid_color",
        "validation",
        "Color value is not a valid hex string, CSS `rgb()`/`rgba()`, or named color."
    ),
    InvalidConfig => (
        "invalid_config",
        "diagram",
        "WaveDrom `config` object contains invalid properties or values."
    ),
    InvalidConstraint => (
        "invalid_constraint",
        "diagram",
        "D2 `sql_table` or `class` member constraint is not supported."
    ),
    InvalidData => (
        "invalid_data",
        "diagram",
        "WaveDrom `data` array or wave data mapping is malformed."
    ),
    InvalidDimensions => (
        "invalid_dimensions",
        "diagram",
        "svgbob computed SVG canvas dimensions are zero or non-finite."
    ),
    InvalidDirection => (
        "invalid_direction",
        "diagram",
        "D2 `direction` value is not one of `up`, `down`, `left`, `right`."
    ),
    InvalidEdge => (
        "invalid_edge",
        "diagram",
        "WaveDrom `edge` specification has an invalid operator or node label."
    ),
    InvalidEnum => (
        "invalid_enum",
        "validation",
        "JSON string value is outside the allowed enumeration for that field."
    ),
    InvalidGroup => (
        "invalid_group",
        "diagram",
        "WaveDrom signal group nesting or array structure is invalid."
    ),
    InvalidJson => (
        "invalid_json",
        "source",
        "JSON-based source-format input failed `serde_json` parsing."
    ),
    InvalidOpenapi => (
        "invalid_openapi",
        "source",
        "OpenAPI JSON document is missing expected version or schema objects."
    ),
    InvalidOption => (
        "invalid_option",
        "diagram",
        "Diagram render option (such as `width` or `height`) is non-finite or negative."
    ),
    InvalidPackageLock => (
        "invalid_package_lock",
        "source",
        "npm `package-lock.json` is malformed or missing dependency metadata."
    ),
    InvalidRoot => (
        "invalid_root",
        "diagram",
        "WaveDrom root JSON5 value is not an object."
    ),
    InvalidSchema => (
        "invalid_schema",
        "source",
        "JSON Schema root document is not a valid schema object."
    ),
    InvalidShape => (
        "invalid_shape",
        "diagram",
        "D2 `shape` property value is outside the supported shape set."
    ),
    InvalidStyle => (
        "invalid_style",
        "diagram",
        "D2 `style.*` property key or value is invalid or unsupported."
    ),
    InvalidType => (
        "invalid_type",
        "validation",
        "JSON or WaveDrom field has an unexpected value type."
    ),
    InvalidWaveToken => (
        "invalid_wave_token",
        "diagram",
        "WaveDrom `wave` waveform string contains an unrecognized cycle character."
    ),
    Io => (
        "io",
        "core",
        "Underlying filesystem I/O error (for example reading a font file)."
    ),
    Json => (
        "json",
        "core",
        "Malformed JSON syntax (`serde_json::Error`)."
    ),
    LanguageMismatch => (
        "language_mismatch",
        "diagram",
        "Input syntax clearly belongs to a different `DiagramLanguage` than requested."
    ),
    LegacyActivityUnsupported => (
        "legacy_activity_unsupported",
        "diagram",
        "PlantUML legacy `(*) -->` activity syntax is outside the supported subset."
    ),
    LimitExceeded => (
        "limit_exceeded",
        "validation",
        "Input, structural, layout, output, or raster pixel bound was exceeded."
    ),
    Mermaid => (
        "mermaid",
        "diagram",
        "Mermaid parser or renderer error returned from `Error::Mermaid`."
    ),
    MermaidSyntax => (
        "mermaid_syntax",
        "validation",
        "Mermaid `source` failed syntax validation inside chart JSON validation."
    ),
    MissingDiagramBody => (
        "missing_diagram_body",
        "diagram",
        "WaveDrom root object contains neither `signal` nor `reg`."
    ),
    MissingRequired => (
        "missing_required",
        "validation",
        "Required JSON field is missing or null."
    ),
    NestingLimit => (
        "nesting_limit",
        "diagram",
        "Input nesting depth (such as WaveDrom JSON5 nesting) exceeded limit."
    ),
    NoDefinitions => (
        "no_definitions",
        "source",
        "Schema input (`graphql_sdl`/`json_schema`/`protobuf`) defines no types."
    ),
    NoOutlineItems => (
        "no_outline_items",
        "source",
        "Markdown outline contains no headings or list items to transpile."
    ),
    NoPackages => (
        "no_packages",
        "source",
        "Dependency graph input contains no packages."
    ),
    NoSchemas => (
        "no_schemas",
        "source",
        "OpenAPI document contains no `components.schemas` or `definitions`."
    ),
    NoTables => (
        "no_tables",
        "source",
        "SQL DDL input contains no `CREATE TABLE` statements."
    ),
    OutOfRange => (
        "out_of_range",
        "validation",
        "Numeric JSON field is outside its valid bounds."
    ),
    Params => (
        "params",
        "core",
        "Invalid chart parameter, unknown chart type, or JSON limit error."
    ),
    ParseFont => (
        "parse_font",
        "core",
        "Font binary failed `ttf-parser` header/table parsing."
    ),
    PdfEncode => (
        "pdf_encode",
        "pdf",
        "Vector PDF export (`svg_to_pdf*`) failed while parsing SVG or serializing PDF."
    ),
    PlantumlSyntax => (
        "plantuml_syntax",
        "validation",
        "PlantUML `source` failed syntax validation inside chart JSON validation."
    ),
    SvgParse => (
        "svg_parse",
        "raster",
        "SVG markup failed `usvg` parsing prior to rasterization."
    ),
    SvgbobSyntax => (
        "svgbob_syntax",
        "validation",
        "svgbob `source` failed syntax validation inside chart JSON validation."
    ),
    SyntaxError => (
        "syntax_error",
        "diagram",
        "Diagram or source input failed syntactic parsing."
    ),
    UnbalancedBrace => (
        "unbalanced_brace",
        "diagram",
        "C4 Structurizr or macro input has unmatched `{` or `}` delimiters."
    ),
    UndefinedNode => (
        "undefined_node",
        "diagram",
        "WaveDrom `edge` references an undeclared node glyph."
    ),
    UnknownEdge => (
        "unknown_edge",
        "diagram",
        "D2 edge declaration references an invalid or malformed endpoint."
    ),
    UnknownElement => (
        "unknown_element",
        "diagram",
        "C4 relationship or view references an undeclared element identifier."
    ),
    UnknownField => (
        "unknown_field",
        "validation",
        "JSON or WaveDrom object contains an unrecognized field key."
    ),
    UnknownMap => (
        "unknown_map",
        "validation",
        "`geo_json` string names a map not registered with `register_geo_json`."
    ),
    UnknownTheme => (
        "unknown_theme",
        "validation",
        "`theme` names a theme not built in or registered with `add_theme`."
    ),
    UnrenderableGrid => (
        "unrenderable_grid",
        "diagram",
        "svgbob input produced no renderable geometric elements."
    ),
    UnsafeImport => (
        "unsafe_import",
        "diagram",
        "D2 external `@import` or `@file` directive was rejected for sandbox safety."
    ),
    UnsafeInclude => (
        "unsafe_include",
        "diagram",
        "Local filesystem or URL `!include` / `extends` directive was rejected."
    ),
    UnsupportedPreprocessor => (
        "unsupported_preprocessor",
        "diagram",
        "General PlantUML preprocessor directive (`!define`, `!if`, etc.) is unsupported."
    ),
    UnsupportedSkin => (
        "unsupported_skin",
        "diagram",
        "WaveDrom `config.skin` value is not in the supported skin set."
    ),
    UnsupportedSyntax => (
        "unsupported_syntax",
        "diagram",
        "Valid diagram construct lies outside the declared supported subset."
    ),
    WavedromSyntax => (
        "wavedrom_syntax",
        "validation",
        "WaveDrom `source` failed syntax validation inside chart JSON validation."
    ),
    YamlUnsupported => (
        "yaml_unsupported",
        "source",
        "YAML OpenAPI input was rejected because `open_api` accepts JSON only."
    ),
}

define_feature_tags! {
    active C4UnsafeInclude (
        "c4.unsafe_include",
        "c4",
        "External C4 `!include` or Structurizr `workspace extends` reference rejected."
    ),
    active C4UnsupportedSyntax (
        "c4.unsupported_syntax",
        "c4",
        "C4 Structurizr or macro directive outside the supported static subset."
    ),
    active C4UnsupportedView (
        "c4.unsupported_view",
        "c4",
        "Structurizr view statement outside the supported view types."
    ),
    active ChartFeatureDisabled (
        "chart.feature_disabled",
        "chart",
        "Chart or diagram language requires an optional Cargo feature not enabled in this build."
    ),
    active ChartUnknownType (
        "chart.unknown_type",
        "chart",
        "`MultiChart` child specifies an unrecognized chart type."
    ),
    active D2Layers (
        "d2.layers",
        "d2",
        "D2 multi-board `layers` block rejected (outside supported subset)."
    ),
    active D2Scenarios (
        "d2.scenarios",
        "d2",
        "D2 multi-board `scenarios` block rejected (outside supported subset)."
    ),
    active D2Steps (
        "d2.steps",
        "d2",
        "D2 multi-board `steps` block rejected (outside supported subset)."
    ),
    active D2UnsafeImport (
        "d2.unsafe_import",
        "d2",
        "D2 `@import` or `@file` external file reference rejected."
    ),
    active D2UnsupportedConstraint (
        "d2.unsupported_constraint",
        "d2",
        "D2 `sql_table` or `class` constraint outside supported subset."
    ),
    active D2UnsupportedShape (
        "d2.unsupported_shape",
        "d2",
        "D2 `shape` value outside the supported shape list."
    ),
    active D2UnsupportedStyle (
        "d2.unsupported_style",
        "d2",
        "D2 `style.*` property or value outside supported subset."
    ),
    active D2UnsupportedSyntax (
        "d2.unsupported_syntax",
        "d2",
        "D2 spread (`...`), glob selector (`*`/`&`), or other unsupported construct."
    ),
    active D2Vars (
        "d2.vars",
        "d2",
        "D2 `vars` block or `${...}` variable substitution rejected."
    ),
    active DbmlRecords (
        "dbml.records",
        "dbml",
        "DBML `Records` data block rejected (schema definitions only)."
    ),
    active DbmlTablePartial (
        "dbml.table_partial",
        "dbml",
        "DBML `TablePartial` or `~partial` reuse rejected."
    ),
    active DbmlUnsupportedSyntax (
        "dbml.unsupported_syntax",
        "dbml",
        "Other DBML construct or setting outside the supported subset."
    ),
    active DotUnsupportedSyntax (
        "dot.unsupported_syntax",
        "dot",
        "Graphviz DOT construct outside the supported pure-Rust subset."
    ),
    active GraphqlSdlUnsupportedSyntax (
        "graphql_sdl.unsupported_syntax",
        "graphql_sdl",
        "GraphQL SDL statement outside supported schema definitions."
    ),
    active LimitMaxCanvasSide (
        "limit.max_canvas_side",
        "limit",
        "Canvas `width` or `height` exceeds `RenderLimits::max_canvas_side`."
    ),
    active LimitMaxDataPoints (
        "limit.max_data_points",
        "limit",
        "Total JSON array elements exceed `RenderLimits::max_data_points`."
    ),
    active LimitMaxEdges (
        "limit.max_edges",
        "limit",
        "Diagram or chart edge/link count exceeds `RenderLimits::max_edges`."
    ),
    active LimitMaxJsonBytes (
        "limit.max_json_bytes",
        "limit",
        "Input JSON byte length exceeds `RenderLimits::max_json_bytes`."
    ),
    active LimitMaxLayoutWork (
        "limit.max_layout_work",
        "limit",
        "Constructive layout or density computation exceeds `RenderLimits::max_layout_work`."
    ),
    active LimitMaxNestingDepth (
        "limit.max_nesting_depth",
        "limit",
        "Input or container nesting depth exceeds `RenderLimits::max_nesting_depth`."
    ),
    active LimitMaxNodes (
        "limit.max_nodes",
        "limit",
        "Diagram or chart node/item count exceeds `RenderLimits::max_nodes`."
    ),
    active LimitMaxPageSize (
        "limit.max_page_size",
        "limit",
        "PDF page width or height exceeds `PdfOptions::max_page_size`."
    ),
    active LimitMaxPixels (
        "limit.max_pixels",
        "limit",
        "Raster pixel output exceeds `RasterOptions::max_pixels`."
    ),
    active LimitMaxSourceBytes (
        "limit.max_source_bytes",
        "limit",
        "Diagram source byte length exceeds `RenderLimits::max_*_source`."
    ),
    active LimitMaxSvgBytes (
        "limit.max_svg_bytes",
        "limit",
        "Rendered SVG byte size exceeds `RenderLimits::max_svg_bytes`."
    ),
    active MermaidC4Disabled (
        "mermaid.c4_disabled",
        "mermaid",
        "Mermaid `C4*` header used when the `c4` feature is disabled."
    ),
    retired (
        "mermaid.journey",
        "mermaid",
        "Historical tag for Mermaid `journey` rejections; supported since v2.8.0.",
        "2.8.0"
    ),
    retired (
        "mermaid.requirement_diagram",
        "mermaid",
        "Historical tag for Mermaid `requirementDiagram` rejections; supported since v2.8.0.",
        "2.8.0"
    ),
    active MermaidUnsupportedSyntax (
        "mermaid.unsupported_syntax",
        "mermaid",
        "Other Mermaid diagram type or syntax outside the supported subset."
    ),
    active MermaidZenuml (
        "mermaid.zenuml",
        "mermaid",
        "Mermaid `zenuml` diagram type rejected (non-goal)."
    ),
    active OpenApiYamlInput (
        "open_api.yaml_input",
        "open_api",
        "YAML OpenAPI specification rejected (`open_api` requires JSON)."
    ),
    active PlantUmlArchimate (
        "plantuml.archimate",
        "plantuml",
        "PlantUML `archimate` or `@startarchimate` diagram rejected."
    ),
    active PlantUmlDitaaDot (
        "plantuml.ditaa_dot",
        "plantuml",
        "PlantUML `ditaa` or `@startditaa` diagram rejected (use `svgbob`)."
    ),
    active PlantUmlEbnfRegex (
        "plantuml.ebnf_regex",
        "plantuml",
        "PlantUML `regex`/`ebnf` or `@startregex`/`@startebnf` diagram rejected."
    ),
    active PlantUmlIgnoredSkinparam (
        "plantuml.ignored_skinparam",
        "plantuml",
        "Non-allowlisted PlantUML `skinparam` key ignored with warning."
    ),
    active PlantUmlJsonYaml (
        "plantuml.json_yaml",
        "plantuml",
        "PlantUML `@startjson` or `@startyaml` diagram rejected (use `sources`)."
    ),
    active PlantUmlLegacyActivity (
        "plantuml.legacy_activity",
        "plantuml",
        "Legacy PlantUML `(*) -->` activity diagram syntax rejected."
    ),
    active PlantUmlNwdiag (
        "plantuml.nwdiag",
        "plantuml",
        "PlantUML `nwdiag` or `@startnwdiag` diagram rejected."
    ),
    active PlantUmlPreprocessorDefine (
        "plantuml.preprocessor_define",
        "plantuml",
        "PlantUML `!define`, `!procedure`, `!if`, or `!theme` preprocessor rejected."
    ),
    active PlantUmlSalt (
        "plantuml.salt",
        "plantuml",
        "PlantUML `salt` or `@startsalt` UI wireframe rejected."
    ),
    active PlantUmlTiming (
        "plantuml.timing",
        "plantuml",
        "PlantUML timing keywords (`robust`/`concise`/`clock`/`binary`/`analog`) rejected."
    ),
    active PlantUmlUnsafeInclude (
        "plantuml.unsafe_include",
        "plantuml",
        "PlantUML local file or URL `!include` directive rejected."
    ),
    active PlantUmlUnsupportedSyntax (
        "plantuml.unsupported_syntax",
        "plantuml",
        "Other PlantUML block header, `<style>`, or statement outside subset."
    ),
    active ProtobufUnsupportedSyntax (
        "protobuf.unsupported_syntax",
        "protobuf",
        "Protobuf `.proto` construct outside supported subset."
    ),
    active SqlDdlUnsupportedSyntax (
        "sql_ddl.unsupported_syntax",
        "sql_ddl",
        "Non-DDL or unsupported SQL statement rejected by `sql_ddl` transpiler."
    ),
    active SvgbobGridTooLarge (
        "svgbob.grid_too_large",
        "svgbob",
        "svgbob ASCII art grid rows, columns, cells, or bytes exceeded bounds."
    ),
    active WaveDromAssign (
        "wavedrom.assign",
        "wavedrom",
        "WaveDrom `assign` combinational schematic rejected."
    ),
    active WaveDromUnsupportedSkin (
        "wavedrom.unsupported_skin",
        "wavedrom",
        "WaveDrom `config.skin` value outside supported skin names."
    ),
    active WaveDromUnsupportedSyntax (
        "wavedrom.unsupported_syntax",
        "wavedrom",
        "WaveDrom JsonML array markup or unsupported syntax rejected."
    ),
}

/// Returns all registered machine-readable error codes in alphabetical order.
pub fn error_codes() -> &'static [CodeInfo] {
    ERROR_CODES
}

/// Returns all registered `feature` construct/limit tags in alphabetical order.
pub fn feature_tags() -> &'static [FeatureTagInfo] {
    FEATURE_TAGS
}
