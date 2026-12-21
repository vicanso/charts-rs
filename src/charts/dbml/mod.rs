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

//! Pure-Rust DBML (Database Markup Language) parser and ER SVG renderer.

mod parser;
mod render;

use super::base::{ChartBase, DiagramState, check_theme_name};
use super::error::{Error, Result};
use super::params::get_string_from_value;
use super::theme::{Theme, get_default_theme_name};

/// A DBML (Database Markup Language) entity-relationship diagram rendered into
/// pure SVG via the shared ER diagram engine.
///
/// Supports `Project`, `Table` (with `as` aliases, `headercolor`, column types,
/// constraints such as `pk` / `primary key` / `not null` / `null` / `unique` /
/// `increment` / `default` / `note` / inline `ref:`, and `indexes` blocks),
/// standalone `Ref` relationships (including composite keys and referential
/// actions), `Enum`, `TableGroup`, and `Note` blocks.
///
/// By default (`width == 0.0` and `height == 0.0`), the SVG canvas auto-sizes
/// cleanly to fit the laid-out ER diagram; setting `width` and/or `height`
/// scales the diagram proportionally via `viewBox`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DbmlChart {
    /// Shared chart options (`margin`, `font_family`, `title`, `sub_title`,
    /// `background_color`, `compact`, `sketch`, `texts`); exposed directly via
    /// `Deref`.
    pub base: ChartBase,
    /// DBML diagram source text.
    pub source: String,
    /// Whether safe hyperlink wrappers are permitted on rendered nodes.
    /// Defaults to `false` for untrusted input safety.
    pub allow_links: bool,
    state: DiagramState,
}

impl std::ops::Deref for DbmlChart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}

impl std::ops::DerefMut for DbmlChart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

impl DbmlChart {
    /// Creates a DBML chart with the default theme and automatic sizing.
    pub fn new(source: impl Into<String>) -> Self {
        Self::new_with_theme(source, &get_default_theme_name())
    }

    /// Creates a DBML chart with a specific theme and automatic sizing.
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

    /// Creates a DBML chart from a JSON options document.
    pub fn from_json(data: &str) -> Result<Self> {
        let value: serde_json::Value = serde_json::from_str(data)?;
        super::schema::validate(&value, &[super::schema::DBML_FIELDS])?;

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

    /// Renders the DBML diagram to an SVG string.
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
                language: "dbml",
                line: None,
                code: "syntax_error",
                message: "DBML source is empty".to_string(),
                suggestion: Some("define tables with `Table users { id int [pk] }`".to_string()),
            });
        }
        let doc = parser::parse_dbml(&self.source)?;
        if self.state.custom_theme.is_none()
            && let Some(ref theme_name) = self.state.theme_name
        {
            check_theme_name(theme_name)?;
        }
        let theme = self.active_theme();
        render::render(self, &doc, &theme)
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

/// Validates a DBML diagram without needing the full SVG string.
///
/// Rejects empty diagrams, unsupported DBML constructs, or malformed syntax
/// with line-numbered [`Error::Diagram`] diagnostics (`language: "dbml"`).
#[cfg_attr(docsrs, doc(cfg(feature = "dbml")))]
pub fn dbml_validate(source: &str) -> Result<()> {
    parser::parse_dbml(source).map(|_| ())
}

/// Renders a DBML diagram source string directly to SVG using the default theme.
#[cfg_attr(docsrs, doc(cfg(feature = "dbml")))]
pub fn dbml_to_svg(source: &str) -> Result<String> {
    DbmlChart::new(source).svg()
}

/// Renders a DBML diagram source string directly to SVG using the specified theme.
#[cfg_attr(docsrs, doc(cfg(feature = "dbml")))]
pub fn dbml_to_svg_with_theme(source: &str, theme: &str) -> Result<String> {
    check_theme_name(theme)?;
    DbmlChart::new_with_theme(source, theme).svg()
}
