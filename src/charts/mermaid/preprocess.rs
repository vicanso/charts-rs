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

//! Source preprocessing: BOM/newline normalization, YAML frontmatter,
//! `%%{init:...}%%` directives, `%%` comment stripping with line tracking,
//! and first-line diagram type dispatch.

use super::super::error::{Error, Result};
use super::super::theme::{THEME_DARK, THEME_LIGHT, THEME_WALDEN};
use super::style::{StyleProps, parse_style_props, unquote_text};

pub(crate) use super::super::layout::LayoutDirection as Direction;

/// Detected Mermaid diagram type and header metadata.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DiagramKind {
    Flowchart(Direction),
    Sequence,
    State,
    Class,
    Er,
    Mindmap,
    Quadrant,
    Radar,
    Treemap,
    Pie {
        show_data: bool,
        inline_title: Option<String>,
    },
    Gantt,
    Sankey,
    Timeline,
    Packet,
    Kanban,
    GitGraph,
    Block,
    Architecture,
    Journey,
    Requirement,
    XyChart {
        horizontal: bool,
    },
    #[cfg(feature = "c4")]
    C4,
}

/// One non-empty preprocessed logical statement line with its 1-based source line number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SourceLine {
    pub(crate) line_no: usize,
    pub(crate) indent: usize,
    pub(crate) text: String,
}

fn leading_indent(s: &str) -> usize {
    let mut n = 0;
    for b in s.bytes() {
        match b {
            b' ' => n += 1,
            b'\t' => n += 4,
            _ => break,
        }
    }
    n
}

/// Edge routing curve style for flowcharts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EdgeCurve {
    /// Smooth Catmull-Rom cubic Bézier curve (`basis`, `smooth`, `cardinal`,
    /// `monotoneX`, `monotoneY`).
    Smooth,
    /// Straight polyline segments through waypoints.
    Linear,
    /// Orthogonal step segments between waypoints (default flowchart routing
    /// when `flowchart.curve` is unset or `step`).
    Step,
}

/// High-frequency configuration options parsed from YAML frontmatter (`config:`)
/// or `%%{init: {...}}%%` directives.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct MermaidInitConfig {
    pub(crate) font_family: Option<String>,
    pub(crate) font_size: Option<f32>,
    pub(crate) flowchart_curve: Option<EdgeCurve>,
    pub(crate) flowchart_node_spacing: Option<f32>,
    pub(crate) flowchart_rank_spacing: Option<f32>,
    pub(crate) sequence_mirror_actors: Option<bool>,
    pub(crate) sequence_show_numbers: Option<bool>,
    pub(crate) xychart_show_legend: Option<bool>,
    pub(crate) look: Option<String>,
    pub(crate) hand_drawn_seed: Option<u64>,
    pub(crate) theme_is_base: bool,
    pub(crate) theme_variables: std::collections::BTreeMap<String, String>,
}

/// Result of preprocessing a raw Mermaid document.
#[derive(Clone, Debug)]
pub(crate) struct Preprocessed {
    pub(crate) kind: DiagramKind,
    pub(crate) title: Option<String>,
    pub(crate) acc_title: Option<String>,
    pub(crate) acc_descr: Option<String>,
    pub(crate) init_theme: Option<String>,
    pub(crate) init_config: MermaidInitConfig,
    pub(crate) lines: Vec<SourceLine>,
}

fn unquote_yaml(raw: &str) -> String {
    let s = raw.trim();
    if s.len() >= 2
        && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')))
    {
        s[1..s.len() - 1].to_string()
    } else {
        s.to_string()
    }
}

fn map_mermaid_theme(name: &str) -> Option<String> {
    match name.trim().to_ascii_lowercase().as_str() {
        "dark" => Some(THEME_DARK.to_string()),
        "forest" => Some(THEME_WALDEN.to_string()),
        "default" | "base" | "neutral" => Some(THEME_LIGHT.to_string()),
        _ => None,
    }
}

/// Converts single-quoted JSON-like directive strings into valid JSON so
/// `serde_json` can parse directives such as `{'theme': 'dark'}`.
fn normalize_directive_json(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let chars: Vec<char> = raw.chars().collect();
    let mut i = 0;
    let mut in_double = false;
    let mut in_single = false;
    while i < chars.len() {
        let ch = chars[i];
        if in_double {
            out.push(ch);
            if ch == '\\' && i + 1 < chars.len() {
                i += 1;
                out.push(chars[i]);
            } else if ch == '"' {
                in_double = false;
            }
            i += 1;
            continue;
        }
        if in_single {
            if ch == '\\' && i + 1 < chars.len() {
                let next = chars[i + 1];
                if next == '\'' {
                    out.push('\'');
                } else {
                    out.push('\\');
                    out.push(next);
                }
                i += 2;
                continue;
            }
            if ch == '\'' {
                in_single = false;
                out.push('"');
            } else if ch == '"' {
                out.push_str("\\\"");
            } else {
                out.push(ch);
            }
            i += 1;
            continue;
        }
        match ch {
            '"' => {
                in_double = true;
                out.push('"');
            }
            '\'' => {
                in_single = true;
                out.push('"');
            }
            ',' => {
                // Drop trailing commas before `}` or `]`.
                let mut j = i + 1;
                while j < chars.len() && chars[j].is_whitespace() {
                    j += 1;
                }
                if j < chars.len() && (chars[j] == '}' || chars[j] == ']') {
                    // skip trailing comma
                } else {
                    out.push(',');
                }
            }
            _ => out.push(ch),
        }
        i += 1;
    }
    out
}

