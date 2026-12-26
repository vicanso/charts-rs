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

use super::base::ChartBase;
use super::canvas;
use super::codec::{self, ChartId, DefaultMeta, EssentialMask, ObjectSpec, ValueShape, scalars};
use super::color::*;
use super::common::*;
use super::component::*;
use super::font::{text_ellipsis, text_wrap_fit};
use super::theme::{get_default_theme_name, get_theme};
use super::util::*;
use crate::charts::measure_text_width_family;

/// Vertical gap below the section band row.
const SECTION_GAP: f32 = 8.0;
/// Vertical gap above and below the horizontal axis line.
const AXIS_GAP: f32 = 14.0;
/// Horizontal padding inside an event card.
const EVENT_PADDING: f32 = 8.0;
/// Vertical padding inside an event card.
const EVENT_VPAD: f32 = 6.0;
/// Line height multiplier for wrapped event text.
const LINE_HEIGHT_RATIO: f32 = 1.4;

/// One time point on a [`TimelineChart`] with its milestone events.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct TimelinePeriod {
    /// Time point label shown in the period header box (e.g. `"2024 Q1"`).
    pub label: String,
    /// Event descriptions stacked top-to-bottom under this period.
    pub events: Vec<String>,
    /// Optional section name; consecutive periods with the same non-empty
    /// section share a band above their headers and a palette color.
    pub section: Option<String>,
    /// Color override for this period header, connector, and event cards.
    pub color: Option<Color>,
}

impl From<(&str, Vec<&str>)> for TimelinePeriod {
    fn from((label, events): (&str, Vec<&str>)) -> Self {
        TimelinePeriod {
            label: label.to_string(),
            events: events.into_iter().map(str::to_string).collect(),
            ..Default::default()
        }
    }
}

codec::define_object_spec! {
    static TIMELINE_PERIOD_SPEC: ObjectSpec<TimelinePeriod> {
        doc_section: "periods",
        fields: [
            "label" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Timeline)
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.label = s; } },
            "events" => ValueShape::StringArray, default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Timeline)
                => |t, v, _| { if let Some(es) = scalars::parse_string_slice(v) { t.events = es; } },
            "section" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Timeline)
                => |t, v, _| { t.section = scalars::parse_string(v); },
            "color" => ValueShape::Color, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { t.color = scalars::parse_color(v); },
        ]
    }
}

codec::define_object_spec! {
    pub(crate) static SPEC: ObjectSpec<TimelineChart> {
        doc_section: "",
        finish: |t, obj, _| {
            if obj.get("height").and_then(scalars::parse_f32).is_none() {
                t.height = t.natural_height();
            }
        },
        fields: [
            "periods" => ValueShape::ArrayOf(&TIMELINE_PERIOD_SPEC.meta), default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Timeline)
                => |t, v, ctx| {
                    if let Some(periods) = codec::evaluate_array_of(&TIMELINE_PERIOD_SPEC, TimelinePeriod::default, v, ctx) {
                        t.periods = periods;
                    }
                },
            "period_gap" => ValueShape::Number, default = DefaultMeta::Int(12), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.period_gap = n; } },
            "event_gap" => ValueShape::Number, default = DefaultMeta::Int(8), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.event_gap = n; } },
            "period_height" => ValueShape::Number, default = DefaultMeta::Int(36), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.period_height = n; } },
            "period_font_size" => ValueShape::Number, default = DefaultMeta::Int(14), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.period_font_size = n; } },
            "event_font_size" => ValueShape::Number, default = DefaultMeta::Int(12), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.event_font_size = n; } },
            "event_max_lines" => ValueShape::Count, default = DefaultMeta::Int(3), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_usize(v) { t.event_max_lines = n; } },
            "line_color" => ValueShape::Color, default = DefaultMeta::Theme, essential = EssentialMask::NONE
                => |t, v, _| { t.line_color = scalars::parse_color(v); },
        ]
    }
}

impl codec::CoreChartCodec for TimelineChart {
    const SPEC: &'static ObjectSpec<Self> = &SPEC;
    fn base_and_y_axis_mut(&mut self) -> (&mut ChartBase, &mut Vec<YAxisConfig>) {
        (&mut self.base, &mut self.y_axis_configs)
    }
    fn on_theme_init(&mut self, base: &codec::BaseDecodeTarget) {
        self.default_border_color = base
            .theme_arc
            .as_ref()
            .map(|t| t.table_border_color)
            .unwrap_or_default();
    }
}

