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

//! Non-Cartesian outer chrome shared across chart types: canvas creation,
//! background rect, title/sub-title layout, horizontal and vertical legends,
//! empty-data placeholders, and margin-reserving overlay texts.

use super::ChartBase;
use crate::charts::canvas::{self, Canvas};
use crate::charts::color::*;
use crate::charts::common::*;
use crate::charts::component::*;
use crate::charts::font::text_ellipsis;
use crate::charts::measure_text_width_family;
use crate::charts::util::*;

/// The font size a text over a chart is written in: 12 where it has none.
fn overlay_font_size(text: &TextConfig) -> f32 {
    if text.font.size.is_nan() || text.font.size <= 0.0 {
        12.0
    } else {
        text.font.size
    }
}

/// The texts over a chart as its canvas writes them: in the font family of
/// the chart, and where they do not say otherwise 12 pixels high and in
/// `color` (that of the sub-title, or black where a chart has none).
pub(crate) fn overlay_texts(
    texts: &[TextConfig],
    font_family: &str,
    color: Color,
) -> Vec<canvas::OverlayText> {
    texts
        .iter()
        .filter(|text| !text.text.is_empty())
        .map(|text| {
            let mut config = text.clone();
            config.font.size = overlay_font_size(text);
            if config.font.color.is_zero() {
                config.font.color = if color.is_zero() {
                    Color::black()
                } else {
                    color
                };
            }
            canvas::OverlayText {
                config,
                font_family: font_family.to_string(),
            }
        })
        .collect()
}

/// The room the texts that `reserve` it take at the edges of a chart, which
/// is drawn in what they leave. A text placed from the top or the bottom
/// takes a band across there, as far in as it reaches; one placed from the
/// left or the right only, a band down that side. Turned, it reaches as far
/// as its turned box does. Two at an edge take the room of the one that
/// reaches further, and a text in the middle takes none.
pub(crate) fn reserved_margin(texts: &[TextConfig], font_family: &str) -> Box {
    let mut reserved = Box::default();
    for text in texts.iter().filter(|text| text.reserve) {
        let size = overlay_font_size(text);
        // Neither of these is written.
        if text.text.is_empty() || !size.is_finite() {
            continue;
        }
        let width = measure_text_width_family(font_family, size, &text.text)
            .map(|b| b.width())
            .unwrap_or_default();
        // The box of the text about the point it is placed by: as high as
        // its font size, and from that point, up to it or about it.
        let (start, end) = match (text.left, text.right) {
            (Some(_), _) => (0.0, width),
            (None, Some(_)) => (-width, 0.0),
            (None, None) => (-width / 2.0, width / 2.0),
        };
        let half = size / 2.0;
        let (sin, cos) = if text.rotate.is_finite() {
            text.rotate.to_radians().sin_cos()
        } else {
            (0.0, 1.0)
        };
        let corners = [(start, -half), (end, -half), (start, half), (end, half)];
        let xs = corners.map(|(x, y)| x * cos - y * sin);
        let ys = corners.map(|(x, y)| x * sin + y * cos);
        let least = |values: [f32; 4]| values.into_iter().fold(f32::MAX, f32::min);
        let most = |values: [f32; 4]| values.into_iter().fold(f32::MIN, f32::max);
        let (edge, room) = match (text.top, text.bottom, text.left, text.right) {
            (Some(top), ..) => (&mut reserved.top, top + half + most(ys)),
            (None, Some(bottom), ..) => (&mut reserved.bottom, bottom + half - least(ys)),
            (None, None, Some(left), _) => (&mut reserved.left, left + most(xs)),
            (None, None, None, Some(right)) => (&mut reserved.right, right - least(xs)),
            (None, None, None, None) => continue,
        };
        if room.is_finite() && room > *edge {
            *edge = room;
        }
    }
    reserved
}

impl ChartBase {
    /// The canvas a chart draws on: its size and position, with the
    /// output options (`compact`, `text_as_paths`, `sketch`, `retain_transparent`) applied.
    pub(crate) fn new_canvas(&self) -> Canvas {
        let mut c = Canvas::new_width_xy(self.width, self.height, self.x, self.y);
        c.compact = self.compact;
        c.text_as_paths = self.text_as_paths;
        c.sketch = self.sketch.clone();
        c.explicit_chrome = true;
        c.retain_transparent = self.frame.retain_transparent;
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

    /// Renders background for canvas.
    pub(crate) fn render_background(&self, c: Canvas) {
        let mut c1 = c;
        c1.background_rect(self.background_color, self.width, self.height);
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
}
