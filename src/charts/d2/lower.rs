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

//! Pure-data D2 lowering from [`parser::D2Graph`](super::parser::D2Graph) into
//! [`diagram::flowchart::ParsedFlowchart`](super::super::diagram::flowchart::ParsedFlowchart).

use std::collections::HashMap;

use super::super::diagram::ClickLink;
use super::super::diagram::draw::{EdgeMarker, NodeShape, ShapeDecorations};
use super::super::diagram::flowchart::{
    BannerPos, ClassMemberSpec, Endpoint, FcEdge, FcNode, FcSubgraph, NodeBody, NodePlacement,
    ParsedFlowchart, SqlColumnSpec,
};
use super::super::diagram::style::StyleProps;
use super::super::diagram::text::{RichTextMode, RichTextStyle, TextTransform};
use super::super::error::{Error, Result};
use super::parser::{
    D2ArrowShape, D2ClassMember, D2EdgeOp, D2Endpoint, D2Near, D2Shape, D2Style, NearPosition,
    TextTransform as D2TextTransform, parse_d2,
};

fn lower_text_transform(tr: Option<D2TextTransform>) -> TextTransform {
    match tr {
        None => TextTransform::None,
        Some(D2TextTransform::Uppercase) => TextTransform::Uppercase,
        Some(D2TextTransform::Lowercase) => TextTransform::Lowercase,
        Some(D2TextTransform::Capitalize) => TextTransform::Capitalize,
    }
}

fn lower_style(style: &D2Style) -> (StyleProps, RichTextStyle, ShapeDecorations, Option<f32>) {
    let props = StyleProps {
        fill: style.fill,
        stroke: style.stroke,
        stroke_width: style.stroke_width,
        stroke_dasharray: style.resolved_dash_array(),
        color: style.font_color,
    };
    let rich = RichTextStyle {
        bold: style.bold,
        italic: style.italic,
        underline: style.underline == Some(true),
        mono_font: style.mono_font,
        font_size_scaled: RichTextStyle::from_font_size(style.font_size),
        transform: lower_text_transform(style.text_transform),
    };
    let decorations = ShapeDecorations {
        border_radius: style.border_radius,
        default_border_radius: None,
        opacity: style.opacity,
        shadow: style.shadow,
        multiple: style.multiple,
        three_d: style.three_d,
        double_border: style.double_border,
    };
    (props, rich, decorations, style.opacity)
}

fn lower_banner_pos(pos: NearPosition) -> BannerPos {
    match pos {
        NearPosition::TopLeft => BannerPos::TopLeft,
        NearPosition::TopCenter => BannerPos::TopCenter,
        NearPosition::TopRight => BannerPos::TopRight,
        NearPosition::CenterLeft => BannerPos::CenterLeft,
        NearPosition::CenterRight => BannerPos::CenterRight,
        NearPosition::BottomLeft => BannerPos::BottomLeft,
        NearPosition::BottomCenter => BannerPos::BottomCenter,
        NearPosition::BottomRight => BannerPos::BottomRight,
    }
}

fn format_class_member(m: &D2ClassMember) -> String {
    let mut s = String::new();
    if let Some(vis) = m.visibility {
        s.push(vis);
        s.push(' ');
    }
    s.push_str(&m.name);
    if !m.type_or_return.is_empty() {
        s.push_str(": ");
        s.push_str(&m.type_or_return);
    }
    s
}

fn lower_arrow_shape(shape: Option<D2ArrowShape>, default_marker: EdgeMarker) -> EdgeMarker {
    match shape {
        None => default_marker,
        Some(D2ArrowShape::None) => EdgeMarker::None,
        Some(D2ArrowShape::Arrow) => EdgeMarker::Arrow,
        Some(D2ArrowShape::Triangle) => EdgeMarker::HollowTriangle,
        Some(D2ArrowShape::Diamond) => EdgeMarker::HollowDiamond,
        Some(D2ArrowShape::FilledDiamond) => EdgeMarker::FilledDiamond,
        Some(D2ArrowShape::Circle) => EdgeMarker::Lollipop,
        Some(D2ArrowShape::FilledCircle) => EdgeMarker::Circle,
        Some(D2ArrowShape::Cross) => EdgeMarker::Cross,
        Some(D2ArrowShape::CfOne) => EdgeMarker::ErZeroOrOne,
        Some(D2ArrowShape::CfOneRequired) => EdgeMarker::ErOnlyOne,
        Some(D2ArrowShape::CfMany) => EdgeMarker::ErZeroOrMore,
        Some(D2ArrowShape::CfManyRequired) => EdgeMarker::ErOneOrMore,
    }
}

fn lower_endpoint(ep: D2Endpoint) -> Endpoint {
    match ep {
        D2Endpoint::Node {
            index,
            member: Some(col),
        } => Endpoint::NodeMember(index, col),
        D2Endpoint::Node {
            index,
            member: None,
        } => Endpoint::Node(index),
        D2Endpoint::Container(c_idx) => Endpoint::Subgraph(c_idx),
    }
}

