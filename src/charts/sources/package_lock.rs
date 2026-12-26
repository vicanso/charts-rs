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

//! Transpiler from npm `package-lock.json` (v1 `dependencies` tree and v2/v3
//! `packages` tree) to Graphviz DOT `digraph`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde_json::{Map, Value};

use super::SourceFormat;
use super::common::{
    IdRegistry, charge_source_edges, charge_source_nodes, check_json_depth, check_source_nesting,
    diagram_err, escape_dot_quoted, json_parse_err, prepare_input,
};
use crate::Result;

const MAX_NPM_NODES: usize = 3_500;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct NpmNodeKey {
    name: String,
    version: String,
}

#[derive(Clone, Debug)]
struct NpmNodeMeta {
    is_root: bool,
    is_workspace: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum NpmEdgeKind {
    Runtime,
    Dev,
}

#[derive(Default)]
struct LockGraph {
    nodes: BTreeMap<NpmNodeKey, NpmNodeMeta>,
    edges: BTreeSet<(NpmNodeKey, NpmNodeKey, NpmEdgeKind)>,
}

impl LockGraph {
    fn add_node(&mut self, key: NpmNodeKey, is_root: bool, is_workspace: bool) -> Result<()> {
        if crate::charts::limits::is_active() && !self.nodes.contains_key(&key) {
            charge_source_nodes(SourceFormat::PackageLock, Some(1), 1, "npm package")?;
        }
        let entry = self.nodes.entry(key).or_insert(NpmNodeMeta {
            is_root,
            is_workspace,
        });
        entry.is_root |= is_root;
        entry.is_workspace |= is_workspace;
        Ok(())
    }

    fn add_edge(&mut self, from: NpmNodeKey, to: NpmNodeKey, kind: NpmEdgeKind) -> Result<()> {
        if self.edges.insert((from, to, kind)) && crate::charts::limits::is_active() {
            charge_source_edges(SourceFormat::PackageLock, Some(1), 1, "npm dependency")?;
        }
        Ok(())
    }
}

fn package_name_from_path(path: &str) -> String {
    if let Some((_, tail)) = path.rsplit_once("node_modules/") {
        tail.to_string()
    } else {
        path.to_string()
    }
}

fn resolve_v2_target(
    packages: &Map<String, Value>,
    from_path: &str,
    dep_name: &str,
) -> Option<String> {
    let mut prefix = from_path;
    loop {
        let candidate = if prefix.is_empty() {
            format!("node_modules/{dep_name}")
        } else {
            format!("{prefix}/node_modules/{dep_name}")
        };
        if let Some(entry) = packages.get(&candidate) {
            if entry.get("link").and_then(Value::as_bool) == Some(true)
                && let Some(resolved) = entry.get("resolved").and_then(Value::as_str)
                && packages.contains_key(resolved)
            {
                return Some(resolved.to_string());
            }
            return Some(candidate);
        }
        if prefix.is_empty() {
            break;
        }
        prefix = match prefix.rsplit_once("/node_modules/") {
            Some((parent, _)) => parent,
            None => "",
        };
    }
    None
}

fn parse_v2_v3(root: &Map<String, Value>, packages: &Map<String, Value>) -> Result<LockGraph> {
    let mut graph = LockGraph::default();
    let root_name = root.get("name").and_then(Value::as_str).unwrap_or("root");
    let root_ver = root.get("version").and_then(Value::as_str).unwrap_or("");

    let mut path_to_key: BTreeMap<String, NpmNodeKey> = BTreeMap::new();
    for (path, val) in packages {
        let Some(obj) = val.as_object() else {
            continue;
        };
        if obj.get("link").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let is_root = path.is_empty();
        let is_workspace = !is_root && !path.contains("node_modules/");
        let name = obj
            .get("name")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| {
                if is_root {
                    root_name.to_string()
                } else {
                    package_name_from_path(path)
                }
            });
        let version = obj
            .get("version")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| {
                if is_root {
                    root_ver.to_string()
                } else {
                    String::new()
                }
            });
        let key = NpmNodeKey { name, version };
        path_to_key.insert(path.clone(), key.clone());
        graph.add_node(key, is_root, is_workspace)?;
    }

    for (path, val) in packages {
        let Some(from_key) = path_to_key.get(path).cloned() else {
            continue;
        };
        let Some(obj) = val.as_object() else {
            continue;
        };
        let is_root_or_ws = path.is_empty() || !path.contains("node_modules/");
        let sections: &[(&str, NpmEdgeKind)] = if is_root_or_ws {
            &[
                ("dependencies", NpmEdgeKind::Runtime),
                ("optionalDependencies", NpmEdgeKind::Runtime),
                ("peerDependencies", NpmEdgeKind::Runtime),
                ("devDependencies", NpmEdgeKind::Dev),
            ]
        } else {
            &[
                ("dependencies", NpmEdgeKind::Runtime),
                ("optionalDependencies", NpmEdgeKind::Runtime),
            ]
        };

        for &(sec_key, edge_kind) in sections {
            let Some(deps_map) = obj.get(sec_key).and_then(Value::as_object) else {
                continue;
            };
            for (dep_name, dep_spec) in deps_map {
                let to_key = if let Some(target_path) = resolve_v2_target(packages, path, dep_name)
                    && let Some(resolved_key) = path_to_key.get(&target_path)
                {
                    resolved_key.clone()
                } else {
                    let spec = dep_spec.as_str().unwrap_or("").to_string();
                    let stub = NpmNodeKey {
                        name: dep_name.clone(),
                        version: spec,
                    };
                    graph.add_node(stub.clone(), false, false)?;
                    stub
                };
                graph.add_edge(from_key.clone(), to_key, edge_kind)?;
            }
        }
    }

    Ok(graph)
}