impl super::adaptive::CoreChartHost for TimelineChart {
    fn render_canvas(&self) -> canvas::Result<canvas::Canvas> {
        self.canvas()
    }
    fn extra_data_points(&self, _cap: usize) -> usize {
        self.periods.iter().fold(0usize, |acc, p| {
            acc.saturating_add(1).saturating_add(p.events.len())
        })
    }
    fn apply_extra_dark_delta(
        &mut self,
        light: &super::theme::Theme,
        dark: &std::sync::Arc<super::theme::Theme>,
    ) {
        if self.default_border_color == light.table_border_color
            || self.default_border_color.is_zero()
        {
            self.default_border_color = dark.table_border_color;
        }
    }
}

pub(crate) fn wrap_text(
    font_family: &str,
    font_size: f32,
    text: &str,
    max_width: f32,
    max_lines: usize,
) -> Vec<String> {
    let max_lines = max_lines.max(1);
    let max_width = max_width.max(1.0);
    let mut lines: Vec<String> = Vec::new();

    for segment in text.split('\n') {
        let words: Vec<&str> = segment.split_whitespace().collect();
        if words.is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut current = String::new();
        for word in words {
            let candidate = if current.is_empty() {
                word.to_string()
            } else {
                format!("{current} {word}")
            };
            let fits = measure_text_width_family(font_family, font_size, &candidate)
                .map(|b| b.width() <= max_width)
                .unwrap_or(true);
            if fits {
                current = candidate;
            } else {
                if !current.is_empty() {
                    lines.push(std::mem::take(&mut current));
                }
                let word_fits = measure_text_width_family(font_family, font_size, word)
                    .map(|b| b.width() <= max_width)
                    .unwrap_or(true);
                if word_fits {
                    current = word.to_string();
                } else {
                    let mut pieces = text_wrap_fit(font_family, font_size, word, max_width)
                        .unwrap_or_else(|_| vec![word.to_string()]);
                    if pieces.is_empty() {
                        pieces.push(word.to_string());
                    }
                    let tail = pieces.pop().unwrap_or_default();
                    lines.extend(pieces);
                    current = tail;
                }
            }
        }
        lines.push(current);
    }

    if lines.is_empty() {
        return vec![String::new()];
    }

    if lines.len() > max_lines {
        let next = lines[max_lines].clone();
        lines.truncate(max_lines);
        if let Some(last) = lines.last_mut() {
            let combined = if last.is_empty() {
                next
            } else if next.is_empty() {
                last.clone()
            } else {
                format!("{last} {next}")
            };
            let ellipsized = text_ellipsis(font_family, font_size, &combined, max_width);
            *last = if ellipsized.ends_with('…') {
                ellipsized
            } else {
                text_ellipsis(font_family, font_size, &format!("{last}…"), max_width)
            };
        }
    }

    lines
}

struct PeriodGroup<'a> {
    section: Option<&'a str>,
    start: usize,
    end: usize,
    color: Color,
}

/// A horizontal milestone / roadmap timeline chart with optional section bands
/// and vertically stacked event cards under each time period.
///
/// When `height` is omitted in JSON, `from_json` sets it to
/// [`TimelineChart::natural_height`]. If `periods` or layout options are modified
/// after construction, update `chart.height = chart.natural_height()` to resize
/// the canvas accordingly.
#[derive(Clone, Debug, PartialEq)]
pub struct TimelineChart {
    /// The shared chart options (size, title, margin, background); exposed
    /// directly on the chart through `Deref`, e.g. `chart.title.text`.
    pub base: ChartBase,
    /// Time periods laid out left-to-right.
    pub periods: Vec<TimelinePeriod>,
    /// Horizontal gap between adjacent period columns in pixels (default: `12.0`).
    pub period_gap: f32,
    /// Vertical gap between stacked event cards in pixels (default: `8.0`).
    pub event_gap: f32,
    /// Height of each period header box in pixels (default: `36.0`).
    pub period_height: f32,
    /// Font size of period and section labels in pixels (default: `14.0`).
    pub period_font_size: f32,
    /// Font size of event card text in pixels (default: `12.0`).
    pub event_font_size: f32,
    /// Maximum wrapped lines per event card before ellipsizing (default: `3`).
    pub event_max_lines: usize,
    /// Horizontal axis line color; defaults to `x_axis.stroke_color`.
    pub line_color: Option<Color>,
    y_axis_configs: Vec<YAxisConfig>,
    default_border_color: Color,
}

