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

//! Unified diagram language registry, validation, capability discovery, and
//! pure-SVG rendering entrypoints.
//!
//! Unlike per-language entrypoints (`mermaid_to_svg`, `dot_to_svg`), this API is
//! always compiled regardless of which diagram language Cargo features are
//! enabled. Disabled languages fail cleanly with an actionable
//! `"feature_disabled"` [`Error::Diagram`] rather than missing symbols, and clear
//! cross-language syntax mismatches fail with `"language_mismatch"` instead of
//! silently switching parsers.

use std::fmt;
use std::sync::Arc;

use super::base::check_theme_name;
use super::color::Color;
use super::common::{AnimationConfig, SketchConfig};
use super::error::{Error, Result};
use super::schema::{AppliedFix, RenderLimits};
use super::theme::Theme;

/// Supported or planned text-based diagram languages.
///
/// Use [`DiagramLanguage::parse`] to parse canonical slugs or common aliases
/// case-insensitively, and [`list_diagram_languages`] to inspect which backends
/// are compiled into this build.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum DiagramLanguage {
    /// Mermaid diagram syntax (`flowchart`, `sequenceDiagram`, `classDiagram`,
    /// `erDiagram`, `stateDiagram-v2`, `mindmap`, etc.).
    Mermaid,
    /// Graphviz DOT (`digraph` / `graph`). Alias: `"graphviz"`.
    Dot,
    /// Database Markup Language (DBML).
    Dbml,
    /// WaveDrom timing waveforms and bitfield registers. Alias: `"wavedrom"`.
    #[serde(rename = "wavedrom", alias = "wave_drom")]
    WaveDrom,
    /// PlantUML subset. Alias: `"puml"`.
    #[serde(rename = "plantuml", alias = "plant_uml")]
    PlantUml,
    /// C4 architecture diagrams (Structurizr / PlantUML C4 / Mermaid C4).
    /// Alias: `"structurizr"`.
    C4,
    /// svgbob ASCII art diagrams. Alias: `"bob"`.
    Svgbob,
    /// D2 declarative diagram syntax.
    D2,
}

impl DiagramLanguage {
    /// Returns the canonical lowercase slug for this diagram language.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Mermaid => "mermaid",
            Self::Dot => "dot",
            Self::Dbml => "dbml",
            Self::WaveDrom => "wavedrom",
            Self::PlantUml => "plantuml",
            Self::C4 => "c4",
            Self::Svgbob => "svgbob",
            Self::D2 => "d2",
        }
    }

    /// Parses a diagram language slug or alias case-insensitively.
    ///
    /// Recognized aliases: `"graphviz"` → [`DiagramLanguage::Dot`],
    /// `"puml"` → [`DiagramLanguage::PlantUml`],
    /// `"structurizr"` → [`DiagramLanguage::C4`],
    /// `"bob"` → [`DiagramLanguage::Svgbob`],
    /// `"wavedrom"` / `"wave_drom"` → [`DiagramLanguage::WaveDrom`].
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "mermaid" => Some(Self::Mermaid),
            "dot" | "graphviz" => Some(Self::Dot),
            "dbml" => Some(Self::Dbml),
            "wavedrom" | "wave_drom" => Some(Self::WaveDrom),
            "plantuml" | "plant_uml" | "puml" => Some(Self::PlantUml),
            "c4" | "structurizr" => Some(Self::C4),
            "svgbob" | "bob" => Some(Self::Svgbob),
            "d2" => Some(Self::D2),
            _ => None,
        }
    }

    fn display_name(self) -> &'static str {
        match self {
            Self::Mermaid => "Mermaid",
            Self::Dot => "Graphviz DOT",
            Self::Dbml => "DBML",
            Self::WaveDrom => "WaveDrom",
            Self::PlantUml => "PlantUML",
            Self::C4 => "C4 / Structurizr",
            Self::Svgbob => "svgbob",
            Self::D2 => "D2",
        }
    }

    fn feature_name(self) -> &'static str {
        self.as_str()
    }

    fn is_enabled(self) -> bool {
        match self {
            Self::Mermaid => cfg!(feature = "mermaid"),
            Self::Dot => cfg!(feature = "dot"),
            Self::Dbml => cfg!(feature = "dbml"),
            Self::WaveDrom => cfg!(feature = "wavedrom"),
            Self::PlantUml => cfg!(feature = "plantuml"),
            Self::C4 => cfg!(feature = "c4"),
            Self::Svgbob => cfg!(feature = "svgbob"),
            Self::D2 => cfg!(feature = "d2"),
        }
    }
}

impl fmt::Display for DiagramLanguage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Severity level of an issue emitted by [`validate_diagram`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum DiagramSeverity {
    /// Fatal error preventing the diagram from rendering.
    Error,
    /// Non-fatal diagnostic notice (for example, an ignored unsupported option).
    Warning,
}

/// Structured validation finding reported by [`validate_diagram`].
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[non_exhaustive]
pub struct DiagramIssue {
    /// Issue severity (`Error` or `Warning`).
    pub severity: DiagramSeverity,
    /// Machine-readable issue code (e.g. `"syntax_error"`, `"unsupported_syntax"`,
    /// `"language_mismatch"`, `"feature_disabled"`).
    pub code: &'static str,
    /// 1-based source line number where the issue occurred, if known.
    pub line: Option<usize>,
    /// Human-readable description of the issue.
    pub message: String,
    /// Actionable fix or alternative suggestion for callers and LLMs.
    pub suggestion: Option<String>,
    /// Stable machine-readable construct or limit tag (e.g. `"mermaid.journey"`,
    /// `"plantuml.legacy_activity"`, `"limit.max_nodes"`), when applicable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub feature: Option<&'static str>,
}

/// Validation result returned by [`validate_diagram`].
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[non_exhaustive]
pub struct DiagramValidation {
    /// `true` iff [`issues`](Self::issues) contains no [`DiagramSeverity::Error`] entries.
    pub valid: bool,
    /// Diagnostics collected during validation.
    pub issues: Vec<DiagramIssue>,
}

/// Static capability metadata for one compiled diagram language backend.
///
/// Returned in [`list_diagram_languages`] for discovery by MCP tools, CLIs,
/// and LLM prompts.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[non_exhaustive]
pub struct DiagramLanguageInfo {
    /// Enum identifier for this language.
    pub language: DiagramLanguage,
    /// Canonical lowercase slug (`"mermaid"`, `"dot"`, etc.).
    pub slug: &'static str,
    /// Accepted alternate names for [`DiagramLanguage::parse`].
    pub aliases: &'static [&'static str],
    /// Diagram types or constructs supported by this language backend.
    pub supported_diagrams: &'static [&'static str],
    /// Known diagram types or constructs explicitly outside this backend's subset.
    pub unsupported_diagrams: &'static [&'static str],
    /// Markdown fenced code block tags handled by this language.
    pub markdown_fences: &'static [&'static str],
    /// File extensions commonly associated with this language.
    pub file_extensions: &'static [&'static str],
    /// Minimal valid diagram source example that renders with default options.
    pub minimal_example: &'static str,
}

