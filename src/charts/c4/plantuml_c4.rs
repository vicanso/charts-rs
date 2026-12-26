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

//! PlantUML C4 stdlib front-end parser (`!include <C4/C4_Context>`,
//! `<C4/C4_Container>`, `<C4/C4_Component>`, `<C4/C4_Dynamic>`,
//! `<C4/C4_Deployment>`) lowering into [`ParsedC4Diagram`].

use super::super::diagram::c4::{C4DiagramKind, ParsedC4Diagram};
use super::super::error::Result;
use super::super::layout::LayoutDirection;
use super::macro_common::{
    C4MacroBuilder, c4_err, c4_tagged_err, paren_balance, split_macro_call, unquote_arg,
};

fn strip_plantuml_comments(raw: &str, in_block_comment: &mut bool) -> String {
    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0usize;
    let mut in_double_quote = false;
    let mut escaped = false;

    while i < chars.len() {
        if *in_block_comment {
            if chars[i] == '\'' && i + 1 < chars.len() && chars[i + 1] == '/' {
                *in_block_comment = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if escaped {
            out.push(chars[i]);
            escaped = false;
            i += 1;
            continue;
        }
        if in_double_quote {
            if chars[i] == '\\' {
                escaped = true;
            } else if chars[i] == '"' {
                in_double_quote = false;
            }
            out.push(chars[i]);
            i += 1;
            continue;
        }
        if chars[i] == '"' {
            in_double_quote = true;
            out.push('"');
            i += 1;
            continue;
        }
        if chars[i] == '/' && i + 1 < chars.len() && chars[i + 1] == '\'' {
            *in_block_comment = true;
            i += 2;
            continue;
        }
        if chars[i] == '\'' {
            break;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn parse_c4_stdlib_include(rest: &str) -> Option<C4DiagramKind> {
    let target = rest.trim();
    if !(target.starts_with('<') && target.ends_with('>')) {
        return None;
    }
    let inner = target[1..target.len() - 1].trim();
    let normalized = inner
        .strip_suffix(".puml")
        .unwrap_or(inner)
        .to_ascii_lowercase();
    match normalized.as_str() {
        "c4/c4" | "c4/c4_context" => Some(C4DiagramKind::Context),
        "c4/c4_container" => Some(C4DiagramKind::Container),
        "c4/c4_component" => Some(C4DiagramKind::Component),
        "c4/c4_dynamic" => Some(C4DiagramKind::Dynamic),
        "c4/c4_deployment" => Some(C4DiagramKind::Deployment),
        _ => None,
    }
}

/// Parses PlantUML C4 stdlib diagrams (`@startuml ... !include <C4/C4_*> ... @enduml`)
/// into the shared C4 IR. Rejects non-stdlib `!include` directives with
/// `code: "unsafe_include"`.
pub(crate) fn parse_plantuml_c4(source: &str) -> Result<ParsedC4Diagram> {
    let lines: Vec<&str> = source.lines().collect();
    let mut i = 0usize;
    let mut in_block_comment = false;
    let mut found_start = false;

    while i < lines.len() {
        let line_no = i + 1;
        let clean = strip_plantuml_comments(lines[i], &mut in_block_comment);
        let t = clean.trim().trim_start_matches('\u{feff}');
        i += 1;
        if t.is_empty() {
            continue;
        }
        let lower = t.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("@startuml")
            && (rest.is_empty() || rest.starts_with(char::is_whitespace))
        {
            found_start = true;
            break;
        }
        if lower.starts_with("@start") {
            return Err(c4_tagged_err(
                Some(line_no),
                super::super::error_codes::ErrorCode::UnsupportedSyntax,
                super::super::error_codes::FeatureTag::C4UnsupportedSyntax,
                format!("unsupported PlantUML envelope `{t}` in C4 parser"),
                Some("wrap C4 PlantUML diagrams in `@startuml` ... `@enduml`".to_string()),
            ));
        }
        return Err(c4_err(
            Some(line_no),
            "syntax_error",
            format!("expected `@startuml` header, found `{t}`"),
            Some("begin PlantUML C4 input with `@startuml`".to_string()),
        ));
    }

    if !found_start {
        return Err(c4_err(
            None,
            "syntax_error",
            "missing `@startuml` header in PlantUML C4 input",
            Some("wrap diagram in `@startuml` ... `@enduml`".to_string()),
        ));
    }

    let mut builder = C4MacroBuilder::new(C4DiagramKind::Context);
    let mut found_end = false;
    let mut saw_c4_include = false;
    let mut saw_c4_construct = false;
    let mut in_skinparam_block = false;
    let mut in_title_block = false;
    let mut title_lines: Vec<String> = Vec::new();
    let mut pending_open_boundary: Option<(usize, String, String)> = None;

    while i < lines.len() {
        let mut line_no = i + 1;
        let clean_raw = strip_plantuml_comments(lines[i], &mut in_block_comment);
        let t = clean_raw.trim().trim_start_matches('\u{feff}');
        i += 1;

        if in_title_block {
            if t.eq_ignore_ascii_case("end title") || t.eq_ignore_ascii_case("endtitle") {
                in_title_block = false;
                if !title_lines.is_empty() {
                    builder.set_title(title_lines.join("\n"));
                    title_lines.clear();
                }
            } else if !t.is_empty() {
                title_lines.push(t.to_string());
            }
            continue;
        }

        if in_skinparam_block {
            if t.contains('}') {
                in_skinparam_block = false;
            }
            continue;
        }

        if t.is_empty() {
            continue;
        }

        let lower = t.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("@enduml")
            && (rest.is_empty() || rest.starts_with(char::is_whitespace))
        {
            found_end = true;
            break;
        }

        // Preprocessor & security boundary
        if t.starts_with('!') {
            let mut parts = t.splitn(2, char::is_whitespace);
            let dir = parts.next().unwrap_or("").to_ascii_lowercase();
            let rest = parts.next().unwrap_or("").trim();
            match dir.as_str() {
                "!include" | "!include_many" | "!include_once" | "!includesub" => {
                    if let Some(kind) = parse_c4_stdlib_include(rest) {
                        saw_c4_include = true;
                        builder.set_kind(kind);
                        continue;
                    }
                    return Err(c4_tagged_err(
                        Some(line_no),
                        super::super::error_codes::ErrorCode::UnsafeInclude,
                        super::super::error_codes::FeatureTag::C4UnsafeInclude,
                        format!("non-stdlib `!include` target `{rest}` is forbidden"),
                        Some(
                            "use built-in C4 stdlib includes such as `!include <C4/C4_Container>` (local files and URLs are never read)"
                                .to_string(),
                        ),
                    ));
                }
                "!pragma" | "!theme" => {
                    continue;
                }
                "!define" | "!definelong" | "!procedure" | "!function" | "!unquoted" | "!if"
                | "!ifdef" | "!ifndef" | "!else" | "!elseif" | "!endif" | "!foreach" | "!while"
                | "!endwhile" => {
                    return Err(c4_tagged_err(
                        Some(line_no),
                        super::super::error_codes::ErrorCode::UnsupportedPreprocessor,
                        super::super::error_codes::FeatureTag::C4UnsupportedSyntax,
                        format!("unsupported PlantUML preprocessor directive `{dir}`"),
                        Some(
                            "expand custom macros directly into standard C4 calls (`Person`, `System`, `Container`, `Rel`)"
                                .to_string(),
                        ),
                    ));
                }
                _ => {
                    return Err(c4_tagged_err(
                        Some(line_no),
                        super::super::error_codes::ErrorCode::UnsupportedPreprocessor,
                        super::super::error_codes::FeatureTag::C4UnsupportedSyntax,
                        format!("unsupported PlantUML directive `{dir}`"),
                        Some(
                            "only built-in `!include <C4/C4_*>` stdlib directives are supported"
                                .to_string(),
                        ),
                    ));
                }
            }
        }

        // Accumulate multiline macro call if parens are unbalanced.
        let mut stmt_buf = t.to_string();
        let (mut bal, has_open) = paren_balance(&stmt_buf);
        while has_open.is_some() && bal > 0 {
            if i >= lines.len() {
                return Err(c4_err(
                    Some(line_no),
                    "syntax_error",
                    "unclosed `(` in PlantUML C4 macro call",
                    Some("add a closing `)` to complete the C4 call".to_string()),
                ));
            }
            let next_clean = strip_plantuml_comments(lines[i], &mut in_block_comment);
            let next_t = next_clean.trim();
            i += 1;
            if next_t.is_empty() {
                continue;
            }
            stmt_buf.push(' ');
            stmt_buf.push_str(next_t);
            let (b2, _) = paren_balance(&stmt_buf);
            bal = b2;
        }
        if bal < 0 {
            return Err(c4_err(
                Some(line_no),
                "syntax_error",
                "unexpected `)` in PlantUML C4 statement",
                Some("check parentheses in the C4 macro call".to_string()),
            ));
        }

        // Handle deferred `{` on the line after `System_Boundary(...)`
        if let Some((b_line, b_name, b_args)) = pending_open_boundary.take() {
            let trimmed = stmt_buf.trim();
            if let Some(rest) = trimmed.strip_prefix('{') {
                saw_c4_construct = true;
                builder.process_macro_call(b_line, &b_name, &b_args, true)?;
                let after = rest.trim();
                if after.is_empty() {
                    continue;
                }
                stmt_buf = after.to_string();
                line_no = i;
            } else {
                saw_c4_construct = true;
                builder.process_macro_call(b_line, &b_name, &b_args, false)?;
            }
        }

        let mut seg = stmt_buf.as_str().trim();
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
            if lower_seg == "left to right direction" {
                builder.diagram.direction = LayoutDirection::LeftRight;
                break;
            }
            if lower_seg == "top to bottom direction" {
                builder.diagram.direction = LayoutDirection::TopBottom;
                break;
            }
            if lower_seg == "hide stereotype" || lower_seg == "hide stereotypes" {
                builder.diagram.hide_stereotypes = true;
                break;
            }
            if lower_seg.starts_with("skinparam") {
                if seg.contains('{') && !seg.contains('}') {
                    in_skinparam_block = true;
                }
                break;
            }
            if lower_seg == "title" {
                in_title_block = true;
                title_lines.clear();
                break;
            }
            if let Some(rest) = lower_seg
                .strip_prefix("title")
                .filter(|r| r.starts_with(char::is_whitespace) || r.starts_with(':'))
            {
                let offset = seg.len() - rest.len();
                let title_text = seg[offset..].trim_start_matches(':').trim();
                builder.set_title(unquote_arg(title_text));
                break;
            }

            // Bare macro without `()` (e.g., `LAYOUT_TOP_DOWN`, `SHOW_LEGEND`, `LAYOUT_LEFT_RIGHT`)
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
                        | "show_person_portrait"
                        | "show_person_outline"
                        | "hide_person_sprite"
                        | "without_property_header"
                        | "layout_as_sketch"
                ) {
                    saw_c4_construct = true;
                    builder.process_macro_call(line_no, bare, "", false)?;
                    break;
                }
                if !saw_c4_include && !saw_c4_construct {
                    return Err(c4_err(
                        Some(line_no),
                        "language_mismatch",
                        format!("input does not appear to be PlantUML C4 (`{seg}`)"),
                        Some(
                            "add `!include <C4/C4_Context>` or use `DiagramLanguage::PlantUml` for standard PlantUML diagrams"
                                .to_string(),
                        ),
                    ));
                }
                return Err(c4_err(
                    Some(line_no),
                    "syntax_error",
                    format!("unrecognized PlantUML C4 statement `{seg}`"),
                    Some(
                        "use C4-PlantUML stdlib calls like `Person(...)`, `System(...)`, `Container(...)`, `System_Boundary(...) { ... }`, or `Rel(...)`"
                            .to_string(),
                    ),
                ));
            }

            if let Some((name, args_raw, tail)) = split_macro_call(seg) {
                saw_c4_construct = true;
                let lower_name = name.to_ascii_lowercase();
                let is_boundary_only = matches!(
                    lower_name.as_str(),
                    "boundary" | "enterprise_boundary" | "system_boundary" | "container_boundary"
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
                    pending_open_boundary = Some((line_no, name.to_string(), args_raw.to_string()));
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
                            "place closing `}` or additional statements on a new line".to_string(),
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
                    format!("invalid PlantUML C4 macro call `{seg}`"),
                    Some("check matching quotes and parentheses".to_string()),
                ));
            }
        }
    }

    if let Some((b_line, b_name, b_args)) = pending_open_boundary.take() {
        builder.process_macro_call(b_line, &b_name, &b_args, false)?;
    }

    if !found_end {
        return Err(c4_err(
            Some(lines.len().max(1)),
            "syntax_error",
            "missing closing `@enduml` in PlantUML C4 input",
            Some("append `@enduml` at the end of the diagram".to_string()),
        ));
    }

    builder.finish(lines.len().max(1))
}
