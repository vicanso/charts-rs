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

//! Shared C4 architecture diagram intermediate representation, Sugiyama
//! container layout, and pure-SVG renderer.
//!
//! Serves Structurizr DSL, Mermaid C4 (`C4Context`, `C4Container`,
//! `C4Component`, `C4Dynamic`, `C4Deployment`), and PlantUML C4 stdlib macros
//! through a single deterministic rendering pipeline.

use std::collections::HashMap;

use super::super::canvas::Canvas;
use super::super::color::{Color, ensure_readable_text, mix_color};
use super::super::component::{Circle, Line, RawPath, Rect, Text};
use super::super::error::{Error, Result};
use super::super::font::measure_text_width_family;
use super::super::theme::Theme;
use super::super::util::{Point, format_float};
use super::chrome::ItemInteraction;
use super::draw::{
    EdgeEnd, EdgeMarker, NodeShape, attach_edge_ends, build_routed_path, draw_edge_label,
    draw_edge_marker,
};
use super::layout::{
    EdgeRouting, LayeredEdgeInput, LayeredGraph, LayeredNodeInput, LayeredSubgraphInput,
    LayoutDirection, sugiyama,
};
use super::style::DiagramPalette;
use super::text::{FormattedLine, FormattedText, draw_multiline_text_styled, format_and_measure};
use super::{
    ClickLink, DiagramRenderContext, FrameSpec, compute_subgraph_steps, plain_formatted_text,
};

const CARD_MIN_W: f32 = 138.0;
const CARD_MAX_TEXT_W: f32 = 220.0;
const CARD_PAD_X: f32 = 16.0;
const CARD_PAD_Y: f32 = 12.0;
const TITLE_FONT_SIZE: f32 = 13.0;
const STEREO_FONT_SIZE: f32 = 10.5;
const DESC_FONT_SIZE: f32 = 11.0;
const EDGE_FONT_SIZE: f32 = 11.0;
const BOUNDARY_TITLE_SIZE: f32 = 12.0;
const BOUNDARY_SUB_SIZE: f32 = 10.0;

/// Kind of C4 architecture view represented by a [`ParsedC4Diagram`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum C4DiagramKind {
    #[default]
    Context,
    Landscape,
    Container,
    Component,
    Dynamic,
    Deployment,
}

/// Visual shape hint for a C4 element card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum C4Shape {
    Person,
    Box,
    RoundedBox,
    Cylinder,
    Queue,
    Component,
    DeploymentBox,
    Hexagon,
    Circle,
}

/// Semantic kind of C4 element node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum C4ElementKind {
    Person,
    PersonExt,
    System,
    SystemExt,
    SystemDb,
    SystemDbExt,
    SystemQueue,
    SystemQueueExt,
    Container,
    ContainerExt,
    ContainerDb,
    ContainerDbExt,
    ContainerQueue,
    ContainerQueueExt,
    Component,
    ComponentExt,
    ComponentDb,
    ComponentDbExt,
    ComponentQueue,
    ComponentQueueExt,
    DeploymentNode,
    InfrastructureNode,
    ContainerInstance,
    SoftwareSystemInstance,
}

impl C4ElementKind {
    pub(crate) fn shape(self) -> C4Shape {
        match self {
            Self::Person | Self::PersonExt => C4Shape::Person,
            Self::SystemDb
            | Self::SystemDbExt
            | Self::ContainerDb
            | Self::ContainerDbExt
            | Self::ComponentDb
            | Self::ComponentDbExt => C4Shape::Cylinder,
            Self::SystemQueue
            | Self::SystemQueueExt
            | Self::ContainerQueue
            | Self::ContainerQueueExt
            | Self::ComponentQueue
            | Self::ComponentQueueExt => C4Shape::Queue,
            Self::Component | Self::ComponentExt => C4Shape::Component,
            Self::DeploymentNode | Self::InfrastructureNode => C4Shape::DeploymentBox,
            Self::Container
            | Self::ContainerExt
            | Self::ContainerInstance
            | Self::System
            | Self::SystemExt
            | Self::SoftwareSystemInstance => C4Shape::RoundedBox,
        }
    }

    pub(crate) fn default_stereotype(self) -> &'static str {
        match self {
            Self::Person => "Person",
            Self::PersonExt => "External Person",
            Self::System | Self::SystemDb | Self::SystemQueue => "Software System",
            Self::SystemExt | Self::SystemDbExt | Self::SystemQueueExt => "External System",
            Self::Container | Self::ContainerDb | Self::ContainerQueue => "Container",
            Self::ContainerExt | Self::ContainerDbExt | Self::ContainerQueueExt => {
                "External Container"
            }
            Self::Component | Self::ComponentDb | Self::ComponentQueue => "Component",
            Self::ComponentExt | Self::ComponentDbExt | Self::ComponentQueueExt => {
                "External Component"
            }
            Self::DeploymentNode => "Deployment Node",
            Self::InfrastructureNode => "Infrastructure Node",
            Self::ContainerInstance => "Container Instance",
            Self::SoftwareSystemInstance => "Software System Instance",
        }
    }
}

/// Semantic kind of C4 boundary / container cluster.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum C4BoundaryKind {
    Boundary,
    Enterprise,
    System,
    Container,
    DeploymentNode,
    Group,
}

impl C4BoundaryKind {
    pub(crate) fn default_type_label(self) -> &'static str {
        match self {
            Self::Boundary => "Boundary",
            Self::Enterprise => "Enterprise",
            Self::System => "Software System",
            Self::Container => "Container",
            Self::DeploymentNode => "Deployment Node",
            Self::Group => "Group",
        }
    }

    pub(crate) fn is_dashed(self) -> bool {
        !matches!(self, Self::DeploymentNode)
    }
}

/// Optional explicit style overrides from `UpdateElementStyle` / `Add*Tag` / Structurizr `styles`.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct C4StyleOverride {
    pub(crate) bg_color: Option<Color>,
    pub(crate) border_color: Option<Color>,
    pub(crate) font_color: Option<Color>,
    pub(crate) line_color: Option<Color>,
    pub(crate) text_color: Option<Color>,
    pub(crate) border_dashed: Option<bool>,
    pub(crate) stroke_width: Option<f32>,
    pub(crate) shadowing: bool,
    pub(crate) shape: Option<C4Shape>,
}

impl C4StyleOverride {
    pub(crate) fn merge_from(&mut self, other: &C4StyleOverride) {
        if other.bg_color.is_some() {
            self.bg_color = other.bg_color;
        }
        if other.border_color.is_some() {
            self.border_color = other.border_color;
        }
        if other.font_color.is_some() {
            self.font_color = other.font_color;
        }
        if other.line_color.is_some() {
            self.line_color = other.line_color;
        }
        if other.text_color.is_some() {
            self.text_color = other.text_color;
        }
        if other.border_dashed.is_some() {
            self.border_dashed = other.border_dashed;
        }
        if other.stroke_width.is_some() {
            self.stroke_width = other.stroke_width;
        }
        if other.shadowing {
            self.shadowing = true;
        }
        if other.shape.is_some() {
            self.shape = other.shape;
        }
    }
}

/// A single C4 element node (person, system, container, component, or deployment leaf).
#[derive(Clone, Debug)]
pub(crate) struct C4Element {
    pub(crate) id: String,
    pub(crate) kind: C4ElementKind,
    pub(crate) label: String,
    pub(crate) technology: Option<String>,
    pub(crate) description: Option<String>,
    pub(crate) stereotype: Option<String>,
    pub(crate) boundary: Option<usize>,
    pub(crate) tags: Vec<String>,
    pub(crate) style: C4StyleOverride,
    pub(crate) link: Option<ClickLink>,
}

