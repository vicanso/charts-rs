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

use super::base::{ChartBase, DiagramState};
use super::canvas::Canvas;
use super::diagram_frontend::impl_diagram_chart;
use super::diagram_lang::DiagramLanguage;
use super::error::{Error, Result};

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

impl_diagram_chart!(
    DotChart,
    DiagramLanguage::Dot,
    "dot",
    dot_to_svg,
    dot_to_svg_with_theme
);

impl DotChart {
    fn render_single(&self) -> Result<(Canvas, f32, f32)> {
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
