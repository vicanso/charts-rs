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

//! Transpiler from `cargo metadata --format-version 1` JSON to Graphviz DOT
//! `digraph`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde_json::Value;

use super::SourceFormat;
use super::common::{
    IdRegistry, charge_source_edges, charge_source_nodes, check_json_depth, diagram_err,
    escape_dot_quoted, json_parse_err, prepare_input,
};
use crate::Result;

const MAX_CARGO_PACKAGES: usize = 3_500;

#[derive(Clone, Debug)]
struct PkgInfo {
    name: String,
    version: String,
    is_workspace: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum DepEdgeKind {
    Normal,
    DevOrBuild,
}

fn format_cargo_pkg_label(pkg: &PkgInfo) -> String {
    if pkg.version.is_empty() {
        escape_dot_quoted(&pkg.name)
    } else {
        format!(
            "{}\\n{}",
            escape_dot_quoted(&pkg.name),
            escape_dot_quoted(&pkg.version)
        )
    }
}

fn insert_cargo_edge(
    edges: &mut BTreeSet<(String, String, DepEdgeKind)>,
    edge: (String, String, DepEdgeKind),
) -> Result<()> {
    if edges.insert(edge) {
        charge_source_edges(SourceFormat::CargoMetadata, Some(1), 1, "Cargo dependency")?;
    }
    Ok(())
}

/// Transpiles `cargo metadata --format-version 1` JSON into Graphviz DOT `digraph`.
pub(crate) fn transpile(input: &str) -> Result<String> {
    let clean = prepare_input(SourceFormat::CargoMetadata, input)?;
    let doc: Value = serde_json::from_str(clean).map_err(|err| {
        json_parse_err(
            SourceFormat::CargoMetadata,
            &err,
            "Provide valid JSON produced by `cargo metadata --format-version 1`.",
        )
    })?;
    check_json_depth(SourceFormat::CargoMetadata, &doc)?;

    let Some(root) = doc.as_object() else {
        return Err(diagram_err(
            SourceFormat::CargoMetadata,
            Some(1),
            "invalid_cargo_metadata",
            "Cargo metadata JSON root must be an object",
            "Pass output of `cargo metadata --format-version 1`.",
        ));
    };

    let Some(packages_arr) = root.get("packages").and_then(Value::as_array) else {
        return Err(diagram_err(
            SourceFormat::CargoMetadata,
            Some(1),
            "invalid_cargo_metadata",
            "missing `packages` array in Cargo metadata JSON",
            "Provide JSON containing `packages` (and optionally `workspace_members` and `resolve`).",
        ));
    };

    if packages_arr.is_empty() {
        return Err(diagram_err(
            SourceFormat::CargoMetadata,
            Some(1),
            "no_packages",
            "Cargo metadata `packages` array is empty",
            "Include at least one package entry in `packages`.",
        ));
    }

    if crate::charts::limits::is_active() {
        charge_source_nodes(
            SourceFormat::CargoMetadata,
            Some(1),
            packages_arr.len(),
            "Cargo package",
        )?;
    } else if packages_arr.len() > MAX_CARGO_PACKAGES {
        return Err(super::common::diagram_err_tagged(
            SourceFormat::CargoMetadata,
            Some(1),
            crate::charts::error_codes::ErrorCode::LimitExceeded,
            crate::charts::error_codes::FeatureTag::LimitMaxNodes,
            format!(
                "Cargo metadata contains {} packages (exceeds limit of {MAX_CARGO_PACKAGES})",
                packages_arr.len()
            ),
            "Filter to a smaller crate subgraph with `cargo metadata --filter-platform` or `--no-deps`.",
        ));
    }

    let mut workspace_ids: BTreeSet<String> = BTreeSet::new();
    if let Some(ws) = root.get("workspace_members").and_then(Value::as_array) {
        for member in ws {
            if let Some(id) = member.as_str() {
                workspace_ids.insert(id.to_string());
            }
        }
    }
    if workspace_ids.is_empty()
        && let Some(root_pkg) = root
            .get("resolve")
            .and_then(|r| r.get("root"))
            .and_then(Value::as_str)
    {
        workspace_ids.insert(root_pkg.to_string());
    }

    let mut packages: BTreeMap<String, PkgInfo> = BTreeMap::new();
    let mut name_to_ids: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut raw_packages_for_fallback = Vec::new();

    for pkg in packages_arr {
        let Some(obj) = pkg.as_object() else {
            continue;
        };
        let Some(name) = obj.get("name").and_then(Value::as_str) else {
            continue;
        };
        let version = obj
            .get("version")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let id = obj
            .get("id")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| format!("{name}@{version}"));
        let is_workspace = workspace_ids.contains(&id);
        packages.insert(
            id.clone(),
            PkgInfo {
                name: name.to_string(),
                version,
                is_workspace,
            },
        );
        name_to_ids
            .entry(name.to_string())
            .or_default()
            .push(id.clone());
        raw_packages_for_fallback.push((id, obj));
    }

