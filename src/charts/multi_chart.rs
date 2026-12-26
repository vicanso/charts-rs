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

#[cfg(feature = "c4")]
use super::C4Chart;
#[cfg(feature = "d2")]
use super::D2Chart;
#[cfg(feature = "dbml")]
use super::DbmlChart;
#[cfg(feature = "dot")]
use super::DotChart;
#[cfg(feature = "mermaid")]
use super::MermaidChart;
#[cfg(feature = "plantuml")]
use super::PlantUmlChart;
#[cfg(feature = "svgbob")]
use super::SvgbobChart;
#[cfg(feature = "wavedrom")]
use super::WaveDromChart;
use super::base::{ExplicitMask, FrameState, overlay_texts, reserved_margin};
use super::canvas;
use super::codec::{self, ChartId, DefaultMeta, EssentialMask, ValueShape, scalars};
use super::common::{AnimationConfig, SketchConfig, TextConfig};
use super::component::Rect;
use super::diagram_frontend::DiagramCheckMode;
use super::font::DEFAULT_FONT_FAMILY;
use super::{
    BarChart, BoxPlotChart, BulletChart, CalendarChart, CandlestickChart, ChordChart, FunnelChart,
    GanttChart, GaugeChart, GraphChart, HeatmapChart, HistogramChart, HorizontalBarChart,
    LineChart, LinesChart, MapChart, ParallelChart, PieChart, PolarBarChart, RadarChart,
    SankeyChart, ScatterChart, StatChart, SunburstChart, TableChart, ThemeRiverChart,
    TimelineChart, TreeChart, TreemapChart, VennChart, WaterfallChart, WordCloudChart,
};
use super::{Box, Color};