/// Lowers D2 source into a renderer-agnostic compound [`ParsedFlowchart`].
#[cfg_attr(
    not(any(feature = "mermaid", feature = "plantuml")),
    allow(clippy::needless_update)
)]
pub(crate) fn lower_d2(source: &str) -> Result<ParsedFlowchart> {
    if source.trim().is_empty() {
        return Err(Error::Diagram {
            language: "d2",
            line: None,
            code: "syntax_error",
            message: "D2 source is empty".to_string(),
            suggestion: Some("provide D2 declarations such as `a -> b: label`".to_string()),
        });
    }

    let graph = parse_d2(source)?;

    let nodes = graph
        .nodes
        .into_iter()
        .map(|n| {
            let shape = match n.shape {
                D2Shape::Rectangle
                | D2Shape::Code
                | D2Shape::SqlTable
                | D2Shape::Class
                | D2Shape::Image => NodeShape::Rect,
                D2Shape::Square => NodeShape::Square,
                D2Shape::Page => NodeShape::Page,
                D2Shape::Parallelogram => NodeShape::Parallelogram,
                D2Shape::Document => NodeShape::Doc,
                D2Shape::Cylinder => NodeShape::Cylinder,
                D2Shape::Queue => NodeShape::Queue,
                D2Shape::Package => NodeShape::Package,
                D2Shape::Step => NodeShape::Step,
                D2Shape::Callout => NodeShape::Callout,
                D2Shape::StoredData => NodeShape::StoredData,
                D2Shape::Person => NodeShape::Person,
                D2Shape::Diamond => NodeShape::Diamond,
                D2Shape::Oval => NodeShape::Oval,
                D2Shape::Circle => NodeShape::Circle,
                D2Shape::Hexagon => NodeShape::Hexagon,
                D2Shape::Cloud => NodeShape::Cloud,
                D2Shape::Text => NodeShape::TextOnly,
            };
            let body = match n.shape {
                D2Shape::Image => NodeBody::ImageCard,
                D2Shape::SqlTable => NodeBody::SqlTable {
                    columns: n
                        .sql_columns
                        .into_iter()
                        .map(|col| SqlColumnSpec {
                            name: col.name,
                            col_type: col.col_type,
                            badges: col
                                .constraints
                                .into_iter()
                                .map(|c| c.short_label())
                                .collect(),
                            fill: col.fill,
                        })
                        .collect(),
                },
                D2Shape::Class => NodeBody::ClassCard {
                    fields: n
                        .class_fields
                        .iter()
                        .map(|m| ClassMemberSpec {
                            name: m.name.clone(),
                            text: format_class_member(m),
                        })
                        .collect(),
                    methods: n
                        .class_methods
                        .iter()
                        .map(|m| ClassMemberSpec {
                            name: m.name.clone(),
                            text: format_class_member(m),
                        })
                        .collect(),
                },
                D2Shape::Code => NodeBody::CodeBlock,
                _ if n.is_code_block => NodeBody::CodeBlock,
                _ => NodeBody::Text,
            };
            let rich_mode = if n.is_code_block || n.shape == D2Shape::Code {
                RichTextMode::CodePreformatted
            } else if n.is_markdown {
                RichTextMode::MarkdownBlock
            } else {
                RichTextMode::PlainLiteral
            };
            let (inline_style, rich_style, decorations, _) = lower_style(&n.style);
            let placement = match n.near {
                None => NodePlacement::InGraph,
                Some(D2Near::Position(pos)) => NodePlacement::Banner(lower_banner_pos(pos)),
                Some(D2Near::NodePath(path)) => NodePlacement::NearNode(path),
            };
            let link = n.link.map(|href| ClickLink {
                href,
                tooltip: None,
                target: None,
            });
            FcNode {
                id: n.id,
                label: n.label,
                shape: Some(shape),
                subgraph: n.container,
                classes: Vec::new(),
                inline_style,
                body,
                rich_mode,
                rich_style,
                decorations,
                placement,
                explicit_width: n.explicit_width,
                explicit_height: n.explicit_height,
                tooltip: n.tooltip,
                link,
            }
        })
        .collect();

    let subgraphs = graph
        .containers
        .into_iter()
        .map(|c| {
            let (inline_style, rich_style, decorations, _) = lower_style(&c.style);
            let title = c.label.unwrap_or_else(|| c.id.clone());
            let link = c.link.map(|href| ClickLink {
                href,
                tooltip: None,
                target: None,
            });
            FcSubgraph {
                id: c.id,
                title,
                parent: c.parent,
                inline_style,
                direction: c.direction,
                rich_style,
                decorations,
                explicit_width: c.explicit_width,
                explicit_height: c.explicit_height,
                tooltip: c.tooltip,
                link,
            }
        })
        .collect();

    let edges = graph
        .edges
        .into_iter()
        .map(|e| {
            let (inline_style, rich_style, _, opacity) = lower_style(&e.style);
            let (def_start, def_end) = match e.op {
                D2EdgeOp::Forward => (EdgeMarker::None, EdgeMarker::Arrow),
                D2EdgeOp::Backward => (EdgeMarker::Arrow, EdgeMarker::None),
                D2EdgeOp::Bidirectional => (EdgeMarker::Arrow, EdgeMarker::Arrow),
                D2EdgeOp::Undirected => (EdgeMarker::None, EdgeMarker::None),
            };
            let start_marker = lower_arrow_shape(e.source_arrowhead.shape, def_start);
            let end_marker = lower_arrow_shape(e.target_arrowhead.shape, def_end);
            FcEdge {
                from: lower_endpoint(e.from),
                to: lower_endpoint(e.to),
                start_marker,
                end_marker,
                label: e.label,
                min_len: 1,
                inline_style,
                rich_style,
                opacity,
                source_label: e.source_arrowhead.label,
                target_label: e.target_arrowhead.label,
                backward_rank: e.op == D2EdgeOp::Backward,
                ..Default::default()
            }
        })
        .collect();

    Ok(ParsedFlowchart {
        title: None,
        direction: graph.direction,
        nodes,
        node_map: graph.node_map,
        edges,
        subgraphs,
        subgraph_map: HashMap::new(),
        class_defs: HashMap::new(),
        link_styles: Vec::new(),
        links: HashMap::new(),
    })
}
