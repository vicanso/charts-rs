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

use super::color::Color;
use super::common::TextConfig;
use super::component::{
    ATTR_ALIGNMENT_BASELINE, ATTR_CLASS, ATTR_D, ATTR_DOMINANT_BASELINE, ATTR_FILL,
    ATTR_FILL_OPACITY, ATTR_FONT_FAMILY, ATTR_FONT_SIZE, ATTR_FONT_STYLE, ATTR_FONT_WEIGHT,
    ATTR_PATH_LENGTH, ATTR_STROKE, ATTR_STROKE_DASH_ARRAY, ATTR_STROKE_OPACITY, ATTR_STROKE_WIDTH,
    ATTR_STYLE, ATTR_TEXT_ANCHOR, ATTR_TRANSFORM, Arrow, Axis, Bubble, Circle, Component, Grid,
    LEGEND_WIDTH, Legend, LegendCategory, Line, Pie, Polygon, Polyline, RawPath, Rect, Ribbon,
    Sector, Shape, SmoothBand, SmoothLine, SmoothLineFill, StraightLine, StraightLineFill,
    StringSink, TAG_GROUP, TAG_PATH, TagSink, TagWriter, Text, TreeSink, emit_fill_svg_defs,
    emit_group_open, emit_link_open, fill_svg_attr, fill_svg_opacity, is_unit_stroke_width,
    open_svg_elem,
};
use super::path::{PathBuilder, PathCmd};
use super::sketch::{SketchItem, SketchLowerCtx, SketchPaintMode, SketchPath};
use super::{measure_text_width_family, util::*};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

// The crate-level error/result types (defined in `error.rs`). Re-exported here
// so the historical `canvas::Error` / `canvas::Result` paths keep working.
pub use super::error::{Error, Result};

/// Semantic chrome role recorded on internal chart/table canvases so `sketch`
/// lowering does not rely on fragile pixel-size heuristics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChromeRole {
    CanvasBackground,
    TableRowBand,
}

/// Typed root SVG accessibility metadata (`accTitle` / `accDescr`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SvgAccessibility {
    pub(crate) title: Option<String>,
    pub(crate) desc: Option<String>,
}

#[derive(Clone)]
/// A drawing surface: components are appended at absolute coordinates and
/// rendered into one SVG document.
pub struct Canvas {
    /// Canvas width.
    pub width: f32,
    /// Canvas height.
    pub height: f32,
    /// X offset applied to appended components.
    pub x: f32,
    /// Y offset applied to appended components.
    pub y: f32,
    /// Raw appended components shared with child canvases.
    ///
    /// Note: this list omits overlay texts (titles, subtitles, and custom chart
    /// texts placed after layout). Prefer [`to_components`](Self::to_components)
    /// when reading a laid-out chart for rendering.
    pub components: Rc<RefCell<Vec<Component>>>,
    /// Margin applied on top of the offset.
    pub margin: Box,
    /// Emit compact SVG (see [`compact_svg`](crate::compact_svg)).
    pub compact: bool,
    /// Convert all text labels into SVG `<path>` outlines wrapped in
    /// `<g aria-label="...">`.
    pub text_as_paths: bool,
    /// Optional hand-drawn sketch rendering configuration.
    pub(crate) sketch: Option<super::common::SketchConfig>,
    /// Logical `viewBox` dimensions when viewport `width`/`height` are scaled.
    pub(crate) view_box: Option<(f32, f32)>,
    /// Chart-wide default font family, hoisted onto `<svg>` when matched.
    pub(crate) default_font_family: Option<Rc<str>>,
    // The texts written over the components when the canvas is turned into
    // SVG: placed then, as a table is only as high as its rows by then.
    texts: Rc<Vec<OverlayText>>,
    // The CSS written into the SVG ahead of the components (tooltips,
    // animations): it is the SVG's, and no component of the canvas.
    style: Option<String>,
    // Horizontal plot edges `(left_inset, right_inset)` written by
    // `ChartBase::fit_plot` so `MultiChart::align_plots` can query them without
    // a thread-local side channel.
    pub(crate) plot_edges: Rc<Cell<Option<(f32, f32)>>>,
    /// Positioned child canvases embedded in this viewport (`MultiChart`).
    pub(crate) sub_canvases: Vec<Canvas>,
    /// Optional SVG `<title>` / `<desc>` accessibility metadata.
    pub(crate) accessibility: Option<SvgAccessibility>,
    /// Explicit chrome roles keyed by component slot index.
    pub(crate) chrome_roles: Rc<RefCell<Vec<(u32, ChromeRole)>>>,
    /// When true, background/band exemption follows `chrome_roles` instead of
    /// pixel-size heuristics (external `Canvas::new` keeps heuristics).
    pub(crate) explicit_chrome: bool,
    /// Retain transparent paints/strokes so light and dark passes match 1:1.
    pub(crate) retain_transparent: bool,
    /// Suppresses root `<svg font-family>` hoisting (e.g. `MultiChart` root).
    pub(crate) skip_root_font_hoist: bool,
}

/// A text written over the components of a canvas, and the font family it is
/// written in.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OverlayText {
    pub(crate) config: TextConfig,
    pub(crate) font_family: String,
}

impl OverlayText {
    /// The text as a component on a canvas of the given size, or nothing
    /// where it has no place of finite numbers.
    pub(crate) fn text(&self, width: f32, height: f32) -> Option<Text> {
        let config = &self.config;
        let font_size = config.font.size;
        let (x, anchor) = match (config.left, config.right) {
            (Some(left), _) => (left, "start"),
            (None, Some(right)) => (width - right, "end"),
            (None, None) => (width / 2.0, "middle"),
        };
        // As high as its font size, and written about the middle of that.
        let y = match (config.top, config.bottom) {
            (Some(top), _) => top + font_size / 2.0,
            (None, Some(bottom)) => height - bottom - font_size / 2.0,
            (None, None) => height / 2.0,
        };
        if config.text.is_empty() || !x.is_finite() || !y.is_finite() || !font_size.is_finite() {
            return None;
        }
        let turned = config.rotate.is_finite() && config.rotate != 0.0;
        Some(Text {
            text: config.text.clone(),
            font_family: Some(self.font_family.clone()),
            font_size: Some(font_size),
            font_color: Some(config.font.color),
            font_weight: config.font.weight.clone(),
            x: Some(x),
            y: Some(y),
            text_anchor: Some(anchor.to_string()),
            dominant_baseline: Some("central".to_string()),
            transform: turned.then(|| {
                format!(
                    "rotate({} {} {})",
                    format_float(config.rotate),
                    format_float(x),
                    format_float(y)
                )
            }),
            ..Default::default()
        })
    }
}

