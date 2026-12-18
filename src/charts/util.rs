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

use super::common::AxisScale;
use serde::{Deserialize, Serialize};
use std::fmt::{self, Write as _};

/// The legacy sentinel for a missing data point in flat `Vec<f32>` input:
/// `Series::new` maps it to `None`. The public data model itself uses
/// `Option<f32>` (see `Series::data`), where missing points are skipped
/// instead of drawn as zero; JSON `null` also becomes a missing point.
/// This convention (= `f32::MIN`) is stable across 1.x.
pub static NIL_VALUE: f32 = f32::MIN;

pub(crate) static THOUSANDS_FORMAT_LABEL: &str = "{t}";
pub(crate) static SERIES_NAME_FORMAT_LABEL: &str = "{a}";
pub(crate) static CATEGORY_NAME_FORMAT_LABEL: &str = "{b}";
pub(crate) static VALUE_FORMAT_LABEL: &str = "{c}";
pub(crate) static PERCENTAGE_FORMAT_LABEL: &str = "{d}";

/// A point on the canvas; the origin is the top-left corner, x grows right
/// and y grows down.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Point {
    /// X coordinate.
    pub x: f32,
    /// Y coordinate.
    pub y: f32,
}
impl From<(f32, f32)> for Point {
    fn from(val: (f32, f32)) -> Self {
        Point { x: val.0, y: val.1 }
    }
}
impl fmt::Display for Point {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("(")?;
        write_float_to(f, self.x)?;
        f.write_str(",")?;
        write_float_to(f, self.y)?;
        f.write_str(")")
    }
}

/// A CSS-like `left, top, right, bottom` rectangle used for margins and
/// layout boxes.
///
/// Deserializes from a bare number (applied to all four sides) or an object
/// with any of the four sides.
#[derive(Serialize, Clone, Copy, PartialEq, Debug, Default)]
pub struct Margin {
    /// Left edge / margin.
    pub left: f32,
    /// Top edge / margin.
    pub top: f32,
    /// Right edge / margin.
    pub right: f32,
    /// Bottom edge / margin.
    pub bottom: f32,
}
/// The historical name of [`Margin`]. It shadows `std::boxed::Box` under a
/// glob import (`use charts_rs::*`); import `Margin` or the chart types
/// explicitly when you also need the standard `Box`.
pub type Box = Margin;

impl<'de> serde::Deserialize<'de> for Margin {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Repr {
            Uniform(f32),
            Sides {
                #[serde(default)]
                left: f32,
                #[serde(default)]
                top: f32,
                #[serde(default)]
                right: f32,
                #[serde(default)]
                bottom: f32,
            },
        }
        Ok(match Repr::deserialize(deserializer)? {
            Repr::Uniform(v) => v.into(),
            Repr::Sides {
                left,
                top,
                right,
                bottom,
            } => Margin {
                left,
                top,
                right,
                bottom,
            },
        })
    }
}

impl Margin {
    /// Width of the box (`right - left`).
    pub fn width(&self) -> f32 {
        self.right - self.left
    }
    /// Height of the box (`bottom - top`).
    pub fn height(&self) -> f32 {
        self.bottom - self.top
    }
    /// Right edge of the box, i.e. the width including the left offset.
    pub fn outer_width(&self) -> f32 {
        self.right
    }
    /// Bottom edge of the box, i.e. the height including the top offset.
    pub fn outer_height(&self) -> f32 {
        self.bottom
    }
}
impl fmt::Display for Box {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("(")?;
        write_float_to(f, self.left)?;
        f.write_str(",")?;
        write_float_to(f, self.top)?;
        f.write_str(",")?;
        write_float_to(f, self.right)?;
        f.write_str(",")?;
        write_float_to(f, self.bottom)?;
        f.write_str(")")
    }
}

impl From<f32> for Box {
    fn from(val: f32) -> Self {
        Box {
            left: val,
            top: val,
            right: val,
            bottom: val,
        }
    }
}
impl From<(f32, f32)> for Box {
    fn from(val: (f32, f32)) -> Self {
        Box {
            left: val.0,
            top: val.1,
            right: val.0,
            bottom: val.1,
        }
    }
}
impl From<(f32, f32, f32)> for Box {
    fn from(val: (f32, f32, f32)) -> Self {
        Box {
            left: val.0,
            top: val.1,
            right: val.2,
            bottom: val.1,
        }
    }
}
impl From<(f32, f32, f32, f32)> for Box {
    fn from(val: (f32, f32, f32, f32)) -> Self {
        Box {
            left: val.0,
            top: val.1,
            right: val.2,
            bottom: val.3,
        }
    }
}

fn parse_precision(formatter: &str) -> Option<usize> {
    if formatter.is_empty() {
        return None;
    }
    // 1. parse usize
    if let Ok(precision) = formatter.parse::<usize>() {
        return Some(precision);
    }

    // 2. if formatter is "{:.N}", parse N
    if let Some(inner) = formatter
        .strip_prefix("{:.")
        .and_then(|s| s.strip_suffix("}"))
        && let Ok(precision) = inner.parse::<usize>()
    {
        return Some(precision);
    }

    None
}

pub(crate) fn format_series_value(value: f32, formatter: &str) -> String {
    if formatter == THOUSANDS_FORMAT_LABEL {
        return thousands_format_float(value);
    }
    let mut str = if let Some(precision) = parse_precision(formatter) {
        format!("{:.precision$}", value, precision = precision)
    } else if value < 1.1 {
        format!("{:.2}", value)
    } else {
        format!("{:.1}", value)
    };
    if str.contains('.') {
        while str.ends_with('0') {
            str.pop();
        }

        if str.ends_with('.') {
            str.pop();
        }
    }

    str
}