/// Unified rendering options shared across diagram languages.
///
/// Construct via [`Default::default`] and override desired fields. Defaults to
/// `allow_links: false` so untrusted LLM or user input never emits `<a href>`
/// hyperlinks unless explicitly opted in.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct DiagramRenderOptions {
    /// Optional theme name (e.g. `"light"`, `"dark"`, `"shadcn"`). Uses the
    /// active default theme when `None`.
    pub theme: Option<String>,
    /// Optional request-scoped theme instance overriding [`Self::theme`] when
    /// set (without touching the global theme registry).
    pub custom_theme: Option<Arc<Theme>>,
    /// Optional target output width in pixels (`None` auto-sizes from layout).
    pub width: Option<f32>,
    /// Optional target output height in pixels (`None` auto-sizes from layout).
    pub height: Option<f32>,
    /// Optional background color override.
    pub background_color: Option<Color>,
    /// Optional font family override.
    pub font_family: Option<String>,
    /// Whether `click` / `URL` hyperlinks wrap elements in `<a href="...">` tags
    /// (default: `false`).
    pub allow_links: bool,
    /// Whether to compact numeric coordinates in emitted SVG paths.
    pub compact: bool,
    /// Convert every `<text>` element into self-contained glyph outline
    /// `<path>` elements using loaded fonts.
    pub text_as_paths: bool,
    /// Optional dark-mode theme name (e.g. `"dark"`) for adaptive SVGs
    /// emitted with `@media (prefers-color-scheme: dark)` CSS overrides.
    pub dark_theme: Option<String>,
    /// Optional request-scoped dark-mode theme instance overriding
    /// [`Self::dark_theme`] when set.
    pub(crate) custom_dark_theme: Option<Arc<Theme>>,
    /// Optional deterministic hand-drawn sketch styling override.
    pub sketch: Option<SketchConfig>,
    /// Emit native `<title>` hover tooltips on diagram nodes and labeled edges.
    pub tooltip_show: bool,
    /// Optional pure-CSS entrance animation configuration.
    pub animation: Option<AnimationConfig>,
}

