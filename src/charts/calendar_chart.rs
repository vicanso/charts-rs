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

use super::base::{ChartBase, reserved_margin};
use super::canvas;
use super::codec::{self, ChartId, DefaultMeta, EssentialMask, ObjectSpec, ValueShape, scalars};
use super::color::*;
use super::common::*;
use super::component::*;
use super::theme::{get_default_theme_name, get_theme};
use super::util::*;

// ── Simple date helpers (no external crate) ──────────────────────────────────

fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Returns day-of-week: 0 = Sunday, 1 = Monday, …, 6 = Saturday.
/// Uses Tomohiko Sakamoto's algorithm.
fn day_of_week(year: i32, month: u32, day: u32) -> u32 {
    let t: [i64; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = i64::from(year) - i64::from(month < 3);
    ((y + y / 4 - y / 100 + y / 400 + t[(month - 1) as usize] + i64::from(day)).rem_euclid(7))
        as u32
}

/// Parses "YYYY-MM-DD" → (year, month, day).  Returns None on malformed input.
fn parse_date(s: &str) -> Option<(i32, u32, u32)> {
    let mut parts = s.splitn(3, '-');
    let year: i32 = parts.next()?.parse().ok()?;
    let month: u32 = parts.next()?.parse().ok()?;
    let day: u32 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&month) || day < 1 || day > days_in_month(year, month) {
        return None;
    }
    Some((year, month, day))
}

/// Julian Day Number – used only to compute day differences.
fn jdn(year: i32, month: u32, day: u32) -> i64 {
    let a = (14_i64 - month as i64) / 12;
    let y = year as i64 + 4800 - a;
    let m = month as i64 + 12 * a - 3;
    day as i64 + (153 * m + 2) / 5 + 365 * y + y / 4 - y / 100 + y / 400 - 32045
}

/// Number of days from `(y1,m1,d1)` to `(y2,m2,d2)` (negative if before).
fn days_diff(y1: i32, m1: u32, d1: u32, y2: i32, m2: u32, d2: u32) -> i64 {
    jdn(y2, m2, d2) - jdn(y1, m1, d1)
}

/// Advance a date by `n` days (n ≥ 0).
fn add_days(mut year: i32, mut month: u32, mut day: u32, mut n: u32) -> (i32, u32, u32) {
    while n > 0 {
        let dim = days_in_month(year, month);
        let remaining = dim - day;
        if n <= remaining {
            day += n;
            n = 0;
        } else {
            n -= remaining + 1;
            day = 1;
            month += 1;
            if month > 12 {
                month = 1;
                year += 1;
            }
        }
    }
    (year, month, day)
}

fn current_year() -> i32 {
    // std::time gives seconds since Unix epoch; derive the year without external crates.
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // Rough: 400-year Gregorian cycle = 146_097 days = 12_622_780_800 s
    let days = (secs / 86_400) as i64;
    // Shift to 1970-01-01; use the same JDN approach as jdn()
    let jdn = days + 2_440_588; // JDN of 1970-01-01
    let a = jdn + 32_044;
    let b = (4 * a + 3) / 146_097;
    let c = a - (146_097 * b) / 4;
    let d = (4 * c + 3) / 1_461;
    let e = c - (1_461 * d) / 4;
    let m = (5 * e + 2) / 153;
    let year = 100 * b + d - 4_800 + m / 10;
    year as i32
}

static MONTH_ABBR: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
static DOW_ABBR: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

// ── CalendarChart ─────────────────────────────────────────────────────────────