impl Canvas {
    /// Creates a specified size canvas.
    pub fn new(width: f32, height: f32) -> Self {
        Canvas::new_width_xy(width, height, 0.0, 0.0)
    }
    /// Creates  a specified size canvas and set the x and y value.
    pub fn new_width_xy(width: f32, height: f32, x: f32, y: f32) -> Self {
        Canvas {
            width,
            height,
            x,
            y,
            components: Rc::new(RefCell::new(vec![])),
            margin: Box::default(),
            compact: false,
            text_as_paths: false,
            sketch: None,
            view_box: None,
            default_font_family: None,
            texts: Rc::new(vec![]),
            style: None,
            plot_edges: Rc::new(Cell::new(None)),
            sub_canvases: Vec::new(),
            accessibility: None,
            chrome_roles: Rc::new(RefCell::new(vec![])),
            explicit_chrome: false,
            retain_transparent: false,
            skip_root_font_hoist: false,
        }
    }
    /// Appends a rectangle carrying an explicit chrome role at the recorded slot index.
    pub(crate) fn chrome_rect(&mut self, role: ChromeRole, rect: Rect) -> Box {
        let mut c = rect;
        c.left += self.margin.left;
        c.top += self.margin.top;
        let b = Box {
            left: c.left,
            top: c.top,
            right: c.left + c.width,
            bottom: c.top + c.height,
        };
        let mut components = self.components.borrow_mut();
        let idx = components.len() as u32;
        components.push(Component::Rect(c));
        self.chrome_roles.borrow_mut().push((idx, role));
        b
    }
    /// Inserts a rectangle carrying an explicit chrome role at slot `0`, shifting recorded slots.
    pub(crate) fn prepend_chrome_rect(&mut self, role: ChromeRole, rect: Rect) {
        let mut components = self.components.borrow_mut();
        components.insert(0, Component::Rect(rect));
        let mut roles = self.chrome_roles.borrow_mut();
        for (slot, _) in roles.iter_mut() {
            *slot = slot.saturating_add(1);
        }
        roles.push((0, role));
    }
    /// Draws a canvas background rectangle unless transparent in single-pass mode.
    pub(crate) fn background_rect(&mut self, color: Color, width: f32, height: f32) {
        self.explicit_chrome = true;
        if color.is_transparent() && !self.retain_transparent {
            return;
        }
        self.chrome_rect(
            ChromeRole::CanvasBackground,
            Rect {
                fill: Some(color.into()),
                left: 0.0,
                top: 0.0,
                width,
                height,
                ..Default::default()
            },
        );
    }
    /// Returns the recorded chrome role for `slot`, if any.
    #[allow(dead_code)]
    pub(crate) fn role_of(&self, slot: usize) -> Option<ChromeRole> {
        let slot_u32 = u32::try_from(slot).ok()?;
        self.chrome_roles
            .borrow()
            .iter()
            .find(|(s, _)| *s == slot_u32)
            .map(|(_, role)| *role)
    }
    /// Attaches accessibility metadata (`title` / `desc`) onto this root canvas.
    #[allow(dead_code)]
    pub(crate) fn set_accessibility(&mut self, title: Option<&str>, desc: Option<&str>) {
        let title = title.filter(|s| !s.is_empty()).map(str::to_owned);
        let desc = desc.filter(|s| !s.is_empty()).map(str::to_owned);
        if title.is_some() || desc.is_some() {
            self.accessibility = Some(SvgAccessibility { title, desc });
        }
    }
    /// Appends a positioned child canvas (`MultiChart`).
    #[allow(dead_code)]
    pub(crate) fn push_sub_canvas(&mut self, child: Canvas) {
        self.sub_canvases.push(child);
    }
    /// Returns the horizontal plot edges recorded by `ChartBase::fit_plot`, if any.
    pub(crate) fn plot_edges(&self) -> Option<(f32, f32)> {
        self.plot_edges.get()
    }
    /// Sets the texts that are written over the components.
    pub(crate) fn set_texts(&mut self, texts: Vec<OverlayText>) {
        self.texts = Rc::new(texts);
    }
    /// Gets the width of canvas.
    pub fn width(&self) -> f32 {
        self.width - self.margin.left - self.margin.right
    }
    /// Gets the height of canvas.
    pub fn height(&self) -> f32 {
        self.height - self.margin.top - self.margin.bottom
    }
    /// Creates a child canvas and sets the left top value.
    pub fn child_left_top(&self, margin: Box) -> Self {
        let mut m = margin;
        m.left += self.margin.left;
        m.top += self.margin.top;
        Canvas {
            width: self.width,
            height: self.height,
            components: Rc::clone(&self.components),
            margin: m,
            x: self.x,
            y: self.y,
            compact: self.compact,
            text_as_paths: self.text_as_paths,
            sketch: self.sketch.clone(),
            view_box: self.view_box,
            default_font_family: self.default_font_family.clone(),
            texts: Rc::clone(&self.texts),
            style: self.style.clone(),
            plot_edges: Rc::clone(&self.plot_edges),
            sub_canvases: Vec::new(),
            accessibility: None,
            chrome_roles: Rc::clone(&self.chrome_roles),
            explicit_chrome: self.explicit_chrome,
            retain_transparent: self.retain_transparent,
            skip_root_font_hoist: false,
        }
    }
    /// Creates a child canvas.
    pub fn child(&self, margin: Box) -> Self {
        let mut m = margin;
        m.left += self.margin.left;
        m.top += self.margin.top;
        m.right += self.margin.right;
        m.bottom += self.margin.bottom;
        Canvas {
            width: self.width,
            height: self.height,
            components: Rc::clone(&self.components),
            margin: m,
            x: self.x,
            y: self.y,
            compact: self.compact,
            text_as_paths: self.text_as_paths,
            sketch: self.sketch.clone(),
            view_box: self.view_box,
            default_font_family: self.default_font_family.clone(),
            texts: Rc::clone(&self.texts),
            style: self.style.clone(),
            plot_edges: Rc::clone(&self.plot_edges),
            sub_canvases: Vec::new(),
            accessibility: None,
            chrome_roles: Rc::clone(&self.chrome_roles),
            explicit_chrome: self.explicit_chrome,
            retain_transparent: self.retain_transparent,
            skip_root_font_hoist: false,
        }
    }
    /// Appends arrow widget to canvas.
    pub fn arrow(&mut self, arrow: Arrow) -> Box {
        let mut c = arrow;
        c.x += self.margin.left;
        c.y += self.margin.top;
        self.append(Component::Arrow(c));
        let mut b = self.margin;
        b.right = b.left + 10.0;
        b.bottom = b.top;
        b
    }
    /// Appends line widget to canvas.
    pub fn line(&mut self, line: Line) -> Box {
        let mut c = line;
        c.left += self.margin.left;
        c.right += self.margin.left;
        c.top += self.margin.top;
        c.bottom += self.margin.top;
        let b = Box {
            left: c.left,
            top: c.top,
            right: c.right,
            bottom: c.bottom,
        };
        self.append(Component::Line(c));
        b
    }
    /// Appends rect widget to canvas.
    pub fn rect(&mut self, rect: Rect) -> Box {
        let mut c = rect;
        c.left += self.margin.left;
        c.top += self.margin.top;
        let b = Box {
            left: c.left,
            top: c.top,
            right: c.left + c.width,
            bottom: c.top + c.height,
        };
        self.append(Component::Rect(c));
        b
    }
    /// Appends polyline widget to canvas.
    pub fn polyline(&mut self, polyline: Polyline) -> Box {
        let mut c = polyline;
        for p in c.points.iter_mut() {
            p.x += self.margin.left;
            p.y += self.margin.top;
        }
        let b = get_box_of_points(&c.points);

        self.append(Component::Polyline(c));
        b
    }
    /// Appends circle widget to canvas.
    pub fn circle(&mut self, circle: Circle) -> Box {
        let mut c = circle;
        c.cx += self.margin.left;
        c.cy += self.margin.top;
        let b = Box {
            left: c.cx - c.r,
            top: c.cy - c.r,
            right: c.cx + c.r,
            bottom: c.cy + c.r,
        };
        self.append(Component::Circle(c));
        b
    }
    /// Appends a filled band between two smooth curves.
    pub fn smooth_band(&mut self, band: SmoothBand) -> Box {
        self.smooth_band_with(band, false)
    }
    pub(crate) fn monotone_smooth_band(&mut self, band: SmoothBand) -> Box {
        self.smooth_band_with(band, true)
    }
    fn smooth_band_with(&mut self, band: SmoothBand, monotone: bool) -> Box {
        let mut c = band;
        for p in c.top.iter_mut().chain(c.bottom.iter_mut()) {
            p.x += self.margin.left;
            p.y += self.margin.top
        }
        let mut points = c.top.clone();
        points.extend(c.bottom.iter().copied());
        let b = get_box_of_points(&points);
        self.append(if monotone {
            Component::MonotoneSmoothBand(c)
        } else {
            Component::SmoothBand(c)
        });
        b
    }
    /// Appends polygon widget to canvas.
    pub fn polygon(&mut self, polygon: Polygon) -> Box {
        let mut c = polygon;
        for p in c.points.iter_mut() {
            p.x += self.margin.left;
            p.y += self.margin.top
        }
        let b = get_box_of_points(&c.points);
        self.append(Component::Polygon(c));
        b
    }
    /// Appends shape widget to canvas.
    pub fn shape(&mut self, shape: Shape) -> Box {
        let mut c = shape;
        for p in c.rings.iter_mut().flatten() {
            p.x += self.margin.left;
            p.y += self.margin.top
        }
        let points: Vec<Point> = c.rings.iter().flatten().copied().collect();
        let b = get_box_of_points(&points);
        self.append(Component::Shape(c));
        b
    }
    fn offset_text(&self, text: &mut Text) {
        if let Some(x) = text.x {
            text.x = Some(x + self.margin.left);
        } else {
            text.x = Some(self.margin.left);
        }
        if let Some(y) = text.y {
            text.y = Some(y + self.margin.top);
        } else {
            text.y = Some(self.margin.top);
        }
    }
    /// Appends text widget to canvas.
    pub fn text(&mut self, mut text: Text) -> Box {
        let font_family = text.font_family.clone().unwrap_or_default();
        let font_size = text.font_size.unwrap_or_default();
        self.offset_text(&mut text);
        let mut b = Box {
            left: text.x.unwrap_or_default(),
            top: text.y.unwrap_or_default(),
            ..Default::default()
        };
        if !font_family.is_empty() && font_size > 0.0 {
            if let Ok(result) = measure_text_width_family(&font_family, font_size, &text.text) {
                b.right = b.left + result.width();
                b.bottom = b.top + result.height();
            }
            let line_height = text.line_height.unwrap_or_default();
            // 设置了行高
            if line_height > font_size {
                text.dy = Some(text.dy.unwrap_or_default() + line_height / 2.0);
                text.dominant_baseline = Some("middle".to_string());
                b.bottom = b.top + line_height;
            }
        }

        self.append(Component::Text(text));
        b
    }
    /// Appends text that is not part of layout (a hover tooltip, or a label
    /// the caller already measured). Skips glyph measurement; `line_height`
    /// is not applied.
    pub(crate) fn text_unmeasured(&mut self, mut text: Text) {
        self.offset_text(&mut text);
        self.append(Component::Text(text));
    }
    /// Appends pie widget to canvas.
    pub fn pie(&mut self, pie: Pie) -> Box {
        let mut c = pie;
        c.cx += self.margin.left;
        c.cy += self.margin.top;
        let b = Box {
            left: self.margin.left,
            top: self.margin.top,
            right: self.margin.left + c.r * 2.0,
            bottom: self.margin.top + c.r * 2.0,
        };

        self.append(Component::Pie(c));
        b
    }
    /// Appends sector widget to canvas.
    pub fn sector(&mut self, sector: Sector) -> Box {
        let mut c = sector;
        c.cx += self.margin.left;
        c.cy += self.margin.top;
        let b = Box {
            left: c.cx - c.r,
            top: c.cy - c.r,
            right: c.cx + c.r,
            bottom: c.cy + c.r,
        };

        self.append(Component::Sector(c));
        b
    }
    /// Appends ribbon widget to canvas.
    pub fn ribbon(&mut self, ribbon: Ribbon) -> Box {
        let mut c = ribbon;
        c.cx += self.margin.left;
        c.cy += self.margin.top;
        let b = Box {
            left: c.cx - c.r,
            top: c.cy - c.r,
            right: c.cx + c.r,
            bottom: c.cy + c.r,
        };

        self.append(Component::Ribbon(c));
        b
    }
    /// Appends smooth line points widget to canvas.
    pub fn smooth_line(&mut self, line: SmoothLine) -> Box {
        self.smooth_line_with(line, false)
    }
    pub(crate) fn monotone_smooth_line(&mut self, line: SmoothLine) -> Box {
        self.smooth_line_with(line, true)
    }
    fn smooth_line_with(&mut self, line: SmoothLine, monotone: bool) -> Box {
        let mut c = line;
        for p in c.points.iter_mut() {
            p.x += self.margin.left;
            p.y += self.margin.top
        }
        let b = get_box_of_points(&c.points);
        self.append(if monotone {
            Component::MonotoneSmoothLine(c)
        } else {
            Component::SmoothLine(c)
        });
        b
    }
    /// Appends straight line points widget to canvas.
    pub fn straight_line(&mut self, line: StraightLine) -> Box {
        let mut c = line;
        for p in c.points.iter_mut() {
            p.x += self.margin.left;
            p.y += self.margin.top
        }
        let b = get_box_of_points(&c.points);
        self.append(Component::StraightLine(c));
        b
    }
    /// Appends smooth line points with fill color widget to canvas.
    pub fn smooth_line_fill(&mut self, fill: SmoothLineFill) -> Box {
        self.smooth_line_fill_with(fill, false)
    }
    pub(crate) fn monotone_smooth_line_fill(&mut self, fill: SmoothLineFill) -> Box {
        self.smooth_line_fill_with(fill, true)
    }
    fn smooth_line_fill_with(&mut self, fill: SmoothLineFill, monotone: bool) -> Box {
        let mut c = fill;
        for p in c.points.iter_mut() {
            p.x += self.margin.left;
            p.y += self.margin.top
        }
        c.bottom += self.margin.top;
        let mut b = get_box_of_points(&c.points);
        b.bottom = c.bottom;
        self.append(if monotone {
            Component::MonotoneSmoothLineFill(c)
        } else {
            Component::SmoothLineFill(c)
        });
        b
    }
    /// Appends straight line points with fill color widget to canvas.
    pub fn straight_line_fill(&mut self, fill: StraightLineFill) -> Box {
        let mut c = fill;
        for p in c.points.iter_mut() {
            p.x += self.margin.left;
            p.y += self.margin.top
        }
        c.bottom += self.margin.top;
        let mut b = get_box_of_points(&c.points);
        b.bottom = c.bottom;
        self.append(Component::StraightLineFill(c));
        b
    }
    // Appends grid widget to canvas.
    /// Appends a grid, returning its bounding box.
    pub fn grid(&mut self, grip: Grid) -> Box {
        let mut c = grip;
        c.left += self.margin.left;
        c.right += self.margin.left;
        c.top += self.margin.top;
        c.bottom += self.margin.top;
        let b = Box {
            left: c.left,
            top: c.top,
            right: c.right,
            bottom: c.bottom,
        };
        self.append(Component::Grid(c));
        b
    }
    // Appends axis widget to canvas.
    /// Appends an axis, returning its bounding box.
    pub fn axis(&mut self, axis: Axis) -> Box {
        let mut c = axis;
        c.left += self.margin.left;
        c.top += self.margin.top;
        // The labels of the axis are kept on the canvas.
        c.label_bounds.get_or_insert((0.0, self.width));
        let b = Box {
            left: c.left,
            top: c.top,
            right: c.left + c.width,
            bottom: c.top + c.height,
        };
        self.append(Component::Axis(c));
        b
    }
    /// Appends lenged widget to canvas.
    pub fn legend(&mut self, legend: Legend) -> Box {
        let mut c = legend;
        c.left += self.margin.left;
        c.top += self.margin.top;
        let measurement =
            measure_text_width_family(&c.font_family, c.font_size, &c.text).unwrap_or_default();
        let b = Box {
            left: c.left,
            top: c.top,
            right: c.left + measurement.width() + LEGEND_WIDTH,
            bottom: c.top + measurement.height(),
        };
        self.append(Component::Legend(c));
        b
    }
    /// Appends bubble widget to canvas.
    pub fn bubble(&mut self, bubble: Bubble) -> Box {
        let mut c = bubble;
        c.x += self.margin.left;
        c.y += self.margin.top;
        let b = Box {
            left: c.x - c.r,
            top: c.y - c.r,
            right: c.x + c.r,
            bottom: c.y + c.r,
        };
        self.append(Component::Bubble(c));
        b
    }
    /// Appends a raw SVG path component to the canvas.
    #[allow(dead_code)]
    pub(crate) fn raw_path(&mut self, mut path: RawPath) {
        path.offset.0 += self.margin.left;
        path.offset.1 += self.margin.top;
        self.append(Component::RawPath(path));
    }
    /// Opens an SVG `<a href="...">` hyperlink wrapper around subsequent components.
    #[allow(dead_code)]
    pub(crate) fn push_link_open(
        &mut self,
        href: String,
        target: Option<String>,
        tooltip: Option<String>,
    ) {
        self.append(Component::LinkOpen {
            href,
            target,
            tooltip,
        });
    }
    /// Closes the most recently opened SVG `<a>` hyperlink wrapper.
    #[allow(dead_code)]
    pub(crate) fn push_link_close(&mut self) {
        self.append(Component::LinkClose);
    }
    /// Opens an SVG `<g>` wrapper with optional `class`, `style`, and `<title>`.
    #[allow(dead_code)]
    pub(crate) fn push_group_open(
        &mut self,
        class: Option<String>,
        style: Option<String>,
        title: Option<String>,
    ) {
        self.append(Component::GroupOpen {
            class,
            style,
            title,
        });
    }
    /// Closes the most recently opened SVG `<g>` wrapper.
    #[allow(dead_code)]
    pub(crate) fn push_group_close(&mut self) {
        self.append(Component::GroupClose);
    }
    /// Appends a component to the canvas.
    pub fn append(&mut self, component: Component) {
        let mut components = self.components.borrow_mut();
        components.push(component);
    }
    /// Sets the CSS written into the svg of the canvas, as
    /// [`svg_with_style`](Self::svg_with_style) writes it.
    pub(crate) fn with_style(mut self, style: &str) -> Self {
        self.style = Some(style.to_string());
        self
    }
    /// Clones and returns the components of the canvas in paint order: what
    /// [`svg`](Self::svg) serialises (including any [`Self::sub_canvases`]
    /// transformed into root coordinate space), followed by overlay texts
    /// written over the chart. Their coordinates are in the
    /// [`view_box`](Self::view_box) coordinate space.
    pub fn to_components(&self) -> Vec<Component> {
        let (vb_w, vb_h) = self.view_box();
        let mut components = self.components.borrow().clone();
        for child in &self.sub_canvases {
            let (dx, dy, s) = sub_canvas_transform(child);
            for mut comp in child.to_components() {
                transform_component(&mut comp, dx, dy, s, s);
                components.push(comp);
            }
        }
        components.extend(
            self.texts
                .iter()
                .filter_map(|text| text.text(vb_w, vb_h))
                .map(Component::Text),
        );
        components
    }
    /// Like [`to_components`](Self::to_components), with every composite
    /// [`Component::Axis`], [`Component::Grid`], and [`Component::Legend`]
    /// expanded in place into primitive components, `sketch` lowered to
    /// [`Component::RawPath`] outlines when active, `text_as_paths` converted
    /// to glyph outlines when enabled, `.ct-tip` CSS hover labels stripped,
    /// and any [`Self::sub_canvases`] flattened into the root coordinate space.
    pub fn to_primitive_components(&self) -> Result<Vec<Component>> {
        let mut out = Vec::new();
        let fallback_font = self.default_font_family.as_deref();
        let (vb_w, vb_h) = self.view_box();

        if let Some(cfg) = &self.sketch {
            let components = self.components.borrow();
            let mut items = Vec::new();
            for (i, c) in components.iter().enumerate() {
                super::sketch::lower_component(
                    c,
                    SketchLowerCtx {
                        cfg,
                        index: i,
                        viewport: (vb_w, vb_h),
                        chrome_role: self.role_of(i),
                        explicit_chrome: self.explicit_chrome,
                        retain_transparent: self.retain_transparent,
                    },
                    &mut items,
                )?;
            }
            lower_sketch_items_to_primitives(items, &mut out)?;
        } else {
            for component in self.components.borrow().iter() {
                expand_component_primitives(component.clone(), &mut out)?;
            }
        }

        for child in &self.sub_canvases {
            let child_primitives = child.to_primitive_components()?;
            let (dx, dy, s) = sub_canvas_transform(child);
            for mut comp in child_primitives {
                transform_component(&mut comp, dx, dy, s, s);
                out.push(comp);
            }
        }

        for text in self.texts.iter() {
            if let Some(t) = text.text(vb_w, vb_h) {
                let t = match &self.sketch {
                    Some(cfg) => super::sketch::text_with_sketch_font(&t, cfg),
                    None => t,
                };
                out.push(Component::Text(t));
            }
        }

        // CSS `:hover`-only `.ct-tip` elements depend on `<style>` rules and
        // would render visibly on standalone primitive renderers.
        out.retain(|c| !is_hover_tip_component(c));

        if self.text_as_paths {
            convert_texts_to_raw_paths(&mut out, fallback_font);
        }
        Ok(out)
    }
    /// The size of the coordinate space of the components, which the svg
    /// scales to `width` x `height`.
    pub fn view_box(&self) -> (f32, f32) {
        self.view_box.unwrap_or((self.width, self.height))
    }
    /// Generates the svg of canvas.
    pub fn svg(&self) -> Result<String> {
        let style = self.style.as_deref().filter(|s| !s.is_empty());
        self.svg_with_optional_style(style)
    }
    /// Generates the svg of canvas with an embedded CSS style block prepended.
    pub fn svg_with_style(&self, style: &str) -> Result<String> {
        self.svg_with_optional_style((!style.is_empty()).then_some(style))
    }

    fn svg_with_optional_style(&self, style: Option<&str>) -> Result<String> {
        if self.compact {
            let mut root = self.to_element_tree_with_style(style)?;
            super::compact::compact_element_tree(&mut root);
            let mut out = String::with_capacity(estimate_svg_capacity(
                &self.components.borrow(),
                style.map_or(0, str::len),
            ));
            super::compact::serialize(&root, &mut out);
            return Ok(out);
        }
        let components = self.components.borrow();
        let cap = estimate_svg_capacity(&components, style.map_or(0, str::len));
        drop(components);
        let mut out = String::with_capacity(cap);
        let mut sink = StringSink::new(&mut out);
        self.emit_to_sink(&mut sink, style, !self.retain_transparent)?;
        Ok(out)
    }

