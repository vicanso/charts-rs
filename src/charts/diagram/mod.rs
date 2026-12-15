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

//! Shared, language-agnostic diagram engines (IR, theme palette, multiline
//! text measurement, pure-SVG shape/edge drawing, and per-diagram layout +
//! rendering).
//!
//! Decoupled from individual diagram language front-ends (Mermaid, PlantUML,
//! DBML, D2, etc.) so multiple front-ends share identical rendering pipelines.

#[cfg(feature = "mermaid")]
pub(crate) mod architecture;
#[cfg(feature = "mermaid")]
pub(crate) mod block;
#[cfg(feature = "c4")]
pub(crate) mod c4;
#[cfg(any(feature = "mermaid", feature = "plantuml"))]
pub(crate) mod class;
#[cfg_attr(not(feature = "mermaid"), allow(dead_code))]
pub(crate) mod draw;
#[cfg(any(feature = "mermaid", feature = "dbml"))]
pub(crate) mod er;
#[cfg(any(feature = "mermaid", feature = "plantuml"))]
pub(crate) mod flowchart;
#[cfg(feature = "mermaid")]
pub(crate) mod journey;
#[cfg(any(feature = "mermaid", feature = "plantuml"))]
pub(crate) mod mindmap;
#[cfg(any(feature = "mermaid", feature = "plantuml"))]
pub(crate) mod sequence;
#[cfg(any(feature = "mermaid", feature = "plantuml"))]
pub(crate) mod state;
#[cfg_attr(not(feature = "mermaid"), allow(dead_code))]
pub(crate) mod style;
#[cfg_attr(not(feature = "mermaid"), allow(dead_code))]
pub(crate) mod text;

pub(crate) use super::layout;

use super::base::{
    ChartBase, compute_diagram_header_height, create_scaled_diagram_canvas, draw_diagram_header,
    is_safe_link_url,
};
use super::canvas::Canvas;
use super::common::TitleConfig;
use super::component::Rect;
use super::error::Result;
use super::font::measure_text_width_family;
use super::theme::Theme;

/// Hyperlink attached to a diagram node.
#[cfg_attr(
    not(any(
        feature = "mermaid",
        feature = "plantuml",
        feature = "c4",
        feature = "d2"
    )),
    allow(dead_code)
)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ClickLink {
    pub(crate) href: String,
    pub(crate) tooltip: Option<String>,
    pub(crate) target: Option<String>,
}

/// Language-agnostic chart options, resolved theme, palette, and font context
/// passed into every diagram engine renderer.
pub(crate) struct DiagramRenderContext<'a> {
    pub(crate) base: &'a ChartBase,
    pub(crate) theme: &'a Theme,
    pub(crate) palette: &'a style::DiagramPalette,
    pub(crate) font_family: &'a str,
    #[cfg_attr(
        not(any(
            feature = "mermaid",
            feature = "plantuml",
            feature = "c4",
            feature = "d2"
        )),
        allow(dead_code)
    )]
    pub(crate) allow_links: bool,
}

impl<'a> DiagramRenderContext<'a> {
    pub(crate) fn resolve_title(&self, ir_title: Option<&str>) -> Option<String> {
        if !self.base.title.text.is_empty() {
            Some(self.base.title.text.clone())
        } else {
            ir_title.map(str::to_string)
        }
    }

    pub(crate) fn compute_header_height(&self, title_text: Option<&str>) -> f32 {
        compute_diagram_header_height(self.base, title_text, self.theme)
    }

    pub(crate) fn compute_canvas_width(
        &self,
        title_text: Option<&str>,
        diagram_w: f32,
    ) -> (f32, f32) {
        compute_diagram_canvas_width(
            self.base,
            self.font_family,
            title_text,
            self.theme,
            diagram_w,
        )
    }

    pub(crate) fn create_scaled_canvas(
        &self,
        content_w: f32,
        content_h: f32,
    ) -> (Canvas, f32, f32) {
        create_scaled_diagram_canvas(self.base, content_w, content_h)
    }

    pub(crate) fn paint_background(&self, canvas: &mut Canvas, content_w: f32, content_h: f32) {
        if !self.palette.bg.is_transparent() || super::adaptive::in_dual_pass_mode() {
            canvas.rect(Rect {
                fill: Some(self.palette.bg.into()),
                left: 0.0,
                top: 0.0,
                width: content_w,
                height: content_h,
                ..Default::default()
            });
        }
    }

    pub(crate) fn draw_header(
        &self,
        canvas: &mut Canvas,
        title_text: Option<&str>,
        content_w: f32,
    ) {
        draw_diagram_header(
            canvas,
            self.base,
            self.font_family,
            title_text,
            self.theme,
            content_w,
        );
    }

    #[allow(dead_code)]
    pub(crate) fn maybe_open_link(&self, canvas: &mut Canvas, link: Option<&ClickLink>) -> bool {
        maybe_open_link(canvas, self.allow_links, link)
    }

    #[allow(dead_code)]
    pub(crate) fn open_group(
        &self,
        canvas: &mut Canvas,
        step: Option<usize>,
        title: Option<&str>,
    ) -> bool {
        open_diagram_group(canvas, self.base, step, title)
    }

    #[allow(dead_code)]
    pub(crate) fn close_group(&self, canvas: &mut Canvas, opened: bool) {
        close_diagram_group(canvas, opened);
    }

