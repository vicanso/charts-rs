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

use std::collections::BTreeMap;

use super::{
    AXIS_TITLE_GAP, AxisTitles, CartesianLayout, ChartBase, LabelBoxes, MAX_STACK_LENGTH,
    XAxisMode, axis_value_params, get_y_axis_config, mark_statistics, overlay_texts,
    reserved_margin, y_axis_split_number,
};
use crate::charts::canvas::Canvas;
use crate::charts::color::*;
use crate::charts::common::*;
use crate::charts::component::*;
use crate::charts::font::text_ellipsis;
use crate::charts::measure_text_width_family;
use crate::charts::theme::DEFAULT_Y_AXIS_WIDTH;
use crate::charts::util::*;
use crate::charts::x_axis::ContinuousX;

impl ChartBase {
    /// Gets y axis values by index.
    pub(crate) fn get_y_axis_values(
        &self,
        y_axis_configs: &[YAxisConfig],
        y_axis_index: usize,
    ) -> (AxisValues, f32) {
        let y_axis_config = get_y_axis_config(y_axis_configs, y_axis_index);
        let mut data_list = vec![];
        // Non-stacked series: include individual values directly.
        for series in self.series_list.iter() {
            if series.y_axis_index == y_axis_index && series.stack.is_none() {
                data_list.extend(series.iter_values());
            }
        }
        // The bounds of a band, and of error bars, have to fit on the axis
        // as well as the values.
        for series in self.series_list.iter() {
            if series.y_axis_index != y_axis_index {
                continue;
            }
            for bounds in [&series.band, &series.error_bar].into_iter().flatten() {
                data_list.extend(bounds.values());
            }
        }
        // Stacked series: the effective max at each x-position is the sum of all
        // series in the same stack group, so collect per-x sums per stack key.
        let mut stack_keys: Vec<String> = vec![];
        for series in self.series_list.iter() {
            if series.y_axis_index == y_axis_index
                && let Some(ref s) = series.stack
                && !stack_keys.contains(s)
            {
                stack_keys.push(s.clone());
            }
        }
        for stack_key in &stack_keys {
            // Keyed by x position rather than a dense Vec: a huge `start_index`
            // from JSON must not allocate a vector that long. Positive and
            // negative values stack separately (each side grows away from 0),
            // so the axis has to cover both partial sums.
            let mut sums: BTreeMap<usize, (f64, f64)> = BTreeMap::new();
            for series in self.series_list.iter() {
                if series.y_axis_index == y_axis_index
                    && series.stack.as_deref() == Some(stack_key.as_str())
                {
                    for (i, v) in series.iter_values().enumerate() {
                        if v == NIL_VALUE {
                            continue;
                        }
                        let actual_i = i.saturating_add(series.start_index);
                        let entry = sums.entry(actual_i).or_insert((0.0, 0.0));
                        if v >= 0.0 {
                            entry.0 += f64::from(v);
                        } else {
                            entry.1 += f64::from(v);
                        }
                    }
                }
            }
            for (pos, neg) in sums.into_values() {
                data_list.push(pos.min(f64::from(f32::MAX)) as f32);
                if neg < 0.0 {
                    data_list.push(neg.max(f64::from(f32::MIN)) as f32);
                }
            }
        }
        if data_list.is_empty() {
            return (AxisValues::default(), 0.0);
        }
        let y_axis_values = get_axis_values(axis_value_params(&y_axis_config, data_list, true));
        let y_axis_width = self.y_axis_width_for(&y_axis_config, &y_axis_values);
        (y_axis_values, y_axis_width)
    }
    /// The width a y axis needs for its labels: the configured `width`,
    /// or the longest (formatted) label plus a small gap.
    pub(crate) fn y_axis_width_for(&self, config: &YAxisConfig, values: &AxisValues) -> f32 {
        if let Some(value) = config.width {
            return value;
        }
        let y_axis_formatter = &config.formatter.clone().unwrap_or_default();
        let mut longest_item: &str = "";
        for item in &values.data {
            if item.chars().count() > longest_item.chars().count() {
                longest_item = item
            }
        }
        let value = format_string(longest_item, y_axis_formatter);
        if let Ok(b) = measure_text_width_family(&self.font_family, config.font.size, &value) {
            b.width() + 5.0
        } else {
            DEFAULT_Y_AXIS_WIDTH
        }
    }
    /// Renders background for canvas.
    pub(crate) fn render_background(&self, c: Canvas) {
        if self.background_color.is_transparent() && !crate::charts::adaptive::in_dual_pass_mode() {
            return;
        }
        let mut c1 = c;
        c1.rect(Rect {
            fill: Some(self.background_color.into()),
            left: 0.0,
            top: 0.0,
            width: self.width,
            height: self.height,
            ..Default::default()
        });
    }
    /// Renders background, title and legend, returning the top offset
    /// for the plotting area: the greater of the title and legend heights
    /// where they share a row, their sum where the legend is below the title.
    pub(crate) fn render_header(&self, c: &mut Canvas) -> f32 {
        self.render_background(c.child(Box::default()));
        let title_height = self.render_title_in_margin(c);

        match self.legend.position {
            Some(Position::Bottom) => {
                // Reserve the legend rows at the bottom; the plot sits above.
                let legend_height = self.legend_height(c.width());
                if legend_height > 0.0 {
                    self.render_legend(c.child(Box {
                        top: c.height() - legend_height,
                        ..Default::default()
                    }));
                    c.margin.bottom += legend_height;
                }
                title_height
            }
            Some(Position::Left) | Some(Position::Right) => {
                let right = self.legend.position == Some(Position::Right);
                let width = self.render_legend_vertical(
                    c.child(Box {
                        top: title_height,
                        ..Default::default()
                    }),
                    right,
                );
                if right {
                    c.margin.right += width;
                } else {
                    c.margin.left += width;
                }
                title_height
            }
            _ => {
                // Beside the title where there is room for both on a row;
                // below it where they would be written over each other.
                if self.legend_meets_title(c.width(), title_height) {
                    let legend_height = self.render_legend(c.child(Box {
                        top: title_height,
                        ..Default::default()
                    }));
                    return title_height + legend_height;
                }
                let legend_height = self.render_legend(c.child(Box::default()));
                // get the max height of title and legend
                legend_height.max(title_height)
            }
        }
    }
    /// Height the horizontal legend takes in a canvas `width` wide, without
    /// drawing it.
    fn legend_height(&self, width: f32) -> f32 {
        let entries = self.legend_entries();
        let legends: Vec<&str> = entries.iter().map(|(name, _)| *name).collect();
        if legends.is_empty() {
            return 0.0;
        }
        let legend_margin = self.legend.margin.unwrap_or_default();
        let rows = wrap_legends_to_rows(
            &self.font_family,
            self.legend.font.size,
            &legends,
            width - legend_margin.left - legend_margin.right,
        );
        (self.legend.font.size + LEGEND_MARGIN) * rows.len() as f32
            + legend_margin.top
            + legend_margin.bottom
    }
    /// Draws the legend entries stacked vertically along the left (or right)
    /// edge and returns the width they take, margins included.
    fn render_legend_vertical(&self, c: Canvas, right: bool) -> f32 {
        let entries = self.legend_entries();
        let legends: Vec<&str> = entries.iter().map(|(name, _)| *name).collect();
        if legends.is_empty() {
            return 0.0;
        }
        let widths = measure_legend_widths(&self.font_family, self.legend.font.size, &legends);
        let max_width = widths.iter().copied().fold(0.0_f32, f32::max);
        let legend_margin = self.legend.margin.unwrap_or_default();
        let margin_width = legend_margin.left + legend_margin.right;
        let mut legend_canvas = c.child(legend_margin);
        let left = if right {
            legend_canvas.width() - max_width
        } else {
            0.0
        };
        let unit_height = self.legend.font.size + LEGEND_MARGIN;
        let mut top = 0.0;
        for (name, color) in entries.iter() {
            if name.is_empty() {
                continue;
            }
            let color = *color;
            let fill = if self.is_light {
                Some(self.background_color)
            } else {
                Some(color)
            };
            legend_canvas.legend(Legend {
                text: name.to_string(),
                font_size: self.legend.font.size,
                font_family: self.font_family.clone(),
                font_color: Some(self.legend.font.color),
                font_weight: self.legend.font.weight.clone(),
                stroke_color: Some(color),
                fill,
                left,
                top,
                category: self.legend.category.clone(),
            });
            top += unit_height;
        }
        max_width + margin_width + LEGEND_MARGIN
    }
    /// Computes the height consumed by `title` and `sub_title` including margins
    /// for auto-sized charts (`StatChart`, `TimelineChart`).
    pub(crate) fn header_title_height(&self) -> f32 {
        let mut title_height = 0.0;
        if !self.title.text.is_empty() {
            title_height += self.title.height.max(self.title.font.size);
            if let Some(value) = self.title.margin {
                title_height += value.top + value.bottom;
            }
        }
        if !self.sub_title.text.is_empty() {
            if self.title.text.is_empty() {
                title_height += self.title.height.max(self.title.font.size);
            }
            title_height += self.sub_title.height.max(self.sub_title.font.size);
            if let Some(value) = self.sub_title.margin {
                title_height += value.top + value.bottom;
            }
        }
        title_height
    }
    /// Sets the margin of the canvas of a chart — its own, and around that
    /// the room its texts reserve — and renders the title within it. The
    /// height it returns is that of the title in a chart whose texts
    /// reserve nothing: what is below the title is as far below it then.
    pub(crate) fn render_title_in_margin(&self, c: &mut Canvas) -> f32 {
        let reserved = reserved_margin(&self.texts, &self.font_family);
        c.margin = Box {
            left: self.margin.left + reserved.left,
            top: self.margin.top + reserved.top,
            right: self.margin.right + reserved.right,
            bottom: self.margin.bottom + reserved.bottom,
        };
        let title_height = self.render_title(c.child(Box::default()));
        // A title counts its height from the top of the canvas, and the
        // room reserved up there is none of its own.
        if title_height > 0.0 {
            title_height - reserved.top
        } else {
            title_height
        }
    }
    /// Render title widget for canvas.
    pub(crate) fn render_title(&self, c: Canvas) -> f32 {
        let mut title_height = 0.0;

        if !self.title.text.is_empty() {
            let title_margin = self.title.margin.unwrap_or_default();
            let (title_text, x, _) = self.title_text(&self.title, c.width());
            let title_margin_bottom = title_margin.bottom;
            let b = c.child(title_margin).text(Text {
                text: title_text,
                font_family: Some(self.font_family.clone()),
                font_size: Some(self.title.font.size),
                font_weight: self.title.font.weight.clone(),
                font_color: Some(self.title.font.color),
                line_height: Some(self.title.height),
                x: Some(x),
                ..Default::default()
            });
            title_height = b.outer_height() + title_margin_bottom;
        }
        if !self.sub_title.text.is_empty() {
            let mut sub_title_margin = self.sub_title.margin.unwrap_or_default();
            let (sub_title_text, x, _) = self.title_text(&self.sub_title, c.width());
            let sub_title_margin_bottom = sub_title_margin.bottom;
            sub_title_margin.top += self.title.height;
            let b = c.child(sub_title_margin).text(Text {
                text: sub_title_text,
                font_family: Some(self.font_family.clone()),
                font_size: Some(self.sub_title.font.size),
                font_color: Some(self.sub_title.font.color),
                line_height: Some(self.sub_title.height),
                font_weight: self.sub_title.font.weight.clone(),
                x: Some(x),
                ..Default::default()
            });
            title_height = b.outer_height() + sub_title_margin_bottom;
        }
        title_height
    }
    /// Where a title or a sub-title is written on a canvas `width` wide: its
    /// text, cut to fit, the x it starts at and how wide it is.
    pub(super) fn title_text(&self, title: &TitleConfig, width: f32) -> (String, f32, f32) {
        let margin = title.margin.unwrap_or_default();
        // A title wider than the canvas is cut with an ellipsis rather
        // than pushed to a negative x and clipped.
        let text = text_ellipsis(
            &self.font_family,
            title.font.size,
            &title.text,
            width - margin.left - margin.right,
        );
        let (mut x, mut text_width) = (0.0, 0.0);
        if let Ok(b) = measure_text_width_family(&self.font_family, title.font.size, &text) {
            text_width = b.width();
            x = match title.align {
                Align::Center => (width - b.width()) / 2.0,
                Align::Right => width - b.width(),
                _ => 0.0,
            }
        }
        (text, x, text_width)
    }
    /// Whether a legend across the top of a canvas `width` wide would be
    /// written over the title or the sub-title, which are `title_height`
    /// high together: both across and down they have to meet. A legend
    /// with a top margin has been put where it is wanted, and is left
    /// there.
    fn legend_meets_title(&self, width: f32, title_height: f32) -> bool {
        // Less than this between them is as good as meeting.
        const GAP: f32 = 10.0;
        let entries = self.legend_entries();
        let margin = self.legend.margin.unwrap_or_default();
        if entries.is_empty() || title_height <= 0.0 || margin.top != 0.0 {
            return false;
        }
        let legends: Vec<&str> = entries.iter().map(|(name, _)| *name).collect();
        let legend_width = width - margin.left - margin.right;
        let rows = wrap_legends_to_rows(
            &self.font_family,
            self.legend.font.size,
            &legends,
            legend_width,
        );
        let (mut left, mut right) = (f32::MAX, f32::MIN);
        for (row_width, _) in rows.iter() {
            let row_left = match self.legend.align {
                Align::Right => legend_width - row_width,
                Align::Left => 0.0,
                Align::Center => (legend_width - row_width) / 2.0,
            }
            .max(0.0)
                + margin.left;
            left = left.min(row_left);
            right = right.max(row_left + row_width);
        }
        let (top, bottom) = (
            margin.top,
            margin.top + (self.legend.font.size + LEGEND_MARGIN) * rows.len() as f32,
        );
        // The title on its row, the sub-title on the one below.
        [
            (&self.title, 0.0, self.title.height),
            (&self.sub_title, self.title.height, title_height),
        ]
        .into_iter()
        .filter(|(title, _, _)| !title.text.is_empty())
        .any(|(title, title_top, title_bottom)| {
            let (_, x, text_width) = self.title_text(title, width);
            let title_left = title.margin.unwrap_or_default().left + x;
            left < title_left + text_width + GAP
                && right > title_left - GAP
                && top < title_bottom
                && bottom > title_top
        })
    }
    /// Renders legend widget for canvas.
    pub(crate) fn render_legend(&self, c: Canvas) -> f32 {
        let entries = self.legend_entries();
        self.render_legend_entries(c, &entries)
    }
    /// The legend entries of the series: name and color, in series order.
    fn legend_entries(&self) -> Vec<(&str, Color)> {
        if !self.legend.show.unwrap_or(true) {
            return vec![];
        }
        self.series_list
            .iter()
            .enumerate()
            .map(|(index, series)| {
                let color = get_color(&self.series.colors, series.index.unwrap_or(index));
                (series.name.as_str(), color)
            })
            .collect()
    }
    /// Draws the given legend entries in rows across the top of `c` (the
    /// series legend, or e.g. a graph's categories) and returns the height
    /// they take, margins included.
    pub(crate) fn render_legend_entries(&self, c: Canvas, entries: &[(&str, Color)]) -> f32 {
        if entries.is_empty() {
            return 0.0;
        }
        let legends: Vec<&str> = entries.iter().map(|(name, _)| *name).collect();
        let legend_margin = self.legend.margin.unwrap_or_default();
        let legend_margin_value = legend_margin.top + legend_margin.bottom;
        let mut legend_canvas = c.child(legend_margin);
        let legend_canvas_width = legend_canvas.width();
        let rows = wrap_legends_to_rows(
            &self.font_family,
            self.legend.font.size,
            &legends,
            legend_canvas_width,
        );
        let mut current_legend_index = 0;
        let legend_unit_height = self.legend.font.size + LEGEND_MARGIN;
        let mut legend_top = 0.0;
        let row_count = rows.len();
        for (row_index, (legend_width, legend_texts)) in rows.iter().enumerate() {
            let mut legend_left = match self.legend.align {
                Align::Right => legend_canvas_width - legend_width,
                Align::Left => 0.0,
                Align::Center => (legend_canvas_width - legend_width) / 2.0,
            };
            if legend_left < 0.0 {
                legend_left = 0.0;
            }
            for _text in legend_texts.iter() {
                let index = current_legend_index;
                current_legend_index += 1;
                let Some((name, color)) = entries.get(index) else {
                    continue;
                };
                if name.is_empty() {
                    continue;
                }
                let color = *color;
                let fill = if self.is_light {
                    Some(self.background_color)
                } else {
                    Some(color)
                };
                let b = legend_canvas.legend(Legend {
                    text: name.to_string(),
                    font_size: self.legend.font.size,
                    font_family: self.font_family.clone(),
                    font_color: Some(self.legend.font.color),
                    font_weight: self.legend.font.weight.clone(),
                    stroke_color: Some(color),
                    fill,
                    left: legend_left,
                    top: legend_top,
                    category: self.legend.category.clone(),
                });
                legend_left += b.width() + LEGEND_MARGIN;
            }
            // if not the last row, add the legend unit height
            if row_index < row_count - 1 {
                legend_top += legend_unit_height;
            }
        }
        legend_unit_height + legend_top + legend_margin_value
    }
    /// Draws the header, grid, y axes and x axis of a cartesian chart whose
    /// value ranges come from `series_list`, and returns the plot frame.
    /// `lines` are the series that are drawn as lines, which may have
    /// markers above their points: the plot leaves room for those.
    pub(crate) fn layout_cartesian(
        &self,
        c: Canvas,
        y_axis_configs: &[YAxisConfig],
        x_mode: XAxisMode,
        lines: &[&Series],
    ) -> CartesianLayout {
        let mut c = c;
        let axis_top = self.render_header(&mut c);
        let left = self.get_y_axis_values(y_axis_configs, 0);
        let right = if self.series_list.iter().any(|s| s.y_axis_index != 0) {
            Some(self.get_y_axis_values(y_axis_configs, 1))
        } else {
            None
        };
        self.layout_cartesian_with(c, y_axis_configs, axis_top, left, right, x_mode, lines)
    }
    /// Takes the space the axis titles need off the edges of `c`: the x
    /// title below the x axis, the y titles beside the y axes. Call it once
    /// the header is drawn and before sizing the plot, then draw the titles
    /// with [`Self::render_axis_titles`] when the plot is known.
    pub(crate) fn reserve_axis_titles(
        &self,
        c: &mut Canvas,
        y_axis_configs: &[YAxisConfig],
        x_title: &str,
        right_axis: bool,
    ) -> AxisTitles {
        let outer = c.clone();
        let strip = |title: Option<&str>, font_size: f32| -> f32 {
            match title {
                Some(text) if !text.is_empty() => font_size + AXIS_TITLE_GAP,
                _ => 0.0,
            }
        };
        let bottom = if self.x_axis.hidden {
            0.0
        } else {
            strip(Some(x_title), self.x_axis.font.size)
        };
        let side = |index: usize| -> f32 {
            match y_axis_configs.get(index) {
                Some(config) if !self.y_axis_hidden => {
                    strip(config.title.as_deref(), config.font.size)
                }
                _ => 0.0,
            }
        };
        let left = side(0);
        let right = if right_axis { side(1) } else { 0.0 };
        c.margin.bottom += bottom;
        c.margin.left += left;
        c.margin.right += right;
        AxisTitles {
            outer,
            bottom,
            left,
            right,
        }
    }
    /// Draws the axis titles reserved by [`Self::reserve_axis_titles`],
    /// centred on the plot: `plot_left` / `plot_top` are its offset in the
    /// canvas the space was taken from, `plot_width` / `plot_height` its
    /// size.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_axis_titles(
        &self,
        titles: &AxisTitles,
        y_axis_configs: &[YAxisConfig],
        x_title: &str,
        plot_left: f32,
        plot_top: f32,
        plot_width: f32,
        plot_height: f32,
    ) {
        let mut outer = titles.outer.clone();
        if titles.bottom > 0.0 {
            outer.text_unmeasured(Text {
                text: x_title.to_string(),
                font_family: Some(self.font_family.clone()),
                font_size: Some(self.x_axis.font.size),
                font_color: Some(self.x_axis.font.color),
                font_weight: self.x_axis.font.weight.clone(),
                x: Some(titles.left + plot_left + plot_width / 2.0),
                // The baseline sits a descender above the bottom edge.
                y: Some(outer.height() - self.x_axis.font.size * 0.25),
                text_anchor: Some("middle".to_string()),
                ..Default::default()
            });
        }
        // The y titles read bottom-to-top on the left and top-to-bottom on
        // the right, centred on the plot's height. A rotated text is placed
        // by its transform alone, in absolute coordinates.
        let center_y = outer.margin.top + plot_top + plot_height / 2.0;
        for (index, strip, angle) in [(0, titles.left, -90), (1, titles.right, 90)] {
            let Some(config) = y_axis_configs.get(index) else {
                continue;
            };
            let Some(title) = config.title.as_deref() else {
                continue;
            };
            if strip <= 0.0 {
                continue;
            }
            let inset = config.font.size * 0.85;
            let x = if index == 0 {
                outer.margin.left + inset
            } else {
                outer.margin.left + outer.width() - inset
            };
            outer.append(Component::Text(Text {
                text: title.to_string(),
                font_family: Some(self.font_family.clone()),
                font_size: Some(config.font.size),
                font_color: Some(config.font.color),
                font_weight: config.font.weight.clone(),
                transform: Some(format!(
                    "translate({},{}) rotate({angle})",
                    format_float(x),
                    format_float(center_y)
                )),
                text_anchor: Some("middle".to_string()),
                ..Default::default()
            }));
        }
    }
    /// [`Self::layout_cartesian`] with precomputed value ranges (and their
    /// axis widths), for charts whose data does not live in `series_list`.
    /// `axis_top` is the height the header took.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn layout_cartesian_with(
        &self,
        c: Canvas,
        y_axis_configs: &[YAxisConfig],
        axis_top: f32,
        left: (AxisValues, f32),
        right: Option<(AxisValues, f32)>,
        x_mode: XAxisMode,
        lines: &[&Series],
    ) -> CartesianLayout {
        let mut c = c;
        let titles =
            self.reserve_axis_titles(&mut c, y_axis_configs, &self.x_axis.title, right.is_some());
        let (left_values, mut left_width) = left;
        let has_right = right.is_some();
        let (right_values, mut right_width) = right.unwrap_or_default();
        // The value ranges are still needed to place the series when the
        // axes are hidden; only their space is dropped.
        if self.y_axis_hidden {
            left_width = 0.0;
            right_width = 0.0;
        }
        // Further in, where the plot is to line up with others.
        let (left_width, right_width) = self.fit_plot(&c, left_width, right_width);
        // A canvas too small for the header and the x axis has no plot
        // area left; clamp instead of emitting negative sizes.
        let axis_width = (c.width() - left_width - right_width).max(0.0);
        let x = match x_mode {
            XAxisMode::Category => None,
            XAxisMode::Points => self.continuous_x(axis_width, false),
            XAxisMode::Bands => self.continuous_x(axis_width, true),
            XAxisMode::Range { min, max, tick } => Some(ContinuousX {
                min,
                max,
                width: axis_width,
                band_width: 0.0,
                time: false,
                tick_step: Some(tick),
            }),
        };
        // The ticks of a continuous axis are chosen to fit, so its labels
        // never need the extra height rotated categories do.
        let x_axis_height = match x {
            Some(_) if self.x_axis.hidden => 0.0,
            Some(_) => self.x_axis.height,
            None => self.x_axis_height_for(c.width() - left_width - right_width),
        };
        let axis_height = (c.height() - x_axis_height - axis_top).max(0.0);
        // A marker is above its point, and above the plot where the point
        // is near the top of it: the plot starts that much lower, below
        // what is written above it.
        let room = self.mark_point_room(
            lines,
            (&left_values, has_right.then_some(&right_values)),
            axis_height,
        );
        let (axis_top, axis_height) = (axis_top + room, axis_height - room);
        self.render_axis_titles(
            &titles,
            y_axis_configs,
            &self.x_axis.title,
            left_width,
            axis_top,
            axis_width,
            axis_height,
        );
        // minus the height of top text area
        if axis_top > 0.0 {
            c = c.child(Box {
                top: axis_top,
                ..Default::default()
            });
        }
        self.render_empty_text(c.child(Box {
            left: left_width,
            right: right_width,
            bottom: x_axis_height,
            ..Default::default()
        }));
        self.render_grid(
            c.child(Box {
                left: left_width,
                ..Default::default()
            }),
            y_axis_configs,
            &left_values.data,
            axis_width,
            axis_height,
        );
        if !self.y_axis_hidden && left_width > 0.0 {
            self.render_y_axis(
                c.child(Box::default()),
                y_axis_configs,
                left_values.data.clone(),
                axis_height,
                left_width,
                0,
            );
        }
        if !self.y_axis_hidden && right_width > 0.0 {
            self.render_y_axis(
                c.child(Box {
                    left: c.width() - right_width,
                    ..Default::default()
                }),
                y_axis_configs,
                right_values.data.clone(),
                axis_height,
                right_width,
                1,
            );
        }
        if !self.x_axis.hidden {
            let axis_canvas = c.child(Box {
                top: c.height() - x_axis_height,
                left: left_width,
                right: right_width,
                ..Default::default()
            });
            match &x {
                Some(scale) => {
                    self.render_continuous_x_axis(axis_canvas, scale, axis_width, x_axis_height)
                }
                None => self.render_x_axis_with_height(
                    axis_canvas,
                    self.x_axis.data.clone(),
                    axis_width,
                    x_axis_height,
                ),
            }
        }
        // As `axis_height`: none where the canvas has no room for a plot.
        let max_height = (c.height() - x_axis_height).max(0.0);
        let x_count = if x.is_some() {
            self.x_count()
        } else {
            self.x_axis.data.len()
        };
        CartesianLayout {
            canvas: c,
            left: left_values,
            right: right_values,
            left_width,
            right_width,
            axis_height,
            axis_width,
            max_height,
            x,
            x_count,
        }
    }
    /// The canvas a chart draws on: its size and position, with the
    /// output options (`compact`) applied.
    pub(crate) fn new_canvas(&self) -> Canvas {
        let mut c = Canvas::new_width_xy(self.width, self.height, self.x, self.y);
        c.compact = self.compact;
        c.text_as_paths = self.text_as_paths;
        c.sketch = self.sketch.clone();
        if !self.font_family.is_empty() {
            c.default_font_family = Some(std::rc::Rc::from(self.font_family.as_str()));
        }
        c.set_texts(overlay_texts(
            &self.texts,
            &self.font_family,
            self.sub_title.font.color,
        ));
        c
    }
    /// Turns the values of the stacked series into their shares of the
    /// stack, in percent, and the value axes into percent axes. This is
    /// what `stack_percent` draws: the chart with these values instead.
    pub(crate) fn apply_stack_percent(&mut self, y_axis_configs: &mut [YAxisConfig]) {
        self.stack_percent = false;
        // The stacks, as the charts tell them apart: by name and axis.
        let key = |series: &Series| {
            series
                .stack
                .as_ref()
                .map(|stack| (stack.clone(), series.y_axis_index))
        };
        let mut stacks: Vec<(String, usize)> = vec![];
        for series in self.series_list.iter() {
            if let Some(key) = key(series)
                && !stacks.contains(&key)
            {
                stacks.push(key);
            }
        }
        let mut has_negative = false;
        let max_stack = crate::charts::limits::active_limits().map_or(MAX_STACK_LENGTH, |l| {
            l.max_data_points.min(MAX_STACK_LENGTH)
        });
        for stack in stacks.iter() {
            // What the values of the stack add up to at every category;
            // a negative value takes its share too, on the other side of 0.
            let mut totals: Vec<f64> = vec![];
            for series in self
                .series_list
                .iter()
                .filter(|s| key(s).as_ref() == Some(stack))
            {
                for (i, value) in series.iter_values().enumerate() {
                    let index = i.saturating_add(series.start_index);
                    if value == NIL_VALUE || index >= max_stack {
                        continue;
                    }
                    if totals.len() <= index {
                        totals.resize(index + 1, 0.0);
                    }
                    totals[index] += f64::from(value).abs();
                    has_negative |= value < 0.0;
                }
            }
            for series in self
                .series_list
                .iter_mut()
                .filter(|s| key(s).as_ref() == Some(stack))
            {
                let start_index = series.start_index;
                for (i, value) in series.data.iter_mut().enumerate() {
                    let total = totals.get(i.saturating_add(start_index)).copied();
                    let known = value.filter(|v| v.is_finite() && *v != NIL_VALUE);
                    if let (Some(v), Some(total)) = (known, total) {
                        *value = Some(if total > 0.0 && total.is_finite() {
                            (f64::from(v) / total * 100.0) as f32
                        } else {
                            0.0
                        });
                    }
                }
            }
        }
        if stacks.is_empty() {
            return;
        }
        // The axes of the stacks read in percent, up to 100, with ticks on
        // whole percents — unless they are set otherwise.
        for (index, config) in y_axis_configs.iter_mut().enumerate() {
            if !stacks.iter().any(|(_, axis)| *axis == index) {
                continue;
            }
            if config.formatter.is_none() {
                config.formatter = Some("{c}%".to_string());
            }
            if config.max.is_none() && config.min.is_none() && !has_negative {
                config.max = Some(100.0);
                let split = config.split_number;
                if split == 0 || 100 % split != 0 {
                    config.split_number = 5;
                }
            }
        }
        if self.series.label.formatter.is_empty() {
            self.series.label.formatter = "{c}%".to_string();
        }
    }
    /// True when there is nothing to draw: no series, or only empty ones.
    pub(crate) fn has_no_data(&self) -> bool {
        self.series_list.iter().all(|s| {
            s.data.iter().all(Option::is_none)
                && s.band
                    .as_ref()
                    .is_none_or(|band| band.values().next().is_none())
        })
    }
    /// Draws `empty_text` centered in `c` when the chart has no data.
    pub(crate) fn render_empty_text(&self, c: Canvas) {
        let Some(text) = self.empty_text.as_deref() else {
            return;
        };
        if text.is_empty() || !self.has_no_data() {
            return;
        }
        let mut c = c;
        c.text(Text {
            text: text.to_string(),
            font_family: Some(self.font_family.clone()),
            font_size: Some(self.series.label.font.size),
            font_color: Some(self.series.label.font.color),
            x: Some(c.width() / 2.0),
            y: Some(c.height() / 2.0),
            text_anchor: Some("middle".to_string()),
            dominant_baseline: Some("central".to_string()),
            ..Default::default()
        });
    }
    /// The `data-*` attributes of one data point: its series, x category and
    /// value, for callers that make the SVG interactive.
    pub(crate) fn point_dataset(
        &self,
        series: &Series,
        index: usize,
        value: f32,
    ) -> Vec<(String, String)> {
        let mut dataset = Vec::with_capacity(3);
        dataset.push(("series".to_string(), series.name.clone()));
        if let Some(category) = self.x_label(series, index) {
            dataset.push(("category".to_string(), category.into_owned()));
        }
        dataset.push(("value".to_string(), format_float(value)));
        dataset
    }
    /// Draws the mark lines (average / min / max / fixed value) of each
    /// series across the plot area, labelled above their right end.
    pub(crate) fn render_mark_line(
        &self,
        c: Canvas,
        series_list: &[&Series],
        y_axis_values_list: &[&AxisValues],
        max_height: f32,
    ) {
        let mut c = c;
        for (index, series) in series_list.iter().enumerate() {
            if series.mark_lines.is_empty() && series.mark_areas.is_empty() {
                continue;
            }
            let y_axis_values = if series.y_axis_index >= y_axis_values_list.len() {
                y_axis_values_list[0]
            } else {
                y_axis_values_list[series.y_axis_index]
            };
            let color = get_color(&self.series.colors, series.index.unwrap_or(index));
            let values: Vec<f32> = series.iter_values().filter(|v| *v != NIL_VALUE).collect();
            let stat = mark_statistics(&values);
            // Bands first, so the lines stay visible on top of them.
            for mark_area in series.mark_areas.iter() {
                let (Some(from), Some(to)) = (stat(&mark_area.from), stat(&mark_area.to)) else {
                    continue;
                };
                let y_from = y_axis_values.get_offset_height(from, max_height);
                let y_to = y_axis_values.get_offset_height(to, max_height);
                c.rect(Rect {
                    fill: Some(mark_area.fill(color).into()),
                    left: 0.0,
                    top: y_from.min(y_to),
                    width: c.width(),
                    height: (y_from - y_to).abs(),
                    ..Default::default()
                });
            }
            for mark_line in series.mark_lines.iter() {
                let Some(value) = stat(&mark_line.category) else {
                    continue;
                };
                let color = mark_line.color.unwrap_or(color);
                let y = y_axis_values.get_offset_height(value, max_height);
                let arrow_width = 10.0;
                c.circle(Circle {
                    stroke_color: Some(color),
                    fill: Some(color),
                    cx: 3.0,
                    cy: y,
                    r: 3.5,
                    ..Default::default()
                });
                c.line(Line {
                    color: Some(color),
                    left: 8.0,
                    top: y,
                    right: c.width() - arrow_width,
                    bottom: y,
                    stroke_width: mark_line.stroke_width.unwrap_or(1.0),
                    stroke_dash_array: mark_line.dash(),
                    ..Default::default()
                });
                c.arrow(Arrow {
                    x: c.width() - arrow_width,
                    y,
                    stroke_color: color,
                    ..Arrow::default()
                });
                // Inside the plot area, so it is never clipped by the canvas.
                c.text(Text {
                    text: format_float(value),
                    font_family: Some(self.font_family.clone()),
                    font_size: Some(self.series.label.font.size),
                    font_color: Some(self.series.label.font.color),
                    x: Some(c.width() - arrow_width - 4.0),
                    y: Some(y),
                    dy: Some(-6.0),
                    text_anchor: Some("end".to_string()),
                    ..Default::default()
                });
            }
        }
    }
    /// Formats the label of one data point with `series.label.formatter`;
    /// `{b}` is the x axis category at `index`.
    pub(crate) fn format_series_label(&self, series: &Series, index: usize, value: f32) -> String {
        let category = self.x_label(series, index);
        format_series_label(
            &self.series.label.formatter,
            value,
            &series.name,
            category.as_deref().unwrap_or(""),
        )
    }
    /// Renders grid for canvas, the axis width is the right padding of grid canvas,
    /// and the axis height is the bottom padding of grid canvas.
    pub(crate) fn render_grid(
        &self,
        c: Canvas,
        y_axis_configs: &[YAxisConfig],
        y_axis_data: &[String],
        axis_width: f32,
        axis_height: f32,
    ) {
        let mut c1 = c;
        let y_axis_config = get_y_axis_config(y_axis_configs, 0);
        let axis_split_number = y_axis_split_number(&y_axis_config, y_axis_data);
        c1.grid(Grid {
            right: axis_width,
            bottom: axis_height,
            color: Some(self.grid.stroke_color),
            stroke_width: self.grid.stroke_width,
            stroke_dash_array: self.grid.stroke_dash_array.clone(),
            horizontals: axis_split_number,
            hidden_horizontals: vec![axis_split_number],
            ..Default::default()
        });
    }
    /// Renders y axis for canvas, if the axis index greater than zero means the right y axis.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_y_axis(
        &self,
        c: Canvas,
        y_axis_configs: &[YAxisConfig],
        data: Vec<String>,
        axis_height: f32,
        axis_width: f32,
        axis_index: usize,
    ) {
        let c1 = c;
        let y_axis_config = &get_y_axis_config(y_axis_configs, axis_index);
        let mut position = Position::Left;
        if axis_index > 0 {
            position = Position::Right;
        }
        let mut name_align = Align::Left;
        if let Some(value) = &y_axis_config.name_align {
            name_align = value.clone();
        }
        let margin = y_axis_config.margin.unwrap_or_default();
        c1.child(margin).axis(Axis {
            position,
            height: axis_height,
            width: axis_width,
            split_number: y_axis_split_number(y_axis_config, &data),
            font_family: self.font_family.clone(),
            stroke_color: Some(y_axis_config.stroke_color),
            stroke_width: y_axis_config.stroke_width.unwrap_or(1.0),
            name_align,
            name_gap: y_axis_config.name_gap,
            font_color: Some(y_axis_config.font.color),
            font_size: y_axis_config.font.size,
            font_weight: y_axis_config.font.weight.clone(),
            data,
            formatter: y_axis_config.formatter.clone(),
            ..Default::default()
        });
    }
    /// Renders x axis widget for canvas, the `x_axis.boundary_gap` parameter set to false,
    /// the align will be left.
    pub(crate) fn render_x_axis(&self, c: Canvas, data: Vec<String>, axis_width: f32) {
        self.render_x_axis_with_height(c, data, axis_width, self.x_axis.height)
    }
    /// The height the x axis needs for its labels: `x_axis.height`, or more
    /// when the labels are rotated to fit (`x_axis.label_overflow` or `x_axis.name_rotate`).
    pub(crate) fn x_axis_height_for(&self, axis_width: f32) -> f32 {
        if self.x_axis.hidden {
            return 0.0;
        }
        if self.x_axis.data.is_empty() {
            return self.x_axis.height;
        }
        let mut total = 0.0;
        let mut widest = 0.0_f32;
        for text in self.x_axis.data.iter() {
            if let Ok(b) = measure_text_width_family(&self.font_family, self.x_axis.font.size, text)
            {
                total += b.width();
                widest = widest.max(b.width());
            }
        }
        if self.x_axis.name_rotate != 0.0 {
            let angle = self.x_axis.name_rotate;
            let needed = self.x_axis.font.size
                + self.x_axis.name_gap
                + widest * angle.sin().abs()
                + self.x_axis.font.size * 0.3 * angle.cos().abs()
                + 4.0;
            return self.x_axis.height.max(needed);
        }
        if self.x_axis.label_overflow != AxisLabelOverflow::Rotate || total <= axis_width {
            return self.x_axis.height;
        }
        // Rotated 45°: the label's projection plus the tick and gap.
        let rotated = (widest + self.x_axis.font.size) * std::f32::consts::FRAC_1_SQRT_2;
        self.x_axis.height.max(rotated + self.x_axis.name_gap + 8.0)
    }
    /// [`Self::render_x_axis`] with an explicit axis height.
    pub(crate) fn render_x_axis_with_height(
        &self,
        c: Canvas,
        data: Vec<String>,
        axis_width: f32,
        x_axis_height: f32,
    ) {
        let c1 = c;

        let mut split_number = data.len();
        let name_align = if self.x_axis.boundary_gap.unwrap_or(true) {
            Align::Center
        } else {
            split_number = split_number.saturating_sub(1);
            Align::Left
        };
        let margin = self.x_axis.margin.unwrap_or_default();
        c1.child(margin).axis(Axis {
            height: x_axis_height,
            width: axis_width,
            split_number,
            font_family: self.font_family.clone(),
            data,
            font_color: Some(self.x_axis.font.color),
            font_weight: self.x_axis.font.weight.clone(),
            stroke_color: Some(self.x_axis.stroke_color),
            stroke_width: self.x_axis.stroke_width.unwrap_or(1.0),
            font_size: self.x_axis.font.size,
            name_gap: self.x_axis.name_gap,
            name_rotate: self.x_axis.name_rotate,
            name_align,
            label_overflow: self.x_axis.label_overflow.clone(),
            ..Default::default()
        });
    }
    /// Renders series label widget for canvas.
    pub(crate) fn render_series_label(&self, c: Canvas, series_labels_list: Vec<Vec<SeriesLabel>>) {
        if series_labels_list.is_empty() {
            return;
        }
        let mut c1 = c;
        // Boxes of the labels drawn so far, when overlapping ones are hidden.
        let mut placed = LabelBoxes::new(self.series.label.hide_overlap);
        for series_labels in series_labels_list.iter() {
            for series_label in series_labels.iter() {
                let mut dx = None;
                let mut width = 0.0;
                if let Ok(value) = measure_text_width_family(
                    &self.font_family,
                    self.series.label.font.size,
                    &series_label.text,
                ) {
                    width = value.width();
                    dx = Some(-value.width() / 2.0);
                }
                // The label sits centred above its point (see `dy`), unless
                // that would push it off the canvas: a point on the edge of
                // the plot keeps its whole label.
                let centred = series_label.point.x - width / 2.0;
                let left = centred
                    .min(c1.width() + c1.margin.right - width)
                    .max(-c1.margin.left);
                if left != centred {
                    dx = Some(left - series_label.point.x);
                }
                let bottom = series_label.point.y - 8.0;
                if !placed.try_place(
                    left,
                    bottom - self.series.label.font.size,
                    width,
                    self.series.label.font.size,
                ) {
                    continue;
                }
                c1.text_unmeasured(Text {
                    text: series_label.text.clone(),
                    dy: Some(-8.0),
                    dx,
                    font_family: Some(self.font_family.clone()),
                    font_color: Some(self.series.label.font.color),
                    font_size: Some(self.series.label.font.size),
                    font_weight: self.series.label.font.weight.clone(),
                    x: Some(series_label.point.x),
                    y: Some(series_label.point.y),
                    ..Default::default()
                });
            }
        }
    }
}
