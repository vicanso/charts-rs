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

//! Internal seam unifying all 8 optional diagram language front-ends, their
//! static metadata, source-size structural limits, schema validation hooks,
//! and the shared `*Chart` host lifecycle.

#[cfg(any(
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "wavedrom",
    feature = "svgbob",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
use std::sync::Arc;

#[cfg(any(
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "wavedrom",
    feature = "svgbob",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
use super::base::{ChartBase, DiagramState};
use super::canvas::Canvas;
use super::diagram_lang::{
    DiagramIssue, DiagramLanguage, DiagramRenderOptions, DiagramSeverity, check_empty_or_mismatch,
    issue_from_diagram_error,
};
#[cfg(any(
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "wavedrom",
    feature = "svgbob",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
use super::error::Error;
use super::error::Result;
#[cfg(any(
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "wavedrom",
    feature = "svgbob",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
use super::params::get_string_from_value;
use super::schema::{
    C4_FIELDS, D2_FIELDS, DBML_FIELDS, DOT_FIELDS, Field, MAX_VALIDATION_ISSUES, MERMAID_FIELDS,
    PLANTUML_FIELDS, RenderLimits, SVGBOB_FIELDS, ValidationIssue, WAVEDROM_FIELDS,
};
#[cfg(any(
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "wavedrom",
    feature = "svgbob",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
use super::theme::{get_default_theme_name, get_theme};

/// Default source-byte structural limit shared by `max_diagram_source` and
/// every per-language `max_<lang>_source` field.
pub(crate) const DEFAULT_DIAGRAM_SOURCE_BYTES: usize = 64 * 1024;

/// Polymorphic rendering payload returned behind the outer `ChartEntry` seam.
pub(crate) enum RenderPayload {
    Scene(Canvas),
    Svg(String),
}

impl RenderPayload {
    pub(crate) fn into_svg(self) -> Result<String> {
        match self {
            Self::Scene(canvas) => canvas.svg(),
            Self::Svg(svg) => Ok(svg),
        }
    }
}

/// Rendered entry output bundled with its logical `(width, height)`.
pub(crate) struct RenderedEntry {
    pub(crate) payload: RenderPayload,
    pub(crate) width: f32,
    pub(crate) height: f32,
}

/// Depth of diagram source validation requested via `validate_chart_json*`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DiagramCheckMode {
    /// Run O(1)/O(header) empty-input and cross-language mismatch checks only
    /// (used by `render_markdown` before single-pass execution).
    PreflightOnly,
    /// Run full front-end validation.
    Full,
}

/// Single-sourced static metadata and optional backend hooks for one
/// [`DiagramLanguage`]. Always compiled regardless of Cargo features.
pub(crate) struct DiagramSpec {
    #[allow(dead_code)]
    pub(crate) language: DiagramLanguage,
    pub(crate) slug: &'static str,
    pub(crate) display_name: &'static str,
    pub(crate) short_label: &'static str,
    pub(crate) validation_code: &'static str,
    pub(crate) limit_field_name: &'static str,
    #[allow(dead_code)]
    pub(crate) default_allow_links: bool,
    pub(crate) is_enabled: bool,
    #[allow(dead_code)]
    pub(crate) pure_viewbox_scale: bool,
    pub(crate) aliases: &'static [&'static str],
    pub(crate) markdown_fences: &'static [&'static str],
    pub(crate) repair_fences: &'static [&'static str],
    pub(crate) file_extensions: &'static [&'static str],
    pub(crate) schema_title: &'static str,
    pub(crate) schema_description: &'static str,
    #[allow(dead_code)]
    pub(crate) fields: &'static [Field],
    pub(crate) minimal_example: &'static str,
    pub(crate) empty_suggestion: &'static str,
    pub(crate) supported_diagrams: fn() -> &'static [&'static str],
    pub(crate) unsupported_diagrams: fn() -> &'static [&'static str],
    pub(crate) per_lang_limit: fn(&RenderLimits) -> usize,
    pub(crate) validate_fn: Option<fn(&str) -> Vec<DiagramIssue>>,
    pub(crate) render_options_fn: Option<fn(&str, &DiagramRenderOptions) -> Result<String>>,
}

/// Canonical discovery order preserved by `list_diagram_languages()`.
pub(crate) const ALL_DIAGRAM_LANGUAGES: [DiagramLanguage; 8] = [
    DiagramLanguage::Mermaid,
    DiagramLanguage::Dot,
    DiagramLanguage::WaveDrom,
    DiagramLanguage::Svgbob,
    DiagramLanguage::C4,
    DiagramLanguage::Dbml,
    DiagramLanguage::PlantUml,
    DiagramLanguage::D2,
];

#[allow(dead_code)]
fn empty_slice() -> &'static [&'static str] {
    &[]
}

#[cfg(feature = "mermaid")]
fn mermaid_supported() -> &'static [&'static str] {
    super::mermaid::mermaid_capabilities().supported_diagrams
}

#[cfg(feature = "mermaid")]
fn mermaid_unsupported() -> &'static [&'static str] {
    super::mermaid::mermaid_capabilities().unsupported_diagrams
}

#[cfg(feature = "dot")]
fn dot_supported() -> &'static [&'static str] {
    &[
        "digraph",
        "graph",
        "strict digraph",
        "strict graph",
        "subgraph cluster_*",
        "record",
        "Mrecord",
        "HTML table labels",
    ]
}

