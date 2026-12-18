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

mod axis_legend;
mod lines;
mod polar;
mod shapes;
mod svg;

#[cfg(test)]
mod tests;

pub use axis_legend::{Axis, Grid, Legend, LegendCategory};
pub(crate) use axis_legend::{
    AxisParts, LEGEND_HEIGHT, LEGEND_MARGIN, LEGEND_TEXT_MARGIN, LEGEND_WIDTH,
    measure_legend_widths, wrap_legends_to_rows,
};
pub use lines::{SmoothBand, SmoothLine, SmoothLineFill, StraightLine, StraightLineFill};
pub(crate) use lines::{step_points, write_straight_path};
pub use polar::{Pie, Ribbon, Sector};
#[allow(unused_imports)]
pub use shapes::TextSpan;
pub use shapes::{Arrow, Bubble, Circle, Line, Polygon, Polyline, RawPath, Rect, Shape, Text};
#[cfg(test)]
pub(crate) use svg::write_svg_open_with_view_box;
#[allow(unused_imports)]
pub(crate) use svg::{
    ATTR_ALIGNMENT_BASELINE, ATTR_ARIA_LABEL, ATTR_CLASS, ATTR_CX, ATTR_CY, ATTR_D,
    ATTR_DOMINANT_BASELINE, ATTR_DX, ATTR_DY, ATTR_FILL, ATTR_FILL_OPACITY, ATTR_FONT_FAMILY,
    ATTR_FONT_SIZE, ATTR_FONT_STYLE, ATTR_FONT_WEIGHT, ATTR_HEIGHT, ATTR_PATH_LENGTH, ATTR_POINTS,
    ATTR_R, ATTR_RX, ATTR_RY, ATTR_STROKE, ATTR_STROKE_DASH_ARRAY, ATTR_STROKE_OPACITY,
    ATTR_STROKE_WIDTH, ATTR_STYLE, ATTR_TEXT_ANCHOR, ATTR_TRANSFORM, ATTR_WIDTH, ATTR_X, ATTR_X1,
    ATTR_X2, ATTR_Y, ATTR_Y1, ATTR_Y2, TAG_CIRCLE, TAG_GROUP, TAG_LINE, TAG_PATH, TAG_POLYGON,
    TAG_POLYLINE, TAG_RECT, TAG_TEXT, TOOLTIP_STYLE, TagWriter, convert_opacity, encode_text,
    fill_svg_attr, fill_svg_defs, fill_svg_opacity, is_unit_stroke_width, is_zero_coord,
    title_data, write_escaped_text, write_fill_svg_defs, write_group_open_svg, write_link_open_svg,
    write_svg_close, write_svg_open, write_svg_open_with_view_box_and_font,
};
pub use svg::{generate_svg, svg_with_accessibility};

/// One thing drawn on a [`Canvas`](crate::Canvas). A chart is a list of
/// these, which the canvas serialises to SVG.
#[non_exhaustive]
#[derive(Clone, PartialEq, Debug)]
pub enum Component {
    /// An arrow head.
    Arrow(Arrow),
    /// A pin marking a point.
    Bubble(Bubble),
    /// A straight line segment.
    Line(Line),
    /// A rectangle.
    Rect(Rect),
    /// An open polyline.
    Polyline(Polyline),
    /// A circle.
    Circle(Circle),
    /// A closed polygon.
    Polygon(Polygon),
    /// A text.
    Text(Text),
    /// A smooth curve through points.
    SmoothLine(SmoothLine),
    /// A monotone smooth curve through points.
    MonotoneSmoothLine(SmoothLine),
    /// Straight segments through points.
    StraightLine(StraightLine),
    /// The area under a smooth curve.
    SmoothLineFill(SmoothLineFill),
    /// The area under a monotone smooth curve.
    MonotoneSmoothLineFill(SmoothLineFill),
    /// The area under straight segments.
    StraightLineFill(StraightLineFill),
    /// A grid.
    Grid(Grid),
    /// An axis: its line, ticks and labels.
    Axis(Axis),
    /// A legend entry: its marker and label.
    Legend(Legend),
    /// A pie slice, or a ring segment.
    Pie(Pie),
    /// A filled band between two smooth curves.
    SmoothBand(SmoothBand),
    /// A filled band between two monotone smooth curves.
    MonotoneSmoothBand(SmoothBand),
    /// An annular sector with exact arcs.
    Sector(Sector),
    /// A band between two arcs of a circle.
    Ribbon(Ribbon),
    /// A filled shape of several outlines.
    Shape(Shape),
    /// An arbitrary SVG path element (used by graph/diagram renderers).
    RawPath(RawPath),
    /// Opens an SVG `<a href="...">` hyperlink wrapper (used by node links).
    LinkOpen {
        /// Target URL (already validated by a protocol allowlist).
        href: String,
        /// Optional SVG link target (`_blank`, `_self`, `_parent`, `_top`).
        target: Option<String>,
        /// Optional tooltip emitted as `<title>...</title>`.
        tooltip: Option<String>,
    },
    /// Closes an SVG `</a>` hyperlink wrapper.
    LinkClose,
    /// Opens an SVG `<g>` wrapper with optional `class`, `style`, and `<title>`.
    GroupOpen {
        /// Optional CSS class attribute.
        class: Option<String>,
        /// Optional inline style attribute.
        style: Option<String>,
        /// Optional `<title>...</title>` child element.
        title: Option<String>,
    },
    /// Closes an SVG `</g>` wrapper opened by [`Component::GroupOpen`].
    GroupClose,
}