/// Returns capability metadata for all diagram languages enabled in this build.
pub fn list_diagram_languages() -> Vec<DiagramLanguageInfo> {
    #[allow(unused_mut)]
    let mut out = Vec::new();

    #[cfg(feature = "mermaid")]
    {
        let caps = super::mermaid::mermaid_capabilities();
        out.push(DiagramLanguageInfo {
            language: DiagramLanguage::Mermaid,
            slug: DiagramLanguage::Mermaid.as_str(),
            aliases: &[],
            supported_diagrams: caps.supported_diagrams,
            unsupported_diagrams: caps.unsupported_diagrams,
            markdown_fences: &["mermaid"],
            file_extensions: &[".mmd", ".mermaid"],
            minimal_example: "flowchart LR\n  A[Start] --> B[End]",
        });
    }

    #[cfg(feature = "dot")]
    {
        out.push(DiagramLanguageInfo {
            language: DiagramLanguage::Dot,
            slug: DiagramLanguage::Dot.as_str(),
            aliases: &["graphviz"],
            supported_diagrams: &[
                "digraph",
                "graph",
                "strict digraph",
                "strict graph",
                "subgraph cluster_*",
                "record",
                "Mrecord",
                "HTML table labels",
            ],
            unsupported_diagrams: &[
                "external neato/twopi/circo binaries",
                "external image paths and postscript/xdot attributes",
            ],
            markdown_fences: &["dot", "graphviz"],
            file_extensions: &[".dot", ".gv"],
            minimal_example: "digraph G {\n  A -> B;\n}",
        });
    }

    #[cfg(feature = "wavedrom")]
    {
        out.push(DiagramLanguageInfo {
            language: DiagramLanguage::WaveDrom,
            slug: DiagramLanguage::WaveDrom.as_str(),
            aliases: &["wave_drom"],
            supported_diagrams: &["signal", "reg"],
            unsupported_diagrams: &["assign", "JsonML array head/foot text"],
            markdown_fences: &["wavedrom"],
            file_extensions: &[".json", ".wavedrom"],
            minimal_example: "{\n  \"signal\": [\n    { \"name\": \"clk\", \"wave\": \"p....\" },\n    { \"name\": \"data\", \"wave\": \"x.=.x\", \"data\": [\"OK\"] }\n  ]\n}",
        });
    }

    #[cfg(feature = "svgbob")]
    {
        out.push(DiagramLanguageInfo {
            language: DiagramLanguage::Svgbob,
            slug: DiagramLanguage::Svgbob.as_str(),
            aliases: &["bob"],
            supported_diagrams: &[
                "ascii_boxes",
                "unicode_boxes",
                "arrows",
                "bridges",
                "circles",
            ],
            unsupported_diagrams: &["inline CSS classes", "non-grid freehand curves"],
            markdown_fences: &["svgbob", "bob"],
            file_extensions: &[".bob", ".svgbob"],
            minimal_example: "+-------+     +-------+\n| Input | --> |  Out  |\n+-------+     +-------+",
        });
    }

    #[cfg(feature = "c4")]
    {
        out.push(DiagramLanguageInfo {
            language: DiagramLanguage::C4,
            slug: DiagramLanguage::C4.as_str(),
            aliases: &["structurizr"],
            supported_diagrams: &[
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
            ],
            unsupported_diagrams: &[
                "dynamic parallel animation steps",
                "external !include URLs and filesystem paths (rejected with unsafe_include)",
            ],
            markdown_fences: &["c4", "structurizr"],
            file_extensions: &[".dsl", ".c4"],
            minimal_example: "workspace {\n  model {\n    user = person \"User\"\n    sys = softwareSystem \"System\"\n    user -> sys \"Uses\"\n  }\n  views {\n    systemContext sys {\n      include *\n      autoLayout lr\n    }\n  }\n}",
        });
    }

    #[cfg(feature = "dbml")]
    {
        out.push(DiagramLanguageInfo {
            language: DiagramLanguage::Dbml,
            slug: DiagramLanguage::Dbml.as_str(),
            aliases: &[],
            supported_diagrams: &[
                "Table",
                "Ref",
                "Enum",
                "TableGroup",
                "Project",
                "Note",
                "indexes",
            ],
            unsupported_diagrams: &["TablePartial", "Records"],
            markdown_fences: &["dbml"],
            file_extensions: &[".dbml"],
            minimal_example: "Table users {\n  id int [pk]\n}\n\nTable posts {\n  id int [pk]\n  user_id int [ref: > users.id]\n}",
        });
    }

    #[cfg(feature = "plantuml")]
    {
        out.push(DiagramLanguageInfo {
            language: DiagramLanguage::PlantUml,
            slug: DiagramLanguage::PlantUml.as_str(),
            aliases: &["puml", "plant_uml"],
            supported_diagrams: &[
                "sequence (@startuml)",
                "class / object (@startuml)",
                "activity modern (@startuml)",
                "state (@startuml)",
                "component / deployment / usecase (@startuml)",
                "@startmindmap",
                "@startwbs",
                "@startgantt",
            ],
            unsupported_diagrams: &[
                "legacy activity ((*) --> ...)",
                "timing (robust / concise / clock)",
                "salt / @startsalt",
                "archimate / nwdiag / ditaa / regex / ebnf",
                "@startjson / @startyaml",
                "general preprocessor (!define / !procedure / !if / !foreach)",
                "local file and URL !include directives",
            ],
            markdown_fences: &["plantuml", "puml"],
            file_extensions: &[".puml", ".plantuml", ".iuml", ".pu"],
            minimal_example: "@startuml\nAlice -> Bob : Hello\n@enduml",
        });
    }

    #[cfg(feature = "d2")]
    {
        out.push(DiagramLanguageInfo {
            language: DiagramLanguage::D2,
            slug: DiagramLanguage::D2.as_str(),
            aliases: &[],
            supported_diagrams: &[
                "architecture",
                "flowchart",
                "containers",
                "sql_table",
                "class",
            ],
            unsupported_diagrams: &[
                "@import / ...@file external file imports",
                "vars / ${...} variable substitutions",
                "scenarios / layers / steps multi-board animations",
                "external icon image fetching",
            ],
            markdown_fences: &["d2"],
            file_extensions: &[".d2"],
            minimal_example: "a -> b: hello",
        });
    }

    out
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
macro_rules! render_backend_chart {
    ($ty:path, $language:expr, $source:expr, $options:expr) => {{
        let mut chart = match ($options.custom_theme.as_ref(), $options.theme.as_deref()) {
            (Some(custom), _) => <$ty>::new_with_resolved_theme($source, Arc::clone(custom)),
            (None, Some(theme)) => <$ty>::new_with_theme($source, theme),
            (None, None) => <$ty>::new($source),
        };
        if let Some(w) = $options.width {
            chart.width = w;
        }
        if let Some(h) = $options.height {
            chart.height = h;
        }
        if let Some(bg) = $options.background_color {
            chart.set_explicit_background_color(bg);
        }
        if let Some(ref ff) = $options.font_family {
            chart.set_explicit_font_family(ff.clone());
        }
        if let Some(ref sketch) = $options.sketch {
            chart.set_explicit_sketch(Some(sketch.clone()));
        }
        if $options.tooltip_show {
            chart.base.tooltip.show = true;
        }
        if let Some(ref anim) = $options.animation {
            chart.base.animation = Some(anim.clone());
            chart.base.explicit_animation = true;
        }
        chart.compact = $options.compact;
        chart.text_as_paths = $options.text_as_paths;
        chart.dark_theme = match (
            $options.custom_dark_theme.as_ref(),
            $options.dark_theme.as_deref(),
        ) {
            (Some(custom), _) => Some(Arc::clone(custom)),
            (None, Some(name)) if !name.is_empty() => Some(super::theme::get_theme(name)),
            _ => None,
        };
        chart.allow_links = $options.allow_links;
        chart.svg().map_err(|err| map_backend_error($language, err))
    }};
}

/// Validates `source` explicitly as `language` without rendering an SVG string.
///
/// Never switches languages automatically; clear mismatches report an issue with
/// `code: "language_mismatch"` and an actionable `suggestion`. Disabled Cargo
/// features report `code: "feature_disabled"`.
pub fn validate_diagram(language: DiagramLanguage, source: &str) -> DiagramValidation {
    let mut issues = Vec::new();
    if let Err(err) = preflight_check(language, source) {
        issues.push(issue_from_diagram_error(err));
    } else {
        issues = validate_diagram_backend(language, source);
    }

    let valid = !issues
        .iter()
        .any(|issue| issue.severity == DiagramSeverity::Error);
    DiagramValidation { valid, issues }
}

/// Outcome returned by [`repair_diagram`] and [`repair_diagram_with_limits`].
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[non_exhaustive]
pub struct DiagramRepairOutcome {
    /// Repaired diagram source text.
    pub source: String,
    /// Deterministic, non-ambiguous fixes applied in pass order.
    pub applied_fixes: Vec<AppliedFix>,
    /// Remaining validation diagnostics on the repaired source.
    pub remaining: Vec<DiagramIssue>,
}

const DEFAULT_MAX_DIAGRAM_REPAIR_FIXES: usize = 50;

fn fence_tag_allowed_for_language(language: DiagramLanguage, tag: &str) -> bool {
    if tag.is_empty() {
        return true;
    }
    match language {
        DiagramLanguage::Mermaid => matches!(tag, "mermaid" | "mmd"),
        DiagramLanguage::Dot => matches!(tag, "dot" | "graphviz" | "gv"),
        DiagramLanguage::Dbml => tag == "dbml",
        DiagramLanguage::WaveDrom => matches!(tag, "wavedrom" | "wave_drom" | "json" | "json5"),
        DiagramLanguage::Svgbob => {
            matches!(
                tag,
                "svgbob" | "bob" | "ascii" | "text" | "txt" | "plaintext"
            )
        }
        DiagramLanguage::PlantUml => matches!(tag, "plantuml" | "puml" | "plant_uml" | "uml"),
        DiagramLanguage::C4 => matches!(tag, "c4" | "structurizr" | "dsl"),
        DiagramLanguage::D2 => tag == "d2",
    }
}

fn parse_diagram_opening_fence(line: &str) -> Option<(usize, u8, usize, String)> {
    let indent_len = line
        .bytes()
        .take_while(|&b| b == b' ' || b == b'\t')
        .count();
    let indent = &line[..indent_len];
    let rest = &line[indent_len..];
    let fence_char = rest.as_bytes().first().copied()?;
    if fence_char != b'`' && fence_char != b'~' {
        return None;
    }
    let fence_len = rest.bytes().take_while(|&b| b == fence_char).count();
    if fence_len < 3 {
        return None;
    }
    let info = rest[fence_len..].trim();
    if fence_char == b'`' && info.contains('`') {
        return None;
    }
    let tag = info
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    Some((indent.chars().count(), fence_char, fence_len, tag))
}

fn is_diagram_closing_fence(line: &str, fence_char: u8, fence_len: usize) -> bool {
    let trimmed = line.trim_start();
    let count = trimmed.bytes().take_while(|&b| b == fence_char).count();
    count >= fence_len.max(3) && trimmed[count..].trim().is_empty()
}

fn strip_indent_chars(line: &str, max_chars: usize) -> &str {
    let mut byte_idx = 0;
    for (count, ch) in line.chars().enumerate() {
        if count >= max_chars || !ch.is_whitespace() {
            break;
        }
        byte_idx += ch.len_utf8();
    }
    &line[byte_idx..]
}

fn strip_enclosing_markdown_fence(
    language: DiagramLanguage,
    source: &str,
) -> Option<(String, usize, String)> {
    let lines: Vec<&str> = source.split('\n').collect();
    let first_idx = lines.iter().position(|l| !l.trim().is_empty())?;
    let last_idx = lines.iter().rposition(|l| !l.trim().is_empty())?;
    if first_idx >= last_idx {
        return None;
    }
    let (indent_chars, fence_char, fence_len, tag) = parse_diagram_opening_fence(lines[first_idx])?;
    if !fence_tag_allowed_for_language(language, &tag) {
        return None;
    }
    if !is_diagram_closing_fence(lines[last_idx], fence_char, fence_len) {
        return None;
    }
    // Never strip if any interior line matches a closing fence (multi-block paste or embedded fence).
    if lines[(first_idx + 1)..last_idx]
        .iter()
        .any(|line| is_diagram_closing_fence(line, fence_char, fence_len))
    {
        return None;
    }
    let mut inner = String::new();
    for (i, line) in lines[(first_idx + 1)..last_idx].iter().enumerate() {
        if i > 0 {
            inner.push('\n');
        }
        inner.push_str(strip_indent_chars(line, indent_chars));
    }
    Some((inner, first_idx + 1, lines[first_idx].trim().to_string()))
}

fn push_diagram_fix(
    fixes: &mut Vec<AppliedFix>,
    json_path: Option<&str>,
    fix_code: &'static str,
    line: Option<usize>,
    from: String,
    to: String,
    message: String,
) {
    let mut fix = AppliedFix::diagram(fix_code, line, from, to, message);
    fix.path = json_path.map(str::to_string);
    fixes.push(fix);
}

pub(crate) fn repair_diagram_text(
    language: DiagramLanguage,
    source: &str,
    max_fixes: usize,
    fixes: &mut Vec<AppliedFix>,
    json_path: Option<&str>,
) -> String {
    let mut current = source.to_string();

    if fixes.len() < max_fixes
        && let Some(stripped) = current.strip_prefix('\u{feff}')
    {
        current = stripped.to_string();
        push_diagram_fix(
            fixes,
            json_path,
            "strip_bom",
            Some(1),
            "\\u{feff}".to_string(),
            String::new(),
            "stripped leading UTF-8 BOM".to_string(),
        );
    }

    if fixes.len() < max_fixes
        && let Some(first_cr) = current.find('\r')
    {
        let first_line = 1 + current[..first_cr].bytes().filter(|&b| b == b'\n').count();
        current = current.replace("\r\n", "\n").replace('\r', "\n");
        push_diagram_fix(
            fixes,
            json_path,
            "normalize_crlf",
            Some(first_line),
            "\\r\\n".to_string(),
            "\\n".to_string(),
            "normalized CRLF/CR line endings to LF".to_string(),
        );
    }

    if fixes.len() < max_fixes
        && let Some((inner, open_line, open_fence)) =
            strip_enclosing_markdown_fence(language, &current)
    {
        current = inner;
        push_diagram_fix(
            fixes,
            json_path,
            "strip_markdown_fence",
            Some(open_line),
            open_fence,
            String::new(),
            "stripped enclosing Markdown code fence".to_string(),
        );
    }

    current
}

/// Applies unambiguous, non-semantic repairs to diagram source text (`strip_bom`,
/// `normalize_crlf`, `strip_markdown_fence`) and validates the result against
/// `language`.
///
/// Default render entrypoints such as [`render_diagram`] never apply repairs
/// implicitly; callers opt in here and inspect `applied_fixes`.
pub fn repair_diagram(language: DiagramLanguage, source: &str) -> DiagramRepairOutcome {
    let mut fixes = Vec::new();
    let repaired = repair_diagram_text(
        language,
        source,
        DEFAULT_MAX_DIAGRAM_REPAIR_FIXES,
        &mut fixes,
        None,
    );
    let validation = validate_diagram(language, &repaired);
    DiagramRepairOutcome {
        source: repaired,
        applied_fixes: fixes,
        remaining: validation.issues,
    }
}

/// Like [`repair_diagram`], validating the repaired source against `limits`.
pub fn repair_diagram_with_limits(
    language: DiagramLanguage,
    source: &str,
    limits: &RenderLimits,
) -> DiagramRepairOutcome {
    let mut fixes = Vec::new();
    let repaired = repair_diagram_text(
        language,
        source,
        DEFAULT_MAX_DIAGRAM_REPAIR_FIXES,
        &mut fixes,
        None,
    );
    let validation = validate_diagram_with_limits(language, &repaired, limits);
    DiagramRepairOutcome {
        source: repaired,
        applied_fixes: fixes,
        remaining: validation.issues,
    }
}

/// Validates `source` explicitly as `language` while enforcing `limits`
/// (`max_diagram_source`, `max_nodes`, `max_edges`, `max_nesting_depth`, and
/// constructive `max_layout_work`).
pub fn validate_diagram_with_limits(
    language: DiagramLanguage,
    source: &str,
    limits: &RenderLimits,
) -> DiagramValidation {
    let mut issues = Vec::new();
    if let Err(err) = check_enabled(language) {
        issues.push(issue_from_diagram_error(err));
    } else if source.len() > limits.max_diagram_source {
        issues.push(issue_from_diagram_error(Error::Diagram {
            language: language.as_str(),
            line: None,
            code: "limit_exceeded",
            message: format!(
                "{} source ({} bytes) exceeds max_diagram_source ({})",
                language.display_name(),
                source.len(),
                limits.max_diagram_source
            ),
            suggestion: Some(format!(
                "reduce source size to <= {} bytes or increase `RenderLimits::max_diagram_source`",
                limits.max_diagram_source
            )),
        }));
    } else if let Err(err) = check_empty_or_mismatch(language, source) {
        issues.push(issue_from_diagram_error(err));
    } else {
        let _guard = super::limits::LimitsGuard::enter(limits);
        issues = validate_diagram_backend(language, source);
    }

    let valid = !issues
        .iter()
        .any(|issue| issue.severity == DiagramSeverity::Error);
    DiagramValidation { valid, issues }
}

fn validate_diagram_backend(
    language: DiagramLanguage,
    #[cfg_attr(
        not(any(
            feature = "mermaid",
            feature = "dot",
            feature = "wavedrom",
            feature = "svgbob",
            feature = "c4",
            feature = "dbml",
            feature = "plantuml",
            feature = "d2"
        )),
        allow(unused_variables)
    )]
    source: &str,
) -> Vec<DiagramIssue> {
    match language {
        #[cfg(feature = "mermaid")]
        DiagramLanguage::Mermaid => match super::mermaid::mermaid_validate(source) {
            Ok(()) => Vec::new(),
            Err(err) => vec![issue_from_diagram_error(map_backend_error(language, err))],
        },
        #[cfg(feature = "dot")]
        DiagramLanguage::Dot => match super::dot::dot_validate(source) {
            Ok(()) => Vec::new(),
            Err(err) => vec![issue_from_diagram_error(map_backend_error(language, err))],
        },
        #[cfg(feature = "wavedrom")]
        DiagramLanguage::WaveDrom => match super::wavedrom::wavedrom_validate(source) {
            Ok(()) => Vec::new(),
            Err(err) => vec![issue_from_diagram_error(map_backend_error(language, err))],
        },
        #[cfg(feature = "svgbob")]
        DiagramLanguage::Svgbob => match super::svgbob::svgbob_validate(source) {
            Ok(()) => Vec::new(),
            Err(err) => vec![issue_from_diagram_error(map_backend_error(language, err))],
        },
        #[cfg(feature = "c4")]
        DiagramLanguage::C4 => match super::c4::c4_validate(source) {
            Ok(()) => Vec::new(),
            Err(err) => vec![issue_from_diagram_error(map_backend_error(language, err))],
        },
        #[cfg(feature = "dbml")]
        DiagramLanguage::Dbml => match super::dbml::dbml_validate(source) {
            Ok(()) => Vec::new(),
            Err(err) => vec![issue_from_diagram_error(map_backend_error(language, err))],
        },
        #[cfg(feature = "plantuml")]
        DiagramLanguage::PlantUml => {
            super::plantuml::plantuml_validate_with_warnings(source).issues
        }
        #[cfg(feature = "d2")]
        DiagramLanguage::D2 => match super::d2::d2_validate(source) {
            Ok(()) => Vec::new(),
            Err(err) => vec![issue_from_diagram_error(map_backend_error(language, err))],
        },
        #[cfg(not(all(
            feature = "mermaid",
            feature = "dot",
            feature = "dbml",
            feature = "wavedrom",
            feature = "svgbob",
            feature = "plantuml",
            feature = "c4",
            feature = "d2"
        )))]
        _ => unreachable!("preflight_check rejects disabled languages"),
    }
}