#[cfg(feature = "dot")]
fn dot_unsupported() -> &'static [&'static str] {
    &[
        "external neato/twopi/circo binaries",
        "external image paths and postscript/xdot attributes",
    ]
}

#[cfg(feature = "wavedrom")]
fn wavedrom_supported() -> &'static [&'static str] {
    &["signal", "reg"]
}

#[cfg(feature = "wavedrom")]
fn wavedrom_unsupported() -> &'static [&'static str] {
    &["assign", "JsonML array head/foot text"]
}

#[cfg(feature = "svgbob")]
fn svgbob_supported() -> &'static [&'static str] {
    &[
        "ascii_boxes",
        "unicode_boxes",
        "arrows",
        "bridges",
        "circles",
    ]
}

#[cfg(feature = "svgbob")]
fn svgbob_unsupported() -> &'static [&'static str] {
    &["inline CSS classes", "non-grid freehand curves"]
}

#[cfg(feature = "c4")]
fn c4_supported() -> &'static [&'static str] {
    &[
        "systemContext",
        "container",
        "component",
        "dynamic",
        "deployment",
        "landscape",
        "C4Context",
        "C4Container",
        "C4Component",
        "C4Dynamic",
        "C4Deployment",
    ]
}

#[cfg(feature = "c4")]
fn c4_unsupported() -> &'static [&'static str] {
    &[
        "dynamic parallel animation steps",
        "external !include URLs and filesystem paths (rejected with unsafe_include)",
    ]
}

#[cfg(feature = "dbml")]
fn dbml_supported() -> &'static [&'static str] {
    &[
        "Table",
        "Ref",
        "Enum",
        "TableGroup",
        "Project",
        "Note",
        "indexes",
    ]
}

#[cfg(feature = "dbml")]
fn dbml_unsupported() -> &'static [&'static str] {
    &["TablePartial", "Records"]
}

#[cfg(feature = "plantuml")]
fn plantuml_supported() -> &'static [&'static str] {
    &[
        "sequence (@startuml)",
        "class / object (@startuml)",
        "activity modern (@startuml)",
        "state (@startuml)",
        "component / deployment / usecase (@startuml)",
        "@startmindmap",
        "@startwbs",
        "@startgantt",
    ]
}

#[cfg(feature = "plantuml")]
fn plantuml_unsupported() -> &'static [&'static str] {
    &[
        "legacy activity ((*) --> ...)",
        "timing (robust / concise / clock)",
        "salt / @startsalt",
        "archimate / nwdiag / ditaa / regex / ebnf",
        "@startjson / @startyaml",
        "general preprocessor (!define / !procedure / !if / !foreach)",
        "local file and URL !include directives",
    ]
}

#[cfg(feature = "d2")]
fn d2_supported() -> &'static [&'static str] {
    &[
        "architecture",
        "flowchart",
        "containers",
        "sql_table",
        "class",
    ]
}

#[cfg(feature = "d2")]
fn d2_unsupported() -> &'static [&'static str] {
    &[
        "@import / ...@file external file imports",
        "vars / ${...} variable substitutions",
        "scenarios / layers / steps multi-board animations",
        "external icon image fetching",
    ]
}

#[cfg(any(
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "wavedrom",
    feature = "svgbob",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
pub(crate) fn map_backend_error(language: DiagramLanguage, err: Error) -> Error {
    match err {
        Error::Diagram { .. } | Error::DarkThemeIncompatible { .. } => err,
        Error::LimitExceeded { message, .. } => Error::Diagram {
            language: language.as_str(),
            line: None,
            code: "limit_exceeded",
            message,
            suggestion: None,
        },
        #[cfg(feature = "mermaid")]
        Error::Mermaid { line, message } => {
            let (code, suggestion) = if message.contains("enable the `c4` Cargo feature") {
                (
                    "feature_disabled",
                    Some(
                        "enable the `c4` Cargo feature or pass `DiagramLanguage::C4` with `--features c4`"
                            .to_string(),
                    ),
                )
            } else if message.starts_with("unsupported ") {
                ("unsupported_syntax", mermaid_suggestion(&message))
            } else {
                ("syntax_error", mermaid_suggestion(&message))
            };
            Error::Diagram {
                language: language.as_str(),
                line,
                code,
                message,
                suggestion,
            }
        }
        #[cfg(feature = "dot")]
        Error::Dot { line, message } => {
            let suggestion = dot_suggestion(&message);
            Error::Diagram {
                language: language.as_str(),
                line,
                code: "syntax_error",
                message,
                suggestion,
            }
        }
        other => Error::Diagram {
            language: language.as_str(),
            line: None,
            code: other.code(),
            message: other.to_string(),
            suggestion: None,
        },
    }
}

#[cfg(feature = "mermaid")]
fn mermaid_suggestion(message: &str) -> Option<String> {
    if let Some(idx) = message.find("(did you mean `") {
        let rest = &message[idx + "(did you mean `".len()..];
        if let Some(end) = rest.find('`') {
            let cand = &rest[..end];
            return Some(format!("replace header keyword with `{cand}`"));
        }
    }
    if message.contains("unsupported Mermaid diagram type") {
        return Some(
            "check `mermaid_capabilities()` or `list_diagram_languages()` for supported Mermaid diagram types"
                .to_string(),
        );
    }
    None
}

#[cfg(feature = "dot")]
fn dot_suggestion(message: &str) -> Option<String> {
    if message.contains("expected `graph` or `digraph`") {
        return Some("begin DOT input with `digraph G { ... }` or `graph G { ... }`".to_string());
    }
    None
}

