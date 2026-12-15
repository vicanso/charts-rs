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
use super::base::{overlay_texts, reserved_margin, with_plot_edges};
use super::canvas;
use super::common::{AnimationConfig, SketchConfig, TextConfig};
use super::component::Rect;
use super::component::generate_svg;
use super::font::DEFAULT_FONT_FAMILY;
use super::params::{
    get_animation_from_value, get_bool_from_value, get_color_from_value, get_f32_from_value,
    get_margin_from_value, get_sketch_from_value, get_texts_from_value, get_usize_from_value,
};
use super::theme::{get_default_theme_name, get_theme};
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
    applied_theme: Option<std::sync::Arc<super::theme::Theme>>,
    explicit_background: bool,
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
struct ChildChartResult {
    svg: String,
    right: f32,
    bottom: f32,
}

macro_rules! with_child_base {
    ($child:expr, $ident:ident, $body:expr) => {
        match $child {
            ChildChart::Bar($ident, _) => $body,
            ChildChart::Candlestick($ident, _) => $body,
            ChildChart::HorizontalBar($ident, _) => $body,
            ChildChart::Line($ident, _) => $body,
            ChildChart::Pie($ident, _) => $body,
            ChildChart::Radar($ident, _) => $body,
            ChildChart::Scatter($ident, _) => $body,
            ChildChart::Heatmap($ident, _) => $body,
            ChildChart::Funnel($ident, _) => $body,
            ChildChart::Waterfall($ident, _) => $body,
            ChildChart::Calendar($ident, _) => $body,
            ChildChart::Gauge($ident, _) => $body,
            ChildChart::Treemap($ident, _) => $body,
            ChildChart::Venn($ident, _) => $body,
            ChildChart::BoxPlot($ident, _) => $body,
            ChildChart::Sunburst($ident, _) => $body,
            ChildChart::Sankey($ident, _) => $body,
            ChildChart::Tree($ident, _) => $body,
            ChildChart::Graph($ident, _) => $body,
            ChildChart::Parallel($ident, _) => $body,
            ChildChart::ThemeRiver($ident, _) => $body,
            ChildChart::Histogram($ident, _) => $body,
            ChildChart::PolarBar($ident, _) => $body,
            ChildChart::Chord($ident, _) => $body,
            ChildChart::Gantt($ident, _) => $body,
            ChildChart::Map($ident, _) => $body,
            ChildChart::Lines($ident, _) => $body,
            ChildChart::Bullet($ident, _) => $body,
            ChildChart::Stat($ident, _) => $body,
            ChildChart::Timeline($ident, _) => $body,
            ChildChart::WordCloud($ident, _) => $body,
            ChildChart::Table($ident, _) => $body,
            #[cfg(feature = "mermaid")]
            ChildChart::Mermaid($ident, _) => $body,
            #[cfg(feature = "dot")]
            ChildChart::Dot($ident, _) => $body,
            #[cfg(feature = "wavedrom")]
            ChildChart::WaveDrom($ident, _) => $body,
            #[cfg(feature = "svgbob")]
            ChildChart::Svgbob($ident, _) => $body,
            #[cfg(feature = "c4")]
            ChildChart::C4($ident, _) => $body,
            #[cfg(feature = "dbml")]
            ChildChart::Dbml($ident, _) => $body,
            #[cfg(feature = "plantuml")]
            ChildChart::PlantUml($ident, _) => $body,
            #[cfg(feature = "d2")]
            ChildChart::D2($ident, _) => $body,
        }
    };
}

impl ChildChart {
    fn position(&self) -> Option<(f32, f32)> {
        match self {
            ChildChart::Bar(_, pos)
            | ChildChart::Candlestick(_, pos)
            | ChildChart::HorizontalBar(_, pos)
            | ChildChart::Line(_, pos)
            | ChildChart::Pie(_, pos)
            | ChildChart::Radar(_, pos)
            | ChildChart::Scatter(_, pos)
            | ChildChart::Heatmap(_, pos)
            | ChildChart::Funnel(_, pos)
            | ChildChart::Waterfall(_, pos)
            | ChildChart::Calendar(_, pos)
            | ChildChart::Gauge(_, pos)
            | ChildChart::Treemap(_, pos)
            | ChildChart::Venn(_, pos)
            | ChildChart::BoxPlot(_, pos)
            | ChildChart::Sunburst(_, pos)
            | ChildChart::Sankey(_, pos)
            | ChildChart::Tree(_, pos)
            | ChildChart::Graph(_, pos)
            | ChildChart::Parallel(_, pos)
            | ChildChart::ThemeRiver(_, pos)
            | ChildChart::Histogram(_, pos)
            | ChildChart::PolarBar(_, pos)
            | ChildChart::Chord(_, pos)
            | ChildChart::Gantt(_, pos)
            | ChildChart::Map(_, pos)
            | ChildChart::Lines(_, pos)
            | ChildChart::Bullet(_, pos)
            | ChildChart::Stat(_, pos)
            | ChildChart::Timeline(_, pos)
            | ChildChart::WordCloud(_, pos)
            | ChildChart::Table(_, pos) => *pos,
            #[cfg(feature = "mermaid")]
            ChildChart::Mermaid(_, pos) => *pos,
            #[cfg(feature = "dot")]
            ChildChart::Dot(_, pos) => *pos,
            #[cfg(feature = "wavedrom")]
            ChildChart::WaveDrom(_, pos) => *pos,
            #[cfg(feature = "svgbob")]
            ChildChart::Svgbob(_, pos) => *pos,
            #[cfg(feature = "c4")]
            ChildChart::C4(_, pos) => *pos,
            #[cfg(feature = "dbml")]
            ChildChart::Dbml(_, pos) => *pos,
            #[cfg(feature = "plantuml")]
            ChildChart::PlantUml(_, pos) => *pos,
            #[cfg(feature = "d2")]
            ChildChart::D2(_, pos) => *pos,
        }
    }