/// A calendar heatmap of daily values.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CalendarChart {
    /// The shared chart options (size, series, title/legend, axes); exposed
    /// directly on the chart through `Deref`, e.g. `chart.title.text`.
    pub base: ChartBase,

    // title

    // sub title
    y_axis_configs: Vec<YAxisConfig>,

    // ── Calendar-specific fields ──────────────────────────────────────────────
    /// Data points: each entry is `("YYYY-MM-DD", value)`.
    pub data: Vec<(String, f32)>,

    /// First day shown, inclusive.  Format: `"YYYY-MM-DD"`.
    pub start_date: String,

    /// Last day shown, inclusive.  Format: `"YYYY-MM-DD"`.
    pub end_date: String,

    /// Value that maps to `min_color`.  Auto-computed from data when 0.
    pub min: f32,

    /// Value that maps to `max_color`.  Auto-computed from data when 0.
    pub max: f32,

    /// Color for cells with the minimum value (default: light gray).
    pub min_color: Color,

    /// Color for cells with the maximum value (default: green).
    pub max_color: Color,

    /// The colors of the scale, from the smallest value to the largest.
    /// Two or more take the place of `min_color` and `max_color`: the scale
    /// goes through all of them.
    pub colors: Vec<Color>,

    /// Number of classes of the same width the values are sorted into, each
    /// in one color, instead of a continuous scale. 0 (the default) and 1
    /// keep it continuous.
    pub steps: usize,

    /// The values where one class ends and the next begins; takes the place
    /// of `steps`. A value below the first one is in the first class.
    pub thresholds: Vec<f32>,

    /// Color for cells that have no data entry.
    pub empty_color: Color,

    /// Side length of each day square in pixels (default: 13).
    pub cell_size: f32,

    /// Gap between adjacent squares in pixels (default: 3).
    pub cell_gap: f32,

    /// Height of the month-label row at the top of the grid (default: 20).
    pub month_label_height: f32,

    /// Width of the day-of-week label column at the left of the grid (default: 30).
    pub week_label_width: f32,

    /// Rows of the day-of-week labels to display.
    /// Each entry is a day-of-week index (0 = Sun … 6 = Sat).
    /// Defaults to `[1, 3, 5]` (Mon, Wed, Fri), matching the GitHub style.
    pub show_dow_labels: Vec<usize>,
}

impl std::ops::Deref for CalendarChart {
    type Target = ChartBase;
    fn deref(&self) -> &ChartBase {
        &self.base
    }
}
impl std::ops::DerefMut for CalendarChart {
    fn deref_mut(&mut self) -> &mut ChartBase {
        &mut self.base
    }
}

const DOW_LABEL_SHAPE: ValueShape = ValueShape::IntRange(0, 6);
const CALENDAR_DATUM_TUPLE: &[ValueShape] = &[ValueShape::Date, ValueShape::Number];
const CALENDAR_DATUM_SHAPE: ValueShape = ValueShape::Tuple(CALENDAR_DATUM_TUPLE);