#[cfg(any(
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "wavedrom",
    feature = "svgbob",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
fn wrap_validate(
    language: DiagramLanguage,
    source: &str,
    validate_fn: fn(&str) -> Result<()>,
) -> Vec<DiagramIssue> {
    match validate_fn(source) {
        Ok(()) => Vec::new(),
        Err(err) => vec![issue_from_diagram_error(map_backend_error(language, err))],
    }
}

#[cfg(feature = "mermaid")]
fn validate_mermaid(source: &str) -> Vec<DiagramIssue> {
    wrap_validate(
        DiagramLanguage::Mermaid,
        source,
        super::mermaid::mermaid_validate,
    )
}
#[cfg(feature = "mermaid")]
fn render_mermaid_opts(source: &str, options: &DiagramRenderOptions) -> Result<String> {
    super::mermaid::MermaidChart::render_with_options(source, options)
        .map_err(|err| map_backend_error(DiagramLanguage::Mermaid, err))
}

#[cfg(feature = "dot")]
fn validate_dot(source: &str) -> Vec<DiagramIssue> {
    wrap_validate(DiagramLanguage::Dot, source, super::dot::dot_validate)
}
#[cfg(feature = "dot")]
fn render_dot_opts(source: &str, options: &DiagramRenderOptions) -> Result<String> {
    super::dot::DotChart::render_with_options(source, options)
        .map_err(|err| map_backend_error(DiagramLanguage::Dot, err))
}

#[cfg(feature = "wavedrom")]
fn validate_wavedrom(source: &str) -> Vec<DiagramIssue> {
    wrap_validate(
        DiagramLanguage::WaveDrom,
        source,
        super::wavedrom::wavedrom_validate,
    )
}
#[cfg(feature = "wavedrom")]
fn render_wavedrom_opts(source: &str, options: &DiagramRenderOptions) -> Result<String> {
    super::wavedrom::WaveDromChart::render_with_options(source, options)
        .map_err(|err| map_backend_error(DiagramLanguage::WaveDrom, err))
}

#[cfg(feature = "svgbob")]
fn validate_svgbob(source: &str) -> Vec<DiagramIssue> {
    wrap_validate(
        DiagramLanguage::Svgbob,
        source,
        super::svgbob::svgbob_validate,
    )
}
#[cfg(feature = "svgbob")]
fn render_svgbob_opts(source: &str, options: &DiagramRenderOptions) -> Result<String> {
    super::svgbob::SvgbobChart::render_with_options(source, options)
        .map_err(|err| map_backend_error(DiagramLanguage::Svgbob, err))
}

#[cfg(feature = "c4")]
fn validate_c4(source: &str) -> Vec<DiagramIssue> {
    wrap_validate(DiagramLanguage::C4, source, super::c4::c4_validate)
}
#[cfg(feature = "c4")]
fn render_c4_opts(source: &str, options: &DiagramRenderOptions) -> Result<String> {
    super::c4::C4Chart::render_with_options(source, options)
        .map_err(|err| map_backend_error(DiagramLanguage::C4, err))
}

#[cfg(feature = "dbml")]
fn validate_dbml(source: &str) -> Vec<DiagramIssue> {
    wrap_validate(DiagramLanguage::Dbml, source, super::dbml::dbml_validate)
}
#[cfg(feature = "dbml")]
fn render_dbml_opts(source: &str, options: &DiagramRenderOptions) -> Result<String> {
    super::dbml::DbmlChart::render_with_options(source, options)
        .map_err(|err| map_backend_error(DiagramLanguage::Dbml, err))
}

#[cfg(feature = "plantuml")]
fn validate_plantuml(source: &str) -> Vec<DiagramIssue> {
    super::plantuml::plantuml_validate_with_warnings(source).issues
}
#[cfg(feature = "plantuml")]
fn render_plantuml_opts(source: &str, options: &DiagramRenderOptions) -> Result<String> {
    super::plantuml::PlantUmlChart::render_with_options(source, options)
        .map_err(|err| map_backend_error(DiagramLanguage::PlantUml, err))
}

#[cfg(feature = "d2")]
fn validate_d2(source: &str) -> Vec<DiagramIssue> {
    wrap_validate(DiagramLanguage::D2, source, super::d2::d2_validate)
}
#[cfg(feature = "d2")]
fn render_d2_opts(source: &str, options: &DiagramRenderOptions) -> Result<String> {
    super::d2::D2Chart::render_with_options(source, options)
        .map_err(|err| map_backend_error(DiagramLanguage::D2, err))
}

static MERMAID_SPEC: DiagramSpec = DiagramSpec {
    language: DiagramLanguage::Mermaid,
    slug: "mermaid",
    display_name: "Mermaid",
    short_label: "Mermaid",
    validation_code: "mermaid_syntax",
    limit_field_name: "max_mermaid_source",
    default_allow_links: true,
    is_enabled: cfg!(feature = "mermaid"),
    pure_viewbox_scale: false,
    aliases: &[],
    markdown_fences: &["mermaid"],
    repair_fences: &["mermaid", "mmd"],
    file_extensions: &[".mmd", ".mermaid"],
    schema_title: "Mermaid diagram options",
    schema_description: "Pure-Rust Mermaid diagram renderer supporting 21 diagram types from a Mermaid `source` string.",
    fields: MERMAID_FIELDS,
    minimal_example: "flowchart LR\n  A[Start] --> B[End]",
    empty_suggestion: "start with a Mermaid header such as `flowchart LR` or `sequenceDiagram`",
    #[cfg(feature = "mermaid")]
    supported_diagrams: mermaid_supported,
    #[cfg(not(feature = "mermaid"))]
    supported_diagrams: empty_slice,
    #[cfg(feature = "mermaid")]
    unsupported_diagrams: mermaid_unsupported,
    #[cfg(not(feature = "mermaid"))]
    unsupported_diagrams: empty_slice,
    per_lang_limit: |lim| lim.max_mermaid_source,
    #[cfg(feature = "mermaid")]
    validate_fn: Some(validate_mermaid),
    #[cfg(not(feature = "mermaid"))]
    validate_fn: None,
    #[cfg(feature = "mermaid")]
    render_options_fn: Some(render_mermaid_opts),
    #[cfg(not(feature = "mermaid"))]
    render_options_fn: None,
};