struct V1Node {
    key: NpmNodeKey,
    is_dev: bool,
    requires: Vec<(String, String)>,
    children: BTreeMap<String, usize>,
    parent: Option<usize>,
}

fn collect_v1_tree(
    deps: &Map<String, Value>,
    parent: Option<usize>,
    nodes: &mut Vec<V1Node>,
    depth: usize,
) -> Result<BTreeMap<String, usize>> {
    let mut map = BTreeMap::new();
    for (name, val) in deps {
        let Some(obj) = val.as_object() else {
            continue;
        };
        check_source_nesting(
            SourceFormat::PackageLock,
            Some(1),
            depth + 1,
            "package-lock dependency",
        )?;
        if let Some(limits) = crate::charts::limits::active_limits()
            && nodes.len() >= limits.max_nodes
        {
            return Err(super::common::diagram_err_tagged(
                SourceFormat::PackageLock,
                Some(1),
                crate::charts::error_codes::ErrorCode::LimitExceeded,
                crate::charts::error_codes::FeatureTag::LimitMaxNodes,
                format!(
                    "npm package count ({}) exceeds max_nodes ({})",
                    nodes.len() + 1,
                    limits.max_nodes
                ),
                format!(
                    "reduce npm package count to <= {} or increase `RenderLimits::max_nodes`",
                    limits.max_nodes
                ),
            ));
        }
        let version = obj
            .get("version")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let is_dev = obj.get("dev").and_then(Value::as_bool) == Some(true);
        let mut requires = Vec::new();
        if let Some(req_map) = obj.get("requires").and_then(Value::as_object) {
            for (rn, rv) in req_map {
                requires.push((rn.clone(), rv.as_str().unwrap_or("").to_string()));
            }
        }
        let idx = nodes.len();
        nodes.push(V1Node {
            key: NpmNodeKey {
                name: name.clone(),
                version,
            },
            is_dev,
            requires,
            children: BTreeMap::new(),
            parent,
        });
        if let Some(nested) = obj.get("dependencies").and_then(Value::as_object) {
            let children = collect_v1_tree(nested, Some(idx), nodes, depth + 1)?;
            nodes[idx].children = children;
        }
        map.insert(name.clone(), idx);
    }
    Ok(map)
}

