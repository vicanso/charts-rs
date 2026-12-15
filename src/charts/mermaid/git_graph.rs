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

//! Mermaid `gitGraph` branch evolution diagram renderer.

use std::collections::HashMap;

use super::super::color::Color;
use super::super::component::{Circle, Line, RawPath, Rect, Text};
use super::super::diagram::{close_diagram_group, finish_diagram_svg, open_diagram_group};
use super::super::error::{Error, Result};
use super::super::font::{measure_text_width_family, text_ellipsis};
use super::super::limits;
use super::super::util::format_float;
use super::MermaidChart;
use super::preprocess::SourceLine;
use super::style::unquote_text;

const COMMIT_GAP: f32 = 80.0;
const LANE_GAP: f32 = 64.0;
const R: f32 = 9.0;
const LABEL_FONT: f32 = 10.0;
const BRANCH_FONT: f32 = 12.0;
const TAG_FONT: f32 = 10.0;
const TOP_PAD: f32 = 40.0;
const BOTTOM_PAD: f32 = 28.0;
const BRANCH_LABEL_H: f32 = 22.0;
const LEFT_GAP: f32 = 24.0;
const MAX_COMMITS: usize = 2000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Normal,
    Reverse,
    Highlight,
    Merge,
    CherryPick,
}

struct Branch {
    name: String,
    order: Option<u32>,
    created: usize,
    head: Option<usize>,
}

struct Commit {
    label: Option<String>,
    branch: usize,
    parents: Vec<usize>,
    kind: Kind,
    tags: Vec<String>,
    cherry_source: Option<usize>,
}

fn parse_attrs(rest: &str, line_no: usize) -> Result<Vec<(String, String)>> {
    let mut attrs = Vec::new();
    let mut s = rest.trim_start();
    while !s.is_empty() {
        let Some(colon) = s.find(':') else {
            return Err(Error::Mermaid {
                line: Some(line_no),
                message: format!("invalid gitGraph attributes `{rest}`"),
            });
        };
        let key_raw = s[..colon].trim();
        if key_raw.is_empty()
            || !key_raw
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err(Error::Mermaid {
                line: Some(line_no),
                message: format!("invalid gitGraph attributes `{rest}`"),
            });
        }
        let key = key_raw.to_ascii_lowercase();
        if !matches!(key.as_str(), "id" | "tag" | "type" | "order" | "parent") {
            return Err(Error::Mermaid {
                line: Some(line_no),
                message: format!("unknown gitGraph attribute `{key}`"),
            });
        }
        let after = s[colon + 1..].trim_start();
        if after.is_empty() {
            return Err(Error::Mermaid {
                line: Some(line_no),
                message: format!("invalid gitGraph attributes `{rest}`"),
            });
        }
        let (val, next_slice) = if let Some(inner) = after.strip_prefix('"') {
            let Some(end_q) = inner.find('"') else {
                return Err(Error::Mermaid {
                    line: Some(line_no),
                    message: "unclosed quote in gitGraph attribute".to_string(),
                });
            };
            (inner[..end_q].to_string(), &inner[end_q + 1..])
        } else {
            let end_w = after.find(char::is_whitespace).unwrap_or(after.len());
            (after[..end_w].to_string(), &after[end_w..])
        };
        attrs.push((key, val));
        s = next_slice.trim_start();
    }
    Ok(attrs)
}