fn parse_edge_curve(raw: &str) -> Option<EdgeCurve> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "basis" | "smooth" | "cardinal" | "monotonex" | "monotoney" => Some(EdgeCurve::Smooth),
        "linear" => Some(EdgeCurve::Linear),
        "step" | "stepbefore" | "stepafter" => Some(EdgeCurve::Step),
        _ => None,
    }
}

fn parse_config_f32(raw: &str) -> Option<f32> {
    let cleaned = raw.trim().trim_end_matches("px").trim();
    cleaned
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite() && *v > 0.0)
}

fn parse_config_bool(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

fn json_f32(v: &serde_json::Value) -> Option<f32> {
    v.as_f64()
        .map(|n| n as f32)
        .filter(|n| n.is_finite() && *n > 0.0)
        .or_else(|| v.as_str().and_then(parse_config_f32))
}

fn apply_config_kv(section: Option<&str>, key: &str, raw_val: &str, cfg: &mut MermaidInitConfig) {
    let val = unquote_yaml(raw_val);
    let k = key.trim().to_ascii_lowercase();
    match section {
        None | Some("themevariables") => match k.as_str() {
            "fontfamily" if !val.is_empty() => cfg.font_family = Some(val),
            "fontsize" => {
                if let Some(fs) = parse_config_f32(&val) {
                    cfg.font_size = Some(fs.clamp(6.0, 72.0));
                }
            }
            "look" => {
                let cleaned = val.trim();
                if !cleaned.is_empty() {
                    cfg.look = Some(cleaned.to_string());
                }
            }
            "handdrawnseed" => {
                if let Ok(seed) = val.trim().parse::<u64>() {
                    cfg.hand_drawn_seed = Some(seed);
                }
            }
            _ => {}
        },
        Some("flowchart") => match k.as_str() {
            "curve" => {
                if let Some(c) = parse_edge_curve(&val) {
                    cfg.flowchart_curve = Some(c);
                }
            }
            "nodespacing" => {
                if let Some(v) = parse_config_f32(&val) {
                    cfg.flowchart_node_spacing = Some(v);
                }
            }
            "rankspacing" => {
                if let Some(v) = parse_config_f32(&val) {
                    cfg.flowchart_rank_spacing = Some(v);
                }
            }
            _ => {}
        },
        Some("sequence") => match k.as_str() {
            "mirroractors" => {
                if let Some(b) = parse_config_bool(&val) {
                    cfg.sequence_mirror_actors = Some(b);
                }
            }
            "showsequencenumbers" => {
                if let Some(b) = parse_config_bool(&val) {
                    cfg.sequence_show_numbers = Some(b);
                }
            }
            _ => {}
        },
        Some("xychart") => {
            if k == "showlegend"
                && let Some(b) = parse_config_bool(&val)
            {
                cfg.xychart_show_legend = Some(b);
            }
        }
        _ => {}
    }
}

fn parse_directive(
    body: &str,
    init_theme: &mut Option<String>,
    init_config: &mut MermaidInitConfig,
) {
    let trimmed = body.trim();
    // Accept `{init: {...}}`, `init: {...}`, or `{ "theme": ... }`.
    let inner = trimmed
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .map(str::trim)
        .unwrap_or(trimmed);
    let json_text = if let Some((k, rest)) = inner.split_once(':') {
        let key = unquote_yaml(k);
        if key.eq_ignore_ascii_case("init") {
            rest.trim()
        } else {
            trimmed
        }
    } else {
        trimmed
    };
    let normalized = normalize_directive_json(json_text);
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&normalized) else {
        return;
    };
    let root = val.get("init").unwrap_or(&val);

    if let Some(theme_name) = root.get("theme").and_then(|v| v.as_str()) {
        init_config.theme_is_base = theme_name.trim().eq_ignore_ascii_case("base");
        if let Some(mapped) = map_mermaid_theme(theme_name) {
            *init_theme = Some(mapped);
        }
    }

    if let Some(tv) = root.get("themeVariables").and_then(|v| v.as_object()) {
        for (k, v) in tv {
            let val = match v {
                serde_json::Value::String(s) => s.trim().to_string(),
                serde_json::Value::Bool(b) => b.to_string(),
                serde_json::Value::Number(n) => n.to_string(),
                _ => continue,
            };
            if !val.is_empty() {
                init_config.theme_variables.insert(k.clone(), val);
            }
        }
    }

    if let Some(ff) = root
        .get("fontFamily")
        .or_else(|| {
            root.get("themeVariables")
                .and_then(|tv| tv.get("fontFamily"))
        })
        .and_then(|v| v.as_str())
        && !ff.trim().is_empty()
    {
        init_config.font_family = Some(ff.trim().to_string());
    }
    if let Some(fs) = root
        .get("fontSize")
        .or_else(|| root.get("themeVariables").and_then(|tv| tv.get("fontSize")))
        .and_then(json_f32)
    {
        init_config.font_size = Some(fs.clamp(6.0, 72.0));
    }
    if let Some(look) = root.get("look").and_then(|v| v.as_str())
        && !look.trim().is_empty()
    {
        init_config.look = Some(look.trim().to_string());
    }
    if let Some(seed) = root.get("handDrawnSeed").and_then(|v| {
        v.as_u64()
            .or_else(|| v.as_i64().filter(|&n| n >= 0).map(|n| n as u64))
    }) {
        init_config.hand_drawn_seed = Some(seed);
    }

    if let Some(fc) = root.get("flowchart").and_then(|v| v.as_object()) {
        if let Some(c) = fc
            .get("curve")
            .and_then(|v| v.as_str())
            .and_then(parse_edge_curve)
        {
            init_config.flowchart_curve = Some(c);
        }
        if let Some(ns) = fc.get("nodeSpacing").and_then(json_f32) {
            init_config.flowchart_node_spacing = Some(ns);
        }
        if let Some(rs) = fc.get("rankSpacing").and_then(json_f32) {
            init_config.flowchart_rank_spacing = Some(rs);
        }
    }

    if let Some(seq) = root.get("sequence").and_then(|v| v.as_object()) {
        if let Some(b) = seq.get("mirrorActors").and_then(|v| v.as_bool()) {
            init_config.sequence_mirror_actors = Some(b);
        }
        if let Some(b) = seq.get("showSequenceNumbers").and_then(|v| v.as_bool()) {
            init_config.sequence_show_numbers = Some(b);
        }
    }

    if let Some(xy) = root
        .get("xyChart")
        .or_else(|| root.get("xychart"))
        .and_then(|v| v.as_object())
        && let Some(b) = xy.get("showLegend").and_then(|v| v.as_bool())
    {
        init_config.xychart_show_legend = Some(b);
    }
}

