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

use std::sync::Arc;

use super::{ChartBase, MARK_POINT_GAP, overlay_texts};
use crate::charts::canvas::Canvas;
use crate::charts::color::*;
use crate::charts::common::*;
use crate::charts::component::*;
use crate::charts::font::text_ellipsis;
use crate::charts::measure_text_width_family;
use crate::charts::theme::Theme;
use crate::charts::util::*;

impl ChartBase {
    /// Fills the default options of current theme.
    ///
    /// `y_axis_configs` stays a per-chart field (see the module doc), so it is
    /// threaded in by reference; callers pass disjoint fields of the same
    /// chart, e.g. `c.base.fill_theme(theme, &mut c.y_axis_configs)`.
    pub(crate) fn fill_theme(&mut self, t: Arc<Theme>, y_axis_configs: &mut Vec<YAxisConfig>) {
        self.applied_theme = Some(Arc::clone(&t));
        self.font_family = t.font_family.clone();
        self.margin = t.margin;
        self.width = t.width;
        self.height = t.height;
        self.background_color = t.background_color;
        self.is_light = t.is_light;

        self.title = t.title.clone();
        self.sub_title = t.sub_title.clone();
        self.legend = t.legend.clone();
        // The labels of the x axis are those the chart was created with.
        let x_axis_data = std::mem::take(&mut self.x_axis.data);
        self.x_axis = XAxisConfig {
            data: x_axis_data,
            ..t.x_axis.clone()
        };
        *y_axis_configs = vec![t.y_axis.clone()];
        self.grid = t.grid.clone();
        self.series = t.series.clone();
        self.texts = t.texts.clone();
        if self.series.symbol.is_none() {
            self.series.symbol = Some(Symbol::Circle(
                self.series.stroke_width,
                Some(self.background_color),
            ));
        }
    }
    /// Returns the chart's light theme (its `applied_theme`, or the current
    /// default theme).
    pub(crate) fn resolved_light_theme(&self) -> Arc<Theme> {
        self.applied_theme.clone().unwrap_or_else(|| {
            crate::charts::theme::get_theme(&crate::charts::theme::get_default_theme_name())
        })
    }
    /// Applies color/polarity differences between `light` and `dark` to fields
    /// that have not been customized away from `light` defaults.
    pub(crate) fn apply_dark_theme_delta(
        &mut self,
        y_axis_configs: &mut [YAxisConfig],
        light: &Theme,
        dark: &Arc<Theme>,
    ) {
        self.applied_theme = Some(Arc::clone(dark));
        self.is_light = dark.is_light;
        if self.background_color == light.background_color {
            self.background_color = dark.background_color;
        }
        if self.title.font.color == light.title.font.color {
            self.title.font.color = dark.title.font.color;
        }
        if self.sub_title.font.color == light.sub_title.font.color {
            self.sub_title.font.color = dark.sub_title.font.color;
        }
        if self.legend.font.color == light.legend.font.color {
            self.legend.font.color = dark.legend.font.color;
        }
        if self.x_axis.font.color == light.x_axis.font.color {
            self.x_axis.font.color = dark.x_axis.font.color;
        }
        if self.x_axis.stroke_color == light.x_axis.stroke_color {
            self.x_axis.stroke_color = dark.x_axis.stroke_color;
        }
        for ax in y_axis_configs.iter_mut() {
            if ax.font.color == light.y_axis.font.color {
                ax.font.color = dark.y_axis.font.color;
            }
            if ax.stroke_color == light.y_axis.stroke_color {
                ax.stroke_color = dark.y_axis.stroke_color;
            }
        }
        if self.grid.stroke_color == light.grid.stroke_color {
            self.grid.stroke_color = dark.grid.stroke_color;
        }
        if self.series.colors == light.series.colors {
            self.series.colors = dark.series.colors.clone();
        }
        if self.series.label.font.color == light.series.label.font.color {
            self.series.label.font.color = dark.series.label.font.color;
        }
        let light_sym_fill = match &light.series.symbol {
            Some(
                Symbol::Circle(_, f)
                | Symbol::Rect(_, f)
                | Symbol::Triangle(_, f)
                | Symbol::Diamond(_, f),
            ) => *f,
            None => Some(light.background_color),
            Some(Symbol::None) => None,
        };
        let dark_sym_fill = match &dark.series.symbol {
            Some(
                Symbol::Circle(_, f)
                | Symbol::Rect(_, f)
                | Symbol::Triangle(_, f)
                | Symbol::Diamond(_, f),
            ) => *f,
            None => Some(dark.background_color),
            Some(Symbol::None) => None,
        };
        if let Some(
            Symbol::Circle(_, fill)
            | Symbol::Rect(_, fill)
            | Symbol::Triangle(_, fill)
            | Symbol::Diamond(_, fill),
        ) = self.series.symbol.as_mut()
            && *fill == light_sym_fill
        {
            *fill = dark_sym_fill;
        }
        if self.texts.len() == light.texts.len() {
            for (dst, (lt, dt)) in self
                .texts
                .iter_mut()
                .zip(light.texts.iter().zip(dark.texts.iter()))
            {
                if dst.font.color == lt.font.color {
                    dst.font.color = dt.font.color;
                }
            }
        }
    }
    /// The alpha of the fill of an area: that of `series.fill_opacity`, or
    /// the one the chart fills with when there is none.
    pub(crate) fn fill_alpha(&self, default: u8) -> u8 {
        self.series.fill_opacity.map_or(default, opacity_alpha)
    }
    /// The room on `c` to the left of the plot and to the right of it, made
    /// more where `grid.left` or `grid.right` want the plot further in.
    /// `left` and `right` are what the axes take: from the left edge of `c`
    /// to the plot, and from the plot to the right edge of `c`.
    pub(crate) fn fit_plot(&self, c: &Canvas, left: f32, right: f32) -> (f32, f32) {
        let edges = (
            c.margin.left + left,
            self.width - (c.margin.left + c.width() - right),
        );
        c.plot_edges.set(Some(edges));
        let more = |wanted: Option<f32>, edge: f32| {
            wanted
                .filter(|wanted| wanted.is_finite())
                .map_or(0.0, |wanted| (wanted - edge).max(0.0))
        };
        (
            left + more(self.grid.left, edges.0),
            right + more(self.grid.right, edges.1),
        )
    }
    /// The radius of the marker of a point with `text` in it: as large as
    /// the text needs, its corners 3 pixels inside of the rim, and 15 at
    /// the least.
    pub(crate) fn mark_point_radius(&self, text: &str) -> f32 {
        let font_size = self.series.label.font.size;
        let width = measure_text_width_family(&self.font_family, font_size, text)
            .map(|b| b.width())
            .unwrap_or_default();
        ((width / 2.0).hypot(font_size * 0.36) + 3.0).max(15.0)
    }
    /// How much lower a plot `height` high has to start for the markers of
    /// `lines` to be on it: a marker reaches `MARK_POINT_GAP` and two and a
    /// half of its radius above its point. `axes` are the left axis and the
    /// right one, where there is one.
    pub(crate) fn mark_point_room(
        &self,
        lines: &[&Series],
        axes: (&AxisValues, Option<&AxisValues>),
        height: f32,
    ) -> f32 {
        let mut room = 0.0_f32;
        for series in lines.iter().filter(|s| !s.mark_points.is_empty()) {
            let values = match axes.1 {
                Some(right) if series.y_axis_index != 0 => right,
                _ => axes.0,
            };
            // The points that are marked: the first of the smallest and of
            // the largest values, and those with the indexes asked for.
            let present = || {
                series
                    .iter_values()
                    .enumerate()
                    .filter(|(_, value)| *value != NIL_VALUE)
            };
            let largest = present().fold(
                None,
                |found: Option<(usize, f32)>, (i, value)| match found {
                    Some((_, most)) if most >= value => found,
                    _ => Some((i, value)),
                },
            );
            let smallest =
                present().fold(
                    None,
                    |found: Option<(usize, f32)>, (i, value)| match found {
                        Some((_, least)) if least <= value => found,
                        _ => Some((i, value)),
                    },
                );
            for mark_point in series.mark_points.iter() {
                let point = match mark_point.category {
                    MarkPointCategory::Max => largest,
                    MarkPointCategory::Min => smallest,
                    MarkPointCategory::Index(index) => present().find(|(i, _)| *i == index),
                };
                let Some((i, value)) = point else {
                    continue;
                };
                let text =
                    self.format_series_label(series, i.saturating_add(series.start_index), value);
                let reach = self.mark_point_radius(&text) * 2.5 + MARK_POINT_GAP;
                // How far down the plot the point is, as a share of it. A
                // stacked one is on top of the series below it, wherever
                // that is: at the very top, for all that is known here.
                let down = if series.stack.is_some() || height <= 0.0 {
                    0.0
                } else {
                    (values.get_offset_height(value, height) / height).clamp(0.0, 1.0)
                };
                if down < 1.0 {
                    room = room.max((reach - down * height) / (1.0 - down));
                }
            }
        }
        // Not more than half of the plot, however small that is.
        room.clamp(0.0, (height / 2.0).max(0.0))
    }
    /// The size the tooltips are written in: their own, or that of the
    /// labels they stand in for.
    pub(crate) fn tooltip_font_size(&self, label: f32) -> f32 {
        if self.tooltip.font.size > 0.0 {
            self.tooltip.font.size
        } else {
            label
        }
    }
    /// The color the tooltips are written in: their own, or that of the
    /// labels they stand in for.
    pub(crate) fn tooltip_font_color(&self, label: Color) -> Color {
        if self.tooltip.font.color.is_zero() {
            label
        } else {
            self.tooltip.font.color
        }
    }
}