fn split_name_and_rest(rest: &str, line_no: usize) -> Result<(String, &str)> {
    let trimmed = rest.trim();
    if trimmed.is_empty() {
        return Ok((String::new(), ""));
    }
    if let Some(after_q) = trimmed.strip_prefix('"') {
        let Some(end_q) = after_q.find('"') else {
            return Err(Error::Mermaid {
                line: Some(line_no),
                message: "unclosed quote in gitGraph attribute".to_string(),
            });
        };
        let name = after_q[..end_q].to_string();
        return Ok((name, after_q[end_q + 1..].trim_start()));
    }
    if let Some(after_q) = trimmed.strip_prefix('\'') {
        let Some(end_q) = after_q.find('\'') else {
            return Err(Error::Mermaid {
                line: Some(line_no),
                message: "unclosed quote in gitGraph attribute".to_string(),
            });
        };
        let name = after_q[..end_q].to_string();
        return Ok((name, after_q[end_q + 1..].trim_start()));
    }
    let end = trimmed.find(char::is_whitespace).unwrap_or(trimmed.len());
    let name = unquote_text(&trimmed[..end]);
    Ok((name, trimmed[end..].trim_start()))
}

fn parse_commit_kind(raw: &str, line_no: usize) -> Result<Kind> {
    match raw.trim().to_ascii_uppercase().as_str() {
        "NORMAL" => Ok(Kind::Normal),
        "REVERSE" => Ok(Kind::Reverse),
        "HIGHLIGHT" => Ok(Kind::Highlight),
        other => Err(Error::Mermaid {
            line: Some(line_no),
            message: format!("unknown commit type `{other}`"),
        }),
    }
}

struct ParsedGitGraph {
    branches: Vec<Branch>,
    commits: Vec<Commit>,
}