/// A chart embedded in a [`MultiChart`], with an optional explicit `(x, y)`
/// position; `None` stacks it below the previous chart.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum ChildChart {
    /// A bar chart child.
    Bar(BarChart, Option<(f32, f32)>),
    /// A candlestick chart child.
    Candlestick(CandlestickChart, Option<(f32, f32)>),
    /// A horizontal bar chart child.
    HorizontalBar(HorizontalBarChart, Option<(f32, f32)>),
    /// A line chart child.
    Line(LineChart, Option<(f32, f32)>),
    /// A pie chart child.
    Pie(PieChart, Option<(f32, f32)>),
    /// A radar chart child.
    Radar(RadarChart, Option<(f32, f32)>),
    /// A scatter chart child.
    Scatter(ScatterChart, Option<(f32, f32)>),
    /// A table chart child.
    Table(TableChart, Option<(f32, f32)>),
    /// A heatmap chart child.
    Heatmap(HeatmapChart, Option<(f32, f32)>),
    /// A funnel chart child.
    Funnel(FunnelChart, Option<(f32, f32)>),
    /// A waterfall chart child.
    Waterfall(WaterfallChart, Option<(f32, f32)>),
    /// A calendar chart child.
    Calendar(CalendarChart, Option<(f32, f32)>),
    /// A gauge chart child.
    Gauge(GaugeChart, Option<(f32, f32)>),
    /// A treemap chart child.
    Treemap(TreemapChart, Option<(f32, f32)>),
    /// A Venn diagram child.
    Venn(VennChart, Option<(f32, f32)>),
    /// A box plot chart child.
    BoxPlot(BoxPlotChart, Option<(f32, f32)>),
    /// A sunburst chart child.
    Sunburst(SunburstChart, Option<(f32, f32)>),
    /// A sankey chart child.
    Sankey(SankeyChart, Option<(f32, f32)>),
    /// A tree chart child.
    Tree(TreeChart, Option<(f32, f32)>),
    /// A graph chart child.
    Graph(GraphChart, Option<(f32, f32)>),
    /// A parallel coordinates chart child.
    Parallel(ParallelChart, Option<(f32, f32)>),
    /// A theme river chart child.
    ThemeRiver(ThemeRiverChart, Option<(f32, f32)>),
    /// A histogram chart child.
    Histogram(HistogramChart, Option<(f32, f32)>),
    /// A polar bar chart child.
    PolarBar(PolarBarChart, Option<(f32, f32)>),
    /// A chord chart child.
    Chord(ChordChart, Option<(f32, f32)>),
    /// A gantt chart child.
    Gantt(GanttChart, Option<(f32, f32)>),
    /// A map chart child.
    Map(MapChart, Option<(f32, f32)>),
    /// A lines chart child.
    Lines(LinesChart, Option<(f32, f32)>),
    /// A bullet chart child.
    Bullet(BulletChart, Option<(f32, f32)>),
    /// A stat chart child.
    Stat(StatChart, Option<(f32, f32)>),
    /// A timeline chart child.
    Timeline(TimelineChart, Option<(f32, f32)>),
    /// A word cloud chart child.
    WordCloud(WordCloudChart, Option<(f32, f32)>),
    /// A Mermaid diagram child (requires the `mermaid` feature).
    #[cfg(feature = "mermaid")]
    Mermaid(MermaidChart, Option<(f32, f32)>),
    /// A Graphviz DOT diagram child (requires the `dot` feature).
    #[cfg(feature = "dot")]
    Dot(DotChart, Option<(f32, f32)>),
    /// A WaveDrom diagram child (requires the `wavedrom` feature).
    #[cfg(feature = "wavedrom")]
    WaveDrom(WaveDromChart, Option<(f32, f32)>),
    /// An svgbob ASCII/Unicode diagram child (requires the `svgbob` feature).
    #[cfg(feature = "svgbob")]
    Svgbob(SvgbobChart, Option<(f32, f32)>),
    /// A C4 architecture diagram child (requires the `c4` feature).
    #[cfg(feature = "c4")]
    C4(C4Chart, Option<(f32, f32)>),
    /// A DBML entity-relationship diagram child (requires the `dbml` feature).
    #[cfg(feature = "dbml")]
    Dbml(DbmlChart, Option<(f32, f32)>),
    /// A PlantUML subset diagram child (requires the `plantuml` feature).
    #[cfg(feature = "plantuml")]
    PlantUml(PlantUmlChart, Option<(f32, f32)>),
    /// A D2 declarative diagram child (requires the `d2` feature).
    #[cfg(feature = "d2")]
    D2(D2Chart, Option<(f32, f32)>),
}
/// Several charts composed into one SVG: children are stacked vertically
/// with `gap` between them, or placed at an explicit position.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MultiChart {
    /// The child charts, rendered in order.
    pub charts: Vec<ChildChart>,
    /// Vertical gap between auto-positioned children.
    pub gap: f32,
    /// Margin around the composed chart.
    pub margin: Box,
    /// Background color of the composed chart.
    pub background_color: Option<Color>,
    /// Emit compact SVG for the composition and every child; see
    /// [`compact_svg`](crate::compact_svg).
    pub compact: bool,
    /// Convert every `<text>` element into self-contained glyph outline
    /// `<path>` elements (wrapped in `<g aria-label="...">`) using loaded fonts.
    pub text_as_paths: bool,
    /// Optional dark-mode theme for adaptive SVGs emitted with
    /// `@media (prefers-color-scheme: dark)` CSS overrides.
    pub dark_theme: Option<std::sync::Arc<super::theme::Theme>>,
    pub(crate) frame: FrameState,
    /// Optional hand-drawn sketch configuration inherited by child charts
    /// that do not explicitly set or disable `sketch`.
    pub sketch: Option<SketchConfig>,
    /// Optional entrance animation configuration inherited by child charts
    /// that do not explicitly set or disable `animation`.
    pub animation: Option<AnimationConfig>,
    /// Texts written over the composed chart: a copyright line, a
    /// watermark. A child chart has `texts` of its own, over itself.
    /// The room a text reserves is around the margin: the composition is
    /// larger by it, and the children start inside of it — but for those
    /// placed by hand, which stay where they are put.
    pub texts: Vec<TextConfig>,
    /// Font family of the texts; the default font where it is empty.
    pub font_family: String,
    /// Lines up the plots of the children one above the other: they start
    /// where the one that starts furthest from the left starts, and end
    /// where the one that ends furthest from the right ends, whatever their
    /// axes take — so that a candlestick chart and the bars of its volume
    /// below it share their x positions. It is done by `grid.left` and
    /// `grid.right` of the children: those of bar, line, candlestick,
    /// histogram, scatter, box plot and waterfall charts, which are not
    /// placed by hand.
    pub align_plots: bool,
    /// Number of grid columns; `0` (default) disables grid layout and stacks
    /// children vertically.
    pub columns: usize,
    /// Total width of the composed chart (including margins and reserved text
    /// room) when `columns > 0`.
    pub width: Option<f32>,
    /// Vertical gap between grid rows; defaults to `gap`.
    pub row_gap: Option<f32>,
    /// Horizontal gap between grid columns; defaults to `gap`.
    pub column_gap: Option<f32>,
    /// Per-child `(col_span, row_span)` aligned with `charts`; missing entries
    /// default to `(1, 1)`.
    pub spans: Vec<(usize, usize)>,
}
codec::define_object_spec! {
    pub(crate) static SPEC: ObjectSpec<MultiChart> {
        doc_section: "",
        finish: |t, obj, ctx| {
            let has_explicit_theme = obj
                .get("theme")
                .is_some_and(|v| !v.is_null() && v.as_str().is_none_or(|s| !s.is_empty()));
            let resolved_theme = ctx.light_theme();
            if has_explicit_theme {
                t.frame
                    .bind_inline_theme(std::sync::Arc::clone(&resolved_theme));
            }
            if t.columns > 0 && t.background_color.is_none() && has_explicit_theme {
                t.background_color = Some(resolved_theme.background_color);
            }
            if obj.get("texts").is_some_and(|v| !v.is_null()) {
                for text in &mut t.texts {
                    if text.font.color.is_zero() {
                        text.font.color = resolved_theme.sub_title.font.color;
                    }
                }
                t.font_family = resolved_theme.font_family.clone();
            }
            if ctx.mode == codec::DecodeMode::FailFast {
                super::entry::collect_multi_children(
                    super::entry::MultiCollectTarget::Decode(t),
                    obj,
                    ctx,
                    None,
                    DiagramCheckMode::Full,
                );
            }
        },
        fields: [
            "theme" => ValueShape::Theme, default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Multi)
                => |_, _, _| {},
            "dark_theme" => ValueShape::DarkTheme, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |_, _, _| {},
            "margin" => ValueShape::Margin, default = DefaultMeta::Int(10), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(m) = scalars::parse_margin(v) { t.margin = m; } },
            "gap" => ValueShape::Number, default = DefaultMeta::Int(10), essential = EssentialMask::bit(ChartId::Multi)
                => |t, v, _| { if let Some(g) = scalars::parse_f32(v) { t.gap = g; } },
            "background_color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| {
                    if let Some(bg) = scalars::parse_color(v) {
                        t.background_color = Some(bg);
                        t.frame.mark_explicit(ExplicitMask::BACKGROUND);
                    }
                },
            "child_charts" => ValueShape::ChildCharts, default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Multi)
                => |_, _, _| {},
            "compact" => ValueShape::Bool, default = DefaultMeta::Bool(false), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.compact = b; } },
            "text_as_paths" => ValueShape::Bool, default = DefaultMeta::Bool(false), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.text_as_paths = b; } },
            "animation" => ValueShape::AnyOf(codec::shared::ANIMATION_VARIANTS), default = DefaultMeta::Bool(false), essential = EssentialMask::NONE
                => |t, v, ctx| { if let Some(anim) = codec::shared::decode_animation(v, ctx) { t.animation = anim; } },
            "sketch" => ValueShape::AnyOf(codec::shared::SKETCH_VARIANTS), default = DefaultMeta::Bool(false), essential = EssentialMask::NONE
                => |t, v, ctx| { if let Some(sk) = codec::shared::decode_sketch(v, ctx) { t.sketch = sk; } },
            "texts" => ValueShape::ArrayOf(&codec::shared::TEXT_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, ctx| { if let Some(texts) = codec::shared::decode_texts(v, ctx) { t.texts = texts; } },
            "align_plots" => ValueShape::Bool, default = DefaultMeta::Bool(false), essential = EssentialMask::bit(ChartId::Multi)
                => |t, v, _| { if let Some(b) = scalars::parse_bool(v) { t.align_plots = b; } },
            "columns" => ValueShape::Count, default = DefaultMeta::Int(0), essential = EssentialMask::bit(ChartId::Multi)
                => |t, v, _| { if let Some(c) = scalars::parse_usize(v) { t.columns = c; } },
            "width" => ValueShape::Size, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.width = scalars::parse_f32(v); },
            "row_gap" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Multi)
                => |t, v, _| { t.row_gap = scalars::parse_f32(v); },
            "column_gap" => ValueShape::Number, default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Multi)
                => |t, v, _| { t.column_gap = scalars::parse_f32(v); },
        ]
    }
}

