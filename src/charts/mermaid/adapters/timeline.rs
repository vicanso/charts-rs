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

//! Mermaid `timeline` diagram adapter -> [`TimelineChart`](crate::TimelineChart).

use super::super::super::canvas::Canvas;
use super::super::super::error::{Error, Result};
use super::super::super::limits::charge_nodes_diagram;
use super::super::super::timeline_chart::{TimelineChart, TimelinePeriod};
use super::super::MermaidChart;
use super::super::preprocess::SourceLine;
use super::apply_base_options;

fn replace_br(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<'
            && i + 3 < bytes.len()
            && bytes[i + 1..i + 3].eq_ignore_ascii_case(b"br")
        {
            let mut j = i + 3;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'/' {
                j += 1;
            }
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'>' {
                out.push('\n');
                i = j + 1;
                continue;
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn strip_keyword<'a>(text: &'a str, kw: &str) -> Option<&'a str> {
    if text
        .get(..kw.len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(kw))
    {
        let rest = &text[kw.len()..];
        if rest.is_empty() || rest.starts_with(char::is_whitespace) {
            return Some(rest);
        }
    }
    None
}

pub(crate) fn render(
    chart: &MermaidChart,
    theme_name: &str,
    fm_title: Option<&str>,
    lines: &[SourceLine],
) -> Result<(Canvas, f32, f32)> {
    let mut title = fm_title.map(str::to_string);
    let mut current_section: Option<String> = None;
    let mut periods: Vec<TimelinePeriod> = Vec::new();

    for sl in lines {
        let text = sl.text.trim();
        if text.is_empty() {
            continue;
        }
        if let Some(rest) = strip_keyword(text, "title") {
            let t = rest.trim();
            if !t.is_empty() {
                title = Some(t.to_string());
            }
            continue;
        }
        if let Some(rest) = strip_keyword(text, "section") {
            let name = rest.trim();
            if name.is_empty() {
                return Err(Error::Mermaid {
                    line: Some(sl.line_no),
                    message: "timeline section needs a name".to_string(),
                });
            }
            current_section = Some(name.to_string());
            continue;
        }
        if let Some(rest) = text.strip_prefix(':') {
            let Some(prev) = periods.last_mut() else {
                return Err(Error::Mermaid {
                    line: Some(sl.line_no),
                    message: "timeline event has no time period before it".to_string(),
                });
            };
            for part in rest.split(':') {
                let ev = part.trim();
                if !ev.is_empty() {
                    charge_nodes_diagram("mermaid", Some(sl.line_no), 1, "Mermaid timeline event")?;
                    prev.events.push(replace_br(ev));
                }
            }
            continue;
        }

        let mut parts = text.split(':');
        let label_raw = parts.next().unwrap_or_default().trim();
        if label_raw.is_empty() {
            return Err(Error::Mermaid {
                line: Some(sl.line_no),
                message: "timeline period needs a label".to_string(),
            });
        }
        let events: Vec<String> = parts
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(replace_br)
            .collect();
        charge_nodes_diagram("mermaid", Some(sl.line_no), 1, "Mermaid timeline period")?;
        if !events.is_empty() {
            charge_nodes_diagram(
                "mermaid",
                Some(sl.line_no),
                events.len(),
                "Mermaid timeline event",
            )?;
        }
        periods.push(TimelinePeriod {
            label: replace_br(label_raw),
            events,
            section: current_section.clone(),
            color: None,
        });
    }

    if periods.is_empty() {
        return Err(Error::Mermaid {
            line: lines.first().map(|l| l.line_no),
            message: "timeline diagram has no time periods".to_string(),
        });
    }

    let n = periods.len();
    let mut tl = TimelineChart::new_with_resolved_theme(periods, chart.base_theme(theme_name));
    apply_base_options(
        chart,
        &mut tl.base,
        &mut [],
        title.as_deref(),
        (n as f32 * 150.0).clamp(640.0, 1600.0),
        1.0,
    );
    tl.margin.left = tl.margin.left.max(12.0);
    tl.margin.right = tl.margin.right.max(12.0);
    tl.margin.top = tl.margin.top.max(12.0);
    tl.margin.bottom = tl.margin.bottom.max(12.0);
    if chart.base.height <= 0.0 {
        tl.height = tl.natural_height();
    }
    let (w, h) = (tl.width, tl.height);
    Ok((tl.canvas()?, w, h))
}