/// A C4 cluster boundary (`Enterprise`, `System`, `Container`, `DeploymentNode`, `Group`).
#[derive(Clone, Debug)]
pub(crate) struct C4Boundary {
    pub(crate) id: String,
    pub(crate) kind: C4BoundaryKind,
    pub(crate) label: String,
    pub(crate) type_label: Option<String>,
    pub(crate) description: Option<String>,
    pub(crate) parent: Option<usize>,
    pub(crate) tags: Vec<String>,
    pub(crate) style: C4StyleOverride,
    pub(crate) link: Option<ClickLink>,
}

/// Endpoint of a C4 relationship.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum C4Endpoint {
    Element(usize),
    Boundary(usize),
}

/// Directional hint or semantics on a C4 relationship.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum C4RelDirection {
    #[default]
    Auto,
    Up,
    Down,
    Left,
    Right,
    Back,
    Neighbor,
    BackNeighbor,
}

/// Directed or bidirectional relationship between C4 elements or boundaries.
#[derive(Clone, Debug)]
pub(crate) struct C4Relation {
    pub(crate) from: C4Endpoint,
    pub(crate) to: C4Endpoint,
    pub(crate) label: String,
    pub(crate) technology: Option<String>,
    pub(crate) index: Option<String>,
    pub(crate) bidirectional: bool,
    pub(crate) rel_dir: C4RelDirection,
    pub(crate) style: C4StyleOverride,
    pub(crate) hidden: bool,
}

/// Shared C4 diagram IR consumed by [`render`].
#[derive(Clone, Debug, Default)]
pub(crate) struct ParsedC4Diagram {
    pub(crate) kind: C4DiagramKind,
    pub(crate) title: Option<String>,
    pub(crate) subtitle: Option<String>,
    pub(crate) direction: LayoutDirection,
    pub(crate) show_legend: bool,
    pub(crate) hide_stereotypes: bool,
    pub(crate) shapes_in_row: Option<usize>,
    pub(crate) elements: Vec<C4Element>,
    pub(crate) boundaries: Vec<C4Boundary>,
    pub(crate) relations: Vec<C4Relation>,
}

// ── Theme-Adaptive C4 Palette ─────────────────────────────────────────────────

#[derive(Clone, Copy, Debug)]
struct RoleVisualColors {
    fill: Color,
    stroke: Color,
    title: Color,
    dashed: bool,
}

struct C4Palette {
    person: RoleVisualColors,
    person_ext: RoleVisualColors,
    system: RoleVisualColors,
    system_ext: RoleVisualColors,
    container: RoleVisualColors,
    container_ext: RoleVisualColors,
    component: RoleVisualColors,
    component_ext: RoleVisualColors,
    deployment: RoleVisualColors,
    boundary_stroke: Color,
    deployment_boundary_stroke: Color,
    edge_stroke: Color,
    edge_text: Color,
}

fn pick_accent(theme: &Theme, idx: usize, fallback: Color) -> Color {
    theme
        .series
        .colors
        .iter()
        .filter(|c| !c.is_transparent() && !c.is_zero())
        .nth(idx)
        .copied()
        .unwrap_or(fallback)
        .with_alpha(255)
}

fn role_colors_from_accent(
    palette: &DiagramPalette,
    accent: Color,
    tint_light: f32,
    tint_dark: f32,
    dashed: bool,
) -> RoleVisualColors {
    let bg = palette.opaque_bg;
    let fg = palette.fg;
    let fill = if palette.is_light {
        mix_color(bg, accent, tint_light)
    } else {
        mix_color(bg, accent, tint_dark)
    };
    let stroke = if palette.is_light {
        mix_color(mix_color(bg, accent, 0.72), fg, 0.16)
    } else {
        mix_color(mix_color(bg, accent, 0.78), fg, 0.22)
    };
    let title = ensure_readable_text(fill, fg);
    RoleVisualColors {
        fill,
        stroke,
        title,
        dashed,
    }
}

fn external_role_colors(palette: &DiagramPalette) -> RoleVisualColors {
    let bg = palette.opaque_bg;
    let fg = palette.fg;
    let neutral: Color = if palette.is_light {
        (100, 116, 139).into()
    } else {
        (148, 163, 184).into()
    };
    let fill = if palette.is_light {
        mix_color(bg, neutral, 0.11)
    } else {
        mix_color(bg, neutral, 0.16)
    };
    let stroke = if palette.is_light {
        mix_color(bg, neutral, 0.65)
    } else {
        mix_color(bg, neutral, 0.68)
    };
    let title = ensure_readable_text(fill, fg);
    RoleVisualColors {
        fill,
        stroke,
        title,
        dashed: true,
    }
}

impl C4Palette {
    fn build(theme: &Theme, palette: &DiagramPalette) -> Self {
        let c0 = pick_accent(theme, 0, (37, 99, 235).into());
        let c1 = pick_accent(theme, 1, (16, 185, 129).into());
        let c2 = pick_accent(theme, 2, (245, 158, 11).into());
        let c4 = pick_accent(theme, 4, (56, 189, 248).into());

        // Distinct hues for Person / System / Container / Component / Deployment
        let person_accent = mix_color(c0, (30, 64, 175).into(), 0.28);
        let sys_accent = c0;
        let cont_accent = if c1 == c0 { (13, 148, 136).into() } else { c1 };
        let comp_accent = if c4 == cont_accent || c4 == sys_accent {
            c2
        } else {
            c4
        };
        let dep_accent = if palette.is_light {
            (71, 85, 105).into()
        } else {
            (148, 163, 184).into()
        };

        let ext = external_role_colors(palette);
        let boundary_stroke = if palette.is_light {
            mix_color(palette.opaque_bg, palette.fg, 0.36)
        } else {
            mix_color(palette.opaque_bg, palette.fg, 0.42)
        };
        let deployment_boundary_stroke = if palette.is_light {
            mix_color(palette.opaque_bg, palette.fg, 0.46)
        } else {
            mix_color(palette.opaque_bg, palette.fg, 0.52)
        };

        Self {
            person: role_colors_from_accent(palette, person_accent, 0.16, 0.25, false),
            person_ext: ext,
            system: role_colors_from_accent(palette, sys_accent, 0.12, 0.21, false),
            system_ext: ext,
            container: role_colors_from_accent(palette, cont_accent, 0.12, 0.20, false),
            container_ext: ext,
            component: role_colors_from_accent(palette, comp_accent, 0.12, 0.19, false),
            component_ext: ext,
            deployment: role_colors_from_accent(palette, dep_accent, 0.08, 0.14, false),
            boundary_stroke,
            deployment_boundary_stroke,
            edge_stroke: palette.edge_stroke,
            edge_text: ensure_readable_text(palette.edge_label_bg, palette.text_color),
        }
    }

    fn for_element(&self, kind: C4ElementKind) -> RoleVisualColors {
        match kind {
            C4ElementKind::Person => self.person,
            C4ElementKind::PersonExt => self.person_ext,
            C4ElementKind::System
            | C4ElementKind::SystemDb
            | C4ElementKind::SystemQueue
            | C4ElementKind::SoftwareSystemInstance => self.system,
            C4ElementKind::SystemExt
            | C4ElementKind::SystemDbExt
            | C4ElementKind::SystemQueueExt => self.system_ext,
            C4ElementKind::Container
            | C4ElementKind::ContainerDb
            | C4ElementKind::ContainerQueue
            | C4ElementKind::ContainerInstance => self.container,
            C4ElementKind::ContainerExt
            | C4ElementKind::ContainerDbExt
            | C4ElementKind::ContainerQueueExt => self.container_ext,
            C4ElementKind::Component
            | C4ElementKind::ComponentDb
            | C4ElementKind::ComponentQueue => self.component,
            C4ElementKind::ComponentExt
            | C4ElementKind::ComponentDbExt
            | C4ElementKind::ComponentQueueExt => self.component_ext,
            C4ElementKind::DeploymentNode | C4ElementKind::InfrastructureNode => self.deployment,
        }
    }
}

