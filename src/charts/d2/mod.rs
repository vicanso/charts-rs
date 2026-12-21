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

//! Pure-Rust D2 diagram parser, strict subset validator, and SVG renderer.
//!
//! Supports declarative nodes, nested containers, edges (`->`, `<-`, `<->`,
//! `--`, chained edges, and `(a -> b)[idx]` overrides), `direction`,
//! `classes`, `sql_table` / `class` record boxes, 21 built-in shapes,
//! `style.*` customization, multiline `|md` / code blocks, and strict
//! structured `Error::Diagram` rejection of imports (`@import` / `...@file`),
//! unsupported `vars` / `${...}` substitutions, and multi-board `scenarios` /
//! `layers` / `steps`.

mod parser;
mod render;

use super::base::{ChartBase, DiagramState, check_theme_name};
use super::error::{Error, Result};
use super::params::get_string_from_value;
use super::theme::{Theme, get_default_theme_name};

/// A D2 declarative diagram rendered into pure SVG (and optionally raster
/// images).
///
/// Mirrors `DotChart`: by default (`width == 0.0` and
/// `height == 0.0`), the SVG canvas auto-sizes to fit the laid-out diagram;
/// setting `width` and/or `height` scales the diagram proportionally via
/// `viewBox`. Hyperlinks (`link: ...`) are suppressed by default unless
/// [`allow_links`](Self::allow_links) is explicitly set to `true`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct D2Chart {
    /// Shared chart options (`margin`, `font_family`, `title`, `sub_title`,
    /// `background_color`, `compact`, `texts`); exposed directly via `Deref`.
    pub base: ChartBase,
    /// D2 diagram source text.
    pub source: String,
    /// When `true`, safe `link` attributes wrap nodes and containers in SVG
    /// `<a href="...">` elements. Defaults to `false` so untrusted D2 sources
    /// do not emit clickable links unless explicitly opted in.
    pub allow_links: bool,
    state: DiagramState,
}

impl std::ops::Deref for D2Chart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}

impl std::ops::DerefMut for D2Chart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

impl D2Chart {
    /// Creates a D2 chart with the default theme and automatic sizing.
    pub fn new(source: impl Into<String>) -> Self {
        Self::new_with_theme(source, &get_default_theme_name())
    }

    /// Creates a D2 chart with a specific theme and automatic sizing.
    pub fn new_with_theme(source: impl Into<String>, theme: &str) -> Self {
        let mut base = ChartBase::default();
        let state = DiagramState::with_theme(&mut base, theme);
        Self {
            base,
            source: source.into(),
            allow_links: false,
            state,
        }
    }

    pub(crate) fn new_with_resolved_theme(
        source: impl Into<String>,
        theme: std::sync::Arc<Theme>,
    ) -> Self {
        let mut base = ChartBase::default();
        let state = DiagramState::with_resolved_theme(&mut base, theme);
        Self {
            base,
            source: source.into(),
            allow_links: false,
            state,
        }
    }

    /// Creates a D2 chart from a JSON options document.
    pub fn from_json(data: &str) -> Result<Self> {
        let value: serde_json::Value = serde_json::from_str(data)?;
        super::schema::validate(&value, &[super::schema::D2_FIELDS])?;

        let source = get_string_from_value(&value, "source").unwrap_or_default();
        let mut base = ChartBase::default();
        let mut state = DiagramState::from_json_theme(&mut base, &value)?;
        let mut allow_links = false;
        state.apply_common_json(&mut base, &mut allow_links, &value);
        state.resolve_dark_theme(&mut base, &value)?;

        Ok(Self {
            base,
            source,
            allow_links,
            state,
        })
    }

    /// Renders the D2 diagram to an SVG string.
    pub fn svg(&self) -> Result<String> {
        let (svg, _, _) = self.render()?;
        Ok(svg)
    }

    fn active_theme(&self) -> std::sync::Arc<Theme> {
        self.state.active_theme()
    }

    pub(crate) fn to_dark_pass(&self, dark: &std::sync::Arc<Theme>) -> Self {
        let mut dc = self.clone();
        dc.state.apply_dark_pass(&mut dc.base, dark);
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
        if self.source.trim().is_empty() {
            return Err(Error::Diagram {
                language: "d2",
                line: None,
                code: "syntax_error",
                message: "D2 source is empty".to_string(),
                suggestion: Some("provide D2 declarations such as `a -> b: label`".to_string()),
            });
        }
        let graph = parser::parse_d2(&self.source)?;
        let theme = self.active_theme();
        render::render(self, &graph, &theme)
    }

    pub(crate) fn has_custom_background(&self) -> bool {
        self.state.has_custom_background(&self.base)
    }

    pub(crate) fn set_explicit_background_color(&mut self, color: super::color::Color) {
        self.state
            .set_explicit_background_color(&mut self.base, color);
    }

    pub(crate) fn set_explicit_font_family(&mut self, font_family: String) {
        self.state
            .set_explicit_font_family(&mut self.base, font_family);
    }

    pub(crate) fn set_explicit_sketch(&mut self, sketch: Option<super::common::SketchConfig>) {
        self.state.set_explicit_sketch(&mut self.base, sketch);
    }

    pub(crate) fn resolved_font_family(&self, theme: &Theme) -> String {
        DiagramState::resolved_font_family(&self.base, theme)
    }
}

/// Validates a D2 diagram source string without rendering SVG.
///
/// Rejects empty diagrams, `@import` / `...@file` imports (`unsafe_import`),
/// unsupported `vars` / `${...}` substitutions or multi-board `scenarios` /
/// `layers` / `steps` (`unsupported_syntax`), and malformed syntax with
/// line-numbered [`Error::Diagram`] diagnostics.
#[cfg_attr(docsrs, doc(cfg(feature = "d2")))]
pub fn d2_validate(source: &str) -> Result<()> {
    if source.trim().is_empty() {
        return Err(Error::Diagram {
            language: "d2",
            line: None,
            code: "syntax_error",
            message: "D2 source is empty".to_string(),
            suggestion: Some("provide D2 declarations such as `a -> b: label`".to_string()),
        });
    }
    parser::parse_d2(source).map(|_| ())
}

/// Renders a D2 diagram source string directly to SVG using the default theme.
#[cfg_attr(docsrs, doc(cfg(feature = "d2")))]
pub fn d2_to_svg(source: &str) -> Result<String> {
    D2Chart::new(source).svg()
}

/// Renders a D2 diagram source string directly to SVG using the specified theme.
#[cfg_attr(docsrs, doc(cfg(feature = "d2")))]
pub fn d2_to_svg_with_theme(source: &str, theme: &str) -> Result<String> {
    check_theme_name(theme)?;
    D2Chart::new_with_theme(source, theme).svg()
}
