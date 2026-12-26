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

//! Shared internal graph layout primitives (layered Sugiyama and deterministic
//! Fruchterman–Reingold force-directed layout).
//!
//! Decoupled from any specific diagram frontend so `GraphChart`, Mermaid
//! node-link diagrams, and Graphviz DOT diagrams share the same deterministic
//! layout engines regardless of active feature flags.

pub(crate) mod force;
#[cfg(any(
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
pub(crate) mod sugiyama;

#[cfg(any(
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
use super::util::Point;

/// Principal flow orientation for layered graph layout.
#[cfg(any(
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum LayoutDirection {
    #[default]
    TopBottom,
    #[cfg_attr(
        not(any(feature = "mermaid", feature = "dot", feature = "c4", feature = "d2")),
        allow(dead_code)
    )]
    BottomTop,
    #[cfg_attr(
        not(any(
            feature = "mermaid",
            feature = "dot",
            feature = "plantuml",
            feature = "c4",
            feature = "d2"
        )),
        allow(dead_code)
    )]
    LeftRight,
    #[cfg_attr(
        not(any(feature = "mermaid", feature = "dot", feature = "c4", feature = "d2")),
        allow(dead_code)
    )]
    RightLeft,
}

#[cfg(any(feature = "mermaid", feature = "dot"))]
impl LayoutDirection {
    /// Parses a standard short code (`TB`, `TD`, `BT`, `LR`, `RL`), case-insensitively.
    pub(crate) fn from_token(token: &str) -> Option<Self> {
        match token.trim().to_ascii_uppercase().as_str() {
            "TB" | "TD" => Some(Self::TopBottom),
            "BT" => Some(Self::BottomTop),
            "LR" => Some(Self::LeftRight),
            "RL" => Some(Self::RightLeft),
            _ => None,
        }
    }
}

/// Preferred horizontal placement side for a note attached to another node.
#[cfg(any(
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NoteSide {
    #[cfg_attr(not(any(feature = "mermaid", feature = "plantuml")), allow(dead_code))]
    Left,
    #[cfg_attr(
        not(any(feature = "mermaid", feature = "plantuml", feature = "d2")),
        allow(dead_code)
    )]
    Right,
}

/// Input node dimensions and optional enclosing subgraph.
#[cfg(any(
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
#[derive(Clone, Debug)]
pub(crate) struct LayeredNodeInput {
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) subgraph: Option<usize>,
    pub(crate) attach_to: Option<(usize, NoteSide)>,
    /// When `true`, every edge attaches at the center of the node side (for
    /// diamonds, circles and other shapes without a flat side); otherwise
    /// edges are spread evenly along the flat side facing the layout flow.
    pub(crate) center_port: bool,
    /// When `true`, side branches on multi-exit nodes may exit directly from the
    /// perpendicular diamond vertices instead of jogging out of the main vertex.
    pub(crate) diamond_ports: bool,
}

/// Input directed edge between node indices (or subgraph proxy indices).
#[cfg(any(
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
#[derive(Clone, Debug)]
pub(crate) struct LayeredEdgeInput {
    pub(crate) from: usize,
    pub(crate) to: usize,
    pub(crate) has_label: bool,
    /// Optional explicit label dimensions `(width, height)` for reserve sizing
    /// along multi-rank dummy corridors and inter-rank gaps.
    pub(crate) label_size: Option<(f32, f32)>,
    pub(crate) min_len: usize,
    /// Layout-only constraint edge that is never drawn (excluded from port
    /// assignment and channel routing).
    pub(crate) hidden: bool,
}

/// Input subgraph container metadata.
#[cfg(any(
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
#[derive(Clone, Debug)]
pub(crate) struct LayeredSubgraphInput {
    pub(crate) parent: Option<usize>,
    pub(crate) title_width: f32,
    pub(crate) title_height: f32,
    pub(crate) concurrent_region: bool,
    /// Own flow direction (e.g. `direction XX` inside a subgraph). When it
    /// differs from the enclosing direction the subgraph is laid out as an
    /// independent composite block.
    pub(crate) direction: Option<LayoutDirection>,
}

/// Complete layered graph problem passed to [`sugiyama::layout`].
#[cfg(any(
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
#[derive(Clone, Debug)]
pub(crate) struct LayeredGraph {
    pub(crate) direction: LayoutDirection,
    pub(crate) routing: EdgeRouting,
    pub(crate) rank_sep_extra: f32,
    pub(crate) node_sep_extra: f32,
    pub(crate) nodes: Vec<LayeredNodeInput>,
    pub(crate) edges: Vec<LayeredEdgeInput>,
    pub(crate) subgraphs: Vec<LayeredSubgraphInput>,
    /// Groups of node indices constrained to share the same topological rank.
    pub(crate) same_rank_groups: Vec<Vec<usize>>,
}

/// Edge routing style produced by the layout.
#[cfg(any(
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum EdgeRouting {
    /// Axis-aligned polylines leaving / entering nodes through side ports,
    /// with horizontal channel segments assigned to non-overlapping tracks.
    #[default]
    Orthogonal,
    /// Smooth spline through port stubs and dummy waypoints.
    #[cfg(any(feature = "mermaid", feature = "dot"))]
    Spline,
    /// Legacy straight polyline through node centers (clipped by renderers).
    #[cfg(any(feature = "mermaid", feature = "dot"))]
    Polyline,
}

/// Computed center position of a node.
#[cfg(any(
    test,
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
#[derive(Clone, Copy, Debug)]
pub(crate) struct PositionedNode {
    pub(crate) cx: f32,
    pub(crate) cy: f32,
}

/// Computed polyline/spline control waypoints for an edge.
#[cfg(any(
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
#[derive(Clone, Debug)]
pub(crate) struct RoutedEdge {
    pub(crate) waypoints: Vec<Point>,
    pub(crate) self_loop: bool,
}

/// Computed bounding box of a subgraph container.
#[cfg(any(
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SubgraphBox {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) visible: bool,
}

/// Complete deterministic layout output.
#[cfg(any(
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
#[derive(Clone, Debug)]
pub(crate) struct LayeredLayout {
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) nodes: Vec<PositionedNode>,
    pub(crate) edges: Vec<RoutedEdge>,
    pub(crate) subgraphs: Vec<SubgraphBox>,
    /// Compressed dense topological rank (`0..=max`) for each node index.
    pub(crate) ranks: Vec<usize>,
}