// ── Text Wrapping & Card Measurement ──────────────────────────────────────────

fn measure_text_w(text: &str, font_family: &str, font_size: f32) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    measure_text_width_family(font_family, font_size, text)
        .map(|b| b.width())
        .unwrap_or_else(|_| text.chars().count() as f32 * font_size * 0.58)
}

fn wrap_paragraph(raw: &str, font_family: &str, font_size: f32, max_w: f32) -> String {
    let mut lines_out = Vec::new();
    let normalized = raw
        .replace("\\n", "\n")
        .replace("<br/>", "\n")
        .replace("<br />", "\n")
        .replace("<br>", "\n");
    for para in normalized.split('\n') {
        let trimmed = para.trim();
        if trimmed.is_empty() {
            continue;
        }
        if measure_text_w(trimmed, font_family, font_size) <= max_w {
            lines_out.push(trimmed.to_string());
            continue;
        }
        let mut current = String::new();
        for word in trimmed.split_whitespace() {
            if current.is_empty() {
                current.push_str(word);
                continue;
            }
            let candidate = format!("{current} {word}");
            if measure_text_w(&candidate, font_family, font_size) <= max_w {
                current = candidate;
            } else {
                lines_out.push(current);
                current = word.to_string();
            }
        }
        if !current.is_empty() {
            lines_out.push(current);
        }
    }
    lines_out.join("\n")
}

struct MeasuredCard {
    shape: C4Shape,
    width: f32,
    height: f32,
    title_ft: FormattedText,
    stereo_ft: Option<FormattedText>,
    desc_ft: Option<FormattedText>,
    top_extra: f32,
    left_extra: f32,
    right_extra: f32,
    bottom_extra: f32,
}

fn measure_element_card(el: &C4Element, hide_stereotypes: bool, font_family: &str) -> MeasuredCard {
    let shape = el.style.shape.unwrap_or_else(|| el.kind.shape());
    let wrapped_title = wrap_paragraph(&el.label, font_family, TITLE_FONT_SIZE, CARD_MAX_TEXT_W);
    let title_ft = format_and_measure(
        if wrapped_title.is_empty() {
            &el.id
        } else {
            &wrapped_title
        },
        font_family,
        TITLE_FONT_SIZE,
    );

    let stereo_text = {
        let st = el
            .stereotype
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| el.kind.default_stereotype());
        match (
            hide_stereotypes,
            el.technology.as_deref().filter(|t| !t.is_empty()),
        ) {
            (true, None) => None,
            (true, Some(tech)) => Some(format!("[{tech}]")),
            (false, None) => Some(format!("[{st}]")),
            (false, Some(tech)) => Some(format!("[{st}: {tech}]")),
        }
    };
    let stereo_ft = stereo_text.map(|s| {
        let wrapped = wrap_paragraph(&s, font_family, STEREO_FONT_SIZE, CARD_MAX_TEXT_W);
        format_and_measure(&wrapped, font_family, STEREO_FONT_SIZE)
    });

    let desc_ft = el
        .description
        .as_deref()
        .filter(|d| !d.trim().is_empty())
        .map(|d| {
            let wrapped = wrap_paragraph(d, font_family, DESC_FONT_SIZE, CARD_MAX_TEXT_W);
            format_and_measure(&wrapped, font_family, DESC_FONT_SIZE)
        });

    let (top_extra, left_extra, right_extra, bottom_extra) = match shape {
        C4Shape::Person => (28.0, 0.0, 0.0, 0.0),
        C4Shape::Cylinder => (16.0, 0.0, 0.0, 10.0),
        C4Shape::Queue => (0.0, 4.0, 14.0, 0.0),
        C4Shape::Component => (0.0, 10.0, 0.0, 0.0),
        C4Shape::DeploymentBox => (4.0, 0.0, 0.0, 0.0),
        _ => (0.0, 0.0, 0.0, 0.0),
    };

    let mut content_w = title_ft.width * 1.05;
    if let Some(ref st) = stereo_ft {
        content_w = content_w.max(st.width);
    }
    if let Some(ref ds) = desc_ft {
        content_w = content_w.max(ds.width);
    }

    let mut content_h = title_ft.height;
    if let Some(ref st) = stereo_ft {
        content_h += 2.0 + st.height;
    }
    if let Some(ref ds) = desc_ft {
        content_h += 6.0 + ds.height;
    }

    let (width, height) = match shape {
        C4Shape::Circle => {
            let side = (content_w.max(content_h) + 34.0).max(96.0);
            (side, side)
        }
        C4Shape::Hexagon => (
            (content_w + CARD_PAD_X * 2.0 + 28.0).max(CARD_MIN_W + 20.0),
            (content_h + CARD_PAD_Y * 2.0 + 6.0).max(66.0),
        ),
        _ => (
            (content_w + CARD_PAD_X * 2.0 + left_extra + right_extra).max(CARD_MIN_W),
            (content_h + CARD_PAD_Y * 2.0 + top_extra + bottom_extra).max(58.0),
        ),
    };

    MeasuredCard {
        shape,
        width,
        height,
        title_ft,
        stereo_ft,
        desc_ft,
        top_extra,
        left_extra,
        right_extra,
        bottom_extra,
    }
}

fn measure_boundary_header(
    b: &C4Boundary,
    hide_stereotypes: bool,
    font_family: &str,
) -> (FormattedText, Option<FormattedText>, f32, f32) {
    let title_ft = format_and_measure(&b.label, font_family, BOUNDARY_TITLE_SIZE);
    let mut sub_parts = Vec::new();
    if hide_stereotypes && b.kind != C4BoundaryKind::DeploymentNode {
        if let Some(t) = b.type_label.as_deref().filter(|t| !t.is_empty()) {
            sub_parts.push(format!("[{t}]"));
        }
    } else {
        let base = b
            .type_label
            .as_deref()
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| b.kind.default_type_label());
        if b.kind == C4BoundaryKind::DeploymentNode
            && let Some(t) = b.type_label.as_deref().filter(|t| !t.is_empty())
        {
            sub_parts.push(format!("[Deployment Node: {t}]"));
        } else {
            sub_parts.push(format!("[{base}]"));
        }
    }
    if let Some(d) = b.description.as_deref().filter(|d| !d.trim().is_empty()) {
        sub_parts.push(wrap_paragraph(d, font_family, BOUNDARY_SUB_SIZE, 220.0));
    }
    let sub_text = if sub_parts.is_empty() {
        None
    } else {
        Some(sub_parts.join("\n"))
    };
    let sub_ft = sub_text.map(|s| format_and_measure(&s, font_family, BOUNDARY_SUB_SIZE));
    let w = title_ft.width.max(sub_ft.as_ref().map_or(0.0, |s| s.width)) + 16.0;
    let h = title_ft.height + sub_ft.as_ref().map_or(0.0, |s| 2.0 + s.height) + 6.0;
    (title_ft, sub_ft, w, h)
}

fn format_relation_label(rel: &C4Relation, font_family: &str) -> Option<FormattedText> {
    let mut lines = Vec::new();
    let main = match (rel.index.as_deref(), rel.label.trim()) {
        (Some(idx), lbl) if !lbl.is_empty() => format!("{idx}: {lbl}"),
        (Some(idx), _) => format!("{idx}:"),
        (None, lbl) if !lbl.is_empty() => lbl.to_string(),
        _ => String::new(),
    };
    if !main.is_empty() {
        let wrapped = wrap_paragraph(&main, font_family, EDGE_FONT_SIZE, 190.0);
        lines.push(wrapped);
    }
    if let Some(ref tech) = rel.technology
        && !tech.trim().is_empty()
    {
        lines.push(format!("[{}]", tech.trim()));
    }
    if lines.is_empty() {
        return None;
    }
    let joined = lines.join("\n");
    let ft = format_and_measure(&joined, font_family, EDGE_FONT_SIZE);
    if ft.lines.is_empty() { None } else { Some(ft) }
}