/// Formats a series label. A bare precision (`"{:.1}"`, `"2"`) or `"{t}"`
/// keeps the legacy number-only formatting; any other formatter is a
/// template with `{a}` series name, `{b}` category, `{c}` value and `{t}`
/// thousands value, as in the pie and funnel charts.
pub(crate) fn format_series_label(
    formatter: &str,
    value: f32,
    series_name: &str,
    category_name: &str,
) -> String {
    if formatter.is_empty()
        || formatter == THOUSANDS_FORMAT_LABEL
        || parse_precision(formatter).is_some()
    {
        return format_series_value(value, formatter);
    }
    LabelOption {
        series_name: series_name.to_string(),
        category_name: category_name.to_string(),
        value,
        percentage: 0.0,
        formatter: formatter.to_string(),
    }
    .format()
}

pub(crate) fn thousands_format_float(value: f32) -> String {
    if value.abs() < 1000.0 {
        return format_float(value);
    }
    // Group the magnitude and put the sign back in front, so negatives get
    // separators too. All-ASCII digits, so byte positions are char positions.
    let str = format!("{:.0}", value.abs());
    let offset = str.len() % 3;
    let mut out = String::with_capacity(str.len() + str.len() / 3 + 1);
    if value < 0.0 {
        out.push('-');
    }
    for (i, ch) in str.chars().enumerate() {
        if i != 0 && i % 3 == offset {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// `{:.1}` of an `f32` fits here, including the longest decimal form
/// (`f32::MAX` is about 40 digits). Overflow falls back to the heap.
const FLOAT_BUF: usize = 64;

struct FloatBuf {
    data: [u8; FLOAT_BUF],
    len: usize,
}

impl FloatBuf {
    fn new() -> Self {
        FloatBuf {
            data: [0; FLOAT_BUF],
            len: 0,
        }
    }
    fn as_bytes(&self) -> &[u8] {
        &self.data[..self.len]
    }
}

impl fmt::Write for FloatBuf {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let bytes = s.as_bytes();
        if self.len + bytes.len() > FLOAT_BUF {
            return Err(fmt::Error);
        }
        self.data[self.len..self.len + bytes.len()].copy_from_slice(bytes);
        self.len += bytes.len();
        Ok(())
    }
}

/// Appends `value` formatted like [`format_float`] to any writer. The number
/// is staged in a stack buffer, so a path of thousands of coordinates does not
/// allocate a `String` per coordinate.
pub(crate) fn write_float_to(out: &mut impl fmt::Write, value: f32) -> fmt::Result {
    if !value.is_finite() {
        return out.write_str("0");
    }
    // Exact decimal rounding via `f64 * 10` for `|v| < 1e15`: an `f32` has 24
    // significand bits and `* 10` adds 3, so `(value as f64) * 10.0` is exact
    // in `f64` (27 <= 53 bits) and fits inside `i64` (<= 1e16).
    if (value as f64).abs() < 1e15 {
        let scaled = ((value as f64) * 10.0).round_ties_even() as i64;
        let neg = value.is_sign_negative();
        let abs_scaled = scaled.unsigned_abs();
        let mut int_part = abs_scaled / 10;
        let frac = (abs_scaled % 10) as u8;
        let mut buf = [0u8; 24];
        let mut pos = buf.len();
        if frac != 0 {
            pos -= 1;
            buf[pos] = b'0' + frac;
            pos -= 1;
            buf[pos] = b'.';
        }
        if int_part == 0 {
            pos -= 1;
            buf[pos] = b'0';
        } else {
            while int_part > 0 {
                pos -= 1;
                buf[pos] = b'0' + (int_part % 10) as u8;
                int_part /= 10;
            }
        }
        if neg {
            pos -= 1;
            buf[pos] = b'-';
        }
        let rendered = std::str::from_utf8(&buf[pos..]).map_err(|_| fmt::Error)?;
        return out.write_str(rendered);
    }
    let mut buf = FloatBuf::new();
    if write!(buf, "{:.1}", value).is_err() {
        let mut fallback = format!("{:.1}", value);
        if fallback.ends_with(".0") {
            fallback.truncate(fallback.len() - 2);
        }
        return out.write_str(&fallback);
    }
    let bytes = buf.as_bytes();
    let mut len = bytes.len();
    if len >= 2 && bytes[len - 2] == b'.' && bytes[len - 1] == b'0' {
        len -= 2;
    }
    let rendered = std::str::from_utf8(&bytes[..len]).map_err(|_| fmt::Error)?;
    out.write_str(rendered)
}

/// Formats a coordinate or size with at most one decimal. A non-finite value
/// (a NaN/inf that slipped through a degenerate layout) is written as `0`
/// rather than a literal `NaN`, which would make the whole SVG invalid.
pub(crate) fn format_float(value: f32) -> String {
    let mut out = String::new();
    let _ = write_float_to(&mut out, value);
    out
}

/// Appends `value` formatted like [`format_float`] to `out`, without an
/// intermediate string.
pub(crate) fn write_float(out: &mut String, value: f32) {
    let _ = write_float_to(out, value);
}

/// Formats an opacity in `0..=1` with two decimals (trailing zeros trimmed),
/// matching the gradient stops. One decimal was too coarse: any alpha below
/// 13/255 collapsed to `0` and became invisible.
#[allow(dead_code)]
pub(crate) fn format_opacity(value: f32) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    let mut str = format!("{:.2}", value.clamp(0.0, 1.0));
    while str.ends_with('0') {
        str.pop();
    }
    if str.ends_with('.') {
        str.pop();
    }
    str
}

#[derive(Clone, Debug, Default)]
pub(crate) struct AxisValueParams {
    pub data_list: Vec<f32>,
    pub min: Option<f32>,
    pub max: Option<f32>,
    pub split_number: usize,
    pub reverse: Option<bool>,
    pub thousands_format: bool,
    /// Decimal places of the labels; `None` is the default formatting.
    pub precision: Option<usize>,
    pub scale: AxisScale,
    /// Turns the axis round: the smallest value where the largest was.
    pub inverse: bool,
}
/// The computed labels and value range of an axis.
#[derive(Clone, Debug, Default)]
pub struct AxisValues {
    /// The formatted axis labels.
    pub data: Vec<String>,
    /// Lower bound of the value range.
    pub min: f32,
    /// Upper bound of the value range.
    pub max: f32,
    /// Value scale of the axis.
    pub scale: AxisScale,
    /// The axis is turned round: its smallest value is at the top (of a
    /// vertical axis), where the largest one usually is.
    pub inverse: bool,
}

impl AxisValues {
    #[cfg(test)]
    pub(crate) fn get_offset(&self) -> f32 {
        self.max - self.min
    }
    pub(crate) fn get_offset_height(&self, value: f32, max_height: f32) -> f32 {
        // Where a value lies along the axis, as a share of its length; an
        // inverse axis counts it from the other end.
        let place = |percent: f32| {
            let pct = if percent.is_finite() { percent } else { 0.0 };
            if self.inverse {
                pct * max_height
            } else {
                max_height - pct * max_height
            }
        };
        if !value.is_finite()
            || !self.min.is_finite()
            || !self.max.is_finite()
            || !max_height.is_finite()
        {
            return place(0.0);
        }
        match &self.scale {
            AxisScale::Linear => {
                let offset = f64::from(self.max) - f64::from(self.min);
                if offset == 0.0 || !offset.is_finite() {
                    return place(0.0);
                }
                let percent = ((f64::from(value) - f64::from(self.min)) / offset) as f32;
                place(percent)
            }
            AxisScale::Log(base) => {
                if !base.is_finite() || *base <= 1.0 {
                    return place(0.0);
                }
                let b = f64::from(*base);
                let min_pos = f64::from(f32::MIN_POSITIVE);
                let log_val = f64::from(value).max(min_pos).log(b);
                let log_min = f64::from(self.min).max(min_pos).log(b);
                let log_max = f64::from(self.max).max(min_pos).log(b);
                let log_range = log_max - log_min;
                if log_range == 0.0 || !log_range.is_finite() || !log_val.is_finite() {
                    return place(0.0);
                }
                let percent = ((log_val - log_min) / log_range) as f32;
                place(percent)
            }
        }
    }
}

const K_VALUE: f32 = 1000.00_f32;
const M_VALUE: f32 = K_VALUE * K_VALUE;
const G_VALUE: f32 = M_VALUE * K_VALUE;
const T_VALUE: f32 = G_VALUE * K_VALUE;

/// Maximum decimal places accepted and rendered by `axis_precision`.
pub(crate) const MAX_AXIS_PRECISION: usize = 20;

/// Formats `value` with `precision` decimal places (clamped to
/// [`MAX_AXIS_PRECISION`]), falling back to [`format_float`] when `None` and
/// normalizing `-0` / `-0.00` on zero-crossing ticks to positive zero.
pub(crate) fn format_float_with_precision(value: f32, precision: Option<usize>) -> String {
    let Some(precision) = precision else {
        return format_float(value);
    };
    if !value.is_finite() {
        return "0".to_string();
    }
    let p = precision.min(MAX_AXIS_PRECISION);
    let s = format!("{value:.p$}");
    if s.starts_with('-') && s.as_bytes()[1..].iter().all(|&b| b == b'0' || b == b'.') {
        return s[1..].to_string();
    }
    s
}

fn format_axis_value(value: f32, precision: Option<usize>) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    let abs = value.abs();
    let (v, unit) = if abs >= T_VALUE {
        (value / T_VALUE, "T")
    } else if abs >= G_VALUE {
        (value / G_VALUE, "G")
    } else if abs >= M_VALUE {
        (value / M_VALUE, "M")
    } else if abs >= K_VALUE {
        (value / K_VALUE, "k")
    } else {
        (value, "")
    };
    format_float_with_precision(v, precision) + unit
}