    /// Emits the canvas directly into a structured `compact::Element` tree.
    pub(crate) fn to_element_tree_with_style(
        &self,
        extra_style: Option<&str>,
    ) -> Result<super::compact::Element<'static>> {
        let mut sink = TreeSink::new();
        self.emit_to_sink(&mut sink, extra_style, !self.retain_transparent)?;
        sink.finish().ok_or_else(|| Error::Params {
            message: "empty SVG tree emitted from canvas".to_string(),
        })
    }

    /// Single emission pipeline driving direct string streaming (`StringSink`)
    /// and direct compact / adaptive element-tree construction (`TreeSink`).
    pub(crate) fn emit_to_sink<S: TagSink>(
        &self,
        sink: &mut S,
        extra_style: Option<&str>,
        allow_grouping: bool,
    ) -> Result<()> {
        let components = self.components.borrow();
        let fallback_font = self.default_font_family.as_deref();
        let root_font = self.resolve_root_font(&components);
        let text_default_font = root_font.or(fallback_font);
        let sketch_text_font = if self.text_as_paths {
            text_default_font
        } else {
            root_font
        };
        let acc_title = self
            .accessibility
            .as_ref()
            .and_then(|a| a.title.as_deref())
            .filter(|s| !s.is_empty());
        let acc_desc = self
            .accessibility
            .as_ref()
            .and_then(|a| a.desc.as_deref())
            .filter(|s| !s.is_empty());

        open_svg_elem(
            sink,
            self.width,
            self.height,
            self.x,
            self.y,
            self.view_box,
            root_font,
            acc_title.is_some(),
            acc_desc.is_some(),
        );
        if let Some(title) = acc_title {
            sink.open_elem("title");
            sink.static_attr("id", "mermaid-title");
            sink.open_children();
            sink.xml_escaped_full_text(title);
            sink.close_container("title");
        }
        if let Some(desc) = acc_desc {
            sink.open_elem("desc");
            sink.static_attr("id", "mermaid-desc");
            sink.open_children();
            sink.xml_escaped_full_text(desc);
            sink.close_container("desc");
        }
        let eff_style = extra_style.or_else(|| self.style.as_deref().filter(|s| !s.is_empty()));
        if let Some(css) = eff_style
            && !css.is_empty()
        {
            sink.open_elem(TAG_STYLE_ELEM);
            sink.open_children();
            sink.raw_text(css);
            sink.close_container(TAG_STYLE_ELEM);
        }

        let (vb_w, vb_h) = self.view_box.unwrap_or((self.width, self.height));
        let mut grad_seen = (!self.retain_transparent).then(HashSet::new);
        if let Some(cfg) = &self.sketch {
            let mut items = Vec::with_capacity(components.len().saturating_mul(2));
            for (i, c) in components.iter().enumerate() {
                items.clear();
                super::sketch::lower_component(
                    c,
                    SketchLowerCtx {
                        cfg,
                        index: i,
                        viewport: (vb_w, vb_h),
                        chrome_role: self.role_of(i),
                        explicit_chrome: self.explicit_chrome,
                        retain_transparent: self.retain_transparent,
                    },
                    &mut items,
                )?;
                for item in &items {
                    emit_sketch_item(
                        item,
                        sink,
                        grad_seen.as_mut(),
                        sketch_text_font,
                        self.text_as_paths,
                        self.retain_transparent,
                    )?;
                }
            }
        } else if !allow_grouping || self.retain_transparent {
            for c in components.iter() {
                emit_component_with_options(
                    c,
                    sink,
                    grad_seen.as_mut(),
                    text_default_font,
                    self.text_as_paths,
                    self.retain_transparent,
                )?;
            }
        } else {
            emit_components_grouped(
                &components,
                sink,
                grad_seen.as_mut(),
                root_font,
                text_default_font,
                self.text_as_paths,
                self.retain_transparent,
            )?;
        }

        for child in &self.sub_canvases {
            if !self.compact && child.compact && !self.retain_transparent {
                let mut el = child.to_element_tree_with_style(None)?;
                super::compact::compact_element_tree(&mut el);
                sink.attach_element(el);
            } else {
                child.emit_to_sink(sink, None, allow_grouping)?;
            }
        }

        // The texts over the chart come last, on top of everything else.
        for text in self.texts.iter() {
            if let Some(text) = text.text(vb_w, vb_h) {
                match &self.sketch {
                    Some(cfg) => super::sketch::text_with_sketch_font(&text, cfg)
                        .emit_svg_with_options(sink, sketch_text_font, self.text_as_paths),
                    None => text.emit_svg_with_options(sink, text_default_font, self.text_as_paths),
                }
            }
        }
        sink.close_container(TAG_SVG_ELEM);
        Ok(())
    }

    fn resolve_root_font<'a>(&'a self, components: &'a [Component]) -> Option<&'a str> {
        if self.sketch.is_some()
            || self.text_as_paths
            || self.skip_root_font_hoist
            || !self.sub_canvases.is_empty()
        {
            return None;
        }
        if let Some(df) = self.default_font_family.as_deref() {
            let has_untargeted = components.iter().any(|c| match c {
                Component::Text(t) => text_has_content(t) && t.font_family.is_none(),
                _ => false,
            });
            if has_untargeted {
                return None;
            }
            let used = components.iter().any(|c| match c {
                Component::Text(t) => text_has_content(t) && t.font_family.as_deref() == Some(df),
                Component::Axis(a) => {
                    a.font_size > 0.0 && !a.data.is_empty() && a.font_family == df
                }
                Component::Legend(l) => !l.text.is_empty() && l.font_family == df,
                _ => false,
            }) || self
                .texts
                .iter()
                .any(|t| !t.config.text.is_empty() && t.font_family == df);
            return used.then_some(df);
        }
        // Standalone Canvas::new: hoist if >=2 text-bearing items share one non-empty font.
        let mut shared: Option<&str> = None;
        let mut count = 0usize;
        for c in components.iter() {
            let ff = match c {
                Component::Text(t) if text_has_content(t) => t.font_family.as_deref(),
                Component::Axis(a) if a.font_size > 0.0 && !a.data.is_empty() => {
                    Some(a.font_family.as_str())
                }
                Component::Legend(l) if !l.text.is_empty() => Some(l.font_family.as_str()),
                _ => continue,
            };
            let ff = ff.filter(|s| !s.is_empty())?;
            match shared {
                None => shared = Some(ff),
                Some(prev) if prev == ff => {}
                Some(_) => return None,
            }
            count += 1;
        }
        for t in self.texts.iter() {
            if t.config.text.is_empty() {
                continue;
            }
            if t.font_family.is_empty() {
                return None;
            }
            let ff = t.font_family.as_str();
            match shared {
                None => shared = Some(ff),
                Some(prev) if prev == ff => {}
                Some(_) => return None,
            }
            count += 1;
        }
        if count >= 2 { shared } else { None }
    }
}

fn estimate_svg_capacity(components: &[Component], prefix_len: usize) -> usize {
    let mut cap = prefix_len + 160;
    for c in components {
        cap += match c {
            Component::SmoothLine(s) | Component::MonotoneSmoothLine(s) => {
                s.points.len() * (if s.symbol.is_some() { 52 } else { 22 }) + 80
            }
            Component::SmoothLineFill(s) | Component::MonotoneSmoothLineFill(s) => {
                s.points.len() * 20 + 64
            }
            Component::SmoothBand(b) | Component::MonotoneSmoothBand(b) => {
                (b.top.len() + b.bottom.len()) * 20 + 64
            }
            Component::StraightLine(s) => {
                s.points.len() * (if s.symbol.is_some() { 40 } else { 12 }) + 80
            }
            Component::StraightLineFill(s) => s.points.len() * 12 + 64,
            Component::Polyline(p) => p.points.len() * 10 + 48,
            Component::Polygon(p) => p.points.len() * 10 + 64,
            Component::Shape(s) => s.rings.iter().map(|r| r.len() * 10).sum::<usize>() + 64,
            Component::RawPath(r) => r.d.len() + 64,
            _ => 80,
        };
    }
    cap
}

#[inline]
fn text_has_content(t: &Text) -> bool {
    !t.spans.is_empty() || !t.text.is_empty()
}

#[inline]
fn is_tooltip_class(class: Option<&String>) -> bool {
    class.is_some_and(|c| c.contains("ct-trigger") || c.contains("ct-tip"))
}

#[inline]
fn eff_dash(dash: Option<&String>) -> Option<&str> {
    dash.map(String::as_str).filter(|s| !s.is_empty())
}

#[inline]
fn eff_normal(s: Option<&String>) -> Option<&str> {
    s.map(String::as_str)
        .filter(|v| !v.is_empty() && *v != "normal")
}

#[inline]
fn eff_font<'a>(s: Option<&'a String>, root_font: Option<&str>) -> Option<&'a str> {
    s.map(String::as_str)
        .filter(|v| !v.is_empty() && Some(*v) != root_font)
}

#[derive(PartialEq)]
struct TextGroupStyle<'a> {
    font_size: Option<f32>,
    font_color: Option<Color>,
    font_weight: Option<&'a str>,
    font_style: Option<&'a str>,
    font_family: Option<&'a str>,
    dominant_baseline: Option<&'a str>,
    text_anchor: Option<&'a str>,
    alignment_baseline: Option<&'a str>,
}

impl<'a> TextGroupStyle<'a> {
    fn from_text(t: &'a Text, root_font: Option<&str>, text_as_paths: bool) -> Self {
        if text_as_paths {
            return Self {
                font_size: None,
                font_color: t.font_color,
                font_weight: None,
                font_style: None,
                font_family: None,
                dominant_baseline: None,
                text_anchor: None,
                alignment_baseline: None,
            };
        }
        Self {
            font_size: t.font_size,
            font_color: t.font_color,
            font_weight: eff_normal(t.font_weight.as_ref()),
            font_style: eff_normal(t.font_style.as_ref()),
            font_family: eff_font(t.font_family.as_ref(), root_font),
            dominant_baseline: t
                .dominant_baseline
                .as_deref()
                .filter(|v| !v.is_empty() && *v != "auto"),
            text_anchor: t
                .text_anchor
                .as_deref()
                .filter(|v| !v.is_empty() && *v != "start"),
            alignment_baseline: t.alignment_baseline.as_deref().filter(|v| !v.is_empty()),
        }
    }

    fn has_any(&self) -> bool {
        self.font_size.is_some()
            || self.font_color.is_some()
            || self.font_weight.is_some()
            || self.font_style.is_some()
            || self.font_family.is_some()
            || self.dominant_baseline.is_some()
            || self.text_anchor.is_some()
            || self.alignment_baseline.is_some()
    }

    fn open_group(&self, sink: &mut impl TagSink) {
        let mut w = TagWriter::open(sink, TAG_GROUP);
        w.opt_float(ATTR_FONT_SIZE, self.font_size);
        if let Some(v) = self.font_weight {
            w.text(ATTR_FONT_WEIGHT, v);
        }
        if let Some(v) = self.font_style {
            w.text(ATTR_FONT_STYLE, v);
        }
        if let Some(v) = self.dominant_baseline {
            w.text(ATTR_DOMINANT_BASELINE, v);
        }
        if let Some(v) = self.text_anchor {
            w.text(ATTR_TEXT_ANCHOR, v);
        }
        if let Some(v) = self.alignment_baseline {
            w.text(ATTR_ALIGNMENT_BASELINE, v);
        }
        if let Some(v) = self.font_family {
            w.text(ATTR_FONT_FAMILY, v);
        }
        w.color(ATTR_FILL, ATTR_FILL_OPACITY, self.font_color);
        w.open_group();
    }
}

fn same_rect_paint(a: &Rect, b: &Rect) -> bool {
    a.fill == b.fill
        && a.color == b.color
        && a.stroke_width == b.stroke_width
        && eff_dash(a.stroke_dash_array.as_ref()) == eff_dash(b.stroke_dash_array.as_ref())
}

fn same_circle_paint(a: &Circle, b: &Circle) -> bool {
    a.stroke_color == b.stroke_color
        && a.stroke_color
            .map(|_| a.stroke_width)
            .filter(|w| !is_unit_stroke_width(*w))
            == b.stroke_color
                .map(|_| b.stroke_width)
                .filter(|w| !is_unit_stroke_width(*w))
        && eff_dash(a.stroke_dash_array.as_ref()) == eff_dash(b.stroke_dash_array.as_ref())
        && a.fill == b.fill
}

fn same_line_paint(a: &Line, b: &Line) -> bool {
    a.color == b.color
        && (!is_unit_stroke_width(a.stroke_width)).then_some(a.stroke_width)
            == (!is_unit_stroke_width(b.stroke_width)).then_some(b.stroke_width)
        && eff_dash(a.stroke_dash_array.as_ref()) == eff_dash(b.stroke_dash_array.as_ref())
}

fn same_legend_text_style(
    a: &Legend,
    b: &Legend,
    root_font: Option<&str>,
    text_as_paths: bool,
) -> bool {
    if text_as_paths {
        return a.font_color == b.font_color && a.font_color.is_some();
    }
    a.font_size == b.font_size
        && a.font_color == b.font_color
        && eff_normal(a.font_weight.as_ref()) == eff_normal(b.font_weight.as_ref())
        && (!a.font_family.is_empty() && Some(a.font_family.as_str()) != root_font)
            .then_some(a.font_family.as_str())
            == (!b.font_family.is_empty() && Some(b.font_family.as_str()) != root_font)
                .then_some(b.font_family.as_str())
}

fn legend_marker_sets_fill(l: &Legend) -> bool {
    l.stroke_color.is_some()
        || matches!(l.category, LegendCategory::Circle | LegendCategory::Normal)
}

fn is_trigger_with_fill(c: &Component) -> bool {
    match c {
        Component::Rect(r) => {
            r.class
                .as_deref()
                .is_some_and(|cl| cl.contains("ct-trigger"))
                && r.fill.is_some()
        }
        Component::Circle(c) => {
            c.class
                .as_deref()
                .is_some_and(|cl| cl.contains("ct-trigger"))
                && c.fill.is_some()
        }
        _ => false,
    }
}

fn is_tip_text(c: &Component) -> Option<&Text> {
    if let Component::Text(t) = c
        && text_has_content(t)
        && t.class.as_deref().is_some_and(|cl| cl.contains("ct-tip"))
        && t.font_color.is_none_or(|col| col.is_nontransparent())
    {
        Some(t)
    } else {
        None
    }
}

