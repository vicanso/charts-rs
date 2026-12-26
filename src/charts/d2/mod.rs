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

mod lower;
mod parser;

use super::base::{ChartBase, DiagramState};
use super::diagram_frontend::impl_diagram_chart;
use super::diagram_lang::DiagramLanguage;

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

impl_diagram_chart!(
    D2Chart,
    DiagramLanguage::D2,
    "d2",
    d2_to_svg,
    d2_to_svg_with_theme,
    validate = /// Validates a D2 diagram source string without rendering SVG.
    ///
    /// Rejects empty diagrams, `@import` / `...@file` imports (`unsafe_import`),
    /// unsupported `vars` / `${...}` substitutions or multi-board `scenarios` /
    /// `layers` / `steps` (`unsupported_syntax`), and malformed syntax with
    /// line-numbered [`Error::Diagram`](crate::Error::Diagram) diagnostics.
    d2_validate,
    lower = lower::lower_d2,
    render = super::diagram::flowchart::render_declarative,
);