impl Default for TimelineChart {
    fn default() -> Self {
        TimelineChart {
            base: ChartBase::default(),
            periods: vec![],
            period_gap: 12.0,
            event_gap: 8.0,
            period_height: 36.0,
            period_font_size: 14.0,
            event_font_size: 12.0,
            event_max_lines: 3,
            line_color: None,
            y_axis_configs: vec![],
            default_border_color: Color::default(),
        }
    }
}

impl std::ops::Deref for TimelineChart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}

impl std::ops::DerefMut for TimelineChart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

impl TimelineChart {
    fn period_groups(&self) -> Vec<PeriodGroup<'_>> {
        let mut raw: Vec<(&str, usize, usize, bool)> = Vec::new();
        for (idx, period) in self.periods.iter().enumerate() {
            let sec = period
                .section
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            match (sec, raw.last_mut()) {
                (Some(name), Some((prev, _, end, true))) if *prev == name => {
                    *end = idx;
                }
                (Some(name), _) => raw.push((name, idx, idx, true)),
                (None, _) => raw.push(("", idx, idx, false)),
            }
        }
        raw.into_iter()
            .enumerate()
            .map(|(gi, (name, start, end, has_sec))| PeriodGroup {
                section: has_sec.then_some(name),
                start,
                end,
                color: get_color(&self.series.colors, gi),
            })
            .collect()
    }

    fn content_width(&self) -> f32 {
        (self.width - self.margin.left - self.margin.right).max(1.0)
    }

    fn column_width(&self, content_w: f32) -> f32 {
        let n = self.periods.len().max(1);
        ((content_w - self.period_gap * (n - 1) as f32) / n as f32).max(1.0)
    }

    fn column_x(&self, col_w: f32, idx: usize) -> f32 {
        idx as f32 * (col_w + self.period_gap)
    }

    fn wrap_event(&self, text: &str, col_w: f32) -> Vec<String> {
        wrap_text(
            &self.font_family,
            self.event_font_size,
            text,
            col_w - 2.0 * EVENT_PADDING,
            self.event_max_lines,
        )
    }

    fn event_card_height(&self, line_count: usize) -> f32 {
        line_count as f32 * self.event_font_size * LINE_HEIGHT_RATIO + 2.0 * EVENT_VPAD
    }

    /// Computes the natural total chart height for the current `periods`,
    /// `period_height`, event text wrapping, gaps, margins, and titles.
    pub fn natural_height(&self) -> f32 {
        let title_height = self.base.header_title_height();

        let groups = self.period_groups();
        let has_sections = groups.iter().any(|g| g.section.is_some());
        let section_h = self.period_font_size + 14.0;
        let sections_height = if has_sections {
            section_h + SECTION_GAP
        } else {
            0.0
        };

        let col_w = self.column_width(self.content_width());
        let max_col_h = self
            .periods
            .iter()
            .map(|p| {
                if p.events.is_empty() {
                    return 0.0;
                }
                let sum: f32 = p
                    .events
                    .iter()
                    .map(|e| self.event_card_height(self.wrap_event(e, col_w).len()))
                    .sum();
                sum + self.event_gap * p.events.len().saturating_sub(1) as f32
            })
            .fold(0.0_f32, f32::max);

        let vertical_margin = if title_height > 0.0 {
            (self.margin.top + self.margin.bottom).max(self.margin.top * 2.0)
        } else {
            self.margin.top + self.margin.bottom
        };

        vertical_margin
            + title_height
            + sections_height
            + self.period_height
            + 2.0 * AXIS_GAP
            + max_col_h
    }

    /// Creates a timeline chart with the default theme.
    pub fn new(periods: Vec<TimelinePeriod>) -> TimelineChart {
        TimelineChart::new_with_theme(periods, &get_default_theme_name())
    }

    #[cfg_attr(not(feature = "mermaid"), allow(dead_code))]
    pub(crate) fn new_with_resolved_theme(
        periods: Vec<TimelinePeriod>,
        theme: std::sync::Arc<super::theme::Theme>,
    ) -> TimelineChart {
        let mut c = TimelineChart {
            periods,
            ..Default::default()
        };
        c.default_border_color = theme.table_border_color;
        c.base.fill_theme(theme, &mut c.y_axis_configs);
        c.height = c.natural_height();
        c
    }

    /// Creates a timeline chart with a custom theme.
    pub fn new_with_theme(periods: Vec<TimelinePeriod>, theme: &str) -> TimelineChart {
        Self::new_with_resolved_theme(periods, get_theme(theme))
    }

    /// Creates a timeline chart from JSON.
    pub fn from_json(data: &str) -> canvas::Result<TimelineChart> {
        let value: serde_json::Value = serde_json::from_str(data)?;
        Self::from_value_checked(&value, false)
    }
    #[allow(dead_code)]
    pub(crate) fn from_value(value: &serde_json::Value) -> canvas::Result<TimelineChart> {
        Self::from_value_checked(value, false)
    }
    pub(crate) fn from_value_checked(
        data: &serde_json::Value,
        _prevalidated: bool,
    ) -> canvas::Result<TimelineChart> {
        codec::decode_core(data, &[&codec::shared::ENVELOPE_META])
    }

    /// Renders the chart to an SVG string.
    pub fn svg(&self) -> canvas::Result<String> {
        super::adaptive::render_adaptive_svg(self)
    }
    /// Lays the chart out on a canvas, whose components [`svg`](Self::svg)
    /// serialises: a renderer other than SVG draws them from here.
    pub fn canvas(&self) -> canvas::Result<canvas::Canvas> {
        let mut c = self.new_canvas();
        let axis_top = self.render_header(&mut c);
        let mut content = c.child(Box {
            top: axis_top,
            ..Default::default()
        });
        if self.periods.is_empty() {
            self.render_empty_text(content);
            return Ok(c);
        }

        let content_w = content.width();
        if content_w <= 0.0 || content.height() <= 0.0 {
            return Ok(c);
        }

        let groups = self.period_groups();
        let has_sections = groups.iter().any(|g| g.section.is_some());
        let col_w = self.column_width(content_w);
        let ink_color = if self.title.font.color.a > 0 {
            self.title.font.color
        } else {
            let is_light_bg = if self.background_color.is_transparent() {
                self.is_light
            } else {
                self.background_color.is_light()
            };
            if is_light_bg {
                Color::from((30, 41, 59))
            } else {
                Color::from((238, 238, 238))
            }
        };

        let mut period_colors = vec![get_color(&self.series.colors, 0); self.periods.len()];
        for g in &groups {
            for i in g.start..=g.end {
                period_colors[i] = self.periods[i].color.unwrap_or(g.color);
            }
        }

        let anim_class = self.animation.as_ref().map(|_| "tl-anim".to_string());
        let rich_tooltip = self.tooltip.show && !self.tooltip.title_only;
        let mut y = 0.0;
        let section_h = self.period_font_size + 14.0;
        if has_sections {
            for g in &groups {
                let Some(sec_name) = g.section else {
                    continue;
                };
                let left = self.column_x(col_w, g.start);
                let right = self.column_x(col_w, g.end) + col_w;
                let band_w = (right - left).max(1.0);
                let sec_style = self.animation.as_ref().map(|a| a.delay_style(g.start));
                content.rect(Rect {
                    fill: Some(g.color.with_alpha(46).into()),
                    left,
                    top: y,
                    width: band_w,
                    height: section_h,
                    rx: Some(4.0),
                    ry: Some(4.0),
                    class: anim_class.clone(),
                    style: sec_style.clone(),
                    ..Default::default()
                });
                let clipped = text_ellipsis(
                    &self.font_family,
                    self.period_font_size,
                    sec_name,
                    (band_w - 8.0).max(0.0),
                );
                content.text(Text {
                    text: clipped,
                    font_family: Some(self.font_family.clone()),
                    font_size: Some(self.period_font_size),
                    font_color: Some(ink_color),
                    font_weight: Some("bold".to_string()),
                    x: Some(left + band_w / 2.0),
                    y: Some(y + section_h / 2.0),
                    text_anchor: Some("middle".to_string()),
                    dominant_baseline: Some("central".to_string()),
                    class: anim_class.clone(),
                    style: sec_style,
                    ..Default::default()
                });
            }
            y += section_h + SECTION_GAP;
        }

        for (i, period) in self.periods.iter().enumerate() {
            let left = self.column_x(col_w, i);
            let p_color = period_colors[i];
            let p_style = self.animation.as_ref().map(|a| a.delay_style(i));
            content.rect(Rect {
                fill: Some(p_color.into()),
                left,
                top: y,
                width: col_w,
                height: self.period_height,
                rx: Some(4.0),
                ry: Some(4.0),
                class: anim_class.clone(),
                style: p_style.clone(),
                ..Default::default()
            });
            let text_color = if p_color.is_light() {
                Color::from((30, 41, 59))
            } else {
                Color::white()
            };
            let clipped = text_ellipsis(
                &self.font_family,
                self.period_font_size,
                &period.label,
                (col_w - 8.0).max(0.0),
            );
            content.text(Text {
                text: clipped,
                font_family: Some(self.font_family.clone()),
                font_size: Some(self.period_font_size),
                font_color: Some(text_color),
                font_weight: Some("bold".to_string()),
                x: Some(left + col_w / 2.0),
                y: Some(y + self.period_height / 2.0),
                text_anchor: Some("middle".to_string()),
                dominant_baseline: Some("central".to_string()),
                class: anim_class.clone(),
                style: p_style,
                ..Default::default()
            });
        }

        let axis_y = y + self.period_height + AXIS_GAP;
        let axis_color = self.line_color.unwrap_or(self.x_axis.stroke_color);
        content.line(Line {
            color: Some(axis_color),
            stroke_width: 2.0,
            left: 0.0,
            top: axis_y,
            right: content_w,
            bottom: axis_y,
            ..Default::default()
        });

        let line_h = self.event_font_size * LINE_HEIGHT_RATIO;
        for (i, period) in self.periods.iter().enumerate() {
            let left = self.column_x(col_w, i);
            let cx = left + col_w / 2.0;
            let p_color = period_colors[i];
            let col_style = self.animation.as_ref().map(|a| a.delay_style(i));

            content.line(Line {
                color: Some(p_color),
                stroke_width: 2.0,
                left: cx,
                top: y + self.period_height,
                right: cx,
                bottom: axis_y,
                class: anim_class.clone(),
                style: col_style.clone(),
                ..Default::default()
            });
            content.circle(Circle {
                fill: Some(p_color),
                stroke_color: Some(self.background_color),
                stroke_width: 2.0,
                cx,
                cy: axis_y,
                r: 5.0,
                class: anim_class.clone(),
                style: col_style.clone(),
                ..Default::default()
            });

            let mut ey = axis_y + AXIS_GAP;
            for event in &period.events {
                let wrapped = self.wrap_event(event, col_w);
                let card_h = self.event_card_height(wrapped.len());
                let tooltip_text = self
                    .tooltip
                    .show
                    .then(|| format!("{}: {}", period.label, event));
                let card_class = match (self.animation.is_some(), rich_tooltip) {
                    (true, true) => Some("tl-anim ct-trigger".to_string()),
                    (true, false) => Some("tl-anim".to_string()),
                    (false, true) => Some("ct-trigger".to_string()),
                    (false, false) => None,
                };
                content.rect(Rect {
                    fill: Some(p_color.with_alpha(28).into()),
                    color: Some(p_color),
                    stroke_width: Some(1.0),
                    left,
                    top: ey,
                    width: col_w,
                    height: card_h,
                    rx: Some(4.0),
                    ry: Some(4.0),
                    title: tooltip_text.clone(),
                    class: card_class,
                    style: col_style.clone(),
                    ..Default::default()
                });
                if rich_tooltip && let Some(tip) = tooltip_text {
                    content.text_unmeasured(Text {
                        text: tip,
                        class: Some("ct-tip".to_string()),
                        font_weight: self.tooltip.font.weight.clone(),
                        font_family: Some(self.font_family.clone()),
                        font_color: Some(self.tooltip_font_color(ink_color)),
                        font_size: Some(self.tooltip_font_size(self.event_font_size)),
                        x: Some(left + col_w / 2.0),
                        y: Some(ey),
                        dy: Some(-4.0),
                        text_anchor: Some("middle".to_string()),
                        ..Default::default()
                    });
                }
                for (k, line_text) in wrapped.iter().enumerate() {
                    if line_text.is_empty() {
                        continue;
                    }
                    content.text(Text {
                        text: line_text.clone(),
                        font_family: Some(self.font_family.clone()),
                        font_size: Some(self.event_font_size),
                        font_color: Some(ink_color),
                        x: Some(left + EVENT_PADDING),
                        y: Some(ey + EVENT_VPAD + (k as f32 + 0.5) * line_h),
                        dominant_baseline: Some("central".to_string()),
                        class: anim_class.clone(),
                        style: col_style.clone(),
                        ..Default::default()
                    });
                }
                ey += card_h + self.event_gap;
            }
        }

        let mut css = String::new();
        if let Some(ref anim) = self.animation {
            css.push_str(&format!(
                "@keyframes tl-in{{from{{opacity:0}}to{{opacity:1}}}} \
                 .tl-anim{{animation:tl-in {}ms {} both}} {REDUCED_MOTION_STYLE}",
                anim.duration,
                anim.safe_easing(),
            ));
        }
        if rich_tooltip {
            if !css.is_empty() {
                css.push(' ');
            }
            css.push_str(TOOLTIP_STYLE);
        }
        if css.is_empty() {
            Ok(c)
        } else {
            Ok(c.with_style(&css))
        }
    }
}