static DOT_SPEC: DiagramSpec = DiagramSpec {
    language: DiagramLanguage::Dot,
    slug: "dot",
    display_name: "Graphviz DOT",
    short_label: "DOT",
    validation_code: "dot_syntax",
    limit_field_name: "max_dot_source",
    default_allow_links: false,
    is_enabled: cfg!(feature = "dot"),
    pure_viewbox_scale: true,
    aliases: &["graphviz"],
    markdown_fences: &["dot", "graphviz"],
    repair_fences: &["dot", "graphviz", "gv"],
    file_extensions: &[".dot", ".gv"],
    schema_title: "Graphviz DOT diagram options",
    schema_description: "Pure-Rust Graphviz DOT diagram renderer supporting `digraph` (layered Sugiyama) and `graph` (force/circular) from a DOT `source` string.",
    fields: DOT_FIELDS,
    minimal_example: "digraph G {\n  A -> B;\n}",
    empty_suggestion: "start with `digraph G { A -> B; }` or `graph G { A -- B; }`",
    #[cfg(feature = "dot")]
    supported_diagrams: dot_supported,
    #[cfg(not(feature = "dot"))]
    supported_diagrams: empty_slice,
    #[cfg(feature = "dot")]
    unsupported_diagrams: dot_unsupported,
    #[cfg(not(feature = "dot"))]
    unsupported_diagrams: empty_slice,
    per_lang_limit: |lim| lim.max_dot_source,
    #[cfg(feature = "dot")]
    validate_fn: Some(validate_dot),
    #[cfg(not(feature = "dot"))]
    validate_fn: None,
    #[cfg(feature = "dot")]
    render_options_fn: Some(render_dot_opts),
    #[cfg(not(feature = "dot"))]
    render_options_fn: None,
};

static WAVEDROM_SPEC: DiagramSpec = DiagramSpec {
    language: DiagramLanguage::WaveDrom,
    slug: "wavedrom",
    display_name: "WaveDrom",
    short_label: "WaveDrom",
    validation_code: "wavedrom_syntax",
    limit_field_name: "max_wavedrom_source",
    default_allow_links: false,
    is_enabled: cfg!(feature = "wavedrom"),
    pure_viewbox_scale: true,
    aliases: &["wave_drom"],
    markdown_fences: &["wavedrom"],
    repair_fences: &["wavedrom", "wave_drom", "json", "json5"],
    file_extensions: &[".json", ".wavedrom"],
    schema_title: "WaveDrom diagram options",
    schema_description: "Pure-Rust WaveDrom timing waveform (`signal`) and register bitfield (`reg`) renderer from a WaveDrom JSON/JSON5 `source` string.",
    fields: WAVEDROM_FIELDS,
    minimal_example: "{\n  \"signal\": [\n    { \"name\": \"clk\", \"wave\": \"p....\" },\n    { \"name\": \"data\", \"wave\": \"x.=.x\", \"data\": [\"OK\"] }\n  ]\n}",
    empty_suggestion: "provide WaveDrom JSON such as `{\"signal\": [{\"name\": \"clk\", \"wave\": \"p..\"}]}`",
    #[cfg(feature = "wavedrom")]
    supported_diagrams: wavedrom_supported,
    #[cfg(not(feature = "wavedrom"))]
    supported_diagrams: empty_slice,
    #[cfg(feature = "wavedrom")]
    unsupported_diagrams: wavedrom_unsupported,
    #[cfg(not(feature = "wavedrom"))]
    unsupported_diagrams: empty_slice,
    per_lang_limit: |lim| lim.max_wavedrom_source,
    #[cfg(feature = "wavedrom")]
    validate_fn: Some(validate_wavedrom),
    #[cfg(not(feature = "wavedrom"))]
    validate_fn: None,
    #[cfg(feature = "wavedrom")]
    render_options_fn: Some(render_wavedrom_opts),
    #[cfg(not(feature = "wavedrom"))]
    render_options_fn: None,
};