/// Returns `true` if `url` uses a safe scheme (`http:`, `https:`, `mailto:`) or
/// is a relative URL without an explicit scheme. Rejects `javascript:`, `data:`,
/// `vbscript:`, control characters, etc.
#[allow(dead_code)]
pub(crate) fn is_safe_link_url(url: &str) -> bool {
    let s = url.trim();
    if s.is_empty() || s.chars().any(char::is_control) {
        return false;
    }
    let lower = s.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:")
    {
        return true;
    }
    if s.starts_with('/') || s.starts_with("./") || s.starts_with("../") || s.starts_with('#') {
        return true;
    }
    // Any `:` before the first `/`, `?`, or `#` denotes a URL scheme.
    let prefix = s.split(['/', '?', '#']).next().unwrap_or(s);
    !prefix.contains(':')
}

#[allow(dead_code)]
fn diagram_title_row_height(cfg: &TitleConfig, theme_cfg: &TitleConfig, min_height: f32) -> f32 {
    if cfg.height > 0.0 {
        cfg.height
    } else {
        theme_cfg.height.max(min_height)
    }
}

#[allow(dead_code)]
#[allow(clippy::too_many_arguments)]
fn draw_diagram_title_row(
    canvas: &mut Canvas,
    text: &str,
    cfg: &TitleConfig,
    theme_cfg: &TitleConfig,
    min_height: f32,
    font_family: &str,
    margin_left: f32,
    inner_w: f32,
    cursor_y: f32,
) -> f32 {
    let m = cfg.margin.unwrap_or_default();
    let size = if cfg.font.size > 0.0 {
        cfg.font.size
    } else {
        theme_cfg.font.size
    };
    let color = if !cfg.font.color.is_zero() {
        cfg.font.color
    } else {
        theme_cfg.font.color
    };
    let weight = cfg
        .font
        .weight
        .clone()
        .or_else(|| theme_cfg.font.weight.clone());
    let row_h = diagram_title_row_height(cfg, theme_cfg, min_height);
    let clipped = text_ellipsis(
        font_family,
        size,
        text,
        (inner_w - m.left - m.right).max(20.0),
    );
    let text_w = measure_text_width_family(font_family, size, &clipped)
        .map(|b| b.width())
        .unwrap_or_default();
    let align_x = match cfg.align {
        Align::Center => (inner_w - text_w) * 0.5,
        Align::Right => (inner_w - text_w).max(0.0),
        Align::Left => 0.0,
    };
    canvas.text_unmeasured(Text {
        text: clipped,
        font_family: Some(font_family.to_string()),
        font_size: Some(size),
        font_color: Some(color),
        font_weight: weight,
        x: Some(margin_left + m.left + align_x),
        y: Some(cursor_y + m.top + row_h * 0.5),
        dominant_baseline: Some("central".to_string()),
        ..Default::default()
    });
    cursor_y + m.top + row_h + m.bottom
}