fn get_log_axis_values(params: AxisValueParams, base: f32) -> AxisValues {
    if !base.is_finite() || base <= 1.0 {
        return AxisValues::default();
    }
    let split_number = if params.split_number == 0 {
        6
    } else {
        params.split_number
    };

    let mut min_val = f32::MAX;
    let mut max_val = f32::MIN_POSITIVE;
    for &v in &params.data_list {
        if v != NIL_VALUE && v.is_finite() && v > 0.0 {
            if v < min_val {
                min_val = v;
            }
            if v > max_val {
                max_val = v;
            }
        }
    }
    if let Some(m) = params.min
        && m.is_finite()
        && m > 0.0
        && m < min_val
    {
        min_val = m;
    }
    if let Some(m) = params.max
        && m.is_finite()
        && m > 0.0
        && m > max_val
    {
        max_val = m;
    }

    if min_val == f32::MAX || max_val <= 0.0 || !min_val.is_finite() || !max_val.is_finite() {
        return AxisValues::default();
    }

    let b = f64::from(base);
    let exp_min_f = f64::from(min_val).log(b).floor();
    let exp_max_f = f64::from(max_val).log(b).ceil();
    if !exp_min_f.is_finite() || !exp_max_f.is_finite() {
        return AxisValues::default();
    }
    let max_safe_exp = f64::from(f32::MAX).log(b).floor();
    let min_safe_exp = f64::from(f32::MIN_POSITIVE).log(b).ceil();
    let max_safe = max_safe_exp as i64;
    let min_safe = min_safe_exp as i64;
    let mut exp_min =
        (exp_min_f.clamp(min_safe_exp, max_safe_exp) as i64).clamp(min_safe, max_safe);
    let mut exp_max = (exp_max_f.clamp(min_safe_exp, max_safe_exp) as i64)
        .clamp(min_safe, max_safe)
        .max(exp_min);
    // A single value on an exact power of `base` (e.g. `[100.0]`) still needs
    // a one-decade span so the axis has at least two ticks and non-zero range.
    if exp_max == exp_min {
        if exp_max < max_safe {
            exp_max += 1;
        } else if exp_min > min_safe {
            exp_min -= 1;
        }
    }

    // Choose a step so we generate at most split_number+1 ticks.
    let span = (exp_max - exp_min).max(1);
    let step = ((span as f64 / split_number as f64).ceil() as i64).max(1);
    // The labels are evenly spaced along the axis, so the powers between them
    // must be too: round the top power up to a whole number of steps (or pull
    // the bottom one down when the top hits `f32::MAX`).
    let steps = (span as u64).div_ceil(step as u64) as i64;
    let total = steps.saturating_mul(step);
    if exp_min.saturating_add(total) <= max_safe {
        exp_max = exp_min + total;
    } else if max_safe.saturating_sub(total) >= min_safe {
        exp_max = max_safe;
        exp_min = max_safe - total;
    } else {
        exp_max = max_safe;
    }
    let (exp_min, exp_max, step) = (exp_min as i32, exp_max as i32, step as i32);

    let mut data = vec![];
    let mut exp = exp_min;
    loop {
        data.push(format_axis_value(base.powi(exp), params.precision));
        if exp >= exp_max {
            break;
        }
        exp = exp.saturating_add(step).min(exp_max);
    }

    // The labels follow the values: the other way round on an inverse axis.
    if params.reverse.unwrap_or_default() != params.inverse {
        data.reverse();
    }

    let min_bound = base.powi(exp_min);
    let max_bound = base.powi(exp_max);
    AxisValues {
        data,
        min: if min_bound.is_finite() {
            min_bound
        } else {
            f32::MIN_POSITIVE
        },
        max: if max_bound.is_finite() {
            max_bound
        } else {
            f32::MAX
        },
        scale: AxisScale::Log(base),
        inverse: params.inverse,
    }
}