    fn measure_width(&self, sketch: &Option<SketchConfig>) -> canvas::Result<f32> {
        super::limits::with_measurement_pass(|| {
            let width = with_child_base!(self, c, c.width);
            if width > 0.0 {
                return Ok(width);
            }
            #[cfg(any(
                feature = "mermaid",
                feature = "dot",
                feature = "dbml",
                feature = "wavedrom",
                feature = "svgbob",
                feature = "plantuml",
                feature = "c4",
                feature = "d2"
            ))]
            {
                let item = self.with_inherited_options(sketch, &None, false);
                match item.as_ref() {
                    #[cfg(feature = "mermaid")]
                    ChildChart::Mermaid(c, _) => {
                        let (_, w, _) = c.render()?;
                        return Ok(w);
                    }
                    #[cfg(feature = "dot")]
                    ChildChart::Dot(c, _) => {
                        let (_, w, _) = c.render()?;
                        return Ok(w);
                    }
                    #[cfg(feature = "wavedrom")]
                    ChildChart::WaveDrom(c, _) => {
                        let (_, w, _) = c.render()?;
                        return Ok(w);
                    }
                    #[cfg(feature = "svgbob")]
                    ChildChart::Svgbob(c, _) => {
                        let (_, w, _) = c.render()?;
                        return Ok(w);
                    }
                    #[cfg(feature = "c4")]
                    ChildChart::C4(c, _) => {
                        let (_, w, _) = c.render()?;
                        return Ok(w);
                    }
                    #[cfg(feature = "dbml")]
                    ChildChart::Dbml(c, _) => {
                        let (_, w, _) = c.render()?;
                        return Ok(w);
                    }
                    #[cfg(feature = "plantuml")]
                    ChildChart::PlantUml(c, _) => {
                        let (_, w, _) = c.render()?;
                        return Ok(w);
                    }
                    #[cfg(feature = "d2")]
                    ChildChart::D2(c, _) => {
                        let (_, w, _) = c.render()?;
                        return Ok(w);
                    }
                    _ => {}
                }
            }
            let _ = sketch;
            Ok(width)
        })
    }

    fn with_inherited_options<'a>(
        &'a self,
        sketch: &Option<SketchConfig>,
        animation: &Option<AnimationConfig>,
        text_as_paths: bool,
    ) -> std::borrow::Cow<'a, Self> {
        let needs_sketch =
            sketch.is_some() && with_child_base!(self, c, !c.explicit_sketch && c.sketch.is_none());
        let needs_animation = animation.is_some()
            && with_child_base!(self, c, !c.explicit_animation && c.animation.is_none());
        let needs_paths = text_as_paths && with_child_base!(self, c, !c.text_as_paths);
        if needs_sketch || needs_animation || needs_paths {
            let mut cloned = self.clone();
            if let Some(sk) = sketch
                && needs_sketch
            {
                with_child_base!(&mut cloned, c, {
                    if !c.explicit_sketch && c.sketch.is_none() {
                        c.sketch = Some(sk.clone());
                    }
                });
            }
            if let Some(anim) = animation
                && needs_animation
            {
                with_child_base!(&mut cloned, c, {
                    if !c.explicit_animation && c.animation.is_none() {
                        c.animation = Some(anim.clone());
                    }
                });
            }
            if needs_paths {
                with_child_base!(&mut cloned, c, c.text_as_paths = true);
            }
            return std::borrow::Cow::Owned(cloned);
        }
        std::borrow::Cow::Borrowed(self)
    }

    fn light_theme_for_adaptive(&self) -> std::sync::Arc<super::theme::Theme> {
        with_child_base!(self, c, c.resolved_light_theme())
    }

    fn clear_adaptive_and_compact(&mut self) {
        with_child_base!(self, c, {
            c.dark_theme = None;
            c.compact = false;
        });
    }

    fn target_dark_theme<'a>(
        &'a self,
        root_dark: Option<&'a std::sync::Arc<super::theme::Theme>>,
    ) -> Option<&'a std::sync::Arc<super::theme::Theme>> {
        with_child_base!(self, c, c.dark_theme.as_ref()).or(root_dark)
    }

    fn check_dark_theme_compatible(
        &self,
        root_dark: Option<&std::sync::Arc<super::theme::Theme>>,
    ) -> canvas::Result<()> {
        if let Some(dark) = self.target_dark_theme(root_dark) {
            let light = self.light_theme_for_adaptive();
            super::adaptive::check_themes_geometry_compatible(&light, dark)?;
        }
        Ok(())
    }

    fn to_dark_pass(&self, root_dark: Option<&std::sync::Arc<super::theme::Theme>>) -> Self {
        let Some(dark) = self.target_dark_theme(root_dark) else {
            let mut cloned = self.clone();
            cloned.clear_adaptive_and_compact();
            return cloned;
        };
        macro_rules! map_dark_child {
            ($variant:ident, $c:expr, $pos:expr) => {
                ChildChart::$variant($c.to_dark_pass(dark), *$pos)
            };
        }
        let mut out = match self {
            ChildChart::Bar(c, pos) => map_dark_child!(Bar, c, pos),
            ChildChart::Candlestick(c, pos) => map_dark_child!(Candlestick, c, pos),
            ChildChart::HorizontalBar(c, pos) => map_dark_child!(HorizontalBar, c, pos),
            ChildChart::Line(c, pos) => map_dark_child!(Line, c, pos),
            ChildChart::Pie(c, pos) => map_dark_child!(Pie, c, pos),
            ChildChart::Radar(c, pos) => map_dark_child!(Radar, c, pos),
            ChildChart::Scatter(c, pos) => map_dark_child!(Scatter, c, pos),
            ChildChart::Heatmap(c, pos) => map_dark_child!(Heatmap, c, pos),
            ChildChart::Funnel(c, pos) => map_dark_child!(Funnel, c, pos),
            ChildChart::Waterfall(c, pos) => map_dark_child!(Waterfall, c, pos),
            ChildChart::Calendar(c, pos) => map_dark_child!(Calendar, c, pos),
            ChildChart::Gauge(c, pos) => map_dark_child!(Gauge, c, pos),
            ChildChart::Treemap(c, pos) => map_dark_child!(Treemap, c, pos),
            ChildChart::Venn(c, pos) => map_dark_child!(Venn, c, pos),
            ChildChart::BoxPlot(c, pos) => map_dark_child!(BoxPlot, c, pos),
            ChildChart::Sunburst(c, pos) => map_dark_child!(Sunburst, c, pos),
            ChildChart::Sankey(c, pos) => map_dark_child!(Sankey, c, pos),
            ChildChart::Tree(c, pos) => map_dark_child!(Tree, c, pos),
            ChildChart::Graph(c, pos) => map_dark_child!(Graph, c, pos),
            ChildChart::Parallel(c, pos) => map_dark_child!(Parallel, c, pos),
            ChildChart::ThemeRiver(c, pos) => map_dark_child!(ThemeRiver, c, pos),
            ChildChart::Histogram(c, pos) => map_dark_child!(Histogram, c, pos),
            ChildChart::PolarBar(c, pos) => map_dark_child!(PolarBar, c, pos),
            ChildChart::Chord(c, pos) => map_dark_child!(Chord, c, pos),
            ChildChart::Gantt(c, pos) => map_dark_child!(Gantt, c, pos),
            ChildChart::Map(c, pos) => map_dark_child!(Map, c, pos),
            ChildChart::Lines(c, pos) => map_dark_child!(Lines, c, pos),
            ChildChart::Bullet(c, pos) => map_dark_child!(Bullet, c, pos),
            ChildChart::Stat(c, pos) => map_dark_child!(Stat, c, pos),
            ChildChart::Timeline(c, pos) => map_dark_child!(Timeline, c, pos),
            ChildChart::WordCloud(c, pos) => map_dark_child!(WordCloud, c, pos),
            ChildChart::Table(c, pos) => map_dark_child!(Table, c, pos),
            #[cfg(feature = "mermaid")]
            ChildChart::Mermaid(c, pos) => map_dark_child!(Mermaid, c, pos),
            #[cfg(feature = "dot")]
            ChildChart::Dot(c, pos) => map_dark_child!(Dot, c, pos),
            #[cfg(feature = "wavedrom")]
            ChildChart::WaveDrom(c, pos) => map_dark_child!(WaveDrom, c, pos),
            #[cfg(feature = "svgbob")]
            ChildChart::Svgbob(c, pos) => map_dark_child!(Svgbob, c, pos),
            #[cfg(feature = "c4")]
            ChildChart::C4(c, pos) => map_dark_child!(C4, c, pos),
            #[cfg(feature = "dbml")]
            ChildChart::Dbml(c, pos) => map_dark_child!(Dbml, c, pos),
            #[cfg(feature = "plantuml")]
            ChildChart::PlantUml(c, pos) => map_dark_child!(PlantUml, c, pos),
            #[cfg(feature = "d2")]
            ChildChart::D2(c, pos) => map_dark_child!(D2, c, pos),
        };
        out.clear_adaptive_and_compact();
        out
    }

    fn measure_height(
        &self,
        width: f32,
        sketch: &Option<SketchConfig>,
        text_as_paths: bool,
    ) -> canvas::Result<f32> {
        super::limits::with_measurement_pass(|| {
            let item = self.with_inherited_options(sketch, &None, text_as_paths);
            match item.as_ref() {
                ChildChart::Timeline(c, _) => {
                    if (c.height - c.natural_height()).abs() < 0.5 {
                        let mut c = c.clone();
                        c.width = width;
                        Ok(c.natural_height())
                    } else {
                        Ok(c.height)
                    }
                }
                ChildChart::Table(c, _) => {
                    let mut c = c.clone();
                    c.width = width;
                    let (_, height) = c.render()?;
                    Ok(height)
                }
                #[cfg(feature = "mermaid")]
                ChildChart::Mermaid(c, _) => {
                    let mut c = c.clone();
                    c.width = width;
                    let (_, _, height) = c.render()?;
                    Ok(height)
                }
                #[cfg(feature = "dot")]
                ChildChart::Dot(c, _) => {
                    let mut c = c.clone();
                    c.width = width;
                    let (_, _, height) = c.render()?;
                    Ok(height)
                }
                #[cfg(feature = "wavedrom")]
                ChildChart::WaveDrom(c, _) => {
                    let mut c = c.clone();
                    c.width = width;
                    let (_, _, height) = c.render()?;
                    Ok(height)
                }
                #[cfg(feature = "svgbob")]
                ChildChart::Svgbob(c, _) => {
                    let mut c = c.clone();
                    c.width = width;
                    let (_, _, height) = c.render()?;
                    Ok(height)
                }
                #[cfg(feature = "c4")]
                ChildChart::C4(c, _) => {
                    let mut c = c.clone();
                    c.width = width;
                    let (_, _, height) = c.render()?;
                    Ok(height)
                }
                #[cfg(feature = "dbml")]
                ChildChart::Dbml(c, _) => {
                    let mut c = c.clone();
                    c.width = width;
                    let (_, _, height) = c.render()?;
                    Ok(height)
                }
                #[cfg(feature = "plantuml")]
                ChildChart::PlantUml(c, _) => {
                    let mut c = c.clone();
                    c.width = width;
                    let (_, _, height) = c.render()?;
                    Ok(height)
                }
                #[cfg(feature = "d2")]
                ChildChart::D2(c, _) => {
                    let mut c = c.clone();
                    c.width = width;
                    let (_, _, height) = c.render()?;
                    Ok(height)
                }
                other => Ok(with_child_base!(other, c, c.height)),
            }
        })
    }

    fn render_at(
        &self,
        x: f32,
        y: f32,
        width: Option<f32>,
        sketch: &Option<SketchConfig>,
        animation: &Option<AnimationConfig>,
        text_as_paths: bool,
    ) -> canvas::Result<ChildChartResult> {
        let item = self.with_inherited_options(sketch, animation, text_as_paths);
        macro_rules! render_regular {
            ($c:expr) => {{
                let mut c = $c.clone();
                c.x = x;
                c.y = y;
                if let Some(w) = width {
                    c.width = w;
                }
                Ok(ChildChartResult {
                    svg: c.svg()?,
                    right: c.x + c.width,
                    bottom: c.y + c.height,
                })
            }};
        }
        match item.as_ref() {
            ChildChart::Bar(c, _) => render_regular!(c),
            ChildChart::Candlestick(c, _) => render_regular!(c),
            ChildChart::HorizontalBar(c, _) => render_regular!(c),
            ChildChart::Line(c, _) => render_regular!(c),
            ChildChart::Pie(c, _) => render_regular!(c),
            ChildChart::Radar(c, _) => render_regular!(c),
            ChildChart::Scatter(c, _) => render_regular!(c),
            ChildChart::Heatmap(c, _) => render_regular!(c),
            ChildChart::Funnel(c, _) => render_regular!(c),
            ChildChart::Waterfall(c, _) => render_regular!(c),
            ChildChart::Calendar(c, _) => render_regular!(c),
            ChildChart::Gauge(c, _) => render_regular!(c),
            ChildChart::Treemap(c, _) => render_regular!(c),
            ChildChart::Venn(c, _) => render_regular!(c),
            ChildChart::BoxPlot(c, _) => render_regular!(c),
            ChildChart::Sunburst(c, _) => render_regular!(c),
            ChildChart::Sankey(c, _) => render_regular!(c),
            ChildChart::Tree(c, _) => render_regular!(c),
            ChildChart::Graph(c, _) => render_regular!(c),
            ChildChart::Parallel(c, _) => render_regular!(c),
            ChildChart::ThemeRiver(c, _) => render_regular!(c),
            ChildChart::Histogram(c, _) => render_regular!(c),
            ChildChart::PolarBar(c, _) => render_regular!(c),
            ChildChart::Chord(c, _) => render_regular!(c),
            ChildChart::Gantt(c, _) => render_regular!(c),
            ChildChart::Map(c, _) => render_regular!(c),
            ChildChart::Lines(c, _) => render_regular!(c),
            ChildChart::Bullet(c, _) => render_regular!(c),
            ChildChart::Stat(c, _) => render_regular!(c),
            ChildChart::Timeline(c, _) => {
                let mut c = c.clone();
                c.x = x;
                c.y = y;
                if let Some(w) = width {
                    let auto_height = (c.height - c.natural_height()).abs() < 0.5;
                    c.width = w;
                    if auto_height {
                        c.height = c.natural_height();
                    }
                }
                Ok(ChildChartResult {
                    svg: c.svg()?,
                    right: c.x + c.width,
                    bottom: c.y + c.height,
                })
            }
            ChildChart::WordCloud(c, _) => render_regular!(c),
            ChildChart::Table(c, _) => {
                let mut c = c.clone();
                c.x = x;
                c.y = y;
                if let Some(w) = width {
                    c.width = w;
                }
                let (svg, height) = c.render()?;
                Ok(ChildChartResult {
                    svg,
                    right: c.x + c.width,
                    bottom: c.y + height,
                })
            }
            #[cfg(feature = "mermaid")]
            ChildChart::Mermaid(c, _) => {
                let mut c = c.clone();
                c.x = x;
                c.y = y;
                if let Some(w) = width {
                    c.width = w;
                }
                let (svg, w, h) = c.render()?;
                Ok(ChildChartResult {
                    svg,
                    right: c.x + w,
                    bottom: c.y + h,
                })
            }
            #[cfg(feature = "dot")]
            ChildChart::Dot(c, _) => {
                let mut c = c.clone();
                c.x = x;
                c.y = y;
                if let Some(w) = width {
                    c.width = w;
                }
                let (svg, w, h) = c.render()?;
                Ok(ChildChartResult {
                    svg,
                    right: c.x + w,
                    bottom: c.y + h,
                })
            }
            #[cfg(feature = "wavedrom")]
            ChildChart::WaveDrom(c, _) => {
                let mut c = c.clone();
                c.x = x;
                c.y = y;
                if let Some(w) = width {
                    c.width = w;
                }
                let (svg, w, h) = c.render()?;
                Ok(ChildChartResult {
                    svg,
                    right: c.x + w,
                    bottom: c.y + h,
                })
            }
            #[cfg(feature = "svgbob")]
            ChildChart::Svgbob(c, _) => {
                let mut c = c.clone();
                c.x = x;
                c.y = y;
                if let Some(w) = width {
                    c.width = w;
                }
                let (svg, w, h) = c.render()?;
                Ok(ChildChartResult {
                    svg,
                    right: c.x + w,
                    bottom: c.y + h,
                })
            }
            #[cfg(feature = "c4")]
            ChildChart::C4(c, _) => {
                let mut c = c.clone();
                c.x = x;
                c.y = y;
                if let Some(w) = width {
                    c.width = w;
                }
                let (svg, w, h) = c.render()?;
                Ok(ChildChartResult {
                    svg,
                    right: c.x + w,
                    bottom: c.y + h,
                })
            }
            #[cfg(feature = "dbml")]
            ChildChart::Dbml(c, _) => {
                let mut c = c.clone();
                c.x = x;
                c.y = y;
                if let Some(w) = width {
                    c.width = w;
                }
                let (svg, w, h) = c.render()?;
                Ok(ChildChartResult {
                    svg,
                    right: c.x + w,
                    bottom: c.y + h,
                })
            }
            #[cfg(feature = "plantuml")]
            ChildChart::PlantUml(c, _) => {
                let mut c = c.clone();
                c.x = x;
                c.y = y;
                if let Some(w) = width {
                    c.width = w;
                }
                let (svg, w, h) = c.render()?;
                Ok(ChildChartResult {
                    svg,
                    right: c.x + w,
                    bottom: c.y + h,
                })
            }
            #[cfg(feature = "d2")]
            ChildChart::D2(c, _) => {
                let mut c = c.clone();
                c.x = x;
                c.y = y;
                if let Some(w) = width {
                    c.width = w;
                }
                let (svg, w, h) = c.render()?;
                Ok(ChildChartResult {
                    svg,
                    right: c.x + w,
                    bottom: c.y + h,
                })
            }
        }
    }
}