fn emit_components_grouped(
    components: &[Component],
    sink: &mut impl TagSink,
    mut grad_seen: Option<&mut HashSet<String>>,
    root_font: Option<&str>,
    text_default_font: Option<&str>,
    text_as_paths: bool,
    retain_transparent: bool,
) -> Result<()> {
    let mut i = 0;
    let len = components.len();
    while i < len {
        // 1. Consecutive (trigger, ct-tip) pairs sharing tip text style.
        if i + 1 < len
            && is_trigger_with_fill(&components[i])
            && let Some(first_tip) = is_tip_text(&components[i + 1])
        {
            let first_style = TextGroupStyle::from_text(first_tip, root_font, text_as_paths);
            if first_style.has_any() {
                let mut j = i + 2;
                while j + 1 < len
                    && is_trigger_with_fill(&components[j])
                    && let Some(tip) = is_tip_text(&components[j + 1])
                    && TextGroupStyle::from_text(tip, root_font, text_as_paths) == first_style
                {
                    j += 2;
                }
                if j - i >= 4 {
                    first_style.open_group(sink);
                    let mut k = i;
                    while k < j {
                        emit_component_with_options(
                            &components[k],
                            sink,
                            grad_seen.as_deref_mut(),
                            text_default_font,
                            text_as_paths,
                            retain_transparent,
                        )?;
                        if let Component::Text(tip) = &components[k + 1] {
                            tip.emit_svg_in_group_with_options(
                                sink,
                                false,
                                text_default_font,
                                text_as_paths,
                            );
                        }
                        k += 2;
                    }
                    sink.close_container(TAG_GROUP);
                    i = j;
                    continue;
                }
            }
        }

        match &components[i] {
            // 2. Consecutive Rects with identical paint.
            Component::Rect(first)
                if !is_tooltip_class(first.class.as_ref())
                    && (first.fill.is_some() || first.color.is_some()) =>
            {
                let mut j = i + 1;
                while j < len
                    && let Component::Rect(next) = &components[j]
                    && !is_tooltip_class(next.class.as_ref())
                    && same_rect_paint(first, next)
                {
                    j += 1;
                }
                if j - i >= 2 {
                    if let Some(fill) = &first.fill {
                        emit_fill_svg_defs(sink, fill, grad_seen.as_deref_mut());
                    }
                    let mut w = TagWriter::open(sink, TAG_GROUP);
                    w.color(ATTR_STROKE, ATTR_STROKE_OPACITY, first.color)
                        .opt_stroke_width(first.stroke_width, false)
                        .opt_text(
                            ATTR_STROKE_DASH_ARRAY,
                            first.stroke_dash_array.as_ref().filter(|d| !d.is_empty()),
                        );
                    if let Some(fill) = &first.fill {
                        w.fill(fill, true);
                    }
                    w.open_group();
                    for c in &components[i..j] {
                        if let Component::Rect(r) = c {
                            r.emit_svg_in_group(sink);
                        }
                    }
                    sink.close_container(TAG_GROUP);
                    i = j;
                    continue;
                }
            }
            // 3. Consecutive Texts with identical inheritable style.
            Component::Text(first)
                if text_has_content(first) && !is_tooltip_class(first.class.as_ref()) =>
            {
                let first_style = TextGroupStyle::from_text(first, root_font, text_as_paths);
                if first_style.has_any() {
                    let mut j = i + 1;
                    while j < len
                        && let Component::Text(next) = &components[j]
                        && text_has_content(next)
                        && !is_tooltip_class(next.class.as_ref())
                        && TextGroupStyle::from_text(next, root_font, text_as_paths) == first_style
                    {
                        j += 1;
                    }
                    if j - i >= 2 {
                        first_style.open_group(sink);
                        for c in &components[i..j] {
                            if let Component::Text(t) = c {
                                t.emit_svg_in_group_with_options(
                                    sink,
                                    false,
                                    text_default_font,
                                    text_as_paths,
                                );
                            }
                        }
                        sink.close_container(TAG_GROUP);
                        i = j;
                        continue;
                    }
                }
            }
            // 4. Consecutive Circles with identical paint.
            Component::Circle(first) if !is_tooltip_class(first.class.as_ref()) => {
                let mut j = i + 1;
                while j < len
                    && let Component::Circle(next) = &components[j]
                    && !is_tooltip_class(next.class.as_ref())
                    && same_circle_paint(first, next)
                {
                    j += 1;
                }
                if j - i >= 2 {
                    let mut w = TagWriter::open(sink, TAG_GROUP);
                    if first.stroke_color.is_some() {
                        w.stroke_width(first.stroke_width, false);
                    }
                    w.color(ATTR_STROKE, ATTR_STROKE_OPACITY, first.stroke_color)
                        .opt_text(
                            ATTR_STROKE_DASH_ARRAY,
                            first.stroke_dash_array.as_ref().filter(|d| !d.is_empty()),
                        );
                    match first.fill {
                        Some(color) => {
                            let mut op_buf = [0u8; 4];
                            w.raw(
                                ATTR_FILL_OPACITY,
                                Color::alpha_opacity_str(color.a, &mut op_buf),
                            );
                            let (hex, hex_len) = color.hex_compact_bytes();
                            w.raw(
                                ATTR_FILL,
                                std::str::from_utf8(&hex[..hex_len]).unwrap_or(""),
                            );
                        }
                        None => {
                            w.raw(ATTR_FILL, "none");
                        }
                    }
                    w.open_group();
                    for c in &components[i..j] {
                        if let Component::Circle(circle) = c {
                            circle.emit_svg_in_group(sink);
                        }
                    }
                    sink.close_container(TAG_GROUP);
                    i = j;
                    continue;
                }
            }
            // 5. Consecutive Lines with identical paint and no extra metadata.
            Component::Line(first)
                if first.is_bare() && first.stroke_width > 0.0 && first.color.is_some() =>
            {
                let mut j = i + 1;
                while j < len
                    && let Component::Line(next) = &components[j]
                    && next.is_bare()
                    && next.stroke_width > 0.0
                    && same_line_paint(first, next)
                {
                    j += 1;
                }
                if j - i >= 2 {
                    let mut w = TagWriter::open(sink, TAG_GROUP);
                    w.stroke_width(first.stroke_width, false)
                        .color(ATTR_STROKE, ATTR_STROKE_OPACITY, first.color)
                        .opt_text(ATTR_STROKE_DASH_ARRAY, first.stroke_dash_array.as_ref());
                    w.open_group();
                    for c in &components[i..j] {
                        if let Component::Line(line) = c {
                            line.emit_bare(sink);
                        }
                    }
                    sink.close_container(TAG_GROUP);
                    i = j;
                    continue;
                }
            }
            // 6. Consecutive Polygons with identical paint.
            Component::Polygon(first)
                if !is_tooltip_class(first.class.as_ref())
                    && !first.points.is_empty()
                    && (first.color.is_some()
                        || first.fill.is_some()
                        || first.gradient.is_some()) =>
            {
                let mut j = i + 1;
                while j < len
                    && let Component::Polygon(next) = &components[j]
                    && !is_tooltip_class(next.class.as_ref())
                    && !next.points.is_empty()
                    && first.color == next.color
                    && first.fill == next.fill
                    && first.gradient == next.gradient
                {
                    j += 1;
                }
                if j - i >= 2 {
                    if let Some(ref fill) = first.gradient {
                        emit_fill_svg_defs(sink, fill, grad_seen.as_deref_mut());
                    }
                    let mut w = TagWriter::open(sink, TAG_GROUP);
                    w.color(ATTR_STROKE, ATTR_STROKE_OPACITY, first.color);
                    if let Some(ref fill) = first.gradient {
                        w.fill(fill, false);
                    } else {
                        w.color(ATTR_FILL, ATTR_FILL_OPACITY, first.fill);
                    }
                    w.open_group();
                    for c in &components[i..j] {
                        if let Component::Polygon(p) = c {
                            p.emit_svg_in_group(sink);
                        }
                    }
                    sink.close_container(TAG_GROUP);
                    i = j;
                    continue;
                }
            }
            // 7. Consecutive Legends with uniform text style and self-filled markers.
            Component::Legend(first)
                if !first.text.is_empty()
                    && legend_marker_sets_fill(first)
                    && (!text_as_paths || first.font_color.is_some()) =>
            {
                let mut j = i + 1;
                while j < len
                    && let Component::Legend(next) = &components[j]
                    && !next.text.is_empty()
                    && legend_marker_sets_fill(next)
                    && same_legend_text_style(first, next, root_font, text_as_paths)
                {
                    j += 1;
                }
                if j - i >= 2 {
                    let mut w = TagWriter::open(sink, TAG_GROUP);
                    if !text_as_paths {
                        w.float(ATTR_FONT_SIZE, first.font_size);
                        if let Some(weight) = eff_normal(first.font_weight.as_ref()) {
                            w.text(ATTR_FONT_WEIGHT, weight);
                        }
                        if !first.font_family.is_empty()
                            && Some(first.font_family.as_str()) != root_font
                        {
                            w.text(ATTR_FONT_FAMILY, &first.font_family);
                        }
                    }
                    w.color(ATTR_FILL, ATTR_FILL_OPACITY, first.font_color);
                    w.open_group();
                    for c in &components[i..j] {
                        if let Component::Legend(leg) = c {
                            leg.emit_svg_with_options(sink, text_default_font, true, text_as_paths);
                        }
                    }
                    sink.close_container(TAG_GROUP);
                    i = j;
                    continue;
                }
            }
            _ => {}
        }

        emit_component_with_options(
            &components[i],
            sink,
            grad_seen.as_deref_mut(),
            text_default_font,
            text_as_paths,
            retain_transparent,
        )?;
        i += 1;
    }
    Ok(())
}

static TAG_SVG_ELEM: &str = "svg";
static TAG_STYLE_ELEM: &str = "style";

fn emit_sketch_item(
    item: &SketchItem,
    sink: &mut impl TagSink,
    grad_seen: Option<&mut HashSet<String>>,
    text_default_font: Option<&str>,
    text_as_paths: bool,
    retain_transparent: bool,
) -> Result<()> {
    match item {
        SketchItem::Passthrough(c) => emit_component_with_options(
            c,
            sink,
            grad_seen,
            text_default_font,
            text_as_paths,
            retain_transparent,
        ),
        SketchItem::GroupOpen(g) => {
            let mut w = TagWriter::open(sink, TAG_GROUP);
            if g.fill_none {
                w.static_attr(ATTR_FILL, "none");
            }
            if let Some((col, mode)) = g.stroke {
                match mode {
                    SketchPaintMode::CompactHex => {
                        w.color(ATTR_STROKE, ATTR_STROKE_OPACITY, Some(col));
                    }
                    SketchPaintMode::FullHex => {
                        w.color_full_hex(ATTR_STROKE, ATTR_STROKE_OPACITY, None, Some(col));
                    }
                }
            }
            w.opt_float(ATTR_STROKE_WIDTH, g.stroke_width)
                .opt_text(ATTR_STROKE_DASH_ARRAY, g.dash.as_ref());
            if let Some(lc) = g.linecap {
                w.static_attr("stroke-linecap", lc);
            }
            if let Some(lj) = g.linejoin {
                w.static_attr("stroke-linejoin", lj);
            }
            w.opt_text(ATTR_CLASS, g.class.as_ref())
                .opt_text(ATTR_STYLE, g.style.as_ref());
            w.open_group();
            Ok(())
        }
        SketchItem::GroupClose => {
            sink.close_container(TAG_GROUP);
            Ok(())
        }
        SketchItem::Path(p) => {
            if let Some(Some((ref fill, _, true))) = p.fill {
                emit_fill_svg_defs(sink, fill, grad_seen);
            }
            let mut w = TagWriter::open(sink, TAG_PATH);
            w.text(ATTR_D, &p.d);
            if p.stroke_width_first {
                w.opt_float(ATTR_STROKE_WIDTH, p.stroke.as_ref().and_then(|s| s.width));
                emit_sketch_path_fill(&mut w, p.fill.as_ref());
                if let Some(ref st) = p.stroke {
                    emit_sketch_stroke_attrs(&mut w, st, None, false);
                }
                w.close_with_title(&p.title);
            } else {
                w.opt_text(ATTR_TRANSFORM, p.transform.as_ref());
                if let Some(fr) = p.fill_rule {
                    w.static_attr("fill-rule", fr);
                }
                emit_sketch_path_fill(&mut w, p.fill.as_ref());
                if let Some(ref st) = p.stroke {
                    emit_sketch_stroke_attrs(&mut w, st, p.path_length, true);
                } else {
                    w.opt_float(ATTR_PATH_LENGTH, p.path_length);
                }
                w.opt_text(ATTR_CLASS, p.class.as_ref())
                    .opt_text(ATTR_STYLE, p.style.as_ref())
                    .dataset(&p.dataset);
                w.close_with_title(&p.title);
            }
            Ok(())
        }
    }
}

fn emit_sketch_path_fill(
    w: &mut TagWriter<'_, impl TagSink>,
    fill: Option<&Option<(super::common::Fill, SketchPaintMode, bool)>>,
) {
    match fill {
        None => {}
        Some(None) => {
            w.static_attr(ATTR_FILL, "none");
        }
        Some(Some((fill, SketchPaintMode::FullHex, _))) => {
            let f = fill_svg_attr(fill);
            w.raw(ATTR_FILL, &f);
            if f != "none" {
                let op = fill_svg_opacity(fill);
                if !op.is_empty() {
                    w.raw(ATTR_FILL_OPACITY, &op);
                }
            }
        }
        Some(Some((fill, SketchPaintMode::CompactHex, _))) => {
            w.fill(fill, false);
        }
    }
}

fn emit_sketch_stroke_attrs(
    w: &mut TagWriter<'_, impl TagSink>,
    st: &super::sketch::SketchStroke,
    path_length: Option<f32>,
    emit_width: bool,
) {
    if emit_width {
        w.opt_float(ATTR_STROKE_WIDTH, st.width);
    }
    match st.mode {
        SketchPaintMode::FullHex => {
            w.color_full_hex(
                ATTR_STROKE,
                ATTR_STROKE_OPACITY,
                st.opacity_override,
                st.color,
            );
        }
        SketchPaintMode::CompactHex => {
            w.color(ATTR_STROKE, ATTR_STROKE_OPACITY, st.color);
        }
    }
    w.opt_text(ATTR_STROKE_DASH_ARRAY, st.dash.as_ref());
    w.opt_float(ATTR_PATH_LENGTH, path_length);
    if let Some(lc) = st.linecap {
        w.text("stroke-linecap", lc);
    }
    if let Some(lj) = st.linejoin {
        w.text("stroke-linejoin", lj);
    }
}

fn expand_component_primitives(c: Component, out: &mut Vec<Component>) -> Result<()> {
    match c {
        Component::Axis(axis) => out.extend(axis.primitives()?),
        Component::Grid(grid) => out.extend(grid.primitives()),
        Component::Legend(legend) => out.extend(legend.primitives()),
        other => out.push(other),
    }
    Ok(())
}

fn is_hover_tip_component(c: &Component) -> bool {
    let Component::Text(t) = c else {
        return false;
    };
    t.class
        .as_deref()
        .is_some_and(|cl| cl.split_whitespace().any(|tok| tok == "ct-tip"))
}

fn lower_sketch_items_to_primitives(
    items: Vec<SketchItem>,
    out: &mut Vec<Component>,
) -> Result<()> {
    struct ActiveGroup {
        stroke: Option<Color>,
        stroke_width: f32,
        dash: Option<String>,
        linecap: Option<&'static str>,
        linejoin: Option<&'static str>,
        emitted_wrapper: bool,
    }
    let mut stack: Vec<ActiveGroup> = Vec::new();
    for item in items {
        match item {
            SketchItem::Passthrough(comp) => expand_component_primitives(comp, out)?,
            SketchItem::GroupOpen(g) => {
                let emitted_wrapper = g.class.is_some() || g.style.is_some();
                if emitted_wrapper {
                    out.push(Component::GroupOpen {
                        class: g.class,
                        style: g.style,
                        title: None,
                    });
                }
                stack.push(ActiveGroup {
                    stroke: g.stroke.map(|(c, _)| c),
                    stroke_width: g.stroke_width.unwrap_or(1.0),
                    dash: g.dash,
                    linecap: g.linecap,
                    linejoin: g.linejoin,
                    emitted_wrapper,
                });
            }
            SketchItem::GroupClose => {
                if let Some(top) = stack.pop()
                    && top.emitted_wrapper
                {
                    out.push(Component::GroupClose);
                }
            }
            SketchItem::Path(sp) => {
                out.push(sketch_path_to_raw_path(
                    sp,
                    stack.last().map(|g| {
                        (
                            g.stroke,
                            g.stroke_width,
                            g.dash.as_deref(),
                            g.linecap,
                            g.linejoin,
                        )
                    }),
                ));
            }
        }
    }
    Ok(())
}

type GroupStrokeTuple<'a> = (
    Option<Color>,
    f32,
    Option<&'a str>,
    Option<&'static str>,
    Option<&'static str>,
);

fn sketch_path_to_raw_path(
    sp: SketchPath,
    parent_stroke: Option<GroupStrokeTuple<'_>>,
) -> Component {
    let fill = match sp.fill {
        Some(Some((super::common::Fill::Solid(c), _, _))) if !c.is_transparent() => Some(c),
        Some(Some((super::common::Fill::LinearGradient { start_color, .. }, _, _))) => {
            Some(start_color)
        }
        _ => None,
    };
    let (stroke, stroke_width, stroke_dash_array, stroke_linecap, stroke_linejoin) =
        if let Some(st) = sp.stroke {
            let mut col = st.color.filter(|c| !c.is_transparent());
            if st.opacity_override == Some("0.55") {
                col = col.map(|c| c.with_alpha((255.0 * 0.55_f32).round() as u8));
            }
            (
                col,
                st.width.unwrap_or(1.0),
                st.dash,
                st.linecap,
                st.linejoin,
            )
        } else if let Some((col, sw, dash, lc, lj)) = parent_stroke {
            (
                col.filter(|c| !c.is_transparent()),
                sw,
                dash.map(str::to_owned),
                lc,
                lj,
            )
        } else {
            (None, 0.0, None, None, None)
        };
    let offset = sp
        .transform
        .as_deref()
        .and_then(parse_translate_offset)
        .unwrap_or((0.0, 0.0));
    Component::RawPath(RawPath {
        d: sp.d,
        fill,
        stroke,
        stroke_width,
        stroke_dash_array,
        stroke_linecap,
        stroke_linejoin,
        offset,
        class: sp.class,
        style: sp.style,
        dataset: sp.dataset,
        title: sp.title,
    })
}

fn parse_translate_offset(tr: &str) -> Option<(f32, f32)> {
    let inner = tr.trim().strip_prefix("translate(")?.strip_suffix(')')?;
    let mut parts = inner.split([',', ' ']).filter(|s| !s.is_empty());
    let x = parts.next()?.parse::<f32>().ok()?;
    let y = parts
        .next()
        .and_then(|s| s.parse::<f32>().ok())
        .unwrap_or(0.0);
    if parts.next().is_some() {
        return None;
    }
    Some((x, y))
}

