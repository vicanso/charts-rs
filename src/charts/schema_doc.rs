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

//! The JSON reference (`docs/json.md`) read as data.
//!
//! The reference is the single source of the descriptions, defaults and
//! examples of the JSON options; the tests in `schema.rs` keep its tables in
//! step with the validation tables. [`chart_json_schema`](super::chart_json_schema)
//! takes what the reference says from here, so a key documented there is
//! documented in the JSON Schema as well.
//!
//! The page is laid out for this:
//!
//! - `<!-- keys: path -->` precedes the table of the keys of `path`
//!   (`base`, `bar`, `base.series_list`, `radar.indicators`, …);
//!   `<!-- keys: path = other -->` says `path` has the keys of `other`.
//! - A table row is `` | `key` | type | default | description | ``.
//! - `<!-- example: chart -->` precedes a fenced JSON example of `chart`.
//! - `<!-- guide: chart -->` precedes bullet metadata for chart selection (`category`,
//!   `best_for`, `avoid_when`, `alternatives`, `primary_keys`, `key_options`, `note`).
//! - `<!-- disambiguation: topic -->` precedes bullet metadata (`chart_types`, `rule`)
//!   helping pick between closely related charts.
//! - The paragraph that introduces a chart starts with
//!   `` `XxxChart::from_json` — ``.

use std::collections::HashMap;
use std::sync::OnceLock;

static PAGE: &str = include_str!("../../docs/json.md");