/// Renders `source` as `language` to a pure SVG string with default source byte
/// (`64 KiB`) and canvas side (`8192 px`) bounds, using each backend's legacy
/// structural limits.
///
/// For strict structural, layout work, and SVG output size enforcement via
/// [`RenderLimits`], call [`render_diagram_with_limits`].
pub fn render_diagram(
    language: DiagramLanguage,
    source: &str,
    options: &DiagramRenderOptions,
) -> Result<String> {
    render_diagram_inner(language, source, options, None, true)
}

/// Renders `source` as `language` to a pure SVG string while enforcing `limits`.
///
/// Enforces [`RenderLimits::max_diagram_source`],
/// [`RenderLimits::max_canvas_side`], [`RenderLimits::max_nodes`],
/// [`RenderLimits::max_edges`], [`RenderLimits::max_nesting_depth`],
/// [`RenderLimits::max_layout_work`], and [`RenderLimits::max_svg_bytes`],
/// checks explicit language integrity (never auto-switching on mismatch), and
/// disables hyperlinks by default unless `options.allow_links` is `true`.
pub fn render_diagram_with_limits(
    language: DiagramLanguage,
    source: &str,
    options: &DiagramRenderOptions,
    limits: &RenderLimits,
) -> Result<String> {
    render_diagram_inner(language, source, options, Some(limits), true)
}