static SVGBOB_SPEC: DiagramSpec = DiagramSpec {
    language: DiagramLanguage::Svgbob,
    slug: "svgbob",
    display_name: "svgbob",
    short_label: "svgbob",
    validation_code: "svgbob_syntax",
    limit_field_name: "max_svgbob_source",
    default_allow_links: false,
    is_enabled: cfg!(feature = "svgbob"),
    pure_viewbox_scale: true,
    aliases: &["bob"],
    markdown_fences: &["svgbob", "bob"],
    repair_fences: &["svgbob", "bob", "ascii", "text", "txt", "plaintext"],
    file_extensions: &[".bob", ".svgbob"],
    schema_title: "svgbob ASCII diagram options",
    schema_description: "Pure-Rust svgbob ASCII and Unicode box-drawing diagram renderer from an ASCII art `source` string.",
    fields: SVGBOB_FIELDS,
    minimal_example: "+-------+     +-------+\n| Input | --> |  Out  |\n+-------+     +-------+",
    empty_suggestion: "provide ASCII box/arrow art lines",
    #[cfg(feature = "svgbob")]
    supported_diagrams: svgbob_supported,
    #[cfg(not(feature = "svgbob"))]
    supported_diagrams: empty_slice,
    #[cfg(feature = "svgbob")]
    unsupported_diagrams: svgbob_unsupported,
    #[cfg(not(feature = "svgbob"))]
    unsupported_diagrams: empty_slice,
    per_lang_limit: |lim| lim.max_svgbob_source,
    #[cfg(feature = "svgbob")]
    validate_fn: Some(validate_svgbob),
    #[cfg(not(feature = "svgbob"))]
    validate_fn: None,
    #[cfg(feature = "svgbob")]
    render_options_fn: Some(render_svgbob_opts),
    #[cfg(not(feature = "svgbob"))]
    render_options_fn: None,
};

static C4_SPEC: DiagramSpec = DiagramSpec {
    language: DiagramLanguage::C4,
    slug: "c4",
    display_name: "C4 / Structurizr",
    short_label: "C4",
    validation_code: "c4_syntax",
    limit_field_name: "max_c4_source",
    default_allow_links: false,
    is_enabled: cfg!(feature = "c4"),
    pure_viewbox_scale: true,
    aliases: &["structurizr"],
    markdown_fences: &["c4", "structurizr"],
    repair_fences: &["c4", "structurizr", "dsl"],
    file_extensions: &[".dsl", ".c4"],
    schema_title: "C4 architecture diagram options",
    schema_description: "Pure-Rust C4 architecture diagram renderer supporting Structurizr DSL (`workspace`), Mermaid C4 (`C4Context`..`C4Deployment`), and PlantUML C4 from a `source` string.",
    fields: C4_FIELDS,
    minimal_example: "workspace {\n  model {\n    user = person \"User\"\n    sys = softwareSystem \"System\"\n    user -> sys \"Uses\"\n  }\n  views {\n    systemContext sys {\n      include *\n      autoLayout lr\n    }\n  }\n}",
    empty_suggestion: "provide Structurizr DSL (`workspace { ... }`) or C4 elements",
    #[cfg(feature = "c4")]
    supported_diagrams: c4_supported,
    #[cfg(not(feature = "c4"))]
    supported_diagrams: empty_slice,
    #[cfg(feature = "c4")]
    unsupported_diagrams: c4_unsupported,
    #[cfg(not(feature = "c4"))]
    unsupported_diagrams: empty_slice,
    per_lang_limit: |lim| lim.max_c4_source,
    #[cfg(feature = "c4")]
    validate_fn: Some(validate_c4),
    #[cfg(not(feature = "c4"))]
    validate_fn: None,
    #[cfg(feature = "c4")]
    render_options_fn: Some(render_c4_opts),
    #[cfg(not(feature = "c4"))]
    render_options_fn: None,
};

static DBML_SPEC: DiagramSpec = DiagramSpec {
    language: DiagramLanguage::Dbml,
    slug: "dbml",
    display_name: "DBML",
    short_label: "DBML",
    validation_code: "dbml_syntax",
    limit_field_name: "max_dbml_source",
    default_allow_links: false,
    is_enabled: cfg!(feature = "dbml"),
    pure_viewbox_scale: true,
    aliases: &[],
    markdown_fences: &["dbml"],
    repair_fences: &["dbml"],
    file_extensions: &[".dbml"],
    schema_title: "DBML ER diagram options",
    schema_description: "Pure-Rust Database Markup Language (DBML) entity-relationship diagram renderer from a `source` string.",
    fields: DBML_FIELDS,
    minimal_example: "Table users {\n  id int [pk]\n}\n\nTable posts {\n  id int [pk]\n  user_id int [ref: > users.id]\n}",
    empty_suggestion: "define tables with `Table users { id int [pk] }`",
    #[cfg(feature = "dbml")]
    supported_diagrams: dbml_supported,
    #[cfg(not(feature = "dbml"))]
    supported_diagrams: empty_slice,
    #[cfg(feature = "dbml")]
    unsupported_diagrams: dbml_unsupported,
    #[cfg(not(feature = "dbml"))]
    unsupported_diagrams: empty_slice,
    per_lang_limit: |lim| lim.max_dbml_source,
    #[cfg(feature = "dbml")]
    validate_fn: Some(validate_dbml),
    #[cfg(not(feature = "dbml"))]
    validate_fn: None,
    #[cfg(feature = "dbml")]
    render_options_fn: Some(render_dbml_opts),
    #[cfg(not(feature = "dbml"))]
    render_options_fn: None,
};