fn parse_git_graph(lines: &[SourceLine]) -> Result<ParsedGitGraph> {
    let mut branches = vec![Branch {
        name: "main".to_string(),
        order: None,
        created: 0,
        head: None,
    }];
    let mut current: usize = 0;
    let mut commits: Vec<Commit> = Vec::new();
    let mut id_to_commit: HashMap<String, usize> = HashMap::new();
    let mut auto_seq: usize = 0;

    let mut next_auto_id = |map: &HashMap<String, usize>| -> String {
        loop {
            let candidate = format!("c{auto_seq}");
            auto_seq += 1;
            if !map.contains_key(&candidate) {
                return candidate;
            }
        }
    };

    for sl in lines {
        let trimmed = sl.text.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut iter = trimmed.splitn(2, char::is_whitespace);
        let cmd_raw = iter.next().unwrap_or_default();
        let cmd = cmd_raw.to_ascii_lowercase();
        let rest = iter.next().unwrap_or_default().trim();

        match cmd.as_str() {
            "commit" => {
                if !limits::is_active() && commits.len() >= MAX_COMMITS {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: "gitGraph exceeds 2000 commits".to_string(),
                    });
                }
                let attrs = parse_attrs(rest, sl.line_no)?;
                let mut explicit_id: Option<String> = None;
                let mut kind = Kind::Normal;
                let mut tags = Vec::new();
                for (k, v) in attrs {
                    match k.as_str() {
                        "id" => explicit_id = Some(v),
                        "tag" => tags.push(v),
                        "type" => kind = parse_commit_kind(&v, sl.line_no)?,
                        _ => {}
                    }
                }
                let id = if let Some(ref eid) = explicit_id {
                    if id_to_commit.contains_key(eid) {
                        return Err(Error::Mermaid {
                            line: Some(sl.line_no),
                            message: format!("commit id `{eid}` already exists"),
                        });
                    }
                    eid.clone()
                } else {
                    next_auto_id(&id_to_commit)
                };
                let parents: Vec<usize> = branches[current].head.into_iter().collect();
                if limits::is_active() {
                    limits::charge_nodes_diagram(
                        "mermaid",
                        Some(sl.line_no),
                        1,
                        "Mermaid git commit",
                    )?;
                    if !parents.is_empty() {
                        limits::charge_edges_diagram(
                            "mermaid",
                            Some(sl.line_no),
                            parents.len(),
                            "Mermaid git link",
                        )?;
                    }
                }
                let idx = commits.len();
                commits.push(Commit {
                    label: explicit_id,
                    branch: current,
                    parents,
                    kind,
                    tags,
                    cherry_source: None,
                });
                id_to_commit.insert(id, idx);
                branches[current].head = Some(idx);
            }
            "branch" => {
                let (name, after) = split_name_and_rest(rest, sl.line_no)?;
                if name.is_empty() {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: "gitGraph branch needs a name".to_string(),
                    });
                }
                if branches.iter().any(|b| b.name == name) {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: format!("branch `{name}` already exists"),
                    });
                }
                let attrs = parse_attrs(after, sl.line_no)?;
                let mut order = None;
                for (k, v) in attrs {
                    if k == "order" {
                        let parsed = v.parse::<u32>().map_err(|_| Error::Mermaid {
                            line: Some(sl.line_no),
                            message: format!("invalid branch order `{v}`"),
                        })?;
                        order = Some(parsed);
                    }
                }
                let created = branches.len();
                let head = branches[current].head;
                branches.push(Branch {
                    name,
                    order,
                    created,
                    head,
                });
                current = created;
            }
            "checkout" | "switch" => {
                let (name, _) = split_name_and_rest(rest, sl.line_no)?;
                let Some(idx) = branches.iter().position(|b| b.name == name) else {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: format!("branch `{name}` does not exist"),
                    });
                };
                current = idx;
            }
            "merge" => {
                if !limits::is_active() && commits.len() >= MAX_COMMITS {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: "gitGraph exceeds 2000 commits".to_string(),
                    });
                }
                let (name, after) = split_name_and_rest(rest, sl.line_no)?;
                let Some(src_branch) = branches.iter().position(|b| b.name == name) else {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: format!("branch `{name}` does not exist"),
                    });
                };
                if src_branch == current {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: format!("cannot merge branch `{name}` into itself"),
                    });
                }
                let Some(src_head) = branches[src_branch].head else {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: format!("branch `{name}` has no commits to merge"),
                    });
                };
                if branches[current].head == Some(src_head) {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: format!("branch `{name}` is already up to date"),
                    });
                }
                let attrs = parse_attrs(after, sl.line_no)?;
                let mut explicit_id: Option<String> = None;
                let mut kind = Kind::Merge;
                let mut tags = Vec::new();
                for (k, v) in attrs {
                    match k.as_str() {
                        "id" => explicit_id = Some(v),
                        "tag" => tags.push(v),
                        "type" => kind = parse_commit_kind(&v, sl.line_no)?,
                        _ => {}
                    }
                }
                let id = if let Some(ref eid) = explicit_id {
                    if id_to_commit.contains_key(eid) {
                        return Err(Error::Mermaid {
                            line: Some(sl.line_no),
                            message: format!("commit id `{eid}` already exists"),
                        });
                    }
                    eid.clone()
                } else {
                    next_auto_id(&id_to_commit)
                };
                let mut parents = Vec::new();
                if let Some(ch) = branches[current].head {
                    parents.push(ch);
                }
                parents.push(src_head);
                if limits::is_active() {
                    limits::charge_nodes_diagram(
                        "mermaid",
                        Some(sl.line_no),
                        1,
                        "Mermaid git commit",
                    )?;
                    limits::charge_edges_diagram(
                        "mermaid",
                        Some(sl.line_no),
                        parents.len(),
                        "Mermaid git link",
                    )?;
                }
                let idx = commits.len();
                commits.push(Commit {
                    label: explicit_id,
                    branch: current,
                    parents,
                    kind,
                    tags,
                    cherry_source: None,
                });
                id_to_commit.insert(id, idx);
                branches[current].head = Some(idx);
            }
            "cherry-pick" => {
                if !limits::is_active() && commits.len() >= MAX_COMMITS {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: "gitGraph exceeds 2000 commits".to_string(),
                    });
                }
                let attrs = parse_attrs(rest, sl.line_no)?;
                let mut target_id: Option<String> = None;
                let mut tags = Vec::new();
                for (k, v) in attrs {
                    match k.as_str() {
                        "id" => target_id = Some(v),
                        "tag" => tags.push(v),
                        _ => {}
                    }
                }
                let Some(x) = target_id else {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: "cherry-pick needs an id".to_string(),
                    });
                };
                let Some(&src_idx) = id_to_commit.get(&x) else {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: format!("commit `{x}` does not exist"),
                    });
                };
                if commits[src_idx].branch == current {
                    return Err(Error::Mermaid {
                        line: Some(sl.line_no),
                        message: format!("cannot cherry-pick commit `{x}` onto its own branch"),
                    });
                }
                let id = next_auto_id(&id_to_commit);
                let parents: Vec<usize> = branches[current].head.into_iter().collect();
                if limits::is_active() {
                    limits::charge_nodes_diagram(
                        "mermaid",
                        Some(sl.line_no),
                        1,
                        "Mermaid git commit",
                    )?;
                    limits::charge_edges_diagram(
                        "mermaid",
                        Some(sl.line_no),
                        parents.len() + 1,
                        "Mermaid git link",
                    )?;
                }
                let idx = commits.len();
                commits.push(Commit {
                    label: Some(format!("cherry-pick: {x}")),
                    branch: current,
                    parents,
                    kind: Kind::CherryPick,
                    tags,
                    cherry_source: Some(src_idx),
                });
                id_to_commit.insert(id, idx);
                branches[current].head = Some(idx);
            }
            _ => {
                return Err(Error::Mermaid {
                    line: Some(sl.line_no),
                    message: format!("unknown gitGraph command `{cmd_raw}`"),
                });
            }
        }
    }

    if commits.is_empty() {
        return Err(Error::Mermaid {
            line: lines.first().map(|l| l.line_no),
            message: "gitGraph has no commits".to_string(),
        });
    }

    Ok(ParsedGitGraph { branches, commits })
}