/// Computes the vertical space occupied by the diagram title and subtitle.
#[allow(dead_code)]
pub(crate) fn compute_diagram_header_height(
    base: &ChartBase,
    title_text: Option<&str>,
    theme: &Theme,
) -> f32 {
    let mut h = 0.0_f32;
    if let Some(t) = title_text
        && !t.is_empty()
    {
        let m = base.title.margin.unwrap_or_default();
        h += m.top + diagram_title_row_height(&base.title, &theme.title, 30.0) + m.bottom;
    }
    if !base.sub_title.text.is_empty() {
        let m = base.sub_title.margin.unwrap_or_default();
        h += m.top + diagram_title_row_height(&base.sub_title, &theme.sub_title, 20.0) + m.bottom;
    }
    h
}

/// Renders the diagram title and subtitle header onto `canvas`.
#[allow(dead_code)]
pub(crate) fn draw_diagram_header(
    canvas: &mut Canvas,
    base: &ChartBase,
    font_family: &str,
    title_text: Option<&str>,
    theme: &Theme,
    content_w: f32,
) {
    let inner_w = (content_w - base.margin.left - base.margin.right).max(40.0);
    let mut cursor_y = base.margin.top;

    if let Some(t) = title_text
        && !t.is_empty()
    {
        cursor_y = draw_diagram_title_row(
            canvas,
            t,
            &base.title,
            &theme.title,
            30.0,
            font_family,
            base.margin.left,
            inner_w,
            cursor_y,
        );
    }

    if !base.sub_title.text.is_empty() {
        draw_diagram_title_row(
            canvas,
            &base.sub_title.text,
            &base.sub_title,
            &theme.sub_title,
            20.0,
            font_family,
            base.margin.left,
            inner_w,
            cursor_y,
        );
    }
}

