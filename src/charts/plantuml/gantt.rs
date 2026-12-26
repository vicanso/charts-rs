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

//! PlantUML `@startgantt` parser and adapter lowering into [`GanttChart`].

use std::collections::{HashMap, HashSet};

use super::super::canvas::Canvas;
use super::super::color::{Color, ensure_readable_text};
use super::super::component::LegendCategory;
use super::super::diagram::chrome::{DEFAULT_DARK_BACKDROP, resolve_bg_polarity};
use super::super::error::Result;
use super::super::gantt_chart::{GanttChart, GanttTask};
use super::super::limits::{charge_edges_diagram, charge_nodes_diagram, check_nesting_diagram};
use super::super::x_axis::{days_from_civil, parse_time};
use super::PlantUmlChart;
use super::preprocess::{
    Preprocessed, SourceLine, normalize_puml_label, parse_puml_color, strip_kw_ci, syntax_err,
};

const DEFAULT_DAY_SECONDS: f64 = 86_400.0;

#[derive(Clone, Debug, Default)]
struct GanttCalendar {
    excluded_weekdays: [bool; 7],
    included_weekdays: [bool; 7],
    excluded_dates: HashSet<i64>,
    included_dates: HashSet<i64>,
}

impl GanttCalendar {
    fn has_excludes(&self) -> bool {
        self.excluded_weekdays.iter().any(|&b| b) || !self.excluded_dates.is_empty()
    }

    fn is_excluded(&self, day: i64) -> bool {
        if self.included_dates.contains(&day) {
            return false;
        }
        if self.excluded_dates.contains(&day) {
            return true;
        }
        // 1970-01-01 (day 0) was Thursday (4); 0 = Sunday .. 6 = Saturday.
        let wd = (day + 4).rem_euclid(7) as usize;
        if self.included_weekdays[wd] {
            return false;
        }
        self.excluded_weekdays[wd]
    }

    fn snap_start(&self, ts: f64) -> f64 {
        if !self.has_excludes() {
            return ts;
        }
        let mut day = (ts / DEFAULT_DAY_SECONDS).floor() as i64;
        if !self.is_excluded(day) {
            return ts;
        }
        for _ in 0..3660 {
            day += 1;
            if !self.is_excluded(day) {
                return day as f64 * DEFAULT_DAY_SECONDS;
            }
        }
        ts
    }

    fn advance_duration(&self, start: f64, dur: f64) -> f64 {
        if !self.has_excludes() || dur <= 0.0 {
            return start + dur;
        }
        let whole_days = (dur / DEFAULT_DAY_SECONDS).round();
        if whole_days >= 1.0 && (dur - whole_days * DEFAULT_DAY_SECONDS).abs() < 1e-3 {
            let mut remaining = whole_days as i64;
            let mut cur_day = (start / DEFAULT_DAY_SECONDS).floor() as i64;
            let time_of_day = start - cur_day as f64 * DEFAULT_DAY_SECONDS;
            let mut guard = 0;
            while remaining > 0 && guard < 36_600 {
                if !self.is_excluded(cur_day) {
                    remaining -= 1;
                }
                cur_day += 1;
                guard += 1;
            }
            return cur_day as f64 * DEFAULT_DAY_SECONDS + time_of_day;
        }
        self.snap_start(start + dur)
    }

    fn excluded_ranges(&self, min_ts: f64, max_ts: f64) -> Vec<(f64, f64)> {
        if !self.has_excludes() || !min_ts.is_finite() || !max_ts.is_finite() || max_ts <= min_ts {
            return Vec::new();
        }
        let first_day = (min_ts / DEFAULT_DAY_SECONDS).floor() as i64;
        let last_day = (max_ts / DEFAULT_DAY_SECONDS).ceil() as i64;
        if last_day - first_day > 3660 {
            return Vec::new();
        }
        let mut ranges = Vec::new();
        let mut run_start: Option<i64> = None;
        for day in first_day..=last_day {
            if self.is_excluded(day) {
                if run_start.is_none() {
                    run_start = Some(day);
                }
            } else if let Some(start_day) = run_start.take() {
                ranges.push((
                    start_day as f64 * DEFAULT_DAY_SECONDS,
                    day as f64 * DEFAULT_DAY_SECONDS,
                ));
            }
        }
        if let Some(start_day) = run_start {
            ranges.push((
                start_day as f64 * DEFAULT_DAY_SECONDS,
                (last_day + 1) as f64 * DEFAULT_DAY_SECONDS,
            ));
        }
        ranges
    }
}