/// Tracks whether scanning `s` toggles `in_md` (inside a `` "`...`" ``
/// Mermaid Markdown string). Returns the updated `in_md` state at end-of-line.
fn scan_markdown_string_state(s: &str, mut in_md: bool) -> bool {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if !in_md {
            if bytes[i] == b'"' && i + 1 < bytes.len() && bytes[i + 1] == b'`' {
                in_md = true;
                i += 2;
                continue;
            }
        } else if bytes[i] == b'`' && i + 1 < bytes.len() && bytes[i + 1] == b'"' {
            in_md = false;
            i += 2;
            continue;
        }
        i += 1;
    }
    in_md
}

/// Finds `%%` outside double-quoted strings, returning the byte offset if present.
fn find_comment_start(line: &str) -> Option<usize> {
    let mut in_quotes = false;
    let mut escaped = false;
    for (i, ch) in line.char_indices() {
        if in_quotes {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_quotes = false;
            }
            continue;
        }
        if ch == '"' {
            in_quotes = true;
            continue;
        }
        if ch == '%' && line[i..].starts_with("%%") {
            return Some(i);
        }
    }
    None
}

pub(crate) fn preprocess(raw: &str) -> Result<Preprocessed> {
    let cleaned = raw
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");

    let raw_lines: Vec<(usize, &str)> = cleaned
        .split('\n')
        .enumerate()
        .map(|(i, s)| (i + 1, s))
        .collect();

    let mut idx = 0;
    while idx < raw_lines.len() && raw_lines[idx].1.trim().is_empty() {
        idx += 1;
    }

    let mut fm_title: Option<String> = None;
    let mut init_theme: Option<String> = None;
    let mut init_config = MermaidInitConfig::default();

    // Optional YAML frontmatter at the very top (`--- ... ---`).
    if idx < raw_lines.len() && raw_lines[idx].1.trim() == "---" {
        let start_line = raw_lines[idx].0;
        idx += 1;
        let mut closed = false;
        let mut in_config = false;
        let mut sub_section: Option<(String, usize)> = None;
        while idx < raw_lines.len() {
            let line = raw_lines[idx].1;
            let trimmed = line.trim();
            idx += 1;
            if trimmed == "---" || trimmed == "..." {
                closed = true;
                break;
            }
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let indent = leading_indent(line);
            if indent == 0 {
                in_config = false;
                sub_section = None;
                if let Some((k, v)) = trimmed.split_once(':') {
                    let key = k.trim();
                    let val = v.trim();
                    if key.eq_ignore_ascii_case("title") && !val.is_empty() {
                        fm_title = Some(unquote_yaml(val));
                    } else if key.eq_ignore_ascii_case("config") && val.is_empty() {
                        in_config = true;
                    } else if (key.eq_ignore_ascii_case("look")
                        || key.eq_ignore_ascii_case("handdrawnseed"))
                        && !val.is_empty()
                    {
                        apply_config_kv(None, key, val, &mut init_config);
                    }
                }
            } else if in_config {
                if let Some((_, sec_indent)) = &sub_section
                    && indent <= *sec_indent
                {
                    sub_section = None;
                }
                if let Some((k, v)) = trimmed.split_once(':') {
                    let key = k.trim();
                    let val = v.trim();
                    if val.is_empty() {
                        sub_section = Some((key.to_ascii_lowercase(), indent));
                    } else if let Some((sec_name, _)) = &sub_section {
                        if sec_name == "themevariables" {
                            let cleaned = unquote_yaml(val);
                            if !cleaned.is_empty() {
                                init_config
                                    .theme_variables
                                    .insert(key.trim().to_string(), cleaned);
                            }
                        }
                        apply_config_kv(Some(sec_name.as_str()), key, val, &mut init_config);
                    } else if key.eq_ignore_ascii_case("theme") {
                        let cleaned = unquote_yaml(val);
                        init_config.theme_is_base = cleaned.trim().eq_ignore_ascii_case("base");
                        if let Some(mapped) = map_mermaid_theme(&cleaned) {
                            init_theme = Some(mapped);
                        }
                    } else {
                        apply_config_kv(None, key, val, &mut init_config);
                    }
                }
            }
        }
        if !closed {
            return Err(Error::Mermaid {
                line: Some(start_line),
                message: "unclosed YAML frontmatter (`---`)".to_string(),
            });
        }
    }

    // Collect logical non-empty lines while extracting `%%{...}%%` directives,
    // stripping `%%` comments, and joining multiline `` "`...`" `` Markdown strings.
    let mut lines: Vec<SourceLine> = Vec::new();
    let mut in_directive = false;
    let mut directive_start_line = 0;
    let mut directive_buf = String::new();
    let mut in_md_string = false;
    let mut md_start_line = 0;
    let mut md_indent = 0;
    let mut md_buf = String::new();

    while idx < raw_lines.len() {
        let (line_no, mut slice) = raw_lines[idx];
        idx += 1;

        if in_md_string {
            md_buf.push('\n');
            md_buf.push_str(slice.trim());
            if !scan_markdown_string_state(slice, true) {
                lines.push(SourceLine {
                    line_no: md_start_line,
                    indent: md_indent,
                    text: std::mem::take(&mut md_buf),
                });
                in_md_string = false;
            }
            continue;
        }

        loop {
            if in_directive {
                if let Some(end) = slice.find("}%%") {
                    directive_buf.push_str(&slice[..end]);
                    parse_directive(&directive_buf, &mut init_theme, &mut init_config);
                    directive_buf.clear();
                    in_directive = false;
                    slice = &slice[end + 3..];
                    continue;
                } else {
                    directive_buf.push_str(slice);
                    directive_buf.push('\n');
                    break;
                }
            }

            if let Some(comment_pos) = find_comment_start(slice) {
                let before = slice[..comment_pos].trim();
                let indent = leading_indent(slice);
                let comment = &slice[comment_pos..];
                if let Some(dir_rest) = comment.strip_prefix("%%{") {
                    if !before.is_empty() {
                        lines.push(SourceLine {
                            line_no,
                            indent,
                            text: before.to_string(),
                        });
                    }
                    in_directive = true;
                    directive_start_line = line_no;
                    directive_buf.clear();
                    slice = dir_rest;
                    continue;
                }
                if !before.is_empty() {
                    lines.push(SourceLine {
                        line_no,
                        indent,
                        text: before.to_string(),
                    });
                }
                break;
            }

            let indent = leading_indent(slice);
            let trimmed = slice.trim();
            if !trimmed.is_empty() {
                if scan_markdown_string_state(trimmed, false) {
                    in_md_string = true;
                    md_start_line = line_no;
                    md_indent = indent;
                    md_buf.clear();
                    md_buf.push_str(trimmed);
                } else {
                    lines.push(SourceLine {
                        line_no,
                        indent,
                        text: trimmed.to_string(),
                    });
                }
            }
            break;
        }
    }

    if in_md_string && !md_buf.is_empty() {
        lines.push(SourceLine {
            line_no: md_start_line,
            indent: md_indent,
            text: md_buf,
        });
    }

    if in_directive {
        return Err(Error::Mermaid {
            line: Some(directive_start_line),
            message: "unclosed `%%{...}%%` directive".to_string(),
        });
    }

    let Some(first) = lines.first().cloned() else {
        return Err(Error::Mermaid {
            line: None,
            message: "empty Mermaid diagram".to_string(),
        });
    };

    // Split optional `;` trailing statements on the header line (e.g. `flowchart LR; A-->B`).
    let (header_text, trailing) = match first.text.split_once(';') {
        Some((h, t)) => (h.trim(), Some(t.trim())),
        None => (first.text.as_str(), None),
    };

    let mut raw_body: Vec<SourceLine> = Vec::with_capacity(lines.len());
    if let Some(t) = trailing
        && !t.is_empty()
    {
        raw_body.push(SourceLine {
            line_no: first.line_no,
            indent: 0,
            text: t.to_string(),
        });
    }
    raw_body.extend(lines.into_iter().skip(1));

    // Extract accessibility directives (`accTitle:`, `accDescr:`, `accDescr { ... }`)
    // centrally so every diagram engine inherits SVG `<title>`/`<desc>` support.
    let (body, acc_title, acc_descr) = extract_accessibility(raw_body)?;

    let mut parts = header_text.split_whitespace();
    let keyword = parts.next().unwrap_or_default();

    let kind = match keyword.to_ascii_lowercase().as_str() {
        "flowchart" | "graph" => {
            let dir = match parts.next() {
                Some(tok) => Direction::from_token(tok).ok_or_else(|| Error::Mermaid {
                    line: Some(first.line_no),
                    message: format!(
                        "unknown flowchart direction `{tok}` (expected one of: TB, TD, BT, LR, RL)"
                    ),
                })?,
                None => Direction::TopBottom,
            };
            if let Some(extra) = parts.next() {
                return Err(Error::Mermaid {
                    line: Some(first.line_no),
                    message: format!("unexpected token `{extra}` in flowchart header"),
                });
            }
            DiagramKind::Flowchart(dir)
        }
        "sequencediagram" => DiagramKind::Sequence,
        "statediagram" | "statediagram-v2" => DiagramKind::State,
        "classdiagram" | "classdiagram-v2" => DiagramKind::Class,
        "erdiagram" => DiagramKind::Er,
        "mindmap" => DiagramKind::Mindmap,
        "quadrantchart" => DiagramKind::Quadrant,
        "radar-beta" | "radar" => DiagramKind::Radar,
        "treemap-beta" | "treemap" => DiagramKind::Treemap,
        "pie" => {
            let rest = header_text[keyword.len()..].trim();
            let (show_data, after_show) = if let Some(r) = rest.strip_prefix("showData") {
                if r.is_empty() || r.starts_with(char::is_whitespace) {
                    (true, r.trim())
                } else {
                    (false, rest)
                }
            } else {
                (false, rest)
            };
            let inline_title = if let Some(t) = after_show.strip_prefix("title") {
                if t.is_empty() || t.starts_with(char::is_whitespace) {
                    let t = t.trim();
                    (!t.is_empty()).then(|| t.to_string())
                } else {
                    return Err(Error::Mermaid {
                        line: Some(first.line_no),
                        message: format!("unexpected token `{after_show}` in pie header"),
                    });
                }
            } else if after_show.is_empty() {
                None
            } else {
                return Err(Error::Mermaid {
                    line: Some(first.line_no),
                    message: format!("unexpected token `{after_show}` in pie header"),
                });
            };
            DiagramKind::Pie {
                show_data,
                inline_title,
            }
        }
        "gantt" => DiagramKind::Gantt,
        "sankey-beta" | "sankey" => DiagramKind::Sankey,
        "timeline" => {
            if let Some(tok) = parts.next()
                && !tok.eq_ignore_ascii_case("lr")
                && !tok.eq_ignore_ascii_case("td")
            {
                return Err(Error::Mermaid {
                    line: Some(first.line_no),
                    message: format!("unexpected token `{tok}` in timeline header"),
                });
            }
            if let Some(extra) = parts.next() {
                return Err(Error::Mermaid {
                    line: Some(first.line_no),
                    message: format!("unexpected token `{extra}` in timeline header"),
                });
            }
            DiagramKind::Timeline
        }
        "packet-beta" | "packet" => {
            if let Some(tok) = parts.next() {
                return Err(Error::Mermaid {
                    line: Some(first.line_no),
                    message: format!("unexpected token `{tok}` in packet header"),
                });
            }
            DiagramKind::Packet
        }
        "kanban" => {
            if let Some(tok) = parts.next() {
                return Err(Error::Mermaid {
                    line: Some(first.line_no),
                    message: format!("unexpected token `{tok}` in kanban header"),
                });
            }
            DiagramKind::Kanban
        }
        "gitgraph" | "gitgraph:" => {
            if let Some(tok) = parts.next() {
                let dir = tok.trim_end_matches(':');
                if !dir.eq_ignore_ascii_case("lr")
                    && !dir.eq_ignore_ascii_case("tb")
                    && !dir.eq_ignore_ascii_case("bt")
                {
                    return Err(Error::Mermaid {
                        line: Some(first.line_no),
                        message: format!("unexpected token `{tok}` in gitGraph header"),
                    });
                }
                if let Some(extra) = parts.next() {
                    return Err(Error::Mermaid {
                        line: Some(first.line_no),
                        message: format!("unexpected token `{extra}` in gitGraph header"),
                    });
                }
            }
            DiagramKind::GitGraph
        }
        "block-beta" | "block" => {
            if let Some(tok) = parts.next() {
                return Err(Error::Mermaid {
                    line: Some(first.line_no),
                    message: format!("unexpected token `{tok}` in block-beta header"),
                });
            }
            DiagramKind::Block
        }
        "architecture-beta" | "architecture" => {
            if let Some(tok) = parts.next() {
                return Err(Error::Mermaid {
                    line: Some(first.line_no),
                    message: format!("unexpected token `{tok}` in architecture-beta header"),
                });
            }
            DiagramKind::Architecture
        }
        "xychart-beta" | "xychart" => {
            let horizontal = match parts.next() {
                Some(tok) if tok.eq_ignore_ascii_case("horizontal") => true,
                Some(tok) => {
                    return Err(Error::Mermaid {
                        line: Some(first.line_no),
                        message: format!("unexpected token `{tok}` in xychart header"),
                    });
                }
                None => false,
            };
            DiagramKind::XyChart { horizontal }
        }
        "journey" => {
            if let Some(tok) = parts.next() {
                return Err(Error::Mermaid {
                    line: Some(first.line_no),
                    message: format!("unexpected token `{tok}` in journey header"),
                });
            }
            DiagramKind::Journey
        }
        "requirementdiagram" => {
            if let Some(tok) = parts.next() {
                return Err(Error::Mermaid {
                    line: Some(first.line_no),
                    message: format!("unexpected token `{tok}` in requirementDiagram header"),
                });
            }
            DiagramKind::Requirement
        }
        "c4context" | "c4container" | "c4component" | "c4dynamic" | "c4deployment" => {
            #[cfg(feature = "c4")]
            {
                DiagramKind::C4
            }
            #[cfg(not(feature = "c4"))]
            {
                return Err(super::super::diag::Diag::mermaid(
                    super::super::error_codes::ErrorCode::FeatureDisabled,
                    Some(first.line_no),
                    format!(
                        "unsupported Mermaid C4 diagram `{keyword}`: C4 support is disabled in this build (enable the `c4` Cargo feature)"
                    ),
                )
                .with_feature(super::super::error_codes::FeatureTag::MermaidC4Disabled)
                .with_suggestion(
                    "enable the `c4` Cargo feature or pass `DiagramLanguage::C4` with `--features c4`",
                )
                .into_tagged_error());
            }
        }
        _ => {
            let diag = if let Some(cand) = suggest_diagram_kind(keyword) {
                super::super::diag::Diag::mermaid(
                    super::super::error_codes::ErrorCode::UnsupportedSyntax,
                    Some(first.line_no),
                    format!(
                        "unsupported Mermaid diagram type `{keyword}` (did you mean `{cand}`?)"
                    ),
                )
                .with_suggestion(format!("replace header keyword with `{cand}`"))
            } else {
                super::super::diag::Diag::mermaid(
                    super::super::error_codes::ErrorCode::UnsupportedSyntax,
                    Some(first.line_no),
                    format!("unsupported Mermaid diagram type `{keyword}`"),
                )
                .with_suggestion(
                    "check `mermaid_capabilities()` or `list_diagram_languages()` for supported Mermaid diagram types",
                )
            };
            let tag = if keyword.eq_ignore_ascii_case("zenuml") {
                super::super::error_codes::FeatureTag::MermaidZenuml
            } else {
                super::super::error_codes::FeatureTag::MermaidUnsupportedSyntax
            };
            return Err(diag.with_feature(tag).into_tagged_error());
        }
    };

    if (init_theme.is_none() || init_config.theme_is_base)
        && let Some((_, dm)) = init_config
            .theme_variables
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("darkMode"))
    {
        if dm.trim().eq_ignore_ascii_case("true") {
            init_theme = Some(THEME_DARK.to_string());
        } else if dm.trim().eq_ignore_ascii_case("false") {
            init_theme = Some(THEME_LIGHT.to_string());
        }
    }

    Ok(Preprocessed {
        kind,
        title: fm_title,
        acc_title,
        acc_descr,
        init_theme,
        init_config,
        lines: body,
    })
}

