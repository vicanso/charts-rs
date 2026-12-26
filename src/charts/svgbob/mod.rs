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

use super::base::{ChartBase, DiagramState};
use super::canvas::Canvas;
use super::diagram_frontend::impl_diagram_chart;
use super::diagram_lang::DiagramLanguage;
use super::error::{Error, Result};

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

impl_diagram_chart!(
    SvgbobChart,
    DiagramLanguage::Svgbob,
    "svgbob",
    svgbob_to_svg,
    svgbob_to_svg_with_theme
);

impl SvgbobChart {
    fn render_single(&self) -> Result<(Canvas, f32, f32)> {
        if !self.base.width.is_finite()
            || !self.base.height.is_finite()
            || self.base.width < 0.0
            || self.base.height < 0.0
        {
            return Err(Error::Diagram {
                language: "svgbob",
                line: None,
                code: "invalid_dimensions",
                message: format!(
                    "canvas width/height must be finite non-negative numbers (got {}x{})",
                    self.base.width, self.base.height
                ),
                suggestion: Some(
                    "Set width and height to 0.0 for auto-sizing or positive finite pixel sizes."
                        .to_string(),
                ),
            });
        }
        let grid = grid::parse_and_classify(&self.source)?;
        let scene = extract::extract_scene(&grid)?;
        let chrome = self.prepare_chrome_with(
            super::diagram::DiagramOverrides::default(),
            super::diagram::PolarityDefaults::SLATE,
        )?;
        render::render(&chrome, &grid, &scene)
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