#[derive(Clone, Debug)]
enum StartSpec {
    ProjectStart,
    Timestamp(f64),
    AfterEnd(String, f64),
    AtStart(String, f64),
}

#[derive(Clone, Debug)]
struct TaskEntry {
    line_no: usize,
    name: String,
    section: Option<String>,
    start: StartSpec,
    duration: Option<f64>,
    explicit_end: Option<f64>,
    is_milestone: bool,
    color: Option<Color>,
    progress: Option<f32>,
}

pub(crate) struct ParsedPumlGantt {
    project_start: f64,
    calendar: GanttCalendar,
    tick_interval: Option<f64>,
    today: Option<f64>,
    tasks: Vec<TaskEntry>,
    resolved: Vec<(f64, f64)>,
}

fn parse_puml_date(raw: &str) -> Option<f64> {
    let t = raw.trim().trim_end_matches(['.', ',', ';']);
    if t.is_empty() {
        return None;
    }
    let normalized = if t.contains('/') {
        t.replace('/', "-")
    } else {
        t.to_string()
    };
    if let Some(ts) = parse_time(&normalized) {
        return Some(ts);
    }
    let parts: Vec<&str> = normalized.split('-').collect();
    if parts.len() == 3
        && let (Ok(y), Ok(m), Ok(d)) = (
            parts[0].parse::<i64>(),
            parts[1].parse::<i64>(),
            parts[2].parse::<i64>(),
        )
        && (1..=12).contains(&m)
        && (1..=31).contains(&d)
    {
        return Some(days_from_civil(y, m, d) as f64 * DEFAULT_DAY_SECONDS);
    }
    None
}

fn parse_weekday(tok: &str) -> Option<usize> {
    match tok.trim().to_ascii_lowercase().as_str() {
        "sunday" | "sun" => Some(0),
        "monday" | "mon" => Some(1),
        "tuesday" | "tue" => Some(2),
        "wednesday" | "wed" => Some(3),
        "thursday" | "thu" => Some(4),
        "friday" | "fri" => Some(5),
        "saturday" | "sat" => Some(6),
        _ => None,
    }
}

fn parse_duration_phrase(phrase: &str) -> Option<f64> {
    let words: Vec<&str> = phrase.split_whitespace().collect();
    if words.is_empty() {
        return None;
    }
    let count: f64 = words[0].parse().ok()?;
    if !count.is_finite() || count < 0.0 {
        return None;
    }
    let unit = words
        .get(1)
        .copied()
        .unwrap_or("days")
        .trim_end_matches(['.', ',', ';'])
        .to_ascii_lowercase();
    let mult = match unit.as_str() {
        "s" | "sec" | "second" | "seconds" => 1.0,
        "m" | "min" | "minute" | "minutes" => 60.0,
        "h" | "hr" | "hour" | "hours" => 3600.0,
        "d" | "day" | "days" => DEFAULT_DAY_SECONDS,
        "w" | "wk" | "week" | "weeks" => DEFAULT_DAY_SECONDS * 7.0,
        "month" | "months" => DEFAULT_DAY_SECONDS * 30.0,
        _ => return None,
    };
    Some(count * mult)
}

fn extract_bracket_task(s: &str) -> Option<(String, &str)> {
    let trimmed = s.trim_start();
    let after_lb = trimmed.strip_prefix('[')?;
    let rb = after_lb.find(']')?;
    let name = normalize_puml_label(&after_lb[..rb]);
    let rest = after_lb[rb + 1..].trim_start();
    (!name.is_empty()).then_some((name, rest))
}