fn extract_accessibility(
    lines: Vec<SourceLine>,
) -> Result<(Vec<SourceLine>, Option<String>, Option<String>)> {
    let mut out = Vec::with_capacity(lines.len());
    let mut acc_title: Option<String> = None;
    let mut acc_descr: Option<String> = None;
    let mut in_descr_block = false;
    let mut descr_start_line = 0usize;
    let mut descr_parts: Vec<String> = Vec::new();

    for sl in lines {
        let trimmed = sl.text.trim();
        if in_descr_block {
            if let Some(before_close) = trimmed.strip_suffix('}') {
                let piece = before_close.trim();
                if !piece.is_empty() {
                    descr_parts.push(piece.to_string());
                }
                let joined = descr_parts.join("\n");
                if !joined.is_empty() {
                    acc_descr = Some(joined);
                }
                descr_parts.clear();
                in_descr_block = false;
            } else if !trimmed.is_empty() {
                descr_parts.push(trimmed.to_string());
            }
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("accTitle") {
            let after = rest.trim_start();
            if let Some(val) = after.strip_prefix(':') {
                let t = val.trim();
                if !t.is_empty() {
                    acc_title = Some(t.to_string());
                }
                continue;
            }
        }

        if let Some(rest) = trimmed.strip_prefix("accDescr") {
            let after = rest.trim_start();
            if let Some(val) = after.strip_prefix(':') {
                let d = val.trim();
                if !d.is_empty() {
                    acc_descr = Some(d.to_string());
                }
                continue;
            }
            if let Some(after_brace) = after.strip_prefix('{') {
                let inner = after_brace.trim();
                if let Some(before_close) = inner.strip_suffix('}') {
                    let d = before_close.trim();
                    if !d.is_empty() {
                        acc_descr = Some(d.to_string());
                    }
                } else {
                    in_descr_block = true;
                    descr_start_line = sl.line_no;
                    descr_parts.clear();
                    if !inner.is_empty() {
                        descr_parts.push(inner.to_string());
                    }
                }
                continue;
            }
        }

        out.push(sl);
    }

    if in_descr_block {
        return Err(Error::Mermaid {
            line: Some(descr_start_line),
            message: "unclosed `accDescr { ... }` block".to_string(),
        });
    }

    Ok((out, acc_title, acc_descr))
}

fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut curr = vec![0usize; b.len() + 1];
    for (i, &ca) in a.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[b.len()]
}