// ── Element & Boundary Drawing ────────────────────────────────────────────────

fn to_draw_shape(shape: C4Shape) -> NodeShape {
    match shape {
        C4Shape::Person | C4Shape::RoundedBox | C4Shape::DeploymentBox | C4Shape::Queue => {
            NodeShape::Rounded
        }
        C4Shape::Box | C4Shape::Component => NodeShape::Rect,
        C4Shape::Cylinder => NodeShape::Cylinder,
        C4Shape::Hexagon => NodeShape::Hexagon,
        C4Shape::Circle => NodeShape::Circle,
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_c4_card(
    c: &mut Canvas,
    card: &MeasuredCard,
    cx: f32,
    cy: f32,
    fill: Color,
    stroke: Color,
    stroke_w: f32,
    dashed: bool,
    shadowing: bool,
    title_color: Color,
    sub_color: Color,
    font_family: &str,
) {
    let w = card.width;
    let h = card.height;
    let x = cx - w * 0.5;
    let y = cy - h * 0.5;
    let dash = dashed.then(|| "5,3".to_string());

    if shadowing {
        let shadow_fill = Color {
            r: 0,
            g: 0,
            b: 0,
            a: 28,
        };
        c.rect(Rect {
            left: x + 3.0,
            top: y + 3.0,
            width: w,
            height: h,
            rx: Some(7.0),
            ry: Some(7.0),
            fill: Some(shadow_fill.into()),
            color: None,
            ..Default::default()
        });
    }

    match card.shape {
        C4Shape::Cylinder => {
            let ry = 9.0_f32.min(h * 0.16);
            let rx = w * 0.5;
            let top_y = y + ry;
            let bot_y = y + h - ry;
            let (xs, rx_s, ry_s, xw_s, top_s, bot_s) = (
                format_float(x),
                format_float(rx),
                format_float(ry),
                format_float(x + w),
                format_float(top_y),
                format_float(bot_y),
            );
            let body_d = format!(
                "M{xs} {top_s} A {rx_s} {ry_s} 0 0 1 {xw_s} {top_s} L {xw_s} {bot_s} A {rx_s} {ry_s} 0 0 1 {xs} {bot_s} Z"
            );
            c.raw_path(RawPath {
                d: body_d,
                fill: Some(fill),
                stroke: Some(stroke),
                stroke_width: stroke_w,
                stroke_dash_array: dash.clone(),
                ..Default::default()
            });
            let lid_d = format!("M {xs} {top_s} A {rx_s} {ry_s} 0 0 0 {xw_s} {top_s}");
            c.raw_path(RawPath {
                d: lid_d,
                fill: None,
                stroke: Some(stroke),
                stroke_width: stroke_w,
                stroke_dash_array: dash,
                ..Default::default()
            });
        }
        C4Shape::Queue => {
            let rx = (h * 0.18).clamp(8.0, 14.0);
            c.rect(Rect {
                left: x,
                top: y,
                width: w,
                height: h,
                rx: Some(rx),
                ry: Some(h * 0.5),
                fill: Some(fill.into()),
                color: Some(stroke),
                stroke_width: Some(stroke_w),
                stroke_dash_array: dash.clone(),
                ..Default::default()
            });
            let mouth_x = x + w - rx * 0.9;
            let ry = h * 0.5;
            let mouth_d = format!(
                "M {} {} A {} {} 0 0 0 {} {}",
                format_float(mouth_x),
                format_float(y),
                format_float(rx * 0.85),
                format_float(ry),
                format_float(mouth_x),
                format_float(y + h),
            );
            c.raw_path(RawPath {
                d: mouth_d,
                fill: None,
                stroke: Some(stroke),
                stroke_width: stroke_w,
                stroke_dash_array: dash,
                ..Default::default()
            });
        }
        C4Shape::Component => {
            c.rect(Rect {
                left: x + 4.0,
                top: y,
                width: w - 4.0,
                height: h,
                rx: Some(5.0),
                ry: Some(5.0),
                fill: Some(fill.into()),
                color: Some(stroke),
                stroke_width: Some(stroke_w),
                stroke_dash_array: dash.clone(),
                ..Default::default()
            });
            for tab_y in [y + 10.0, y + 22.0] {
                if tab_y + 6.0 < y + h - 4.0 {
                    c.rect(Rect {
                        left: x - 2.0,
                        top: tab_y,
                        width: 11.0,
                        height: 6.0,
                        rx: Some(1.5),
                        ry: Some(1.5),
                        fill: Some(fill.into()),
                        color: Some(stroke),
                        stroke_width: Some(stroke_w),
                        stroke_dash_array: dash.clone(),
                        ..Default::default()
                    });
                }
            }
        }
        C4Shape::Circle => {
            c.circle(Circle {
                cx,
                cy,
                r: w * 0.5,
                fill: Some(fill),
                stroke_color: Some(stroke),
                stroke_width: stroke_w,
                stroke_dash_array: dash,
                ..Default::default()
            });
        }
        C4Shape::Hexagon => {
            let indent = (h * 0.35).min(w * 0.16);
            let pts = [
                (x, cy),
                (x + indent, y),
                (x + w - indent, y),
                (x + w, cy),
                (x + w - indent, y + h),
                (x + indent, y + h),
            ];
            let mut d = String::new();
            for (i, (px, py)) in pts.iter().enumerate() {
                d.push(if i == 0 { 'M' } else { 'L' });
                d.push_str(&format_float(*px));
                d.push(' ');
                d.push_str(&format_float(*py));
                d.push(' ');
            }
            d.push('Z');
            c.raw_path(RawPath {
                d,
                fill: Some(fill),
                stroke: Some(stroke),
                stroke_width: stroke_w,
                stroke_dash_array: dash,
                stroke_linejoin: Some("round"),
                ..Default::default()
            });
        }
        C4Shape::DeploymentBox => {
            c.rect(Rect {
                left: x,
                top: y,
                width: w,
                height: h,
                rx: Some(4.0),
                ry: Some(4.0),
                fill: Some(fill.into()),
                color: Some(stroke),
                stroke_width: Some(stroke_w.max(1.3)),
                stroke_dash_array: dash,
                ..Default::default()
            });
            c.line(Line {
                color: Some(stroke),
                stroke_width: 1.0,
                left: x + 4.0,
                top: y + 5.0,
                right: x + w - 4.0,
                bottom: y + 5.0,
                ..Default::default()
            });
        }
        C4Shape::Person => {
            c.rect(Rect {
                left: x,
                top: y,
                width: w,
                height: h,
                rx: Some(10.0),
                ry: Some(10.0),
                fill: Some(fill.into()),
                color: Some(stroke),
                stroke_width: Some(stroke_w),
                stroke_dash_array: dash,
                ..Default::default()
            });
            // Stylized person icon centered above card text.
            let icon_color = mix_color(fill, title_color, 0.82);
            let head_cy = y + 14.0;
            c.circle(Circle {
                cx,
                cy: head_cy,
                r: 5.2,
                fill: Some(icon_color),
                stroke_color: None,
                stroke_width: 0.0,
                ..Default::default()
            });
            let sh_y = y + 30.0;
            let shoulders_d = format!(
                "M {} {} A 10.5 9.0 0 0 1 {} {} Z",
                format_float(cx - 10.5),
                format_float(sh_y),
                format_float(cx + 10.5),
                format_float(sh_y),
            );
            c.raw_path(RawPath {
                d: shoulders_d,
                fill: Some(icon_color),
                stroke: None,
                stroke_width: 0.0,
                ..Default::default()
            });
        }
        C4Shape::Box | C4Shape::RoundedBox => {
            let rx = if card.shape == C4Shape::Box { 3.0 } else { 8.0 };
            c.rect(Rect {
                left: x,
                top: y,
                width: w,
                height: h,
                rx: Some(rx),
                ry: Some(rx),
                fill: Some(fill.into()),
                color: Some(stroke),
                stroke_width: Some(stroke_w),
                stroke_dash_array: dash,
                ..Default::default()
            });
        }
    }

    // Text stack inside card.
    let text_cx = cx + (card.left_extra - card.right_extra) * 0.5;
    let total_text_h = card.title_ft.height
        + card.stereo_ft.as_ref().map_or(0.0, |s| 2.0 + s.height)
        + card.desc_ft.as_ref().map_or(0.0, |d| 6.0 + d.height);
    let inner_top = y + card.top_extra + CARD_PAD_Y;
    let inner_bottom = y + h - card.bottom_extra - CARD_PAD_Y;
    let avail_h = (inner_bottom - inner_top).max(total_text_h);
    let mut cursor_y = inner_top + (avail_h - total_text_h) * 0.5;

    let title_cy = cursor_y + card.title_ft.height * 0.5;
    draw_multiline_text_styled(
        c,
        text_cx,
        title_cy,
        &card.title_ft,
        font_family,
        TITLE_FONT_SIZE,
        title_color,
        "middle",
        true,
        false,
    );
    cursor_y += card.title_ft.height;

    if let Some(ref stereo) = card.stereo_ft {
        cursor_y += 2.0;
        let st_cy = cursor_y + stereo.height * 0.5;
        draw_multiline_text_styled(
            c,
            text_cx,
            st_cy,
            stereo,
            font_family,
            STEREO_FONT_SIZE,
            sub_color,
            "middle",
            false,
            false,
        );
        cursor_y += stereo.height;
    }

    if let Some(ref desc) = card.desc_ft {
        cursor_y += 6.0;
        let ds_cy = cursor_y + desc.height * 0.5;
        draw_multiline_text_styled(
            c,
            text_cx,
            ds_cy,
            desc,
            font_family,
            DESC_FONT_SIZE,
            title_color,
            "middle",
            false,
            false,
        );
    }
}

fn segment_intersects_rect(p0: Point, p1: Point, rx0: f32, ry0: f32, rx1: f32, ry1: f32) -> bool {
    let dx = p1.x - p0.x;
    let dy = p1.y - p0.y;
    let mut t0 = 0.0_f32;
    let mut t1 = 1.0_f32;
    for (p, q) in [
        (-dx, p0.x - rx0),
        (dx, rx1 - p0.x),
        (-dy, p0.y - ry0),
        (dy, ry1 - p0.y),
    ] {
        if p.abs() < 1e-6 {
            if q < 0.0 {
                return false;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    return false;
                }
                t0 = t0.max(r);
            } else {
                if r < t0 {
                    return false;
                }
                t1 = t1.min(r);
            }
        }
    }
    t0 <= t1
}

// ── Legend Rendering ──────────────────────────────────────────────────────────

struct LegendEntry {
    label: &'static str,
    visual: RoleVisualColors,
}

fn collect_legend_entries(diagram: &ParsedC4Diagram, c4_pal: &C4Palette) -> Vec<LegendEntry> {
    let mut entries = Vec::new();
    let has = |pred: fn(C4ElementKind) -> bool| diagram.elements.iter().any(|e| pred(e.kind));
    if has(|k| k == C4ElementKind::Person) {
        entries.push(LegendEntry {
            label: "Person",
            visual: c4_pal.person,
        });
    }
    if has(|k| k == C4ElementKind::PersonExt) {
        entries.push(LegendEntry {
            label: "External Person",
            visual: c4_pal.person_ext,
        });
    }
    if has(|k| {
        matches!(
            k,
            C4ElementKind::System
                | C4ElementKind::SystemDb
                | C4ElementKind::SystemQueue
                | C4ElementKind::SoftwareSystemInstance
        )
    }) {
        entries.push(LegendEntry {
            label: "System",
            visual: c4_pal.system,
        });
    }
    if has(|k| {
        matches!(
            k,
            C4ElementKind::SystemExt | C4ElementKind::SystemDbExt | C4ElementKind::SystemQueueExt
        )
    }) {
        entries.push(LegendEntry {
            label: "External System",
            visual: c4_pal.system_ext,
        });
    }
    if has(|k| {
        matches!(
            k,
            C4ElementKind::Container
                | C4ElementKind::ContainerDb
                | C4ElementKind::ContainerQueue
                | C4ElementKind::ContainerInstance
        )
    }) {
        entries.push(LegendEntry {
            label: "Container",
            visual: c4_pal.container,
        });
    }
    if has(|k| {
        matches!(
            k,
            C4ElementKind::ContainerExt
                | C4ElementKind::ContainerDbExt
                | C4ElementKind::ContainerQueueExt
        )
    }) {
        entries.push(LegendEntry {
            label: "External Container",
            visual: c4_pal.container_ext,
        });
    }
    if has(|k| {
        matches!(
            k,
            C4ElementKind::Component | C4ElementKind::ComponentDb | C4ElementKind::ComponentQueue
        )
    }) {
        entries.push(LegendEntry {
            label: "Component",
            visual: c4_pal.component,
        });
    }
    if has(|k| {
        matches!(
            k,
            C4ElementKind::ComponentExt
                | C4ElementKind::ComponentDbExt
                | C4ElementKind::ComponentQueueExt
        )
    }) {
        entries.push(LegendEntry {
            label: "External Component",
            visual: c4_pal.component_ext,
        });
    }
    if has(|k| {
        matches!(
            k,
            C4ElementKind::DeploymentNode | C4ElementKind::InfrastructureNode
        )
    }) {
        entries.push(LegendEntry {
            label: "Deployment Node",
            visual: c4_pal.deployment,
        });
    }
    entries
}

fn measure_legend_box(
    entries: &[LegendEntry],
    max_row_w: f32,
    font_family: &str,
) -> (Vec<Vec<(usize, f32)>>, f32, f32) {
    if entries.is_empty() {
        return (Vec::new(), 0.0, 0.0);
    }
    let item_widths: Vec<f32> = entries
        .iter()
        .map(|e| 18.0 + measure_text_w(e.label, font_family, 11.0) + 14.0)
        .collect();
    let limit = max_row_w.max(260.0);
    let mut rows: Vec<Vec<(usize, f32)>> = vec![Vec::new()];
    let mut cur_w = 0.0_f32;
    let mut max_actual_w = 0.0_f32;
    for (idx, &w) in item_widths.iter().enumerate() {
        if !rows.last().unwrap().is_empty() && cur_w + w > limit {
            max_actual_w = max_actual_w.max(cur_w);
            rows.push(Vec::new());
            cur_w = 0.0;
        }
        rows.last_mut().unwrap().push((idx, w));
        cur_w += w;
    }
    max_actual_w = max_actual_w.max(cur_w);
    let box_w = max_actual_w + 20.0;
    let box_h = rows.len() as f32 * 22.0 + 16.0;
    (rows, box_w, box_h)
}

#[allow(clippy::too_many_arguments)]
fn draw_legend_box(
    c: &mut Canvas,
    entries: &[LegendEntry],
    rows: &[Vec<(usize, f32)>],
    x: f32,
    y: f32,
    box_w: f32,
    box_h: f32,
    palette: &DiagramPalette,
    font_family: &str,
) {
    if rows.is_empty() {
        return;
    }
    let bg = palette.subgraph_fill(0);
    c.rect(Rect {
        left: x,
        top: y,
        width: box_w,
        height: box_h,
        rx: Some(6.0),
        ry: Some(6.0),
        fill: Some(bg.into()),
        color: Some(palette.subgraph_stroke),
        stroke_width: Some(1.0),
        ..Default::default()
    });
    let text_color = ensure_readable_text(bg, palette.fg);
    let mut row_y = y + 18.0;
    for row in rows {
        let mut cur_x = x + 12.0;
        for &(idx, item_w) in row {
            let entry = &entries[idx];
            c.rect(Rect {
                left: cur_x,
                top: row_y - 6.5,
                width: 13.0,
                height: 13.0,
                rx: Some(3.0),
                ry: Some(3.0),
                fill: Some(entry.visual.fill.into()),
                color: Some(entry.visual.stroke),
                stroke_width: Some(1.1),
                stroke_dash_array: entry.visual.dashed.then(|| "3,2".to_string()),
                ..Default::default()
            });
            c.text_unmeasured(Text {
                text: entry.label.to_string(),
                font_family: Some(font_family.to_string()),
                font_size: Some(11.0),
                font_color: Some(text_color),
                x: Some(cur_x + 18.0),
                y: Some(row_y),
                text_anchor: Some("start".to_string()),
                dominant_baseline: Some("central".to_string()),
                ..Default::default()
            });
            cur_x += item_w;
        }
        row_y += 22.0;
    }
}

// ── Main Engine Render Entrypoint ─────────────────────────────────────────────

pub(crate) fn render(
    ctx: &DiagramRenderContext<'_>,
    diagram: &ParsedC4Diagram,
) -> Result<(Canvas, f32, f32)> {
    if diagram.elements.is_empty() && diagram.boundaries.is_empty() {
        return Err(Error::Diagram {
            language: "c4",
            line: None,
            code: "empty_diagram",
            message: "C4 diagram has no elements or boundaries".to_string(),
            suggestion: Some(
                "add at least one C4 element such as `Person(user, \"User\")` or `System(sys, \"System\")`"
                    .to_string(),
            ),
        });
    }

    let palette = &ctx.palette;
    let c4_pal = C4Palette::build(ctx.theme(), palette);
    let font_family = ctx.font_family();

    // 1. Measure all real elements.
    let mut elements = diagram.elements.clone();
    let mut cards: Vec<MeasuredCard> = elements
        .iter()
        .map(|el| measure_element_card(el, diagram.hide_stereotypes, font_family))
        .collect();

    // Create anchor nodes for empty boundaries so Sugiyama lays out their boxes cleanly.
    let mut boundary_anchors: HashMap<usize, usize> = HashMap::new();
    for (b_idx, b) in diagram.boundaries.iter().enumerate() {
        let has_member = elements.iter().any(|e| e.boundary == Some(b_idx))
            || diagram
                .boundaries
                .iter()
                .any(|child| child.parent == Some(b_idx));
        if !has_member {
            let anchor_idx = elements.len();
            let (aw, ah) = if b.kind == C4BoundaryKind::DeploymentNode {
                (148.0, 44.0)
            } else {
                (110.0, 28.0)
            };
            elements.push(C4Element {
                id: format!("__c4_anchor_{b_idx}"),
                kind: C4ElementKind::System,
                label: String::new(),
                technology: None,
                description: None,
                stereotype: None,
                boundary: Some(b_idx),
                tags: Vec::new(),
                style: C4StyleOverride::default(),
                link: None,
            });
            cards.push(MeasuredCard {
                shape: C4Shape::Box,
                width: aw,
                height: ah,
                title_ft: FormattedText {
                    lines: vec![FormattedLine {
                        text: String::new(),
                        bold: false,
                        italic: false,
                        spans: Vec::new(),
                    }],
                    width: 0.0,
                    height: 0.0,
                    line_height: 14.0,
                },
                stereo_ft: None,
                desc_ft: None,
                top_extra: 0.0,
                left_extra: 0.0,
                right_extra: 0.0,
                bottom_extra: 0.0,
            });
            boundary_anchors.insert(b_idx, anchor_idx);
        }
    }

    // Representative node inside each boundary for boundary-targeted relationships.
    let mut boundary_rep: HashMap<usize, usize> = boundary_anchors.clone();
    for b_idx in (0..diagram.boundaries.len()).rev() {
        if let Some(u) = elements.iter().position(|e| e.boundary == Some(b_idx)) {
            boundary_rep.entry(b_idx).or_insert(u);
        } else {
            for (child_idx, child) in diagram.boundaries.iter().enumerate() {
                if child.parent == Some(b_idx)
                    && let Some(&rep) = boundary_rep.get(&child_idx)
                {
                    boundary_rep.insert(b_idx, rep);
                    break;
                }
            }
        }
    }

    let is_horizontal = matches!(
        diagram.direction,
        LayoutDirection::LeftRight | LayoutDirection::RightLeft
    );

    let layout_nodes: Vec<LayeredNodeInput> = cards
        .iter()
        .enumerate()
        .map(|(idx, card)| LayeredNodeInput {
            width: card.width,
            height: card.height,
            subgraph: elements[idx].boundary,
            attach_to: None,
            center_port: elements[idx].id.starts_with("__c4_anchor_")
                || matches!(card.shape, C4Shape::Circle | C4Shape::Hexagon),
            diamond_ports: false,
        })
        .collect();

    // Compute max boundary nesting depth so shallow child boundaries get clean sibling separation.
    let max_boundary_depth = (0..diagram.boundaries.len())
        .map(|i| {
            let mut d = 0usize;
            let mut cur = diagram.boundaries[i].parent;
            let mut guard = 0usize;
            while let Some(p) = cur {
                d += 1;
                cur = diagram.boundaries.get(p).and_then(|b| b.parent);
                guard += 1;
                if guard > diagram.boundaries.len() {
                    break;
                }
            }
            d
        })
        .max()
        .unwrap_or(0);

    let mut boundary_headers = Vec::with_capacity(diagram.boundaries.len());
    let mut layout_subgraphs = Vec::with_capacity(diagram.boundaries.len());
    for b in &diagram.boundaries {
        let (title_ft, sub_ft, tw, th) =
            measure_boundary_header(b, diagram.hide_stereotypes, font_family);
        layout_subgraphs.push(LayeredSubgraphInput {
            parent: b.parent,
            title_width: tw,
            title_height: th,
            concurrent_region: max_boundary_depth == 1 && b.parent.is_some(),
            direction: None,
        });
        boundary_headers.push((title_ft, sub_ft));
    }

    // Prepare relationships & edge labels for Sugiyama.
    struct PreparedRel {
        from_ep: C4Endpoint,
        to_ep: C4Endpoint,
        start_marker: EdgeMarker,
        end_marker: EdgeMarker,
        label_ft: Option<FormattedText>,
        dashed: bool,
        stroke_width: f32,
        line_color: Option<Color>,
        text_color: Option<Color>,
        hidden: bool,
    }

    let mut prepared_rels = Vec::with_capacity(diagram.relations.len());
    let mut layout_edges = Vec::with_capacity(diagram.relations.len());

    let resolve_ep = |ep: C4Endpoint| -> usize {
        match ep {
            C4Endpoint::Element(u) => u,
            C4Endpoint::Boundary(b) => *boundary_rep.get(&b).unwrap_or(&0),
        }
    };

    for rel in &diagram.relations {
        let u = resolve_ep(rel.from);
        let v = resolve_ep(rel.to);
        let label_ft = if rel.hidden {
            None
        } else {
            format_relation_label(rel, font_family)
        };
        let label_size = label_ft
            .as_ref()
            .map(|ft| (ft.width + 16.0, ft.height + 8.0));

        // Map directional preference to topological DAG edge + arrow endpoint markers.
        let reverse_topo = matches!(
            (is_horizontal, rel.rel_dir),
            (false, C4RelDirection::Up) | (true, C4RelDirection::Left)
        );
        let (dag_from, dag_to, start_marker, end_marker) = if reverse_topo {
            let end_m = if rel.bidirectional {
                EdgeMarker::Arrow
            } else {
                EdgeMarker::None
            };
            (v, u, EdgeMarker::Arrow, end_m)
        } else if matches!(
            rel.rel_dir,
            C4RelDirection::Back | C4RelDirection::BackNeighbor
        ) {
            let end_m = if rel.bidirectional {
                EdgeMarker::Arrow
            } else {
                EdgeMarker::None
            };
            (u, v, EdgeMarker::Arrow, end_m)
        } else {
            let start_m = if rel.bidirectional {
                EdgeMarker::Arrow
            } else {
                EdgeMarker::None
            };
            (u, v, start_m, EdgeMarker::Arrow)
        };

        layout_edges.push(LayeredEdgeInput {
            from: dag_from,
            to: dag_to,
            has_label: label_ft.is_some(),
            label_size,
            min_len: 1,
            hidden: rel.hidden,
        });

        prepared_rels.push(PreparedRel {
            from_ep: if reverse_topo { rel.to } else { rel.from },
            to_ep: if reverse_topo { rel.from } else { rel.to },
            start_marker,
            end_marker,
            label_ft,
            dashed: rel.style.border_dashed.unwrap_or(false),
            stroke_width: rel.style.stroke_width.unwrap_or(1.35),
            line_color: rel.style.line_color.or(rel.style.border_color),
            text_color: rel.style.text_color.or(rel.style.font_color),
            hidden: rel.hidden,
        });
    }

    // Wrap excessive isolated top-level nodes into tidy rows when no edges connect them.
    let per_row = diagram.shapes_in_row.unwrap_or(4).clamp(1, 8);
    if elements.len() > per_row {
        let mut has_edge = vec![false; elements.len()];
        for e in &layout_edges {
            if e.from < has_edge.len() {
                has_edge[e.from] = true;
            }
            if e.to < has_edge.len() {
                has_edge[e.to] = true;
            }
        }
        let isolated: Vec<usize> = (0..diagram.elements.len())
            .filter(|&i| !has_edge[i] && elements[i].boundary.is_none())
            .collect();
        if isolated.len() > per_row {
            for (idx, &node_i) in isolated.iter().enumerate() {
                if idx >= per_row {
                    let above = isolated[idx - per_row];
                    layout_edges.push(LayeredEdgeInput {
                        from: above,
                        to: node_i,
                        has_label: false,
                        label_size: None,
                        min_len: 1,
                        hidden: true,
                    });
                }
            }
        }
    }

    let layout = sugiyama::layout(&LayeredGraph {
        direction: diagram.direction,
        routing: EdgeRouting::Orthogonal,
        rank_sep_extra: 28.0,
        node_sep_extra: 18.0,
        nodes: layout_nodes,
        edges: layout_edges,
        subgraphs: layout_subgraphs,
        same_rank_groups: vec![],
    });

    // Optional legend measurement.
    let legend_entries = if diagram.show_legend {
        collect_legend_entries(diagram, &c4_pal)
    } else {
        Vec::new()
    };
    let (legend_rows, legend_w, legend_h) = if legend_entries.is_empty() {
        (Vec::new(), 0.0, 0.0)
    } else {
        measure_legend_box(&legend_entries, layout.width.max(360.0), font_family)
    };
    let legend_gap = if legend_rows.is_empty() { 0.0 } else { 18.0 };

    let diagram_w = layout.width.max(legend_w);
    let diagram_h = layout.height + legend_gap + legend_h;

    let framed = ctx.frame(FrameSpec::engine(
        diagram_w,
        diagram_h,
        diagram.title.as_deref(),
    ));
    let graph_shift_x = (diagram_w - layout.width).max(0.0) * 0.5;
    let mut content_canvas = framed.child(ctx.base(), graph_shift_x, 0.0);

    // 1. Draw boundaries outer-to-inner.
    let b_parents: Vec<Option<usize>> = diagram.boundaries.iter().map(|b| b.parent).collect();
    let b_steps = compute_subgraph_steps(
        diagram.boundaries.len(),
        &layout.ranks,
        elements.iter().map(|e| e.boundary),
        &b_parents,
    );
    let mut b_depths: Vec<(usize, usize)> = (0..diagram.boundaries.len())
        .map(|i| {
            let mut d = 0usize;
            let mut cur = diagram.boundaries[i].parent;
            let mut guard = 0usize;
            while let Some(p) = cur {
                d += 1;
                cur = diagram.boundaries.get(p).and_then(|b| b.parent);
                guard += 1;
                if guard > diagram.boundaries.len() {
                    break;
                }
            }
            (d, i)
        })
        .collect();
    b_depths.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

    for &(depth, b_idx) in &b_depths {
        let b_box = layout.subgraphs[b_idx];
        if !b_box.visible {
            continue;
        }
        let b = &diagram.boundaries[b_idx];
        let fill = b
            .style
            .bg_color
            .unwrap_or_else(|| palette.subgraph_fill(depth));
        let default_stroke = if b.kind == C4BoundaryKind::DeploymentNode {
            c4_pal.deployment_boundary_stroke
        } else {
            c4_pal.boundary_stroke
        };
        let stroke = b.style.border_color.unwrap_or(default_stroke);
        let dashed = b.style.border_dashed.unwrap_or_else(|| b.kind.is_dashed());
        let stroke_w = b
            .style
            .stroke_width
            .unwrap_or(if dashed { 1.15 } else { 1.3 });

        let b_tip = if b.label.trim().is_empty() {
            (!b.id.is_empty()).then(|| b.id.clone())
        } else {
            Some(b.label.clone())
        };
        ctx.chrome.with_item(
            &mut content_canvas,
            ItemInteraction {
                step: Some(b_steps[b_idx]),
                link: b.link.as_ref(),
                fallback_tooltip: b_tip.as_deref(),
                ..Default::default()
            },
            |cc, _| {
                cc.rect(Rect {
                    left: b_box.x,
                    top: b_box.y,
                    width: b_box.width,
                    height: b_box.height,
                    rx: Some(if b.kind == C4BoundaryKind::DeploymentNode {
                        4.0
                    } else {
                        8.0
                    }),
                    ry: Some(if b.kind == C4BoundaryKind::DeploymentNode {
                        4.0
                    } else {
                        8.0
                    }),
                    fill: Some(fill.into()),
                    color: Some(stroke),
                    stroke_width: Some(stroke_w),
                    stroke_dash_array: dashed.then(|| "6,4".to_string()),
                    ..Default::default()
                });

                let (ref title_ft, ref sub_ft) = boundary_headers[b_idx];
                let title_color = b
                    .style
                    .font_color
                    .unwrap_or_else(|| ensure_readable_text(fill, palette.fg));
                let sub_color = ensure_readable_text(fill, mix_color(fill, title_color, 0.72));

                let header_w = title_ft.width.max(sub_ft.as_ref().map_or(0.0, |s| s.width));
                let ty = b_box.y + 8.0 + title_ft.height * 0.5;
                let header_h_span =
                    title_ft.height + sub_ft.as_ref().map_or(0.0, |s| 2.0 + s.height);
                let title_intersects = |tx0: f32, tx1: f32| -> bool {
                    let ry0 = b_box.y + 4.0;
                    let ry1 = b_box.y + 10.0 + header_h_span;
                    layout.edges.iter().any(|re| {
                        re.waypoints
                            .windows(2)
                            .any(|w| segment_intersects_rect(w[0], w[1], tx0, ry0, tx1, ry1))
                    })
                };
                let cx = b_box.x + b_box.width * 0.5;
                let (tx, anchor) = if !title_intersects(b_box.x + 8.0, b_box.x + 14.0 + header_w) {
                    (b_box.x + 12.0, "start")
                } else if !title_intersects(cx - header_w * 0.5 - 4.0, cx + header_w * 0.5 + 4.0) {
                    (cx, "middle")
                } else if !title_intersects(
                    b_box.x + b_box.width - 14.0 - header_w,
                    b_box.x + b_box.width - 8.0,
                ) {
                    (b_box.x + b_box.width - 12.0, "end")
                } else {
                    (b_box.x + 12.0, "start")
                };

                draw_multiline_text_styled(
                    cc,
                    tx,
                    ty,
                    title_ft,
                    font_family,
                    BOUNDARY_TITLE_SIZE,
                    title_color,
                    anchor,
                    true,
                    false,
                );
                if let Some(sub) = sub_ft {
                    let sy = b_box.y + 8.0 + title_ft.height + 2.0 + sub.height * 0.5;
                    draw_multiline_text_styled(
                        cc,
                        tx,
                        sy,
                        sub,
                        font_family,
                        BOUNDARY_SUB_SIZE,
                        sub_color,
                        anchor,
                        false,
                        false,
                    );
                }
            },
        );
    }

    // 2. Draw edge paths & arrowheads (collecting label pills for top pass).
    let mut deferred_labels = Vec::new();
    for (rel_idx, pr) in prepared_rels.iter().enumerate() {
        if pr.hidden {
            continue;
        }
        let routed = &layout.edges[rel_idx];
        if routed.waypoints.len() < 2 {
            continue;
        }
        let rel_step = layout
            .ranks
            .get(resolve_ep(pr.from_ep))
            .copied()
            .unwrap_or(0)
            .max(layout.ranks.get(resolve_ep(pr.to_ep)).copied().unwrap_or(0));
        let rel_tip = pr
            .label_ft
            .as_ref()
            .map(plain_formatted_text)
            .filter(|s| !s.is_empty());

        let mut pts = routed.waypoints.clone();
        if !routed.self_loop {
            let end_of = |ep: C4Endpoint| -> EdgeEnd {
                match ep {
                    C4Endpoint::Element(u) => {
                        let pos = layout.nodes[u];
                        let card = &cards[u];
                        EdgeEnd::Shape {
                            shape: to_draw_shape(card.shape),
                            cx: pos.cx,
                            cy: pos.cy,
                            w: card.width,
                            h: card.height,
                        }
                    }
                    C4Endpoint::Boundary(b_idx) => {
                        let b = layout.subgraphs[b_idx];
                        EdgeEnd::Box {
                            x: b.x,
                            y: b.y,
                            w: b.width,
                            h: b.height,
                        }
                    }
                }
            };
            attach_edge_ends(
                &mut pts,
                EdgeRouting::Orthogonal,
                end_of(pr.from_ep),
                end_of(pr.to_ep),
                is_horizontal,
            );
        }

        let stroke_color = pr.line_color.unwrap_or(c4_pal.edge_stroke);
        let dash = pr.dashed.then(|| "6,4".to_string());
        let (d, mid, start_dir, end_dir) = build_routed_path(&pts, EdgeRouting::Orthogonal);

        ctx.chrome.with_item(
            &mut content_canvas,
            ItemInteraction {
                step: Some(rel_step),
                fallback_tooltip: rel_tip.as_deref(),
                ..Default::default()
            },
            |cc, _| {
                cc.raw_path(RawPath {
                    d,
                    fill: None,
                    stroke: Some(stroke_color),
                    stroke_width: pr.stroke_width,
                    stroke_dash_array: dash,
                    stroke_linecap: Some("round"),
                    stroke_linejoin: Some("round"),
                    ..Default::default()
                });

                draw_edge_marker(
                    cc,
                    pr.start_marker,
                    pts[0],
                    (-start_dir.0, -start_dir.1),
                    stroke_color,
                    palette.opaque_bg,
                    pr.stroke_width,
                );
                draw_edge_marker(
                    cc,
                    pr.end_marker,
                    *pts.last().unwrap(),
                    end_dir,
                    stroke_color,
                    palette.opaque_bg,
                    pr.stroke_width,
                );
            },
        );

        if let Some(ref ft) = pr.label_ft {
            let txt_color = pr
                .text_color
                .map(|c| ensure_readable_text(palette.edge_label_bg, c))
                .unwrap_or(c4_pal.edge_text);
            deferred_labels.push((mid, ft.clone(), txt_color, rel_step, rel_tip));
        }
    }

    // 3. Draw C4 element cards on top of edge paths.
    for (u, el) in elements.iter().enumerate() {
        if el.id.starts_with("__c4_anchor_") {
            continue;
        }
        let pos = layout.nodes[u];
        let card = &cards[u];
        let base_colors = c4_pal.for_element(el.kind);
        let fill = el.style.bg_color.unwrap_or(base_colors.fill);
        let stroke = el.style.border_color.unwrap_or(base_colors.stroke);
        let dashed = el.style.border_dashed.unwrap_or(base_colors.dashed);
        let stroke_w = el.style.stroke_width.unwrap_or(1.25);
        let title_color = el
            .style
            .font_color
            .unwrap_or_else(|| ensure_readable_text(fill, base_colors.title));
        let sub_color = el
            .style
            .font_color
            .map(|c| ensure_readable_text(fill, mix_color(fill, c, 0.78)))
            .unwrap_or_else(|| ensure_readable_text(fill, mix_color(fill, title_color, 0.78)));

        let step = layout.ranks.get(u).copied().unwrap_or(0);
        let mut el_tip = if el.label.trim().is_empty() {
            el.id.clone()
        } else {
            plain_formatted_text(&card.title_ft)
        };
        if let Some(ref tech) = el.technology
            && !tech.trim().is_empty()
        {
            el_tip.push_str(&format!(" [{}]", tech.trim()));
        }
        if let Some(ref desc) = el.description
            && !desc.trim().is_empty()
        {
            el_tip.push_str(&format!(": {}", desc.trim()));
        }
        ctx.chrome.with_item(
            &mut content_canvas,
            ItemInteraction {
                step: Some(step),
                link: el.link.as_ref(),
                fallback_tooltip: Some(&el_tip),
                ..Default::default()
            },
            |cc, _| {
                draw_c4_card(
                    cc,
                    card,
                    pos.cx,
                    pos.cy,
                    fill,
                    stroke,
                    stroke_w,
                    dashed,
                    el.style.shadowing,
                    title_color,
                    sub_color,
                    font_family,
                );
            },
        );
    }

    // 4. Draw pill-backed edge labels on top so labels stay clear and legible.
    for (mid, ft, txt_color, rel_step, rel_tip) in deferred_labels {
        ctx.chrome.with_item(
            &mut content_canvas,
            ItemInteraction {
                step: Some(rel_step),
                fallback_tooltip: rel_tip.as_deref(),
                ..Default::default()
            },
            |cc, _| {
                draw_edge_label(
                    cc,
                    mid,
                    &ft,
                    palette,
                    txt_color,
                    font_family,
                    EDGE_FONT_SIZE,
                );
            },
        );
    }

    // 5. Optional legend at bottom.
    if !legend_rows.is_empty() {
        let max_rank = layout.ranks.iter().copied().max().unwrap_or(0);
        ctx.chrome.with_item(
            &mut content_canvas,
            ItemInteraction {
                step: Some(max_rank),
                ..Default::default()
            },
            |cc, _| {
                let lx = ((layout.width - legend_w) * 0.5).max(0.0);
                let ly = layout.height + legend_gap - 12.0;
                draw_legend_box(
                    cc,
                    &legend_entries,
                    &legend_rows,
                    lx,
                    ly,
                    legend_w,
                    legend_h,
                    palette,
                    font_family,
                );
            },
        );
    }

    Ok((framed.canvas, framed.out_w, framed.out_h))
}
