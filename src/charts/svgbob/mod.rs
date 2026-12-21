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

//! Pure-Rust svgbob ASCII/Unicode diagram parser and SVG renderer.

mod extract;
mod grid;
mod render;

use super::base::{ChartBase, DiagramState, check_theme_name};
use super::error::Result;
use super::params::get_string_from_value;
use super::theme::{Theme, get_default_theme_name};

/// An ASCII / Unicode diagram rendered into pure SVG (and optionally raster
/// images) via svgbob-style geometric recognition.
///
/// Recognizes ASCII boxes (`+`, `-`, `|`, `.`, `'`, `_`, `=`), rounded corners
/// (`.---.`, `'---'`), dashed/dotted lines (`- -`, `...`, `:`), diagonals
/// (`/`, `\`), crossing bridges (`---)---`, `---(---`), Unicode box-drawing
/// (`─`, `━`, `│`, `┃`, `┌`–`┼`, `╭`–`╯`, `═`–`╬`, `┆`), 4-way arrowheads
/// (`->`, `<-`, `^`, `v`, `>`, `<`, `►`, `◄`, `▲`, `▼`), circle/bullet markers
/// (`o`, `*`, `○`, `●`), and CJK double-width terminal column alignment, while
/// preserving hyphens, dots, and slashes inside labels such as `my-service`,
/// `v1.0`, `HTTP/2`, and URLs.
///
/// By default (`width == 0.0` and `height == 0.0`), the SVG canvas auto-sizes
/// cleanly to fit the diagram; setting `width` and/or `height` scales the
/// diagram proportionally via `viewBox`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SvgbobChart {
    /// Shared chart options (`margin`, `font_family`, `title`, `sub_title`,
    /// `background_color`, `compact`, `texts`, `sketch`); exposed directly via
    /// `Deref`.
    pub base: ChartBase,
    /// Svgbob ASCII/Unicode diagram source text.
    pub source: String,
    /// When `true`, safe `http://` and `https://` URLs detected in text labels
    /// are wrapped in SVG `<a href="...">` elements. Defaults to `false` so
    /// untrusted inputs do not emit clickable links unless explicitly opted in.
    pub allow_links: bool,
    state: DiagramState,
}

impl std::ops::Deref for SvgbobChart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}

impl std::ops::DerefMut for SvgbobChart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

impl SvgbobChart {
    /// Creates an svgbob chart with the default theme and automatic sizing.
    pub fn new(source: impl Into<String>) -> Self {
        Self::new_with_theme(source, &get_default_theme_name())
    }

    /// Creates an svgbob chart with a specific theme and automatic sizing.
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

    /// Creates an svgbob chart from a JSON options document.
    pub fn from_json(data: &str) -> Result<Self> {
        let value: serde_json::Value = serde_json::from_str(data)?;
        super::schema::validate(&value, &[super::schema::SVGBOB_FIELDS])?;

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

    /// Renders the svgbob diagram to an SVG string.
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

    /// Renders the svgbob diagram and returns `(svg, width, height)`.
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
        let grid = grid::parse_and_classify(&self.source)?;
        let scene = extract::extract_scene(&grid)?;
        let theme = self.active_theme();
        render::render(self, &grid, &scene, &theme)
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

/// Validates an svgbob ASCII/Unicode diagram without rendering SVG.
///
/// Rejects empty, control-character, oversized, or unambiguously mismatched-DSL
/// inputs with structured [`Error::Diagram`](crate::Error::Diagram) diagnostics
/// containing `code`, `line` (when applicable), and `suggestion`.
#[cfg_attr(docsrs, doc(cfg(feature = "svgbob")))]
pub fn svgbob_validate(source: &str) -> Result<()> {
    if super::limits::is_active() {
        let grid = grid::parse_and_classify(source)?;
        let _ = extract::extract_scene(&grid)?;
        Ok(())
    } else {
        grid::validate_source(source)
    }
}

/// Renders an svgbob ASCII/Unicode diagram directly to SVG using the default
/// theme.
#[cfg_attr(docsrs, doc(cfg(feature = "svgbob")))]
pub fn svgbob_to_svg(source: &str) -> Result<String> {
    SvgbobChart::new(source).svg()
}

/// Renders an svgbob ASCII/Unicode diagram directly to SVG using the specified
/// theme.
#[cfg_attr(docsrs, doc(cfg(feature = "svgbob")))]
pub fn svgbob_to_svg_with_theme(source: &str, theme: &str) -> Result<String> {
    check_theme_name(theme)?;
    SvgbobChart::new_with_theme(source, theme).svg()
}