codec::define_object_spec! {
    pub(crate) static SPEC: ObjectSpec<CalendarChart> {
        doc_section: "",
        finish: |t, _, _| {
            t.fill_default();
            t.width = t.auto_width();
            t.height = t.auto_height();
        },
        fields: [
            "start_date" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Calendar)
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.start_date = s; } },
            "end_date" => ValueShape::String, default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Calendar)
                => |t, v, _| { if let Some(s) = scalars::parse_string(v) { t.end_date = s; } },
            "min" => ValueShape::Number, default = DefaultMeta::Int(0), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.min = n; } },
            "max" => ValueShape::Number, default = DefaultMeta::Int(0), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.max = n; } },
            "min_color" => ValueShape::Color, default = DefaultMeta::Str("#EBEDF0"), essential = EssentialMask::bit(ChartId::Calendar)
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.min_color = c; } },
            "max_color" => ValueShape::Color, default = DefaultMeta::Str("#216E39"), essential = EssentialMask::bit(ChartId::Calendar)
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.max_color = c; } },
            "colors" => ValueShape::ColorArray, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(cs) = scalars::parse_color_slice(v) { t.colors = cs; } },
            "steps" => ValueShape::Count, default = DefaultMeta::Int(0), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_usize(v) { t.steps = n; } },
            "thresholds" => ValueShape::NumberArray, default = DefaultMeta::None, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(ts) = scalars::parse_f32_slice(v) { t.thresholds = ts; } },
            "empty_color" => ValueShape::Color, default = DefaultMeta::Theme, essential = EssentialMask::NONE
                => |t, v, _| { if let Some(c) = scalars::parse_color(v) { t.empty_color = c; } },
            "cell_size" => ValueShape::Number, default = DefaultMeta::Int(13), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.cell_size = n; } },
            "cell_gap" => ValueShape::Number, default = DefaultMeta::Int(3), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.cell_gap = n; } },
            "month_label_height" => ValueShape::Number, default = DefaultMeta::Int(20), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.month_label_height = n; } },
            "week_label_width" => ValueShape::Number, default = DefaultMeta::Int(30), essential = EssentialMask::NONE
                => |t, v, _| { if let Some(n) = scalars::parse_f32(v) { t.week_label_width = n; } },
            "show_dow_labels" => ValueShape::Items(&DOW_LABEL_SHAPE), default = DefaultMeta::Json("[1, 3, 5]"), essential = EssentialMask::NONE
                => |t, v, _| {
                    if let Some(arr) = v.as_array() {
                        t.show_dow_labels = arr
                            .iter()
                            .filter_map(|x| x.as_u64().map(|n| n as usize))
                            .collect();
                    }
                },
            "data" => ValueShape::Items(&CALENDAR_DATUM_SHAPE), default = DefaultMeta::None, essential = EssentialMask::bit(ChartId::Calendar)
                => |t, v, _| {
                    if let Some(arr) = v.as_array() {
                        let mut items = Vec::with_capacity(arr.len());
                        for item in arr {
                            if let Some(pair) = item.as_array()
                                && pair.len() == 2
                                && let (Some(date), Some(val)) = (pair[0].as_str(), pair[1].as_f64())
                            {
                                items.push((date.to_string(), val as f32));
                            }
                        }
                        t.data = items;
                    }
                },
        ]
    }
}

impl codec::CoreChartCodec for CalendarChart {
    const SPEC: &'static ObjectSpec<Self> = &SPEC;
    fn base_and_y_axis_mut(&mut self) -> (&mut ChartBase, &mut Vec<YAxisConfig>) {
        (&mut self.base, &mut self.y_axis_configs)
    }
}

impl super::adaptive::CoreChartHost for CalendarChart {
    fn render_canvas(&self) -> canvas::Result<canvas::Canvas> {
        self.canvas()
    }
    fn extra_data_points(&self, _cap: usize) -> usize {
        self.data
            .len()
            .saturating_add(self.thresholds.len())
            .saturating_add(self.colors.len())
            .saturating_add(self.show_dow_labels.len())
    }
    fn apply_extra_dark_delta(
        &mut self,
        light: &super::theme::Theme,
        dark: &std::sync::Arc<super::theme::Theme>,
    ) {
        let light_empty = if light.is_light {
            Color::from((235, 237, 240))
        } else {
            Color::from((40, 40, 45))
        }
        .with_alpha(180);
        let dark_empty = if dark.is_light {
            Color::from((235, 237, 240))
        } else {
            Color::from((40, 40, 45))
        }
        .with_alpha(180);
        if self.empty_color == light_empty {
            self.empty_color = dark_empty;
        }
    }
}