/// One documented key.
pub(crate) struct Row {
    /// The type column, as written.
    #[allow(dead_code)]
    pub r#type: &'static str,
    /// The default column, as written (backticks included).
    #[allow(dead_code)]
    pub default: &'static str,
    /// The description column, as written.
    pub description: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GuideDoc {
    pub category: &'static str,
    pub best_for: &'static str,
    pub avoid_when: &'static str,
    pub alternatives: Vec<&'static str>,
    pub primary_keys: Vec<&'static str>,
    pub key_options: Vec<&'static str>,
    pub note: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DisambiguationDoc {
    pub topic: &'static str,
    pub chart_types: Vec<&'static str>,
    pub rule: &'static str,
}

#[derive(Default)]
pub(crate) struct Reference {
    sections: HashMap<&'static str, Vec<(&'static str, Row)>>,
    aliases: HashMap<&'static str, &'static str>,
    intros: HashMap<&'static str, &'static str>,
    examples: HashMap<&'static str, &'static str>,
    guides: HashMap<&'static str, GuideDoc>,
    disambiguations: Vec<DisambiguationDoc>,
}

fn parse_csv_idents(raw: &'static str) -> Vec<&'static str> {
    raw.split(',')
        .map(|s| s.trim().trim_matches('`'))
        .filter(|s| !s.is_empty() && *s != "none")
        .collect()
}

/// The parsed JSON reference.
pub(crate) fn reference() -> &'static Reference {
    static REFERENCE: OnceLock<Reference> = OnceLock::new();
    REFERENCE.get_or_init(|| parse(PAGE))
}

fn parse(page: &'static str) -> Reference {
    let mut reference = Reference::default();
    let mut section: Option<&'static str> = None;
    let mut pending_intro: Option<&'static str> = None;
    let mut lines = page.lines().peekable();
    while let Some(line) = lines.next() {
        if let Some(marker) = line
            .strip_prefix("<!-- keys: ")
            .and_then(|l| l.strip_suffix(" -->"))
        {
            match marker.split_once(" = ") {
                Some((path, other)) => {
                    // Usually right below the marker of `other`, whose
                    // table follows: the section stays.
                    reference.aliases.insert(path, other);
                }
                None => {
                    reference.sections.entry(marker).or_default();
                    section = Some(marker);
                }
            }
            if let Some(intro) = pending_intro.take() {
                reference.intros.insert(chart_of(marker), intro);
            }
        } else if let Some(chart) = line
            .strip_prefix("<!-- guide: ")
            .and_then(|l| l.strip_suffix(" -->"))
        {
            section = None;
            if let Some(intro) = pending_intro.take() {
                reference.intros.insert(chart, intro);
            }
            let mut guide = GuideDoc {
                category: "",
                best_for: "",
                avoid_when: "",
                alternatives: Vec::new(),
                primary_keys: Vec::new(),
                key_options: Vec::new(),
                note: "",
            };
            while let Some(&next) = lines.peek() {
                let trimmed = next.trim();
                if trimmed.is_empty() {
                    lines.next();
                    continue;
                }
                if let Some(rest) = trimmed.strip_prefix("- ")
                    && let Some((k, v)) = rest.split_once(':')
                {
                    lines.next();
                    let val = v.trim();
                    match k.trim() {
                        "category" => guide.category = val,
                        "best_for" => guide.best_for = val,
                        "avoid_when" => guide.avoid_when = val,
                        "alternatives" => guide.alternatives = parse_csv_idents(val),
                        "primary_keys" => guide.primary_keys = parse_csv_idents(val),
                        "key_options" => guide.key_options = parse_csv_idents(val),
                        "note" => guide.note = val,
                        _ => {}
                    }
                } else {
                    break;
                }
            }
            reference.guides.insert(chart, guide);
        } else if let Some(topic) = line
            .strip_prefix("<!-- disambiguation: ")
            .and_then(|l| l.strip_suffix(" -->"))
        {
            section = None;
            let mut doc = DisambiguationDoc {
                topic,
                chart_types: Vec::new(),
                rule: "",
            };
            while let Some(&next) = lines.peek() {
                let trimmed = next.trim();
                if trimmed.is_empty() {
                    lines.next();
                    continue;
                }
                if let Some(rest) = trimmed.strip_prefix("- ")
                    && let Some((k, v)) = rest.split_once(':')
                {
                    lines.next();
                    let val = v.trim();
                    match k.trim() {
                        "chart_types" | "charts" => doc.chart_types = parse_csv_idents(val),
                        "rule" => doc.rule = val,
                        _ => {}
                    }
                } else {
                    break;
                }
            }
            reference.disambiguations.push(doc);
        } else if let Some(chart) = line
            .strip_prefix("<!-- example: ")
            .and_then(|l| l.strip_suffix(" -->"))
        {
            section = None;
            if let Some(intro) = pending_intro.take() {
                reference.intros.insert(chart, intro);
            }
            // The fenced block that follows, as a slice of the page.
            let (mut start, mut end) = (None, None);
            for line in lines.by_ref() {
                let offset = line.as_ptr() as usize - page.as_ptr() as usize;
                if start.is_none() {
                    if line.starts_with("```json") {
                        start = Some(offset + line.len());
                    }
                } else if line.starts_with("```") {
                    end = Some(offset);
                    break;
                }
            }
            if let (Some(start), Some(end)) = (start, end) {
                reference.examples.insert(chart, page[start..end].trim());
            }
        } else if line.starts_with('`')
            && line.contains("::from_json`")
            && let Some((_, intro)) = line.split_once(" — ")
        {
            pending_intro = Some(intro);
        } else if let Some(section) = section
            && line.starts_with("| `")
            && let [key_cell, r#type, default, description] = split_markdown_cells(line)[..]
            && let Some(key) = key_cell.strip_prefix('`').and_then(|s| s.strip_suffix('`'))
        {
            reference.sections.entry(section).or_default().push((
                key,
                Row {
                    r#type,
                    default,
                    description,
                },
            ));
        }
    }
    reference
}

/// Splits a pipe-delimited Markdown table row into trimmed cells while ignoring
/// pipes escaped with `\` or enclosed in backtick code spans.
pub(crate) fn split_markdown_cells(line: &'static str) -> Vec<&'static str> {
    let s = line.trim();
    let Some(rest) = s.strip_prefix('|') else {
        return Vec::new();
    };
    let bytes = rest.as_bytes();
    let mut cells = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    let mut tick_len = 0usize;
    let mut ended_with_pipe = false;

    while i < bytes.len() {
        if tick_len == 0 {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if bytes[i] == b'`' {
                let mut run = 1usize;
                while i + run < bytes.len() && bytes[i + run] == b'`' {
                    run += 1;
                }
                tick_len = run;
                i += run;
                continue;
            }
            if bytes[i] == b'|' {
                cells.push(rest[start..i].trim());
                i += 1;
                start = i;
                ended_with_pipe = i == bytes.len();
                continue;
            }
            i += 1;
        } else if bytes[i] == b'`' {
            let mut run = 1usize;
            while i + run < bytes.len() && bytes[i + run] == b'`' {
                run += 1;
            }
            if run == tick_len {
                tick_len = 0;
            }
            i += run;
        } else {
            i += 1;
        }
    }

    if !ended_with_pipe {
        cells.push(rest[start..].trim());
    }
    cells
}

/// `bar` for `bar`, `bar.series_list`, …
fn chart_of(marker: &str) -> &str {
    marker.split('.').next().unwrap_or(marker)
}

impl Reference {
    fn section(&self, path: &str) -> Option<&[(&'static str, Row)]> {
        let path = self.aliases.get(path).copied().unwrap_or(path);
        self.sections.get(path).map(Vec::as_slice)
    }

    /// The row of `key` inside the object at `parent` (a dotted path such as
    /// `series_list.mark_lines`, empty for the top level) of `chart`: the
    /// chart's own table first, the common options after.
    pub fn row(&self, chart: &str, parent: &str, key: &str) -> Option<&Row> {
        let candidates = if parent.is_empty() {
            [chart.to_string(), "base".to_string()]
        } else {
            [format!("{chart}.{parent}"), format!("base.{parent}")]
        };
        candidates.iter().find_map(|path| {
            self.section(path)?
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, row)| row)
        })
    }

    /// The sentence that introduces `chart`.
    pub fn intro(&self, chart: &str) -> Option<&'static str> {
        self.intros.get(chart).copied()
    }

    /// The JSON example of `chart`.
    pub fn example(&self, chart: &str) -> Option<&'static str> {
        self.examples.get(chart).copied()
    }

