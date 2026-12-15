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

//! Transpiler from arbitrary JSON values into Mermaid `mindmap` trees with
//! deterministic traversal and depth/node safety caps.

use std::fmt::Write as _;

use serde_json::Value;

use super::SourceFormat;
use super::common::{
    charge_source_edges, charge_source_nodes, check_json_depth, escape_mindmap_label,
    json_parse_err, prepare_input,
};
use crate::Result;

const MAX_DEPTH: usize = 8;
const MAX_NODES: usize = 160;
const MAX_CHILDREN: usize = 32;
const MAX_LABEL_CHARS: usize = 64;

struct MindEmitState {
    next_id: usize,
    out: String,
}

impl MindEmitState {
    fn emit_line(&mut self, indent: usize, raw_label: &str) -> bool {
        if self.next_id >= MAX_NODES {
            return false;
        }
        let id = self.next_id;
        self.next_id += 1;
        let pad = " ".repeat(indent);
        let safe = escape_mindmap_label(raw_label, MAX_LABEL_CHARS);
        if id == 0 {
            let _ = writeln!(self.out, "{pad}root[\"{safe}\"]");
        } else {
            let _ = writeln!(self.out, "{pad}n{id}[\"{safe}\"]");
        }
        true
    }

    fn emit_value(&mut self, key: Option<&str>, val: &Value, depth: usize, indent: usize) {
        if self.next_id >= MAX_NODES {
            return;
        }
        let prefix = key.map(|k| format!("{k}: ")).unwrap_or_default();

        match val {
            Value::Null => {
                let _ = self.emit_line(indent, &format!("{prefix}null"));
            }
            Value::Bool(b) => {
                let _ = self.emit_line(indent, &format!("{prefix}{b}"));
            }
            Value::Number(n) => {
                let _ = self.emit_line(indent, &format!("{prefix}{n}"));
            }
            Value::String(s) => {
                let preview = if s.is_empty() { "\"\"" } else { s.as_str() };
                let _ = self.emit_line(indent, &format!("{prefix}{preview}"));
            }
            Value::Array(arr) => {
                if arr.is_empty() {
                    let _ = self.emit_line(indent, &format!("{prefix}[]"));
                    return;
                }
                let header = match key {
                    Some(k) => format!("{k} [{}]", arr.len()),
                    None => format!("JSON Array [{}]", arr.len()),
                };
                if !self.emit_line(indent, &header) {
                    return;
                }
                if depth >= MAX_DEPTH {
                    let _ = self.emit_line(indent + 2, "... (max depth reached)");
                    return;
                }
                let shown = arr.len().min(MAX_CHILDREN);
                for (i, item) in arr.iter().take(shown).enumerate() {
                    if self.next_id >= MAX_NODES {
                        break;
                    }
                    let item_key = format!("[{i}]");
                    self.emit_value(Some(&item_key), item, depth + 1, indent + 2);
                }
                if arr.len() > shown && self.next_id < MAX_NODES {
                    let _ = self.emit_line(
                        indent + 2,
                        &format!("... (+{} more items)", arr.len() - shown),
                    );
                }
            }
            Value::Object(map) => {
                if map.is_empty() {
                    let empty_lbl = match key {
                        Some(k) => format!("{k}: {{}}"),
                        None => "{} (empty object)".to_string(),
                    };
                    let _ = self.emit_line(indent, &empty_lbl);
                    return;
                }
                let header = match key {
                    Some(k) => k.to_string(),
                    None => "JSON Object".to_string(),
                };
                if !self.emit_line(indent, &header) {
                    return;
                }
                if depth >= MAX_DEPTH {
                    let _ = self.emit_line(indent + 2, "... (max depth reached)");
                    return;
                }
                let shown = map.len().min(MAX_CHILDREN);
                for (k, v) in map.iter().take(shown) {
                    if self.next_id >= MAX_NODES {
                        break;
                    }
                    self.emit_value(Some(k), v, depth + 1, indent + 2);
                }
                if map.len() > shown && self.next_id < MAX_NODES {
                    let _ = self.emit_line(
                        indent + 2,
                        &format!("... (+{} more keys)", map.len() - shown),
                    );
                }
            }
        }
    }
}

/// Transpiles any valid JSON value into a Mermaid `mindmap` tree.
pub(crate) fn transpile(input: &str) -> Result<String> {
    let clean = prepare_input(SourceFormat::Json, input)?;
    let value: Value = serde_json::from_str(clean).map_err(|err| {
        json_parse_err(
            SourceFormat::Json,
            &err,
            "Fix JSON syntax (double-quoted keys/strings, no trailing commas or comments).",
        )
    })?;

    if crate::charts::limits::is_active() {
        check_json_depth(SourceFormat::Json, &value)?;
        let mut stack: Vec<(&Value, bool)> = vec![(&value, false)];
        while let Some((cur, has_parent)) = stack.pop() {
            charge_source_nodes(SourceFormat::Json, Some(1), 1, "JSON node")?;
            if has_parent {
                charge_source_edges(SourceFormat::Json, Some(1), 1, "JSON child")?;
            }
            match cur {
                Value::Array(arr) => {
                    for item in arr.iter().rev() {
                        stack.push((item, true));
                    }
                }
                Value::Object(map) => {
                    for v in map.values().rev() {
                        stack.push((v, true));
                    }
                }
                _ => {}
            }
        }
    }

    let mut state = MindEmitState {
        next_id: 0,
        out: String::from("mindmap\n"),
    };
    state.emit_value(None, &value, 0, 2);
    Ok(state.out)
}