impl MultiChart {
    pub(crate) fn init_theme_for_codec(&mut self, _theme: std::sync::Arc<super::theme::Theme>) {
        self.gap = 10.0;
        self.margin = (10.0).into();
    }

    pub(crate) fn from_value_checked(
        value: &serde_json::Value,
        _prevalidated: bool,
    ) -> canvas::Result<MultiChart> {
        codec::decode_standalone_chart(
            &SPEC,
            Self::init_theme_for_codec,
            |t, dark| t.dark_theme = dark,
            value,
            &[],
            &[&codec::shared::ENVELOPE_META],
        )
    }

    #[allow(dead_code)]
    pub(crate) fn from_value(value: &serde_json::Value) -> canvas::Result<MultiChart> {
        Self::from_value_checked(value, false)
    }

    /// Creates a multi chart from json.
    pub fn from_json(data: &str) -> canvas::Result<MultiChart> {
        let value: serde_json::Value = serde_json::from_str(data)?;
        Self::from_value_checked(&value, false)
    }
    /// Creates a multi chart.
    pub fn new() -> MultiChart {
        MultiChart {
            charts: vec![],
            gap: 10.0,
            margin: (10.0).into(),
            ..Default::default()
        }
    }
    /// Records an explicit background color override (`Some(color)`) or
    /// transparent opt-out (`None`) so adaptive dark-theme passes preserve it.
    pub fn set_explicit_background(&mut self, color: Option<Color>) {
        self.background_color = color;
        self.frame.mark_explicit(ExplicitMask::BACKGROUND);
    }
    /// Adds a child chart to multi chart.
    pub fn add(&mut self, c: ChildChart) {
        self.charts.push(c);
    }
    /// Adds a child chart with explicit `(col_span, row_span)` for grid mode.
    pub fn add_with_span(&mut self, c: ChildChart, col_span: usize, row_span: usize) {
        self.charts.push(c);
        let idx = self.charts.len() - 1;
        if self.spans.len() < idx {
            self.spans.resize(idx, (1, 1));
        }
        if self.spans.len() == idx {
            self.spans.push((col_span, row_span));
        } else {
            self.spans[idx] = (col_span, row_span);
        }
    }
    fn layout_grid(
        &self,
        canvases: &mut Vec<canvas::Canvas>,
        margin_left: f32,
        margin_top: f32,
        reserved: &Box,
        retain_transparent: bool,
    ) -> canvas::Result<(f32, f32)> {
        struct GridItem {
            row: usize,
            col: usize,
            col_span: usize,
            row_span: usize,
            height: f32,
        }

        let cols = self.columns;
        let cg = self.column_gap.unwrap_or(self.gap);
        let rg = self.row_gap.unwrap_or(self.gap);

        let mut grid_indices = vec![];
        for (i, item) in self.charts.iter().enumerate() {
            if item.position().is_none() {
                let (raw_c, raw_r) = self.spans.get(i).copied().unwrap_or((1, 1));
                grid_indices.push((i, raw_c.clamp(1, cols), raw_r.max(1)));
            }
        }

        let mut natural_cache: Vec<Option<(f32, f32)>> = vec![None; self.charts.len()];
        let cell_w = if let Some(total_w) = self.width {
            let content_w = total_w - margin_left - self.margin.right - reserved.right;
            ((content_w - cg * (cols - 1) as f32) / cols as f32).max(1.0)
        } else {
            let mut max_w = 0.0_f32;
            for &(i, span_c, _) in &grid_indices {
                let (child_w, nat) = self.charts[i].measure_natural_size(&self.sketch)?;
                natural_cache[i] = nat;
                let w = (child_w - cg * (span_c - 1) as f32) / span_c as f32;
                max_w = max_w.max(w);
            }
            max_w.max(1.0)
        };

        let mut occupied: Vec<Vec<bool>> = vec![];
        let mut cur_row = 0usize;
        let mut cur_col = 0usize;
        let mut placements: Vec<Option<GridItem>> = (0..self.charts.len()).map(|_| None).collect();

        for &(idx, span_c, span_r) in &grid_indices {
            let mut r = cur_row;
            let mut c = cur_col;
            loop {
                if c + span_c > cols {
                    r += 1;
                    c = 0;
                    continue;
                }
                if occupied.len() < r + span_r {
                    occupied.resize(r + span_r, vec![false; cols]);
                }
                let fits = (r..r + span_r).all(|rr| (c..c + span_c).all(|cc| !occupied[rr][cc]));
                if fits {
                    for occ_row in &mut occupied[r..r + span_r] {
                        for occ_cell in &mut occ_row[c..c + span_c] {
                            *occ_cell = true;
                        }
                    }
                    let child_w = cell_w * span_c as f32 + cg * (span_c - 1) as f32;
                    let height = self.charts[idx].measure_height(
                        child_w,
                        &self.sketch,
                        self.text_as_paths,
                        natural_cache[idx],
                    )?;
                    placements[idx] = Some(GridItem {
                        row: r,
                        col: c,
                        col_span: span_c,
                        row_span: span_r,
                        height,
                    });
                    if c + span_c >= cols {
                        cur_row = r + 1;
                        cur_col = 0;
                    } else {
                        cur_row = r;
                        cur_col = c + span_c;
                    }
                    break;
                }
                c += 1;
            }
        }

        let num_rows = placements
            .iter()
            .flatten()
            .map(|p| p.row + p.row_span)
            .max()
            .unwrap_or(0);
        let mut row_heights = vec![0.0_f32; num_rows];
        for p in placements.iter().flatten() {
            if p.row_span == 1 {
                row_heights[p.row] = row_heights[p.row].max(p.height);
            }
        }
        for p in placements.iter().flatten() {
            if p.row_span > 1 {
                let span_h: f32 = row_heights[p.row..p.row + p.row_span].iter().sum::<f32>()
                    + rg * (p.row_span - 1) as f32;
                if p.height > span_h {
                    row_heights[p.row + p.row_span - 1] += p.height - span_h;
                }
            }
        }
        let mut row_ys = Vec::with_capacity(num_rows);
        let mut cur_y = margin_top;
        for &rh in &row_heights {
            row_ys.push(cur_y);
            cur_y += rh + rg;
        }

        let mut max_right = 0.0_f32;
        let mut max_bottom = 0.0_f32;
        for (idx, item) in self.charts.iter().enumerate() {
            let result = if let Some((px, py)) = item.position() {
                item.layout_placed(
                    px,
                    py,
                    None,
                    None,
                    &self.sketch,
                    &self.animation,
                    self.text_as_paths,
                    retain_transparent,
                )?
            } else if let Some(ref p) = placements[idx] {
                let cx = margin_left + p.col as f32 * (cell_w + cg);
                let cy = row_ys[p.row];
                let cw = cell_w * p.col_span as f32 + cg * (p.col_span - 1) as f32;
                item.layout_placed(
                    cx,
                    cy,
                    Some(cw),
                    None,
                    &self.sketch,
                    &self.animation,
                    self.text_as_paths,
                    retain_transparent,
                )?
            } else {
                continue;
            };
            max_bottom = max_bottom.max(result.bottom);
            max_right = max_right.max(result.right);
            canvases.push(result.canvas);
        }

        let total_w = self.width.unwrap_or_else(|| {
            if !grid_indices.is_empty() {
                margin_left
                    + cols as f32 * cell_w
                    + cg * (cols - 1) as f32
                    + self.margin.right
                    + reserved.right
            } else {
                max_right + self.margin.right + reserved.right
            }
        });
        let total_h = max_bottom + self.margin.bottom + reserved.bottom;
        Ok((total_w, total_h))
    }

