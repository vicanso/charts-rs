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

//! Shared compound flowchart and declarative container intermediate
//! representation and pure-SVG engine.

use std::collections::HashMap;
#[cfg(feature = "d2")]
use std::collections::HashSet;

use super::super::canvas::Canvas;
#[cfg(feature = "d2")]
use super::super::color::{Color, mix_color};
#[cfg(feature = "d2")]
use super::super::component::{Line, Polygon};
use super::super::component::{RawPath, Rect};
use super::super::error::{Error, Result};
#[cfg(feature = "d2")]
use super::super::util::Box as MarginBox;
use super::super::util::Point;
use super::draw::{
    EdgeEnd, EdgeMarker, NodeShape, attach_edge_ends, build_routed_path, draw_edge_label,
    draw_edge_marker,
};
#[cfg(any(feature = "mermaid", feature = "plantuml"))]
use super::draw::{EdgeStroke, draw_node};
#[cfg(feature = "d2")]
use super::draw::{
    ShapeDecorations, apply_opacity, draw_card_header_band, draw_cardinality_label,
    draw_decorated_shape,
};
use super::layout::{
    EdgeRouting, LayeredEdgeInput, LayeredGraph, LayeredNodeInput, LayeredSubgraphInput,
    LayoutDirection as Direction, RoutedEdge, sugiyama,
};
#[cfg(feature = "d2")]
use super::layout::{LayeredLayout, NoteSide};
#[cfg(any(feature = "mermaid", feature = "plantuml"))]
use super::plain_formatted_text;
#[cfg(feature = "d2")]
use super::style::DiagramPalette;
#[cfg(any(feature = "mermaid", feature = "plantuml"))]
use super::style::EDGE_THICK_STROKE_WIDTH;
use super::style::{
    EDGE_STROKE_WIDTH, NODE_STROKE_WIDTH, SUBGRAPH_RADIUS, SUBGRAPH_STROKE_WIDTH, StyleProps,
    ensure_readable_text,
};
use super::text::FormattedText;
#[cfg(feature = "d2")]
use super::text::{
    FormattedLine, RichTextMode, RichTextStyle, draw_multiline_text_styled,
    format_and_measure_rich, measure_text_advance_approx,
};
#[cfg(any(feature = "mermaid", feature = "plantuml"))]
use super::text::{draw_multiline_text, format_and_measure};
use super::{
    ClickLink, DiagramRenderContext, FrameSpec, ItemInteraction, TooltipPlacement,
    compute_subgraph_steps,
};

#[cfg(feature = "d2")]
const D2_BASE_FONT_SIZE: f32 = 14.0;
#[cfg(feature = "d2")]
const D2_EDGE_FONT_SIZE: f32 = 12.0;
#[cfg(feature = "d2")]
const D2_CONTAINER_FONT_SIZE: f32 = 12.5;
#[cfg(feature = "d2")]
const D2_CODE_FONT_SIZE: f32 = 12.0;
#[cfg(feature = "d2")]
const TABLE_HEADER_H: f32 = 30.0;
#[cfg(feature = "d2")]
const TABLE_ROW_H: f32 = 24.0;
#[cfg(feature = "d2")]
const CLASS_ROW_H: f32 = 20.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum CompoundPreset {
    #[default]
    Flowchart,
    #[cfg(feature = "d2")]
    Declarative,
}

#[cfg(feature = "d2")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BannerPos {
    TopLeft,
    TopCenter,
    TopRight,
    CenterLeft,
    CenterRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

#[cfg(feature = "d2")]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum NodePlacement {
    #[default]
    InGraph,
    Banner(BannerPos),
    NearNode(String),
}

#[cfg(feature = "d2")]
#[derive(Clone, Debug)]
pub(crate) struct SqlColumnSpec {
    pub(crate) name: String,
    pub(crate) col_type: String,
    pub(crate) badges: Vec<&'static str>,
    pub(crate) fill: Option<Color>,
}

#[cfg(feature = "d2")]
#[derive(Clone, Debug)]
pub(crate) struct ClassMemberSpec {
    pub(crate) name: String,
    pub(crate) text: String,
}

#[cfg(feature = "d2")]
#[derive(Clone, Debug, Default)]
pub(crate) enum NodeBody {
    #[default]
    Text,
    CodeBlock,
    ImageCard,
    SqlTable {
        columns: Vec<SqlColumnSpec>,
    },
    ClassCard {
        fields: Vec<ClassMemberSpec>,
        methods: Vec<ClassMemberSpec>,
    },
}

#[derive(Clone, Debug, Default)]
pub(crate) struct FcNode {
    pub(crate) id: String,
    pub(crate) label: Option<String>,
    pub(crate) shape: Option<NodeShape>,
    pub(crate) subgraph: Option<usize>,
    #[cfg_attr(not(any(feature = "mermaid", feature = "plantuml")), allow(dead_code))]
    pub(crate) classes: Vec<String>,
    pub(crate) inline_style: StyleProps,
    #[cfg(feature = "d2")]
    pub(crate) body: NodeBody,
    #[cfg(feature = "d2")]
    pub(crate) rich_mode: RichTextMode,
    #[cfg(feature = "d2")]
    pub(crate) rich_style: RichTextStyle,
    #[cfg(feature = "d2")]
    pub(crate) decorations: ShapeDecorations,
    #[cfg(feature = "d2")]
    pub(crate) placement: NodePlacement,
    #[cfg(feature = "d2")]
    pub(crate) explicit_width: Option<f32>,
    #[cfg(feature = "d2")]
    pub(crate) explicit_height: Option<f32>,
    #[cfg(feature = "d2")]
    pub(crate) tooltip: Option<String>,
    #[cfg(feature = "d2")]
    pub(crate) link: Option<ClickLink>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Endpoint {
    Node(usize),
    Subgraph(usize),
    #[cfg(feature = "d2")]
    NodeMember(usize, String),
}

impl Endpoint {
    fn node_idx(&self) -> Option<usize> {
        match *self {
            Self::Node(u) => Some(u),
            #[cfg(feature = "d2")]
            Self::NodeMember(u, _) => Some(u),
            Self::Subgraph(_) => None,
        }
    }

