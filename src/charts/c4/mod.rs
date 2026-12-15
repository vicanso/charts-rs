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

use super::base::{ChartBase, apply_title_json, check_theme_name};
use super::diagram::DiagramRenderContext;
use super::diagram::c4::ParsedC4Diagram;
use super::diagram::style::DiagramPalette;
use super::error::Result;
use super::font::DEFAULT_FONT_FAMILY;
use super::params::{
    get_bool_from_value, get_color_from_value, get_f32_from_value, get_margin_from_value,
    get_sketch_from_value, get_string_from_value, get_texts_from_value,
};
use super::theme::{Theme, get_default_theme_name, get_theme};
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
    theme_name: Option<String>,
    custom_theme: Option<std::sync::Arc<Theme>>,
    explicit_background: bool,
    explicit_font_family: bool,
}

impl std::ops::Deref for C4Chart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}

impl std::ops::DerefMut for C4Chart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

impl C4Chart {
    /// Creates a C4 chart with the default theme and automatic sizing.
    pub fn new(source: impl Into<String>) -> Self {
        Self::new_with_theme(source, &get_default_theme_name())
    }

    /// Creates a C4 chart with a specific theme and automatic sizing.
    pub fn new_with_theme(source: impl Into<String>, theme: &str) -> Self {
        let mut chart = Self {
            base: ChartBase::default(),
            source: source.into(),
            allow_links: false,
            theme_name: (!theme.is_empty()).then(|| theme.to_string()),
            custom_theme: None,
            explicit_background: false,
            explicit_font_family: false,
        };
        let mut y_axis_configs = vec![];
        chart.base.fill_theme(get_theme(theme), &mut y_axis_configs);
        // `0.0` signals auto-size to the C4 layout engine.
        chart.base.width = 0.0;
        chart.base.height = 0.0;
        chart
    }

    pub(crate) fn new_with_resolved_theme(
        source: impl Into<String>,
        theme: std::sync::Arc<Theme>,
    ) -> Self {
        let mut chart = Self {
            base: ChartBase::default(),
            source: source.into(),
            allow_links: false,
            theme_name: None,
            custom_theme: Some(std::sync::Arc::clone(&theme)),
            explicit_background: false,
            explicit_font_family: false,
        };
        let mut y_axis_configs = vec![];
        chart.base.fill_theme(theme, &mut y_axis_configs);
        chart.base.width = 0.0;
        chart.base.height = 0.0;
        chart
    }

    /// Creates a C4 chart from a JSON options document.
    pub fn from_json(data: &str) -> Result<Self> {
        let value: serde_json::Value = serde_json::from_str(data)?;
        super::schema::validate(&value, &[super::schema::C4_FIELDS])?;

        let source = get_string_from_value(&value, "source").unwrap_or_default();
        let mut chart = if value.get("theme").is_some_and(serde_json::Value::is_object) {
            Self::new_with_resolved_theme(source, super::theme::resolve_option_theme(&value)?)
        } else {
            let theme = get_string_from_value(&value, "theme").unwrap_or_default();
            check_theme_name(&theme)?;
            Self::new_with_theme(source, &theme)
        };

        if let Some(width) = get_f32_from_value(&value, "width") {
            chart.width = width;
        }
        if let Some(height) = get_f32_from_value(&value, "height") {
            chart.height = height;
        }
        if let Some(x) = get_f32_from_value(&value, "x") {
            chart.x = x;
        }
        if let Some(y) = get_f32_from_value(&value, "y") {
            chart.y = y;
        }
        if let Some(margin) = get_margin_from_value(&value, "margin") {
            chart.margin = margin;
        }
        if let Some(font_family) = get_string_from_value(&value, "font_family") {
            chart.set_explicit_font_family(font_family);
        }
        if let Some(bg) = get_color_from_value(&value, "background_color") {
            chart.set_explicit_background_color(bg);
        }
        if let Some(compact) = get_bool_from_value(&value, "compact") {
            chart.compact = compact;
        }
        if let Some(text_as_paths) = get_bool_from_value(&value, "text_as_paths") {
            chart.text_as_paths = text_as_paths;
        }
        if let Some(allow_links) = get_bool_from_value(&value, "allow_links") {
            chart.allow_links = allow_links;
        }
        if let Some(sketch) = get_sketch_from_value(&value, "sketch") {
            chart.set_explicit_sketch(sketch);
        }
        chart.base.apply_diagram_interaction_json(&value);

        apply_title_json(&value, "title", &mut chart.title);
        apply_title_json(&value, "sub_title", &mut chart.sub_title);

        if let Some(texts) = get_texts_from_value(&value, "texts") {
            chart.texts = texts;
        }
        let light_for_dark = chart.active_theme();
        chart.base.dark_theme = super::theme::resolve_option_dark_theme(&value, &light_for_dark)?;

        Ok(chart)
    }