    /// Lays out all child charts and returns the root [`Canvas`](canvas::Canvas) scene.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn canvas(&self) -> canvas::Result<canvas::Canvas> {
        self.layout_canvas_with(false)
    }

    pub(crate) fn layout_canvas_with(
        &self,
        retain_transparent: bool,
    ) -> canvas::Result<canvas::Canvas> {
        if let Some(width) = self.width
            && (!width.is_finite() || width <= 0.0)
        {
            return Err(canvas::Error::Params {
                message: "width must be a positive finite number".to_string(),
            });
        }
        let mut children = Vec::with_capacity(self.charts.len());
        let font_family = if self.font_family.is_empty() {
            DEFAULT_FONT_FAMILY
        } else {
            &self.font_family
        };
        // The room the texts reserve is around the margin: the children
        // that are not placed by hand start inside of it.
        let reserved = reserved_margin(&self.texts, font_family);
        let margin_top = self.margin.top + reserved.top;
        let margin_left = self.margin.left + reserved.left;

        let (x, y) = if self.columns > 0 {
            self.layout_grid(
                &mut children,
                margin_left,
                margin_top,
                &reserved,
                retain_transparent,
            )?
        } else {
            let mut y = 0.0;
            let mut x = 0.0;
            let frame = if self.align_plots {
                let mut frame: Option<(f32, f32)> = None;
                for item in self.charts.iter() {
                    if let Some((left, right)) = item.measure_plot_edges(margin_left)? {
                        frame =
                            Some(frame.map_or((left, right), |(l, r)| (l.max(left), r.min(right))));
                    }
                }
                frame
            } else {
                None
            };
            for item in self.charts.iter() {
                let (target_x, target_y, aligned) = if let Some((px, py)) = item.position() {
                    (px, py, None)
                } else {
                    let target_y = if y == 0.0 {
                        margin_top
                    } else {
                        y += self.gap;
                        y
                    };
                    let target_x = item.base().x.max(margin_left);
                    (target_x, target_y, frame)
                };
                let result = item.layout_placed(
                    target_x,
                    target_y,
                    None,
                    aligned,
                    &self.sketch,
                    &self.animation,
                    self.text_as_paths,
                    retain_transparent,
                )?;
                if result.bottom > y {
                    y = result.bottom;
                }
                if result.right > x {
                    x = result.right;
                }
                children.push(result.canvas);
            }
            x += self.margin.right + reserved.right;
            y += self.margin.bottom + reserved.bottom;
            (x, y)
        };

        super::limits::check_active_canvas_sides(x, y)?;

        let mut root = canvas::Canvas::new(x, y);
        root.compact = self.compact;
        root.text_as_paths = self.text_as_paths;
        root.sketch = self.sketch.clone();
        root.explicit_chrome = true;
        root.retain_transparent = retain_transparent;
        root.skip_root_font_hoist = true;

        if let Some(background_color) = self.background_color {
            root.chrome_rect(
                canvas::ChromeRole::CanvasBackground,
                Rect {
                    fill: Some(background_color.into()),
                    left: 0.0,
                    top: 0.0,
                    width: x,
                    height: y,
                    ..Default::default()
                },
            );
        }
        for child in children {
            root.push_sub_canvas(child);
        }

        // The texts go over the children, placed on the whole picture.
        let color = self.frame.active_theme().sub_title.font.color;
        root.set_texts(overlay_texts(&self.texts, font_family, color));
        Ok(root)
    }

    /// Converts the chart to svg.
    pub fn svg(&self) -> canvas::Result<String> {
        if let Some(width) = self.width
            && (!width.is_finite() || width <= 0.0)
        {
            return Err(canvas::Error::Params {
                message: "width must be a positive finite number".to_string(),
            });
        }
        super::adaptive::render_adaptive_svg(self)
    }
}