pub(crate) fn render_diagram_inner(
    language: DiagramLanguage,
    #[cfg_attr(
        not(any(
            feature = "mermaid",
            feature = "dot",
            feature = "wavedrom",
            feature = "svgbob",
            feature = "c4",
            feature = "dbml",
            feature = "plantuml",
            feature = "d2"
        )),
        allow(unused_variables)
    )]
    source: &str,
    #[cfg_attr(
        not(any(
            feature = "mermaid",
            feature = "dot",
            feature = "wavedrom",
            feature = "svgbob",
            feature = "c4",
            feature = "dbml",
            feature = "plantuml",
            feature = "d2"
        )),
        allow(unused_variables)
    )]
    options: &DiagramRenderOptions,
    limits: Option<&RenderLimits>,
    check_source_bytes: bool,
) -> Result<String> {
    const LEGACY_MAX_SOURCE: usize = 64 * 1024;
    const LEGACY_MAX_SIDE: f32 = 8192.0;

    check_enabled(language)?;

    let (max_source, max_side) = match limits {
        Some(lim) => (lim.max_diagram_source, lim.max_canvas_side),
        None => (LEGACY_MAX_SOURCE, LEGACY_MAX_SIDE),
    };

    if check_source_bytes && source.len() > max_source {
        return Err(Error::Diagram {
            language: language.as_str(),
            line: None,
            code: "limit_exceeded",
            message: format!(
                "{} source ({} bytes) exceeds max_diagram_source ({max_source})",
                language.display_name(),
                source.len(),
            ),
            suggestion: Some(format!(
                "reduce source size to <= {max_source} bytes or increase `RenderLimits::max_diagram_source`",
            )),
        });
    }

    check_canvas_option(language, "width", options.width, max_side)?;
    check_canvas_option(language, "height", options.height, max_side)?;

    if options.custom_theme.is_none()
        && let Some(ref theme) = options.theme
    {
        check_theme_name(theme)?;
    }
    if options.custom_dark_theme.is_none()
        && let Some(ref dark_theme) = options.dark_theme
    {
        check_theme_name(dark_theme)?;
    }

    check_empty_or_mismatch(language, source)?;

    let _guard = limits.map(super::limits::LimitsGuard::enter);

    #[cfg_attr(
        not(any(
            feature = "mermaid",
            feature = "dot",
            feature = "dbml",
            feature = "wavedrom",
            feature = "svgbob",
            feature = "plantuml",
            feature = "c4",
            feature = "d2"
        )),
        allow(unreachable_code)
    )]
    let svg: String = {
        let rendered: Result<String> = match language {
            #[cfg(feature = "mermaid")]
            DiagramLanguage::Mermaid => {
                render_backend_chart!(super::mermaid::MermaidChart, language, source, options)
            }
            #[cfg(feature = "dot")]
            DiagramLanguage::Dot => {
                render_backend_chart!(super::dot::DotChart, language, source, options)
            }
            #[cfg(feature = "wavedrom")]
            DiagramLanguage::WaveDrom => {
                render_backend_chart!(super::wavedrom::WaveDromChart, language, source, options)
            }
            #[cfg(feature = "svgbob")]
            DiagramLanguage::Svgbob => {
                render_backend_chart!(super::svgbob::SvgbobChart, language, source, options)
            }
            #[cfg(feature = "c4")]
            DiagramLanguage::C4 => {
                render_backend_chart!(super::c4::C4Chart, language, source, options)
            }
            #[cfg(feature = "dbml")]
            DiagramLanguage::Dbml => {
                render_backend_chart!(super::dbml::DbmlChart, language, source, options)
            }
            #[cfg(feature = "plantuml")]
            DiagramLanguage::PlantUml => {
                render_backend_chart!(super::plantuml::PlantUmlChart, language, source, options)
            }
            #[cfg(feature = "d2")]
            DiagramLanguage::D2 => {
                render_backend_chart!(super::d2::D2Chart, language, source, options)
            }
            #[cfg(not(all(
                feature = "mermaid",
                feature = "dot",
                feature = "dbml",
                feature = "wavedrom",
                feature = "svgbob",
                feature = "plantuml",
                feature = "c4",
                feature = "d2"
            )))]
            _ => unreachable!("check_enabled rejects disabled languages"),
        };
        rendered?
    };

    if limits.is_some() {
        super::limits::check_svg_bytes_diagram(language.as_str(), &svg)?;
    }

    Ok(svg)
}