    /// Renders the C4 diagram to an SVG string.
    pub fn svg(&self) -> Result<String> {
        let (svg, _, _) = self.render()?;
        Ok(svg)
    }

    fn active_theme(&self) -> std::sync::Arc<Theme> {
        if let Some(ref custom) = self.custom_theme {
            return std::sync::Arc::clone(custom);
        }
        let theme_name = self
            .theme_name
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(get_default_theme_name);
        get_theme(&theme_name)
    }

    pub(crate) fn to_dark_pass(&self, dark: &std::sync::Arc<Theme>) -> Self {
        let light = self.active_theme();
        let custom_bg = self.has_custom_background();
        let mut dc = self.clone();
        dc.custom_theme = Some(std::sync::Arc::clone(dark));
        dc.theme_name = None;
        super::adaptive::apply_diagram_dark_theme_delta(&mut dc.base, &light, dark, custom_bg);
        dc
    }

    pub(crate) fn render(&self) -> Result<(String, f32, f32)> {
        super::adaptive::render_diagram_svg(
            self,
            |c| &c.base,
            |c| &mut c.base,
            Self::active_theme,
            Self::to_dark_pass,
            Self::render_single,
        )
    }

    fn render_single(&self) -> Result<(String, f32, f32)> {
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

    pub(crate) fn has_custom_background(&self) -> bool {
        if self.explicit_background {
            return true;
        }
        let orig_theme = self.active_theme();
        self.base.background_color != orig_theme.background_color
    }

    pub(crate) fn has_custom_font_family(&self) -> bool {
        if self.explicit_font_family {
            return true;
        }
        let orig_theme = self.active_theme();
        !self.base.font_family.is_empty() && self.base.font_family != orig_theme.font_family
    }

    pub(crate) fn set_explicit_background_color(&mut self, color: super::color::Color) {
        self.base.background_color = color;
        self.explicit_background = true;
    }

    pub(crate) fn set_explicit_font_family(&mut self, font_family: String) {
        self.base.font_family = font_family;
        self.explicit_font_family = true;
    }

    pub(crate) fn set_explicit_sketch(&mut self, sketch: Option<super::common::SketchConfig>) {
        self.base.sketch = sketch;
        self.base.explicit_sketch = true;
    }

    pub(crate) fn resolved_font_family(&self, theme: &Theme) -> String {
        if self.has_custom_font_family() {
            self.base.font_family.clone()
        } else if !theme.font_family.is_empty() {
            theme.font_family.clone()
        } else {
            DEFAULT_FONT_FAMILY.to_string()
        }
    }
}

/// Validates a C4 diagram source (Structurizr DSL, Mermaid C4, or PlantUML C4)
/// without rendering the full SVG string.
#[cfg_attr(docsrs, doc(cfg(feature = "c4")))]
pub fn c4_validate(source: &str) -> Result<()> {
    parse_c4_auto(source).map(|_| ())
}

/// Renders a C4 diagram source string directly to SVG using the default theme.
#[cfg_attr(docsrs, doc(cfg(feature = "c4")))]
pub fn c4_to_svg(source: &str) -> Result<String> {
    C4Chart::new(source).svg()
}

/// Renders a C4 diagram source string directly to SVG using the specified theme.
#[cfg_attr(docsrs, doc(cfg(feature = "c4")))]
pub fn c4_to_svg_with_theme(source: &str, theme: &str) -> Result<String> {
    check_theme_name(theme)?;
    C4Chart::new_with_theme(source, theme).svg()
}
