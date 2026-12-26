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

//! Pure-Rust C4 architecture diagram parser and SVG renderer.
//!
//! Supports three C4 text dialects lowered into a shared C4 diagram engine:
//! - Structurizr DSL (`workspace { model { ... } views { ... } }`)
//! - Mermaid C4 (`C4Context`, `C4Container`, `C4Component`, `C4Dynamic`, `C4Deployment`)
//! - PlantUML C4 stdlib macros (`@startuml ... !include <C4/C4_*> ... @enduml`)

mod macro_common;
mod mermaid_c4;
mod plantuml_c4;
mod structurizr;

#[allow(unused_imports)]
pub(crate) use mermaid_c4::parse_mermaid_c4;
#[allow(unused_imports)]
pub(crate) use plantuml_c4::parse_plantuml_c4;
#[allow(unused_imports)]
pub(crate) use structurizr::parse_structurizr;

use super::base::{ChartBase, DiagramState};
use super::canvas::Canvas;
use super::diagram::DiagramRenderContext;
use super::diagram::c4::ParsedC4Diagram;
use super::diagram::style::DiagramPalette;
use super::diagram_frontend::impl_diagram_chart;
use super::diagram_lang::DiagramLanguage;
use super::error::Result;
use macro_common::c4_err;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum C4SourceDialect {
    Structurizr,
    MermaidC4,
    PlantUmlC4,
}