fn suggest_diagram_kind(keyword: &str) -> Option<&'static str> {
    const KNOWN: &[&str] = &[
        "flowchart",
        "graph",
        "sequenceDiagram",
        "stateDiagram",
        "stateDiagram-v2",
        "classDiagram",
        "classDiagram-v2",
        "erDiagram",
        "mindmap",
        "quadrantChart",
        "radar-beta",
        "treemap-beta",
        "pie",
        "gantt",
        "sankey-beta",
        "timeline",
        "packet-beta",
        "kanban",
        "gitGraph",
        "block-beta",
        "architecture-beta",
        "journey",
        "requirementDiagram",
        "xychart-beta",
        #[cfg(feature = "c4")]
        "C4Context",
        #[cfg(feature = "c4")]
        "C4Container",
        #[cfg(feature = "c4")]
        "C4Component",
        #[cfg(feature = "c4")]
        "C4Dynamic",
        #[cfg(feature = "c4")]
        "C4Deployment",
    ];
    let lower = keyword.to_ascii_lowercase();
    if lower.is_empty() {
        return None;
    }
    // Check prefix match for common shorthand (e.g. `sequence`, `quadrant`).
    if lower.len() >= 4 {
        for &cand in KNOWN {
            if cand.to_ascii_lowercase().starts_with(&lower) {
                return Some(cand);
            }
        }
    }
    let max_dist = (lower.len() / 2).clamp(1, 3);
    let mut best: Option<(&'static str, usize)> = None;
    for &cand in KNOWN {
        let d = edit_distance(&lower, &cand.to_ascii_lowercase());
        if d <= max_dist && best.is_none_or(|(_, bd)| d < bd) {
            best = Some((cand, d));
        }
    }
    best.map(|(cand, _)| cand)
}