/// Creates a diagram canvas with optional uniform/stretch `viewBox` scaling
/// and overlay texts.
#[allow(dead_code)]
pub(crate) fn create_scaled_diagram_canvas(
    base: &ChartBase,
    content_w: f32,
    content_h: f32,
) -> (Canvas, f32, f32) {
    let cw = content_w.max(1.0);
    let ch = content_h.max(1.0);
    let req_w = base.width;
    let req_h = base.height;

    let (out_w, out_h, view_box) = match (req_w > 0.0, req_h > 0.0) {
        (false, false) => (cw, ch, None),
        (true, false) => (req_w, (ch * (req_w / cw)).max(1.0), Some((cw, ch))),
        (false, true) => ((cw * (req_h / ch)).max(1.0), req_h, Some((cw, ch))),
        (true, true) => (req_w, req_h, Some((cw, ch))),
    };

    let mut canvas = Canvas::new_width_xy(out_w, out_h, base.x, base.y);
    canvas.compact = base.compact;
    canvas.text_as_paths = base.text_as_paths;
    canvas.sketch = base.sketch.clone();
    canvas.explicit_chrome = true;
    canvas.retain_transparent = base.retain_transparent;
    canvas.view_box = view_box;
    if !base.font_family.is_empty() {
        canvas.default_font_family = Some(std::rc::Rc::from(base.font_family.as_str()));
    }
    let texts: &[TextConfig] = &base.texts;
    if !texts.is_empty() {
        canvas.set_texts(overlay_texts(
            texts,
            &base.font_family,
            base.sub_title.font.color,
        ));
    }
    (canvas, out_w, out_h)
}