fn first_meaningful_c4_token(source: &str) -> Option<(usize, String)> {
    let lines: Vec<&str> = source.lines().collect();
    let mut i = 0usize;
    let mut in_c_comment = false;
    let mut in_puml_comment = false;
    let mut in_init = false;

    while i < lines.len() {
        let mut t = lines[i].trim().trim_start_matches('\u{feff}');
        if in_c_comment {
            if let Some(end) = t.find("*/") {
                in_c_comment = false;
                t = t[end + 2..].trim();
            } else {
                i += 1;
                continue;
            }
        }
        if in_puml_comment {
            if let Some(end) = t.find("'/") {
                in_puml_comment = false;
                t = t[end + 2..].trim();
            } else {
                i += 1;
                continue;
            }
        }
        if in_init {
            if t.contains("}%%") {
                in_init = false;
            }
            i += 1;
            continue;
        }
        if t.starts_with("%%{") {
            if !t.contains("}%%") {
                in_init = true;
            }
            i += 1;
            continue;
        }
        if t == "---" {
            let mut j = i + 1;
            let mut closed = false;
            while j < lines.len() {
                if lines[j].trim() == "---" {
                    i = j + 1;
                    closed = true;
                    break;
                }
                j += 1;
            }
            if closed {
                continue;
            }
        }
        while let Some(after) = t.strip_prefix("/*") {
            if let Some(end) = after.find("*/") {
                t = after[end + 2..].trim();
            } else {
                in_c_comment = true;
                t = "";
                break;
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
        if t.is_empty()
            || t.starts_with("%%")
            || t.starts_with("//")
            || t.starts_with('\'')
            || (t.starts_with('#') && !t.starts_with("#["))
        {
            i += 1;
            continue;
        }
        return Some((i + 1, t.to_string()));
    }
    None
}

fn detect_dialect(source: &str) -> Result<C4SourceDialect> {
    let Some((line_no, first)) = first_meaningful_c4_token(source) else {
        return Err(c4_err(
            None,
            "syntax_error",
            "C4 source is empty",
            Some(
                "provide Structurizr DSL (`workspace { ... }`), Mermaid C4 (`C4Context`), or PlantUML C4 (`@startuml` + `!include <C4/C4_Context>`)"
                    .to_string(),
            ),
        ));
    };

    let first_word = first
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_end_matches('{')
        .to_ascii_lowercase();

    if first_word.starts_with("@start") {
        return Ok(C4SourceDialect::PlantUmlC4);
    }
    if matches!(
        first_word.as_str(),
        "c4context" | "c4container" | "c4component" | "c4dynamic" | "c4deployment"
    ) {
        return Ok(C4SourceDialect::MermaidC4);
    }
    if first_word == "workspace" || first_word.starts_with('!') {
        return Ok(C4SourceDialect::Structurizr);
    }

    // Reject obvious non-C4 languages with actionable `language_mismatch`.
    if matches!(
        first_word.as_str(),
        "flowchart"
            | "graph"
            | "sequencediagram"
            | "statediagram"
            | "statediagram-v2"
            | "classdiagram"
            | "erdiagram"
            | "mindmap"
    ) {
        return Err(c4_err(
            Some(line_no),
            "language_mismatch",
            format!("input appears to be Mermaid `{first_word}`, not a C4 diagram"),
            Some(
                "use `DiagramLanguage::Mermaid` or switch to `C4Context` / `C4Container`"
                    .to_string(),
            ),
        ));
    }
    if matches!(first_word.as_str(), "digraph" | "strict") {
        return Err(c4_err(
            Some(line_no),
            "language_mismatch",
            "input appears to be Graphviz DOT, not a C4 diagram",
            Some("use `DiagramLanguage::Dot` or provide C4 / Structurizr syntax".to_string()),
        ));
    }
    if matches!(first_word.as_str(), "table" | "tablegroup" | "enum") && first.contains('{') {
        return Err(c4_err(
            Some(line_no),
            "language_mismatch",
            "input appears to be DBML, not a C4 diagram",
            Some("use `DiagramLanguage::Dbml` or provide C4 / Structurizr syntax".to_string()),
        ));
    }

    Ok(C4SourceDialect::Structurizr)
}

pub(crate) fn parse_c4_auto(source: &str) -> Result<ParsedC4Diagram> {
    if source.trim().is_empty() {
        return Err(c4_err(
            None,
            "syntax_error",
            "C4 source is empty",
            Some(
                "provide Structurizr DSL (`workspace { ... }`), Mermaid C4 (`C4Context`), or PlantUML C4 (`@startuml`)"
                    .to_string(),
            ),
        ));
    }
    match detect_dialect(source)? {
        C4SourceDialect::Structurizr => parse_structurizr(source),
        C4SourceDialect::MermaidC4 => parse_mermaid_c4(source),
        C4SourceDialect::PlantUmlC4 => parse_plantuml_c4(source),
    }
}

/// A C4 architecture diagram rendered into pure SVG (and optionally raster
/// images).
///
/// Accepts Structurizr DSL (`workspace { model { ... } views { ... } }`),
/// Mermaid C4 (`C4Context`, `C4Container`, `C4Component`, `C4Dynamic`,
/// `C4Deployment`), and PlantUML C4 stdlib macros (`@startuml ... !include
/// <C4/C4_*> ... @enduml`).
///
/// By default (`width == 0.0` and `height == 0.0`), the SVG canvas auto-sizes
/// cleanly to fit the laid-out diagram; setting `width` and/or `height` scales
/// the diagram proportionally via `viewBox`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct C4Chart {
    /// Shared chart options (`margin`, `font_family`, `title`, `sub_title`,
    /// `background_color`, `compact`, `sketch`, `texts`); exposed via `Deref`.
    pub base: ChartBase,
    /// C4 diagram source text (Structurizr DSL, Mermaid C4, or PlantUML C4).
    pub source: String,
    /// When `true`, safe `$link` / `url` attributes wrap elements and
    /// boundaries in SVG `<a href="...">` elements. Defaults to `false` so
    /// untrusted inputs never emit clickable links unless explicitly opted in.
    pub allow_links: bool,
    state: DiagramState,
}

impl_diagram_chart!(
    C4Chart,
    DiagramLanguage::C4,
    "c4",
    c4_to_svg,
    c4_to_svg_with_theme
);

impl C4Chart {
    fn render_single(&self) -> Result<(Canvas, f32, f32)> {
        let parsed = parse_c4_auto(&self.source)?;
        let theme = self.active_theme();
        let bg_override = self
            .has_custom_background()
            .then_some(self.base.background_color);
        let palette = DiagramPalette::from_theme(&theme, bg_override);
        let font_family = self.resolved_font_family(&theme);

        let mut base_owned;
        let base_ref = if self.base.sub_title.text.is_empty()
            && let Some(ref sub) = parsed.subtitle
            && !sub.is_empty()
        {
            base_owned = self.base.clone();
            base_owned.sub_title.text = sub.clone();
            &base_owned
        } else {
            &self.base
        };

        let ctx = DiagramRenderContext {
            base: base_ref,
            theme: &theme,
            palette: &palette,
            font_family: &font_family,
            allow_links: self.allow_links,
        };
        super::diagram::c4::render(&ctx, &parsed)
    }
}

/// Validates a C4 diagram source (Structurizr DSL, Mermaid C4, or PlantUML C4)
/// without rendering the full SVG string.
#[cfg_attr(docsrs, doc(cfg(feature = "c4")))]
pub fn c4_validate(source: &str) -> Result<()> {
    parse_c4_auto(source).map(|_| ())
}