impl MultiChart {
    /// Creates a multi chart from json.
    pub fn from_json(data: &str) -> canvas::Result<MultiChart> {
        let value: serde_json::Value = serde_json::from_str(data)?;
        super::schema::validate(&value, &[super::schema::MULTI_FIELDS])?;
        // The top-level theme and sketch are inherited by children that do not set theirs.
        let theme = value.get("theme").cloned();
        let sketch_val = value.get("sketch").filter(|v| !v.is_null()).cloned();
        let animation_val = value.get("animation").filter(|v| !v.is_null()).cloned();
        let text_as_paths_val = value.get("text_as_paths").filter(|v| !v.is_null()).cloned();
        let mut multi_chart = MultiChart::new();
        if let Some(sketch) = get_sketch_from_value(&value, "sketch") {
            multi_chart.sketch = sketch;
        }
        if let Some(anim) = get_animation_from_value(&value, "animation") {
            multi_chart.animation = anim;
        }
        if let Some(margin) = get_margin_from_value(&value, "margin") {
            multi_chart.margin = margin;
        }
        if let Some(gap) = get_f32_from_value(&value, "gap") {
            multi_chart.gap = gap;
        }
        if let Some(background_color) = get_color_from_value(&value, "background_color") {
            multi_chart.background_color = Some(background_color);
            multi_chart.explicit_background = true;
        }
        if let Some(compact) = get_bool_from_value(&value, "compact") {
            multi_chart.compact = compact;
        }
        if let Some(text_as_paths) = get_bool_from_value(&value, "text_as_paths") {
            multi_chart.text_as_paths = text_as_paths;
        }
        if let Some(align) = get_bool_from_value(&value, "align_plots") {
            multi_chart.align_plots = align;
        }
        if let Some(columns) = get_usize_from_value(&value, "columns") {
            multi_chart.columns = columns;
        }
        if let Some(width) = get_f32_from_value(&value, "width") {
            if !width.is_finite() || width <= 0.0 {
                return Err(canvas::Error::Params {
                    message: "field `width` must be a positive number".to_string(),
                });
            }
            multi_chart.width = Some(width);
        }
        if let Some(row_gap) = get_f32_from_value(&value, "row_gap") {
            multi_chart.row_gap = Some(row_gap);
        }
        if let Some(column_gap) = get_f32_from_value(&value, "column_gap") {
            multi_chart.column_gap = Some(column_gap);
        }
        let has_explicit_theme = theme
            .as_ref()
            .is_some_and(|t| !t.is_null() && t.as_str().is_none_or(|s| !s.is_empty()));
        let resolved_theme = super::theme::resolve_option_theme(&value)?;
        multi_chart.applied_theme =
            has_explicit_theme.then(|| std::sync::Arc::clone(&resolved_theme));
        if multi_chart.columns > 0 && multi_chart.background_color.is_none() && has_explicit_theme {
            multi_chart.background_color = Some(resolved_theme.background_color);
        }
        // The texts are written in the font of the theme, as those of a
        // chart are, and in the color of its sub-title.
        if let Some(mut texts) = get_texts_from_value(&value, "texts") {
            for text in texts.iter_mut() {
                if text.font.color.is_zero() {
                    text.font.color = resolved_theme.sub_title.font.color;
                }
            }
            multi_chart.font_family = resolved_theme.font_family.clone();
            multi_chart.texts = texts;
        }
        multi_chart.dark_theme = super::theme::resolve_option_dark_theme(&value, &resolved_theme)?;
        if let Some(child_charts) = value.get("child_charts")
            && let Some(values) = child_charts.as_array()
        {
            for item in values.iter() {
                let chart_type = if let Some(value) = item.get("type") {
                    value.as_str().unwrap_or_default()
                } else {
                    ""
                };
                let mut x = 0.0;
                let mut y = 0.0;
                let mut exists_position = false;
                if let Some(v) = get_f32_from_value(item, "x") {
                    x = v;
                    exists_position = true;
                }
                if let Some(v) = get_f32_from_value(item, "y") {
                    y = v;
                    exists_position = true;
                }
                let mut position = None;
                if exists_position {
                    position = Some((x, y));
                }

                let col_span = get_usize_from_value(item, "col_span").unwrap_or(1);
                let row_span = get_usize_from_value(item, "row_span").unwrap_or(1);

                // Inject the inherited theme on the parsed value rather than
                // by string splicing, which produced invalid JSON when the
                // top level had no theme either.
                let mut item = item.clone();
                if let Some(obj) = item.as_object_mut() {
                    // The placement keys belong to the multi chart, not to
                    // the child, whose own validation would reject them.
                    for field in super::schema::CHILD_CHART_FIELDS {
                        obj.remove(field.name);
                    }
                    if let Some(theme) = &theme
                        && !obj.contains_key("theme")
                    {
                        obj.insert("theme".to_string(), theme.clone());
                    }
                    if let Some(sk) = &sketch_val
                        && !obj.contains_key("sketch")
                    {
                        obj.insert("sketch".to_string(), sk.clone());
                    }
                    if let Some(anim) = &animation_val
                        && !obj.contains_key("animation")
                    {
                        obj.insert("animation".to_string(), anim.clone());
                    }
                    if let Some(tap) = &text_as_paths_val
                        && !obj.contains_key("text_as_paths")
                    {
                        obj.insert("text_as_paths".to_string(), tap.clone());
                    }
                }
                // item is a value parsed from json, so serialization will
                // not fail in practice; propagate as an error just in case.
                let str = serde_json::to_string(&item)?;
                macro_rules! child {
                    ($chart:ty, $variant:ident) => {{
                        let chart = <$chart>::from_json(&str)?;
                        multi_chart.add_with_span(
                            ChildChart::$variant(chart, position),
                            col_span,
                            row_span,
                        );
                    }};
                }
                match chart_type {
                    "" | "bar" => child!(BarChart, Bar),
                    "line" => child!(LineChart, Line),
                    "horizontal_bar" => child!(HorizontalBarChart, HorizontalBar),
                    "pie" => child!(PieChart, Pie),
                    "radar" => child!(RadarChart, Radar),
                    "table" => child!(TableChart, Table),
                    "scatter" => child!(ScatterChart, Scatter),
                    "candlestick" => child!(CandlestickChart, Candlestick),
                    "heatmap" => child!(HeatmapChart, Heatmap),
                    "funnel" => child!(FunnelChart, Funnel),
                    "waterfall" => child!(WaterfallChart, Waterfall),
                    "calendar" => child!(CalendarChart, Calendar),
                    "gauge" => child!(GaugeChart, Gauge),
                    "treemap" => child!(TreemapChart, Treemap),
                    "venn" => child!(VennChart, Venn),
                    "box_plot" => child!(BoxPlotChart, BoxPlot),
                    "sunburst" => child!(SunburstChart, Sunburst),
                    "sankey" => child!(SankeyChart, Sankey),
                    "tree" => child!(TreeChart, Tree),
                    "graph" => child!(GraphChart, Graph),
                    "parallel" => child!(ParallelChart, Parallel),
                    "theme_river" => child!(ThemeRiverChart, ThemeRiver),
                    "histogram" => child!(HistogramChart, Histogram),
                    "polar_bar" => child!(PolarBarChart, PolarBar),
                    "chord" => child!(ChordChart, Chord),
                    "gantt" => child!(GanttChart, Gantt),
                    "map" => child!(MapChart, Map),
                    "lines" => child!(LinesChart, Lines),
                    "bullet" => child!(BulletChart, Bullet),
                    "stat" => child!(StatChart, Stat),
                    "timeline" => child!(TimelineChart, Timeline),
                    "word_cloud" => child!(WordCloudChart, WordCloud),
                    #[cfg(feature = "mermaid")]
                    "mermaid" => child!(MermaidChart, Mermaid),
                    #[cfg(feature = "dot")]
                    "dot" => child!(DotChart, Dot),
                    #[cfg(feature = "wavedrom")]
                    "wavedrom" => child!(WaveDromChart, WaveDrom),
                    #[cfg(feature = "svgbob")]
                    "svgbob" => child!(SvgbobChart, Svgbob),
                    #[cfg(feature = "c4")]
                    "c4" => child!(C4Chart, C4),
                    #[cfg(feature = "dbml")]
                    "dbml" => child!(DbmlChart, Dbml),
                    #[cfg(feature = "plantuml")]
                    "plantuml" => child!(PlantUmlChart, PlantUml),
                    #[cfg(feature = "d2")]
                    "d2" => child!(D2Chart, D2),
                    other => {
                        return Err(canvas::Error::Params {
                            message: format!("unsupported child chart type: {other}"),
                        });
                    }
                };
            }
        }
        Ok(multi_chart)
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
        arr: &mut Vec<String>,
        margin_left: f32,
        margin_top: f32,
        reserved: &Box,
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

        let cell_w = if let Some(total_w) = self.width {
            let content_w = total_w - margin_left - self.margin.right - reserved.right;
            ((content_w - cg * (cols - 1) as f32) / cols as f32).max(1.0)
        } else {
            let mut max_w = 0.0_f32;
            for &(i, span_c, _) in &grid_indices {
                let child_w = self.charts[i].measure_width(&self.sketch)?;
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
                item.render_at(
                    px,
                    py,
                    None,
                    &self.sketch,
                    &self.animation,
                    self.text_as_paths,
                )?
            } else if let Some(ref p) = placements[idx] {
                let cx = margin_left + p.col as f32 * (cell_w + cg);
                let cy = row_ys[p.row];
                let cw = cell_w * p.col_span as f32 + cg * (p.col_span - 1) as f32;
                item.render_at(
                    cx,
                    cy,
                    Some(cw),
                    &self.sketch,
                    &self.animation,
                    self.text_as_paths,
                )?
            } else {
                continue;
            };
            max_bottom = max_bottom.max(result.bottom);
            max_right = max_right.max(result.right);
            arr.push(result.svg);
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

    fn svg_adaptive(&self) -> canvas::Result<String> {
        let root_light = self
            .applied_theme
            .clone()
            .unwrap_or_else(|| get_theme(&get_default_theme_name()));
        if let Some(ref dt) = self.dark_theme {
            super::adaptive::check_themes_geometry_compatible(&root_light, dt)?;
        }
        for child in &self.charts {
            child.check_dark_theme_compatible(self.dark_theme.as_ref())?;
        }

        let compact = self.compact;
        let mut light_mc = self.clone();
        light_mc.compact = false;
        light_mc.dark_theme = None;
        for ch in &mut light_mc.charts {
            ch.clear_adaptive_and_compact();
        }

        let mut dark_mc = self.clone();
        dark_mc.compact = false;
        dark_mc.dark_theme = None;
        if let Some(ref dt) = self.dark_theme {
            dark_mc.applied_theme = Some(std::sync::Arc::clone(dt));
            if !self.explicit_background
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
        dark_mc.charts = self
            .charts
            .iter()
            .map(|ch| ch.to_dark_pass(self.dark_theme.as_ref()))
            .collect();

        if light_mc.background_color.is_none() && dark_mc.background_color.is_some() {
            light_mc.background_color = Some(Color::transparent());
        } else if dark_mc.background_color.is_none() && light_mc.background_color.is_some() {
            dark_mc.background_color = Some(Color::transparent());
        }

        let (light_svg, dark_svg) =
            super::adaptive::with_dual_pass_mode(|| -> canvas::Result<(String, String)> {
                Ok((light_mc.svg()?, dark_mc.svg()?))
            })?;
        super::adaptive::merge_adaptive_svg(&light_svg, &dark_svg, compact)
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
        let has_dark = self.dark_theme.is_some()
            || self
                .charts
                .iter()
                .any(|ch| with_child_base!(ch, c, c.dark_theme.is_some()));
        if has_dark && !super::adaptive::in_dual_pass_mode() {
            return self.svg_adaptive();
        }
        let mut arr = vec![];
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
            self.layout_grid(&mut arr, margin_left, margin_top, &reserved)?
        } else {
            let mut y = 0.0;
            let mut x = 0.0;
            // Where the plots of the children are to be when they line up: from
            // the left edge that is furthest in to the right edge that is.
            macro_rules! measure {
                ($chart:expr) => {{
                    let x = $chart.x.max(margin_left);
                    let (_, edges) =
                        super::limits::with_measurement_pass(|| with_plot_edges(|| $chart.svg()));
                    // A child that wants its plot further in still has it there.
                    edges.map(|(left, right)| {
                        let left = left.max($chart.grid.left.unwrap_or_default());
                        let right = right.max($chart.grid.right.unwrap_or_default());
                        (x + left, x + $chart.width - right)
                    })
                }};
            }
            let frame = if self.align_plots {
                let mut frame: Option<(f32, f32)> = None;
                for item in self.charts.iter() {
                    let edges = match item {
                        ChildChart::Bar(c, None) => measure!(c),
                        ChildChart::Line(c, None) => measure!(c),
                        ChildChart::Candlestick(c, None) => measure!(c),
                        ChildChart::Histogram(c, None) => measure!(c),
                        ChildChart::Scatter(c, None) => measure!(c),
                        ChildChart::BoxPlot(c, None) => measure!(c),
                        ChildChart::Waterfall(c, None) => measure!(c),
                        _ => None,
                    };
                    if let Some((left, right)) = edges {
                        frame =
                            Some(frame.map_or((left, right), |(l, r)| (l.max(left), r.min(right))));
                    }
                }
                frame
            } else {
                None
            };
            // Places a child chart on a local clone: an explicit position wins,
            // otherwise charts stack vertically with `gap` between them.
            macro_rules! place_child {
                ($chart:expr, $position:expr) => {{
                    let mut c = $chart.clone();
                    c.y = y;
                    // fixed position, no need for gap
                    if let Some((px, py)) = $position {
                        c.y = *py;
                        c.x = *px;
                    } else if y == 0.0 {
                        c.y = margin_top;
                    } else {
                        // not the first chart and not set position
                        y += self.gap;
                        c.y = y;
                    }
                    if !c.explicit_sketch
                        && c.sketch.is_none()
                        && let Some(ref sk) = self.sketch
                    {
                        c.sketch = Some(sk.clone());
                    }
                    if !c.explicit_animation
                        && c.animation.is_none()
                        && let Some(ref anim) = self.animation
                    {
                        c.animation = Some(anim.clone());
                    }
                    if self.text_as_paths {
                        c.text_as_paths = true;
                    }
                    if $position.is_none() {
                        c.x = c.x.max(margin_left);
                        if let Some((left, right)) = frame {
                            c.grid.left = Some(left - c.x);
                            c.grid.right = Some(c.x + c.width - right);
                        }
                    }
                    c
                }};
            }
            macro_rules! render {
                ($chart:expr, $position:expr) => {{
                    let c = place_child!($chart, $position);
                    ChildChartResult {
                        svg: c.svg()?,
                        right: c.x + c.width,
                        bottom: c.y + c.height,
                    }
                }};
            }
            for item in self.charts.iter() {
                let result = match item {
                    ChildChart::Bar(c, position) => render!(c, position),
                    ChildChart::Candlestick(c, position) => render!(c, position),
                    ChildChart::HorizontalBar(c, position) => render!(c, position),
                    ChildChart::Line(c, position) => render!(c, position),
                    ChildChart::Pie(c, position) => render!(c, position),
                    ChildChart::Radar(c, position) => render!(c, position),
                    ChildChart::Scatter(c, position) => render!(c, position),
                    ChildChart::Heatmap(c, position) => render!(c, position),
                    ChildChart::Funnel(c, position) => render!(c, position),
                    ChildChart::Waterfall(c, position) => render!(c, position),
                    ChildChart::Calendar(c, position) => render!(c, position),
                    ChildChart::Gauge(c, position) => render!(c, position),
                    ChildChart::Treemap(c, position) => render!(c, position),
                    ChildChart::Venn(c, position) => render!(c, position),
                    ChildChart::BoxPlot(c, position) => render!(c, position),
                    ChildChart::Sunburst(c, position) => render!(c, position),
                    ChildChart::Sankey(c, position) => render!(c, position),
                    ChildChart::Tree(c, position) => render!(c, position),
                    ChildChart::Graph(c, position) => render!(c, position),
                    ChildChart::Parallel(c, position) => render!(c, position),
                    ChildChart::ThemeRiver(c, position) => render!(c, position),
                    ChildChart::Histogram(c, position) => render!(c, position),
                    ChildChart::PolarBar(c, position) => render!(c, position),
                    ChildChart::Chord(c, position) => render!(c, position),
                    ChildChart::Gantt(c, position) => render!(c, position),
                    ChildChart::Map(c, position) => render!(c, position),
                    ChildChart::Lines(c, position) => render!(c, position),
                    ChildChart::Bullet(c, position) => render!(c, position),
                    ChildChart::Stat(c, position) => render!(c, position),
                    ChildChart::Timeline(c, position) => render!(c, position),
                    ChildChart::WordCloud(c, position) => render!(c, position),
                    ChildChart::Table(c, position) => {
                        let c = place_child!(c, position);
                        // the height is recomputed by the table itself
                        let (svg, height) = c.render()?;
                        ChildChartResult {
                            svg,
                            right: c.x + c.width,
                            bottom: c.y + height,
                        }
                    }
                    #[cfg(feature = "mermaid")]
                    ChildChart::Mermaid(c, position) => {
                        let c = place_child!(c, position);
                        let (svg, width, height) = c.render()?;
                        ChildChartResult {
                            svg,
                            right: c.x + width,
                            bottom: c.y + height,
                        }
                    }
                    #[cfg(feature = "dot")]
                    ChildChart::Dot(c, position) => {
                        let c = place_child!(c, position);
                        let (svg, width, height) = c.render()?;
                        ChildChartResult {
                            svg,
                            right: c.x + width,
                            bottom: c.y + height,
                        }
                    }
                    #[cfg(feature = "wavedrom")]
                    ChildChart::WaveDrom(c, position) => {
                        let c = place_child!(c, position);
                        let (svg, width, height) = c.render()?;
                        ChildChartResult {
                            svg,
                            right: c.x + width,
                            bottom: c.y + height,
                        }
                    }
                    #[cfg(feature = "svgbob")]
                    ChildChart::Svgbob(c, position) => {
                        let c = place_child!(c, position);
                        let (svg, width, height) = c.render()?;
                        ChildChartResult {
                            svg,
                            right: c.x + width,
                            bottom: c.y + height,
                        }
                    }
                    #[cfg(feature = "c4")]
                    ChildChart::C4(c, position) => {
                        let c = place_child!(c, position);
                        let (svg, width, height) = c.render()?;
                        ChildChartResult {
                            svg,
                            right: c.x + width,
                            bottom: c.y + height,
                        }
                    }
                    #[cfg(feature = "dbml")]
                    ChildChart::Dbml(c, position) => {
                        let c = place_child!(c, position);
                        let (svg, width, height) = c.render()?;
                        ChildChartResult {
                            svg,
                            right: c.x + width,
                            bottom: c.y + height,
                        }
                    }
                    #[cfg(feature = "plantuml")]
                    ChildChart::PlantUml(c, position) => {
                        let c = place_child!(c, position);
                        let (svg, width, height) = c.render()?;
                        ChildChartResult {
                            svg,
                            right: c.x + width,
                            bottom: c.y + height,
                        }
                    }
                    #[cfg(feature = "d2")]
                    ChildChart::D2(c, position) => {
                        let c = place_child!(c, position);
                        let (svg, width, height) = c.render()?;
                        ChildChartResult {
                            svg,
                            right: c.x + width,
                            bottom: c.y + height,
                        }
                    }
                };
                if result.bottom > y {
                    y = result.bottom;
                }
                if result.right > x {
                    x = result.right;
                }
                arr.push(result.svg);
            }
            x += self.margin.right + reserved.right;
            y += self.margin.bottom + reserved.bottom;
            (x, y)
        };

        if let Some(background_color) = self.background_color {
            arr.insert(
                0,
                Rect {
                    fill: Some(background_color.into()),
                    left: 0.0,
                    top: 0.0,
                    width: x,
                    height: y,
                    ..Default::default()
                }
                .svg(),
            );
        }

        // The texts go over the children, placed on the whole picture.
        let color = self.applied_theme.as_deref().map_or_else(
            || get_theme(&get_default_theme_name()).sub_title.font.color,
            |t| t.sub_title.font.color,
        );
        let mut text_buf = String::new();
        for text in overlay_texts(&self.texts, font_family, color) {
            if let Some(text) = text.text(x, y) {
                text.write_svg_with_options(&mut text_buf, None, self.text_as_paths);
            }
        }
        if !text_buf.is_empty() {
            arr.push(text_buf);
        }

        let svg = generate_svg(x, y, 0.0, 0.0, arr.join(""));
        if self.compact {
            return Ok(super::compact::compact_svg(&svg));
        }
        Ok(svg)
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