/// Shared `classDef`, `class` / `cssClass`, and `style` statements used across
/// state, class and ER diagrams.
pub(crate) enum StyleDirective {
    ClassDef(String, StyleProps),
    ClassAssign {
        ids: Vec<String>,
        classes: Vec<String>,
    },
    NodeStyle {
        ids: Vec<String>,
        props: StyleProps,
    },
}

pub(crate) fn try_parse_style_directive(
    trimmed: &str,
    line_no: usize,
) -> Result<Option<StyleDirective>> {
    if let Some(rest) = trimmed.strip_prefix("classDef")
        && rest.starts_with(char::is_whitespace)
    {
        let rest = rest.trim();
        let Some((cls_name, css)) = rest.split_once(char::is_whitespace) else {
            return Err(Error::Mermaid {
                line: Some(line_no),
                message: "expected `classDef <name> <styles>`".to_string(),
            });
        };
        return Ok(Some(StyleDirective::ClassDef(
            cls_name.trim().to_string(),
            parse_style_props(css.trim()),
        )));
    }

    if let Some(rest) = trimmed
        .strip_prefix("cssClass")
        .or_else(|| trimmed.strip_prefix("class"))
        && rest.starts_with(char::is_whitespace)
    {
        let rest = rest.trim();
        let Some((ids_raw, cls_raw)) = rest.split_once(char::is_whitespace) else {
            return Err(Error::Mermaid {
                line: Some(line_no),
                message: "expected `class <ids> <className>`".to_string(),
            });
        };
        let ids: Vec<String> = unquote_text(ids_raw)
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        let classes: Vec<String> = unquote_text(cls_raw)
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        return Ok(Some(StyleDirective::ClassAssign { ids, classes }));
    }

    if let Some(rest) = trimmed.strip_prefix("style")
        && rest.starts_with(char::is_whitespace)
    {
        let rest = rest.trim();
        let Some((ids_raw, css)) = rest.split_once(char::is_whitespace) else {
            return Err(Error::Mermaid {
                line: Some(line_no),
                message: "expected `style <id> <styles>`".to_string(),
            });
        };
        let ids: Vec<String> = ids_raw
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        return Ok(Some(StyleDirective::NodeStyle {
            ids,
            props: parse_style_props(css.trim()),
        }));
    }

    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_frontmatter_and_init_directive() {
        let src = r#"
---
title: "Service Flow"
config:
  theme: dark
---
%%{init: {'theme': 'forest', 'flowchart': {'curve': 'basis'}}}%%
flowchart LR; A --> B %% inline comment
"#;
        let p = preprocess(src).unwrap();
        assert_eq!(Some("Service Flow".to_string()), p.title);
        assert_eq!(Some(THEME_WALDEN.to_string()), p.init_theme);
        assert_eq!(DiagramKind::Flowchart(Direction::LeftRight), p.kind);
        assert_eq!(1, p.lines.len());
        assert_eq!("A --> B", p.lines[0].text);
        assert_eq!(8, p.lines[0].line_no);
    }

    #[test]
    fn rejects_unsupported_diagram_with_line() {
        let err = preprocess("\n\nzenuml\n  A->B: hi").unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("line 3"), "{msg}");
        assert!(msg.contains("unsupported"), "{msg}");
    }

    #[test]
    fn detects_v2_diagram_headers() {
        assert_eq!(
            DiagramKind::State,
            preprocess("stateDiagram\n  [*] --> Idle").unwrap().kind
        );
        assert_eq!(
            DiagramKind::State,
            preprocess("stateDiagram-v2\n  [*] --> Idle").unwrap().kind
        );
        assert_eq!(
            DiagramKind::Class,
            preprocess("classDiagram\n  class Foo").unwrap().kind
        );
        assert_eq!(
            DiagramKind::Class,
            preprocess("classDiagram-v2\n  class Foo").unwrap().kind
        );
        assert_eq!(
            DiagramKind::Er,
            preprocess("erDiagram\n  A ||--o{ B : rel").unwrap().kind
        );
    }

    #[test]
    fn detects_v3_diagram_headers_and_indent() {
        let mm = preprocess("mindmap\n  root((R))\n\tChild").unwrap();
        assert_eq!(DiagramKind::Mindmap, mm.kind);
        assert_eq!(2, mm.lines[0].indent);
        assert_eq!(4, mm.lines[1].indent);

        assert_eq!(
            DiagramKind::Quadrant,
            preprocess("quadrantChart\n  x-axis Low --> High")
                .unwrap()
                .kind
        );
        assert_eq!(
            DiagramKind::Radar,
            preprocess("radar-beta\n  axis a, b").unwrap().kind
        );
        assert_eq!(
            DiagramKind::Radar,
            preprocess("radar\n  axis a, b").unwrap().kind
        );
        assert_eq!(
            DiagramKind::Treemap,
            preprocess("treemap-beta\n  \"A\": 10").unwrap().kind
        );
        assert_eq!(
            DiagramKind::Treemap,
            preprocess("treemap\n  \"A\": 10").unwrap().kind
        );
        assert_eq!(
            DiagramKind::Timeline,
            preprocess("timeline\n  2024 : A").unwrap().kind
        );
        assert_eq!(
            DiagramKind::Packet,
            preprocess("packet-beta\n  0-7: \"A\"").unwrap().kind
        );
        assert_eq!(
            DiagramKind::Kanban,
            preprocess("kanban\n  Todo\n    [A]").unwrap().kind
        );
        assert_eq!(
            DiagramKind::GitGraph,
            preprocess("gitGraph\n  commit").unwrap().kind
        );
    }
}