fn elbow_vh(x1: f32, y1: f32, x2: f32, y2: f32) -> String {
    let dy = y2 - y1;
    let dx = x2 - x1;
    if dy == 0.0 || dx <= 0.0 {
        return format!(
            "M {} {} L {} {}",
            format_float(x1),
            format_float(y1),
            format_float(x2),
            format_float(y2)
        );
    }
    let s = dy.signum();
    let r = 10.0_f32.min(dy.abs() * 0.5).min(dx * 0.5);
    format!(
        "M {} {} L {} {} Q {} {} {} {} L {} {}",
        format_float(x1),
        format_float(y1),
        format_float(x1),
        format_float(y2 - s * r),
        format_float(x1),
        format_float(y2),
        format_float(x1 + r),
        format_float(y2),
        format_float(x2),
        format_float(y2),
    )
}

fn elbow_hv(x1: f32, y1: f32, x2: f32, y2: f32) -> String {
    let dy = y2 - y1;
    let dx = x2 - x1;
    if dy == 0.0 || dx <= 0.0 {
        return format!(
            "M {} {} L {} {}",
            format_float(x1),
            format_float(y1),
            format_float(x2),
            format_float(y2)
        );
    }
    let s = dy.signum();
    let r = 10.0_f32.min(dy.abs() * 0.5).min(dx * 0.5);
    format!(
        "M {} {} L {} {} Q {} {} {} {} L {} {}",
        format_float(x1),
        format_float(y1),
        format_float(x2 - r),
        format_float(y1),
        format_float(x2),
        format_float(y1),
        format_float(x2),
        format_float(y1 + s * r),
        format_float(x2),
        format_float(y2),
    )
}