fn convert_texts_to_raw_paths(components: &mut Vec<Component>, default_font: Option<&str>) {
    let old = std::mem::take(components);
    components.reserve(old.len());
    for comp in old {
        match comp {
            Component::Text(t) => {
                if t.spans.is_empty() && t.text.is_empty() {
                    continue;
                }
                let d = t.to_path_d(default_font, t.transform.as_deref());
                if d.is_empty() {
                    continue;
                }
                components.push(Component::RawPath(RawPath {
                    d,
                    fill: Some(t.font_color.unwrap_or_else(Color::black)),
                    stroke: None,
                    stroke_width: 0.0,
                    stroke_dash_array: None,
                    stroke_linecap: None,
                    stroke_linejoin: None,
                    offset: (0.0, 0.0),
                    class: t.class,
                    style: t.style,
                    dataset: Vec::new(),
                    title: None,
                }));
            }
            other => components.push(other),
        }
    }
}

fn sub_canvas_transform(child: &Canvas) -> (f32, f32, f32) {
    let (cvw, cvh) = child.view_box();
    if cvw > 0.0
        && cvh > 0.0
        && cvw.is_finite()
        && cvh.is_finite()
        && child.width > 0.0
        && child.height > 0.0
        && child.width.is_finite()
        && child.height.is_finite()
    {
        let s = (child.width / cvw).min(child.height / cvh);
        let dx = child.x + (child.width - cvw * s) * 0.5;
        let dy = child.y + (child.height - cvh * s) * 0.5;
        (dx, dy, s)
    } else {
        (child.x, child.y, 1.0)
    }
}

fn transform_component(c: &mut Component, dx: f32, dy: f32, sx: f32, sy: f32) {
    if dx == 0.0 && dy == 0.0 && (sx - 1.0).abs() <= 1e-6 && (sy - 1.0).abs() <= 1e-6 {
        return;
    }
    let scaled = (sx - 1.0).abs() > 1e-6 || (sy - 1.0).abs() > 1e-6;
    let avg_s = (sx + sy) * 0.5;
    let map_pt = |p: &mut Point| {
        p.x = p.x * sx + dx;
        p.y = p.y * sy + dy;
    };
    match c {
        Component::Line(l) => {
            l.left = l.left * sx + dx;
            l.right = l.right * sx + dx;
            l.top = l.top * sy + dy;
            l.bottom = l.bottom * sy + dy;
            if scaled && l.stroke_width > 0.0 {
                l.stroke_width *= avg_s;
            }
        }
        Component::Rect(r) => {
            r.left = r.left * sx + dx;
            r.top = r.top * sy + dy;
            r.width *= sx;
            r.height *= sy;
            r.rx = r.rx.map(|v| v * sx);
            r.ry = r.ry.map(|v| v * sy);
        }
        Component::Circle(c) => {
            c.cx = c.cx * sx + dx;
            c.cy = c.cy * sy + dy;
            c.r *= avg_s;
            if scaled && c.stroke_width > 0.0 {
                c.stroke_width *= avg_s;
            }
        }
        Component::Polyline(p) => {
            p.points.iter_mut().for_each(map_pt);
            if scaled && p.stroke_width > 0.0 {
                p.stroke_width *= avg_s;
            }
        }
        Component::Polygon(p) => p.points.iter_mut().for_each(map_pt),
        Component::SmoothLine(s) | Component::MonotoneSmoothLine(s) => {
            s.points.iter_mut().for_each(map_pt);
            if scaled && s.stroke_width > 0.0 {
                s.stroke_width *= avg_s;
            }
        }
        Component::SmoothLineFill(s) | Component::MonotoneSmoothLineFill(s) => {
            s.points.iter_mut().for_each(map_pt);
            s.bottom = s.bottom * sy + dy;
        }
        Component::SmoothBand(b) | Component::MonotoneSmoothBand(b) => {
            b.top.iter_mut().for_each(map_pt);
            b.bottom.iter_mut().for_each(map_pt);
        }
        Component::StraightLine(s) => {
            s.points.iter_mut().for_each(map_pt);
            if scaled && s.stroke_width > 0.0 {
                s.stroke_width *= avg_s;
            }
        }
        Component::StraightLineFill(s) => {
            s.points.iter_mut().for_each(map_pt);
            s.bottom = s.bottom * sy + dy;
        }
        Component::Arrow(a) => {
            a.x = a.x * sx + dx;
            a.y = a.y * sy + dy;
            a.width *= avg_s;
        }
        Component::Bubble(b) => {
            b.x = b.x * sx + dx;
            b.y = b.y * sy + dy;
            b.r *= avg_s;
        }
        Component::Shape(s) => {
            for ring in &mut s.rings {
                ring.iter_mut().for_each(map_pt);
            }
            if scaled && s.stroke_width > 0.0 {
                s.stroke_width *= avg_s;
            }
        }
        Component::Pie(p) => {
            p.cx = p.cx * sx + dx;
            p.cy = p.cy * sy + dy;
            p.r *= avg_s;
            p.ir *= avg_s;
        }
        Component::Sector(s) => {
            s.cx = s.cx * sx + dx;
            s.cy = s.cy * sy + dy;
            s.r *= avg_s;
            s.ir *= avg_s;
        }
        Component::Ribbon(r) => {
            r.cx = r.cx * sx + dx;
            r.cy = r.cy * sy + dy;
            r.r *= avg_s;
        }
        Component::Text(t) => {
            if scaled || t.transform.is_some() {
                let mut prefix = format!("translate({},{})", format_float(dx), format_float(dy));
                if scaled {
                    prefix.push_str(&format!(
                        " scale({},{})",
                        format_float(sx),
                        format_float(sy)
                    ));
                }
                if let Some(prev) = t.transform.take() {
                    t.transform = Some(format!("{prefix} {prev}"));
                } else {
                    t.transform = Some(prefix);
                }
            } else {
                if let Some(x) = t.x.as_mut() {
                    *x += dx;
                } else {
                    t.x = Some(dx);
                }
                if let Some(y) = t.y.as_mut() {
                    *y += dy;
                } else {
                    t.y = Some(dy);
                }
            }
        }
        Component::RawPath(r) => {
            if !scaled {
                r.offset.0 += dx;
                r.offset.1 += dy;
            } else {
                let cmds = super::sketch::parse_svg_path_cmds(&r.d);
                let ox = r.offset.0 * sx + dx;
                let oy = r.offset.1 * sy + dy;
                let mut out_d = String::with_capacity(r.d.len());
                let mut pb = PathBuilder::new(&mut out_d);
                for cmd in cmds {
                    match cmd {
                        PathCmd::MoveTo(x, y) => pb.move_to(x * sx + ox, y * sy + oy),
                        PathCmd::LineTo(x, y) => pb.line_to(x * sx + ox, y * sy + oy),
                        PathCmd::CubicTo(x1, y1, x2, y2, x, y) => pb.cubic_to(
                            x1 * sx + ox,
                            y1 * sy + oy,
                            x2 * sx + ox,
                            y2 * sy + oy,
                            x * sx + ox,
                            y * sy + oy,
                        ),
                        PathCmd::QuadTo(x1, y1, x, y) => {
                            pb.quad_to(x1 * sx + ox, y1 * sy + oy, x * sx + ox, y * sy + oy)
                        }
                        PathCmd::ArcTo {
                            rx,
                            ry,
                            rot,
                            large_arc,
                            sweep,
                            x,
                            y,
                        } => pb.arc_to(
                            rx * sx,
                            ry * sy,
                            rot,
                            u8::from(large_arc),
                            u8::from(sweep),
                            x * sx + ox,
                            y * sy + oy,
                        ),
                        PathCmd::Close => pb.close(),
                    }
                }
                r.d = out_d;
                r.offset = (0.0, 0.0);
                if r.stroke_width > 0.0 {
                    r.stroke_width *= avg_s;
                }
            }
        }
        Component::Axis(a) => {
            a.left = a.left * sx + dx;
            a.top = a.top * sy + dy;
            a.width *= sx;
            a.height *= sy;
            if scaled {
                a.tick_length *= avg_s;
                a.name_gap *= avg_s;
                a.font_size *= avg_s;
                if a.stroke_width > 0.0 {
                    a.stroke_width *= avg_s;
                }
            }
        }
        Component::Grid(g) => {
            g.left = g.left * sx + dx;
            g.right = g.right * sx + dx;
            g.top = g.top * sy + dy;
            g.bottom = g.bottom * sy + dy;
            if scaled && g.stroke_width > 0.0 {
                g.stroke_width *= avg_s;
            }
        }
        Component::Legend(l) => {
            l.left = l.left * sx + dx;
            l.top = l.top * sy + dy;
            if scaled {
                l.font_size *= avg_s;
            }
        }
        Component::LinkOpen { .. }
        | Component::LinkClose
        | Component::GroupOpen { .. }
        | Component::GroupClose => {}
    }
}

