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

//! Shared, language-agnostic diagram engines (`chrome`, IR, theme palette,
//! multiline text measurement, pure-SVG shape/edge drawing, and per-diagram
//! layout + rendering).
//!
//! Decoupled from individual diagram language front-ends (Mermaid, DOT,
//! WaveDrom, svgbob, PlantUML, DBML, C4, D2) so all diagram languages share the
//! same polarity/header/interaction outer chrome and multi-front-end diagram
//! engines.

#[cfg(feature = "c4")]
pub(crate) mod c4;
pub(crate) mod chrome;
#[cfg(any(feature = "mermaid", feature = "plantuml"))]
pub(crate) mod class;
#[cfg(any(
    feature = "mermaid",
    feature = "dbml",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
pub(crate) mod draw;
#[cfg(any(feature = "mermaid", feature = "dbml"))]
pub(crate) mod er;
#[cfg(any(feature = "mermaid", feature = "plantuml", feature = "d2"))]
pub(crate) mod flowchart;
#[cfg(any(feature = "mermaid", feature = "plantuml"))]
pub(crate) mod mindmap;
#[cfg(any(feature = "mermaid", feature = "plantuml"))]
pub(crate) mod sequence;
#[cfg(any(feature = "mermaid", feature = "plantuml"))]
pub(crate) mod state;
#[cfg(any(
    feature = "mermaid",
    feature = "dbml",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
pub(crate) mod style;
#[cfg(any(
    feature = "mermaid",
    feature = "dbml",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
pub(crate) mod text;

#[cfg(any(
    feature = "mermaid",
    feature = "dbml",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
pub(crate) use super::layout;

#[allow(unused_imports)]
pub(crate) use chrome::{
    ClickLink, DiagramChrome, DiagramOverrides, FrameSpec, FramedCanvas, ItemInteraction,
    PolarityDefaults, ThemePolarity, TooltipPlacement,
};

#[cfg(any(
    feature = "mermaid",
    feature = "dbml",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
use super::base::ChartBase;
#[cfg(any(feature = "mermaid", feature = "plantuml"))]
use super::canvas::Canvas;
#[cfg(any(
    feature = "mermaid",
    feature = "dbml",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
use super::theme::Theme;

/// Language-agnostic chart options, resolved theme, palette, and font context
/// passed into every multi-front-end diagram engine.
#[cfg(any(
    feature = "mermaid",
    feature = "dbml",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
pub(crate) struct DiagramRenderContext<'a> {
    pub(crate) chrome: DiagramChrome<'a>,
    pub(crate) palette: style::DiagramPalette,
}

#[cfg(any(
    feature = "mermaid",
    feature = "dbml",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
impl<'a> DiagramRenderContext<'a> {
    #[cfg(any(feature = "dbml", feature = "plantuml", feature = "c4", feature = "d2"))]
    pub(crate) fn from_resolved(
        base: &'a ChartBase,
        orig_theme: &Theme,
        theme: std::sync::Arc<Theme>,
        overrides: DiagramOverrides,
        allow_links: bool,
    ) -> Self {
        let chrome = DiagramChrome::resolve(
            base,
            orig_theme,
            theme,
            overrides,
            PolarityDefaults::ENGINE,
            allow_links,
        );
        let palette = style::DiagramPalette::from_polarity(&chrome.theme, chrome.polarity);
        Self { chrome, palette }
    }

    pub(crate) fn base(&self) -> &ChartBase {
        &self.chrome.base
    }

    #[cfg(any(
        feature = "mermaid",
        feature = "dbml",
        feature = "plantuml",
        feature = "c4"
    ))]
    pub(crate) fn theme(&self) -> &Theme {
        &self.chrome.theme
    }

    pub(crate) fn font_family(&self) -> &str {
        &self.chrome.font_family
    }

    pub(crate) fn frame(&self, mut spec: FrameSpec<'_>) -> FramedCanvas {
        spec.background = Some(self.palette.bg);
        self.chrome.frame(spec)
    }

    #[cfg(any(feature = "mermaid", feature = "plantuml"))]
    pub(crate) fn open_group(
        &self,
        canvas: &mut Canvas,
        step: Option<usize>,
        title: Option<&str>,
    ) -> bool {
        self.chrome.open_group(canvas, step, title)
    }

    #[cfg(any(feature = "mermaid", feature = "plantuml"))]
    pub(crate) fn close_group(&self, canvas: &mut Canvas, opened: bool) {
        self.chrome.close_group(canvas, opened);
    }

    #[cfg(any(feature = "mermaid", feature = "plantuml"))]
    pub(crate) fn begin_linked_item(
        &self,
        canvas: &mut Canvas,
        link: Option<&ClickLink>,
        step: Option<usize>,
        fallback_title: Option<&str>,
    ) -> (bool, bool) {
        self.chrome
            .begin_linked_item(canvas, link, step, fallback_title)
    }

    #[cfg(any(feature = "mermaid", feature = "plantuml"))]
    pub(crate) fn end_linked_item(&self, canvas: &mut Canvas, state: (bool, bool)) {
        self.chrome.end_linked_item(canvas, state);
    }
}

#[cfg(any(
    feature = "mermaid",
    feature = "dbml",
    feature = "plantuml",
    feature = "c4"
))]
pub(crate) fn plain_formatted_text(ft: &text::FormattedText) -> String {
    ft.lines
        .iter()
        .map(|l| l.text.trim())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Computes the earliest topological rank among member nodes enclosed in each
/// subgraph (including nested descendant subgraphs), falling back to `0`.
#[cfg(any(
    feature = "mermaid",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
pub(crate) fn compute_subgraph_steps(
    num_subgraphs: usize,
    node_ranks: &[usize],
    node_subgraphs: impl Iterator<Item = Option<usize>>,
    sg_parents: &[Option<usize>],
) -> Vec<usize> {
    let mut steps = vec![usize::MAX; num_subgraphs];
    for (u, mut cur) in node_subgraphs.enumerate() {
        let r = node_ranks.get(u).copied().unwrap_or(0);
        let mut guard = 0usize;
        while let Some(sg) = cur {
            if sg < num_subgraphs {
                steps[sg] = steps[sg].min(r);
            }
            cur = sg_parents.get(sg).copied().flatten();
            guard += 1;
            if guard > num_subgraphs {
                break;
            }
        }
    }
    for s in &mut steps {
        if *s == usize::MAX {
            *s = 0;
        }
    }
    steps
}