    if packages.is_empty() {
        return Err(diagram_err(
            SourceFormat::CargoMetadata,
            Some(1),
            "no_packages",
            "no valid package objects found in `packages`",
            "Each item in `packages` must have at least a string `name`.",
        ));
    }

    let mut edges: BTreeSet<(String, String, DepEdgeKind)> = BTreeSet::new();

    if let Some(nodes) = root
        .get("resolve")
        .and_then(|r| r.get("nodes"))
        .and_then(Value::as_array)
    {
        for node in nodes {
            let Some(from_id) = node.get("id").and_then(Value::as_str) else {
                continue;
            };
            if !packages.contains_key(from_id) {
                continue;
            }
            if let Some(deps) = node.get("deps").and_then(Value::as_array) {
                for dep in deps {
                    let Some(to_id) = dep.get("pkg").and_then(Value::as_str) else {
                        continue;
                    };
                    if !packages.contains_key(to_id) {
                        continue;
                    }
                    let is_normal =
                        dep.get("dep_kinds")
                            .and_then(Value::as_array)
                            .is_none_or(|kinds| {
                                kinds.is_empty()
                                    || kinds
                                        .iter()
                                        .any(|k| k.get("kind").is_none_or(Value::is_null))
                            });
                    let kind = if is_normal {
                        DepEdgeKind::Normal
                    } else {
                        DepEdgeKind::DevOrBuild
                    };
                    insert_cargo_edge(&mut edges, (from_id.to_string(), to_id.to_string(), kind))?;
                }
            } else if let Some(dep_ids) = node.get("dependencies").and_then(Value::as_array) {
                for dep_id in dep_ids {
                    if let Some(to_id) = dep_id.as_str()
                        && packages.contains_key(to_id)
                    {
                        insert_cargo_edge(
                            &mut edges,
                            (from_id.to_string(), to_id.to_string(), DepEdgeKind::Normal),
                        )?;
                    }
                }
            }
        }
    } else {
        // Fallback when `resolve` is null (e.g. `cargo metadata --no-deps`)
        for (from_id, obj) in raw_packages_for_fallback {
            if let Some(deps) = obj.get("dependencies").and_then(Value::as_array) {
                for dep in deps {
                    let Some(dep_name) = dep.get("name").and_then(Value::as_str) else {
                        continue;
                    };
                    let is_normal = dep.get("kind").is_none_or(Value::is_null);
                    let kind = if is_normal {
                        DepEdgeKind::Normal
                    } else {
                        DepEdgeKind::DevOrBuild
                    };
                    if let Some(targets) = name_to_ids.get(dep_name) {
                        for to_id in targets {
                            insert_cargo_edge(&mut edges, (from_id.clone(), to_id.clone(), kind))?;
                        }
                    }
                }
            }
        }
    }

    let mut ids = IdRegistry::default();
    let mut dot_ids: BTreeMap<String, String> = BTreeMap::new();
    for (pkg_id, pkg) in &packages {
        let hint = if pkg.version.is_empty() {
            pkg.name.clone()
        } else {
            format!("{}_{}", pkg.name, pkg.version)
        };
        dot_ids.insert(pkg_id.clone(), ids.intern_dot(&hint, "crate"));
    }

    let mut out = String::from(
        "digraph cargo_metadata {\n    rankdir=LR;\n    node [shape=box, style=rounded];\n",
    );

    let has_workspace = packages.values().any(|p| p.is_workspace);
    if has_workspace {
        out.push_str("    subgraph cluster_workspace {\n        label=\"Workspace\";\n");
        for (pkg_id, pkg) in packages.iter().filter(|(_, p)| p.is_workspace) {
            let dot_id = &dot_ids[pkg_id];
            let lbl = format_cargo_pkg_label(pkg);
            let _ = writeln!(
                out,
                "        {dot_id} [label=\"{lbl}\", style=\"filled,bold,rounded\", fillcolor=\"#dbeafe\", color=\"#2563eb\"];"
            );
        }
        out.push_str("    }\n");
    }

    for (pkg_id, pkg) in packages.iter().filter(|(_, p)| !p.is_workspace) {
        let dot_id = &dot_ids[pkg_id];
        let lbl = format_cargo_pkg_label(pkg);
        let _ = writeln!(out, "    {dot_id} [label=\"{lbl}\"];");
    }

    for (from_id, to_id, kind) in &edges {
        let from_dot = &dot_ids[from_id];
        let to_dot = &dot_ids[to_id];
        match kind {
            DepEdgeKind::Normal => {
                let _ = writeln!(out, "    {from_dot} -> {to_dot};");
            }
            DepEdgeKind::DevOrBuild => {
                let _ = writeln!(out, "    {from_dot} -> {to_dot} [style=dashed];");
            }
        }
    }

    out.push_str("}\n");
    Ok(out)
}
