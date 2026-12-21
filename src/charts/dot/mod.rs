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

//! Pure-Rust Graphviz DOT diagram parser and SVG renderer.

mod parser;
mod render;

use super::base::{ChartBase, DiagramState, check_theme_name};
use super::error::{Error, Result};
use super::params::get_string_from_value;
use super::theme::{Theme, get_default_theme_name};

/// A Graphviz DOT diagram (`digraph` / `graph`) rendered into pure SVG (and
/// optionally raster images).
///
/// Supports directed hierarchical graphs (`digraph` rendered via the shared
/// layered Sugiyama engine with clusters, `rankdir`, `rank=same`, `record` /
/// `Mrecord`, HTML-like `<table ...>` port cells, orthogonal/spline/polyline
/// routing, and `constraint=false` cross edges) as well as undirected or
/// explicit force/circular graphs (`graph`, `layout=neato|fdp|circo`).
///
/// By default (`width == 0.0` and `height == 0.0`), the SVG canvas auto-sizes
/// cleanly to fit the laid-out diagram; setting `width` and/or `height` scales
/// the diagram proportionally via `viewBox`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DotChart {
    /// Shared chart options (`margin`, `font_family`, `title`, `sub_title`,
    /// `background_color`, `compact`, `texts`); exposed directly via `Deref`.
    pub base: ChartBase,
    /// Graphviz DOT diagram source text.
    pub source: String,
    /// When `true`, safe `URL` / `href` attributes wrap nodes and clusters in
    /// SVG `<a href="...">` elements. Defaults to `false` so untrusted DOT
    /// sources do not emit clickable links unless explicitly opted in.
    pub allow_links: bool,
    state: DiagramState,
}

impl std::ops::Deref for DotChart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}

impl std::ops::DerefMut for DotChart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

impl DotChart {
    /// Creates a DOT chart with the default theme and automatic sizing.
    pub fn new(source: impl Into<String>) -> Self {
        Self::new_with_theme(source, &get_default_theme_name())
    }

    /// Creates a DOT chart with a specific theme and automatic sizing.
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

    /// Creates a DOT chart from a JSON options document.
    pub fn from_json(data: &str) -> Result<Self> {
        let value: serde_json::Value = serde_json::from_str(data)?;
        super::schema::validate(&value, &[super::schema::DOT_FIELDS])?;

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

    /// Renders the DOT diagram to an SVG string.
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
            return Err(Error::Dot {
                line: None,
                message: "DOT source is empty".to_string(),
            });
        }
        let graph = parser::parse_dot(&self.source)?;
        let theme = self.active_theme();
        render::render(self, &graph, &theme)
    }

    pub(crate) fn has_custom_background(&self) -> bool {
        self.state.has_custom_background(&self.base)
    }

    pub(crate) fn has_custom_font_family(&self) -> bool {
        self.state.has_custom_font_family(&self.base)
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

/// Validates a Graphviz DOT diagram without needing the full SVG string.
///
/// Useful as a lightweight syntax check (for example in the CLI `--check` mode
/// or schema validation) — rejects empty diagrams, unsupported constructs, or
/// oversized graphs with line-numbered [`Error::Dot`] diagnostics.
#[cfg_attr(docsrs, doc(cfg(feature = "dot")))]
pub fn dot_validate(source: &str) -> Result<()> {
    if source.trim().is_empty() {
        return Err(Error::Dot {
            line: None,
            message: "DOT source is empty".to_string(),
        });
    }
    parser::parse_dot(source).map(|_| ())
}

/// Renders a Graphviz DOT diagram source string directly to SVG using the
/// default theme.
#[cfg_attr(docsrs, doc(cfg(feature = "dot")))]
pub fn dot_to_svg(source: &str) -> Result<String> {
    DotChart::new(source).svg()
}

/// Renders a Graphviz DOT diagram source string directly to SVG using the
/// specified theme.
#[cfg_attr(docsrs, doc(cfg(feature = "dot")))]
pub fn dot_to_svg_with_theme(source: &str, theme: &str) -> Result<String> {
    check_theme_name(theme)?;
    DotChart::new_with_theme(source, theme).svg()
}