    #[cfg(feature = "d2")]
    fn member_name(&self) -> Option<&str> {
        match *self {
            Self::NodeMember(_, ref m) => Some(m.as_str()),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct FcEdge {
    pub(crate) from: Endpoint,
    pub(crate) to: Endpoint,
    #[cfg(any(feature = "mermaid", feature = "plantuml"))]
    pub(crate) stroke: EdgeStroke,
    pub(crate) start_marker: EdgeMarker,
    pub(crate) end_marker: EdgeMarker,
    pub(crate) label: Option<String>,
    pub(crate) min_len: usize,
    #[cfg(feature = "d2")]
    pub(crate) inline_style: StyleProps,
    #[cfg(feature = "d2")]
    pub(crate) rich_style: RichTextStyle,
    #[cfg(feature = "d2")]
    pub(crate) opacity: Option<f32>,
    #[cfg(feature = "d2")]
    pub(crate) source_label: Option<String>,
    #[cfg(feature = "d2")]
    pub(crate) target_label: Option<String>,
    #[cfg(feature = "d2")]
    pub(crate) backward_rank: bool,
}

impl Default for FcEdge {
    fn default() -> Self {
        Self {
            from: Endpoint::Node(0),
            to: Endpoint::Node(0),
            #[cfg(any(feature = "mermaid", feature = "plantuml"))]
            stroke: EdgeStroke::Solid,
            start_marker: EdgeMarker::None,
            end_marker: EdgeMarker::None,
            label: None,
            min_len: 1,
            #[cfg(feature = "d2")]
            inline_style: StyleProps::default(),
            #[cfg(feature = "d2")]
            rich_style: RichTextStyle::default(),
            #[cfg(feature = "d2")]
            opacity: None,
            #[cfg(feature = "d2")]
            source_label: None,
            #[cfg(feature = "d2")]
            target_label: None,
            #[cfg(feature = "d2")]
            backward_rank: false,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct FcSubgraph {
    #[cfg_attr(not(any(feature = "mermaid", feature = "d2")), allow(dead_code))]
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) parent: Option<usize>,
    pub(crate) inline_style: StyleProps,
    pub(crate) direction: Option<Direction>,
    #[cfg(feature = "d2")]
    pub(crate) rich_style: RichTextStyle,
    #[cfg(feature = "d2")]
    pub(crate) decorations: ShapeDecorations,
    #[cfg(feature = "d2")]
    pub(crate) explicit_width: Option<f32>,
    #[cfg(feature = "d2")]
    pub(crate) explicit_height: Option<f32>,
    #[cfg(feature = "d2")]
    pub(crate) tooltip: Option<String>,
    #[cfg(feature = "d2")]
    pub(crate) link: Option<ClickLink>,
}

#[derive(Default)]
pub(crate) struct ParsedFlowchart {
    pub(crate) title: Option<String>,
    pub(crate) direction: Direction,
    pub(crate) nodes: Vec<FcNode>,
    #[cfg_attr(
        not(any(feature = "mermaid", feature = "plantuml", feature = "d2")),
        allow(dead_code)
    )]
    pub(crate) node_map: HashMap<String, usize>,
    pub(crate) edges: Vec<FcEdge>,
    pub(crate) subgraphs: Vec<FcSubgraph>,
    #[cfg_attr(not(any(feature = "mermaid", feature = "plantuml")), allow(dead_code))]
    pub(crate) subgraph_map: HashMap<String, usize>,
    #[cfg_attr(not(any(feature = "mermaid", feature = "plantuml")), allow(dead_code))]
    pub(crate) class_defs: HashMap<String, StyleProps>,
    #[cfg_attr(not(any(feature = "mermaid", feature = "plantuml")), allow(dead_code))]
    pub(crate) link_styles: Vec<(Option<usize>, StyleProps)>, // None => default
    #[cfg_attr(not(any(feature = "mermaid", feature = "plantuml")), allow(dead_code))]
    pub(crate) links: HashMap<String, ClickLink>,
}

/// Options controlling compound flowchart & declarative graph layout and rendering.
#[derive(Clone, Debug)]
pub(crate) struct FlowchartOptions {
    #[cfg(any(feature = "mermaid", feature = "plantuml"))]
    pub(crate) font_size: Option<f32>,
    pub(crate) routing: EdgeRouting,
    pub(crate) node_spacing: Option<f32>,
    pub(crate) rank_spacing: Option<f32>,
    pub(crate) preset: CompoundPreset,
}

impl Default for FlowchartOptions {
    fn default() -> Self {
        Self {
            #[cfg(any(feature = "mermaid", feature = "plantuml"))]
            font_size: None,
            routing: EdgeRouting::Orthogonal,
            node_spacing: None,
            rank_spacing: None,
            preset: CompoundPreset::Flowchart,
        }
    }
}

#[cfg(any(feature = "mermaid", feature = "plantuml"))]
fn node_box_size(shape: NodeShape, label: &FormattedText) -> (f32, f32) {
    let text_w = label.width.max(16.0);
    let text_h = label.height.max(18.0);
    match shape {
        NodeShape::Diamond => (
            (text_w * 1.55 + 32.0).max(56.0),
            (text_h * 1.55 + 28.0).max(52.0),
        ),
        NodeShape::Circle | NodeShape::DoubleCircle => {
            let side = text_w.max(text_h)
                + 26.0
                + if shape == NodeShape::DoubleCircle {
                    10.0
                } else {
                    0.0
                };
            let side = side.max(46.0);
            (side, side)
        }
        NodeShape::SmallCircle => (20.0, 20.0),
        NodeShape::FramedCircle => (24.0, 24.0),
        #[cfg(feature = "mermaid")]
        NodeShape::Triangle => (
            (text_w * 2.0 + 36.0).max(76.0),
            (text_h * 1.8 + 36.0).max(60.0),
        ),
        NodeShape::Doc => ((text_w + 30.0).max(62.0), (text_h + 28.0).max(46.0)),
        NodeShape::Docs => ((text_w + 38.0).max(70.0), (text_h + 34.0).max(52.0)),
        NodeShape::Delay => ((text_w + 36.0).max(66.0), (text_h + 20.0).max(38.0)),
        NodeShape::Flag => ((text_w + 42.0).max(74.0), (text_h + 20.0).max(38.0)),
        #[cfg(any(feature = "mermaid", feature = "d2"))]
        NodeShape::TextOnly => ((text_w + 12.0).max(24.0), (text_h + 10.0).max(24.0)),
        NodeShape::Hexagon => ((text_w + 42.0).max(72.0), (text_h + 22.0).max(40.0)),
        NodeShape::Cylinder => ((text_w + 30.0).max(60.0), (text_h + 32.0).max(48.0)),
        NodeShape::Subroutine => ((text_w + 38.0).max(68.0), (text_h + 20.0).max(38.0)),
        NodeShape::Parallelogram | NodeShape::Trapezoid => {
            ((text_w + 40.0).max(70.0), (text_h + 20.0).max(38.0))
        }
        #[cfg(feature = "mermaid")]
        NodeShape::ParallelogramAlt | NodeShape::TrapezoidAlt => {
            ((text_w + 40.0).max(70.0), (text_h + 20.0).max(38.0))
        }
        #[cfg(feature = "mermaid")]
        NodeShape::Asymmetric => ((text_w + 38.0).max(68.0), (text_h + 20.0).max(38.0)),
        NodeShape::Stadium => ((text_w + 34.0).max(64.0), (text_h + 20.0).max(38.0)),
        NodeShape::Rect | NodeShape::Rounded => {
            ((text_w + 28.0).max(56.0), (text_h + 20.0).max(38.0))
        }
        #[cfg(feature = "d2")]
        NodeShape::Square
        | NodeShape::Page
        | NodeShape::Step
        | NodeShape::Package
        | NodeShape::Queue
        | NodeShape::Callout
        | NodeShape::StoredData
        | NodeShape::Person
        | NodeShape::Oval
        | NodeShape::Cloud => ((text_w + 28.0).max(56.0), (text_h + 20.0).max(38.0)),
    }
}

/// Returns `true` if the line segment `p0 -> p1` intersects the axis-aligned
/// rectangle `[rx0, rx1] x [ry0, ry1]`.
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

fn sg_within(subgraphs: &[FcSubgraph], mut cur: Option<usize>, target: usize) -> bool {
    let mut guard = 0;
    while let Some(idx) = cur {
        if idx == target {
            return true;
        }
        cur = subgraphs.get(idx).and_then(|s| s.parent);
        guard += 1;
        if guard > subgraphs.len() {
            break;
        }
    }
    false
}

fn isolated_subgraph(fc: &ParsedFlowchart, sg_idx: usize) -> bool {
    let side = |ep: &Endpoint| -> Option<bool> {
        match *ep {
            Endpoint::Subgraph(t) if t == sg_idx => None,
            Endpoint::Subgraph(t) => Some(sg_within(&fc.subgraphs, Some(t), sg_idx)),
            _ => Some(sg_within(
                &fc.subgraphs,
                ep.node_idx().and_then(|u| fc.nodes[u].subgraph),
                sg_idx,
            )),
        }
    };
    fc.edges.iter().all(|e| match (side(&e.from), side(&e.to)) {
        (Some(a), Some(b)) => a == b,
        (None, Some(inside)) | (Some(inside), None) => !inside,
        (None, None) => true,
    })
}

fn edge_encloses_endpoint(fc: &ParsedFlowchart, e: &FcEdge) -> bool {
    match (&e.from, &e.to) {
        (Endpoint::Subgraph(c), to) if to.node_idx().is_some() => {
            let u = to.node_idx().unwrap();
            sg_within(&fc.subgraphs, fc.nodes[u].subgraph, *c)
        }
        (from, Endpoint::Subgraph(c)) if from.node_idx().is_some() => {
            let u = from.node_idx().unwrap();
            sg_within(&fc.subgraphs, fc.nodes[u].subgraph, *c)
        }
        (Endpoint::Subgraph(c1), Endpoint::Subgraph(c2)) => {
            c1 != c2
                && (sg_within(&fc.subgraphs, Some(*c2), *c1)
                    || sg_within(&fc.subgraphs, Some(*c1), *c2))
        }
        _ => false,
    }
}

fn place_subgraph_title(
    bx: f32,
    by: f32,
    bw: f32,
    title_ft: &FormattedText,
    routed_edges: &[RoutedEdge],
) -> (f32, f32, &'static str) {
    let ty = by + 10.0 + title_ft.height * 0.5;
    let intersects = |tx_left: f32, tx_right: f32| -> bool {
        let ry0 = ty - title_ft.height * 0.5 - 4.0;
        let ry1 = ty + title_ft.height * 0.5 + 4.0;
        routed_edges.iter().any(|re| {
            re.waypoints
                .windows(2)
                .any(|w| segment_intersects_rect(w[0], w[1], tx_left, ry0, tx_right, ry1))
        })
    };
    let cx = bx + bw * 0.5;
    let half_tw = title_ft.width * 0.5 + 6.0;
    let (tx, anchor) = if !intersects(bx + 6.0, bx + 10.0 + title_ft.width + 6.0) {
        (bx + 10.0, "start")
    } else if !intersects(cx - half_tw, cx + half_tw) {
        (cx, "middle")
    } else if !intersects(bx + bw - 12.0 - title_ft.width - 6.0, bx + bw - 8.0) {
        (bx + bw - 12.0, "end")
    } else {
        (bx + 12.0, "start")
    };
    (tx, ty, anchor)
}

#[cfg(feature = "d2")]
struct MeasuredSqlTable {
    title_ft: FormattedText,
    col_name_w: f32,
    col_type_w: f32,
    row_ys: HashMap<String, f32>,
}

#[cfg(feature = "d2")]
struct MeasuredClassBox {
    title_ft: FormattedText,
    header_h: f32,
    fields_h: f32,
    row_ys: HashMap<String, f32>,
}

#[cfg(feature = "d2")]
enum MeasuredBody {
    Standard {
        ft: FormattedText,
        font_family: String,
        font_size: f32,
    },
    SqlTable(MeasuredSqlTable),
    ClassBox(MeasuredClassBox),
}

#[cfg(feature = "d2")]
struct MeasuredNode {
    width: f32,
    height: f32,
    body: MeasuredBody,
}

#[cfg(feature = "d2")]
fn declarative_shape_size(shape: NodeShape, body: &NodeBody, tw: f32, th: f32) -> (f32, f32) {
    match body {
        NodeBody::CodeBlock => ((tw + 32.0).max(96.0), (th + 22.0).max(42.0)),
        NodeBody::ImageCard => ((tw + 32.0).max(76.0), (th + 46.0).max(66.0)),
        _ => match shape {
            NodeShape::Rect => ((tw + 28.0).max(60.0), (th + 20.0).max(38.0)),
            NodeShape::Square => {
                let side = (tw + 28.0).max(th + 24.0).max(52.0);
                (side, side)
            }
            NodeShape::Circle => {
                let side = (tw.max(th) + 28.0).max(52.0);
                (side, side)
            }
            NodeShape::Oval => ((tw * 1.35 + 28.0).max(74.0), (th * 1.45 + 24.0).max(44.0)),
            NodeShape::Diamond => ((tw * 1.55 + 34.0).max(68.0), (th * 1.55 + 30.0).max(56.0)),
            NodeShape::Hexagon => ((tw + 44.0).max(74.0), (th + 22.0).max(40.0)),
            NodeShape::Parallelogram => ((tw + 42.0).max(72.0), (th + 20.0).max(38.0)),
            NodeShape::Doc => ((tw + 30.0).max(66.0), (th + 28.0).max(46.0)),
            NodeShape::Page => ((tw + 34.0).max(68.0), (th + 24.0).max(46.0)),
            NodeShape::Cylinder => ((tw + 30.0).max(64.0), (th + 34.0).max(50.0)),
            NodeShape::Queue | NodeShape::StoredData => {
                ((tw + 46.0).max(80.0), (th + 22.0).max(42.0))
            }
            NodeShape::Package => ((tw + 32.0).max(74.0), (th + 34.0).max(52.0)),
            NodeShape::Step => ((tw + 48.0).max(82.0), (th + 22.0).max(40.0)),
            NodeShape::Callout => ((tw + 30.0).max(72.0), (th + 32.0).max(52.0)),
            NodeShape::Person => ((tw + 36.0).max(74.0), (th + 52.0).max(70.0)),
            NodeShape::Cloud => ((tw * 1.35 + 48.0).max(98.0), (th * 1.55 + 38.0).max(64.0)),
            NodeShape::TextOnly => ((tw + 10.0).max(20.0), (th + 8.0).max(20.0)),
            #[cfg(any(feature = "mermaid", feature = "plantuml", feature = "c4"))]
            _ => ((tw + 28.0).max(60.0), (th + 20.0).max(38.0)),
        },
    }
}

#[cfg(feature = "d2")]
fn measure_declarative_node(node: &FcNode, default_font: &str) -> MeasuredNode {
    let font_size = node.rich_style.font_size().unwrap_or(match node.body {
        NodeBody::CodeBlock => D2_CODE_FONT_SIZE,
        _ => D2_BASE_FONT_SIZE,
    });
    let eff_font = if node.rich_style.mono_font
        || matches!(node.body, NodeBody::CodeBlock)
        || node.rich_mode == RichTextMode::CodePreformatted
    {
        "monospace"
    } else {
        default_font
    };
    let display_label = node.label.as_deref().unwrap_or(&node.id);

    match &node.body {
        NodeBody::SqlTable { columns } => {
            let title_style = RichTextStyle {
                bold: Some(true),
                ..node.rich_style
            };
            let title_ft = format_and_measure_rich(
                display_label,
                RichTextMode::PlainLiteral,
                title_style,
                default_font,
                13.5,
            );
            let mut max_name_w = 0.0_f32;
            let mut max_type_w = 0.0_f32;
            let mut max_key_w = 0.0_f32;
            for col in columns {
                max_name_w =
                    max_name_w.max(measure_text_advance_approx(default_font, 11.5, &col.name));
                max_type_w = max_type_w.max(measure_text_advance_approx(
                    default_font,
                    11.0,
                    &col.col_type,
                ));
                if !col.badges.is_empty() {
                    let kw = measure_text_advance_approx(default_font, 9.5, &col.badges.join(","))
                        + 10.0;
                    max_key_w = max_key_w.max(kw);
                }
            }
            let pad_x = 12.0;
            let col_gap = 12.0;
            let mut row_w = max_name_w;
            if max_type_w > 0.0 {
                row_w += col_gap + max_type_w;
            }
            if max_key_w > 0.0 {
                row_w += col_gap + max_key_w;
            }
            let mut w = (row_w + pad_x * 2.0).max(title_ft.width + 28.0).max(132.0);
            let mut h = if columns.is_empty() {
                44.0
            } else {
                TABLE_HEADER_H + columns.len() as f32 * TABLE_ROW_H + 4.0
            };
            if let Some(ew) = node.explicit_width {
                w = w.max(ew);
            }
            if let Some(eh) = node.explicit_height {
                h = h.max(eh);
            }
            let mut row_ys = HashMap::new();
            for (i, col) in columns.iter().enumerate() {
                let rel_y = -h * 0.5 + TABLE_HEADER_H + (i as f32 + 0.5) * TABLE_ROW_H;
                row_ys.insert(col.name.clone(), rel_y);
            }
            MeasuredNode {
                width: w,
                height: h,
                body: MeasuredBody::SqlTable(MeasuredSqlTable {
                    title_ft,
                    col_name_w: max_name_w,
                    col_type_w: max_type_w,
                    row_ys,
                }),
            }
        }
        NodeBody::ClassCard { fields, methods } => {
            let title_style = RichTextStyle {
                bold: Some(true),
                ..node.rich_style
            };
            let title_ft = format_and_measure_rich(
                display_label,
                RichTextMode::PlainLiteral,
                title_style,
                default_font,
                13.5,
            );
            let pad_x = 14.0;
            let mut max_w = title_ft.width + pad_x * 2.0;
            for m in fields.iter().chain(methods.iter()) {
                max_w = max_w
                    .max(measure_text_advance_approx(default_font, 11.5, &m.text) + pad_x * 2.0);
            }
            let mut w = max_w.max(120.0);
            let header_h = title_ft.height + 14.0;
            let fields_h = if fields.is_empty() {
                0.0
            } else {
                fields.len() as f32 * CLASS_ROW_H + 10.0
            };
            let methods_h = if methods.is_empty() {
                0.0
            } else {
                methods.len() as f32 * CLASS_ROW_H + 10.0
            };
            let mut h = (header_h + fields_h + methods_h).max(38.0);
            if let Some(ew) = node.explicit_width {
                w = w.max(ew);
            }
            if let Some(eh) = node.explicit_height {
                h = h.max(eh);
            }
            let mut row_ys = HashMap::new();
            let mut insert_member_y = |name: &str, rel_y: f32| {
                row_ys.entry(name.to_string()).or_insert(rel_y);
                let clean = name.trim_start_matches(['+', '-', '#', '~']).trim();
                row_ys.entry(clean.to_string()).or_insert(rel_y);
                if let Some((base, _)) = clean.split_once('(') {
                    row_ys.entry(base.trim().to_string()).or_insert(rel_y);
                }
            };
            for (i, m) in fields.iter().enumerate() {
                let rel_y = -h * 0.5 + header_h + 5.0 + (i as f32 + 0.5) * CLASS_ROW_H;
                insert_member_y(&m.name, rel_y);
            }
            for (i, m) in methods.iter().enumerate() {
                let rel_y = -h * 0.5 + header_h + fields_h + 5.0 + (i as f32 + 0.5) * CLASS_ROW_H;
                insert_member_y(&m.name, rel_y);
            }
            MeasuredNode {
                width: w,
                height: h,
                body: MeasuredBody::ClassBox(MeasuredClassBox {
                    title_ft,
                    header_h,
                    fields_h,
                    row_ys,
                }),
            }
        }
        NodeBody::Text | NodeBody::CodeBlock | NodeBody::ImageCard => {
            let ft = format_and_measure_rich(
                display_label,
                node.rich_mode,
                node.rich_style,
                eff_font,
                font_size,
            );
            let tw = ft.width.max(18.0);
            let th = ft.height.max(18.0);
            let shape = node.shape.unwrap_or(NodeShape::Rect);
            let (mut w, mut h) = declarative_shape_size(shape, &node.body, tw, th);
            if let Some(ew) = node.explicit_width {
                w = w.max(ew);
            }
            if let Some(eh) = node.explicit_height {
                h = h.max(eh);
            }
            MeasuredNode {
                width: w,
                height: h,
                body: MeasuredBody::Standard {
                    ft,
                    font_family: eff_font.to_string(),
                    font_size,
                },
            }
        }
    }
}

#[cfg(feature = "d2")]
fn draw_plain_row_text(
    c: &mut Canvas,
    x: f32,
    y: f32,
    text: String,
    font_family: &str,
    font_size: f32,
    color: Color,
) {
    let width = measure_text_advance_approx(font_family, font_size, &text);
    let ft = FormattedText {
        lines: vec![FormattedLine {
            text,
            bold: false,
            italic: false,
            spans: Vec::new(),
        }],
        width,
        height: 14.0,
        line_height: 15.0,
    };
    draw_multiline_text_styled(
        c,
        x,
        y,
        &ft,
        font_family,
        font_size,
        color,
        "start",
        false,
        false,
    );
}

#[cfg(feature = "d2")]
#[allow(clippy::too_many_arguments)]
fn draw_declarative_node(
    c: &mut Canvas,
    node: &FcNode,
    measured: &MeasuredNode,
    cx: f32,
    cy: f32,
    palette: &DiagramPalette,
    enclosing_bg: Color,
    font_family: &str,
    inline_title: Option<&str>,
) {
    let w = measured.width;
    let h = measured.height;
    let x = cx - w * 0.5;
    let y = cy - h * 0.5;
    let shape = node.shape.unwrap_or(NodeShape::Rect);

    let fill = node.inline_style.fill.unwrap_or_else(|| match node.body {
        NodeBody::CodeBlock => mix_color(palette.opaque_bg, palette.fg, 0.045),
        _ => palette.node_fill,
    });
    let stroke = node.inline_style.stroke.unwrap_or(palette.node_stroke);
    let stroke_w = node.inline_style.stroke_width.unwrap_or(NODE_STROKE_WIDTH);
    let opacity = node.decorations.opacity;

    let text_bg = if shape == NodeShape::TextOnly || fill.is_transparent() {
        enclosing_bg
    } else {
        fill
    };
    let text_color = apply_opacity(
        node.inline_style.color.unwrap_or_else(|| {
            if node.inline_style.fill.is_some() || shape == NodeShape::TextOnly {
                ensure_readable_text(text_bg, palette.text_color)
            } else {
                ensure_readable_text(text_bg, palette.node_text_color)
            }
        }),
        opacity,
    );

    draw_decorated_shape(
        c,
        shape,
        cx,
        cy,
        w,
        h,
        fill,
        stroke,
        stroke_w,
        node.inline_style.stroke_dasharray.clone(),
        &node.decorations,
        inline_title,
    );

    match &measured.body {
        MeasuredBody::SqlTable(tbl) => {
            let columns = match &node.body {
                NodeBody::SqlTable { columns } => columns.as_slice(),
                _ => &[],
            };
            let eff_stroke = apply_opacity(stroke, opacity);
            let hdr_fill = apply_opacity(
                node.inline_style
                    .fill
                    .map(|f| mix_color(f, palette.accent, 0.18))
                    .unwrap_or(palette.header_fill),
                opacity,
            );
            let hdr_text_color = apply_opacity(
                node.inline_style
                    .color
                    .unwrap_or_else(|| ensure_readable_text(hdr_fill, palette.text_color)),
                opacity,
            );
            let rx = node.decorations.border_radius.unwrap_or(4.0);
            draw_card_header_band(
                c,
                x + 0.5,
                y + 0.5,
                (w - 1.0).max(1.0),
                TABLE_HEADER_H,
                rx,
                hdr_fill,
                rx > 1.0,
            );
            c.line(Line {
                color: Some(eff_stroke),
                stroke_width: stroke_w,
                left: x,
                top: y + TABLE_HEADER_H,
                right: x + w,
                bottom: y + TABLE_HEADER_H,
                ..Default::default()
            });
            draw_multiline_text_styled(
                c,
                cx,
                y + TABLE_HEADER_H * 0.5,
                &tbl.title_ft,
                font_family,
                13.5,
                hdr_text_color,
                "middle",
                true,
                node.rich_style.italic.unwrap_or(false),
            );

            let pad_x = 12.0;
            let col_gap = 12.0;
            for (i, col) in columns.iter().enumerate() {
                let row_top = y + TABLE_HEADER_H + i as f32 * TABLE_ROW_H;
                let row_cy = row_top + TABLE_ROW_H * 0.5;
                if let Some(rf) = col.fill {
                    c.rect(Rect {
                        left: x + 1.0,
                        top: row_top,
                        width: (w - 2.0).max(1.0),
                        height: TABLE_ROW_H,
                        fill: Some(apply_opacity(rf, opacity).into()),
                        color: None,
                        ..Default::default()
                    });
                }
                if i > 0 {
                    c.line(Line {
                        color: Some(apply_opacity(mix_color(eff_stroke, fill, 0.55), opacity)),
                        stroke_width: 0.75,
                        left: x,
                        top: row_top,
                        right: x + w,
                        bottom: row_top,
                        ..Default::default()
                    });
                }
                let row_bg = col.fill.unwrap_or(fill);
                let name_color = apply_opacity(
                    node.inline_style
                        .color
                        .unwrap_or_else(|| ensure_readable_text(row_bg, palette.text_color)),
                    opacity,
                );
                let type_color =
                    apply_opacity(ensure_readable_text(row_bg, palette.muted_text), opacity);

                draw_plain_row_text(
                    c,
                    x + pad_x,
                    row_cy,
                    col.name.clone(),
                    font_family,
                    11.5,
                    name_color,
                );
                if !col.col_type.is_empty() {
                    let tx = x + pad_x + tbl.col_name_w + col_gap;
                    draw_plain_row_text(
                        c,
                        tx,
                        row_cy,
                        col.col_type.clone(),
                        font_family,
                        11.0,
                        type_color,
                    );
                }
                if !col.badges.is_empty() {
                    let badge_txt = col.badges.join(",");
                    let bw = measure_text_advance_approx(font_family, 9.5, &badge_txt) + 8.0;
                    let bh = 15.0;
                    let bx = x + w - pad_x - bw;
                    let by = row_cy - bh * 0.5;
                    let badge_bg =
                        apply_opacity(mix_color(palette.opaque_bg, palette.accent, 0.20), opacity);
                    let badge_fg =
                        apply_opacity(ensure_readable_text(badge_bg, palette.text_color), opacity);
                    c.rect(Rect {
                        left: bx,
                        top: by,
                        width: bw,
                        height: bh,
                        rx: Some(3.0),
                        ry: Some(3.0),
                        fill: Some(badge_bg.into()),
                        color: Some(eff_stroke),
                        stroke_width: Some(0.6),
                        ..Default::default()
                    });
                    let bft = FormattedText {
                        lines: vec![FormattedLine {
                            text: badge_txt,
                            bold: true,
                            italic: false,
                            spans: Vec::new(),
                        }],
                        width: bw - 8.0,
                        height: 12.0,
                        line_height: 12.0,
                    };
                    draw_multiline_text_styled(
                        c,
                        bx + bw * 0.5,
                        row_cy,
                        &bft,
                        font_family,
                        9.5,
                        badge_fg,
                        "middle",
                        true,
                        false,
                    );
                    let _ = tbl.col_type_w;
                }
            }
        }
        MeasuredBody::ClassBox(cls) => {
            let (fields, methods) = match &node.body {
                NodeBody::ClassCard { fields, methods } => (fields.as_slice(), methods.as_slice()),
                _ => (&[][..], &[][..]),
            };
            let eff_stroke = apply_opacity(stroke, opacity);
            let hdr_fill = apply_opacity(
                node.inline_style
                    .fill
                    .map(|f| mix_color(f, palette.accent, 0.16))
                    .unwrap_or(palette.header_fill),
                opacity,
            );
            let hdr_text_color = apply_opacity(
                node.inline_style
                    .color
                    .unwrap_or_else(|| ensure_readable_text(hdr_fill, palette.text_color)),
                opacity,
            );
            let rx = node.decorations.border_radius.unwrap_or(4.0);
            draw_card_header_band(
                c,
                x + 0.5,
                y + 0.5,
                (w - 1.0).max(1.0),
                cls.header_h,
                rx,
                hdr_fill,
                rx > 1.0 && (!fields.is_empty() || !methods.is_empty()),
            );
            draw_multiline_text_styled(
                c,
                cx,
                y + cls.header_h * 0.5,
                &cls.title_ft,
                font_family,
                13.5,
                hdr_text_color,
                "middle",
                true,
                node.rich_style.italic.unwrap_or(false),
            );
            let pad_x = 12.0;
            let mut cursor_y = y + cls.header_h;
            for members in [fields, methods] {
                if members.is_empty() {
                    continue;
                }
                c.line(Line {
                    color: Some(eff_stroke),
                    stroke_width: stroke_w,
                    left: x,
                    top: cursor_y,
                    right: x + w,
                    bottom: cursor_y,
                    ..Default::default()
                });
                for (i, m) in members.iter().enumerate() {
                    let row_cy = cursor_y + 5.0 + (i as f32 + 0.5) * CLASS_ROW_H;
                    draw_plain_row_text(
                        c,
                        x + pad_x,
                        row_cy,
                        m.text.clone(),
                        font_family,
                        11.5,
                        text_color,
                    );
                }
                cursor_y += cls.fields_h;
            }
        }
        MeasuredBody::Standard {
            ft,
            font_family: node_ff,
            font_size,
        } => match node.body {
            NodeBody::CodeBlock => {
                let bar_c = apply_opacity(palette.accent, opacity);
                c.rect(Rect {
                    left: x + 1.0,
                    top: y + 4.0,
                    width: 3.5,
                    height: (h - 8.0).max(4.0),
                    rx: Some(1.5),
                    ry: Some(1.5),
                    fill: Some(bar_c.into()),
                    color: None,
                    ..Default::default()
                });
                draw_multiline_text_styled(
                    c,
                    x + 14.0,
                    cy,
                    ft,
                    node_ff,
                    *font_size,
                    text_color,
                    "start",
                    node.rich_style.bold.unwrap_or(false),
                    node.rich_style.italic.unwrap_or(false),
                );
            }
            NodeBody::ImageCard => {
                let icon_w = 24.0;
                let icon_h = 18.0;
                let ix = cx - icon_w * 0.5;
                let iy = y + 9.0;
                let eff_stroke = apply_opacity(stroke, opacity);
                c.rect(Rect {
                    left: ix,
                    top: iy,
                    width: icon_w,
                    height: icon_h,
                    rx: Some(2.0),
                    ry: Some(2.0),
                    fill: None,
                    color: Some(eff_stroke),
                    stroke_width: Some(1.0),
                    ..Default::default()
                });
                let mountain = vec![
                    Point::from((ix + 3.0, iy + icon_h - 3.0)),
                    Point::from((ix + 9.5, iy + 7.0)),
                    Point::from((ix + 14.0, iy + 12.0)),
                    Point::from((ix + 17.5, iy + 8.5)),
                    Point::from((ix + icon_w - 3.0, iy + icon_h - 3.0)),
                ];
                c.polygon(Polygon {
                    points: mountain,
                    fill: Some(apply_opacity(palette.accent, opacity)),
                    color: None,
                    ..Default::default()
                });
                draw_multiline_text_styled(
                    c,
                    cx,
                    y + 34.0 + (h - 38.0) * 0.5,
                    ft,
                    node_ff,
                    *font_size,
                    text_color,
                    "middle",
                    node.rich_style.bold.unwrap_or(false),
                    node.rich_style.italic.unwrap_or(false),
                );
            }
            _ => {
                let text_y = match shape {
                    NodeShape::Cylinder => cy + (h * 0.14).clamp(5.0, 10.0) * 0.3,
                    NodeShape::Package => {
                        let tab_h = 11.0_f32.min(h * 0.28);
                        y + tab_h + (h - tab_h) * 0.5
                    }
                    NodeShape::Callout => {
                        let tail_h = 10.0_f32.min(h * 0.25);
                        y + (h - tail_h) * 0.5
                    }
                    NodeShape::Person => {
                        let head_r = 9.5_f32;
                        let body_top = y + head_r * 2.0 + 7.0;
                        body_top + (y + h - body_top) * 0.5
                    }
                    _ => cy,
                };
                let text_x = match shape {
                    NodeShape::Queue => cx - (w * 0.12).clamp(6.0, 11.0) * 0.35,
                    _ => cx,
                };
                draw_multiline_text_styled(
                    c,
                    text_x,
                    text_y,
                    ft,
                    node_ff,
                    *font_size,
                    text_color,
                    "middle",
                    node.rich_style.bold.unwrap_or(false),
                    node.rich_style.italic.unwrap_or(false),
                );
                if node.rich_style.underline && ft.width > 0.0 {
                    let ul_y = text_y + ft.height * 0.5 + 1.5;
                    c.line(Line {
                        color: Some(text_color),
                        stroke_width: 1.0,
                        left: text_x - ft.width * 0.5,
                        top: ul_y,
                        right: text_x + ft.width * 0.5,
                        bottom: ul_y,
                        ..Default::default()
                    });
                }
            }
        },
    }
}

#[cfg(feature = "d2")]
fn endpoint_display_name<'a>(fc: &'a ParsedFlowchart, ep: &Endpoint) -> &'a str {
    if let Some(u) = ep.node_idx() {
        let n = &fc.nodes[u];
        n.label
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(&n.id)
    } else if let Endpoint::Subgraph(sg_idx) = *ep {
        let s = &fc.subgraphs[sg_idx];
        if !s.title.is_empty() { &s.title } else { &s.id }
    } else {
        ""
    }
}

#[cfg(feature = "d2")]
fn declarative_edge_tooltip(fc: &ParsedFlowchart, e: &FcEdge) -> Option<String> {
    let lbl = e
        .label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    let from = endpoint_display_name(fc, &e.from);
    let to = endpoint_display_name(fc, &e.to);
    if from.is_empty() && to.is_empty() {
        Some(lbl.to_string())
    } else {
        Some(format!("{from} -> {to}: {lbl}"))
    }
}

#[cfg(feature = "d2")]
fn lookup_member_row_y(measured: &MeasuredNode, member: &str) -> Option<f32> {
    let clean = member.trim_start_matches(['+', '-', '#', '~']).trim();
    let base = clean.split('(').next().unwrap_or(clean).trim();
    match &measured.body {
        MeasuredBody::SqlTable(tbl) => tbl
            .row_ys
            .get(member)
            .or_else(|| tbl.row_ys.get(clean))
            .copied(),
        MeasuredBody::ClassBox(cls) => cls
            .row_ys
            .get(member)
            .or_else(|| cls.row_ys.get(clean))
            .or_else(|| cls.row_ys.get(base))
            .copied(),
        MeasuredBody::Standard { .. } => None,
    }
}

#[cfg(feature = "d2")]
fn dedup_collinear_points(pts: &mut Vec<Point>) {
    let mut out: Vec<Point> = Vec::with_capacity(pts.len());
    for &p in pts.iter() {
        if out
            .last()
            .is_some_and(|last| (last.x - p.x).abs() < 0.2 && (last.y - p.y).abs() < 0.2)
        {
            continue;
        }
        if out.len() >= 2 {
            let a = out[out.len() - 2];
            let b = out[out.len() - 1];
            let same_x = (a.x - b.x).abs() < 0.2 && (b.x - p.x).abs() < 0.2;
            let same_y = (a.y - b.y).abs() < 0.2 && (b.y - p.y).abs() < 0.2;
            if (same_x && ((a.y <= b.y && b.y <= p.y) || (a.y >= b.y && b.y >= p.y)))
                || (same_y && ((a.x <= b.x && b.x <= p.x) || (a.x >= b.x && b.x >= p.x)))
            {
                out.pop();
            }
        }
        out.push(p);
    }
    if out.len() >= 2 {
        *pts = out;
    }
}

#[cfg(feature = "d2")]
fn snap_member_endpoint(
    ep: &Endpoint,
    is_start: bool,
    node_to_layout: &[Option<usize>],
    layout: &LayeredLayout,
    measured_nodes: &[MeasuredNode],
    pts: &mut Vec<Point>,
) {
    let (Some(u), Some(col_name)) = (ep.node_idx(), ep.member_name()) else {
        return;
    };
    let Some(l_idx) = node_to_layout[u] else {
        return;
    };
    let Some(rel_y) = lookup_member_row_y(&measured_nodes[u], col_name) else {
        return;
    };
    if pts.len() < 2 {
        return;
    }
    let pos = layout.nodes[l_idx];
    let half_w = measured_nodes[u].width * 0.5;
    let target_y = pos.cy + rel_y;
    let end_idx = if is_start { 0 } else { pts.len() - 1 };
    let pt = pts[end_idx];

    let on_side_border = (pt.x - (pos.cx - half_w))
        .abs()
        .min((pt.x - (pos.cx + half_w)).abs())
        < 2.0;

    if on_side_border {
        let old_y = pt.y;
        pts[end_idx].y = target_y;
        if pts.len() >= 3 {
            let adj_idx = if is_start { 1 } else { pts.len() - 2 };
            let adj = pts[adj_idx];
            if (adj.y - old_y).abs() < 1.5 && (adj.x - pt.x).abs() > 1.5 {
                pts[adj_idx].y = target_y;
            }
        }
        return;
    }

    // TopBottom / BottomTop: exit/enter horizontally from left/right side at `target_y`.
    let other_x = if is_start {
        pts[pts.len() - 1].x
    } else {
        pts[0].x
    };
    let side = if other_x < pos.cx - 2.0 { -1.0 } else { 1.0 };
    let edge_x = pos.cx + side * half_w;
    let stub_x = edge_x + side * 18.0;

    if is_start {
        if pts.len() == 2 {
            let mid_y = (pts[0].y + pts[1].y) * 0.5;
            let end_pt = pts[1];
            *pts = vec![
                Point::from((edge_x, target_y)),
                Point::from((stub_x, target_y)),
                Point::from((stub_x, mid_y)),
                Point::from((end_pt.x, mid_y)),
                end_pt,
            ];
        } else {
            let p0 = pts[0];
            let p1 = pts[1];
            let next_y = p1.y;
            let tail = if (p0.x - p1.x).abs() < 1.5 && (p1.y - pts[2].y).abs() < 1.5 {
                pts[2..].to_vec()
            } else {
                pts[1..].to_vec()
            };
            *pts = vec![
                Point::from((edge_x, target_y)),
                Point::from((stub_x, target_y)),
                Point::from((stub_x, next_y)),
            ];
            pts.extend(tail);
        }
    } else {
        let last = pts.len() - 1;
        if pts.len() == 2 {
            let mid_y = (pts[0].y + pts[1].y) * 0.5;
            let start_pt = pts[0];
            *pts = vec![
                start_pt,
                Point::from((start_pt.x, mid_y)),
                Point::from((stub_x, mid_y)),
                Point::from((stub_x, target_y)),
                Point::from((edge_x, target_y)),
            ];
        } else {
            let p_prev = pts[last - 1];
            let p_last = pts[last];
            let prev_y = p_prev.y;
            if (p_last.x - p_prev.x).abs() < 1.5 && (p_prev.y - pts[last - 2].y).abs() < 1.5 {
                pts.truncate(last - 1);
            } else {
                pts.truncate(last);
            }
            pts.push(Point::from((stub_x, prev_y)));
            pts.push(Point::from((stub_x, target_y)));
            pts.push(Point::from((edge_x, target_y)));
        }
    }
    dedup_collinear_points(pts);
}

#[cfg(feature = "d2")]
fn build_container_member_waypoints(
    fc: &ParsedFlowchart,
    e: &FcEdge,
    node_to_layout: &[Option<usize>],
    layout: &LayeredLayout,
    measured_nodes: &[MeasuredNode],
) -> Option<Vec<Point>> {
    let rect_of = |ep: &Endpoint| -> Option<(f32, f32, f32, f32, Option<f32>)> {
        match *ep {
            Endpoint::Subgraph(sg) => {
                let b = *layout.subgraphs.get(sg)?;
                b.visible.then_some((b.x, b.y, b.width, b.height, None))
            }
            _ => {
                let u = ep.node_idx()?;
                let l_idx = node_to_layout[u]?;
                let pos = layout.nodes[l_idx];
                let m = &measured_nodes[u];
                let row_y = ep
                    .member_name()
                    .and_then(|mem| lookup_member_row_y(m, mem))
                    .map(|ry| pos.cy + ry);
                Some((
                    pos.cx - m.width * 0.5,
                    pos.cy - m.height * 0.5,
                    m.width,
                    m.height,
                    row_y,
                ))
            }
        }
    };

    let (outer_ep, inner_ep, outer_is_from) = match (&e.from, &e.to) {
        (Endpoint::Subgraph(c), to) if to.node_idx().is_some() => (&e.from, &e.to, true),
        (from, Endpoint::Subgraph(c)) if from.node_idx().is_some() => {
            let _ = c;
            (&e.to, &e.from, false)
        }
        (Endpoint::Subgraph(c1), Endpoint::Subgraph(c2)) => {
            if sg_within(&fc.subgraphs, Some(*c2), *c1) {
                (&e.from, &e.to, true)
            } else {
                (&e.to, &e.from, false)
            }
        }
        _ => return None,
    };

    let (ox, oy, ow, oh, _) = rect_of(outer_ep)?;
    let (ix, iy, iw, ih, row_y) = rect_of(inner_ep)?;
    let target_y = row_y.unwrap_or(iy + ih * 0.5);
    let d_left = (ix - ox).max(0.0);
    let d_right = (ox + ow - (ix + iw)).max(0.0);
    let d_bottom = (oy + oh - (iy + ih)).max(0.0);

    let (p_outer, p_inner) =
        if row_y.is_some() || (d_left <= d_bottom && d_right >= 0.0 && d_left <= d_right) {
            if d_left <= d_right {
                (Point::from((ox, target_y)), Point::from((ix, target_y)))
            } else {
                (
                    Point::from((ox + ow, target_y)),
                    Point::from((ix + iw, target_y)),
                )
            }
        } else if d_right < d_bottom {
            (
                Point::from((ox + ow, target_y)),
                Point::from((ix + iw, target_y)),
            )
        } else {
            (
                Point::from((ix + iw * 0.5, oy + oh)),
                Point::from((ix + iw * 0.5, iy + ih)),
            )
        };

    let pts = if outer_is_from {
        vec![p_outer, p_inner]
    } else {
        vec![p_inner, p_outer]
    };
    Some(pts)
}

#[cfg(feature = "d2")]
struct BannerMetrics {
    top_pad: f32,
    bot_pad: f32,
    left_pad: f32,
    right_pad: f32,
    banner_min_w: f32,
    banner_only_h: f32,
}

#[cfg(feature = "d2")]
fn compute_banner_metrics(
    banner_nodes: &[(usize, BannerPos)],
    measured_nodes: &[MeasuredNode],
    has_graph_nodes: bool,
) -> BannerMetrics {
    let mut top_banner_h = 0.0_f32;
    let mut bottom_banner_h = 0.0_f32;
    let mut left_banner_w = 0.0_f32;
    let mut right_banner_w = 0.0_f32;
    let mut any_top = false;
    let mut any_bottom = false;
    let mut left_idxs = Vec::new();
    let mut right_idxs = Vec::new();

    for &(idx, pos) in banner_nodes {
        let m = &measured_nodes[idx];
        match pos {
            BannerPos::TopLeft | BannerPos::TopCenter | BannerPos::TopRight => {
                top_banner_h = top_banner_h.max(m.height);
                any_top = true;
            }
            BannerPos::BottomLeft | BannerPos::BottomCenter | BannerPos::BottomRight => {
                bottom_banner_h = bottom_banner_h.max(m.height);
                any_bottom = true;
            }
            BannerPos::CenterLeft => {
                left_banner_w = left_banner_w.max(m.width);
                left_idxs.push(idx);
            }
            BannerPos::CenterRight => {
                right_banner_w = right_banner_w.max(m.width);
                right_idxs.push(idx);
            }
        }
    }

    let top_pad = if any_top { top_banner_h + 16.0 } else { 0.0 };
    let bot_pad = if any_bottom {
        bottom_banner_h + 16.0
    } else {
        0.0
    };
    let left_pad = if left_idxs.is_empty() {
        0.0
    } else {
        left_banner_w + 20.0
    };
    let right_pad = if right_idxs.is_empty() {
        0.0
    } else {
        right_banner_w + 20.0
    };
    let banner_min_w: f32 = banner_nodes
        .iter()
        .map(|&(idx, _)| measured_nodes[idx].width + 32.0)
        .fold(0.0, f32::max);
    let banner_only_h: f32 = if !has_graph_nodes {
        let mid_h = left_idxs
            .iter()
            .chain(right_idxs.iter())
            .map(|&idx| measured_nodes[idx].height)
            .fold(0.0_f32, f32::max);
        (top_pad + bot_pad + mid_h + 32.0).max(80.0)
    } else {
        0.0
    };

    BannerMetrics {
        top_pad,
        bot_pad,
        left_pad,
        right_pad,
        banner_min_w,
        banner_only_h,
    }
}

#[cfg(feature = "d2")]
pub(crate) fn render_declarative(
    ctx: &DiagramRenderContext<'_>,
    fc: &ParsedFlowchart,
) -> Result<(Canvas, f32, f32)> {
    render(
        ctx,
        fc,
        &FlowchartOptions {
            preset: CompoundPreset::Declarative,
            ..Default::default()
        },
    )
}

#[allow(clippy::too_many_lines)]
pub(crate) fn render(
    ctx: &DiagramRenderContext<'_>,
    fc: &ParsedFlowchart,
    options: &FlowchartOptions,
) -> Result<(Canvas, f32, f32)> {
    let is_declarative = match options.preset {
        #[cfg(feature = "d2")]
        CompoundPreset::Declarative => true,
        CompoundPreset::Flowchart => false,
    };

    if fc.nodes.is_empty() && fc.subgraphs.is_empty() {
        return Err(Error::Params {
            message: "flowchart has no nodes".to_string(),
        });
    }

    let palette = &ctx.palette;
    let font_family = ctx.font_family();
    let routing = options.routing;
    let is_horizontal = matches!(fc.direction, Direction::LeftRight | Direction::RightLeft);

    #[cfg(feature = "d2")]
    let mut referenced_nodes: HashSet<usize> = HashSet::new();
    #[cfg(feature = "d2")]
    let mut banner_nodes: Vec<(usize, BannerPos)> = Vec::new();
    #[cfg_attr(not(feature = "d2"), allow(unused_mut))]
    let mut is_banner = vec![false; fc.nodes.len()];

    #[cfg(feature = "d2")]
    if is_declarative {
        for e in &fc.edges {
            if let Some(u) = e.from.node_idx() {
                referenced_nodes.insert(u);
            }
            if let Some(u) = e.to.node_idx() {
                referenced_nodes.insert(u);
            }
        }
        for n in &fc.nodes {
            if let NodePlacement::NearNode(ref p) = n.placement
                && let Some(&target_idx) = fc.node_map.get(p)
            {
                referenced_nodes.insert(target_idx);
            }
        }
        for (idx, n) in fc.nodes.iter().enumerate() {
            if n.subgraph.is_none()
                && !referenced_nodes.contains(&idx)
                && let NodePlacement::Banner(pos) = n.placement
            {
                banner_nodes.push((idx, pos));
                is_banner[idx] = true;
            }
        }
    }

    // Map in-graph nodes and virtual empty-subgraph anchors into Sugiyama indices
    // without mutating `fc.nodes`.
    let mut node_to_layout: Vec<Option<usize>> = vec![None; fc.nodes.len()];
    let mut layout_to_fc: Vec<Option<usize>> = Vec::with_capacity(fc.nodes.len());
    for idx in 0..fc.nodes.len() {
        if !is_banner[idx] {
            let l_idx = layout_to_fc.len();
            node_to_layout[idx] = Some(l_idx);
            layout_to_fc.push(Some(idx));
        }
    }

    let mut sg_anchor_layout: HashMap<usize, usize> = HashMap::new();
    let mut anchor_dims: Vec<(f32, f32)> = Vec::new();
    for sg_idx in 0..fc.subgraphs.len() {
        let has_member = fc
            .nodes
            .iter()
            .enumerate()
            .any(|(i, n)| !is_banner[i] && n.subgraph == Some(sg_idx))
            || fc.subgraphs.iter().any(|s| s.parent == Some(sg_idx));
        if !has_member {
            let l_idx = layout_to_fc.len();
            layout_to_fc.push(None);
            sg_anchor_layout.insert(sg_idx, l_idx);
            let dim = {
                #[cfg(feature = "d2")]
                if is_declarative {
                    let sg = &fc.subgraphs[sg_idx];
                    (
                        sg.explicit_width.unwrap_or(56.0).max(40.0),
                        sg.explicit_height.unwrap_or(28.0).max(20.0),
                    )
                } else {
                    (40.0, 20.0)
                }
                #[cfg(not(feature = "d2"))]
                {
                    (40.0, 20.0)
                }
            };
            anchor_dims.push(dim);
        }
    }

    // Representative layout node inside each subgraph for edges targeting a subgraph.
    let mut sg_rep_node: HashMap<usize, usize> = sg_anchor_layout.clone();
    for sg_idx in (0..fc.subgraphs.len()).rev() {
        if let Some(u) = fc
            .nodes
            .iter()
            .enumerate()
            .position(|(i, n)| !is_banner[i] && n.subgraph == Some(sg_idx))
        {
            if let Some(l_idx) = node_to_layout[u] {
                sg_rep_node.entry(sg_idx).or_insert(l_idx);
            }
        } else {
            for (child_idx, child) in fc.subgraphs.iter().enumerate() {
                if child.parent == Some(sg_idx)
                    && let Some(&rep) = sg_rep_node.get(&child_idx)
                {
                    sg_rep_node.insert(sg_idx, rep);
                    break;
                }
            }
        }
    }

    // Measure nodes (always using `&fc`).
    #[cfg(any(feature = "mermaid", feature = "plantuml"))]
    let font_size = options.font_size.unwrap_or(14.0_f32);
    #[cfg(any(feature = "mermaid", feature = "plantuml"))]
    let edge_font_size = options
        .font_size
        .map(|s| (s - 2.0).max(8.0))
        .unwrap_or(12.0_f32);
    #[cfg(any(feature = "mermaid", feature = "plantuml"))]
    let sg_font_size = options
        .font_size
        .map(|s| (s - 2.0).max(9.0))
        .unwrap_or(12.0_f32);

    #[cfg(any(feature = "mermaid", feature = "plantuml"))]
    let mut fc_node_labels: Vec<FormattedText> = Vec::new();
    #[cfg(any(feature = "mermaid", feature = "plantuml"))]
    let mut fc_node_sizes: Vec<(f32, f32)> = Vec::new();
    #[cfg(feature = "d2")]
    let mut d2_measured_nodes: Vec<MeasuredNode> = Vec::new();

    if is_declarative {
        #[cfg(feature = "d2")]
        {
            d2_measured_nodes = fc
                .nodes
                .iter()
                .map(|n| measure_declarative_node(n, font_family))
                .collect();
        }
    } else {
        #[cfg(any(feature = "mermaid", feature = "plantuml"))]
        {
            fc_node_labels.reserve(fc.nodes.len());
            fc_node_sizes.reserve(fc.nodes.len());
            for n in &fc.nodes {
                let shape = n.shape.unwrap_or(NodeShape::Rect);
                let text = n.label.as_deref().unwrap_or(&n.id);
                let ft = format_and_measure(text, font_family, font_size);
                let (w, h) = node_box_size(shape, &ft);
                fc_node_labels.push(ft);
                fc_node_sizes.push((w, h));
            }
        }
    }

    let mut layout_nodes = Vec::with_capacity(layout_to_fc.len());
    let mut anchor_cursor = 0usize;
    for (l_idx, fc_opt) in layout_to_fc.iter().enumerate() {
        if let Some(fc_idx) = fc_opt {
            let n = &fc.nodes[*fc_idx];
            let shape = n.shape.unwrap_or(NodeShape::Rect);
            let (w, h, attach_to, center_port, diamond_ports) = if is_declarative {
                #[cfg(feature = "d2")]
                {
                    let m = &d2_measured_nodes[*fc_idx];
                    let attach = if !referenced_nodes.contains(fc_idx)
                        && let NodePlacement::NearNode(ref p) = n.placement
                        && let Some(&target_fc) = fc.node_map.get(p)
                        && target_fc != *fc_idx
                        && fc.nodes[target_fc].subgraph == n.subgraph
                        && let Some(target_l) = node_to_layout[target_fc]
                    {
                        Some((target_l, NoteSide::Right))
                    } else {
                        None
                    };
                    let spread = matches!(
                        n.body,
                        NodeBody::CodeBlock
                            | NodeBody::ImageCard
                            | NodeBody::SqlTable { .. }
                            | NodeBody::ClassCard { .. }
                    ) || shape.spreads_ports_in(is_horizontal);
                    (
                        m.width,
                        m.height,
                        attach,
                        !spread,
                        shape == NodeShape::Diamond,
                    )
                }
                #[cfg(not(feature = "d2"))]
                unreachable!()
            } else {
                #[cfg(any(feature = "mermaid", feature = "plantuml"))]
                {
                    let (w, h) = fc_node_sizes[*fc_idx];
                    (
                        w,
                        h,
                        None,
                        !shape.spreads_ports_in(is_horizontal),
                        shape == NodeShape::Diamond,
                    )
                }
                #[cfg(not(any(feature = "mermaid", feature = "plantuml")))]
                unreachable!()
            };
            layout_nodes.push(LayeredNodeInput {
                width: w,
                height: h,
                subgraph: n.subgraph,
                attach_to,
                center_port,
                diamond_ports,
            });
        } else {
            let (aw, ah) = anchor_dims[anchor_cursor];
            anchor_cursor += 1;
            let sg_idx = sg_anchor_layout
                .iter()
                .find_map(|(&k, &v)| (v == l_idx).then_some(k));
            layout_nodes.push(LayeredNodeInput {
                width: aw,
                height: ah,
                subgraph: sg_idx,
                attach_to: None,
                center_port: true,
                diamond_ports: false,
            });
        }
    }

    // Measure subgraph / container titles.
    let mut sg_labels: Vec<(FormattedText, f32)> = Vec::with_capacity(fc.subgraphs.len());
    let mut layout_subgraphs = Vec::with_capacity(fc.subgraphs.len());
    for (sg_idx, sg) in fc.subgraphs.iter().enumerate() {
        let (ft, title_fs) = if is_declarative {
            #[cfg(feature = "d2")]
            {
                let c_fs = sg.rich_style.font_size().unwrap_or(D2_CONTAINER_FONT_SIZE);
                let title_style = RichTextStyle {
                    bold: Some(sg.rich_style.bold.unwrap_or(true)),
                    ..sg.rich_style
                };
                let ft = format_and_measure_rich(
                    &sg.title,
                    RichTextMode::PlainLiteral,
                    title_style,
                    font_family,
                    c_fs,
                );
                (ft, c_fs)
            }
            #[cfg(not(feature = "d2"))]
            unreachable!()
        } else {
            #[cfg(any(feature = "mermaid", feature = "plantuml"))]
            {
                (
                    format_and_measure(&sg.title, font_family, sg_font_size),
                    sg_font_size,
                )
            }
            #[cfg(not(any(feature = "mermaid", feature = "plantuml")))]
            unreachable!()
        };
        layout_subgraphs.push(LayeredSubgraphInput {
            parent: sg.parent,
            title_width: ft.width,
            title_height: ft.height,
            concurrent_region: false,
            direction: sg.direction.filter(|_| isolated_subgraph(fc, sg_idx)),
        });
        sg_labels.push((ft, title_fs));
    }

    // Build layout edges.
    let resolve_layout_node = |ep: &Endpoint| -> Option<usize> {
        match *ep {
            Endpoint::Subgraph(sg) => sg_rep_node.get(&sg).copied(),
            _ => ep.node_idx().and_then(|u| node_to_layout[u]),
        }
    };

    let mut layout_edges = Vec::with_capacity(fc.edges.len());
    let mut edge_layout_map: Vec<Option<(usize, bool)>> = Vec::with_capacity(fc.edges.len());

    for e in &fc.edges {
        if is_declarative
            && (edge_encloses_endpoint(fc, e)
                || (e.from == e.to && matches!(e.from, Endpoint::Subgraph(_))))
        {
            edge_layout_map.push(None);
            continue;
        }
        let Some(from_l) = resolve_layout_node(&e.from) else {
            edge_layout_map.push(None);
            continue;
        };
        let Some(to_l) = resolve_layout_node(&e.to) else {
            edge_layout_map.push(None);
            continue;
        };

        let swapped = {
            #[cfg(feature = "d2")]
            {
                is_declarative && e.backward_rank
            }
            #[cfg(not(feature = "d2"))]
            {
                false
            }
        };
        let (l_from, l_to) = if swapped {
            (to_l, from_l)
        } else {
            (from_l, to_l)
        };

        let label_size = if is_declarative {
            #[cfg(feature = "d2")]
            {
                e.label.as_deref().filter(|s| !s.is_empty()).map(|lbl| {
                    let e_fs = e.rich_style.font_size().unwrap_or(D2_EDGE_FONT_SIZE);
                    let ft = format_and_measure_rich(
                        lbl,
                        RichTextMode::PlainLiteral,
                        e.rich_style,
                        font_family,
                        e_fs,
                    );
                    (ft.width + 16.0, ft.height + 8.0)
                })
            }
            #[cfg(not(feature = "d2"))]
            None
        } else {
            None
        };

        let hidden = {
            #[cfg(any(feature = "mermaid", feature = "plantuml"))]
            {
                !is_declarative && e.stroke == EdgeStroke::Invisible
            }
            #[cfg(not(any(feature = "mermaid", feature = "plantuml")))]
            {
                false
            }
        };

        let le_idx = layout_edges.len();
        layout_edges.push(LayeredEdgeInput {
            from: l_from,
            to: l_to,
            has_label: if is_declarative {
                label_size.is_some()
            } else {
                e.label.as_ref().is_some_and(|l| !l.is_empty())
            },
            label_size,
            min_len: e.min_len,
            hidden,
        });
        edge_layout_map.push(Some((le_idx, swapped)));
    }

    let rank_sep_extra = if is_declarative {
        options
            .rank_spacing
            .map(|v| (v - 54.0).max(-40.0))
            .unwrap_or(8.0)
    } else {
        options
            .rank_spacing
            .map(|v| (v - 54.0).max(-40.0))
            .unwrap_or(0.0)
    };
    let node_sep_extra = if is_declarative {
        options
            .node_spacing
            .map(|v| (v - 34.0).max(-24.0))
            .unwrap_or(8.0)
    } else {
        options
            .node_spacing
            .map(|v| (v - 34.0).max(-24.0))
            .unwrap_or(0.0)
    };

    let layout_node_subgraphs: Vec<Option<usize>> =
        layout_nodes.iter().map(|n| n.subgraph).collect();
    let has_graph_nodes = !layout_nodes.is_empty();
    let layout = if has_graph_nodes || !is_declarative {
        Some(sugiyama::layout(&LayeredGraph {
            direction: fc.direction,
            routing,
            rank_sep_extra,
            node_sep_extra,
            nodes: layout_nodes,
            edges: layout_edges,
            subgraphs: layout_subgraphs,
            same_rank_groups: vec![],
        }))
    } else {
        None
    };

    #[cfg(feature = "d2")]
    let mut d2_prepared_edges: Vec<Option<(Vec<Point>, bool)>> = vec![None; fc.edges.len()];
    #[cfg(feature = "d2")]
    let (d2_extra_left, d2_extra_right) = if is_declarative && let Some(ref layout) = layout {
        let mut extra_left = 0.0_f32;
        let mut extra_right = 0.0_f32;
        let mut sg_loop_seen = vec![0usize; fc.subgraphs.len()];
        let mut member_loop_seen = vec![0usize; fc.nodes.len()];
        for (edge_idx, e) in fc.edges.iter().enumerate() {
            let lbl_half_w = e
                .label
                .as_deref()
                .filter(|s| !s.is_empty())
                .map(|lbl| {
                    let e_fs = e.rich_style.font_size().unwrap_or(D2_EDGE_FONT_SIZE);
                    format_and_measure_rich(
                        lbl,
                        RichTextMode::PlainLiteral,
                        e.rich_style,
                        font_family,
                        e_fs,
                    )
                    .width
                        * 0.5
                        + 12.0
                })
                .unwrap_or(0.0);

            if let Some((le_idx, swapped)) = edge_layout_map[edge_idx] {
                let routed = &layout.edges[le_idx];
                if routed.waypoints.len() < 2 {
                    continue;
                }
                let mut pts = routed.waypoints.clone();
                if swapped {
                    pts.reverse();
                }
                if routed.self_loop {
                    if (e.from.member_name().is_some() || e.to.member_name().is_some())
                        && let Some(u) = e.from.node_idx()
                        && let Some(l_idx) = node_to_layout[u]
                    {
                        let pos = layout.nodes[l_idx];
                        let m = &d2_measured_nodes[u];
                        let y_from = e
                            .from
                            .member_name()
                            .and_then(|mem| lookup_member_row_y(m, mem))
                            .map(|ry| pos.cy + ry);
                        let y_to =
                            e.to.member_name()
                                .and_then(|mem| lookup_member_row_y(m, mem))
                                .map(|ry| pos.cy + ry);
                        if y_from.is_some() || y_to.is_some() {
                            let mut y0 = y_from.unwrap_or(pos.cy - 10.0);
                            let mut y1 = y_to.unwrap_or(pos.cy + 10.0);
                            if (y0 - y1).abs() < 2.0 {
                                y0 -= 5.0;
                                y1 += 5.0;
                            }
                            let k = member_loop_seen[u];
                            member_loop_seen[u] += 1;
                            let x0 = pos.cx + m.width * 0.5;
                            let x1 = x0 + 28.0 + k as f32 * 26.0;
                            pts = vec![
                                Point::from((x0, y0)),
                                Point::from((x1, y0)),
                                Point::from((x1, y1)),
                                Point::from((x0, y1)),
                            ];
                            extra_right = extra_right.max((x1 + lbl_half_w) - layout.width);
                        }
                    }
                    d2_prepared_edges[edge_idx] = Some((pts, true));
                    continue;
                }

                let end_of = |ep: &Endpoint| -> Option<EdgeEnd> {
                    match *ep {
                        Endpoint::Subgraph(sg) => {
                            let b = layout.subgraphs[sg];
                            Some(EdgeEnd::Box {
                                x: b.x,
                                y: b.y,
                                w: b.width,
                                h: b.height,
                            })
                        }
                        _ => {
                            let u = ep.node_idx()?;
                            let l_idx = node_to_layout[u]?;
                            let pos = layout.nodes[l_idx];
                            let m = &d2_measured_nodes[u];
                            Some(EdgeEnd::Shape {
                                shape: fc.nodes[u].shape.unwrap_or(NodeShape::Rect),
                                cx: pos.cx,
                                cy: pos.cy,
                                w: m.width,
                                h: m.height,
                            })
                        }
                    }
                };
                if let (Some(fe), Some(te)) = (end_of(&e.from), end_of(&e.to)) {
                    attach_edge_ends(&mut pts, routing, fe, te, is_horizontal);
                }
                snap_member_endpoint(
                    &e.from,
                    true,
                    &node_to_layout,
                    layout,
                    &d2_measured_nodes,
                    &mut pts,
                );
                snap_member_endpoint(
                    &e.to,
                    false,
                    &node_to_layout,
                    layout,
                    &d2_measured_nodes,
                    &mut pts,
                );
                for &p in &pts {
                    extra_left = extra_left.max(8.0 - p.x);
                    extra_right = extra_right.max(p.x + 8.0 - layout.width);
                }
                d2_prepared_edges[edge_idx] = Some((pts, false));
            } else if e.from == e.to
                && let Endpoint::Subgraph(sg) = e.from
                && let Some(b) = layout.subgraphs.get(sg).copied().filter(|b| b.visible)
            {
                let k = sg_loop_seen[sg];
                sg_loop_seen[sg] += 1;
                let x0 = b.x + b.width;
                let cy = b.y + b.height * 0.5;
                let dy = (b.height * 0.25).clamp(8.0, 24.0);
                let x1 = x0 + 28.0 + k as f32 * 26.0;
                let pts = vec![
                    Point::from((x0, cy - dy)),
                    Point::from((x1, cy - dy)),
                    Point::from((x1, cy + dy)),
                    Point::from((x0, cy + dy)),
                ];
                extra_right = extra_right.max((x1 + lbl_half_w) - layout.width);
                d2_prepared_edges[edge_idx] = Some((pts, true));
            } else if edge_encloses_endpoint(fc, e)
                && let Some(pts) = build_container_member_waypoints(
                    fc,
                    e,
                    &node_to_layout,
                    layout,
                    &d2_measured_nodes,
                )
            {
                if pts.len() >= 2 {
                    let mid_x = (pts[0].x + pts[1].x) * 0.5;
                    extra_left = extra_left.max(lbl_half_w - mid_x);
                    extra_right = extra_right.max(mid_x + lbl_half_w - layout.width);
                }
                d2_prepared_edges[edge_idx] = Some((pts, false));
            }
        }
        (extra_left, extra_right)
    } else {
        (0.0_f32, 0.0_f32)
    };
    #[cfg(not(feature = "d2"))]
    let (d2_extra_left, d2_extra_right) = (0.0_f32, 0.0_f32);

    #[cfg(feature = "d2")]
    let banner_metrics = if is_declarative {
        compute_banner_metrics(&banner_nodes, &d2_measured_nodes, has_graph_nodes)
    } else {
        BannerMetrics {
            top_pad: 0.0,
            bot_pad: 0.0,
            left_pad: 0.0,
            right_pad: 0.0,
            banner_min_w: 0.0,
            banner_only_h: 0.0,
        }
    };
    #[cfg(not(feature = "d2"))]
    let (top_pad, bot_pad, left_pad, right_pad, banner_min_w, banner_only_h) =
        (0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32);
    #[cfg(feature = "d2")]
    let BannerMetrics {
        top_pad,
        bot_pad,
        left_pad,
        right_pad,
        banner_min_w,
        banner_only_h,
    } = banner_metrics;

    let graph_w = layout.as_ref().map_or(0.0, |l| l.width);
    let graph_h = layout.as_ref().map_or(banner_only_h, |l| l.height);
    let (total_diagram_w, total_diagram_h, graph_shift_x, frame_title) = if is_declarative {
        let eff_left = left_pad + d2_extra_left;
        let eff_right = right_pad + d2_extra_right;
        let w = (graph_w + eff_left + eff_right).max(banner_min_w).max(80.0);
        let h = (graph_h + top_pad + bot_pad).max(60.0);
        let shift = eff_left + ((w - eff_left - eff_right - graph_w).max(0.0) * 0.5);
        (w, h, shift, None)
    } else {
        (graph_w, graph_h, 0.0, fc.title.as_deref())
    };

    let framed = ctx.frame(FrameSpec::engine(
        total_diagram_w,
        total_diagram_h,
        frame_title,
    ));
    let mut content_canvas = framed.child(ctx.base(), graph_shift_x, top_pad);

    if let Some(ref layout) = layout {
        // 1. Subgraph / container boxes (outer-to-inner).
        let mut sg_depths: Vec<(usize, usize)> = (0..fc.subgraphs.len())
            .map(|i| {
                let mut d = 0usize;
                let mut cur = fc.subgraphs[i].parent;
                let mut steps = 0usize;
                while let Some(p) = cur {
                    steps += 1;
                    if steps > fc.subgraphs.len() {
                        break;
                    }
                    d += 1;
                    cur = fc.subgraphs.get(p).and_then(|s| s.parent);
                }
                (d, i)
            })
            .collect();
        sg_depths.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

        let sg_parents: Vec<Option<usize>> = fc.subgraphs.iter().map(|s| s.parent).collect();
        let sg_steps = compute_subgraph_steps(
            fc.subgraphs.len(),
            &layout.ranks,
            layout_node_subgraphs.iter().copied(),
            &sg_parents,
        );

        for &(depth, sg_idx) in &sg_depths {
            let b = layout.subgraphs[sg_idx];
            if !b.visible {
                continue;
            }
            let sg = &fc.subgraphs[sg_idx];
            let (ref title_ft, title_fs) = sg_labels[sg_idx];
            let fill = sg
                .inline_style
                .fill
                .unwrap_or_else(|| palette.subgraph_fill(depth));
            let stroke = sg.inline_style.stroke.unwrap_or(palette.subgraph_stroke);
            let stroke_w = sg
                .inline_style
                .stroke_width
                .unwrap_or(SUBGRAPH_STROKE_WIDTH);

            if is_declarative {
                #[cfg(feature = "d2")]
                {
                    let opacity = sg.decorations.opacity;
                    let text_color = apply_opacity(
                        sg.inline_style
                            .color
                            .unwrap_or_else(|| ensure_readable_text(fill, palette.muted_text)),
                        opacity,
                    );
                    let fallback_tip = if !sg.title.is_empty() {
                        Some(sg.title.as_str())
                    } else if !sg.id.is_empty() {
                        Some(sg.id.as_str())
                    } else {
                        None
                    };
                    let mut dec = sg.decorations.clone();
                    dec.border_radius = Some(dec.border_radius.unwrap_or(SUBGRAPH_RADIUS));
                    ctx.chrome.with_item(
                        &mut content_canvas,
                        ItemInteraction {
                            step: Some(sg_steps[sg_idx]),
                            link: sg.link.as_ref(),
                            explicit_tooltip: sg.tooltip.as_deref(),
                            fallback_tooltip: fallback_tip,
                            tooltip_placement: TooltipPlacement::InlineExplicitOnly,
                        },
                        |cc, inline_tip| {
                            draw_decorated_shape(
                                cc,
                                NodeShape::Rect,
                                b.x + b.width * 0.5,
                                b.y + b.height * 0.5,
                                b.width,
                                b.height,
                                fill,
                                stroke,
                                stroke_w,
                                sg.inline_style.stroke_dasharray.clone(),
                                &dec,
                                inline_tip,
                            );
                            if !title_ft.lines.is_empty() {
                                let (tx, ty, anchor) = place_subgraph_title(
                                    b.x,
                                    b.y,
                                    b.width,
                                    title_ft,
                                    &layout.edges,
                                );
                                draw_multiline_text_styled(
                                    cc,
                                    tx,
                                    ty,
                                    title_ft,
                                    font_family,
                                    title_fs,
                                    text_color,
                                    anchor,
                                    sg.rich_style.bold.unwrap_or(true),
                                    sg.rich_style.italic.unwrap_or(false),
                                );
                            }
                        },
                    );
                }
            } else {
                #[cfg(any(feature = "mermaid", feature = "plantuml"))]
                {
                    let sg_tip =
                        (!title_ft.lines.is_empty()).then(|| plain_formatted_text(title_ft));
                    let text_color = sg.inline_style.color.unwrap_or_else(|| {
                        if sg.inline_style.fill.is_some() || palette.has_subgraph_fill_override() {
                            ensure_readable_text(fill, palette.muted_text)
                        } else {
                            palette.muted_text
                        }
                    });
                    ctx.chrome.with_item(
                        &mut content_canvas,
                        ItemInteraction {
                            step: Some(sg_steps[sg_idx]),
                            fallback_tooltip: sg_tip.as_deref(),
                            tooltip_placement: TooltipPlacement::InlineExplicitOnly,
                            ..Default::default()
                        },
                        |cc, _| {
                            cc.rect(Rect {
                                left: b.x,
                                top: b.y,
                                width: b.width,
                                height: b.height,
                                rx: Some(SUBGRAPH_RADIUS),
                                ry: Some(SUBGRAPH_RADIUS),
                                fill: Some(fill.into()),
                                color: Some(stroke),
                                stroke_width: Some(stroke_w),
                                stroke_dash_array: sg.inline_style.stroke_dasharray.clone(),
                                ..Default::default()
                            });
                            if !title_ft.lines.is_empty() {
                                let (tx, ty, anchor) = place_subgraph_title(
                                    b.x,
                                    b.y,
                                    b.width,
                                    title_ft,
                                    &layout.edges,
                                );
                                draw_multiline_text(
                                    cc,
                                    tx,
                                    ty,
                                    title_ft,
                                    font_family,
                                    title_fs,
                                    text_color,
                                    anchor,
                                    true,
                                );
                            }
                        },
                    );
                }
            }
        }

        // Resolve linkStyle default + per-index overrides (Flowchart).
        #[cfg(any(feature = "mermaid", feature = "plantuml"))]
        let (default_link_style, per_link_style) = if !is_declarative {
            let mut def = StyleProps::default();
            let mut per: HashMap<usize, StyleProps> = HashMap::new();
            for (idx_opt, props) in &fc.link_styles {
                match idx_opt {
                    None => def.merge_from(props),
                    Some(i) => per.entry(*i).or_default().merge_from(props),
                }
            }
            (def, per)
        } else {
            (StyleProps::default(), HashMap::new())
        };

        // 2. Edges (pass 1: paths & markers; pass 2: labels & cardinality).
        #[cfg(any(feature = "mermaid", feature = "plantuml"))]
        let mut fc_deferred_labels = Vec::new();
        #[cfg(feature = "d2")]
        struct D2DeferredLabel {
            mid: Point,
            ft: FormattedText,
            font_size: f32,
            color: Color,
            cardinality: Vec<(Point, (f32, f32), String, Color)>,
            step: usize,
        }
        #[cfg(feature = "d2")]
        let mut d2_deferred_labels: Vec<D2DeferredLabel> = Vec::new();
        #[cfg(feature = "d2")]
        let mut d2_placed_label_centers: Vec<Point> = Vec::new();

        for (edge_idx, e) in fc.edges.iter().enumerate() {
            #[cfg(any(feature = "mermaid", feature = "plantuml"))]
            if !is_declarative && e.stroke == EdgeStroke::Invisible {
                continue;
            }
            let pts: Vec<Point> = if is_declarative {
                #[cfg(feature = "d2")]
                {
                    let Some((prepared, _)) = d2_prepared_edges[edge_idx].as_ref() else {
                        continue;
                    };
                    if prepared.len() < 2 {
                        continue;
                    }
                    prepared.clone()
                }
                #[cfg(not(feature = "d2"))]
                unreachable!()
            } else {
                #[cfg(any(feature = "mermaid", feature = "plantuml"))]
                {
                    let Some((le_idx, swapped)) = edge_layout_map[edge_idx] else {
                        continue;
                    };
                    let routed = &layout.edges[le_idx];
                    if routed.waypoints.len() < 2 {
                        continue;
                    }

                    let mut pts = routed.waypoints.clone();
                    if swapped {
                        pts.reverse();
                    }

                    if !routed.self_loop {
                        let end_of = |ep: &Endpoint| -> Option<EdgeEnd> {
                            match *ep {
                                Endpoint::Subgraph(sg) => {
                                    let b = layout.subgraphs[sg];
                                    Some(EdgeEnd::Box {
                                        x: b.x,
                                        y: b.y,
                                        w: b.width,
                                        h: b.height,
                                    })
                                }
                                _ => {
                                    let u = ep.node_idx()?;
                                    let l_idx = node_to_layout[u]?;
                                    let pos = layout.nodes[l_idx];
                                    let (w, h) = fc_node_sizes[u];
                                    Some(EdgeEnd::Shape {
                                        shape: fc.nodes[u].shape.unwrap_or(NodeShape::Rect),
                                        cx: pos.cx,
                                        cy: pos.cy,
                                        w,
                                        h,
                                    })
                                }
                            }
                        };
                        if let (Some(fe), Some(te)) = (end_of(&e.from), end_of(&e.to)) {
                            attach_edge_ends(&mut pts, routing, fe, te, is_horizontal);
                        }
                    }
                    pts
                }
                #[cfg(not(any(feature = "mermaid", feature = "plantuml")))]
                unreachable!()
            };

            let edge_step = {
                let s1 = resolve_layout_node(&e.from)
                    .and_then(|l| layout.ranks.get(l).copied())
                    .unwrap_or(0);
                let s2 = resolve_layout_node(&e.to)
                    .and_then(|l| layout.ranks.get(l).copied())
                    .unwrap_or(0);
                s1.max(s2)
            };

            if is_declarative {
                #[cfg(feature = "d2")]
                {
                    let opacity = e.opacity;
                    let stroke_color = apply_opacity(
                        e.inline_style.stroke.unwrap_or(palette.edge_stroke),
                        opacity,
                    );
                    let stroke_width = e.inline_style.stroke_width.unwrap_or(EDGE_STROKE_WIDTH);
                    let dash = e.inline_style.stroke_dasharray.clone();
                    let (d, mut mid, start_dir, end_dir) = build_routed_path(&pts, routing);
                    let edge_tip = declarative_edge_tooltip(fc, e);

                    ctx.chrome.with_item(
                        &mut content_canvas,
                        ItemInteraction {
                            step: Some(edge_step),
                            fallback_tooltip: edge_tip.as_deref(),
                            ..Default::default()
                        },
                        |cc, _| {
                            cc.raw_path(RawPath {
                                d,
                                fill: None,
                                stroke: Some(stroke_color),
                                stroke_width,
                                stroke_dash_array: dash,
                                stroke_linecap: Some("round"),
                                stroke_linejoin: Some("round"),
                                ..Default::default()
                            });
                            draw_edge_marker(
                                cc,
                                e.start_marker,
                                pts[0],
                                (-start_dir.0, -start_dir.1),
                                stroke_color,
                                palette.opaque_bg,
                                stroke_width,
                            );
                            draw_edge_marker(
                                cc,
                                e.end_marker,
                                *pts.last().unwrap(),
                                end_dir,
                                stroke_color,
                                palette.opaque_bg,
                                stroke_width,
                            );
                        },
                    );

                    let mut card = Vec::new();
                    let card_color =
                        apply_opacity(e.inline_style.color.unwrap_or(palette.text_color), opacity);
                    if let Some(ref sl) = e.source_label {
                        card.push((pts[0], (-start_dir.0, -start_dir.1), sl.clone(), card_color));
                    }
                    if let Some(ref tl) = e.target_label {
                        card.push((*pts.last().unwrap(), end_dir, tl.clone(), card_color));
                    }

                    if let Some(ref lbl) = e.label
                        && !lbl.is_empty()
                    {
                        let e_fs = e.rich_style.font_size().unwrap_or(D2_EDGE_FONT_SIZE);
                        let ft = format_and_measure_rich(
                            lbl,
                            RichTextMode::PlainLiteral,
                            e.rich_style,
                            font_family,
                            e_fs,
                        );
                        while d2_placed_label_centers.iter().any(|p| {
                            (p.x - mid.x).abs() < ft.width * 0.65 && (p.y - mid.y).abs() < 16.0
                        }) {
                            mid.y += 18.0;
                        }
                        d2_placed_label_centers.push(mid);
                        d2_deferred_labels.push(D2DeferredLabel {
                            mid,
                            ft,
                            font_size: e_fs,
                            color: card_color,
                            cardinality: card,
                            step: edge_step,
                        });
                    } else if !card.is_empty() {
                        d2_deferred_labels.push(D2DeferredLabel {
                            mid,
                            ft: FormattedText {
                                lines: Vec::new(),
                                width: 0.0,
                                height: 0.0,
                                line_height: 0.0,
                            },
                            font_size: D2_EDGE_FONT_SIZE,
                            color: card_color,
                            cardinality: card,
                            step: edge_step,
                        });
                    }
                }
            } else {
                #[cfg(any(feature = "mermaid", feature = "plantuml"))]
                {
                    let mut style = default_link_style.clone();
                    if let Some(specific) = per_link_style.get(&edge_idx) {
                        style.merge_from(specific);
                    }
                    let base_width = match e.stroke {
                        EdgeStroke::Thick => EDGE_THICK_STROKE_WIDTH,
                        EdgeStroke::Solid | EdgeStroke::Dotted => EDGE_STROKE_WIDTH,
                        EdgeStroke::Invisible => 0.0,
                    };
                    let stroke_color = style.stroke.unwrap_or(palette.edge_stroke);
                    let stroke_width = style.stroke_width.unwrap_or(base_width);
                    let dash = style
                        .stroke_dasharray
                        .clone()
                        .or_else(|| (e.stroke == EdgeStroke::Dotted).then(|| "5,4".to_string()));

                    let edge_ft = e
                        .label
                        .as_deref()
                        .filter(|lbl| !lbl.is_empty())
                        .map(|lbl| format_and_measure(lbl, font_family, edge_font_size));
                    let edge_tip = edge_ft
                        .as_ref()
                        .map(plain_formatted_text)
                        .filter(|s| !s.is_empty());

                    let (d, mid, start_dir, end_dir) = build_routed_path(&pts, routing);
                    ctx.chrome.with_item(
                        &mut content_canvas,
                        ItemInteraction {
                            step: Some(edge_step),
                            fallback_tooltip: edge_tip.as_deref(),
                            ..Default::default()
                        },
                        |cc, _| {
                            cc.raw_path(RawPath {
                                d,
                                fill: None,
                                stroke: Some(stroke_color),
                                stroke_width,
                                stroke_dash_array: dash,
                                stroke_linecap: Some("round"),
                                stroke_linejoin: Some("round"),
                                ..Default::default()
                            });
                            draw_edge_marker(
                                cc,
                                e.start_marker,
                                pts[0],
                                (-start_dir.0, -start_dir.1),
                                stroke_color,
                                palette.opaque_bg,
                                stroke_width,
                            );
                            draw_edge_marker(
                                cc,
                                e.end_marker,
                                *pts.last().unwrap(),
                                end_dir,
                                stroke_color,
                                palette.opaque_bg,
                                stroke_width,
                            );
                        },
                    );
                    if let Some(ft) = edge_ft {
                        let txt_color = style.color.unwrap_or(palette.text_color);
                        fc_deferred_labels.push((mid, ft, txt_color, edge_step, edge_tip));
                    }
                }
            }
        }

        if is_declarative {
            #[cfg(feature = "d2")]
            for dl in d2_deferred_labels {
                ctx.chrome.with_item(
                    &mut content_canvas,
                    ItemInteraction {
                        step: Some(dl.step),
                        ..Default::default()
                    },
                    |cc, _| {
                        if !dl.ft.lines.is_empty() {
                            draw_edge_label(
                                cc,
                                dl.mid,
                                &dl.ft,
                                palette,
                                dl.color,
                                font_family,
                                dl.font_size,
                            );
                        }
                        for (tip, dir_into, txt, ccol) in dl.cardinality {
                            draw_cardinality_label(
                                cc,
                                tip,
                                dir_into,
                                &txt,
                                palette,
                                ccol,
                                font_family,
                                11.0,
                            );
                        }
                    },
                );
            }
        } else {
            #[cfg(any(feature = "mermaid", feature = "plantuml"))]
            for (mid, ft, txt_color, edge_step, edge_tip) in fc_deferred_labels {
                ctx.chrome.with_item(
                    &mut content_canvas,
                    ItemInteraction {
                        step: Some(edge_step),
                        fallback_tooltip: edge_tip.as_deref(),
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
                            edge_font_size,
                        );
                    },
                );
            }
        }

        // 3. In-graph nodes.
        for (u, n) in fc.nodes.iter().enumerate() {
            let Some(l_idx) = node_to_layout[u] else {
                continue;
            };
            let pos = layout.nodes[l_idx];
            let step = layout.ranks.get(l_idx).copied().unwrap_or(0);

            if is_declarative {
                #[cfg(feature = "d2")]
                {
                    let m = &d2_measured_nodes[u];
                    let enclosing_bg = n
                        .subgraph
                        .and_then(|c| fc.subgraphs[c].inline_style.fill)
                        .unwrap_or(palette.opaque_bg);
                    let fallback_lbl = n
                        .label
                        .as_deref()
                        .filter(|s| !s.is_empty())
                        .unwrap_or(&n.id);
                    ctx.chrome.with_item(
                        &mut content_canvas,
                        ItemInteraction {
                            step: Some(step),
                            link: n.link.as_ref(),
                            explicit_tooltip: n.tooltip.as_deref(),
                            fallback_tooltip: (!fallback_lbl.is_empty()).then_some(fallback_lbl),
                            tooltip_placement: TooltipPlacement::InlineExplicitOnly,
                        },
                        |cc, inline_tip| {
                            draw_declarative_node(
                                cc,
                                n,
                                m,
                                pos.cx,
                                pos.cy,
                                palette,
                                enclosing_bg,
                                font_family,
                                inline_tip,
                            );
                        },
                    );
                }
            } else {
                #[cfg(any(feature = "mermaid", feature = "plantuml"))]
                {
                    let mut style = StyleProps::default();
                    for cls in &n.classes {
                        if let Some(cls_style) = fc.class_defs.get(cls) {
                            style.merge_from(cls_style);
                        }
                    }
                    style.merge_from(&n.inline_style);

                    let (w, h) = fc_node_sizes[u];
                    let shape = n.shape.unwrap_or(NodeShape::Rect);
                    let fill = style.fill.unwrap_or(palette.node_fill);
                    let stroke = style.stroke.unwrap_or(palette.node_stroke);
                    let stroke_w = style.stroke_width.unwrap_or(NODE_STROKE_WIDTH);
                    let txt_color = style.color.unwrap_or(if style.fill.is_some() {
                        palette.text_color
                    } else {
                        palette.node_text_color
                    });

                    let label_tip = plain_formatted_text(&fc_node_labels[u]);
                    let node_tip = if label_tip.is_empty() {
                        n.id.as_str()
                    } else {
                        label_tip.as_str()
                    };
                    ctx.chrome.with_item(
                        &mut content_canvas,
                        ItemInteraction {
                            step: Some(step),
                            link: fc.links.get(&n.id),
                            fallback_tooltip: Some(node_tip),
                            tooltip_placement: TooltipPlacement::InlineExplicitOnly,
                            ..Default::default()
                        },
                        |cc, _| {
                            draw_node(
                                cc,
                                shape,
                                pos.cx,
                                pos.cy,
                                w,
                                h,
                                fill,
                                stroke,
                                stroke_w,
                                style.stroke_dasharray.clone(),
                                txt_color,
                                &fc_node_labels[u],
                                font_family,
                                font_size,
                            );
                        },
                    );
                }
            }
        }
    }