fn resolve_v1_dep(
    nodes: &[V1Node],
    top_map: &BTreeMap<String, usize>,
    start_idx: usize,
    dep_name: &str,
) -> Option<usize> {
    let mut cur = Some(start_idx);
    while let Some(idx) = cur {
        if let Some(&child_idx) = nodes[idx].children.get(dep_name) {
            return Some(child_idx);
        }
        cur = nodes[idx].parent;
    }
    top_map.get(dep_name).copied()
}

fn parse_v1(root: &Map<String, Value>, deps: &Map<String, Value>) -> Result<LockGraph> {
    let mut graph = LockGraph::default();
    let mut v1_nodes = Vec::new();
    let top_map = collect_v1_tree(deps, None, &mut v1_nodes, 0)?;
    if v1_nodes.is_empty() {
        return Ok(graph);
    }

    let root_name = root.get("name").and_then(Value::as_str).unwrap_or("root");
    let root_ver = root.get("version").and_then(Value::as_str).unwrap_or("");
    let root_key = NpmNodeKey {
        name: root_name.to_string(),
        version: root_ver.to_string(),
    };
    graph.add_node(root_key.clone(), true, false)?;

    for n in &v1_nodes {
        graph.add_node(n.key.clone(), false, false)?;
    }

    let mut incoming_top = BTreeSet::new();
    for (idx, n) in v1_nodes.iter().enumerate() {
        for (req_name, req_ver) in &n.requires {
            if let Some(target_idx) = resolve_v1_dep(&v1_nodes, &top_map, idx, req_name) {
                if v1_nodes[target_idx].parent.is_none() {
                    incoming_top.insert(target_idx);
                }
                let kind = if v1_nodes[target_idx].is_dev {
                    NpmEdgeKind::Dev
                } else {
                    NpmEdgeKind::Runtime
                };
                graph.add_edge(n.key.clone(), v1_nodes[target_idx].key.clone(), kind)?;
            } else {
                let stub = NpmNodeKey {
                    name: req_name.clone(),
                    version: req_ver.clone(),
                };
                graph.add_node(stub.clone(), false, false)?;
                graph.add_edge(n.key.clone(), stub, NpmEdgeKind::Runtime)?;
            }
        }
        if n.requires.is_empty() {
            for &child_idx in n.children.values() {
                let kind = if v1_nodes[child_idx].is_dev {
                    NpmEdgeKind::Dev
                } else {
                    NpmEdgeKind::Runtime
                };
                graph.add_edge(n.key.clone(), v1_nodes[child_idx].key.clone(), kind)?;
            }
        }
    }

    let mut connected_any_top = false;
    for &top_idx in top_map.values() {
        if !incoming_top.contains(&top_idx) {
            let kind = if v1_nodes[top_idx].is_dev {
                NpmEdgeKind::Dev
            } else {
                NpmEdgeKind::Runtime
            };
            graph.add_edge(root_key.clone(), v1_nodes[top_idx].key.clone(), kind)?;
            connected_any_top = true;
        }
    }
    if !connected_any_top {
        for &top_idx in top_map.values() {
            let kind = if v1_nodes[top_idx].is_dev {
                NpmEdgeKind::Dev
            } else {
                NpmEdgeKind::Runtime
            };
            graph.add_edge(root_key.clone(), v1_nodes[top_idx].key.clone(), kind)?;
        }
    }

    Ok(graph)
}

fn format_npm_label(key: &NpmNodeKey) -> String {
    if key.version.is_empty() {
        escape_dot_quoted(&key.name)
    } else {
        format!(
            "{}\\n{}",
            escape_dot_quoted(&key.name),
            escape_dot_quoted(&key.version)
        )
    }
}