/// Renders a single component into the shared output sink. Shared across plain
/// SVG streaming and element-tree construction so per-variant dispatch lives in
/// one place.
fn emit_component_with_options(
    c: &Component,
    sink: &mut impl TagSink,
    grad_seen: Option<&mut HashSet<String>>,
    default_font: Option<&str>,
    text_as_paths: bool,
    retain_transparent: bool,
) -> Result<()> {
    match c {
        Component::Line(c) => c.emit_svg(sink),
        Component::Rect(c) => c.emit_svg(sink, grad_seen),
        Component::Arrow(c) => c.emit_svg(sink),
        Component::Bubble(c) => c.emit_svg(sink),
        Component::Polyline(c) => c.emit_svg(sink),
        Component::Circle(c) => c.emit_svg(sink),
        Component::Polygon(c) => c.emit_svg(sink, grad_seen),
        Component::Text(c) => c.emit_svg_with_options(sink, default_font, text_as_paths),
        Component::SmoothLine(c) => c.emit_svg(sink),
        Component::MonotoneSmoothLine(c) => c.emit_svg_monotone(sink),
        Component::StraightLine(c) => c.emit_svg(sink),
        Component::SmoothLineFill(c) => c.emit_svg(sink, grad_seen),
        Component::MonotoneSmoothLineFill(c) => c.emit_svg_monotone(sink, grad_seen),
        Component::SmoothBand(c) => c.emit_svg(sink),
        Component::MonotoneSmoothBand(c) => c.emit_svg_monotone(sink),
        Component::StraightLineFill(c) => c.emit_svg(sink, grad_seen),
        Component::Grid(c) => c.emit_svg(sink),
        Component::Axis(c) => {
            c.emit_svg_with_flags(sink, default_font, text_as_paths, retain_transparent)?
        }
        Component::Legend(c) => c.emit_svg_with_options(sink, default_font, false, text_as_paths),
        Component::Pie(c) => c.emit_svg(sink, grad_seen),
        Component::Sector(c) => c.emit_svg(sink, grad_seen),
        Component::Ribbon(c) => c.emit_svg(sink, grad_seen),
        Component::Shape(c) => c.emit_svg(sink),
        Component::RawPath(c) => c.emit_svg(sink),
        Component::LinkOpen {
            href,
            target,
            tooltip,
        } => emit_link_open(sink, href, target.as_deref(), tooltip.as_deref()),
        Component::LinkClose => sink.close_container("a"),
        Component::GroupOpen {
            class,
            style,
            title,
        } => emit_group_open(sink, class.as_deref(), style.as_deref(), title.as_deref()),
        Component::GroupClose => sink.close_container(TAG_GROUP),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::Canvas;
    use crate::{
        Align, Axis, Color, Component, DEFAULT_FONT_FAMILY, Fill, Grid, Legend, LegendCategory,
        Line, Polyline, RawPath, Rect, SmoothLine, SmoothLineFill, StraightLine, StraightLineFill,
        Symbol, Text, TextSpan, convert_to_points,
    };
    use pretty_assertions::assert_eq;
    #[test]
    fn canvas_width_height() {
        let mut c = Canvas::new(400.0, 300.0);

        assert_eq!("(0,0,0,0)", c.margin.to_string());
        assert_eq!(400.0, c.width());
        assert_eq!(300.0, c.height());
        c = c.child((5.0, 10.0, 15.0, 20.0).into());
        assert_eq!("(5,10,15,20)", c.margin.to_string());
        assert_eq!(380.0, c.width());
        assert_eq!(270.0, c.height());
    }
    #[test]
    fn canvas_line() {
        let mut c = Canvas::new(400.0, 300.0);
        let b = c.line(Line {
            color: Some((0, 0, 0).into()),
            left: 5.0,
            top: 5.0,
            right: 50.0,
            bottom: 20.0,
            ..Default::default()
        });
        assert_eq!("(5,5,50,20)", b.to_string());
        assert_eq!(
            r###"<svg width="400" height="300" viewBox="0 0 400 300" xmlns="http://www.w3.org/2000/svg"><line x1="5" y1="5" x2="50" y2="20" stroke="#000"/></svg>"###,
            c.svg().unwrap()
        );
    }
    #[test]
    fn canvas_rect() {
        let mut c = Canvas::new(400.0, 300.0);
        let b = c.rect(Rect {
            color: Some((0, 0, 0).into()),
            fill: Some(Fill::Solid((0, 255, 0).into())),
            left: 10.0,
            top: 10.0,
            width: 100.0,
            height: 30.0,
            rx: Some(3.0),
            ry: Some(5.0),
            ..Default::default()
        });
        assert_eq!("(10,10,110,40)", b.to_string());
        assert_eq!(
            r###"<svg width="400" height="300" viewBox="0 0 400 300" xmlns="http://www.w3.org/2000/svg"><rect x="10" y="10" width="100" height="30" rx="3" ry="5" stroke="#000" fill="#0F0"/></svg>"###,
            c.svg().unwrap()
        );
    }
    #[test]
    fn canvas_polyline() {
        let mut c = Canvas::new(400.0, 300.0);
        let b = c.polyline(Polyline {
            color: Some((0, 0, 0).into()),
            stroke_width: 1.0,
            points: convert_to_points(&[(1.0, 5.0), (30.0, 60.0), (50.0, 10.0), (70.0, 40.0)]),
            ..Default::default()
        });
        assert_eq!("(1,5,70,60)", b.to_string());
        assert_eq!(
            r###"<svg width="400" height="300" viewBox="0 0 400 300" xmlns="http://www.w3.org/2000/svg"><polyline fill="none" points="1,5 30,60 50,10 70,40" stroke="#000"/></svg>"###,
            c.svg().unwrap()
        );
    }
    #[test]
    fn canvas_text() {
        let mut c = Canvas::new(400.0, 300.0);
        let b = c.text(Text {
            text: "Hello World!".to_string(),
            font_family: Some(DEFAULT_FONT_FAMILY.to_string()),
            font_size: Some(14.0),
            font_color: Some((0, 0, 0).into()),
            font_weight: Some("bold".to_string()),
            line_height: Some(30.0),
            ..Default::default()
        });
        assert_eq!("(0,0,79,30)", b.to_string());
        assert_eq!(
            r###"<svg width="400" height="300" viewBox="0 0 400 300" xmlns="http://www.w3.org/2000/svg"><text font-size="14" x="0" y="0" dy="15" font-weight="bold" dominant-baseline="middle" font-family="Roboto" fill="#000">Hello World!</text></svg>"###,
            c.svg().unwrap()
        );
    }
    #[test]
    fn canvas_smooth_line() {
        let mut c = Canvas::new(400.0, 300.0);
        let b = c.smooth_line(SmoothLine {
            color: Some((0, 0, 0).into()),
            points: convert_to_points(&[
                (10.0, 10.0),
                (30.0, 50.0),
                (50.0, 80.0),
                (70.0, 20.0),
                (90.0, 40.0),
            ]),
            stroke_width: 1.0,
            symbol: Some(Symbol::Circle(3.0, Some((0, 255, 0).into()))),
            ..Default::default()
        });
        assert_eq!("(10,10,90,80)", b.to_string());
        assert_eq!(
            r###"<svg width="400" height="300" viewBox="0 0 400 300" xmlns="http://www.w3.org/2000/svg"><g stroke="#000"><path d="M10 10c5 10 14.5 30.3 20 40 4.5 7.8 16.4 32.7 20 30 6.4-4.8 13.1-53.1 20-60 3.1-3.1 15 15 20 20" fill="none"/><g fill="#0F0"><circle cx="10" cy="10" r="3"/><circle cx="30" cy="50" r="3"/><circle cx="50" cy="80" r="3"/><circle cx="70" cy="20" r="3"/><circle cx="90" cy="40" r="3"/></g></g></svg>"###,
            c.svg().unwrap()
        );
    }
    #[test]
    fn canvas_straight_line() {
        let mut c = Canvas::new(400.0, 300.0);
        let b = c.straight_line(StraightLine {
            color: Some((0, 0, 0).into()),
            points: convert_to_points(&[
                (10.0, 10.0),
                (30.0, 50.0),
                (50.0, 80.0),
                (70.0, 20.0),
                (90.0, 40.0),
            ]),
            stroke_width: 1.0,
            symbol: Some(Symbol::Circle(3.0, Some((0, 255, 0).into()))),
            ..Default::default()
        });
        assert_eq!("(10,10,90,80)", b.to_string());
        assert_eq!(
            r###"<svg width="400" height="300" viewBox="0 0 400 300" xmlns="http://www.w3.org/2000/svg"><g stroke="#000"><path d="M10 10l20 40 20 30 20-60 20 20" fill="none"/><g fill="#0F0"><circle cx="10" cy="10" r="3"/><circle cx="30" cy="50" r="3"/><circle cx="50" cy="80" r="3"/><circle cx="70" cy="20" r="3"/><circle cx="90" cy="40" r="3"/></g></g></svg>"###,
            c.svg().unwrap()
        );
    }

    #[test]
    fn canvas_smooth_line_fill() {
        let mut c = Canvas::new(400.0, 300.0);
        let b = c.smooth_line_fill(SmoothLineFill {
            fill: Fill::Solid((0, 0, 0).into()),
            points: convert_to_points(&[
                (10.0, 10.0),
                (30.0, 50.0),
                (50.0, 80.0),
                (70.0, 20.0),
                (90.0, 40.0),
            ]),
            bottom: 150.0,
        });
        assert_eq!("(10,10,90,150)", b.to_string());
        assert_eq!(
            r###"<svg width="400" height="300" viewBox="0 0 400 300" xmlns="http://www.w3.org/2000/svg"><path d="M10 10c5 10 14.5 30.3 20 40 4.5 7.8 16.4 32.7 20 30 6.4-4.8 13.1-53.1 20-60 3.1-3.1 15 15 20 20v110H10z" fill="#000"/></svg>"###,
            c.svg().unwrap()
        );
    }
    #[test]
    fn canvas_straight_line_fill() {
        let mut c = Canvas::new(400.0, 300.0);
        let b = c.straight_line_fill(StraightLineFill {
            fill: Fill::Solid((0, 0, 0).into()),
            points: convert_to_points(&[
                (10.0, 10.0),
                (30.0, 50.0),
                (50.0, 80.0),
                (70.0, 20.0),
                (90.0, 40.0),
            ]),
            bottom: 150.0,
            ..Default::default()
        });
        assert_eq!("(10,10,90,150)", b.to_string());
        assert_eq!(
            r###"<svg width="400" height="300" viewBox="0 0 400 300" xmlns="http://www.w3.org/2000/svg"><path d="M10 10l20 40 20 30 20-60 20 20v110H10z" fill="#000"/></svg>"###,
            c.svg().unwrap()
        );
    }
    #[test]
    fn canvas_grid() {
        let mut c = Canvas::new(400.0, 300.0);
        let b = c.grid(Grid {
            left: 10.0,
            top: 10.0,
            right: 390.0,
            bottom: 290.0,
            color: Some((0, 0, 0).into()),
            stroke_width: 1.0,
            verticals: 5,
            hidden_verticals: vec![0],
            horizontals: 6,
            hidden_horizontals: vec![6],
            ..Default::default()
        });
        assert_eq!("(10,10,390,290)", b.to_string());
        assert_eq!(
            r###"<svg width="400" height="300" viewBox="0 0 400 300" xmlns="http://www.w3.org/2000/svg"><path d="M86 10v280M162 10v280M238 10v280M314 10v280M390 10v280M10 10h380M10 56.7h380M10 103.3h380M10 150h380M10 196.7h380M10 243.3h380" stroke="#000"/></svg>"###,
            c.svg().unwrap()
        );
    }
    #[test]
    fn canvas_axis() {
        let mut c = Canvas::new(400.0, 300.0);
        let b = c.axis(Axis {
            data: vec![
                "Mon".to_string(),
                "Tue".to_string(),
                "Wed".to_string(),
                "Thu".to_string(),
                "Fri".to_string(),
                "Sat".to_string(),
                "Sun".to_string(),
            ],
            left: 5.0,
            top: 5.0,
            width: 390.0,
            stroke_color: Some((0, 0, 0).into()),
            ..Default::default()
        });
        assert_eq!("(5,5,395,5)", b.to_string());
        assert_eq!(
            r###"<svg width="400" height="300" viewBox="0 0 400 300" xmlns="http://www.w3.org/2000/svg"><path d="M5 5h390M5 5v5M60.7 5v5m55.7-5v5m55.7-5v5m55.8-5v5m55.7-5v5m55.7-5v5M395 5v5" stroke="#000"/><g font-size="14" font-family="Roboto"><text x="18.9" y="24">Mon</text><text x="76.6" y="24">Tue</text><text x="130.3" y="24">Wed</text><text x="188" y="24">Thu</text><text x="247.7" y="24">Fri</text><text x="300.4" y="24">Sat</text><text x="355.1" y="24">Sun</text></g></svg>"###,
            c.svg().unwrap()
        );

        // split number
        let mut c = Canvas::new(400.0, 300.0);
        let b = c.axis(Axis {
            data: vec![
                "Mon".to_string(),
                "Tue".to_string(),
                "Wed".to_string(),
                "Thu".to_string(),
                "Fri".to_string(),
                "Sat".to_string(),
            ],
            left: 5.0,
            top: 5.0,
            width: 390.0,
            split_number: 3,
            stroke_color: Some((0, 0, 0).into()),
            ..Default::default()
        });
        assert_eq!("(5,5,395,5)", b.to_string());
        assert_eq!(
            r###"<svg width="400" height="300" viewBox="0 0 400 300" xmlns="http://www.w3.org/2000/svg"><path d="M5 5h390M5 5v5M135 5v5M265 5v5M395 5v5" stroke="#000"/><g font-size="14" font-family="Roboto"><text x="23.5" y="24">Mon</text><text x="90.5" y="24">Tue</text><text x="153.5" y="24">Wed</text><text x="220.5" y="24">Thu</text><text x="289.5" y="24">Fri</text><text x="351.5" y="24">Sat</text></g></svg>"###,
            c.svg().unwrap()
        );

        // set tick interval
        let mut c = Canvas::new(400.0, 300.0);
        let b = c.axis(Axis {
            data: vec![
                "Mon".to_string(),
                "Tue".to_string(),
                "Wed".to_string(),
                "Thu".to_string(),
                "Fri".to_string(),
                "Sat".to_string(),
                "Sun".to_string(),
            ],
            left: 5.0,
            top: 5.0,
            width: 390.0,
            tick_interval: 2,
            stroke_color: Some((0, 0, 0).into()),
            ..Default::default()
        });
        assert_eq!("(5,5,395,5)", b.to_string());
        assert_eq!(
            r###"<svg width="400" height="300" viewBox="0 0 400 300" xmlns="http://www.w3.org/2000/svg"><path d="M5 5h390M5 5v5M116.4 5v5M227.9 5v5M339.3 5v5" stroke="#000"/><g font-size="14" font-family="Roboto"><text x="18.9" y="24">Mon</text><text x="76.6" y="24">Tue</text><text x="130.3" y="24">Wed</text><text x="188" y="24">Thu</text><text x="247.7" y="24">Fri</text><text x="300.4" y="24">Sat</text><text x="355.1" y="24">Sun</text></g></svg>"###,
            c.svg().unwrap()
        );

        // name align left
        let mut c = Canvas::new(400.0, 300.0);
        let b = c.axis(Axis {
            data: vec![
                "Mon".to_string(),
                "Tue".to_string(),
                "Wed".to_string(),
                "Thu".to_string(),
                "Fri".to_string(),
                "Sat".to_string(),
                "Sun".to_string(),
            ],
            left: 20.0,
            top: 5.0,
            width: 360.0,
            stroke_color: Some((0, 0, 0).into()),
            name_align: Align::Left,
            ..Default::default()
        });
        assert_eq!("(20,5,380,5)", b.to_string());
        assert_eq!(
            r###"<svg width="400" height="300" viewBox="0 0 400 300" xmlns="http://www.w3.org/2000/svg"><path d="M20 5h360M20 5v5M71.4 5v5m51.5-5v5m51.4-5v5m51.4-5v5m51.4-5v5m51.5-5v5M380 5v5" stroke="#000"/><g font-size="14" font-family="Roboto"><text x="6" y="24">Mon</text><text x="68" y="24">Tue</text><text x="126" y="24">Wed</text><text x="188" y="24">Thu</text><text x="252" y="24">Fri</text><text x="309" y="24">Sat</text><text x="368" y="24">Sun</text></g></svg>"###,
            c.svg().unwrap()
        );
    }

    #[test]
    fn canvas_legend() {
        let mut c = Canvas::new(400.0, 300.0);
        let b = c.legend(Legend {
            text: "Email".to_string(),
            font_size: 14.0,
            font_family: DEFAULT_FONT_FAMILY.to_string(),
            font_color: Some((0, 0, 0).into()),
            stroke_color: Some((0, 0, 0).into()),
            fill: Some((0, 0, 0).into()),
            left: 10.0,
            top: 10.0,
            category: LegendCategory::Normal,
            ..Default::default()
        });
        assert_eq!("(10,10,71,24)", b.to_string());
        assert_eq!(
            r###"<svg width="400" height="300" viewBox="0 0 400 300" xmlns="http://www.w3.org/2000/svg"><g stroke="#000" stroke-width="2"><line x1="10" y1="20" x2="35" y2="20"/><circle cx="22.5" cy="20" r="5.5" fill="#000"/></g><text font-size="14" x="38" y="24" font-family="Roboto" fill="#000">Email</text></svg>"###,
            c.svg().unwrap()
        );

        let mut c = Canvas::new(400.0, 300.0);
        let b = c.legend(Legend {
            text: "Email".to_string(),
            font_size: 14.0,
            font_family: DEFAULT_FONT_FAMILY.to_string(),
            font_color: Some((0, 0, 0).into()),
            stroke_color: Some((0, 0, 0).into()),
            fill: Some((0, 0, 0).into()),
            left: 10.0,
            top: 10.0,
            category: LegendCategory::Rect,
            ..Default::default()
        });
        assert_eq!("(10,10,71,24)", b.to_string());
        assert_eq!(
            r###"<svg width="400" height="300" viewBox="0 0 400 300" xmlns="http://www.w3.org/2000/svg"><rect x="10" y="15" width="25" height="10" stroke="#000" fill="#000"/><text font-size="14" x="38" y="24" font-family="Roboto" fill="#000">Email</text></svg>"###,
            c.svg().unwrap()
        );
    }

    /// Every chart fixture under `asset/` drawn on one canvas: its path, the
    /// chart's own `svg()` and its `canvas()`. `multi`, the diagrams and data
    /// beside the charts (a GeoJSON map) are left out.
    fn chart_fixtures() -> Vec<(std::path::PathBuf, String, Canvas)> {
        use crate::*;

        fn charted(chart_type: &str, json: &str) -> Option<(String, Canvas)> {
            macro_rules! chart {
                ($chart:ty) => {{
                    let chart = <$chart>::from_json(json).ok()?;
                    Some((chart.svg().unwrap(), chart.canvas().unwrap()))
                }};
            }
            match chart_type {
                "bar" => chart!(BarChart),
                "box_plot" => chart!(BoxPlotChart),
                "bullet" => chart!(BulletChart),
                "calendar" => chart!(CalendarChart),
                "candlestick" => chart!(CandlestickChart),
                "chord" => chart!(ChordChart),
                "funnel" => chart!(FunnelChart),
                "gantt" => chart!(GanttChart),
                "gauge" => chart!(GaugeChart),
                "graph" => chart!(GraphChart),
                "heatmap" => chart!(HeatmapChart),
                "histogram" => chart!(HistogramChart),
                "horizontal_bar" => chart!(HorizontalBarChart),
                "line" => chart!(LineChart),
                "lines" => chart!(LinesChart),
                "map" => chart!(MapChart),
                "parallel" => chart!(ParallelChart),
                "pie" => chart!(PieChart),
                "polar_bar" => chart!(PolarBarChart),
                "radar" => chart!(RadarChart),
                "sankey" => chart!(SankeyChart),
                "scatter" => chart!(ScatterChart),
                "stat" => chart!(StatChart),
                "sunburst" => chart!(SunburstChart),
                "table" => chart!(TableChart),
                "theme_river" => chart!(ThemeRiverChart),
                "timeline" => chart!(TimelineChart),
                "tree" => chart!(TreeChart),
                "treemap" => chart!(TreemapChart),
                "venn" => chart!(VennChart),
                "waterfall" => chart!(WaterfallChart),
                "word_cloud" => chart!(WordCloudChart),
                // multi and the diagrams are not drawn on one canvas.
                _ => None,
            }
        }

        let asset = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("asset");
        let mut paths: Vec<_> = std::fs::read_dir(&asset)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .flat_map(|dir| std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
            .collect();
        paths.sort();
        paths
            .into_iter()
            .filter_map(|path| {
                let dir = path.parent()?.file_name()?.to_str()?.to_string();
                let chart_type = dir.strip_suffix("_chart").unwrap_or(&dir).to_string();
                let json = std::fs::read_to_string(&path).ok()?;
                let (svg, canvas) = charted(&chart_type, &json)?;
                Some((path, svg, canvas))
            })
            .collect()
    }

    /// For every chart fixture under `asset/`, the chart's `svg()` is its
    /// `canvas()` serialised, and a canvas rebuilt from nothing but the
    /// public component list serialises to the same bytes.
    #[test]
    fn components_rebuild_the_chart_svg() {
        use crate::*;
        use std::cell::RefCell;
        use std::rc::Rc;

        let mut checked = 0;
        for (path, svg, canvas) in chart_fixtures() {
            assert_eq!(svg, canvas.svg().unwrap(), "{}", path.display());

            // The list ends with the texts written over the chart, which the
            // canvas keeps apart; the rest is what it serialises.
            let components = canvas.to_components();
            let (vb_w, vb_h) = canvas.view_box();
            let overlays = canvas
                .texts
                .iter()
                .filter_map(|t| t.text(vb_w, vb_h))
                .count();
            let (body, over) = components.split_at(components.len() - overlays);
            assert!(over.iter().all(|c| matches!(c, Component::Text(_))));
            let rebuilt = Canvas {
                components: Rc::new(RefCell::new(body.to_vec())),
                ..canvas.clone()
            };
            assert_eq!(svg, rebuilt.svg().unwrap(), "{}", path.display());
            checked += 1;
        }
        assert!(checked >= 40, "{checked} fixtures checked");
    }

    /// A chart's composites (axes, grids, legend entries) with each one
    /// replaced by its `primitives()`.
    #[cfg(feature = "raster")]
    fn expanded(canvas: &Canvas) -> Canvas {
        use crate::Component;
        use std::cell::RefCell;
        use std::rc::Rc;
        let mut out = Vec::new();
        for c in canvas.components.borrow().iter() {
            match c {
                Component::Axis(a) => out.extend(a.primitives().unwrap()),
                Component::Grid(g) => out.extend(g.primitives()),
                Component::Legend(l) => out.extend(l.primitives()),
                other => out.push(other.clone()),
            }
        }
        Canvas {
            components: Rc::new(RefCell::new(out)),
            ..canvas.clone()
        }
    }

    /// Every axis, grid and legend entry of every chart fixture expands into
    /// lines, rects, circles and texts only.
    #[test]
    fn composites_expand_into_primitives() {
        use crate::Component;
        let mut expanded_any = 0;
        for (path, _, canvas) in chart_fixtures() {
            for c in canvas.components.borrow().iter() {
                let primitives = match c {
                    Component::Axis(a) => a.primitives().unwrap(),
                    Component::Grid(g) => g.primitives(),
                    Component::Legend(l) => l.primitives(),
                    _ => continue,
                };
                assert!(
                    primitives.iter().all(|p| matches!(
                        p,
                        Component::Line(_)
                            | Component::Rect(_)
                            | Component::Circle(_)
                            | Component::Text(_)
                    )),
                    "{}: {c:?}",
                    path.display()
                );
                expanded_any += 1;
            }
            let flat = canvas.to_primitive_components().unwrap();
            assert!(!flat.iter().any(|c| matches!(
                c,
                Component::Axis(_) | Component::Grid(_) | Component::Legend(_)
            )));
        }
        assert!(expanded_any > 100, "{expanded_any} composites expanded");
    }

    /// Drawn from its primitives, every chart fixture rasterises as it does
    /// from its composites: what a renderer built on `primitives()` draws is
    /// what the SVG shows.
    /// Charts on log axes, whose grid and ticks are laid out apart from a
    /// linear axis's: the cases of `tests/robustness.rs`'s log-axis tests.
    #[cfg(feature = "raster")]
    fn log_axis_charts() -> Vec<(std::path::PathBuf, String, Canvas)> {
        use crate::{AxisScale, HorizontalBarChart, LineChart, ScatterChart};
        let mut out = Vec::new();
        for data in [
            vec![100.0],
            vec![1.0, 10.0, 100.0, 1000.0, 10000.0],
            vec![1.0, 100.0, 1e4, 1e6, 1e7],
        ] {
            let mut chart = LineChart::new(
                vec![("A", data.clone()).into()],
                (0..data.len()).map(|i| i.to_string()).collect(),
            );
            chart.y_axis_configs[0].scale = AxisScale::Log(10.0);
            out.push((
                format!("log line {data:?}").into(),
                chart.svg().unwrap(),
                chart.canvas().unwrap(),
            ));
        }
        let mut chart = HorizontalBarChart::new(
            vec![("A", vec![1.0, 1000.0, 10000.0]).into()],
            vec!["a".into(), "b".into(), "c".into()],
        );
        chart.y_axis_configs[0].scale = AxisScale::Log(10.0);
        out.push((
            "log horizontal bar".into(),
            chart.svg().unwrap(),
            chart.canvas().unwrap(),
        ));
        for data in [vec![1.0, 1.0, 10.0, 5.0, 10000.0, 9.0], vec![100.0, 100.0]] {
            let mut chart = ScatterChart::new(vec![("A", data.clone()).into()]);
            chart.x_axis_config.scale = AxisScale::Log(10.0);
            out.push((
                format!("log scatter {data:?}").into(),
                chart.svg().unwrap(),
                chart.canvas().unwrap(),
            ));
        }
        out
    }

    #[cfg(feature = "raster")]
    #[test]
    fn primitives_rasterise_like_their_composites() {
        let mut checked = 0;
        let mut log_checked = 0;
        let log = log_axis_charts();
        let log_n = log.len();
        for (path, svg, canvas) in chart_fixtures().into_iter().chain(log) {
            // Sketch mode draws each shape with seeded jitter, so shapes drawn
            // apart jitter differently: it is the plain SVG that is compared.
            if canvas.sketch.is_some() {
                continue;
            }
            let from_primitives = expanded(&canvas).svg().unwrap();
            if from_primitives == svg {
                continue;
            }
            let (w, h, a) = crate::svg_to_rgba(&svg, None, None).unwrap();
            let (w2, h2, b) = crate::svg_to_rgba(&from_primitives, None, None).unwrap();
            assert_eq!((w, h), (w2, h2), "{}", path.display());
            // Separate lines anti-alias their joints a little differently
            // from one path of segments; nothing else may differ.
            let differ = a
                .as_chunks::<4>()
                .0
                .iter()
                .zip(b.as_chunks::<4>().0)
                .filter(|(p, q)| p.iter().zip(q.iter()).any(|(x, y)| x.abs_diff(*y) > 32))
                .count();
            let share = differ as f64 / (w as f64 * h as f64);
            assert!(
                share < 0.002,
                "{}: {differ} pixels ({:.3}%) differ",
                path.display(),
                share * 100.0
            );
            if path.to_string_lossy().starts_with("log ") {
                log_checked += 1;
            }
            checked += 1;
        }
        assert!(checked >= 30, "{checked} fixtures checked");
        assert_eq!(log_n, log_checked, "every log-axis chart compared");
    }

    fn assert_elements_equal(
        a: &crate::charts::compact::Element<'_>,
        b: &crate::charts::compact::Element<'_>,
        label: &str,
    ) {
        assert_eq!(a.name, b.name, "{label}: element tag mismatch");
        assert_eq!(a.attrs, b.attrs, "{label}: attrs mismatch on <{}>", a.name);
        assert_eq!(
            a.children.len(),
            b.children.len(),
            "{label}: child count mismatch on <{}>",
            a.name
        );
        for (idx, (ca, cb)) in a.children.iter().zip(b.children.iter()).enumerate() {
            match (ca, cb) {
                (
                    crate::charts::compact::Node::Text(ta),
                    crate::charts::compact::Node::Text(tb),
                ) => {
                    assert_eq!(ta, tb, "{label}: text child {idx} inside <{}>", a.name);
                }
                (
                    crate::charts::compact::Node::Element(ea),
                    crate::charts::compact::Node::Element(eb),
                ) => assert_elements_equal(ea, eb, label),
                _ => panic!("{label}: child {idx} kind mismatch inside <{}>", a.name),
            }
        }
    }

    #[test]
    fn tree_sink_matches_compact_parse_and_direct_compact_matches_post_pass() {
        use crate::{BarChart, LineChart, MultiChart};

        #[cfg_attr(not(feature = "mermaid"), allow(unused_mut))]
        let mut canvases: Vec<(&str, Canvas)> = vec![
            (
                "line_area_gradient",
                LineChart::from_json(
                    r##"{"title_text":"Area","series_smooth":true,"series_fill":true,"series_list":[{"name":"A","data":[3,5,2,6]},{"name":"B","data":[1,4,6,2]}],"x_axis_data":["a","b","c","d"]}"##,
                )
                .unwrap()
                .canvas()
                .unwrap(),
            ),
            (
                "bar_tooltip_style",
                BarChart::from_json(
                    r##"{"title_text":"Bars","tooltip_show":true,"x_axis_data":["a","b","c"],"series_list":[{"name":"A","data":[3,5,2],"label_show":true}]}"##,
                )
                .unwrap()
                .canvas()
                .unwrap(),
            ),
            (
                "bar_sketch",
                BarChart::from_json(
                    r##"{"sketch":true,"x_axis_data":["a","b","c"],"series_list":[{"name":"A","data":[3,5,2]}]}"##,
                )
                .unwrap()
                .canvas()
                .unwrap(),
            ),
            (
                "multi_sub_canvases",
                MultiChart::from_json(
                    r##"{"columns":2,"child_charts":[{"type":"bar","series_list":[{"name":"A","data":[1,2]}],"x_axis_data":["a","b"]},{"type":"pie","series_list":[{"name":"X","data":[3]},{"name":"Y","data":[7]}]}]}"##,
                )
                .unwrap()
                .canvas()
                .unwrap(),
            ),
            (
                "rich_spans_and_gradient_rects",
                {
                    let mut c = Canvas::new(200.0, 80.0);
                    let grad = Fill::LinearGradient {
                        start_color: (255, 0, 0).into(),
                        end_color: (0, 0, 255).into(),
                        angle: 0.0,
                    };
                    c.rect(Rect {
                        fill: Some(grad),
                        left: 10.0,
                        top: 10.0,
                        width: 20.0,
                        height: 20.0,
                        ..Default::default()
                    });
                    c.rect(Rect {
                        fill: Some(grad),
                        left: 40.0,
                        top: 10.0,
                        width: 20.0,
                        height: 20.0,
                        ..Default::default()
                    });
                    for t in sample_rich_span_texts((0, 0, 0).into()) {
                        c.text(t);
                    }
                    c
                },
            ),
        ];

        #[cfg(feature = "mermaid")]
        {
            canvases.push((
                "mermaid_accessibility",
                crate::MermaidChart::new(
                    "flowchart LR\n  accTitle: Auth <Title> & 'Quote'\n  accDescr: Checks A < B & 'C'\n  A[Client] --> B[Server]",
                )
                .layout_canvas()
                .unwrap()
                .0,
            ));
            canvases.push((
                "mermaid_animated_style",
                crate::MermaidChart::from_json(
                    r#"{"source":"flowchart LR\n  A-->B","animation":{"duration":400}}"#,
                )
                .unwrap()
                .layout_canvas()
                .unwrap()
                .0,
            ));
        }

        for (label, canvas) in canvases {
            let mut direct_tree = canvas.to_element_tree_with_style(None).unwrap();
            let plain_svg = canvas.svg().unwrap();
            let parsed_tree = crate::charts::compact::parse(&plain_svg).unwrap();
            assert_elements_equal(&direct_tree, &parsed_tree, label);

            crate::charts::compact::compact_element_tree(&mut direct_tree);
            let mut serialized_direct = String::new();
            crate::charts::compact::serialize(&direct_tree, &mut serialized_direct);
            let expected_compact = crate::compact_svg(&plain_svg);
            assert_eq!(expected_compact, serialized_direct, "{label}: compact tree");

            let mut compact_canvas = canvas.clone();
            compact_canvas.compact = true;
            assert_eq!(
                expected_compact,
                compact_canvas.svg().unwrap(),
                "{label}: canvas.compact = true"
            );
        }
    }

    #[test]
    fn to_primitive_components_handles_sketch_text_paths_tips_and_sub_canvases() {
        use crate::{BarChart, Component, MultiChart};

        // 1. Sketch mode lowers bars/grid/axes to hand-drawn RawPaths.
        let sketch_canvas = BarChart::from_json(
            r##"{"sketch":true,"x_axis_data":["Mon","Tue"],"series_list":[{"name":"S","data":[10,20]}]}"##,
        )
        .unwrap()
        .canvas()
        .unwrap();
        let sketch_prims = sketch_canvas.to_primitive_components().unwrap();
        assert!(
            sketch_prims
                .iter()
                .any(|c| matches!(c, Component::RawPath(r) if r.d.contains(" C "))),
            "sketch primitives should contain lowered cubic RawPaths"
        );
        assert!(
            !sketch_prims.iter().any(|c| matches!(
                c,
                Component::Axis(_) | Component::Grid(_) | Component::Legend(_)
            )),
            "composites must be expanded in sketch primitives"
        );
        assert!(
            !sketch_prims
                .iter()
                .any(|c| matches!(c, Component::Rect(r) if r.width < 100.0 && r.height < 200.0)),
            "sketch data bars must be lowered rather than emitted as raw data Rects"
        );

        // 2. text_as_paths lowers every label into RawPath outlines with zero Text left.
        let paths_canvas = BarChart::from_json(
            r##"{"title_text":"Paths","text_as_paths":true,"x_axis_data":["A","B"],"series_list":[{"name":"S","data":[4,8]}]}"##,
        )
        .unwrap()
        .canvas()
        .unwrap();
        let path_prims = paths_canvas.to_primitive_components().unwrap();
        assert!(
            !path_prims.iter().any(|c| matches!(c, Component::Text(_))),
            "text_as_paths primitives must contain zero Component::Text"
        );
        assert!(
            path_prims
                .iter()
                .any(|c| matches!(c, Component::RawPath(r) if !r.d.is_empty())),
            "text_as_paths primitives must contain glyph outline RawPaths"
        );

        // 3. tooltip.show strips CSS `:hover`-only `.ct-tip` texts.
        let tip_canvas = BarChart::from_json(
            r##"{"tooltip_show":true,"x_axis_data":["A","B"],"series_list":[{"name":"S","data":[4,8]}]}"##,
        )
        .unwrap()
        .canvas()
        .unwrap();
        assert!(tip_canvas.svg().unwrap().contains("ct-tip"));
        let tip_prims = tip_canvas.to_primitive_components().unwrap();
        assert!(
            !tip_prims.iter().any(|c| matches!(
                c,
                Component::Text(t) if t.class.as_deref().is_some_and(|cl| cl.contains("ct-tip"))
            )),
            "standalone primitives must strip hover-only .ct-tip labels"
        );

        // 4. MultiChart flattens sub_canvases into translated root primitives.
        let multi = MultiChart::from_json(
            r##"{"columns":2,"child_charts":[{"type":"bar","series_list":[{"name":"A","data":[3,6]}],"x_axis_data":["x","y"]},{"type":"pie","series_list":[{"name":"P","data":[4]},{"name":"Q","data":[6]}]}]}"##,
        )
        .unwrap()
        .canvas()
        .unwrap();
        let multi_prims = multi.to_primitive_components().unwrap();
        assert!(
            !multi_prims.iter().any(|c| matches!(
                c,
                Component::Axis(_) | Component::Grid(_) | Component::Legend(_)
            )),
            "MultiChart primitives must expand every child composite"
        );
        assert!(multi_prims.iter().any(|c| matches!(c, Component::Pie(_))));
        assert!(multi_prims.iter().any(|c| matches!(c, Component::Rect(_))));
    }

    fn sample_rich_span_texts(col: Color) -> [Text; 2] {
        [
            Text {
                x: Some(10.0),
                y: Some(50.0),
                font_color: Some(col),
                spans: vec![
                    TextSpan {
                        text: "Hello ".to_string(),
                        bold: false,
                        italic: false,
                    },
                    TextSpan {
                        text: "world".to_string(),
                        bold: true,
                        italic: false,
                    },
                    TextSpan {
                        text: " now".to_string(),
                        bold: false,
                        italic: false,
                    },
                ],
                ..Default::default()
            },
            Text {
                x: Some(10.0),
                y: Some(68.0),
                font_color: Some(col),
                spans: vec![
                    TextSpan {
                        text: "Hello".to_string(),
                        bold: true,
                        italic: false,
                    },
                    TextSpan {
                        text: " ".to_string(),
                        bold: false,
                        italic: false,
                    },
                    TextSpan {
                        text: "world".to_string(),
                        bold: false,
                        italic: true,
                    },
                ],
                ..Default::default()
            },
        ]
    }

    #[test]
    fn text_spans_and_raw_path_sketch_preserve_spaces_and_escape_quotes() {
        use crate::SketchConfig;
        use crate::charts::adaptive::merge_adaptive_canvases;

        let build = |col: Color| {
            let mut c = Canvas::new(200.0, 80.0);
            c.retain_transparent = true;
            for t in sample_rich_span_texts(col) {
                c.text(t);
            }
            c
        };

        let light = build((0, 0, 0).into());
        let dark = build((255, 255, 255).into());
        for compact in [false, true] {
            let svg = merge_adaptive_canvases(&light, &dark, compact).unwrap();
            assert!(
                svg.contains(r#">Hello <tspan font-weight="bold">world</tspan> now</text>"#),
                "compact={compact}: {svg}"
            );
            assert!(
                svg.contains(r#"><tspan font-weight="bold">Hello</tspan> <tspan font-style="italic">world</tspan></text>"#),
                "compact={compact}: {svg}"
            );
        }

        // Sketch roughness 0.0 also routes RawPath `d` through escaped emission.
        let mut sc = Canvas::new(100.0, 50.0);
        sc.sketch = Some(SketchConfig {
            roughness: 0.0,
            ..Default::default()
        });
        sc.raw_path(RawPath {
            d: r#"M0 0" onclick="alert(1)"#.to_string(),
            stroke: Some((0, 0, 0).into()),
            stroke_width: 1.0,
            ..Default::default()
        });
        let plain_sketch = sc.svg().unwrap();
        assert!(
            plain_sketch.contains(r#"d="M0 0&quot; onclick=&quot;alert(1)""#),
            "{plain_sketch}"
        );
        sc.compact = true;
        let compact_sketch = sc.svg().unwrap();
        assert!(
            compact_sketch.contains(r#"d="M0 0&quot; onclick=&quot;alert(1)""#),
            "{compact_sketch}"
        );
    }

    #[test]
    fn axis_default_text_as_paths_lowers_to_black_raw_path() {
        let mut c = Canvas::new(300.0, 80.0);
        c.text_as_paths = true;
        c.axis(Axis {
            data: vec!["Alpha".to_string(), "Beta".to_string()],
            width: 200.0,
            height: 30.0,
            ..Default::default()
        });
        let prims = c.to_primitive_components().unwrap();
        let text_paths: Vec<&RawPath> = prims
            .iter()
            .filter_map(|comp| match comp {
                Component::RawPath(rp) if rp.stroke_width == 0.0 => Some(rp),
                _ => None,
            })
            .collect();
        assert!(!text_paths.is_empty());
        for rp in text_paths {
            assert_eq!(rp.fill, Some(Color::black()), "{rp:?}");
        }
    }

    #[test]
    fn sub_canvases_precede_root_overlay_texts_in_components_and_primitives() {
        use crate::{BarChart, MultiChart};

        let multi = MultiChart::from_json(
            r#"{
                "texts": [{"text": "RootOverlay", "left": 12, "top": 10}],
                "child_charts": [
                    {
                        "type": "bar",
                        "title_text": "ChildBar",
                        "x_axis_data": ["A", "B"],
                        "series_list": [{"name": "S", "data": [10, 20]}]
                    }
                ]
            }"#,
        )
        .unwrap();
        let root_canvas = multi.canvas().unwrap();

        let comps = root_canvas.to_components();
        assert!(
            matches!(comps.last(), Some(Component::Text(t)) if t.text == "RootOverlay"),
            "root overlay text must be last in to_components(): {comps:?}"
        );
        assert!(
            comps.iter().any(|c| matches!(c, Component::Axis(_))),
            "child components should be flattened into to_components()"
        );

        let prims = root_canvas.to_primitive_components().unwrap();
        assert!(
            matches!(prims.last(), Some(Component::Text(t)) if t.text == "RootOverlay"),
            "root overlay text must be last in to_primitive_components(): {prims:?}"
        );
        assert!(
            prims.iter().any(|c| matches!(c, Component::Line(_))),
            "child axis/grid primitives should precede root overlay"
        );

        // Also verify with root text_as_paths: true when a manual child canvas uses text_as_paths: false.
        let mut parent = Canvas::new(400.0, 200.0);
        parent.text_as_paths = true;
        let bar = BarChart::new(
            vec![("S", vec![5.0, 10.0]).into()],
            vec!["X".into(), "Y".into()],
        )
        .canvas()
        .unwrap();
        parent.push_sub_canvas(bar);
        parent.set_texts(vec![super::OverlayText {
            config: crate::TextConfig {
                text: "OverlayPath".to_string(),
                left: Some(10.0),
                top: Some(10.0),
                font: crate::FontConfig {
                    size: 14.0,
                    ..Default::default()
                },
                ..Default::default()
            },
            font_family: DEFAULT_FONT_FAMILY.to_string(),
        }]);
        let path_prims = parent.to_primitive_components().unwrap();
        assert!(
            !path_prims.iter().any(|c| matches!(c, Component::Text(_))),
            "expected all texts converted to RawPath"
        );
        let first_text_only_svg = parent.texts[0]
            .text(400.0, 200.0)
            .unwrap()
            .to_path_d(None, None);
        assert!(
            matches!(
                path_prims.last(),
                Some(Component::RawPath(rp)) if rp.d == first_text_only_svg
            ),
            "root overlay RawPath must be painted last"
        );
    }

    #[test]
    fn sub_canvas_view_box_uses_uniform_xmid_ymid_meet_scaling_and_guards_invalid() {
        // Non-square viewBox (100x50) placed into 200x200 at (10, 20):
        // s = min(200/100, 200/50) = 2.0, dx = 10 + (200 - 200)*0.5 = 10, dy = 20 + (200 - 100)*0.5 = 70.
        let mut child = Canvas::new_width_xy(200.0, 200.0, 10.0, 20.0);
        child.view_box = Some((100.0, 50.0));
        child.rect(Rect {
            fill: Some(Color::from((84, 112, 198)).into()),
            left: 5.0,
            top: 4.0,
            width: 20.0,
            height: 10.0,
            ..Default::default()
        });
        let mut root = Canvas::new(300.0, 300.0);
        root.push_sub_canvas(child);

        for list in [
            root.to_components(),
            root.to_primitive_components().unwrap(),
        ] {
            let Some(Component::Rect(r)) = list.first() else {
                panic!("expected transformed Rect: {list:?}");
            };
            assert!((r.left - 20.0).abs() < 1e-4, "left={}", r.left);
            assert!((r.top - 78.0).abs() < 1e-4, "top={}", r.top);
            assert!((r.width - 40.0).abs() < 1e-4, "width={}", r.width);
            assert!((r.height - 20.0).abs() < 1e-4, "height={}", r.height);
        }

        // Invalid/non-positive viewBox falls back to s = 1.0 and offset (child.x, child.y).
        for bad_vb in [(0.0, 50.0), (100.0, -5.0), (f32::NAN, 50.0)] {
            let mut bad_child = Canvas::new_width_xy(200.0, 200.0, 12.0, 18.0);
            bad_child.view_box = Some(bad_vb);
            bad_child.rect(Rect {
                fill: Some(Color::black().into()),
                left: 3.0,
                top: 4.0,
                width: 10.0,
                height: 20.0,
                ..Default::default()
            });
            let mut bad_root = Canvas::new(300.0, 300.0);
            bad_root.push_sub_canvas(bad_child);
            let prims = bad_root.to_primitive_components().unwrap();
            let Some(Component::Rect(r)) = prims.first() else {
                panic!("expected fallback Rect for {bad_vb:?}");
            };
            assert!((r.left - 15.0).abs() < 1e-4);
            assert!((r.top - 22.0).abs() < 1e-4);
            assert!((r.width - 10.0).abs() < 1e-4);
            assert!((r.height - 20.0).abs() < 1e-4);
        }
    }

    #[test]
    fn multi_ring_shape_holes_keep_opposite_winding_in_sketch_and_primitives() {
        use crate::{Point, Shape, SketchConfig};

        let subpath_signed_area = |cmds: &[crate::charts::path::PathCmd]| -> Vec<f32> {
            let mut areas = Vec::new();
            let mut cur_pts: Vec<Point> = Vec::new();
            for cmd in cmds {
                match *cmd {
                    crate::charts::path::PathCmd::MoveTo(x, y) => {
                        if cur_pts.len() >= 3 {
                            let mut a = 0.0_f32;
                            for i in 0..cur_pts.len() {
                                let p0 = cur_pts[i];
                                let p1 = cur_pts[(i + 1) % cur_pts.len()];
                                a += p0.x * p1.y - p1.x * p0.y;
                            }
                            areas.push(a);
                        }
                        cur_pts.clear();
                        cur_pts.push(Point { x, y });
                    }
                    crate::charts::path::PathCmd::LineTo(x, y) => {
                        cur_pts.push(Point { x, y });
                    }
                    crate::charts::path::PathCmd::CubicTo(_, _, _, _, x, y) => {
                        cur_pts.push(Point { x, y });
                    }
                    crate::charts::path::PathCmd::QuadTo(_, _, x, y) => {
                        cur_pts.push(Point { x, y });
                    }
                    crate::charts::path::PathCmd::ArcTo { x, y, .. } => {
                        cur_pts.push(Point { x, y });
                    }
                    crate::charts::path::PathCmd::Close => {}
                }
            }
            if cur_pts.len() >= 3 {
                let mut a = 0.0_f32;
                for i in 0..cur_pts.len() {
                    let p0 = cur_pts[i];
                    let p1 = cur_pts[(i + 1) % cur_pts.len()];
                    a += p0.x * p1.y - p1.x * p0.y;
                }
                areas.push(a);
            }
            areas
        };

        // Both exterior and hole wound in the same direction (CCW / positive).
        let outer = vec![
            Point { x: 10.0, y: 10.0 },
            Point { x: 110.0, y: 10.0 },
            Point { x: 110.0, y: 110.0 },
            Point { x: 10.0, y: 110.0 },
        ];
        let hole = vec![
            Point { x: 35.0, y: 35.0 },
            Point { x: 85.0, y: 35.0 },
            Point { x: 85.0, y: 85.0 },
            Point { x: 35.0, y: 85.0 },
        ];

        let mut c = Canvas::new(120.0, 120.0);
        c.sketch = Some(SketchConfig::default());
        c.shape(Shape {
            fill: Some((84, 112, 198).into()),
            rings: vec![outer, hole],
            ..Default::default()
        });

        let prims = c.to_primitive_components().unwrap();
        let fill_rp = prims
            .iter()
            .find_map(|comp| match comp {
                Component::RawPath(rp) if rp.fill.is_some() => Some(rp),
                _ => None,
            })
            .expect("expected lowered fill RawPath");
        let cmds = super::super::sketch::parse_svg_path_cmds(&fill_rp.d);
        let areas = subpath_signed_area(&cmds);
        assert_eq!(2, areas.len(), "{:?}", fill_rp.d);
        assert!(
            areas[0] * areas[1] < 0.0,
            "outer and hole subpaths must have opposite winding: {areas:?}"
        );

        #[cfg(feature = "png")]
        {
            // Confirm RawPath serialized standalone (nonzero fill rule) keeps center (60, 60) hollow.
            let mut rp_svg = String::from(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="120">"#,
            );
            fill_rp.write_svg(&mut rp_svg);
            rp_svg.push_str("</svg>");
            let (w, h, rgba) = crate::svg_to_rgba(&rp_svg, None, None).unwrap();
            assert_eq!((w, h), (120, 120));
            let center_alpha = rgba[(60 * 120 + 60) * 4 + 3];
            assert_eq!(
                0, center_alpha,
                "hole center should stay transparent under nonzero fill rule"
            );
            let ring_alpha = rgba[(20 * 120 + 20) * 4 + 3];
            assert!(ring_alpha > 200, "outer ring should remain filled");
        }
    }

    #[test]
    fn multichart_sketch_font_and_fallback_font_match_between_svg_and_primitives() {
        use crate::{ChartEnv, DEFAULT_FONT_DATA, MultiChart, SketchConfig};
        use std::rc::Rc;

        // 1. MultiChart root overlay texts inherit sketch.font_family in both svg() and primitives.
        let multi = MultiChart::from_json(
            r#"{
                "sketch": {"roughness": 1.0, "font_family": "Comic Neue"},
                "texts": [{"text": "SketchRootText", "left": 10, "top": 10}],
                "child_charts": [
                    {
                        "type": "bar",
                        "x_axis_data": ["A", "B"],
                        "series_list": [{"name": "S", "data": [10, 20]}]
                    }
                ]
            }"#,
        )
        .unwrap();
        let multi_canvas = multi.canvas().unwrap();
        let multi_svg = multi_canvas.svg().unwrap();
        assert!(
            multi_svg.contains(r#"font-family="Comic Neue""#)
                && multi_svg.contains("SketchRootText"),
            "{multi_svg}"
        );
        let prims = multi_canvas.to_primitive_components().unwrap();
        assert!(
            matches!(
                prims.last(),
                Some(Component::Text(t)) if t.text == "SketchRootText" && t.font_family.as_deref() == Some("Comic Neue")
            ),
            "{prims:?}"
        );

        // 2. Canvas with default_font_family + sketch(font_family: None) + text_as_paths uses fallback font.
        let mut bytes = DEFAULT_FONT_DATA.to_vec();
        let replace_utf16 = |data: &mut [u8], from: &str, to: &str| {
            let from_u16: Vec<u8> = from.bytes().flat_map(|b| [0, b]).collect();
            let to_u16: Vec<u8> = to.bytes().flat_map(|b| [0, b]).collect();
            for i in 0..=data.len().saturating_sub(from_u16.len()) {
                if &data[i..i + from_u16.len()] == from_u16.as_slice() {
                    data[i..i + to_u16.len()].copy_from_slice(&to_u16);
                }
            }
        };
        replace_utf16(&mut bytes, "Roboto", "SkFntX");
        let count = u16::from_be_bytes([bytes[4], bytes[5]]) as usize;
        let hmtx_off = (0..count)
            .map(|i| 12 + i * 16)
            .find(|&rec| &bytes[rec..rec + 4] == b"hmtx")
            .map(|rec| u32::from_be_bytes(bytes[rec + 8..rec + 12].try_into().unwrap()) as usize)
            .unwrap();
        let hmtx_len = (0..count)
            .map(|i| 12 + i * 16)
            .find(|&rec| &bytes[rec..rec + 4] == b"hmtx")
            .map(|rec| u32::from_be_bytes(bytes[rec + 12..rec + 16].try_into().unwrap()) as usize)
            .unwrap();
        for pos in (hmtx_off..hmtx_off + hmtx_len.min(4000)).step_by(4) {
            if pos + 2 <= bytes.len() {
                let adv = u16::from_be_bytes([bytes[pos], bytes[pos + 1]]);
                let doubled = adv.saturating_mul(2);
                bytes[pos..pos + 2].copy_from_slice(&doubled.to_be_bytes());
            }
        }

        let mut env = ChartEnv::new();
        env.add_font_buffers([bytes]).unwrap();
        env.scope(|| -> crate::Result<()> {
            let mut c = Canvas::new(200.0, 80.0);
            c.default_font_family = Some(Rc::from("SkFntX"));
            c.sketch = Some(SketchConfig {
                roughness: 1.0,
                seed: 1,
                font_family: None,
            });
            c.text_as_paths = true;
            c.text(Text {
                text: "AB".to_string(),
                font_size: Some(16.0),
                font_color: Some((0, 0, 0).into()),
                x: Some(10.0),
                y: Some(25.0),
                ..Default::default()
            });
            c.set_texts(vec![super::OverlayText {
                config: crate::TextConfig {
                    text: "CD".to_string(),
                    left: Some(10.0),
                    top: Some(45.0),
                    font: crate::FontConfig {
                        size: 14.0,
                        ..Default::default()
                    },
                    ..Default::default()
                },
                font_family: String::new(),
            }]);

            let svg = c.svg()?;
            let prims = c.to_primitive_components()?;
            let prim_ds: Vec<&str> = prims
                .iter()
                .filter_map(|comp| match comp {
                    Component::RawPath(rp) => Some(rp.d.as_str()),
                    _ => None,
                })
                .collect();
            assert_eq!(2, prim_ds.len(), "{prims:?}");
            for d in &prim_ds {
                assert!(
                    svg.contains(&format!(r#"d="{d}""#)),
                    "svg() path must match to_primitive_components() fallback font:\nsvg={svg}\nd={d}"
                );
            }
            let roboto_d = Text {
                text: "AB".to_string(),
                font_size: Some(16.0),
                x: Some(10.0),
                y: Some(25.0),
                ..Default::default()
            }
            .to_path_d(Some(DEFAULT_FONT_FAMILY), None);
            assert_ne!(
                prim_ds[0], roboto_d,
                "expected SkFntX advance width instead of Roboto fallback"
            );
            Ok(())
        })
        .unwrap();
    }
}
