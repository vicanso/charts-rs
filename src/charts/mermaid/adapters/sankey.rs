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

//! Mermaid `sankey-beta` diagram adapter -> [`SankeyChart`](crate::SankeyChart).

use std::collections::{HashMap, HashSet};

use super::super::super::canvas::Canvas;
use super::super::super::error::{Error, Result};
use super::super::super::limits::{
    charge_edges_diagram, charge_nodes_diagram, without_structural_charge,
};
use super::super::super::sankey_chart::{SankeyChart, SankeyLink};
use super::super::MermaidChart;
use super::super::preprocess::SourceLine;
use super::apply_base_options;

fn parse_csv_row(line: &str, line_no: usize) -> Result<Vec<String>> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    let mut in_quotes = false;
    let mut at_field_start = true;

    while i < chars.len() {
        let ch = chars[i];
        if in_quotes {
            if ch == '"' {
                if i + 1 < chars.len() && chars[i + 1] == '"' {
                    cur.push('"');
                    i += 2;
                    continue;
                }
                in_quotes = false;
            } else {
                cur.push(ch);
            }
            i += 1;
            continue;
        }
        if at_field_start && ch == '"' {
            in_quotes = true;
            at_field_start = false;
            i += 1;
            continue;
        }
        if ch == ',' {
            fields.push(cur.trim().to_string());
            cur.clear();
            at_field_start = true;
        } else {
            cur.push(ch);
            if !ch.is_whitespace() {
                at_field_start = false;
            }
        }
        i += 1;
    }

    if in_quotes {
        return Err(Error::Mermaid {
            line: Some(line_no),
            message: "unclosed quote in sankey CSV row".to_string(),
        });
    }
    fields.push(cur.trim().to_string());
    Ok(fields)
}

fn check_no_cycles(entries: &[(SankeyLink, usize)]) -> Result<()> {
    let mut name_to_idx: HashMap<&str, usize> = HashMap::new();
    let mut names: Vec<&str> = Vec::new();
    let mut adj: Vec<Vec<(usize, usize)>> = Vec::new();

    for (link, line_no) in entries {
        let u = *name_to_idx.entry(link.source.as_str()).or_insert_with(|| {
            let idx = names.len();
            names.push(link.source.as_str());
            adj.push(Vec::new());
            idx
        });
        let v = *name_to_idx.entry(link.target.as_str()).or_insert_with(|| {
            let idx = names.len();
            names.push(link.target.as_str());
            adj.push(Vec::new());
            idx
        });
        adj[u].push((v, *line_no));
    }

    // 3-color iterative DFS: 0 = unvisited, 1 = visiting (on stack), 2 = done.
    let mut color = vec![0u8; names.len()];
    let mut stack: Vec<(usize, usize)> = Vec::new();
    for start in 0..names.len() {
        if color[start] != 0 {
            continue;
        }
        color[start] = 1;
        stack.push((start, 0));
        while let Some((u, next_edge)) = stack.last_mut() {
            let u = *u;
            if *next_edge < adj[u].len() {
                let (v, line_no) = adj[u][*next_edge];
                *next_edge += 1;
                if color[v] == 1 {
                    return Err(Error::Mermaid {
                        line: Some(line_no),
                        message: format!(
                            "sankey diagram contains a circular link `{} -> {}`",
                            names[u], names[v]
                        ),
                    });
                } else if color[v] == 0 {
                    color[v] = 1;
                    stack.push((v, 0));
                }
            } else {
                color[u] = 2;
                stack.pop();
            }
        }
    }
    Ok(())
}

pub(crate) fn render(
    chart: &MermaidChart,
    theme_name: &str,
    fm_title: Option<&str>,
    lines: &[SourceLine],
) -> Result<(Canvas, f32, f32)> {
    let mut seen_nodes: HashSet<String> = HashSet::new();
    let mut entries = Vec::new();
    for sl in lines {
        let text = sl.text.trim();
        if text.is_empty() {
            continue;
        }
        let cols = parse_csv_row(text, sl.line_no)?;
        if cols.len() != 3 {
            return Err(Error::Mermaid {
                line: Some(sl.line_no),
                message: format!(
                    "sankey row must have 3 CSV columns (`source,target,value`), got {}",
                    cols.len()
                ),
            });
        }
        if cols[0].is_empty() || cols[1].is_empty() {
            return Err(Error::Mermaid {
                line: Some(sl.line_no),
                message: "sankey source and target cannot be empty".to_string(),
            });
        }
        let val: f32 = cols[2].parse().map_err(|_| Error::Mermaid {
            line: Some(sl.line_no),
            message: format!("invalid numeric value `{}` in sankey link", cols[2]),
        })?;
        if !val.is_finite() || val < 0.0 {
            return Err(Error::Mermaid {
                line: Some(sl.line_no),
                message: format!("sankey link value must be non-negative, got `{}`", cols[2]),
            });
        }
        if seen_nodes.insert(cols[0].clone()) {
            charge_nodes_diagram("mermaid", Some(sl.line_no), 1, "Mermaid sankey node")?;
        }
        if seen_nodes.insert(cols[1].clone()) {
            charge_nodes_diagram("mermaid", Some(sl.line_no), 1, "Mermaid sankey node")?;
        }
        charge_edges_diagram("mermaid", Some(sl.line_no), 1, "Mermaid sankey link")?;
        entries.push((
            SankeyLink {
                source: cols[0].clone(),
                target: cols[1].clone(),
                value: val,
            },
            sl.line_no,
        ));
    }

    if entries.is_empty() {
        return Err(Error::Mermaid {
            line: lines.first().map(|l| l.line_no),
            message: "sankey diagram has no links".to_string(),
        });
    }

    check_no_cycles(&entries)?;

    let links: Vec<SankeyLink> = entries.into_iter().map(|(l, _)| l).collect();
    let mut sankey =
        SankeyChart::new_with_resolved_theme(vec![], links, chart.base_theme(theme_name));
    sankey.sort_by_barycenter = true;
    apply_base_options(chart, &mut sankey.base, &mut [], fm_title, 640.0, 420.0);
    // Ensure comfortable default canvas padding so edge nodes never touch the SVG border.
    sankey.margin.left = sankey.margin.left.max(12.0);
    sankey.margin.right = sankey.margin.right.max(12.0);
    sankey.margin.top = sankey.margin.top.max(12.0);
    sankey.margin.bottom = sankey.margin.bottom.max(14.0);
    let (w, h) = (sankey.width, sankey.height);
    let canvas = without_structural_charge(|| sankey.canvas())?;
    Ok((canvas, w, h))
}