/// Transpiles npm `package-lock.json` (v1/v2/v3) into Graphviz DOT `digraph`.
pub(crate) fn transpile(input: &str) -> Result<String> {
    let clean = prepare_input(SourceFormat::PackageLock, input)?;
    let doc: Value = serde_json::from_str(clean).map_err(|err| {
        json_parse_err(
            SourceFormat::PackageLock,
            &err,
            "Provide valid JSON from an npm `package-lock.json` file.",
        )
    })?;
    check_json_depth(SourceFormat::PackageLock, &doc)?;

    let Some(root) = doc.as_object() else {
        return Err(diagram_err(
            SourceFormat::PackageLock,
            Some(1),
            "invalid_package_lock",
            "`package-lock.json` root must be a JSON object",
            "Provide an npm `package-lock.json` (lockfileVersion 1, 2, or 3).",
        ));
    };

    let has_packages = root.get("packages").and_then(Value::as_object);
    let has_deps = root.get("dependencies").and_then(Value::as_object);
    if has_packages.is_none() && has_deps.is_none() {
        return Err(diagram_err(
            SourceFormat::PackageLock,
            Some(1),
            "invalid_package_lock",
            "`package-lock.json` must contain `packages` (v2/v3) or `dependencies` (v1)",
            "Include a `packages` object (v2/v3) or `dependencies` object (v1).",
        ));
    }

    let graph = if let Some(packages) = has_packages
        && !packages.is_empty()
    {
        parse_v2_v3(root, packages)?
    } else if let Some(deps) = has_deps
        && !deps.is_empty()
    {
        parse_v1(root, deps)?
    } else {
        return Err(diagram_err(
            SourceFormat::PackageLock,
            Some(1),
            "no_packages",
            "`package-lock.json` has empty `packages` and `dependencies` maps",
            "Include at least one package entry in `packages` or `dependencies`.",
        ));
    };

    if graph.nodes.is_empty() {
        return Err(diagram_err(
            SourceFormat::PackageLock,
            Some(1),
            "no_packages",
            "`package-lock.json` contains no non-link package entries",
            "Include at least one non-link package entry in `packages` or `dependencies`.",
        ));
    }

    if !crate::charts::limits::is_active() && graph.nodes.len() > MAX_NPM_NODES {
        return Err(super::common::diagram_err_tagged(
            SourceFormat::PackageLock,
            Some(1),
            crate::charts::error_codes::ErrorCode::LimitExceeded,
            crate::charts::error_codes::FeatureTag::LimitMaxNodes,
            format!(
                "`package-lock.json` contains {} packages (exceeds limit of {MAX_NPM_NODES})",
                graph.nodes.len()
            ),
            "Trim the lockfile to the target workspace or production subtree before visualizing.",
        ));
    }

    let mut ids = IdRegistry::default();
    let mut dot_ids: BTreeMap<NpmNodeKey, String> = BTreeMap::new();
    for key in graph.nodes.keys() {
        let hint = if key.version.is_empty() {
            key.name.clone()
        } else {
            format!("{}_{}", key.name, key.version)
        };
        dot_ids.insert(key.clone(), ids.intern_dot(&hint, "pkg"));
    }

    let mut out = String::from(
        "digraph package_lock {\n    rankdir=LR;\n    node [shape=box, style=rounded];\n",
    );
    for (key, meta) in &graph.nodes {
        let dot_id = &dot_ids[key];
        let lbl = format_npm_label(key);
        if meta.is_root || meta.is_workspace {
            let _ = writeln!(
                out,
                "    {dot_id} [label=\"{lbl}\", style=\"filled,bold,rounded\", fillcolor=\"#dbeafe\", color=\"#2563eb\"];"
            );
        } else {
            let _ = writeln!(out, "    {dot_id} [label=\"{lbl}\"];");
        }
    }
    for (from, to, kind) in &graph.edges {
        let from_dot = &dot_ids[from];
        let to_dot = &dot_ids[to];
        match kind {
            NpmEdgeKind::Runtime => {
                let _ = writeln!(out, "    {from_dot} -> {to_dot};");
            }
            NpmEdgeKind::Dev => {
                let _ = writeln!(out, "    {from_dot} -> {to_dot} [style=dashed];");
            }
        }
    }
    out.push_str("}\n");
    Ok(out)
}