impl CalendarChart {
    fn fill_default(&mut self) {
        if !self.cell_size.is_finite() || self.cell_size <= 0.0 {
            self.cell_size = 13.0;
        }
        if !self.cell_gap.is_finite() || self.cell_gap <= 0.0 {
            self.cell_gap = 3.0;
        }
        if !self.month_label_height.is_finite() || self.month_label_height <= 0.0 {
            self.month_label_height = 20.0;
        }
        if !self.week_label_width.is_finite() || self.week_label_width <= 0.0 {
            self.week_label_width = 30.0;
        }
        if self.show_dow_labels.is_empty() {
            self.show_dow_labels = vec![1, 3, 5]; // Mon, Wed, Fri
        }
        // default colors – GitHub contribution-graph palette
        if self.min_color.is_zero() {
            self.min_color = (235, 237, 240).into();
        }
        if self.max_color.is_zero() {
            self.max_color = (33, 110, 57).into();
        }
        if self.empty_color.is_zero() {
            let mut c: Color = if self.is_light {
                (235, 237, 240).into()
            } else {
                (40, 40, 45).into()
            };
            c = c.with_alpha(180);
            self.empty_color = c;
        }
        // auto min / max from data when not explicitly set
        if !self.min.is_finite() {
            self.min = 0.0;
        }
        if !self.max.is_finite() {
            self.max = 0.0;
        }
        if self.min == 0.0 && self.max == 0.0 && !self.data.is_empty() {
            let mut lo = f32::MAX;
            let mut hi = f32::MIN;
            for (_, v) in &self.data {
                if !v.is_finite() || *v == NIL_VALUE {
                    continue;
                }
                if *v < lo {
                    lo = *v;
                }
                if *v > hi {
                    hi = *v;
                }
            }
            if lo <= hi {
                self.min = lo.min(0.0);
                self.max = hi.max(0.0);
            }
        }
        // default date range: current year
        let current_year = current_year();
        if self.start_date.is_empty() {
            self.start_date = format!("{current_year}-01-01");
        }
        if self.end_date.is_empty() {
            self.end_date = format!("{current_year}-12-31");
        }
    }

    /// Interpolate between min_color and max_color.
    fn cell_color(&self, value: f32) -> Color {
        if !value.is_finite() || value == NIL_VALUE {
            return self.empty_color;
        }
        // A scale of several colors, or of classes.
        if self.colors.len() >= 2 || self.steps >= 2 || !self.thresholds.is_empty() {
            let position =
                scale_position(value, (self.min, self.max), self.steps, &self.thresholds);
            return if self.colors.len() >= 2 {
                gradient_color(&self.colors, position)
            } else {
                gradient_color(&[self.min_color, self.max_color], position)
            };
        }
        let value = value.clamp(self.min, self.max);
        let range = f64::from(self.max) - f64::from(self.min);
        if !range.is_finite() || range <= 0.0 {
            return self.max_color;
        }
        let t = ((f64::from(value) - f64::from(self.min)) / range).clamp(0.0, 1.0) as f32;
        let lerp = |a: u8, b: u8| -> u8 {
            let diff = (b as f32 - a as f32) * t;
            (a as f32 + diff).round() as u8
        };
        Color {
            r: lerp(self.min_color.r, self.max_color.r),
            g: lerp(self.min_color.g, self.max_color.g),
            b: lerp(self.min_color.b, self.max_color.b),
            a: lerp(self.min_color.a, self.max_color.a),
        }
    }

    /// Accounts calendar-day node budget (`max_nodes`) and canvas bounds
    /// (`max_canvas_side`) before allocating per-day components.
    pub(crate) fn account_limits(
        &self,
        acc: &mut super::limits::LimitAccountant<'_>,
    ) -> super::diag::DiagResult<()> {
        if let (Some((sy, sm, sd)), Some((ey, em, ed))) =
            (parse_date(&self.start_date), parse_date(&self.end_date))
        {
            let total_days = days_diff(sy, sm, sd, ey, em, ed) + 1;
            let days = usize::try_from(total_days.max(0)).unwrap_or(usize::MAX);
            acc.charge_nodes("end_date", days)?;
        }
        acc.check_canvas_sides(self.width, self.height)?;
        Ok(())
    }

    /// Creates a calendar chart for `year` (Jan 1 – Dec 31) with default theme.
    pub fn new(data: Vec<(String, f32)>, year: i32) -> CalendarChart {
        CalendarChart::new_with_theme(data, year, &get_default_theme_name())
    }

    /// Creates a calendar chart for `year` with a custom theme.
    pub fn new_with_theme(data: Vec<(String, f32)>, year: i32, theme: &str) -> CalendarChart {
        let mut c = CalendarChart {
            data,
            start_date: format!("{year:04}-01-01"),
            end_date: format!("{year:04}-12-31"),
            ..Default::default()
        };
        let t = get_theme(theme);
        c.base.fill_theme(t, &mut c.y_axis_configs);
        c.fill_default();
        // Auto-size to fit the calendar
        c.width = c.auto_width();
        c.height = c.auto_height();
        c
    }