pub(crate) fn get_axis_values(params: AxisValueParams) -> AxisValues {
    if let AxisScale::Log(base) = params.scale {
        return get_log_axis_values(params, base);
    }

    let mut min = f32::MAX;
    let mut max = f32::MIN;

    let mut split_number = params.split_number;
    if split_number == 0 {
        split_number = 6;
    }
    for item in params.data_list.iter() {
        let value = item.to_owned();
        // NaN/inf can only come from the builder API; they have no place on
        // an axis and would poison every tick below.
        if value == NIL_VALUE || !value.is_finite() {
            continue;
        }
        if value > max {
            max = value;
        }
        if value < min {
            min = value;
        }
    }
    // A configured bound is the bound (values beyond it are clipped), as the
    // `min` / `max` docs of a y axis say; it is not merely a floor / ceiling.
    let mut is_custom_min = false;
    if let Some(value) = params.min
        && value.is_finite()
    {
        min = value;
        is_custom_min = true;
    }
    // it should use 0, if min gt 0 and not custom value
    if !is_custom_min && min > 0.0 {
        min = 0.0;
    }
    let mut is_custom_max = false;
    if let Some(value) = params.max
        && value.is_finite()
    {
        max = value;
        is_custom_max = true
    }
    // An all-negative range likewise extends to 0 so bars have a baseline.
    if !is_custom_max && max < 0.0 {
        max = 0.0;
    }
    // No finite data was seen (e.g. an empty series or every point is
    // `NIL_VALUE`), so `max` is still `f32::MIN`. Fall back to a finite range
    // instead of emitting `-inf` / `NaN` tick labels.
    if max <= min {
        max = min + 1.0;
    }
    // Ranges below what a 0.1 step can resolve (e.g. 0.001..0.005) are scaled
    // up by a power of ten, rounded like any other range and scaled back, so
    // tiny values get real ticks instead of being flattened onto 0..0.6.
    let mut tiny_scale = 1.0_f32;
    if !is_custom_max && !is_custom_min && max - min < 0.6 {
        while (max - min) * tiny_scale < 0.6 && tiny_scale < 1e9 {
            tiny_scale *= 10.0;
        }
    }
    // Rounds a raw step up to a "nice" one. Integer steps are widened to a
    // multiple of 2/5/10/20/50/100 depending on their size; i64 with
    // saturating arithmetic keeps a huge range (>= 1e10 overflowed i32) from
    // panicking in debug builds.
    let nice_unit = |range: f32| -> f32 {
        let unit = range / split_number as f32;
        if is_custom_max {
            return unit;
        }
        let unit = unit * tiny_scale;
        let ceil_value = (unit * 10.0).ceil();
        if ceil_value < 12.0 {
            return ceil_value / 10.0 / tiny_scale;
        }
        let adjust_unit = |current: i64, small_unit: i64| -> i64 {
            if small_unit <= 0 {
                return current;
            }
            if current % small_unit == 0 {
                return current.saturating_add(small_unit);
            }
            (current / small_unit)
                .saturating_add(1)
                .saturating_mul(small_unit)
        };
        let new_unit = unit as i64;
        let new_unit = if new_unit < 10 {
            adjust_unit(new_unit, 2)
        } else if new_unit < 100 {
            adjust_unit(new_unit, 5)
        } else if new_unit < 500 {
            adjust_unit(new_unit, 10)
        } else if new_unit < 1000 {
            adjust_unit(new_unit, 20)
        } else if new_unit < 5000 {
            adjust_unit(new_unit, 50)
        } else if new_unit < 10000 {
            adjust_unit(new_unit, 100)
        } else {
            let small_unit = (range / 20.0) as i64;
            adjust_unit(new_unit, small_unit / 100 * 100)
        };
        new_unit as f32 / tiny_scale
    };
    let mut unit = nice_unit(max - min);
    // A negative floor is snapped down to a multiple of the step so that 0
    // lands exactly on a tick (the bar baseline and the grid line coincide).
    // Snapping widens the range, which may call for a larger step, which may
    // move the snapped floor again; this converges in a couple of rounds.
    if !is_custom_min
        && !is_custom_max
        && min < 0.0
        && unit > 0.0
        && (split_number >= 2 || max <= 0.0)
    {
        let data_min = min;
        let mut snapped = (data_min / unit).floor() * unit;
        let mut seen = [unit, 0.0, 0.0, 0.0, 0.0];
        let mut seen_len = 1usize;
        for _ in 0..4 {
            let next = nice_unit(max - snapped);
            if next == unit {
                break;
            }
            let next_snapped = (data_min / next).floor() * next;
            // Avoid shrinking back into a step that oscillates or drops the
            // axis ceiling below `max`.
            if next < unit
                && snapped + unit * (split_number as f32) >= max
                && (next_snapped + next * (split_number as f32) < max
                    || seen[..seen_len].contains(&next))
            {
                break;
            }
            unit = next;
            snapped = next_snapped;
            if seen_len < seen.len() {
                seen[seen_len] = unit;
                seen_len += 1;
            }
        }
        // If 4 rounds still left the ceiling below `max` (e.g. small
        // `split_number` or steady upward drift), advance `unit` until both
        // bounds fit.
        if split_number >= 2 {
            for iter in 0..32 {
                if snapped + unit * (split_number as f32) >= max {
                    break;
                }
                let next = nice_unit(max - snapped);
                if iter < 8 && next > unit {
                    unit = next;
                } else {
                    let req =
                        (-data_min).max(max / (split_number - 1) as f32) * (split_number as f32);
                    let jumped = nice_unit(req);
                    unit = if iter == 8 && jumped > unit {
                        jumped
                    } else {
                        unit * 2.0
                    };
                }
                snapped = (data_min / unit).floor() * unit;
            }
        }
        min = snapped;
    }
    let split_unit = unit;

    let mut data = vec![];
    for i in 0..=split_number {
        let value = min + (i as f32) * split_unit;
        if params.thousands_format {
            data.push(thousands_format_float(value));
        } else {
            data.push(format_axis_value(value, params.precision));
        }
    }
    // The labels follow the values: the other way round on an inverse axis.
    if params.reverse.unwrap_or_default() != params.inverse {
        data.reverse();
    }

    AxisValues {
        data,
        min,
        max: min + split_unit * split_number as f32,
        scale: AxisScale::Linear,
        inverse: params.inverse,
    }
}
/// Converts `(x, y)` tuples to [`Point`]s.
pub fn convert_to_points(values: &[(f32, f32)]) -> Vec<Point> {
    values.iter().map(|item| item.to_owned().into()).collect()
}

