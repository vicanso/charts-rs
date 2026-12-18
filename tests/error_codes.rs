use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use charts_rs::{RenderLimits, error_codes, feature_tags, validate_chart_json_with_limits};

fn is_lower_snake(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('_')
        && !s.ends_with('_')
        && !s.contains("__")
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

fn parse_guide_table_first_col(guide: &str, heading: &str) -> BTreeSet<String> {
    let mut in_section = false;
    let mut in_table = false;
    let mut seen_sep = false;
    let mut entries = BTreeSet::new();
    for line in guide.lines() {
        let trimmed = line.trim();
        if trimmed == heading {
            in_section = true;
            continue;
        }
        if in_section && (trimmed.starts_with("## ") || trimmed.starts_with("### ")) {
            break;
        }
        if !in_section {
            continue;
        }
        if trimmed.starts_with('|') {
            in_table = true;
            if trimmed.starts_with("|---") || trimmed.starts_with("| ---") {
                seen_sep = true;
                continue;
            }
            if !seen_sep {
                continue;
            }
            if let Some(first_cell) = trimmed.split('|').nth(1) {
                let id = first_cell.trim().trim_matches('`').to_string();
                if !id.is_empty() {
                    let inserted = entries.insert(id.clone());
                    assert!(
                        inserted,
                        "duplicate entry `{id}` in docs/guide.md {heading}"
                    );
                }
            }
        } else if in_table && !trimmed.is_empty() {
            break;
        }
    }
    assert!(
        !entries.is_empty(),
        "failed to parse entries under {heading} in docs/guide.md"
    );
    entries
}

fn collect_rs_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rs_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

fn split_call_args(slice: &str) -> Vec<&str> {
    let mut args = Vec::new();
    let mut depth = 0usize;
    let mut in_str = false;
    let mut escaped = false;
    let mut start = 0usize;
    for (idx, ch) in slice.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_str {
            if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => {
                if depth == 0 {
                    args.push(slice[start..idx].trim());
                    return args;
                }
                depth -= 1;
            }
            ',' if depth == 0 => {
                args.push(slice[start..idx].trim());
                start = idx + 1;
            }
            _ => {}
        }
    }
    args
}

fn unquote_literal(raw: &str) -> Option<&str> {
    let inner = raw.trim().strip_prefix('"')?.strip_suffix('"')?;
    Some(inner)
}

fn collect_helper_code_arg(
    prod: &str,
    needle: &str,
    arg_index: usize,
    require_dot: bool,
    out: &mut BTreeSet<String>,
) {
    let mut offset = 0usize;
    while let Some(rel) = prod[offset..].find(needle) {
        let pos = offset + rel;
        let open_end = pos + needle.len();
        offset = open_end;
        let before = &prod[..pos];
        if before.trim_end().ends_with("fn") {
            continue;
        }
        if require_dot {
            if !before.ends_with('.') {
                continue;
            }
        } else if before.ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        let args = split_call_args(&prod[open_end..]);
        if let Some(arg) = args.get(arg_index)
            && let Some(lit) = unquote_literal(arg)
        {
            assert!(
                is_lower_snake(lit),
                "helper `{needle}` emitted non-snake-case code literal: {lit:?}"
            );
            out.insert(lit.to_string());
        }
    }
}

#[test]
fn error_code_and_feature_tag_registries_are_valid_and_sorted() {
    let codes = error_codes();
    assert!(!codes.is_empty());
    let mut prev_code = "";
    for info in codes {
        assert!(
            is_lower_snake(info.code),
            "invalid error code format: {:?}",
            info.code
        );
        assert!(
            info.code > prev_code,
            "error_codes() must be strictly sorted and unique: {:?} after {:?}",
            info.code,
            prev_code
        );
        assert!(!info.category.is_empty());
        assert!(!info.description.is_empty());
        prev_code = info.code;
    }

    let tags = feature_tags();
    assert!(!tags.is_empty());
    let mut prev_tag = "";
    for info in tags {
        let (domain, construct) = info
            .tag
            .split_once('.')
            .unwrap_or_else(|| panic!("feature tag must be <domain>.<construct>: {:?}", info.tag));
        assert_eq!(domain, info.domain);
        assert!(is_lower_snake(domain), "bad domain in {:?}", info.tag);
        assert!(is_lower_snake(construct), "bad construct in {:?}", info.tag);
        assert!(
            info.tag > prev_tag,
            "feature_tags() must be strictly sorted and unique: {:?} after {:?}",
            info.tag,
            prev_tag
        );
        assert!(!info.description.is_empty());
        prev_tag = info.tag;
    }
}