    /// Creates a calendar chart from a JSON string.
    pub fn from_json(json: &str) -> canvas::Result<CalendarChart> {
        let value: serde_json::Value = serde_json::from_str(json)?;
        Self::from_value_checked(&value, false)
    }
    #[allow(dead_code)]
    pub(crate) fn from_value(value: &serde_json::Value) -> canvas::Result<CalendarChart> {
        Self::from_value_checked(value, false)
    }
    pub(crate) fn from_value_checked(
        value: &serde_json::Value,
        _prevalidated: bool,
    ) -> canvas::Result<CalendarChart> {
        codec::decode_core(value, &[&codec::shared::ENVELOPE_META])
    }

    /// Computes the number of week-columns needed for the current date range.
    fn num_weeks(&self) -> usize {
        let (sy, sm, sd) = match parse_date(&self.start_date) {
            Some(d) => d,
            None => return 53,
        };
        let (ey, em, ed) = match parse_date(&self.end_date) {
            Some(d) => d,
            None => return 53,
        };
        let total_days = days_diff(sy, sm, sd, ey, em, ed) + 1;
        if total_days <= 0 {
            return 1;
        }
        let start_dow = day_of_week(sy, sm, sd) as i64; // 0=Sun
        ((start_dow + total_days + 6) / 7) as usize
    }

    fn auto_width(&self) -> f32 {
        let step = self.cell_size + self.cell_gap;
        let reserved = reserved_margin(&self.texts, &self.font_family);
        self.margin.left
            + self.margin.right
            + reserved.left
            + reserved.right
            + self.week_label_width
            + self.num_weeks() as f32 * step
    }

    fn auto_height(&self) -> f32 {
        let step = self.cell_size + self.cell_gap;
        let title_h = if !self.title.text.is_empty() {
            self.title.height
                + if !self.sub_title.text.is_empty() {
                    self.sub_title.height
                } else {
                    0.0
                }
        } else {
            0.0
        };
        let reserved = reserved_margin(&self.texts, &self.font_family);
        self.margin.top
            + self.margin.bottom
            + reserved.top
            + reserved.bottom
            + title_h
            + self.month_label_height
            + 7.0 * step
    }

