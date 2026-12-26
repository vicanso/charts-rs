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

//! Transpiler from `go mod graph` output (`<module@ver> <dep@ver>`) to a
//! deduplicated Graphviz DOT `digraph`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use super::SourceFormat;
use super::common::{
    IdRegistry, charge_source_edges, charge_source_nodes, diagram_err, escape_dot_quoted,
    prepare_input,
};
use crate::Result;

const MAX_GO_NODES: usize = 3_500;

fn is_valid_go_module_token(tok: &str) -> bool {
    !tok.is_empty()
        && !tok.starts_with('{')
        && !tok.starts_with('[')
        && !tok.starts_with('<')
        && tok.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '.' | '/' | '-' | '_' | '@' | '+' | ':' | '~')
        })
}

fn format_go_label(raw: &str) -> String {
    if let Some((module, ver)) = raw.split_once('@') {
        format!(
            "{}\\n@{}",
            escape_dot_quoted(module),
            escape_dot_quoted(ver)
        )
    } else {
        escape_dot_quoted(raw)
    }
}

/// Transpiles `go mod graph` lines into a deduplicated Graphviz DOT `digraph`.
pub(crate) fn transpile(input: &str) -> Result<String> {
    let clean = prepare_input(SourceFormat::GoModGraph, input)?;

    let mut nodes: BTreeSet<String> = BTreeSet::new();
    let mut edges: BTreeSet<(String, String)> = BTreeSet::new();
    let mut root_candidates: BTreeSet<String> = BTreeSet::new();

    for (idx, line) in clean.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.len() != 2
            || !is_valid_go_module_token(parts[0])
            || !is_valid_go_module_token(parts[1])
        {
            return Err(diagram_err(
                SourceFormat::GoModGraph,
                Some(line_no),
                "syntax_error",
                format!("expected `<module[@version]> <dep@version>`, got `{trimmed}`"),
                "Each non-empty line must contain two whitespace-separated module coordinates from `go mod graph`.",
            ));
        }

        let from = parts[0].to_string();
        let to = parts[1].to_string();
        if !from.contains('@') {
            root_candidates.insert(from.clone());
        }
        if crate::charts::limits::is_active() {
            if nodes.insert(from.clone()) {
                charge_source_nodes(SourceFormat::GoModGraph, Some(line_no), 1, "Go module")?;
            }
            if nodes.insert(to.clone()) {
                charge_source_nodes(SourceFormat::GoModGraph, Some(line_no), 1, "Go module")?;
            }
            if edges.insert((from, to)) {
                charge_source_edges(SourceFormat::GoModGraph, Some(line_no), 1, "Go dependency")?;
            }
        } else {
            nodes.insert(from.clone());
            nodes.insert(to.clone());
            edges.insert((from, to));

            if nodes.len() > MAX_GO_NODES {
                return Err(super::common::diagram_err_tagged(
                    SourceFormat::GoModGraph,
                    Some(line_no),
                    crate::charts::error_codes::ErrorCode::LimitExceeded,
                    crate::charts::error_codes::FeatureTag::LimitMaxNodes,
                    format!("`go mod graph` exceeds {MAX_GO_NODES} unique module nodes"),
                    "Filter the dependency lines to a smaller subgraph before visualizing.",
                ));
            }
        }
    }

    if edges.is_empty() {
        return Err(diagram_err(
            SourceFormat::GoModGraph,
            None,
            "empty_input",
            "no dependency edges found in `go mod graph` input",
            "Provide at least one `<module> <dependency@version>` line.",
        ));
    }

    let mut ids = IdRegistry::default();
    let mut dot_ids: BTreeMap<String, String> = BTreeMap::new();
    for node in &nodes {
        dot_ids.insert(node.clone(), ids.intern_dot(node, "mod"));
    }

    let mut out = String::from(
        "digraph go_mod_graph {\n    rankdir=LR;\n    node [shape=box, style=rounded];\n",
    );
    for node in &nodes {
        let dot_id = &dot_ids[node];
        let lbl = format_go_label(node);
        if root_candidates.contains(node) {
            let _ = writeln!(
                out,
                "    {dot_id} [label=\"{lbl}\", style=\"filled,bold,rounded\", fillcolor=\"#dbeafe\", color=\"#2563eb\"];"
            );
        } else {
            let _ = writeln!(out, "    {dot_id} [label=\"{lbl}\"];");
        }
    }
    for (from, to) in &edges {
        let _ = writeln!(out, "    {} -> {};", dot_ids[from], dot_ids[to]);
    }
    out.push_str("}\n");
    Ok(out)
}