    /// Selection metadata parsed from `<!-- guide: chart -->`.
    pub fn guide(&self, chart: &str) -> Option<&GuideDoc> {
        self.guides.get(chart)
    }

    /// All parsed `<!-- guide: chart -->` entries.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn guides(&self) -> &HashMap<&'static str, GuideDoc> {
        &self.guides
    }

    /// Disambiguation rules parsed from `<!-- disambiguation: topic -->` in document order.
    pub fn disambiguations(&self) -> &[DisambiguationDoc] {
        &self.disambiguations
    }
}

/// Markdown links `[text](target)` become `text`.
pub(crate) fn plain(markdown: &str) -> String {
    let mut out = String::with_capacity(markdown.len());
    let mut rest = markdown;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        if let Some(close) = after.find("](")
            && let Some(end) = after[close + 2..].find(')')
        {
            out.push_str(&rest[..open]);
            out.push_str(&after[..close]);
            rest = &after[close + 2 + end + 1..];
        } else {
            out.push_str(&rest[..=open]);
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_rows_aliases_intros_and_examples() {
        let r = reference();
        let row = r.row("bar", "", "width").unwrap();
        assert_eq!(row.default, "`600`");
        assert!(r.row("bar", "", "radius").is_some());
        assert!(r.row("bar", "series_list", "stack").is_some());
        // Through `<!-- keys: scatter.x_axis_config = base.y_axis_configs -->`.
        assert!(r.row("scatter", "x_axis_config", "axis_min").is_some());
        assert!(r.row("bar", "series_symbol", "type").is_some());
        assert!(r.row("bar", "", "no_such_key").is_none());
        assert_eq!(row.r#type, "number > 0");
        assert!(r.intro("line").unwrap().starts_with("Lines over"));
        assert!(r.intro("mermaid").is_some());
        let example: serde_json::Value =
            serde_json::from_str(r.example("calendar").unwrap()).unwrap();
        assert!(example["data"].is_array());
        // Pipe characters inside backticks stay inside their cell instead of splitting columns.
        let delta = r.row("stat", "", "delta_formatter").unwrap();
        assert_eq!(delta.default, "`\"{c}%\"`");
        assert!(delta.description.contains("`|delta|`"));
        let bob = r.row("svgbob", "", "source").unwrap();
        assert_eq!(bob.r#type, "string");
        assert!(bob.description.contains("`|`"));
    }

    #[test]
    fn splits_markdown_cells_with_backticks_and_escapes() {
        assert_eq!(
            split_markdown_cells(r#"| `k` | `a|b` | `c` | desc \| pipe and ``a|b`` |"#),
            vec![
                r#"`k`"#,
                r#"`a|b`"#,
                r#"`c`"#,
                r#"desc \| pipe and ``a|b``"#
            ]
        );
    }

    #[test]
    fn strips_markdown_links() {
        assert_eq!(plain("See [`texts[]`](#texts)."), "See `texts[]`.");
        assert_eq!(plain("a [b] c"), "a [b] c");
    }
}