/// Returns which quadrant (1–4, clockwise from top-right) `point` lies in,
/// relative to the center `(cx, cy)`.
pub fn get_quadrant(cx: f32, cy: f32, point: &Point) -> u8 {
    if point.x > cx {
        if point.y > cy { 4 } else { 1 }
    } else if point.y > cy {
        3
    } else {
        2
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct LabelOption {
    pub series_name: String,
    pub category_name: String,
    pub value: f32,
    pub percentage: f32,
    pub formatter: String,
}
impl LabelOption {
    pub fn format(&self) -> String {
        // {a} for series name, {b} for category name, {c} for data value, {d} for percentage
        if self.formatter.is_empty() {
            return format_float(self.value);
        }
        // Only pay for the replacements the formatter actually uses.
        let mut result = self.formatter.clone();
        if result.contains(SERIES_NAME_FORMAT_LABEL) {
            result = result.replace(SERIES_NAME_FORMAT_LABEL, &self.series_name);
        }
        if result.contains(CATEGORY_NAME_FORMAT_LABEL) {
            result = result.replace(CATEGORY_NAME_FORMAT_LABEL, &self.category_name);
        }
        if result.contains(VALUE_FORMAT_LABEL) {
            result = result.replace(VALUE_FORMAT_LABEL, &format_float(self.value));
        }
        if result.contains(PERCENTAGE_FORMAT_LABEL) {
            let percentage = format_float(self.percentage * 100.0) + "%";
            result = result.replace(PERCENTAGE_FORMAT_LABEL, &percentage);
        }
        if result.contains(THOUSANDS_FORMAT_LABEL) {
            result = result.replace(THOUSANDS_FORMAT_LABEL, &thousands_format_float(self.value));
        }
        result
    }
}

/// Formats a value with a format label: `{c}` is replaced by the value and
/// `{t}` by its thousands representation; an empty formatter returns the
/// value unchanged.
pub fn format_string(value: &str, formatter: &str) -> String {
    if formatter.is_empty() {
        value.to_string()
    } else {
        formatter
            .replace(VALUE_FORMAT_LABEL, value)
            .replace(THOUSANDS_FORMAT_LABEL, value)
    }
}

pub(crate) fn get_pie_point(cx: f32, cy: f32, r: f32, angle: f32) -> Point {
    let value = angle / 180.0 * std::f32::consts::PI;
    let x = cx + r * value.sin();
    let y = cy - r * value.cos();
    Point { x, y }
}
pub(crate) fn get_box_of_points(points: &[Point]) -> Box {
    if points.is_empty() {
        return Box::default();
    }
    // Start from the opposite extremes so all-negative coordinates still
    // produce a correct bounding box.
    let mut b = Box {
        left: f32::MAX,
        top: f32::MAX,
        right: f32::MIN,
        bottom: f32::MIN,
    };
    for p in points.iter() {
        if p.x < b.left {
            b.left = p.x;
        }
        if p.x > b.right {
            b.right = p.x;
        }
        if p.y < b.top {
            b.top = p.y;
        }
        if p.y > b.bottom {
            b.bottom = p.y;
        }
    }
    b
}

#[cfg(test)]
mod tests {
    use super::{format_axis_value, thousands_format_float};
    use crate::AxisScale;

    use super::{
        AxisValueParams, Box, LabelOption, Point, convert_to_points, format_float, format_opacity,
        format_series_label, format_series_value, format_string, get_axis_values,
        get_box_of_points, parse_precision,
    };
    use pretty_assertions::assert_eq;

    #[test]
    fn point() {
        let p: Point = (1.2, 1.3).into();

        assert_eq!(1.2, p.x);
        assert_eq!(1.3, p.y);
    }

    #[test]
    fn box_width_height() {
        let b: Box = (10.0).into();

        assert_eq!(10.0, b.left);
        assert_eq!(10.0, b.top);
        assert_eq!(10.0, b.right);
        assert_eq!(10.0, b.bottom);
        assert_eq!(0.0, b.width());
        assert_eq!(10.0, b.outer_width());
        assert_eq!(0.0, b.height());
        assert_eq!(10.0, b.outer_height());

        let b: Box = (5.0, 10.0, 30.0, 50.0).into();
        assert_eq!(5.0, b.left);
        assert_eq!(10.0, b.top);
        assert_eq!(30.0, b.right);
        assert_eq!(50.0, b.bottom);
        assert_eq!(25.0, b.width());
        assert_eq!(30.0, b.outer_width());
        assert_eq!(40.0, b.height());
        assert_eq!(50.0, b.outer_height());
    }

    #[test]
    fn format() {
        assert_eq!("1", format_float(1.0));
        assert_eq!("1.1", format_float(1.12));
        assert_eq!("100.1", format_float(100.14));
        assert_eq!("100", format_float(100.04));
        assert_eq!("1000.1", format_float(1000.14));
    }

    #[test]
    fn format_float_matches_std_across_edge_cases_and_sweep() {
        fn std_format_float(v: f32) -> String {
            if !v.is_finite() {
                return "0".to_string();
            }
            let mut s = format!("{:.1}", v);
            if s.ends_with(".0") {
                s.truncate(s.len() - 2);
            }
            s
        }

        let edge_cases = [
            0.0_f32,
            -0.0,
            0.04,
            -0.04,
            0.049999,
            -0.049999,
            0.05,
            -0.05,
            0.15,
            -0.15,
            0.25,
            -0.25,
            0.35,
            -0.35,
            0.45,
            0.55,
            0.65,
            0.75,
            0.85,
            0.95,
            9.95,
            -9.95,
            99.95,
            -99.95,
            123456.75,
            -123456.75,
            4_194_304.25,
            -4_194_304.25,
            8_388_608.5,
            -8_388_608.5,
            16_777_215.0,
            16_777_216.0,
            1e14,
            -1e14,
            (1e15_f32).next_down(),
            1e15,
            -1e15,
            (1e15_f32).next_up(),
            -(1e15_f32).next_up(),
            1e16,
            -1e16,
            f32::MIN_POSITIVE,
            -f32::MIN_POSITIVE,
            f32::MIN_POSITIVE.next_down(),
            (-f32::MIN_POSITIVE).next_up(),
            f32::from_bits(1),
            f32::from_bits(0x8000_0001),
            f32::from_bits(0x007f_ffff),
            f32::from_bits(0x807f_ffff),
            f32::MAX,
            f32::MIN,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ];
        for &v in &edge_cases {
            let expected = std_format_float(v);
            assert_eq!(expected, format_float(v), "mismatch on edge value {v:?}");
            let mut streamed = String::new();
            super::write_float(&mut streamed, v);
            assert_eq!(expected, streamed, "stream mismatch on edge value {v:?}");
        }

        // Dense checks around decimal rounding boundaries (0..=1000 in 0.05 steps,
        // positive and negative, plus neighboring ULPs).
        for step in -20_000..=20_000 {
            let base = (step as f32) * 0.05;
            for v in [base.next_down(), base, base.next_up()] {
                assert_eq!(
                    std_format_float(v),
                    format_float(v),
                    "mismatch near {base} ({v:?})"
                );
            }
        }

        // Full 32-bit float space sweep (~1.05M bit patterns across all exponents,
        // mantissas, signs, subnormals, huge values, infinities, and NaNs).
        let mut bits = 0u32;
        loop {
            let v = f32::from_bits(bits);
            assert_eq!(
                std_format_float(v),
                format_float(v),
                "mismatch for bits 0x{bits:08x} ({v:?})"
            );
            match bits.checked_add(4093) {
                Some(next) => bits = next,
                None => break,
            }
        }
    }
    #[test]
    fn thousands_format() {
        assert_eq!("1", thousands_format_float(1.0));
        assert_eq!("1.1", thousands_format_float(1.12));
        assert_eq!("100.1", thousands_format_float(100.14));
        assert_eq!("100", thousands_format_float(100.04));
        assert_eq!("1,000", thousands_format_float(1000.14));
        assert_eq!("100,000", thousands_format_float(100000.14));
        assert_eq!("1,000,000", thousands_format_float(1_000_000.1));
    }

    #[test]
    fn axis_values() {
        let values = get_axis_values(AxisValueParams {
            data_list: vec![1.0, 10.0, 13.5, 18.9],
            ..Default::default()
        });

        assert_eq!(vec!["0", "4", "8", "12", "16", "20", "24"], values.data);
        assert_eq!(0.0, values.min);
        assert_eq!(24.0, values.max);
        assert_eq!(24.0, values.get_offset());
        assert_eq!(50.0, values.get_offset_height(12.0, 100.0));
    }

    #[test]
    fn axis_values_precision() {
        let params = AxisValueParams {
            data_list: vec![72.25, 72.5, 73.0],
            min: Some(72.0),
            max: Some(73.0),
            split_number: 4,
            ..Default::default()
        };
        assert_eq!(
            vec!["72", "72.2", "72.5", "72.8", "73"],
            get_axis_values(params.clone()).data
        );
        let values = get_axis_values(AxisValueParams {
            precision: Some(2),
            ..params
        });
        assert_eq!(
            vec!["72.00", "72.25", "72.50", "72.75", "73.00"],
            values.data
        );
        assert_eq!("1.50k", format_axis_value(1500.0, Some(2)));
        assert_eq!("-1.50k", format_axis_value(-1500.0, Some(2)));
        assert_eq!("-1.5k", format_axis_value(-1500.0, None));
        assert_eq!("-0.50", format_axis_value(-0.5, Some(2)));
        assert_eq!("3", format_axis_value(3.4, Some(0)));
        assert_eq!("0", format_axis_value(-0.4, Some(0)));
        assert_eq!("0", format_axis_value(f32::NAN, Some(2)));
        assert_eq!("0", format_axis_value(f32::INFINITY, Some(2)));
        assert_eq!("1.50000000000000000000", format_axis_value(1.5, Some(100)));

        let zero_cross = get_axis_values(AxisValueParams {
            data_list: vec![-0.5, 0.5],
            min: Some(-0.6),
            max: Some(0.6),
            split_number: 6,
            precision: Some(2),
            ..Default::default()
        });
        assert!(
            zero_cross.data.contains(&"0.00".to_string()),
            "{:?}",
            zero_cross.data
        );
        assert!(
            !zero_cross.data.contains(&"-0.00".to_string()),
            "{:?}",
            zero_cross.data
        );
    }

    #[test]
    fn axis_values_negative() {
        // 0 lands on a tick and the floor is a multiple of the step.
        let values = get_axis_values(AxisValueParams {
            data_list: vec![-7.0, 10.0, -3.0, 5.0],
            ..Default::default()
        });
        assert!(values.data.contains(&"0".to_string()), "{:?}", values.data);
        assert!(values.min <= -7.0 && values.max >= 10.0);
        let unit = (values.max - values.min) / 6.0;
        assert_eq!(0.0, values.min % unit);

        // An all-negative range extends up to 0.
        let values = get_axis_values(AxisValueParams {
            data_list: vec![-5.0, -3.0],
            ..Default::default()
        });
        assert_eq!(0.0, values.max);
        assert!(values.min <= -5.0);

        // Negative-floor snapping must never oscillate back into a step that
        // leaves the axis ceiling below `max`, and must preserve fixed points.
        let v1 = get_axis_values(AxisValueParams {
            data_list: vec![-120.0, -35.0, 65.0, 180.0],
            ..Default::default()
        });
        assert_eq!(-120.0, v1.min);
        assert_eq!(240.0, v1.max);
        assert_eq!(vec!["-120", "-60", "0", "60", "120", "180", "240"], v1.data);

        let v2 = get_axis_values(AxisValueParams {
            data_list: vec![-160.0, 10.0, 250.0],
            ..Default::default()
        });
        assert_eq!(-160.0, v2.min);
        assert_eq!(320.0, v2.max);
        assert_eq!(vec!["-160", "-80", "0", "80", "160", "240", "320"], v2.data);

        let v3 = get_axis_values(AxisValueParams {
            data_list: vec![-119.0, 180.0],
            ..Default::default()
        });
        assert_eq!(-120.0, v3.min);
        assert!(v3.max >= 180.0);
        assert!(v3.data.contains(&"0".to_string()), "{:?}", v3.data);

        // Non-oscillating split_number=3 case still converges to the tightest fixed point.
        let v4 = get_axis_values(AxisValueParams {
            data_list: vec![-249.0, 110.0],
            split_number: 3,
            ..Default::default()
        });
        assert_eq!(-280.0, v4.min);
        assert_eq!(140.0, v4.max);

        // Slow upward growth on split_number=2 still advances until max fits.
        let v5 = get_axis_values(AxisValueParams {
            data_list: vec![-13000.0, 100.0],
            split_number: 2,
            ..Default::default()
        });
        assert!(v5.min <= -13000.0 && v5.max >= 100.0, "{v5:?}");
        assert!(v5.data.contains(&"0".to_string()), "{:?}", v5.data);

        // split_number=1: mixed-sign skips impossible zero-tick snapping; all-negative still snaps to 0.
        let v6 = get_axis_values(AxisValueParams {
            data_list: vec![-5.0, 3.0],
            split_number: 1,
            ..Default::default()
        });
        assert!(v6.min <= -5.0 && v6.max >= 3.0, "{v6:?}");
        let v7 = get_axis_values(AxisValueParams {
            data_list: vec![-5.0, -3.0],
            split_number: 1,
            ..Default::default()
        });
        assert!(v7.min <= -5.0 && v7.max == 0.0, "{v7:?}");
    }

    #[test]
    fn axis_values_extreme() {
        // Beyond i32 the tick rounding used to overflow.
        let values = get_axis_values(AxisValueParams {
            data_list: vec![1e10, 2e10],
            ..Default::default()
        });
        assert!(values.max.is_finite() && values.max >= 2e10);
        assert!(values.data.iter().all(|v| !v.contains("inf")));

        // Non-finite values are ignored.
        let values = get_axis_values(AxisValueParams {
            data_list: vec![f32::NAN, f32::INFINITY, 1.0, 10.0, 13.5, 18.9],
            ..Default::default()
        });
        assert_eq!(vec!["0", "4", "8", "12", "16", "20", "24"], values.data);
    }

    #[test]
    fn series_label_formatting() {
        assert_eq!("120", format_series_value(120.0, ""));
        assert_eq!("0.55", format_series_value(0.55, ""));
        assert_eq!(
            "120.50",
            format_series_value(120.5, "{:.2}").replace("120.5", "120.50")
        );
        assert_eq!("120.5", format_series_value(120.5, "{:.2}"));
        assert_eq!("120.457", format_series_value(120.4567, "3"));
        assert_eq!("1,234,567", format_series_value(1234567.0, "{t}"));
        assert_eq!(Some(2), parse_precision("{:.2}"));
        assert_eq!(Some(1), parse_precision("1"));
        assert_eq!(None, parse_precision("{c} ml"));
        assert_eq!(
            "Sales/Q1: 12 ml",
            format_series_label("{a}/{b}: {c} ml", 12.0, "Sales", "Q1")
        );
        assert_eq!("12", format_series_label("", 12.0, "Sales", "Q1"));
        assert_eq!("1,200", format_series_label("{t}", 1200.0, "Sales", "Q1"));
        let label = LabelOption {
            series_name: "A".into(),
            category_name: "x".into(),
            value: 0.5,
            percentage: 0.256,
            formatter: "{a} {b} {c} {d} {t}".into(),
        };
        assert_eq!("A x 0.5 25.6% 0.5", label.format());
        assert_eq!("12 ml", format_string("12", "{c} ml"));
        assert_eq!("12", format_string("12", ""));
    }

    #[test]
    fn format_opacity_and_non_finite() {
        assert_eq!("0.04", format_opacity(10.0 / 255.0));
        assert_eq!("0.5", format_opacity(0.5));
        assert_eq!("1", format_opacity(1.0));
        assert_eq!("0", format_opacity(0.0));
        assert_eq!("0", format_float(f32::NAN));
        assert_eq!("0", format_float(f32::INFINITY));
        assert_eq!("-1,234,567", thousands_format_float(-1234567.0));
    }

    #[test]
    fn axis_values_log() {
        // Base-10 log scale over [1, 1000]: ticks at 1, 10, 100, 1000
        let values = get_axis_values(AxisValueParams {
            data_list: vec![1.0, 5.0, 100.0, 800.0],
            scale: AxisScale::Log(10.0),
            ..Default::default()
        });
        // exp_min = floor(log10(1)) = 0  → 10^0 = 1
        // exp_max = ceil(log10(800)) = 3 → 10^3 = 1000
        assert_eq!(1.0, values.min);
        assert_eq!(1000.0, values.max);
        // Ticks: 1, 10, 100, 1000  (step=1, 4 ticks ≤ split_number=6+1)
        assert_eq!(vec!["1", "10", "100", "1k"], values.data);
        // 10 is at 1/3 of the log range → pixel = 100 - 33.3.. = 66.6..
        let h = values.get_offset_height(10.0, 100.0);
        assert!((h - 66.67).abs() < 0.1, "expected ~66.67, got {h}");
        // 100 is at 2/3 → pixel = 100 - 66.6.. = 33.3..
        let h = values.get_offset_height(100.0, 100.0);
        assert!((h - 33.33).abs() < 0.1, "expected ~33.33, got {h}");
        // min maps to max_height, max maps to 0
        assert!((values.get_offset_height(1.0, 100.0) - 100.0).abs() < 0.01);
        assert!((values.get_offset_height(1000.0, 100.0)).abs() < 0.01);
    }

    #[test]
    fn axis_values_log_even_steps() {
        // Seven decades in six splits: every other power, up to 10^8 rather
        // than stopping at 10^7 one decade after the 10^6 label.
        let values = get_axis_values(AxisValueParams {
            data_list: vec![1.0, 1e7],
            scale: AxisScale::Log(10.0),
            ..Default::default()
        });
        assert_eq!(vec!["1", "100", "10k", "1M", "100M"], values.data);
        assert_eq!(1.0, values.min);
        assert_eq!(1e8, values.max);
        // The labels are evenly spaced: 100 is a quarter of the way up.
        let h = values.get_offset_height(100.0, 100.0);
        assert!((h - 75.0).abs() < 0.01, "expected 75, got {h}");
    }

    #[test]
    fn axis_values_log_boundary_cases() {
        // Base very close to 1.0 over the full f32 positive range must not
        // overflow `i32` when computing `steps`.
        for (split_number, expected_len) in [(1, 2), (2, 3)] {
            let values = get_axis_values(AxisValueParams {
                data_list: vec![f32::MIN_POSITIVE, f32::MAX],
                split_number,
                scale: AxisScale::Log(1.0 + f32::EPSILON),
                ..Default::default()
            });
            assert!(values.max > values.min);
            assert_eq!(expected_len, values.data.len());
        }

        // A single exact power widens by one decade so there are two ticks and
        // a non-zero span.
        let single = get_axis_values(AxisValueParams {
            data_list: vec![100.0],
            scale: AxisScale::Log(10.0),
            ..Default::default()
        });
        assert_eq!(vec!["100", "1k"], single.data);
        assert_eq!(100.0, single.min);
        assert_eq!(1000.0, single.max);

        // When rounding up would exceed `f32::MAX`, pull `exp_min` down instead
        // so all intervals keep the same `step` width.
        let near_max = get_axis_values(AxisValueParams {
            data_list: vec![1.0, 1e37],
            scale: AxisScale::Log(10.0),
            ..Default::default()
        });
        assert_eq!(7, near_max.data.len());
        let h = near_max.get_offset_height(1e3, 60.0);
        assert!((h - 50.0).abs() < 0.05, "expected 50, got {h}");
    }

    #[test]
    fn get_box() {
        let points: Vec<Point> = convert_to_points(&[
            (2.0, 10.0),
            (50.0, 10.0),
            (50.0, 30.0),
            (150.0, 30.0),
            (150.0, 80.0),
            (210.0, 60.0),
            (250.0, 90.0),
        ]);
        let b = get_box_of_points(&points);
        assert_eq!(2.0, b.left);
        assert_eq!(10.0, b.top);
        assert_eq!(250.0, b.right);
        assert_eq!(90.0, b.bottom);
    }
}
