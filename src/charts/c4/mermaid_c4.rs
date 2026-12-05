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

//! Mermaid C4 front-end parser (`C4Context`, `C4Container`, `C4Component`,
//! `C4Dynamic`, `C4Deployment`) lowering into [`ParsedC4Diagram`].

use super::super::diagram::c4::{C4DiagramKind, ParsedC4Diagram};
use super::super::error::Result;
use super::macro_common::{C4MacroBuilder, c4_err, paren_balance, split_macro_call, unquote_arg};

fn strip_mermaid_line_comment(raw: &str) -> &str {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if escaped {
            escaped = false;
            i += 1;
            continue;
        }
        if let Some(q) = quote {
            if b == b'\\' {
                escaped = true;
            } else if b == q as u8 {
                quote = None;
            }
            i += 1;
            continue;
        }
        if b == b'"' || b == b'\'' {
            quote = Some(b as char);
        } else if b == b'%' && i + 1 < bytes.len() && bytes[i + 1] == b'%' {
            return &raw[..i];
        }
        i += 1;
    }
    raw
}

fn split_semicolons_outside_quotes(raw: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut start = 0usize;
    for (i, ch) in raw.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if let Some(q) = quote {
            if ch == '\\' {
                escaped = true;
            } else if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            ';' => {
                out.push(&raw[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&raw[start..]);
    out
}

fn header_kind(tok: &str) -> Option<C4DiagramKind> {
    match tok.trim().to_ascii_lowercase().as_str() {
        "c4context" => Some(C4DiagramKind::Context),
        "c4container" => Some(C4DiagramKind::Container),
        "c4component" => Some(C4DiagramKind::Component),
        "c4dynamic" => Some(C4DiagramKind::Dynamic),
        "c4deployment" => Some(C4DiagramKind::Deployment),
        _ => None,
    }
}

/// Parses Mermaid C4 syntax (`C4Context` / `C4Container` / `C4Component` /
/// `C4Dynamic` / `C4Deployment`) into the shared C4 IR.
pub(crate) fn parse_mermaid_c4(source: &str) -> Result<ParsedC4Diagram> {
    let lines: Vec<&str> = source.lines().collect();
    let mut i = 0usize;
    let mut in_init_block = false;
    let mut frontmatter_title: Option<String> = None;

    // Skip leading `%%` comments, `%%{init:...}%%`, and YAML frontmatter `--- ... ---`.
    while i < lines.len() {
        let t = lines[i].trim().trim_start_matches('\u{feff}');
        if in_init_block {
            if t.contains("}%%") {
                in_init_block = false;
            }
            i += 1;
            continue;
        }
        if t.starts_with("%%{") {
            if !t.contains("}%%") {
                in_init_block = true;
            }
            i += 1;
            continue;
        }
        if t.is_empty() || t.starts_with("%%") {
            i += 1;
            continue;
        }
        if t == "---" {
            let mut j = i + 1;
            let mut found_end = false;
            while j < lines.len() {
                let ft = lines[j].trim();
                if ft == "---" {
                    found_end = true;
                    i = j + 1;
                    break;
                }
                if let Some(rest) = ft.strip_prefix("title:") {
                    let val = unquote_arg(rest);
                    if !val.is_empty() {
                        frontmatter_title = Some(val);
                    }
                }
                j += 1;
            }
            if found_end {
                continue;
            }
            return Err(c4_err(
                Some(i + 1),
                "syntax_error",
                "unterminated YAML frontmatter `---` block",
                Some("close the frontmatter header with `---`".to_string()),
            ));
        }
        break;
    }

    if i >= lines.len() {
        return Err(c4_err(
            None,
            "syntax_error",
            "Mermaid C4 source has no diagram header",
            Some(
                "start with `C4Context`, `C4Container`, `C4Component`, `C4Dynamic`, or `C4Deployment`"
                    .to_string(),
            ),
        ));
    }

    let header_line_no = i + 1;
    let header_raw = strip_mermaid_line_comment(lines[i]).trim();
    let mut header_parts = header_raw.split_whitespace();
    let header_kw = header_parts.next().unwrap_or("");
    let kind = header_kind(header_kw).ok_or_else(|| {
        c4_err(
            Some(header_line_no),
            "syntax_error",
            format!("expected Mermaid C4 header (`C4Context`, `C4Container`, `C4Component`, `C4Dynamic`, or `C4Deployment`), found `{header_kw}`"),
            Some("start the diagram with `C4Context` or `C4Container`".to_string()),
        )
    })?;
    i += 1;

    let mut builder = C4MacroBuilder::new(kind);
    if let Some(ft) = frontmatter_title {
        builder.set_title(ft);
    }

    // Collect logical statements across lines (supporting multiline `(...)` and `{` on next line).
    let mut in_acc_descr = false;
    let mut pending_open_boundary: Option<(usize, String, String)> = None;

    while i < lines.len() {
        let mut line_no = i + 1;
        let raw_line = lines[i].trim().trim_start_matches('\u{feff}');
        i += 1;

        if in_init_block {
            if raw_line.contains("}%%") {
                in_init_block = false;
            }
            continue;
        }
        if raw_line.starts_with("%%{") {
            if !raw_line.contains("}%%") {
                in_init_block = true;
            }
            continue;
        }
        if in_acc_descr {
            if raw_line.contains('}') {
                in_acc_descr = false;
            }
            continue;
        }

        let clean = strip_mermaid_line_comment(raw_line).trim();
        if clean.is_empty() {
            continue;
        }

        // Accumulate multiline macro call if parens are unbalanced.
        let mut stmt_buf = clean.to_string();
        let (mut bal, has_open) = paren_balance(&stmt_buf);
        while has_open.is_some() && bal > 0 {
            if i >= lines.len() {
                return Err(c4_err(
                    Some(line_no),
                    "syntax_error",
                    "unclosed `(` in Mermaid C4 statement",
                    Some(
                        "add a matching `)` to close the C4 element or relationship call"
                            .to_string(),
                    ),
                ));
            }
            let next_clean = strip_mermaid_line_comment(lines[i]).trim();
            i += 1;
            if next_clean.is_empty() {
                continue;
            }
            stmt_buf.push(' ');
            stmt_buf.push_str(next_clean);
            let (b2, _) = paren_balance(&stmt_buf);
            bal = b2;
        }
        if bal < 0 {
            return Err(c4_err(
                Some(line_no),
                "syntax_error",
                "unexpected `)` in Mermaid C4 statement",
                Some("check parentheses in the C4 macro call".to_string()),
            ));
        }

        // Handle deferred `{` on the line after `System_Boundary(...)`
        if let Some((b_line, b_name, b_args)) = pending_open_boundary.take() {
            let trimmed = stmt_buf.trim();
            if let Some(rest) = trimmed.strip_prefix('{') {
                builder.process_macro_call(b_line, &b_name, &b_args, true)?;
                let after = rest.trim();
                if after.is_empty() {
                    continue;
                }
                stmt_buf = after.to_string();
                line_no = i;
            } else {
                builder.process_macro_call(b_line, &b_name, &b_args, false)?;
            }
        }

        for part in split_semicolons_outside_quotes(&stmt_buf) {
            let mut seg = part.trim();
            while !seg.is_empty() {
                if seg == "}" {
                    builder.close_boundary(line_no)?;
                    break;
                }
                if let Some(rest) = seg.strip_prefix('}') {
                    builder.close_boundary(line_no)?;
                    seg = rest.trim();
                    continue;
                }
                let lower_seg = seg.to_ascii_lowercase();
                if lower_seg.starts_with("acctitle:") {
                    break;
                }
                if lower_seg.starts_with("accdescr:") {
                    break;
                }
                if lower_seg.starts_with("accdescr") && seg.contains('{') {
                    if !seg.contains('}') {
                        in_acc_descr = true;
                    }
                    break;
                }
                if let Some(rest) = seg.strip_prefix("title").filter(|r| {
                    r.is_empty() || r.starts_with(char::is_whitespace) || r.starts_with(':')
                }) {
                    let t = rest.trim_start_matches(':').trim().to_string();
                    builder.set_title(t);
                    break;
                }

                // Bare directive without parentheses (e.g. `LAYOUT_TOP_DOWN`, `SHOW_LEGEND`)
                if !seg.contains('(') {
                    let bare = seg.trim_end_matches('{').trim();
                    let lower_bare = bare.to_ascii_lowercase();
                    if matches!(
                        lower_bare.as_str(),
                        "layout_top_down"
                            | "layout_left_right"
                            | "layout_landscape"
                            | "layout_with_legend"
                            | "show_legend"
                            | "show_floating_legend"
                            | "hide_stereotype"
                            | "hide_stereotypes"
                    ) {
                        builder.process_macro_call(line_no, bare, "", false)?;
                        break;
                    }
                    return Err(c4_err(
                        Some(line_no),
                        "syntax_error",
                        format!("invalid Mermaid C4 statement `{seg}`"),
                        Some(
                            "use C4 macro syntax like `Person(id, \"Name\")`, `System(id, \"Name\")`, `System_Boundary(id, \"Name\") { ... }`, or `Rel(a, b, \"Uses\")`"
                                .to_string(),
                        ),
                    ));
                }

                if let Some((name, args_raw, tail)) = split_macro_call(seg) {
                    let lower_name = name.to_ascii_lowercase();
                    let is_boundary_only = matches!(
                        lower_name.as_str(),
                        "boundary"
                            | "enterprise_boundary"
                            | "system_boundary"
                            | "container_boundary"
                    );
                    let is_deploy_node = matches!(
                        lower_name.as_str(),
                        "deployment_node"
                            | "deployment_node_l"
                            | "deployment_node_r"
                            | "node"
                            | "node_l"
                            | "node_r"
                    );

                    if let Some(after_brace) = tail.strip_prefix('{') {
                        builder.process_macro_call(line_no, name, args_raw, true)?;
                        seg = after_brace.trim();
                        continue;
                    } else if tail.is_empty() && (is_boundary_only || is_deploy_node) {
                        // Look ahead for `{` on next meaningful line.
                        pending_open_boundary =
                            Some((line_no, name.to_string(), args_raw.to_string()));
                        break;
                    } else if !tail.is_empty() {
                        if let Some(after_close) = tail.strip_prefix('}') {
                            builder.process_macro_call(line_no, name, args_raw, false)?;
                            builder.close_boundary(line_no)?;
                            seg = after_close.trim();
                            continue;
                        }
                        return Err(c4_err(
                            Some(line_no),
                            "syntax_error",
                            format!("unexpected trailing tokens `{tail}` after `{name}(...)`"),
                            Some(
                                "remove extra tokens or place each statement on its own line"
                                    .to_string(),
                            ),
                        ));
                    } else {
                        builder.process_macro_call(line_no, name, args_raw, false)?;
                        break;
                    }
                } else {
                    return Err(c4_err(
                        Some(line_no),
                        "syntax_error",
                        format!("could not parse Mermaid C4 statement `{seg}`"),
                        Some("check parentheses and quotes in the C4 call".to_string()),
                    ));
                }
            }
        }
    }

    if let Some((b_line, b_name, b_args)) = pending_open_boundary.take() {
        builder.process_macro_call(b_line, &b_name, &b_args, false)?;
    }

    builder.finish(lines.len().max(1))
}