/// Convenience helper rendering `source` in `language` to SVG using default options.
pub fn diagram_to_svg(language: DiagramLanguage, source: &str) -> Result<String> {
    render_diagram(language, source, &DiagramRenderOptions::default())
}

/// Convenience helper rendering `source` in `language` to SVG using `theme`.
pub fn diagram_to_svg_with_theme(
    language: DiagramLanguage,
    source: &str,
    theme: &str,
) -> Result<String> {
    check_theme_name(theme)?;
    let options = DiagramRenderOptions {
        theme: (!theme.is_empty()).then(|| theme.to_string()),
        ..DiagramRenderOptions::default()
    };
    render_diagram(language, source, &options)
}

fn check_enabled(language: DiagramLanguage) -> Result<()> {
    if language.is_enabled() {
        return Ok(());
    }
    Err(Error::Diagram {
        language: language.as_str(),
        line: None,
        code: "feature_disabled",
        message: format!(
            "diagram language `{}` ({}) is not enabled in this build",
            language.as_str(),
            language.display_name()
        ),
        suggestion: Some(format!(
            "enable the `{}` Cargo feature (or choose an enabled language from `list_diagram_languages()`)",
            language.feature_name()
        )),
    })
}

fn check_canvas_option(
    language: DiagramLanguage,
    name: &'static str,
    value: Option<f32>,
    max_side: f32,
) -> Result<()> {
    let Some(v) = value else {
        return Ok(());
    };
    if !v.is_finite() || v < 0.0 {
        return Err(Error::Diagram {
            language: language.as_str(),
            line: None,
            code: "invalid_option",
            message: format!("option `{name}` must be a finite non-negative number (got {v})"),
            suggestion: Some(format!(
                "set `{name}` to `None` for auto-sizing or a positive pixel value <= {max_side}"
            )),
        });
    }
    if v > max_side {
        return Err(Error::Diagram {
            language: language.as_str(),
            line: None,
            code: "limit_exceeded",
            message: format!("option `{name}` ({v}) exceeds max_canvas_side ({max_side})"),
            suggestion: Some(format!(
                "set `{name}` <= {max_side} or increase `RenderLimits::max_canvas_side`"
            )),
        });
    }
    Ok(())
}

fn check_empty_or_mismatch(language: DiagramLanguage, source: &str) -> Result<()> {
    if source.trim().is_empty()
        && !matches!(
            language,
            DiagramLanguage::WaveDrom | DiagramLanguage::Svgbob
        )
    {
        return Err(Error::Diagram {
            language: language.as_str(),
            line: None,
            code: "syntax_error",
            message: format!("{} source is empty", language.display_name()),
            suggestion: Some(empty_suggestion(language).to_string()),
        });
    }
    if let Some((detected, line)) = detect_language_mismatch(language, source) {
        return Err(Error::Diagram {
            language: language.as_str(),
            line: Some(line),
            code: "language_mismatch",
            message: format!(
                "source appears to be {}, not {}",
                detected.display_name(),
                language.display_name()
            ),
            suggestion: Some(format!(
                "pass `DiagramLanguage::{detected:?}` (`{}`) or convert the input to {} syntax",
                detected.as_str(),
                language.display_name()
            )),
        });
    }
    Ok(())
}