    // 4. Margin banner `near` nodes (Declarative preset).
    #[cfg(feature = "d2")]
    if is_declarative && !banner_nodes.is_empty() {
        let mut banner_canvas = framed.canvas.child(MarginBox {
            left: ctx.base().margin.left + framed.center_shift,
            top: ctx.base().margin.top + framed.header_h,
            right: ctx.base().margin.right,
            bottom: ctx.base().margin.bottom,
        });
        for &(idx, pos) in &banner_nodes {
            let n = &fc.nodes[idx];
            let m = &d2_measured_nodes[idx];
            let (bx, by) = match pos {
                BannerPos::TopLeft => (12.0 + m.width * 0.5, m.height * 0.5 + 4.0),
                BannerPos::TopCenter => (total_diagram_w * 0.5, m.height * 0.5 + 4.0),
                BannerPos::TopRight => (
                    (total_diagram_w - m.width * 0.5 - 12.0).max(m.width * 0.5),
                    m.height * 0.5 + 4.0,
                ),
                BannerPos::BottomLeft => {
                    (12.0 + m.width * 0.5, total_diagram_h - m.height * 0.5 - 4.0)
                }
                BannerPos::BottomCenter => (
                    total_diagram_w * 0.5,
                    total_diagram_h - m.height * 0.5 - 4.0,
                ),
                BannerPos::BottomRight => (
                    (total_diagram_w - m.width * 0.5 - 12.0).max(m.width * 0.5),
                    total_diagram_h - m.height * 0.5 - 4.0,
                ),
                BannerPos::CenterLeft => (m.width * 0.5 + 8.0, total_diagram_h * 0.5),
                BannerPos::CenterRight => (
                    (total_diagram_w - m.width * 0.5 - 8.0).max(m.width * 0.5),
                    total_diagram_h * 0.5,
                ),
            };
            let fallback_lbl = n
                .label
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or(&n.id);
            ctx.chrome.with_item(
                &mut banner_canvas,
                ItemInteraction {
                    step: Some(0),
                    link: n.link.as_ref(),
                    explicit_tooltip: n.tooltip.as_deref(),
                    fallback_tooltip: (!fallback_lbl.is_empty()).then_some(fallback_lbl),
                    tooltip_placement: TooltipPlacement::InlineExplicitOnly,
                },
                |cc, inline_tip| {
                    draw_declarative_node(
                        cc,
                        n,
                        m,
                        bx,
                        by,
                        palette,
                        palette.opaque_bg,
                        font_family,
                        inline_tip,
                    );
                },
            );
        }
    }

    Ok((framed.canvas, framed.out_w, framed.out_h))
}