/// Shared theme and explicit-override state embedded by all 8 diagram chart structs.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct DiagramState {
    pub(crate) theme_name: Option<String>,
    pub(crate) custom_theme: Option<Arc<Theme>>,
    pub(crate) explicit_background: bool,
    pub(crate) explicit_font_family: bool,
    pub(crate) explicit_sketch: bool,
}

#[cfg_attr(
    not(any(
        feature = "mermaid",
        feature = "dot",
        feature = "dbml",
        feature = "wavedrom",
        feature = "svgbob",
        feature = "plantuml",
        feature = "c4",
        feature = "d2"
    )),
    allow(dead_code)
)]
impl DiagramState {
    pub(crate) fn with_theme(base: &mut ChartBase, theme: &str) -> Self {
        let mut y_axis_configs = vec![];
        base.fill_theme(crate::charts::theme::get_theme(theme), &mut y_axis_configs);
        // `0.0` signals auto-size to the diagram layout engines.
        base.width = 0.0;
        base.height = 0.0;
        Self {
            theme_name: (!theme.is_empty()).then(|| theme.to_string()),
            ..Self::default()
        }
    }

    pub(crate) fn with_resolved_theme(base: &mut ChartBase, theme: Arc<Theme>) -> Self {
        let mut y_axis_configs = vec![];
        base.fill_theme(Arc::clone(&theme), &mut y_axis_configs);
        base.width = 0.0;
        base.height = 0.0;
        Self {
            custom_theme: Some(theme),
            ..Self::default()
        }
    }

    pub(crate) fn active_theme(&self) -> Arc<Theme> {
        if let Some(ref custom) = self.custom_theme {
            return Arc::clone(custom);
        }
        let theme_name = self
            .theme_name
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(crate::charts::theme::get_default_theme_name);
        crate::charts::theme::get_theme(&theme_name)
    }

    pub(crate) fn base_theme(&self, theme_name: &str) -> Arc<Theme> {
        self.custom_theme
            .as_ref()
            .map(Arc::clone)
            .unwrap_or_else(|| crate::charts::theme::get_theme(theme_name))
    }

    pub(crate) fn apply_dark_pass(&mut self, base: &mut ChartBase, dark: &Arc<Theme>) {
        let light = self.active_theme();
        let custom_bg = self.has_custom_background(base);
        self.custom_theme = Some(Arc::clone(dark));
        self.theme_name = None;
        crate::charts::adaptive::apply_diagram_dark_theme_delta(base, &light, dark, custom_bg);
    }

    pub(crate) fn has_custom_background(&self, base: &ChartBase) -> bool {
        if self.explicit_background {
            return true;
        }
        let orig_theme = self.active_theme();
        base.background_color != orig_theme.background_color
    }

    pub(crate) fn has_custom_font_family(&self, base: &ChartBase) -> bool {
        if self.explicit_font_family {
            return true;
        }
        let orig_theme = self.active_theme();
        !base.font_family.is_empty() && base.font_family != orig_theme.font_family
    }

    pub(crate) fn has_custom_sketch(&self, base: &ChartBase) -> bool {
        self.explicit_sketch || base.explicit_sketch || base.sketch.is_some()
    }

    pub(crate) fn set_explicit_background_color(&mut self, base: &mut ChartBase, color: Color) {
        base.background_color = color;
        self.explicit_background = true;
    }

    pub(crate) fn set_explicit_font_family(&mut self, base: &mut ChartBase, font_family: String) {
        base.font_family = font_family;
        self.explicit_font_family = true;
    }

    pub(crate) fn set_explicit_sketch(
        &mut self,
        base: &mut ChartBase,
        sketch: Option<SketchConfig>,
    ) {
        base.sketch = sketch;
        base.explicit_sketch = true;
        self.explicit_sketch = true;
    }

    pub(crate) fn resolved_font_family(base: &ChartBase, theme: &Theme) -> String {
        if !base.font_family.is_empty() {
            base.font_family.clone()
        } else if !theme.font_family.is_empty() {
            theme.font_family.clone()
        } else {
            crate::charts::font::DEFAULT_FONT_FAMILY.to_string()
        }
    }
}