static PLANTUML_SPEC: DiagramSpec = DiagramSpec {
    language: DiagramLanguage::PlantUml,
    slug: "plantuml",
    display_name: "PlantUML",
    short_label: "PlantUML",
    validation_code: "plantuml_syntax",
    limit_field_name: "max_plantuml_source",
    default_allow_links: false,
    is_enabled: cfg!(feature = "plantuml"),
    pure_viewbox_scale: false,
    aliases: &["puml", "plant_uml"],
    markdown_fences: &["plantuml", "puml"],
    repair_fences: &["plantuml", "puml", "plant_uml", "uml"],
    file_extensions: &[".puml", ".plantuml", ".iuml", ".pu"],
    schema_title: "PlantUML subset diagram options",
    schema_description: "Pure-Rust PlantUML diagram renderer supporting sequence, class, modern activity, state, component, mindmap, WBS, and gantt (plus PlantUML C4 when `c4` is enabled) from a `source` string.",
    fields: PLANTUML_FIELDS,
    minimal_example: "@startuml\nAlice -> Bob : Hello\n@enduml",
    empty_suggestion: "wrap diagram statements in `@startuml` ... `@enduml`",
    #[cfg(feature = "plantuml")]
    supported_diagrams: plantuml_supported,
    #[cfg(not(feature = "plantuml"))]
    supported_diagrams: empty_slice,
    #[cfg(feature = "plantuml")]
    unsupported_diagrams: plantuml_unsupported,
    #[cfg(not(feature = "plantuml"))]
    unsupported_diagrams: empty_slice,
    per_lang_limit: |lim| lim.max_plantuml_source,
    #[cfg(feature = "plantuml")]
    validate_fn: Some(validate_plantuml),
    #[cfg(not(feature = "plantuml"))]
    validate_fn: None,
    #[cfg(feature = "plantuml")]
    render_options_fn: Some(render_plantuml_opts),
    #[cfg(not(feature = "plantuml"))]
    render_options_fn: None,
};

static D2_SPEC: DiagramSpec = DiagramSpec {
    language: DiagramLanguage::D2,
    slug: "d2",
    display_name: "D2",
    short_label: "D2",
    validation_code: "d2_syntax",
    limit_field_name: "max_d2_source",
    default_allow_links: false,
    is_enabled: cfg!(feature = "d2"),
    pure_viewbox_scale: true,
    aliases: &[],
    markdown_fences: &["d2"],
    repair_fences: &["d2"],
    file_extensions: &[".d2"],
    schema_title: "D2 diagram options",
    schema_description: "Pure-Rust D2 declarative diagram renderer supporting nodes, nested containers, edges, `sql_table`, and `class` shapes from a `source` string.",
    fields: D2_FIELDS,
    minimal_example: "a -> b: hello",
    empty_suggestion: "provide D2 declarations such as `a -> b: label`",
    #[cfg(feature = "d2")]
    supported_diagrams: d2_supported,
    #[cfg(not(feature = "d2"))]
    supported_diagrams: empty_slice,
    #[cfg(feature = "d2")]
    unsupported_diagrams: d2_unsupported,
    #[cfg(not(feature = "d2"))]
    unsupported_diagrams: empty_slice,
    per_lang_limit: |lim| lim.max_d2_source,
    #[cfg(feature = "d2")]
    validate_fn: Some(validate_d2),
    #[cfg(not(feature = "d2"))]
    validate_fn: None,
    #[cfg(feature = "d2")]
    render_options_fn: Some(render_d2_opts),
    #[cfg(not(feature = "d2"))]
    render_options_fn: None,
};

impl DiagramLanguage {
    /// Returns the single-sourced static descriptor for this diagram language.
    pub(crate) fn spec(self) -> &'static DiagramSpec {
        match self {
            Self::Mermaid => &MERMAID_SPEC,
            Self::Dot => &DOT_SPEC,
            Self::Dbml => &DBML_SPEC,
            Self::WaveDrom => &WAVEDROM_SPEC,
            Self::PlantUml => &PLANTUML_SPEC,
            Self::C4 => &C4_SPEC,
            Self::Svgbob => &SVGBOB_SPEC,
            Self::D2 => &D2_SPEC,
        }
    }

    /// Parses strictly by canonical chart type slug (never aliases like `"graphviz"` or `"bob"`).
    pub(crate) fn from_chart_type(slug: &str) -> Option<Self> {
        match slug {
            "mermaid" => Some(Self::Mermaid),
            "dot" => Some(Self::Dot),
            "dbml" => Some(Self::Dbml),
            "wavedrom" => Some(Self::WaveDrom),
            "plantuml" => Some(Self::PlantUml),
            "c4" => Some(Self::C4),
            "svgbob" => Some(Self::Svgbob),
            "d2" => Some(Self::D2),
            _ => None,
        }
    }

    /// Resolves an enabled diagram language from a lowercase Markdown fence tag.
    pub(crate) fn from_markdown_fence(tag: &str) -> Option<Self> {
        ALL_DIAGRAM_LANGUAGES.into_iter().find(|lang| {
            let spec = lang.spec();
            spec.is_enabled && spec.markdown_fences.contains(&tag)
        })
    }

    /// Validates a diagram `source` string for JSON schema / MultiChart / Markdown entrypoints.
    pub(crate) fn validate_for_schema(
        self,
        source: &str,
        path: String,
        limits: Option<&RenderLimits>,
        mode: DiagramCheckMode,
        out: &mut Vec<ValidationIssue>,
    ) {
        let spec = self.spec();
        if !spec.is_enabled || out.len() >= MAX_VALIDATION_ISSUES {
            return;
        }
        if let Some(lim) = limits
            && source.len() > lim.effective_diagram_source_limit(self).0
        {
            // Size limit violation is reported once by `check_source_limit` with
            // `feature: Some("limit.max_source_bytes")`.
            return;
        }
        if let Err(err) = check_empty_or_mismatch(self, source) {
            let issue = issue_from_diagram_error(err);
            let code = if issue.code == "limit_exceeded" {
                "limit_exceeded"
            } else {
                spec.validation_code
            };
            out.push(ValidationIssue {
                code,
                path,
                message: issue.message,
                expected: None,
                suggestion: issue.suggestion,
                line: issue.line,
                feature: issue.feature,
            });
            return;
        }
        if mode != DiagramCheckMode::Full {
            return;
        }
        let Some(validate_fn) = spec.validate_fn else {
            return;
        };
        for issue in validate_fn(source) {
            if out.len() >= MAX_VALIDATION_ISSUES {
                break;
            }
            if issue.severity != DiagramSeverity::Error {
                continue;
            }
            let code = if issue.code == "limit_exceeded" {
                "limit_exceeded"
            } else {
                spec.validation_code
            };
            out.push(ValidationIssue {
                code,
                path: path.clone(),
                message: issue.message,
                expected: None,
                suggestion: issue.suggestion,
                line: issue.line,
                feature: issue.feature,
            });
        }
    }
}