#[test]
fn guide_documentation_matches_registries_exactly() {
    let guide = include_str!("../docs/guide.md");
    let doc_codes = parse_guide_table_first_col(guide, "### Error codes");
    let reg_codes: BTreeSet<String> = error_codes().iter().map(|c| c.code.to_string()).collect();
    assert_eq!(doc_codes, reg_codes);

    let doc_tags = parse_guide_table_first_col(guide, "### Feature tags");
    let reg_tags: BTreeSet<String> = feature_tags().iter().map(|t| t.tag.to_string()).collect();
    assert_eq!(doc_tags, reg_tags);
}

#[test]
fn all_source_emitted_error_codes_are_registered() {
    let reg_codes: BTreeSet<&str> = error_codes().iter().map(|c| c.code).collect();
    let mut files = Vec::new();
    collect_rs_files(
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src/charts")),
        &mut files,
    );
    assert!(!files.is_empty());

    let mut found = BTreeSet::new();
    for path in files {
        let text = fs::read_to_string(&path).unwrap();
        // Skip unit test blocks inside source files.
        let prod = text.split("#[cfg(test)]").next().unwrap_or(&text);
        let file_name = path.file_name().and_then(|n| n.to_str());
        if file_name == Some("tests.rs") {
            continue;
        }
        let is_error_rs = file_name == Some("error.rs");
        let is_error_codes_rs = file_name == Some("error_codes.rs");
        let is_sources = path.components().any(|c| c.as_os_str() == "sources");
        let is_d2_parser =
            file_name == Some("parser.rs") && path.components().any(|c| c.as_os_str() == "d2");
        let is_wavedrom_parser = file_name == Some("parser.rs")
            && path.components().any(|c| c.as_os_str() == "wavedrom");

        if !is_error_codes_rs {
            let mut offset = 0usize;
            while let Some(rel) = prod[offset..].find("code:") {
                let pos = offset + rel + "code:".len();
                offset = pos;
                let rest = prod[pos..].trim_start();
                if let Some(inner) = rest.strip_prefix('"')
                    && let Some(end) = inner.find('"')
                {
                    let lit = &inner[..end];
                    if is_lower_snake(lit) {
                        found.insert(lit.to_string());
                    }
                }
            }
        }
        if is_error_rs {
            for line in prod.lines() {
                if let Some(idx) = line.find("=>") {
                    let rest = line[idx + "=>".len()..].trim_start();
                    if let Some(inner) = rest.strip_prefix('"')
                        && let Some(end) = inner.find('"')
                    {
                        let lit = &inner[..end];
                        if is_lower_snake(lit) {
                            found.insert(lit.to_string());
                        }
                    }
                }
            }
        }
        collect_helper_code_arg(prod, "push_expect(", 0, true, &mut found);
        collect_helper_code_arg(prod, "push_diagram_validation_issue(", 1, false, &mut found);
        collect_helper_code_arg(prod, "c4_err(", 1, false, &mut found);
        collect_helper_code_arg(prod, "dbml_error(", 1, false, &mut found);
        collect_helper_code_arg(
            prod,
            "diagram_err(",
            if is_sources { 2 } else { 1 },
            false,
            &mut found,
        );
        if is_d2_parser {
            collect_helper_code_arg(prod, "err(", 1, true, &mut found);
        } else if is_wavedrom_parser {
            collect_helper_code_arg(prod, "err(", 1, false, &mut found);
        }
    }

    assert!(found.contains("limit_exceeded"));
    assert!(found.contains("unknown_field"));
    assert!(found.contains("invalid_json"));
    for code in &found {
        assert!(
            reg_codes.contains(code.as_str()),
            "error code `{code}` emitted in src/charts is missing from error_codes()"
        );
    }
}