fn preflight_check(language: DiagramLanguage, source: &str) -> Result<()> {
    check_enabled(language)?;
    check_empty_or_mismatch(language, source)
}

fn empty_suggestion(language: DiagramLanguage) -> &'static str {
    match language {
        DiagramLanguage::Mermaid => {
            "start with a Mermaid header such as `flowchart LR` or `sequenceDiagram`"
        }
        DiagramLanguage::Dot => "start with `digraph G { A -> B; }` or `graph G { A -- B; }`",
        DiagramLanguage::Dbml => "define tables with `Table users { id int [pk] }`",
        DiagramLanguage::WaveDrom => {
            "provide WaveDrom JSON such as `{\"signal\": [{\"name\": \"clk\", \"wave\": \"p..\"}]}`"
        }
        DiagramLanguage::PlantUml => "wrap diagram statements in `@startuml` ... `@enduml`",
        DiagramLanguage::C4 => "provide Structurizr DSL (`workspace { ... }`) or C4 elements",
        DiagramLanguage::Svgbob => "provide ASCII box/arrow art lines",
        DiagramLanguage::D2 => "provide D2 declarations such as `a -> b: label`",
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
fn map_backend_error(language: DiagramLanguage, err: Error) -> Error {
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

fn issue_from_diagram_error(err: Error) -> DiagramIssue {
    match err {
        Error::Diagram {
            language,
            line,
            code,
            message,
            suggestion,
        } => {
            let feature = super::error_codes::classify_diagram_feature(language, code, &message);
            DiagramIssue {
                severity: DiagramSeverity::Error,
                code,
                line,
                message,
                suggestion,
                feature,
            }
        }
        other => DiagramIssue {
            severity: DiagramSeverity::Error,
            code: other.code(),
            line: None,
            message: other.to_string(),
            suggestion: None,
            feature: None,
        },
    }
}

/// Finds the first non-comment, non-frontmatter meaningful line for mismatch
/// detection along with its 1-based line number.
fn first_meaningful_line(expected: DiagramLanguage, source: &str) -> Option<(usize, &str)> {
    let lines: Vec<&str> = source.lines().collect();
    let mut i = 0usize;

    // Skip UTF-8 BOM if present on line 1, handled via trim_start_matches below.
    if matches!(expected, DiagramLanguage::Mermaid | DiagramLanguage::C4) {
        // Skip leading blank lines or `%%` comment lines before checking frontmatter.
        while i < lines.len() {
            let t = lines[i].trim().trim_start_matches('\u{feff}');
            if t.is_empty()
                || t.starts_with("%%")
                || (expected == DiagramLanguage::C4
                    && (t.starts_with("//") || t.starts_with('\'') || t.starts_with('#')))
            {
                i += 1;
            } else {
                break;
            }
        }
        // Skip optional YAML frontmatter (`--- ... ---`).
        if i < lines.len() && lines[i].trim() == "---" {
            let mut j = i + 1;
            while j < lines.len() {
                if lines[j].trim() == "---" {
                    i = j + 1;
                    break;
                }
                j += 1;
            }
        }
        while i < lines.len() {
            let t = lines[i].trim().trim_start_matches('\u{feff}');
            if t.is_empty()
                || t.starts_with("%%")
                || (expected == DiagramLanguage::C4
                    && (t.starts_with("//") || t.starts_with('\'') || t.starts_with('#')))
            {
                i += 1;
            } else {
                return Some((i + 1, t));
            }
        }
        return None;
    }

    if expected == DiagramLanguage::Svgbob {
        for (idx, raw) in lines.iter().enumerate() {
            let t = raw.trim().trim_start_matches('\u{feff}');
            if !t.is_empty() {
                return Some((idx + 1, t));
            }
        }
        return None;
    }

    if expected == DiagramLanguage::PlantUml {
        let mut in_puml_comment = false;
        for (idx, raw) in lines.iter().enumerate() {
            let mut t = raw.trim().trim_start_matches('\u{feff}');
            if in_puml_comment {
                if let Some(end) = t.find("'/") {
                    in_puml_comment = false;
                    t = t[end + 2..].trim();
                } else {
                    continue;
                }
            }
            while let Some(after) = t.strip_prefix("/'") {
                if let Some(end) = after.find("'/") {
                    t = after[end + 2..].trim();
                } else {
                    in_puml_comment = true;
                    t = "";
                    break;
                }
            }
            if t.is_empty() || t.starts_with('\'') {
                continue;
            }
            return Some((idx + 1, t));
        }
        return None;
    }

    if expected == DiagramLanguage::D2 {
        // D2: skip `#` line comments, `""" ... """` block comments, and blank lines.
        let mut in_triple_comment = false;
        for (idx, raw) in lines.iter().enumerate() {
            let mut t = raw.trim().trim_start_matches('\u{feff}');
            if in_triple_comment {
                if let Some(end) = t.find("\"\"\"") {
                    in_triple_comment = false;
                    t = t[end + 3..].trim();
                } else {
                    continue;
                }
            }
            while let Some(after) = t.strip_prefix("\"\"\"") {
                if let Some(end) = after.find("\"\"\"") {
                    t = after[end + 3..].trim();
                } else {
                    in_triple_comment = true;
                    t = "";
                    break;
                }
            }
            if t.is_empty() || t.starts_with('#') {
                continue;
            }
            return Some((idx + 1, t));
        }
        return None;
    }

    // DOT, WaveDrom, and other languages: skip `//`, `/* ... */` (and `#` except for JSON5 WaveDrom).
    let skip_hash = expected != DiagramLanguage::WaveDrom;
    let mut in_block_comment = false;
    for (idx, raw) in lines.iter().enumerate() {
        let mut t = raw.trim().trim_start_matches('\u{feff}');
        if in_block_comment {
            if let Some(end) = t.find("*/") {
                in_block_comment = false;
                t = t[end + 2..].trim();
            } else {
                continue;
            }
        }
        while let Some(after) = t.strip_prefix("/*") {
            if let Some(end) = after.find("*/") {
                t = after[end + 2..].trim();
            } else {
                in_block_comment = true;
                t = "";
                break;
            }
        }
        if t.is_empty() || t.starts_with("//") || (skip_hash && t.starts_with('#')) {
            continue;
        }
        return Some((idx + 1, t));
    }
    None
}

fn looks_like_plantuml(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    [
        "@startuml",
        "@startmindmap",
        "@startsalt",
        "@startgantt",
        "@startwbs",
        "@startjson",
        "@startyaml",
        "@startditaa",
        "@startregex",
        "@startebnf",
        "@startnwdiag",
        "@startarchimate",
    ]
    .iter()
    .any(|prefix| {
        lower
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
    })
}

fn looks_like_dot_header(line: &str) -> bool {
    let mut lower = line.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("strict") {
        if rest.starts_with(char::is_whitespace) {
            lower = rest.trim_start().to_string();
        } else {
            return false;
        }
    }
    if let Some(rest) = lower.strip_prefix("digraph") {
        return rest.is_empty() || rest.starts_with(char::is_whitespace) || rest.starts_with('{');
    }
    if let Some(rest) = lower.strip_prefix("graph")
        && (rest.is_empty() || rest.starts_with(char::is_whitespace) || rest.starts_with('{'))
    {
        let after = rest.trim_start();
        let dir_kw = ["tb", "td", "bt", "rl", "lr"];
        let first_tok = after.split_whitespace().next().unwrap_or("");
        if dir_kw.contains(&first_tok) {
            return false;
        }
        return line.contains('{');
    }
    false
}

fn looks_like_mermaid_header(line: &str) -> bool {
    if line == "---" || line.starts_with("%%") {
        return true;
    }
    let first_tok = line.split_whitespace().next().unwrap_or("");
    let kw = first_tok.trim_end_matches(':').to_ascii_lowercase();
    if kw == "graph" {
        let dir = line
            .split_whitespace()
            .nth(1)
            .unwrap_or("")
            .trim_end_matches(';')
            .to_ascii_lowercase();
        return matches!(dir.as_str(), "tb" | "td" | "bt" | "rl" | "lr");
    }
    if matches!(
        kw.as_str(),
        "flowchart"
            | "sequencediagram"
            | "statediagram"
            | "statediagram-v2"
            | "classdiagram"
            | "classdiagram-v2"
            | "erdiagram"
            | "mindmap"
            | "quadrantchart"
            | "timeline"
            | "gantt"
            | "kanban"
            | "gitgraph"
            | "packet"
            | "packet-beta"
            | "block"
            | "block-beta"
            | "architecture"
            | "architecture-beta"
            | "xychart"
            | "xychart-beta"
            | "sankey"
            | "sankey-beta"
            | "radar"
            | "radar-beta"
            | "treemap"
            | "treemap-beta"
            | "journey"
            | "requirementdiagram"
    ) {
        return true;
    }
    if kw == "pie" && !line.contains('{') && !line.contains(';') {
        return true;
    }
    false
}

fn looks_like_dbml(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    if (lower.starts_with("table ")
        || lower.starts_with("tablegroup ")
        || lower.starts_with("enum "))
        && line.contains('{')
    {
        return true;
    }
    lower == "ref:"
        || lower.starts_with("ref:")
        || (lower.starts_with("ref ") && line.contains(':'))
}

fn looks_like_wavedrom(source: &str, line: &str) -> bool {
    if !line.starts_with('{') {
        return false;
    }
    let trimmed = source.trim();
    trimmed.contains("\"signal\"")
        || trimmed.contains("\"reg\"")
        || trimmed.contains("'signal'")
        || trimmed.contains("'reg'")
        || trimmed.contains("signal:")
        || trimmed.contains("reg:")
}

fn has_svgbob_box_glyphs(source: &str) -> bool {
    source.lines().any(|l| {
        l.chars().any(|c| {
            matches!(
                c,
                '─' | '│'
                    | '┌'
                    | '┐'
                    | '└'
                    | '┘'
                    | '╭'
                    | '╮'
                    | '╰'
                    | '╯'
                    | '╔'
                    | '╗'
                    | '╚'
                    | '╝'
            )
        }) || l.contains("+-")
            || l.contains("-+")
            || l.contains("| ")
            || l.contains(" |")
    })
}

fn looks_like_c4_structurizr(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    lower.starts_with("workspace")
        && lower
            .strip_prefix("workspace")
            .is_some_and(|rest| rest.trim_start().starts_with('{') || rest.starts_with(" \""))
}

fn looks_like_plantuml_c4(source: &str) -> bool {
    let lower = source.to_ascii_lowercase();
    if lower.contains("<c4/c4") {
        return true;
    }
    [
        "person(",
        "person_ext(",
        "system(",
        "system_ext(",
        "systemdb(",
        "systemqueue(",
        "container(",
        "container_ext(",
        "containerdb(",
        "containerqueue(",
        "component(",
        "component_ext(",
        "system_boundary(",
        "enterprise_boundary(",
        "container_boundary(",
        "deployment_node(",
    ]
    .iter()
    .any(|pat| lower.contains(pat))
}

fn detect_language_mismatch(
    expected: DiagramLanguage,
    source: &str,
) -> Option<(DiagramLanguage, usize)> {
    if expected == DiagramLanguage::Svgbob && has_svgbob_box_glyphs(source) {
        return None;
    }

    let (line_no, first) = first_meaningful_line(expected, source)?;

    if expected != DiagramLanguage::PlantUml
        && looks_like_plantuml(first)
        && !(expected == DiagramLanguage::C4 && looks_like_plantuml_c4(source))
    {
        return Some((DiagramLanguage::PlantUml, line_no));
    }
    if expected != DiagramLanguage::Dot && looks_like_dot_header(first) {
        return Some((DiagramLanguage::Dot, line_no));
    }
    if expected != DiagramLanguage::Mermaid
        && !(expected == DiagramLanguage::Svgbob
            && source.lines().any(|l| l.contains('|') || l.contains('+')))
        && looks_like_mermaid_header(first)
    {
        return Some((DiagramLanguage::Mermaid, line_no));
    }
    if expected != DiagramLanguage::Dbml && looks_like_dbml(first) {
        return Some((DiagramLanguage::Dbml, line_no));
    }
    if expected != DiagramLanguage::WaveDrom && looks_like_wavedrom(source, first) {
        return Some((DiagramLanguage::WaveDrom, line_no));
    }
    if expected != DiagramLanguage::C4 && looks_like_c4_structurizr(first) {
        return Some((DiagramLanguage::C4, line_no));
    }

    None
}