impl super::adaptive::AdaptiveSceneHost for MultiChart {
    type Meta = ();

    fn resolved_light_theme(&self) -> std::sync::Arc<super::theme::Theme> {
        self.frame.active_theme()
    }

    fn adaptive_dark_theme(&self) -> Option<&std::sync::Arc<super::theme::Theme>> {
        self.dark_theme.as_ref()
    }

    fn has_adaptive_children(&self) -> bool {
        self.charts.iter().any(|ch| ch.base().dark_theme.is_some())
    }

    fn is_compact(&self) -> bool {
        self.compact
    }

    fn envelope_data_points(&self, _cap: usize) -> usize {
        self.texts.len()
    }

    fn check_typed_envelope(&self, limits: &super::schema::RenderLimits) -> canvas::Result<()> {
        if let Some(width) = self.width
            && width > limits.max_canvas_side
        {
            return Err(super::limits::fail_typed_limit(
                "max_canvas_side",
                format!(
                    "field `width` ({width}) exceeds max_canvas_side ({})",
                    limits.max_canvas_side
                ),
            ));
        }
        let mut total_pts = self.texts.len();
        for child in &self.charts {
            total_pts = total_pts.saturating_add(child.check_and_count_typed_envelope(limits)?);
            if total_pts > limits.max_data_points {
                return Err(super::limits::fail_typed_limit(
                    "max_data_points",
                    format!(
                        "total data points ({total_pts}) exceed max_data_points ({})",
                        limits.max_data_points
                    ),
                ));
            }
        }
        Ok(())
    }