fn split_and_clauses(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut bracket = 0i32;
    let mut brace = 0i32;
    let mut start = 0usize;
    let bytes = s.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        let ch = s[i..].chars().next().unwrap();
        match ch {
            '[' => bracket += 1,
            ']' => bracket = (bracket - 1).max(0),
            '{' => brace += 1,
            '}' => brace = (brace - 1).max(0),
            _ if bracket == 0
                && brace == 0
                && i > 0
                && s[..i].ends_with(char::is_whitespace)
                && s[i..]
                    .get(..3)
                    .is_some_and(|w| w.eq_ignore_ascii_case("and"))
                && s[i + 3..].starts_with(char::is_whitespace) =>
            {
                out.push(s[start..i].trim());
                start = i + 3;
                i += 3;
                continue;
            }
            _ => {}
        }
        i += ch.len_utf8();
    }
    let tail = s[start..].trim();
    if !tail.is_empty() {
        out.push(tail);
    }
    out
}

fn strip_resource_spec(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_brace = false;
    for ch in s.chars() {
        if ch == '{' {
            in_brace = true;
            continue;
        }
        if in_brace {
            if ch == '}' {
                in_brace = false;
            }
            continue;
        }
        out.push(ch);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn ensure_task(
    tasks: &mut Vec<TaskEntry>,
    task_map: &mut HashMap<String, usize>,
    name: &str,
    section: &Option<String>,
    line_no: usize,
) -> Result<usize> {
    if let Some(&idx) = task_map.get(name) {
        return Ok(idx);
    }
    charge_nodes_diagram("plantuml", Some(line_no), 1, "PlantUML gantt task")?;
    let idx = tasks.len();
    task_map.insert(name.to_string(), idx);
    tasks.push(TaskEntry {
        line_no,
        name: name.to_string(),
        section: section.clone(),
        start: StartSpec::ProjectStart,
        duration: None,
        explicit_end: None,
        is_milestone: false,
        color: None,
        progress: None,
    });
    Ok(idx)
}

fn parse_ref_start_or_end(
    expr: &str,
    tasks: &[TaskEntry],
    task_map: &HashMap<String, usize>,
) -> Option<StartSpec> {
    let cleaned = expr.trim();
    let lower = cleaned.to_ascii_lowercase();

    // Check `[D] days after [Task]'s end` / `[Task]'s start`
    if let Some((ref_name, after_ref)) = extract_bracket_task(cleaned) {
        let target_key = task_map
            .get(&ref_name)
            .map(|&idx| tasks[idx].name.clone())
            .unwrap_or(ref_name);
        let tail_lower = after_ref.to_ascii_lowercase();
        if tail_lower.contains("start") {
            return Some(StartSpec::AtStart(target_key, 0.0));
        }
        return Some(StartSpec::AfterEnd(target_key, 0.0));
    }

    // Check `N days after [Task]'s end`
    if let Some(after_pos) = lower.find(" after ") {
        let dur_part = &cleaned[..after_pos];
        let ref_part = cleaned[after_pos + " after ".len()..].trim();
        let offset = parse_duration_phrase(dur_part).unwrap_or(0.0);
        if let Some((ref_name, after_ref)) = extract_bracket_task(ref_part) {
            let target_key = task_map
                .get(&ref_name)
                .map(|&idx| tasks[idx].name.clone())
                .unwrap_or(ref_name);
            if after_ref.to_ascii_lowercase().contains("start") {
                return Some(StartSpec::AtStart(target_key, offset));
            }
            return Some(StartSpec::AfterEnd(target_key, offset));
        }
    }

    None
}

fn apply_task_clause(
    clause: &str,
    task_idx: usize,
    tasks: &mut [TaskEntry],
    task_map: &HashMap<String, usize>,
    line_no: usize,
) -> Result<bool> {
    let c = strip_resource_spec(clause);
    let trimmed = c.trim();
    if trimmed.is_empty() {
        return Ok(true);
    }

    // `lasts N days` / `requires N days`
    if let Some(rest) = strip_kw_ci(trimmed, "lasts").or_else(|| strip_kw_ci(trimmed, "requires")) {
        let dur = parse_duration_phrase(rest).ok_or_else(|| {
            syntax_err(
                line_no,
                format!("invalid Gantt duration `{rest}`"),
                "use a duration like `5 days`, `2 weeks`, or `12 hours`",
            )
        })?;
        tasks[task_idx].duration = Some(dur);
        return Ok(true);
    }

    // `starts ...`
    if let Some(rest) = strip_kw_ci(trimmed, "starts") {
        let r = strip_kw_ci(rest, "on")
            .or_else(|| strip_kw_ci(rest, "at"))
            .or_else(|| strip_kw_ci(rest, "the"))
            .unwrap_or(rest);
        if let Some(ts) = parse_puml_date(r) {
            tasks[task_idx].start = StartSpec::Timestamp(ts);
            return Ok(true);
        }
        if let Some(spec) = parse_ref_start_or_end(r, tasks, task_map) {
            charge_edges_diagram("plantuml", Some(line_no), 1, "PlantUML gantt dependency")?;
            tasks[task_idx].start = spec;
            return Ok(true);
        }
        return Err(syntax_err(
            line_no,
            format!("invalid Gantt start clause `{trimmed}`"),
            "use `starts 2026-01-05` or `starts at [Other Task]'s end`",
        ));
    }

    // `ends ...`
    if let Some(rest) = strip_kw_ci(trimmed, "ends") {
        let r = strip_kw_ci(rest, "on")
            .or_else(|| strip_kw_ci(rest, "at"))
            .or_else(|| strip_kw_ci(rest, "the"))
            .unwrap_or(rest);
        if let Some(ts) = parse_puml_date(r) {
            tasks[task_idx].explicit_end = Some(ts);
            return Ok(true);
        }
        return Ok(true);
    }

    // `happens ...` (milestone)
    if let Some(rest) = strip_kw_ci(trimmed, "happens") {
        tasks[task_idx].is_milestone = true;
        let r = strip_kw_ci(rest, "on")
            .or_else(|| strip_kw_ci(rest, "at"))
            .or_else(|| strip_kw_ci(rest, "the"))
            .unwrap_or(rest);
        if let Some(ts) = parse_puml_date(r) {
            tasks[task_idx].start = StartSpec::Timestamp(ts);
            return Ok(true);
        }
        if let Some(spec) = parse_ref_start_or_end(r, tasks, task_map) {
            charge_edges_diagram("plantuml", Some(line_no), 1, "PlantUML gantt dependency")?;
            tasks[task_idx].start = spec;
            return Ok(true);
        }
        return Err(syntax_err(
            line_no,
            format!("invalid milestone `happens` clause `{trimmed}`"),
            "use `happens 2026-01-15` or `happens at [Task]'s end`",
        ));
    }

    // `is colored in ...` / `is N% complete` / `is completed`
    if let Some(rest) = strip_kw_ci(trimmed, "is").or_else(|| strip_kw_ci(trimmed, "are")) {
        if let Some(after_colored) = strip_kw_ci(rest, "colored") {
            let color_tok = strip_kw_ci(after_colored, "in").unwrap_or(after_colored);
            if let Some(col) = parse_puml_color(color_tok) {
                tasks[task_idx].color = Some(col);
            }
            return Ok(true);
        }
        let lower = rest.to_ascii_lowercase();
        if let Some(pct_pos) = rest.find('%')
            && let Ok(pct) = rest[..pct_pos].trim().parse::<f32>()
            && pct.is_finite()
        {
            tasks[task_idx].progress = Some((pct / 100.0).clamp(0.0, 1.0));
            return Ok(true);
        }
        if lower.contains("completed") || lower == "done" {
            tasks[task_idx].progress = Some(1.0);
            return Ok(true);
        }
    }

    // `on {Resource}` only clause
    Ok(strip_kw_ci(trimmed, "on").is_some_and(|r| r.trim().is_empty()))
}

fn resolve_task(
    idx: usize,
    tasks: &[TaskEntry],
    task_map: &HashMap<String, usize>,
    project_start: f64,
    calendar: &GanttCalendar,
    state: &mut [u8],
    resolved: &mut [Option<(f64, f64)>],
) -> Result<(f64, f64)> {
    if let Some(span) = resolved[idx] {
        return Ok(span);
    }
    if state[idx] == 1 {
        return Err(syntax_err(
            tasks[idx].line_no,
            format!(
                "cyclic Gantt dependency involving task `{}`",
                tasks[idx].name
            ),
            "break the dependency cycle between Gantt tasks",
        ));
    }
    state[idx] = 1;
    let task = &tasks[idx];

    let raw_start = match &task.start {
        StartSpec::ProjectStart => project_start,
        StartSpec::Timestamp(ts) => *ts,
        StartSpec::AfterEnd(dep_name, offset) => {
            let Some(&dep_idx) = task_map.get(dep_name) else {
                return Err(syntax_err(
                    task.line_no,
                    format!("unknown predecessor task `[{dep_name}]`"),
                    "declare the referenced task before depending on it",
                ));
            };
            let (_, dep_end) = resolve_task(
                dep_idx,
                tasks,
                task_map,
                project_start,
                calendar,
                state,
                resolved,
            )?;
            dep_end + *offset
        }
        StartSpec::AtStart(dep_name, offset) => {
            let Some(&dep_idx) = task_map.get(dep_name) else {
                return Err(syntax_err(
                    task.line_no,
                    format!("unknown referenced task `[{dep_name}]`"),
                    "declare the referenced task before referencing its start",
                ));
            };
            let (dep_start, _) = resolve_task(
                dep_idx,
                tasks,
                task_map,
                project_start,
                calendar,
                state,
                resolved,
            )?;
            dep_start + *offset
        }
    };

    let start = calendar.snap_start(raw_start);
    let end = if task.is_milestone {
        start
    } else if let Some(exp_end) = task.explicit_end {
        if exp_end < start {
            return Err(syntax_err(
                task.line_no,
                format!("Gantt task `{}` ends before it starts", task.name),
                "ensure the end date is on or after the start date",
            ));
        }
        exp_end
    } else {
        let dur = task.duration.unwrap_or(DEFAULT_DAY_SECONDS);
        calendar.advance_duration(start, dur)
    };

    state[idx] = 2;
    resolved[idx] = Some((start, end));
    Ok((start, end))
}

/// Parses PlantUML `@startgantt` lines into a resolved [`ParsedPumlGantt`].
pub(crate) fn parse(lines: &[SourceLine]) -> Result<ParsedPumlGantt> {
    let mut project_start = parse_puml_date("2026-01-01").unwrap();
    let mut calendar = GanttCalendar::default();
    let mut tick_interval: Option<f64> = None;
    let mut today: Option<f64> = None;
    let mut current_section: Option<String> = None;

    let mut tasks: Vec<TaskEntry> = Vec::new();
    let mut task_map: HashMap<String, usize> = HashMap::new();
    let mut last_task_idx: Option<usize> = None;

    for sl in lines {
        let text = sl.text.trim();
        if text.is_empty() {
            continue;
        }
        let norm_ws = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let lower = norm_ws.to_ascii_lowercase();

        // Section divider `-- Phase 1 --` or `== Phase 1 ==`
        if ((text.starts_with("--") && text.ends_with("--"))
            || (text.starts_with("==") && text.ends_with("==")))
            && text.len() > 4
        {
            let sec = text.trim_matches(['-', '=', ' ']).trim();
            if !sec.is_empty() {
                check_nesting_diagram("plantuml", Some(sl.line_no), 1, "PlantUML gantt section")?;
                current_section = Some(normalize_puml_label(sec));
            } else {
                current_section = None;
            }
            continue;
        }

        // `Project starts ...`
        if let Some(after_proj) = strip_kw_ci(&norm_ws, "project")
            && let Some(after_starts) = strip_kw_ci(after_proj, "starts")
        {
            let r = strip_kw_ci(after_starts, "the")
                .or_else(|| strip_kw_ci(after_starts, "on"))
                .unwrap_or(after_starts);
            let ts = parse_puml_date(r).ok_or_else(|| {
                syntax_err(
                    sl.line_no,
                    format!("invalid `Project starts` date `{r}`"),
                    "use `Project starts 2026-01-05`",
                )
            })?;
            project_start = ts;
            continue;
        }

        // `printscale daily | weekly | monthly | quarterly | yearly`
        if let Some(rest) = strip_kw_ci(&norm_ws, "printscale") {
            let scale_tok = rest
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            tick_interval = match scale_tok.as_str() {
                "daily" | "day" => Some(DEFAULT_DAY_SECONDS),
                "weekly" | "week" => Some(DEFAULT_DAY_SECONDS * 7.0),
                "monthly" | "month" => Some(DEFAULT_DAY_SECONDS * 30.0),
                "quarterly" => Some(DEFAULT_DAY_SECONDS * 90.0),
                "yearly" | "year" => Some(DEFAULT_DAY_SECONDS * 365.0),
                _ => tick_interval,
            };
            continue;
        }

        // `today is YYYY-MM-DD`
        if let Some(rest) = strip_kw_ci(&norm_ws, "today") {
            let r = strip_kw_ci(rest, "is").unwrap_or(rest);
            if let Some(ts) = parse_puml_date(r) {
                today = Some(ts);
            }
            continue;
        }

        // `saturday are closed` / `weekends are closed` / `YYYY-MM-DD is closed`
        if lower.ends_with(" closed") || lower.ends_with(" open") {
            let is_closed = lower.ends_with(" closed");
            let head = lower
                .trim_end_matches("closed")
                .trim_end_matches("open")
                .trim();
            let head = head.trim_end_matches("are").trim_end_matches("is").trim();
            if head == "weekend" || head == "weekends" {
                calendar.excluded_weekdays[0] = is_closed;
                calendar.excluded_weekdays[6] = is_closed;
                continue;
            }
            if let Some(wd) = parse_weekday(head) {
                if is_closed {
                    calendar.excluded_weekdays[wd] = true;
                } else {
                    calendar.included_weekdays[wd] = true;
                }
                continue;
            }
            if let Some((a, b)) = head.split_once(" to ")
                && let (Some(d1), Some(d2)) = (parse_puml_date(a), parse_puml_date(b))
            {
                let mut d = (d1 / DEFAULT_DAY_SECONDS).floor() as i64;
                let end_d = (d2 / DEFAULT_DAY_SECONDS).floor() as i64;
                while d <= end_d {
                    if is_closed {
                        calendar.excluded_dates.insert(d);
                    } else {
                        calendar.included_dates.insert(d);
                    }
                    d += 1;
                }
                continue;
            }
            if let Some(ts) = parse_puml_date(head) {
                let d = (ts / DEFAULT_DAY_SECONDS).floor() as i64;
                if is_closed {
                    calendar.excluded_dates.insert(d);
                } else {
                    calendar.included_dates.insert(d);
                }
                continue;
            }
            // Ignore `YYYY-MM-DD is colored in ...` etc.
            continue;
        }

        // Harmless directives like `hide footbox`, `language en`, `scale 1.5`
        if lower.starts_with("hide ")
            || lower.starts_with("show ")
            || lower.starts_with("language ")
            || lower.starts_with("scale ")
        {
            continue;
        }

        // Dependency arrow `[A] -> [B]` or `[A] --> [B]`
        if text.starts_with('[')
            && (text.contains("->") || text.contains("-->"))
            && let Some((lhs_name, after_lhs)) = extract_bracket_task(text)
            && let Some(arrow_rest) = after_lhs
                .strip_prefix("-->")
                .or_else(|| after_lhs.strip_prefix("->"))
            && let Some((rhs_name, _)) = extract_bracket_task(arrow_rest)
        {
            let lhs_idx = ensure_task(
                &mut tasks,
                &mut task_map,
                &lhs_name,
                &current_section,
                sl.line_no,
            )?;
            let rhs_idx = ensure_task(
                &mut tasks,
                &mut task_map,
                &rhs_name,
                &current_section,
                sl.line_no,
            )?;
            charge_edges_diagram("plantuml", Some(sl.line_no), 1, "PlantUML gantt dependency")?;
            let pred_name = tasks[lhs_idx].name.clone();
            tasks[rhs_idx].start = StartSpec::AfterEnd(pred_name, 0.0);
            last_task_idx = Some(rhs_idx);
            continue;
        }

        // `then [Task] ...`
        let (is_then, stmt_body) = if let Some(rest) = strip_kw_ci(text, "then") {
            (true, rest)
        } else {
            (false, text)
        };

        // Task line starting with `[Task Name]`
        if let Some((task_name, mut rem)) = extract_bracket_task(stmt_body) {
            let mut alias_opt: Option<String> = None;
            if let Some(after_as) = strip_kw_ci(rem, "as") {
                if let Some((al, rest_after_al)) = extract_bracket_task(after_as) {
                    alias_opt = Some(al);
                    rem = rest_after_al;
                } else {
                    let mut parts = after_as.splitn(2, char::is_whitespace);
                    let al = parts.next().unwrap_or("").trim();
                    if !al.is_empty() {
                        alias_opt = Some(al.to_string());
                        rem = parts.next().unwrap_or("").trim();
                    }
                }
            }

            let idx = ensure_task(
                &mut tasks,
                &mut task_map,
                &task_name,
                &current_section,
                sl.line_no,
            )?;
            if let Some(al) = alias_opt {
                task_map.entry(al).or_insert(idx);
            }
            if is_then
                && let Some(prev) = last_task_idx
                && prev != idx
            {
                charge_edges_diagram("plantuml", Some(sl.line_no), 1, "PlantUML gantt dependency")?;
                let prev_name = tasks[prev].name.clone();
                tasks[idx].start = StartSpec::AfterEnd(prev_name, 0.0);
            }

            for clause in split_and_clauses(rem) {
                if !apply_task_clause(clause, idx, &mut tasks, &task_map, sl.line_no)? {
                    return Err(syntax_err(
                        sl.line_no,
                        format!("unrecognized PlantUML Gantt task clause `{clause}`"),
                        "supported clauses: `lasts N days`, `starts YYYY-MM-DD`, `starts at [Task]'s end`, `happens YYYY-MM-DD`, `is colored in #hex`, `is N% complete`",
                    ));
                }
            }
            last_task_idx = Some(idx);
            continue;
        }

        // Date highlight lines e.g. `2026-01-10 is colored in Salmon`
        if let Some((tok, _)) = norm_ws.split_once(char::is_whitespace)
            && parse_puml_date(tok).is_some()
        {
            continue;
        }

        return Err(syntax_err(
            sl.line_no,
            format!("unrecognized PlantUML Gantt statement `{text}`"),
            "use `[Task Name] lasts N days`, `Project starts YYYY-MM-DD`, or `[A] -> [B]`",
        ));
    }

    if tasks.is_empty() {
        return Err(syntax_err(
            lines.first().map_or(1, |l| l.line_no),
            "PlantUML Gantt diagram has no tasks",
            "add at least one task such as `[Design] lasts 5 days`",
        ));
    }

    let mut state = vec![0u8; tasks.len()];
    let mut resolved = vec![None; tasks.len()];
    for i in 0..tasks.len() {
        resolve_task(
            i,
            &tasks,
            &task_map,
            project_start,
            &calendar,
            &mut state,
            &mut resolved,
        )?;
    }

    let spans = resolved.into_iter().flatten().collect();
    Ok(ParsedPumlGantt {
        project_start,
        calendar,
        tick_interval,
        today,
        tasks,
        resolved: spans,
    })
}

fn to_gray(c: Color) -> Color {
    if c.is_transparent() || c.is_zero() {
        return c;
    }
    let y = (0.299 * c.r as f32 + 0.587 * c.g as f32 + 0.114 * c.b as f32)
        .round()
        .clamp(0.0, 255.0) as u8;
    Color::from((y, y, y, c.a))
}

pub(crate) fn render(
    chart: &PlantUmlChart,
    theme_name: &str,
    prep: &Preprocessed,
) -> Result<(Canvas, f32, f32)> {
    let parsed = parse(&prep.lines)?;
    let _ = parsed.project_start;

    let (min_ts, max_ts) = parsed
        .resolved
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &(s, e)| {
            (lo.min(s), hi.max(e))
        });

    let monochrome = prep.skinparam.monochrome == Some(true);
    let (eff_theme, _) = chart.resolve_theme_and_palette(theme_name, &prep.skinparam);

    let gantt_tasks: Vec<GanttTask> = parsed
        .tasks
        .into_iter()
        .zip(parsed.resolved)
        .map(|(t, (start, end))| {
            let color = t.color.map(|c| if monochrome { to_gray(c) } else { c });
            GanttTask {
                name: t.name,
                start,
                end,
                row: None,
                category: t.section,
                progress: t.progress,
                color,
            }
        })
        .collect();

    let default_height = (gantt_tasks.len().max(1) as f32 * 36.0 + 130.0).clamp(240.0, 1200.0);
    let mut gantt = GanttChart::new_with_resolved_theme(gantt_tasks, eff_theme.clone());

    if let Some(interval) = parsed.tick_interval {
        gantt.tick_interval = Some(interval);
    }
    if parsed.calendar.has_excludes() {
        gantt.excluded_ranges = parsed.calendar.excluded_ranges(min_ts, max_ts);
    }
    if let Some(ts) = parsed.today {
        gantt.now = Some(ts);
    }

    // Apply PlantUmlChart & skinparam base options onto GanttChart.
    gantt.width = if chart.base.width > 0.0 {
        chart.base.width
    } else {
        680.0
    };
    gantt.height = if chart.base.height > 0.0 {
        chart.base.height
    } else {
        default_height
    };
    gantt.x = chart.base.x;
    gantt.y = chart.base.y;
    gantt.margin = chart.base.margin;
    gantt.compact = chart.base.compact;
    gantt.text_as_paths = chart.base.text_as_paths;
    gantt.copy_frame_modifiers_from(&chart.base);
    if chart.base.tooltip.show {
        gantt.tooltip.show = true;
        gantt.tooltip.title_only = true;
    }

    gantt.font_family = chart.base.resolved_font_family(&eff_theme);
    if chart.has_custom_background() {
        gantt.background_color = chart.base.background_color;
    }

    let orig_theme = chart.base.frame.init_theme();
    let custom_title_color = (!chart.base.title.font.color.is_zero()
        && !chart.base.title.font.color.is_transparent()
        && chart.base.title.font.color != orig_theme.title.font.color)
        .then_some(chart.base.title.font.color);
    let custom_sub_title_color = (!chart.base.sub_title.font.color.is_zero()
        && !chart.base.sub_title.font.color.is_transparent()
        && chart.base.sub_title.font.color != orig_theme.sub_title.font.color)
        .then_some(chart.base.sub_title.font.color);

    if !chart.base.title.text.is_empty() {
        gantt.title = chart.base.title.clone();
        gantt.title.font.color = custom_title_color.unwrap_or(eff_theme.title.font.color);
    } else if let Some(ref t) = prep.title
        && !t.is_empty()
    {
        gantt.title.text = t.clone();
        if let Some(c) = custom_title_color {
            gantt.title.font.color = c;
        }
    }
    if let Some(tfs) = prep.skinparam.title_font_size
        && chart.base.title.font.size <= 0.0
    {
        gantt.title.font.size = tfs;
    }
    if let Some(dfs) = prep.skinparam.default_font_size {
        gantt.x_axis.font.size = dfs;
        for ax in &mut gantt.y_axis_configs {
            ax.font.size = dfs;
        }
    }
    if !chart.base.sub_title.text.is_empty() {
        gantt.sub_title = chart.base.sub_title.clone();
        gantt.sub_title.font.color =
            custom_sub_title_color.unwrap_or(eff_theme.sub_title.font.color);
    }
    if !chart.base.texts.is_empty() {
        gantt.texts = chart.base.texts.clone();
    }

    if !gantt.background_color.is_transparent() {
        let bg = resolve_bg_polarity(
            &eff_theme,
            gantt.background_color,
            chart.has_custom_background() || prep.skinparam.background_color.is_some(),
            DEFAULT_DARK_BACKDROP,
        )
        .0;
        if custom_title_color.is_none() {
            gantt.title.font.color = ensure_readable_text(bg, eff_theme.title.font.color);
        }
        if custom_sub_title_color.is_none() {
            gantt.sub_title.font.color = ensure_readable_text(bg, eff_theme.sub_title.font.color);
        }
        gantt.legend.font.color = ensure_readable_text(bg, eff_theme.legend.font.color);
        gantt.x_axis.font.color = ensure_readable_text(bg, eff_theme.x_axis.font.color);
        for ax in &mut gantt.y_axis_configs {
            ax.font.color = ensure_readable_text(bg, eff_theme.y_axis.font.color);
        }
    }
    if monochrome {
        gantt.background_color = to_gray(gantt.background_color);
        gantt.series.colors = gantt.series.colors.iter().map(|&c| to_gray(c)).collect();
        gantt.title.font.color = to_gray(gantt.title.font.color);
        gantt.x_axis.stroke_color = to_gray(gantt.x_axis.stroke_color);
        gantt.grid.stroke_color = to_gray(gantt.grid.stroke_color);
    }

    if gantt.legend.category == LegendCategory::Normal {
        gantt.legend.category = LegendCategory::RoundRect;
    }
    let (w, h) = (gantt.width, gantt.height);
    Ok((gantt.canvas()?, w, h))
}