#[test]
fn core_limit_and_multi_child_issues_carry_feature_tags() {
    let reg_tags: BTreeSet<&str> = feature_tags().iter().map(|t| t.tag).collect();

    let mut side_limits = RenderLimits::default();
    side_limits.max_canvas_side = 300.0;
    let wide = serde_json::json!({
        "width": 500,
        "x_axis_data": ["A"],
        "series_list": [{"name": "S", "data": [1]}]
    });
    let side_issues = validate_chart_json_with_limits("bar", &wide, &side_limits).unwrap();
    assert_eq!(side_issues[0].code, "limit_exceeded");
    assert_eq!(side_issues[0].feature, Some("limit.max_canvas_side"));
    assert!(reg_tags.contains("limit.max_canvas_side"));

    let mut point_limits = RenderLimits::default();
    point_limits.max_data_points = 2;
    let many = serde_json::json!({
        "x_axis_data": ["A", "B", "C"],
        "series_list": [{"name": "S", "data": [1, 2, 3]}]
    });
    let point_issues = validate_chart_json_with_limits("bar", &many, &point_limits).unwrap();
    assert_eq!(point_issues[0].code, "limit_exceeded");
    assert_eq!(point_issues[0].feature, Some("limit.max_data_points"));

    let bad_child = serde_json::json!({
        "child_charts": [{"type": "nonexistent_chart"}]
    });
    let child_issues =
        validate_chart_json_with_limits("multi", &bad_child, &RenderLimits::default()).unwrap();
    assert_eq!(child_issues[0].code, "invalid_enum");
    assert_eq!(child_issues[0].feature, Some("chart.unknown_type"));

    #[cfg(not(feature = "mermaid"))]
    {
        let disabled_child = serde_json::json!({
            "child_charts": [{"type": "mermaid", "source": "flowchart LR\nA-->B"}]
        });
        let dis_issues =
            validate_chart_json_with_limits("multi", &disabled_child, &RenderLimits::default())
                .unwrap();
        assert_eq!(dis_issues[0].code, "invalid_enum");
        assert_eq!(dis_issues[0].feature, Some("chart.feature_disabled"));
    }
}