    /// Opens an optional animation/tooltip `<g>` wrapper and an optional
    /// `<a href="...">` link wrapper for a diagram item, guaranteeing at most
    /// one `<title>` child even when both `allow_links` and `tooltip.show`
    /// are active. Returns `(grouped, linked)` to pass to [`end_linked_item`](Self::end_linked_item).
    #[allow(dead_code)]
    pub(crate) fn begin_linked_item(
        &self,
        canvas: &mut Canvas,
        link: Option<&ClickLink>,
        step: Option<usize>,
        fallback_title: Option<&str>,
    ) -> (bool, bool) {
        let safe_link = link.filter(|l| self.allow_links && is_safe_link_url(&l.href));
        if let Some(l) = safe_link {
            let grouped = self.open_group(canvas, step, None);
            let link_tip = l
                .tooltip
                .clone()
                .filter(|s| !s.trim().is_empty())
                .or_else(|| {
                    fallback_title
                        .filter(|_| self.base.tooltip.show)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                });
            canvas.push_link_open(l.href.clone(), l.target.clone(), link_tip);
            (grouped, true)
        } else {
            let grouped = self.open_group(canvas, step, fallback_title);
            (grouped, false)
        }
    }

    #[allow(dead_code)]
    pub(crate) fn end_linked_item(&self, canvas: &mut Canvas, state: (bool, bool)) {
        if state.1 {
            canvas.push_link_close();
        }
        if state.0 {
            canvas.push_group_close();
        }
    }

    #[allow(dead_code)]
    pub(crate) fn finish_svg(&self, canvas: &Canvas) -> Result<String> {
        finish_diagram_svg(self.base, canvas)
    }
}

/// Opens an optional `<g class="diag-anim" style="animation-delay:...">` and/or
/// `<title>...</title>` wrapper when `base.animation` or `base.tooltip.show`
/// warrants it. Returns `false` (emitting nothing) when neither applies.
#[allow(dead_code)]
pub(crate) fn open_diagram_group(
    canvas: &mut Canvas,
    base: &ChartBase,
    step: Option<usize>,
    title: Option<&str>,
) -> bool {
    let tip = title
        .filter(|_| base.tooltip.show)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let anim = base
        .animation
        .as_ref()
        .zip(step)
        .map(|(cfg, s)| ("diag-anim".to_string(), Some(cfg.delay_style(s))));
    match (anim, tip) {
        (None, None) => false,
        (None, Some(t)) => {
            canvas.push_group_open(None, None, Some(t));
            true
        }
        (Some((cls, sty)), t) => {
            canvas.push_group_open(Some(cls), sty, t);
            true
        }
    }
}

#[allow(dead_code)]
pub(crate) fn close_diagram_group(canvas: &mut Canvas, opened: bool) {
    if opened {
        canvas.push_group_close();
    }
}

#[allow(dead_code)]
pub(crate) fn finish_diagram_svg(base: &ChartBase, canvas: &Canvas) -> Result<String> {
    match &base.animation {
        Some(anim) => canvas.svg_with_style(&anim.diagram_fade_css()),
        None => canvas.svg(),
    }
}

#[allow(dead_code)]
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
#[allow(dead_code)]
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

/// Opens an SVG `<a>` link on `canvas` if `allow_links` is true and `link` has
/// an allowlisted URL. Returns `true` when `push_link_close` must be called
/// after drawing the node.
#[cfg_attr(
    not(any(
        feature = "mermaid",
        feature = "plantuml",
        feature = "c4",
        feature = "d2"
    )),
    allow(dead_code)
)]
pub(crate) fn maybe_open_link(
    canvas: &mut Canvas,
    allow_links: bool,
    link: Option<&ClickLink>,
) -> bool {
    if !allow_links {
        return false;
    }
    let Some(link) = link else {
        return false;
    };
    if !is_safe_link_url(&link.href) {
        return false;
    }
    canvas.push_link_open(link.href.clone(), link.target.clone(), link.tooltip.clone());
    true
}

pub(crate) fn compute_header_min_width(
    font_family: &str,
    title: &TitleConfig,
    title_text: Option<&str>,
    sub_title: &TitleConfig,
    default_title_size: f32,
    default_sub_title_size: f32,
) -> f32 {
    let mut min_w = 0.0_f32;
    let mut consider = |text: &str, cfg: &TitleConfig, fallback_size: f32| {
        if text.is_empty() {
            return;
        }
        let size = if cfg.font.size > 0.0 {
            cfg.font.size
        } else {
            fallback_size
        };
        let m = cfg.margin.unwrap_or_default();
        let tw = measure_text_width_family(font_family, size, text)
            .map(|b| b.width())
            .unwrap_or_default();
        min_w = min_w.max(tw + m.left + m.right + 16.0);
    };
    if let Some(t) = title_text {
        consider(t, title, default_title_size);
    }
    consider(&sub_title.text, sub_title, default_sub_title_size);
    min_w
}

pub(crate) fn compute_diagram_canvas_width(
    base: &ChartBase,
    font_family: &str,
    title_text: Option<&str>,
    theme: &Theme,
    diagram_w: f32,
) -> (f32, f32) {
    let header_min_w = compute_header_min_width(
        font_family,
        &base.title,
        title_text,
        &base.sub_title,
        theme.title.font.size,
        theme.sub_title.font.size,
    );
    let margins = base.margin.left + base.margin.right;
    let min_header_w = if base.width > 0.0 {
        if diagram_w + margins < base.width {
            let max_inner = (base.width - margins).max(0.0);
            header_min_w.min(max_inner)
        } else {
            0.0
        }
    } else {
        header_min_w
    };
    let inner_w = diagram_w.max(min_header_w);
    let content_w = (inner_w + margins).max(1.0);
    let center_shift = (inner_w - diagram_w).max(0.0) * 0.5;
    (content_w, center_shift)
}