    fn validate_adaptive_compatibility(&self) -> canvas::Result<()> {
        let root_light = self.resolved_light_theme();
        if let Some(ref dt) = self.dark_theme {
            super::adaptive::check_themes_geometry_compatible(&root_light, dt)?;
        }
        for child in &self.charts {
            child.check_dark_theme_compatible(self.dark_theme.as_ref())?;
        }
        Ok(())
    }

    fn prepare_light_pass(&self) -> Self {
        let root_light = self.resolved_light_theme();
        let mut light_mc = self.clone();
        light_mc.compact = false;
        light_mc.dark_theme = None;
        light_mc.frame.retain_transparent = true;
        for ch in &mut light_mc.charts {
            ch.clear_dark_theme();
        }
        let dark_fills_bg = self.dark_theme.is_some()
            && !self.frame.has_explicit(ExplicitMask::BACKGROUND)
            && (self.background_color == Some(root_light.background_color)
                || (self.columns > 0 && self.background_color.is_none()));
        if light_mc.background_color.is_none() && dark_fills_bg {
            light_mc.background_color = Some(Color::transparent());
        }
        light_mc
    }

    fn apply_dark_pass(&self, dark: Option<&std::sync::Arc<super::theme::Theme>>) -> Self {
        let root_light = self.resolved_light_theme();
        let mut dark_mc = self.clone();
        dark_mc.compact = false;
        dark_mc.dark_theme = None;
        dark_mc.frame.retain_transparent = true;
        if let Some(dt) = dark {
            dark_mc.frame.bind_inline_theme(std::sync::Arc::clone(dt));
            if !self.frame.has_explicit(ExplicitMask::BACKGROUND)
                && (self.background_color == Some(root_light.background_color)
                    || (self.columns > 0 && self.background_color.is_none()))
            {
                dark_mc.background_color = Some(dt.background_color);
            }
            for text in &mut dark_mc.texts {
                if text.font.color == root_light.sub_title.font.color {
                    text.font.color = dt.sub_title.font.color;
                }
            }
        }
        dark_mc.charts = self.charts.iter().map(|ch| ch.to_dark_pass(dark)).collect();
        if dark_mc.background_color.is_none() && self.background_color.is_some() {
            dark_mc.background_color = Some(Color::transparent());
        }
        dark_mc
    }