#[test]
fn diagram_validation_emits_expected_feature_tags() {
    use charts_rs::{DiagramLanguage, validate_diagram};

    let reg_tags: BTreeSet<&str> = feature_tags().iter().map(|t| t.tag).collect();
    let assert_tag = |tag: Option<&'static str>, expected: &'static str| {
        assert_eq!(tag, Some(expected));
        assert!(reg_tags.contains(expected), "unregistered tag {expected}");
    };

    #[cfg(feature = "mermaid")]
    {
        let journey_tag = feature_tags()
            .iter()
            .find(|t| t.tag == "mermaid.journey")
            .expect("mermaid.journey must stay registered as a retired tag");
        assert_eq!(journey_tag.retired_in, Some("2.8.0"));
        let req_tag = feature_tags()
            .iter()
            .find(|t| t.tag == "mermaid.requirement_diagram")
            .expect("mermaid.requirement_diagram must stay registered as a retired tag");
        assert_eq!(req_tag.retired_in, Some("2.8.0"));

        let j = validate_diagram(
            DiagramLanguage::Mermaid,
            "journey\n  title Trip\n  Make tea: 5: Me",
        );
        assert!(j.valid, "journey should now be valid: {:?}", j.issues);

        let r = validate_diagram(
            DiagramLanguage::Mermaid,
            "requirementDiagram\n  requirement r1 {\n    id: 1\n    text: must work\n  }",
        );
        assert!(
            r.valid,
            "requirementDiagram should now be valid: {:?}",
            r.issues
        );

        let z = validate_diagram(DiagramLanguage::Mermaid, "zenuml\n  A->B: hi");
        assert!(!z.valid);
        assert_eq!(z.issues[0].code, "unsupported_syntax");
        assert_tag(z.issues[0].feature, "mermaid.zenuml");

        let json_z = validate_chart_json_with_limits(
            "mermaid",
            &serde_json::json!({"source": "zenuml\n  A->B: hi"}),
            &RenderLimits::default(),
        )
        .unwrap();
        assert_eq!(json_z[0].code, "mermaid_syntax");
        assert_tag(json_z[0].feature, "mermaid.zenuml");
    }

    #[cfg(not(feature = "mermaid"))]
    {
        let dis = validate_diagram(DiagramLanguage::Mermaid, "flowchart LR\nA-->B");
        assert!(!dis.valid);
        assert_eq!(dis.issues[0].code, "feature_disabled");
        assert_tag(dis.issues[0].feature, "chart.feature_disabled");
    }

    #[cfg(feature = "plantuml")]
    {
        let leg = validate_diagram(DiagramLanguage::PlantUml, "@startuml\n(*) --> A\n@enduml");
        assert!(!leg.valid);
        assert_eq!(leg.issues[0].code, "legacy_activity_unsupported");
        assert_tag(leg.issues[0].feature, "plantuml.legacy_activity");

        let def = validate_diagram(
            DiagramLanguage::PlantUml,
            "@startuml\n!define FOO 1\nAlice -> Bob : hi\n@enduml",
        );
        assert!(!def.valid);
        assert_eq!(def.issues[0].code, "unsupported_preprocessor");
        assert_tag(def.issues[0].feature, "plantuml.preprocessor_define");

        let inc = validate_diagram(
            DiagramLanguage::PlantUml,
            "@startuml\n!include /etc/passwd\nAlice -> Bob : hi\n@enduml",
        );
        assert!(!inc.valid);
        assert_eq!(inc.issues[0].code, "unsafe_include");
        assert_tag(inc.issues[0].feature, "plantuml.unsafe_include");

        let salt = validate_diagram(DiagramLanguage::PlantUml, "@startsalt\n{a}\n@endsalt");
        assert!(!salt.valid);
        assert_eq!(salt.issues[0].code, "unsupported_syntax");
        assert_tag(salt.issues[0].feature, "plantuml.salt");

        let warn = validate_diagram(
            DiagramLanguage::PlantUml,
            "@startuml\nskinparam shadowing false\nAlice -> Bob : hi\n@enduml",
        );
        assert!(warn.valid);
        assert_eq!(warn.issues[0].code, "ignored_skinparam");
        assert_tag(warn.issues[0].feature, "plantuml.ignored_skinparam");
    }

    #[cfg(feature = "d2")]
    {
        let layers = validate_diagram(DiagramLanguage::D2, "layers: {\n  x: { a -> b }\n}");
        assert!(!layers.valid);
        assert_eq!(layers.issues[0].code, "unsupported_syntax");
        assert_tag(layers.issues[0].feature, "d2.layers");

        let imp = validate_diagram(DiagramLanguage::D2, "a: @import foo.d2");
        assert!(!imp.valid);
        assert_eq!(imp.issues[0].code, "unsafe_import");
        assert_tag(imp.issues[0].feature, "d2.unsafe_import");

        let vars = validate_diagram(DiagramLanguage::D2, "vars: {\n  x: 1\n}\na -> b");
        assert!(!vars.valid);
        assert_tag(vars.issues[0].feature, "d2.vars");
    }

    #[cfg(feature = "c4")]
    {
        let c4_inc = validate_diagram(
            DiagramLanguage::C4,
            "workspace extends https://example.com/base.dsl {\n}",
        );
        assert!(!c4_inc.valid);
        assert_eq!(c4_inc.issues[0].code, "unsafe_include");
        assert_tag(c4_inc.issues[0].feature, "c4.unsafe_include");
    }

    #[cfg(feature = "dbml")]
    {
        let partial = validate_diagram(DiagramLanguage::Dbml, "TablePartial base { id int }");
        assert!(!partial.valid);
        assert_eq!(partial.issues[0].code, "unsupported_syntax");
        assert_tag(partial.issues[0].feature, "dbml.table_partial");
    }

    #[cfg(feature = "wavedrom")]
    {
        let assign = validate_diagram(
            DiagramLanguage::WaveDrom,
            "{\"assign\": [[\"out\", [\"&\", \"a\", \"b\"]]]}",
        );
        assert!(!assign.valid);
        assert_eq!(assign.issues[0].code, "unsupported_syntax");
        assert_tag(assign.issues[0].feature, "wavedrom.assign");

        let skin = validate_diagram(
            DiagramLanguage::WaveDrom,
            "{\"signal\":[{\"name\":\"clk\",\"wave\":\"p.\"}],\"config\":{\"skin\":\"neon\"}}",
        );
        assert!(!skin.valid);
        assert_eq!(skin.issues[0].code, "unsupported_skin");
        assert_tag(skin.issues[0].feature, "wavedrom.unsupported_skin");
    }
}