    /// Renders the chart to an SVG string.
    pub fn svg(&self) -> canvas::Result<String> {
        super::adaptive::render_adaptive_svg(self)
    }
    /// Lays the chart out on a canvas, whose components [`svg`](Self::svg)
    /// serialises: a renderer other than SVG draws them from here.
    pub fn canvas(&self) -> canvas::Result<canvas::Canvas> {
        let (sy, sm, sd) = parse_date(&self.start_date).ok_or_else(|| canvas::Error::Params {
            message: format!("invalid start_date: {}", self.start_date),
        })?;
        let (ey, em, ed) = parse_date(&self.end_date).ok_or_else(|| canvas::Error::Params {
            message: format!("invalid end_date: {}", self.end_date),
        })?;

        let total_days = days_diff(sy, sm, sd, ey, em, ed) + 1;
        if total_days <= 0 {
            return Err(canvas::Error::Params {
                message: "end_date must be >= start_date".to_string(),
            });
        }
        self.account_limits(&mut super::limits::LimitAccountant::Runtime)
            .map_err(|d| (*d).into_error())?;

        let start_dow = day_of_week(sy, sm, sd) as i64; // 0=Sun

        // Build lookup: date-string → value
        let mut lookup = std::collections::HashMap::new();
        for (date_str, val) in &self.data {
            lookup.insert(date_str.as_str(), *val);
        }

        let mut c = self.new_canvas();
        self.render_background(c.child(Box::default()));
        let top_offset = self.render_title_in_margin(&mut c);

        // Canvas region below the title
        let mut grid_c = c.child(Box {
            top: top_offset,
            ..Default::default()
        });

        let step = self.cell_size + self.cell_gap;
        let wlw = self.week_label_width; // left column width
        let mlh = self.month_label_height; // top row height

        // ── Day-of-week labels ────────────────────────────────────────────────
        let dow_font_size = self.x_axis.font.size.max(10.0);
        let dow_color = self.x_axis.font.color;
        for &row in &self.show_dow_labels {
            let label = DOW_ABBR[row % 7];
            let y = mlh + row as f32 * step + self.cell_size / 2.0;
            grid_c.text(Text {
                text: label.to_string(),
                font_family: Some(self.font_family.clone()),
                font_color: Some(dow_color),
                font_size: Some(dow_font_size),
                dominant_baseline: Some("central".to_string()),
                x: Some(0.0),
                y: Some(y),
                ..Default::default()
            });
        }

        // ── Month labels ──────────────────────────────────────────────────────
        // We track which week each month starts in.
        let month_font_size = self.x_axis.font.size.max(10.0);
        let month_color = self.x_axis.font.color;
        let mut cur_y = sy;
        let mut cur_m = sm;
        let mut cur_d = sd;
        let mut last_month_col: Option<u32> = None;
        for day_idx in 0..total_days {
            let col = ((start_dow + day_idx) / 7) as u32;
            // Is this the first day of a new month within the visible range?
            if cur_d == 1 && last_month_col != Some(col) {
                let label = MONTH_ABBR[(cur_m - 1) as usize];
                let x = wlw + col as f32 * step;
                grid_c.text(Text {
                    text: label.to_string(),
                    font_family: Some(self.font_family.clone()),
                    font_color: Some(month_color),
                    font_size: Some(month_font_size),
                    dominant_baseline: Some("auto".to_string()),
                    x: Some(x),
                    y: Some((mlh - 5.0).max(month_font_size * 0.8)),
                    ..Default::default()
                });
                last_month_col = Some(col);
            }
            // Advance date by one day
            let next = add_days(cur_y, cur_m, cur_d, 1);
            cur_y = next.0;
            cur_m = next.1;
            cur_d = next.2;
        }

        // ── Day cells ─────────────────────────────────────────────────────────
        let mut cy = sy;
        let mut cm = sm;
        let mut cd = sd;
        for day_idx in 0..total_days {
            let col = ((start_dow + day_idx) / 7) as usize;
            let row = ((start_dow + day_idx) % 7) as usize;

            let date_str = format!("{cy:04}-{cm:02}-{cd:02}");
            let value = lookup.get(date_str.as_str()).copied();
            let color = if let Some(val) = value {
                self.cell_color(val)
            } else {
                self.empty_color
            };

            let x = wlw + col as f32 * step;
            let y = mlh + row as f32 * step;

            let tooltip_text = match (self.tooltip.show, value) {
                (true, Some(val)) => Some(format!("{date_str}: {}", format_float(val))),
                _ => None,
            };

            // Cell identity for callers that make the rendered SVG interactive.
            // Every day carries its date; only days that have data carry a
            // value, since an empty day is not a zero.
            let mut dataset = vec![("date".to_string(), date_str)];
            if let Some(val) = value {
                dataset.push(("value".to_string(), format_float(val)));
            }

            let class = match (self.animation.is_some(), tooltip_text.is_some()) {
                (true, true) => Some("cal-anim ct-trigger".to_string()),
                (true, false) => Some("cal-anim".to_string()),
                (false, true) => Some("ct-trigger".to_string()),
                (false, false) => None,
            };
            let style = self.animation.as_ref().map(|a| a.delay_style(col));

            grid_c.rect(Rect {
                color: Some(color),
                fill: Some(color.into()),
                left: x,
                top: y,
                width: self.cell_size,
                height: self.cell_size,
                rx: Some(2.0),
                ry: Some(2.0),
                class,
                style,
                title: tooltip_text.clone(),
                dataset,
                ..Default::default()
            });
            if let Some(tip) = tooltip_text {
                grid_c.text_unmeasured(Text {
                    text: tip,
                    class: Some("ct-tip".into()),
                    x: Some(x + self.cell_size / 2.0),
                    y: Some(y),
                    dy: Some(-4.0),
                    text_anchor: Some("middle".into()),
                    font_family: Some(self.font_family.clone()),
                    font_color: Some(self.tooltip_font_color(self.series.label.font.color)),
                    font_size: Some(self.tooltip_font_size(self.series.label.font.size)),
                    font_weight: self.tooltip.font.weight.clone(),
                    ..Default::default()
                });
            }

            let next = add_days(cy, cm, cd, 1);
            cy = next.0;
            cm = next.1;
            cd = next.2;
        }

        let mut css = String::new();
        if let Some(ref anim) = self.animation {
            css.push_str(&format!(
                "@keyframes cal-in{{from{{opacity:0}}to{{opacity:1}}}}\
                 .cal-anim{{animation:cal-in {}ms {} both}}{}",
                anim.duration,
                anim.safe_easing(),
                REDUCED_MOTION_STYLE,
            ));
        }
        if self.tooltip.show {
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

#[cfg(test)]
mod tests {
    use super::CalendarChart;

    fn make_data() -> Vec<(String, f32)> {
        vec![
            ("2024-01-05".to_string(), 2.0),
            ("2024-01-10".to_string(), 5.0),
            ("2024-01-15".to_string(), 3.0),
            ("2024-02-14".to_string(), 8.0),
            ("2024-03-20".to_string(), 6.0),
            ("2024-04-01".to_string(), 1.0),
            ("2024-06-15".to_string(), 9.0),
            ("2024-09-01".to_string(), 4.0),
            ("2024-12-25".to_string(), 10.0),
        ]
    }

    #[test]
    fn calendar_chart_basic() {
        let chart = CalendarChart::new(make_data(), 2024);
        assert_snapshot!("calendar_chart/basic.svg", chart.svg().unwrap());
    }

    #[test]
    fn calendar_chart_basic_json() {
        let chart = CalendarChart::from_json(
            r##"{
                "start_date": "2024-01-01",
                "end_date": "2024-12-31",
                "title_text": "2024 Contributions",
                "cell_size": 11,
                "cell_gap": 2,
                "max_color": "#216e39",
                "min_color": "#ebedf0",
                "data": [
                    ["2024-01-05", 2],
                    ["2024-02-14", 8],
                    ["2024-06-15", 9],
                    ["2024-09-01", 4],
                    ["2024-12-25", 10]
                ]
            }"##,
        )
        .unwrap();
        assert_snapshot!("calendar_chart/basic_json.svg", chart.svg().unwrap());
    }

    #[test]
    fn calendar_tooltip_and_animation() {
        let mut chart = CalendarChart::from_json(
            r##"{
                "start_date": "2024-01-01",
                "end_date": "2024-12-31",
                "tooltip_show": true,
                "animation": true,
                "data": [
                    ["2024-01-05", 2],
                    ["2024-12-25", 10]
                ]
            }"##,
        )
        .unwrap();
        let svg = chart.svg().unwrap();
        assert!(svg.contains("<title>2024-01-05: 2</title>"), "{svg}");
        assert!(svg.contains("<title>2024-12-25: 10</title>"), "{svg}");
        assert!(svg.contains(r#"class="cal-anim ct-trigger""#), "{svg}");
        assert!(svg.contains(r#"class="ct-tip""#), "{svg}");
        assert!(svg.contains(".ct-trigger:hover+.ct-tip"), "{svg}");
        assert!(svg.contains("@keyframes cal-in"), "{svg}");
        assert!(
            svg.contains("@media (prefers-reduced-motion:reduce)"),
            "{svg}"
        );
        assert!(svg.contains("animation-delay:1200ms"), "{svg}");

        chart.tooltip.show = false;
        chart.animation = None;
        let plain = chart.svg().unwrap();
        assert!(!plain.contains("<title>"));
        assert!(!plain.contains("ct-tip"));
        assert!(!plain.contains("ct-trigger"));
        assert!(!plain.contains("cal-anim"));
        assert!(!plain.contains("<style>"));
    }
}