    fn render_scene(&self) -> canvas::Result<(canvas::Canvas, ())> {
        Ok((self.layout_canvas_with(self.frame.retain_transparent)?, ()))
    }
}

#[cfg(test)]
mod tests {
    use super::{ChildChart, MultiChart};
    use crate::{
        BarChart, CandlestickChart, HorizontalBarChart, LineChart, PieChart, RadarChart,
        ScatterChart, TableChart,
    };
    #[test]
    fn multi_chart() {
        let mut charts = MultiChart::new();
        charts.margin = (10.0).into();
        charts.background_color = Some((31, 29, 29, 150).into());

        let bar_chart = BarChart::new(
            vec![
                (
                    "Email",
                    vec![120.0, 132.0, 101.0, 134.0, 90.0, 230.0, 210.0],
                )
                    .into(),
                (
                    "Union Ads",
                    vec![220.0, 182.0, 191.0, 234.0, 290.0, 330.0, 310.0],
                )
                    .into(),
                (
                    "Direct",
                    vec![320.0, 332.0, 301.0, 334.0, 390.0, 330.0, 320.0],
                )
                    .into(),
                (
                    "Search Engine",
                    vec![820.0, 932.0, 901.0, 934.0, 1290.0, 1330.0, 1320.0],
                )
                    .into(),
            ],
            vec![
                "Mon".to_string(),
                "Tue".to_string(),
                "Wed".to_string(),
                "Thu".to_string(),
                "Fri".to_string(),
                "Sat".to_string(),
                "Sun".to_string(),
            ],
        );
        charts.add(ChildChart::Bar(bar_chart, None));

        let candlestick_chart = CandlestickChart::new(
            vec![
                (
                    "",
                    vec![
                        20.0, 34.0, 10.0, 38.0, 40.0, 35.0, 30.0, 50.0, 31.0, 38.0, 33.0, 44.0,
                        38.0, 15.0, 5.0, 42.0,
                    ],
                )
                    .into(),
            ],
            vec![
                "2017-10-24".to_string(),
                "2017-10-25".to_string(),
                "2017-10-26".to_string(),
                "2017-10-27".to_string(),
            ],
        );
        charts.add(ChildChart::Candlestick(candlestick_chart, None));

        let horizontal_bar_chart = HorizontalBarChart::new(
            vec![
                (
                    "2011",
                    vec![18203.0, 23489.0, 29034.0, 104970.0, 131744.0, 630230.0],
                )
                    .into(),
                (
                    "2012",
                    vec![19325.0, 23438.0, 31000.0, 121594.0, 134141.0, 681807.0],
                )
                    .into(),
            ],
            vec![
                "Brazil".to_string(),
                "Indonesia".to_string(),
                "USA".to_string(),
                "India".to_string(),
                "China".to_string(),
                "World".to_string(),
            ],
        );
        charts.add(ChildChart::HorizontalBar(horizontal_bar_chart, None));

        let line_chart = LineChart::new(
            vec![
                (
                    "Email",
                    vec![120.0, 132.0, 101.0, 134.0, 90.0, 230.0, 210.0],
                )
                    .into(),
                (
                    "Union Ads",
                    vec![220.0, 182.0, 191.0, 234.0, 290.0, 330.0, 310.0],
                )
                    .into(),
                (
                    "Direct",
                    vec![320.0, 332.0, 301.0, 334.0, 390.0, 330.0, 320.0],
                )
                    .into(),
                (
                    "Search Engine",
                    vec![820.0, 932.0, 901.0, 934.0, 1290.0, 1330.0, 1320.0],
                )
                    .into(),
            ],
            vec![
                "Mon".to_string(),
                "Tue".to_string(),
                "Wed".to_string(),
                "Thu".to_string(),
                "Fri".to_string(),
                "Sat".to_string(),
                "Sun".to_string(),
            ],
        );
        charts.add(ChildChart::Line(line_chart, None));

        let pie_chart = PieChart::new(vec![
            ("rose 1", vec![40.0]).into(),
            ("rose 2", vec![38.0]).into(),
            ("rose 3", vec![32.0]).into(),
            ("rose 4", vec![30.0]).into(),
            ("rose 5", vec![28.0]).into(),
            ("rose 6", vec![26.0]).into(),
            ("rose 7", vec![22.0]).into(),
            ("rose 8", vec![18.0]).into(),
        ]);

        charts.add(ChildChart::Pie(pie_chart, None));

        let radar_chart = RadarChart::new(
            vec![
                (
                    "Allocated Budget",
                    vec![4200.0, 3000.0, 20000.0, 35000.0, 50000.0, 18000.0],
                )
                    .into(),
                (
                    "Actual Spending",
                    vec![5000.0, 14000.0, 28000.0, 26000.0, 42000.0, 21000.0],
                )
                    .into(),
            ],
            vec![
                ("Sales", 6500.0).into(),
                ("Administration", 16000.0).into(),
                ("Information Technology", 30000.0).into(),
                ("Customer Support", 38000.0).into(),
                ("Development", 52000.0).into(),
                ("Marketing", 25000.0).into(),
            ],
        );
        charts.add(ChildChart::Radar(radar_chart, None));

        let scatter_chart = ScatterChart::new(vec![
            (
                "Female",
                vec![
                    161.2, 51.6, 167.5, 59.0, 159.5, 49.2, 157.0, 63.0, 155.8, 53.6, 170.0, 59.0,
                    159.1, 47.6, 166.0, 69.8, 176.2, 66.8, 160.2, 75.2, 172.5, 55.2, 170.9, 54.2,
                    172.9, 62.5, 153.4, 42.0, 160.0, 50.0, 147.2, 49.8, 168.2, 49.2, 175.0, 73.2,
                    157.0, 47.8, 167.6, 68.8, 159.5, 50.6, 175.0, 82.5, 166.8, 57.2, 176.5, 87.8,
                    170.2, 72.8,
                ],
            )
                .into(),
            (
                "Male",
                vec![
                    174.0, 65.6, 175.3, 71.8, 193.5, 80.7, 186.5, 72.6, 187.2, 78.8, 181.5, 74.8,
                    184.0, 86.4, 184.5, 78.4, 175.0, 62.0, 184.0, 81.6, 180.0, 76.6, 177.8, 83.6,
                    192.0, 90.0, 176.0, 74.6, 174.0, 71.0, 184.0, 79.6, 192.7, 93.8, 171.5, 70.0,
                    173.0, 72.4, 176.0, 85.9, 176.0, 78.8, 180.5, 77.8, 172.7, 66.2, 176.0, 86.4,
                    173.5, 81.8,
                ],
            )
                .into(),
        ]);
        charts.add(ChildChart::Scatter(scatter_chart, None));

        let table_chart = TableChart::new(vec![
            vec![
                "Name".to_string(),
                "Price".to_string(),
                "Change".to_string(),
            ],
            vec![
                "Datadog Inc".to_string(),
                "97.32".to_string(),
                "-7.49%".to_string(),
            ],
            vec![
                "Hashicorp Inc".to_string(),
                "28.66".to_string(),
                "-9.25%".to_string(),
            ],
            vec![
                "Gitlab Inc".to_string(),
                "51.63".to_string(),
                "+4.32%".to_string(),
            ],
        ]);
        charts.add(ChildChart::Table(table_chart, None));

        assert_snapshot!("multi_chart/basic.svg", charts.svg().unwrap());
    }