impl RenderLimits {
    /// Returns the effective source-byte structural limit `(bytes, field_name)` for
    /// `lang`: `max_diagram_source` acts as the baseline and any explicit
    /// per-language `max_<lang>_source != 64 KiB` overrides it.
    pub(crate) fn effective_diagram_source_limit(
        &self,
        lang: DiagramLanguage,
    ) -> (usize, &'static str) {
        let spec = lang.spec();
        let per_lang = (spec.per_lang_limit)(self);
        if per_lang != DEFAULT_DIAGRAM_SOURCE_BYTES {
            (per_lang, spec.limit_field_name)
        } else {
            (self.max_diagram_source, "max_diagram_source")
        }
    }
}

#[cfg(any(
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "wavedrom",
    feature = "svgbob",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
impl DiagramState {
    pub(crate) fn decode_diagram_value(
        lang: DiagramLanguage,
        value: &serde_json::Value,
        prevalidated: bool,
    ) -> Result<(ChartBase, Self, String, bool)> {
        let spec = lang.spec();
        if !prevalidated {
            super::schema::validate(value, &[spec.fields])?;
        }
        let source = get_string_from_value(value, "source").unwrap_or_default();
        let mut base = ChartBase::default();
        let mut state = Self::from_json_theme(&mut base, value)?;
        let mut allow_links = spec.default_allow_links;
        state.apply_common_json(&mut base, &mut allow_links, value);
        state.resolve_dark_theme(&mut base, value)?;
        Ok((base, state, source, allow_links))
    }

    pub(crate) fn from_render_options(
        options: &DiagramRenderOptions,
        base: &mut ChartBase,
        allow_links: &mut bool,
    ) -> Self {
        let mut state = match (options.custom_theme.as_ref(), options.theme.as_deref()) {
            (Some(custom), _) => Self::with_resolved_theme(base, Arc::clone(custom)),
            (None, Some(theme)) => Self::with_theme(base, theme),
            (None, None) => Self::with_theme(base, &get_default_theme_name()),
        };
        if let Some(w) = options.width {
            base.width = w;
        }
        if let Some(h) = options.height {
            base.height = h;
        }
        if let Some(bg) = options.background_color {
            state.set_explicit_background_color(base, bg);
        }
        if let Some(ref ff) = options.font_family {
            state.set_explicit_font_family(base, ff.clone());
        }
        if let Some(ref sketch) = options.sketch {
            state.set_explicit_sketch(base, Some(sketch.clone()));
        }
        if options.tooltip_show {
            base.tooltip.show = true;
        }
        if let Some(ref anim) = options.animation {
            base.animation = Some(anim.clone());
            base.explicit_animation = true;
        }
        base.compact = options.compact;
        base.text_as_paths = options.text_as_paths;
        base.dark_theme = match (
            options.custom_dark_theme.as_ref(),
            options.dark_theme.as_deref(),
        ) {
            (Some(custom), _) => Some(Arc::clone(custom)),
            (None, Some(name)) if !name.is_empty() => Some(get_theme(name)),
            _ => None,
        };
        *allow_links = options.allow_links;
        state
    }
}

#[cfg(any(
    feature = "dot",
    feature = "dbml",
    feature = "wavedrom",
    feature = "svgbob",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