pub(crate) fn render(
    chart: &MermaidChart,
    theme_name: &str,
    fm_title: Option<&str>,
    lines: &[SourceLine],
) -> Result<(String, f32, f32)> {
    let parsed = parse_git_graph(lines)?;
    let (theme, palette) = chart.resolve_theme_and_palette(theme_name);
    let font_family = chart.resolved_font_family(&theme);

    let title_text = if !chart.base.title.text.is_empty() {
        Some(chart.base.title.text.clone())
    } else {
        fm_title.map(str::to_string)
    };
    let header_h = super::compute_header_height(chart, title_text.as_deref(), &theme);

    let mut has_own_commit = vec![false; parsed.branches.len()];
    for c in &parsed.commits {
        has_own_commit[c.branch] = true;
    }

    let mut shown_branches: Vec<(usize, u32, usize)> = parsed
        .branches
        .iter()
        .enumerate()
        .filter(|(idx, b)| b.name == "main" || has_own_commit[*idx])
        .map(|(idx, b)| {
            let eff_order = if b.name == "main" {
                Some(b.order.unwrap_or(0))
            } else {
                b.order
            };
            (idx, eff_order.unwrap_or(u32::MAX), b.created)
        })
        .collect();
    shown_branches.sort_by_key(|&(idx, ord, created)| {
        let is_unord = ord == u32::MAX
            && parsed.branches[idx].order.is_none()
            && parsed.branches[idx].name != "main";
        (is_unord, ord, created)
    });

    let mut lane_of_branch = vec![0_usize; parsed.branches.len()];
    for (lane, &(b_idx, _, _)) in shown_branches.iter().enumerate() {
        lane_of_branch[b_idx] = lane;
    }

    let lane_colors: Vec<Color> = (0..shown_branches.len())
        .map(|lane| {
            chart
                .theme_var_color(&format!("git{lane}"))
                .unwrap_or_else(|| {
                    if theme.series.colors.is_empty() {
                        palette.accent
                    } else {
                        theme.series.colors[lane % theme.series.colors.len()]
                    }
                })
        })
        .collect();

    let label_w = shown_branches
        .iter()
        .map(|&(b_idx, _, _)| {
            measure_text_width_family(&font_family, BRANCH_FONT, &parsed.branches[b_idx].name)
                .map(|b| b.width() + 20.0)
                .unwrap_or(44.0)
        })
        .fold(44.0_f32, f32::max);

    let n_commits = parsed.commits.len();
    let lanes = shown_branches.len().max(1);
    let lane0_max_tags = parsed
        .commits
        .iter()
        .filter(|c| lane_of_branch[c.branch] == 0)
        .map(|c| c.tags.len())
        .max()
        .unwrap_or(0);
    let top_pad = if lane0_max_tags > 1 {
        TOP_PAD.max(4.0 + R + 20.0 + (lane0_max_tags - 1) as f32 * 18.0)
    } else {
        TOP_PAD
    };

    let full_label_widths: Vec<f32> = parsed
        .commits
        .iter()
        .map(|c| {
            c.label
                .as_deref()
                .map(|lbl| {
                    measure_text_width_family(&font_family, LABEL_FONT, lbl)
                        .map(|b| b.width())
                        .unwrap_or(24.0)
                })
                .unwrap_or(0.0)
        })
        .collect();
    let shown_labels: Vec<Option<(String, f32)>> = parsed
        .commits
        .iter()
        .enumerate()
        .map(|(idx, c)| {
            let label = c.label.as_deref()?;
            let lane = lane_of_branch[c.branch];
            let full_w = full_label_widths[idx];
            let prev_idx = (0..idx).rev().find(|&p| {
                lane_of_branch[parsed.commits[p].branch] == lane
                    && parsed.commits[p].label.is_some()
            });
            let next_idx = ((idx + 1)..n_commits).find(|&q| {
                lane_of_branch[parsed.commits[q].branch] == lane
                    && parsed.commits[q].label.is_some()
            });
            let avail_left = if let Some(p) = prev_idx {
                let dist = (idx - p) as f32 * COMMIT_GAP;
                let p_half = (full_label_widths[p] * 0.5 + 3.0).min((dist - 4.0) * 0.5);
                dist - p_half - 4.0
            } else {
                LEFT_GAP + idx as f32 * COMMIT_GAP + COMMIT_GAP * 0.5 - 8.0
            };
            let avail_right = if let Some(q) = next_idx {
                let dist = (q - idx) as f32 * COMMIT_GAP;
                let q_half = (full_label_widths[q] * 0.5 + 3.0).min((dist - 4.0) * 0.5);
                dist - q_half - 4.0
            } else {
                full_w * 0.5 + 4.0
            };
            let max_w = (2.0 * avail_left.min(avail_right)).max(COMMIT_GAP - 4.0);
            let shown = text_ellipsis(&font_family, LABEL_FONT, label, max_w);
            let lw = measure_text_width_family(&font_family, LABEL_FONT, &shown)
                .map(|b| b.width())
                .unwrap_or(24.0);
            Some((shown, lw))
        })
        .collect();

    let tag_widths: Vec<Vec<f32>> = parsed
        .commits
        .iter()
        .map(|c| {
            c.tags
                .iter()
                .map(|tag| {
                    measure_text_width_family(&font_family, TAG_FONT, tag)
                        .map(|b| b.width())
                        .unwrap_or(20.0)
                })
                .collect()
        })
        .collect();

    let base_inner_w = label_w + LEFT_GAP + n_commits as f32 * COMMIT_GAP;
    let mut max_right = base_inner_w;
    for (idx, tags) in tag_widths.iter().enumerate() {
        let cx = label_w + LEFT_GAP + idx as f32 * COMMIT_GAP + COMMIT_GAP * 0.5;
        if let Some((_, lw)) = &shown_labels[idx] {
            max_right = max_right.max(cx + lw * 0.5 + 3.0 + 8.0);
        }
        for &tw in tags {
            max_right = max_right.max(cx + tw * 0.5 + 5.0 + 8.0);
        }
    }

    let (content_w, center_shift) =
        super::compute_canvas_width(chart, title_text.as_deref(), &theme, max_right);
    let content_h = chart.base.margin.top
        + header_h
        + top_pad
        + (lanes - 1) as f32 * LANE_GAP
        + BOTTOM_PAD
        + chart.base.margin.bottom;

    let (mut canvas, out_w, out_h) = super::create_scaled_canvas(chart, content_w, content_h);
    if !palette.bg.is_transparent() || super::super::adaptive::in_dual_pass_mode() {
        canvas.rect(Rect {
            fill: Some(palette.bg.into()),
            left: 0.0,
            top: 0.0,
            width: content_w,
            height: content_h,
            ..Default::default()
        });
    }
    super::draw_header(&mut canvas, chart, title_text.as_deref(), &theme, content_w);

    let mut cc = canvas.child(super::super::util::Box {
        left: chart.base.margin.left + center_shift,
        top: chart.base.margin.top + header_h,
        right: chart.base.margin.right,
        bottom: chart.base.margin.bottom,
    });

    let inner_right = max_right.max(label_w + 16.0);
    for (lane, &(b_idx, _, _)) in shown_branches.iter().enumerate() {
        let y = top_pad + lane as f32 * LANE_GAP;
        let branch_name = &parsed.branches[b_idx].name;
        let lane_group = open_diagram_group(&mut cc, &chart.base, Some(0), Some(branch_name));
        cc.line(Line {
            color: Some(palette.subgraph_stroke),
            stroke_width: 1.0,
            left: label_w + 8.0,
            top: y,
            right: inner_right,
            bottom: y,
            stroke_dash_array: Some("4,4".to_string()),
            ..Default::default()
        });

        let lc = lane_colors[lane];
        cc.rect(Rect {
            left: 0.0,
            top: y - BRANCH_LABEL_H * 0.5,
            width: label_w,
            height: BRANCH_LABEL_H,
            rx: Some(4.0),
            ry: Some(4.0),
            fill: Some(lc.into()),
            ..Default::default()
        });
        let fg = chart
            .theme_var_color(&format!("gitBranchLabel{lane}"))
            .unwrap_or_else(|| {
                if lc.is_light() {
                    palette.text_color
                } else {
                    Color::white()
                }
            });
        cc.text(Text {
            text: branch_name.clone(),
            font_family: Some(font_family.clone()),
            font_size: Some(BRANCH_FONT),
            font_color: Some(fg),
            font_weight: Some("bold".to_string()),
            x: Some(label_w * 0.5),
            y: Some(y),
            text_anchor: Some("middle".to_string()),
            dominant_baseline: Some("central".to_string()),
            ..Default::default()
        });
        close_diagram_group(&mut cc, lane_group);
    }

    let commit_pos = |idx: usize| -> (f32, f32, usize) {
        let lane = lane_of_branch[parsed.commits[idx].branch];
        let x = label_w + LEFT_GAP + idx as f32 * COMMIT_GAP + COMMIT_GAP * 0.5;
        let y = top_pad + lane as f32 * LANE_GAP;
        (x, y, lane)
    };

    for (idx, c) in parsed.commits.iter().enumerate() {
        let (cx, cy, c_lane) = commit_pos(idx);
        let edge_group = open_diagram_group(&mut cc, &chart.base, Some(1 + idx), None);
        for (pi, &p_idx) in c.parents.iter().enumerate() {
            let (px, py, p_lane) = commit_pos(p_idx);
            let (d, color) = if p_lane == c_lane {
                (
                    format!(
                        "M {} {} L {} {}",
                        format_float(px),
                        format_float(py),
                        format_float(cx),
                        format_float(cy)
                    ),
                    lane_colors[c_lane],
                )
            } else if pi == 0 {
                (elbow_vh(px, py, cx, cy), lane_colors[c_lane])
            } else {
                (elbow_hv(px, py, cx, cy), lane_colors[p_lane])
            };
            cc.raw_path(RawPath {
                d,
                stroke: Some(color),
                stroke_width: 2.0,
                fill: None,
                stroke_linecap: Some("round"),
                ..Default::default()
            });
        }
        if let Some(src_idx) = c.cherry_source {
            let (sx, sy, _) = commit_pos(src_idx);
            cc.raw_path(RawPath {
                d: elbow_vh(sx, sy, cx, cy),
                stroke: Some(palette.muted_text),
                stroke_width: 1.5,
                fill: None,
                stroke_dash_array: Some("4,3".to_string()),
                stroke_linecap: Some("round"),
                ..Default::default()
            });
        }
        close_diagram_group(&mut cc, edge_group);
    }

    let bg = palette.opaque_bg;
    for (idx, c) in parsed.commits.iter().enumerate() {
        let (cx, cy, lane) = commit_pos(idx);
        let col = lane_colors[lane];
        let branch_name = &parsed.branches[c.branch].name;
        let commit_id = c.label.as_deref().unwrap_or("commit");
        let commit_tip = if c.tags.is_empty() {
            format!("{commit_id} ({branch_name})")
        } else {
            format!("{commit_id} [{}] ({branch_name})", c.tags.join(", "))
        };
        let commit_group =
            open_diagram_group(&mut cc, &chart.base, Some(1 + idx), Some(&commit_tip));
        match c.kind {
            Kind::Normal => {
                cc.circle(Circle {
                    cx,
                    cy,
                    r: R,
                    fill: Some(col),
                    stroke_color: Some(bg),
                    stroke_width: 2.0,
                    ..Default::default()
                });
            }
            Kind::Merge => {
                cc.circle(Circle {
                    cx,
                    cy,
                    r: R,
                    fill: Some(col),
                    stroke_color: Some(bg),
                    stroke_width: 2.0,
                    ..Default::default()
                });
                cc.circle(Circle {
                    cx,
                    cy,
                    r: R * 0.45,
                    fill: Some(bg),
                    stroke_color: None,
                    stroke_width: 0.0,
                    ..Default::default()
                });
            }
            Kind::Reverse => {
                cc.circle(Circle {
                    cx,
                    cy,
                    r: R,
                    fill: Some(col),
                    stroke_color: Some(bg),
                    stroke_width: 2.0,
                    ..Default::default()
                });
                let d = R * 0.5;
                cc.line(Line {
                    color: Some(bg),
                    stroke_width: 2.0,
                    left: cx - d,
                    top: cy - d,
                    right: cx + d,
                    bottom: cy + d,
                    ..Default::default()
                });
                cc.line(Line {
                    color: Some(bg),
                    stroke_width: 2.0,
                    left: cx - d,
                    top: cy + d,
                    right: cx + d,
                    bottom: cy - d,
                    ..Default::default()
                });
            }
            Kind::Highlight => {
                cc.rect(Rect {
                    left: cx - R,
                    top: cy - R,
                    width: 2.0 * R,
                    height: 2.0 * R,
                    fill: Some(col.into()),
                    color: Some(bg),
                    stroke_width: Some(2.0),
                    ..Default::default()
                });
                let hr = R * 0.45;
                cc.rect(Rect {
                    left: cx - hr,
                    top: cy - hr,
                    width: 2.0 * hr,
                    height: 2.0 * hr,
                    fill: Some(bg.into()),
                    ..Default::default()
                });
            }
            Kind::CherryPick => {
                cc.circle(Circle {
                    cx,
                    cy,
                    r: R,
                    fill: Some(bg),
                    stroke_color: Some(col),
                    stroke_width: 2.5,
                    ..Default::default()
                });
            }
        }

        if let Some((shown, lw)) = &shown_labels[idx] {
            let shown = shown.clone();
            let lw = *lw;
            let ly = cy + R + 12.0;
            let commit_lbl_bg = chart.theme_var_color("commitLabelBackground").unwrap_or(bg);
            let commit_lbl_fg = chart
                .theme_var_color("commitLabelColor")
                .unwrap_or(palette.muted_text);
            cc.rect(Rect {
                left: cx - lw * 0.5 - 3.0,
                top: ly - LABEL_FONT * 0.5 - 1.5,
                width: lw + 6.0,
                height: LABEL_FONT + 3.0,
                rx: Some(2.0),
                ry: Some(2.0),
                fill: Some(commit_lbl_bg.into()),
                ..Default::default()
            });
            cc.text(Text {
                text: shown,
                font_family: Some(font_family.clone()),
                font_size: Some(LABEL_FONT),
                font_color: Some(commit_lbl_fg),
                x: Some(cx),
                y: Some(ly),
                text_anchor: Some("middle".to_string()),
                dominant_baseline: Some("central".to_string()),
                ..Default::default()
            });
        }

        let tag_bg = chart
            .theme_var_color("tagLabelBackground")
            .unwrap_or(palette.note_fill);
        let tag_border = chart
            .theme_var_color("tagLabelBorder")
            .unwrap_or(palette.note_stroke);
        let tag_fg = chart
            .theme_var_color("tagLabelColor")
            .unwrap_or(palette.note_text_color);
        for (k, tag) in c.tags.iter().enumerate() {
            let tw = tag_widths[idx][k];
            let rect_top = cy - R - 20.0 - k as f32 * 18.0;
            cc.rect(Rect {
                left: cx - tw * 0.5 - 5.0,
                top: rect_top,
                width: tw + 10.0,
                height: 15.0,
                rx: Some(3.0),
                ry: Some(3.0),
                fill: Some(tag_bg.into()),
                color: Some(tag_border),
                stroke_width: Some(1.0),
                ..Default::default()
            });
            cc.text(Text {
                text: tag.clone(),
                font_family: Some(font_family.clone()),
                font_size: Some(TAG_FONT),
                font_color: Some(tag_fg),
                x: Some(cx),
                y: Some(rect_top + 7.5),
                text_anchor: Some("middle".to_string()),
                dominant_baseline: Some("central".to_string()),
                ..Default::default()
            });
        }
        close_diagram_group(&mut cc, commit_group);
    }

    let svg = finish_diagram_svg(&chart.base, &canvas)?;
    Ok((svg, out_w, out_h))
}
