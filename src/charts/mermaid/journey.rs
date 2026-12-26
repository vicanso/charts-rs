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

//! Mermaid `journey` user journey parser lowering into [`diagram::journey`].

use std::collections::HashMap;

use super::super::canvas::Canvas;
use super::super::diagram::journey::{
    self as diag_journey, JourneySection, JourneyTask, ParsedJourney,
};
use super::super::error::{Error, Result};
use super::super::limits::{charge_edges_diagram, charge_nodes_diagram};
use super::MermaidChart;
use super::preprocess::SourceLine;
use super::style::unquote_text;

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

fn parse_journey(lines: &[SourceLine]) -> Result<ParsedJourney> {
    let mut title: Option<String> = None;
    let mut sections: Vec<JourneySection> = Vec::new();
    let mut actors: Vec<String> = Vec::new();
    let mut actor_map: HashMap<String, usize> = HashMap::new();
    let mut in_acc_descr_block = false;
    let mut total_tasks = 0usize;

    for sl in lines {
        let trimmed = sl.text.trim();
        if trimmed.is_empty() {
            continue;
        }
        if in_acc_descr_block {
            if trimmed.contains('}') {
                in_acc_descr_block = false;
            }
            continue;
        }
        if trimmed.starts_with("accTitle") {
            continue;
        }
        if trimmed.starts_with("accDescr") {
            if trimmed.contains('{') && !trimmed.contains('}') {
                in_acc_descr_block = true;
            }
            continue;
        }
        if let Some(rest) = strip_keyword(trimmed, "title") {
            let t = unquote_text(rest.trim());
            if !t.is_empty() {
                title = Some(t);
            }
            continue;
        }
        if let Some(rest) = strip_keyword(trimmed, "section") {
            let name = unquote_text(rest.trim());
            if name.is_empty() {
                return Err(Error::Mermaid {
                    line: Some(sl.line_no),
                    message: "journey section needs a name".to_string(),
                });
            }
            charge_nodes_diagram("mermaid", Some(sl.line_no), 1, "Mermaid journey section")?;
            sections.push(JourneySection {
                title: Some(name),
                tasks: Vec::new(),
            });
            continue;
        }

        // Task line: `<task>: <score>` or `<task>: <score>: <actor1>, <actor2>`
        let mut parts = trimmed.splitn(3, ':');
        let task_raw = parts.next().unwrap_or("").trim();
        let Some(score_raw) = parts.next() else {
            return Err(Error::Mermaid {
                line: Some(sl.line_no),
                message: format!(
                    "invalid journey task `{trimmed}` (expected `<task>: <score>[: <actors>]`)"
                ),
            });
        };
        let task_title = unquote_text(task_raw);
        if task_title.is_empty() {
            return Err(Error::Mermaid {
                line: Some(sl.line_no),
                message: "journey task needs a title before `:`".to_string(),
            });
        }
        let score_trimmed = score_raw.trim();
        let score = score_trimmed
            .parse::<f32>()
            .ok()
            .filter(|v| v.is_finite() && (0.0..=5.0).contains(v))
            .ok_or_else(|| Error::Mermaid {
                line: Some(sl.line_no),
                message: format!(
                    "invalid journey score `{score_trimmed}` (expected a number between 1 and 5)"
                ),
            })?;

        charge_nodes_diagram("mermaid", Some(sl.line_no), 1, "Mermaid journey task")?;

        let mut actor_indices = Vec::new();
        if let Some(actors_raw) = parts.next() {
            for actor_piece in actors_raw.split(',') {
                let actor = unquote_text(actor_piece.trim());
                if actor.is_empty() {
                    continue;
                }
                let idx = if let Some(&existing) = actor_map.get(&actor) {
                    existing
                } else {
                    charge_nodes_diagram("mermaid", Some(sl.line_no), 1, "Mermaid journey actor")?;
                    let idx = actors.len();
                    actors.push(actor.clone());
                    actor_map.insert(actor, idx);
                    idx
                };
                if !actor_indices.contains(&idx) {
                    charge_edges_diagram(
                        "mermaid",
                        Some(sl.line_no),
                        1,
                        "Mermaid journey actor link",
                    )?;
                    actor_indices.push(idx);
                }
            }
        }

        if sections.is_empty() {
            sections.push(JourneySection {
                title: None,
                tasks: Vec::new(),
            });
        }
        sections.last_mut().unwrap().tasks.push(JourneyTask {
            title: task_title,
            score: score.clamp(1.0, 5.0),
            actor_indices,
        });
        total_tasks += 1;
    }

    if total_tasks == 0 {
        return Err(Error::Mermaid {
            line: lines.first().map(|l| l.line_no),
            message: "journey diagram has no tasks".to_string(),
        });
    }

    Ok(ParsedJourney {
        title,
        sections,
        actors,
    })
}

pub(crate) fn render(
    chart: &MermaidChart,
    theme_name: &str,
    fm_title: Option<&str>,
    lines: &[SourceLine],
) -> Result<(Canvas, f32, f32)> {
    let mut ir = parse_journey(lines)?;
    if ir.title.is_none() {
        ir.title = fm_title.map(str::to_string);
    }
    let (theme, palette) = chart.resolve_theme_and_palette(theme_name);
    let font_family = chart.resolved_font_family(&theme);
    let ctx = chart.diagram_context(&theme, &palette, &font_family);
    diag_journey::render(&ctx, &ir)
}

#[cfg(test)]
mod tests {
    use super::super::preprocess::preprocess;
    use super::*;

    #[test]
    fn renders_journey_sections_actors_and_vector_faces() {
        let src = r#"
journey
    title My working day
    section Go to work
      Make tea: 5: Me
      Go upstairs: 3: Me
      Do work: 1: Me, Cat
    section Go home
      Go downstairs: 5: Me
      Sit down: 5: Me, Dog
"#;
        let prep = preprocess(src).unwrap();
        let chart = MermaidChart::new(src);
        let (canvas, w, h) = render(&chart, "light", prep.title.as_deref(), &prep.lines).unwrap();
        let svg = canvas.svg().unwrap();
        assert!(svg.starts_with("<svg") && w > 400.0 && h > 200.0);
        assert!(svg.contains("My working day"));
        assert!(svg.contains("Go to work"));
        assert!(svg.contains("Make tea"));
        assert!(svg.contains("Cat"));
        assert!(svg.contains("<path"));
        // Verify no emoji glyphs sneak into the SVG output.
        assert!(!svg.contains('😀') && !svg.contains('😐') && !svg.contains('😞'));
    }

    #[test]
    fn renders_journey_without_section_or_actors() {
        let src = "journey\n  Start: 4\n  Finish: 2\n";
        let prep = preprocess(src).unwrap();
        let chart = MermaidChart::new(src);
        let (canvas, _, _) = render(&chart, "dark", prep.title.as_deref(), &prep.lines).unwrap();
        let svg = canvas.svg().unwrap();
        assert!(svg.contains("Start"));
        assert!(svg.contains("Finish"));
    }

    #[test]
    fn rejects_invalid_journey_score_with_line_number() {
        let src = "journey\n  section S\n    Bad task: high: Me";
        let prep = preprocess(src).unwrap();
        let err = parse_journey(&prep.lines).unwrap_err().to_string();
        assert!(err.contains("line 3"), "{err}");
    }
}