macro_rules! impl_diagram_chart {
    ($chart_ty:ident, $lang:expr, $feature_name:literal, $to_svg_fn:ident, $to_svg_with_theme_fn:ident) => {
        impl std::ops::Deref for $chart_ty {
            type Target = $crate::charts::base::ChartBase;
            fn deref(&self) -> &$crate::charts::base::ChartBase {
                &self.base
            }
        }

        impl std::ops::DerefMut for $chart_ty {
            fn deref_mut(&mut self) -> &mut $crate::charts::base::ChartBase {
                &mut self.base
            }
        }

        impl $chart_ty {
            /// Creates a diagram chart with the default theme and automatic sizing.
            pub fn new(source: impl Into<String>) -> Self {
                Self::new_with_theme(source, &$crate::charts::theme::get_default_theme_name())
            }

            /// Creates a diagram chart with a specific theme and automatic sizing.
            pub fn new_with_theme(source: impl Into<String>, theme: &str) -> Self {
                let mut base = $crate::charts::base::ChartBase::default();
                let state = $crate::charts::base::DiagramState::with_theme(&mut base, theme);
                Self {
                    base,
                    source: source.into(),
                    allow_links: $lang.spec().default_allow_links,
                    state,
                }
            }

            #[allow(dead_code)]
            pub(crate) fn new_with_resolved_theme(
                source: impl Into<String>,
                theme: std::sync::Arc<$crate::charts::theme::Theme>,
            ) -> Self {
                let mut base = $crate::charts::base::ChartBase::default();
                let state =
                    $crate::charts::base::DiagramState::with_resolved_theme(&mut base, theme);
                Self {
                    base,
                    source: source.into(),
                    allow_links: $lang.spec().default_allow_links,
                    state,
                }
            }

            pub(crate) fn from_value_checked(
                value: &serde_json::Value,
                prevalidated: bool,
            ) -> $crate::charts::error::Result<Self> {
                let (base, state, source, allow_links) =
                    $crate::charts::base::DiagramState::decode_diagram_value(
                        $lang,
                        value,
                        prevalidated,
                    )?;
                Ok(Self {
                    base,
                    source,
                    allow_links,
                    state,
                })
            }

            #[allow(dead_code)]
            pub(crate) fn from_value(
                value: &serde_json::Value,
            ) -> $crate::charts::error::Result<Self> {
                Self::from_value_checked(value, false)
            }

            /// Creates a diagram chart from a JSON options document.
            pub fn from_json(data: &str) -> $crate::charts::error::Result<Self> {
                let value: serde_json::Value = serde_json::from_str(data)?;
                Self::from_value_checked(&value, false)
            }

            pub(crate) fn render_with_options(
                source: &str,
                options: &$crate::charts::diagram_lang::DiagramRenderOptions,
            ) -> $crate::charts::error::Result<String> {
                let mut base = $crate::charts::base::ChartBase::default();
                let mut allow_links = $lang.spec().default_allow_links;
                let state = $crate::charts::base::DiagramState::from_render_options(
                    options,
                    &mut base,
                    &mut allow_links,
                );
                let chart = Self {
                    base,
                    source: source.to_string(),
                    allow_links,
                    state,
                };
                chart.svg()
            }

            /// Renders the diagram to an SVG string.
            pub fn svg(&self) -> $crate::charts::error::Result<String> {
                let (svg, _, _) = self.render()?;
                Ok(svg)
            }

            #[allow(dead_code)]
            pub(crate) fn active_theme(&self) -> std::sync::Arc<$crate::charts::theme::Theme> {
                self.state.active_theme()
            }

            #[allow(dead_code)]
            fn initial_theme(&self) -> std::sync::Arc<$crate::charts::theme::Theme> {
                self.state.active_theme()
            }

            #[allow(dead_code)]
            pub(crate) fn base_theme(
                &self,
                theme_name: &str,
            ) -> std::sync::Arc<$crate::charts::theme::Theme> {
                self.state.base_theme(theme_name)
            }

            pub(crate) fn to_dark_pass(
                &self,
                dark: &std::sync::Arc<$crate::charts::theme::Theme>,
            ) -> Self {
                let mut dc = self.clone();
                dc.state.apply_dark_pass(&mut dc.base, dark);
                dc
            }

            pub(crate) fn render(&self) -> $crate::charts::error::Result<(String, f32, f32)> {
                $crate::charts::adaptive::render_diagram_svg(
                    self,
                    |c| &c.base,
                    |c| &mut c.base,
                    Self::active_theme,
                    Self::to_dark_pass,
                    Self::render_single,
                )
            }

            #[allow(dead_code)]
            pub(crate) fn has_custom_background(&self) -> bool {
                self.state.has_custom_background(&self.base)
            }

            #[allow(dead_code)]
            pub(crate) fn has_custom_font_family(&self) -> bool {
                self.state.has_custom_font_family(&self.base)
            }

            #[allow(dead_code)]
            pub(crate) fn has_custom_sketch(&self) -> bool {
                self.state.has_custom_sketch(&self.base)
            }

            #[allow(dead_code)]
            pub(crate) fn set_explicit_background_color(
                &mut self,
                color: $crate::charts::color::Color,
            ) {
                self.state
                    .set_explicit_background_color(&mut self.base, color);
            }

            #[allow(dead_code)]
            pub(crate) fn set_explicit_font_family(&mut self, font_family: String) {
                self.state
                    .set_explicit_font_family(&mut self.base, font_family);
            }

            #[allow(dead_code)]
            pub(crate) fn set_explicit_sketch(
                &mut self,
                sketch: Option<$crate::charts::common::SketchConfig>,
            ) {
                self.state.set_explicit_sketch(&mut self.base, sketch);
            }

            pub(crate) fn resolved_font_family(
                &self,
                theme: &$crate::charts::theme::Theme,
            ) -> String {
                $crate::charts::base::DiagramState::resolved_font_family(&self.base, theme)
            }
        }

        /// Renders a diagram source string directly to SVG using the default theme.
        #[cfg_attr(docsrs, doc(cfg(feature = $feature_name)))]
        pub fn $to_svg_fn(source: &str) -> $crate::charts::error::Result<String> {
            $chart_ty::new(source).svg()
        }

        /// Renders a diagram source string directly to SVG using the specified theme.
        #[cfg_attr(docsrs, doc(cfg(feature = $feature_name)))]
        pub fn $to_svg_with_theme_fn(
            source: &str,
            theme: &str,
        ) -> $crate::charts::error::Result<String> {
            $crate::charts::base::check_theme_name(theme)?;
            $chart_ty::new_with_theme(source, theme).svg()
        }
    };
}

#[cfg(any(
    feature = "dot",
    feature = "dbml",
    feature = "wavedrom",
    feature = "svgbob",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
pub(crate) use impl_diagram_chart;