    #[test]
    fn multi_chart_override() {
        let mut charts = MultiChart::new();
        let bar_chart = BarChart::new(
            vec![
                (
                    "Email",
                    vec![120.0, 132.0, 101.0, 134.0, 90.0, 230.0, 210.0],
                )
                    .into(),
                (
                    "Union Ads",
                    vec![220.0, 182.0, 191.0, 234.0, 290.0, 330.0, 310.0],
                )
                    .into(),
                (
                    "Direct",
                    vec![320.0, 332.0, 301.0, 334.0, 390.0, 330.0, 320.0],
                )
                    .into(),
                (
                    "Search Engine",
                    vec![820.0, 932.0, 901.0, 934.0, 1290.0, 1330.0, 1320.0],
                )
                    .into(),
            ],
            vec![
                "Mon".to_string(),
                "Tue".to_string(),
                "Wed".to_string(),
                "Thu".to_string(),
                "Fri".to_string(),
                "Sat".to_string(),
                "Sun".to_string(),
            ],
        );
        charts.add(ChildChart::Bar(bar_chart, None));

        let mut pie_chart = PieChart::new(vec![
            ("rose 1", vec![40.0]).into(),
            ("rose 2", vec![38.0]).into(),
            ("rose 3", vec![32.0]).into(),
            ("rose 4", vec![30.0]).into(),
            ("rose 5", vec![28.0]).into(),
            ("rose 6", vec![26.0]).into(),
            ("rose 7", vec![22.0]).into(),
            ("rose 8", vec![18.0]).into(),
        ]);
        pie_chart.width = 400.0;
        pie_chart.height = 200.0;
        pie_chart.background_color = (0, 0, 0, 0).into();

        charts.add(ChildChart::Pie(pie_chart, Some((200.0, 0.0))));

        assert_snapshot!("multi_chart/override.svg", charts.svg().unwrap());
    }
}
