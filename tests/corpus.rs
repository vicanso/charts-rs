use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use charts_rs::{
    DiagramLanguage, DiagramRenderOptions, DiagramSeverity, RenderLimits, error_codes,
    feature_tags, render_chart_from_value_with_limits, render_diagram_with_limits,
    repair_chart_json_with_limits, repair_diagram_with_limits, validate_chart_json_with_limits,
    validate_diagram_with_limits,
};
use serde::Deserialize;

#[cfg(feature = "sources")]
use charts_rs::{SourceFormat, convert_source_with_limits};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExpectSpec {
    expect: String,
    model: String,
    prompt_category: String,
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    feature: Option<String>,
    #[serde(default)]
    requires_features: Vec<String>,
    #[serde(default)]
    repair: Option<RepairSpec>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RepairSpec {
    expect: String,
    #[serde(default)]
    fix_codes: Vec<String>,
}

#[derive(Default)]
struct GroupStats {
    total: usize,
    ok_total: usize,
    ok_passed: usize,
    error_verified: usize,
    repair_verified: usize,
    skipped: usize,
    failures: Vec<String>,
}

struct CorpusContext<'a> {
    limits: &'a RenderLimits,
    reg_codes: &'a BTreeSet<&'a str>,
    reg_tags: &'a BTreeSet<&'a str>,
    exercised_fix_codes: BTreeSet<String>,
}

fn feature_enabled(name: &str) -> bool {
    match name {
        "mermaid" => cfg!(feature = "mermaid"),
        "dot" => cfg!(feature = "dot"),
        "dbml" => cfg!(feature = "dbml"),
        "wavedrom" => cfg!(feature = "wavedrom"),
        "svgbob" => cfg!(feature = "svgbob"),
        "plantuml" => cfg!(feature = "plantuml"),
        "c4" => cfg!(feature = "c4"),
        "d2" => cfg!(feature = "d2"),
        "sources" => cfg!(feature = "sources"),
        "png" => cfg!(feature = "png"),
        "jpeg" => cfg!(feature = "jpeg"),
        "webp" => cfg!(feature = "webp"),
        "avif" => cfg!(feature = "avif"),
        "image-encoder" => cfg!(feature = "image-encoder"),
        other => panic!("unknown feature name in corpus expect.json: `{other}`"),
    }
}

fn collect_expect_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(dir).unwrap_or_else(|e| panic!("read dir {}: {e}", dir.display()));
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_expect_files(&path, out);
        } else if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.ends_with(".expect.json"))
        {
            out.push(path);
        }
    }
}

fn find_sibling_input(expect_path: &Path) -> PathBuf {
    let name = expect_path
        .file_name()
        .and_then(|n| n.to_str())
        .expect("expect filename is utf-8");
    let stem = name
        .strip_suffix(".expect.json")
        .expect("expect filename ends with .expect.json");
    let parent = expect_path.parent().expect("expect file has parent dir");
    let mut matches = Vec::new();
    for entry in fs::read_dir(parent).unwrap().flatten() {
        let candidate = entry.path();
        if !candidate.is_file() || candidate == expect_path {
            continue;
        }
        let Some(fname) = candidate.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if let Some(after_stem) = fname.strip_prefix(stem)
            && after_stem.starts_with('.')
            && !after_stem[1..].is_empty()
        {
            matches.push(candidate);
        }
    }
    assert_eq!(
        matches.len(),
        1,
        "expected exactly 1 sibling input for {}, found {matches:?}",
        expect_path.display()
    );
    matches.pop().unwrap()
}

fn run_diagram_case(
    ctx: &mut CorpusContext<'_>,
    lang: DiagramLanguage,
    input: &str,
    spec: &ExpectSpec,
    rel: &str,
    stats: &mut GroupStats,
) {
    let lang_enabled = feature_enabled(lang.as_str());
    let extra_enabled = spec.requires_features.iter().all(|f| feature_enabled(f));

    if !lang_enabled {
        let validation = validate_diagram_with_limits(lang, input, ctx.limits);
        if validation.valid
            || validation.issues.first().map(|i| i.code) != Some("feature_disabled")
            || validation.issues.first().and_then(|i| i.feature) != Some("chart.feature_disabled")
        {
            stats.failures.push(format!(
                "{rel}: disabled language check expected feature_disabled, got {validation:?}"
            ));
        }
        stats.skipped += 1;
        return;
    }

    if !extra_enabled {
        stats.skipped += 1;
        return;
    }

    match spec.expect.as_str() {
        "ok" => {
            stats.ok_total += 1;
            let val = validate_diagram_with_limits(lang, input, ctx.limits);
            let render = render_diagram_with_limits(
                lang,
                input,
                &DiagramRenderOptions::default(),
                ctx.limits,
            );
            match (val.valid, render) {
                (true, Ok(svg)) if svg.starts_with("<svg") && svg.ends_with("</svg>") => {
                    stats.ok_passed += 1;
                }
                (valid, res) => {
                    stats.failures.push(format!(
                        "{rel}: expected ok render, got valid={valid} issues={:?} render={}",
                        val.issues,
                        res.map(|s| format!("svg({} bytes)", s.len()))
                            .unwrap_or_else(|e| e.to_string())
                    ));
                }
            }
        }
        "error" => {
            let expected_code = spec
                .code
                .as_deref()
                .unwrap_or_else(|| panic!("{rel}: expect=error requires `code`"));
            assert!(
                ctx.reg_codes.contains(expected_code),
                "{rel}: code `{expected_code}` not registered in error_codes()"
            );
            if let Some(tag) = spec.feature.as_deref() {
                assert!(
                    ctx.reg_tags.contains(tag),
                    "{rel}: feature `{tag}` not registered in feature_tags()"
                );
            }

            let val = validate_diagram_with_limits(lang, input, ctx.limits);
            let render = render_diagram_with_limits(
                lang,
                input,
                &DiagramRenderOptions::default(),
                ctx.limits,
            );
            if render.is_ok() || val.valid {
                stats.failures.push(format!(
                    "{rel}: expected error `{expected_code}`, but succeeded (valid={}, issues={:?})",
                    val.valid, val.issues
                ));
                return;
            }
            let matching_issue = val
                .issues
                .iter()
                .find(|i| i.severity == DiagramSeverity::Error && i.code == expected_code);
            let Some(issue) = matching_issue else {
                stats.failures.push(format!(
                    "{rel}: expected error code `{expected_code}`, got {:?}",
                    val.issues
                ));
                return;
            };
            if issue.message.is_empty() {
                stats
                    .failures
                    .push(format!("{rel}: error issue has empty message"));
                return;
            }
            if let Some(expected_tag) = spec.feature.as_deref()
                && issue.feature != Some(expected_tag)
            {
                stats.failures.push(format!(
                    "{rel}: expected feature tag `{expected_tag}`, got {:?}",
                    issue.feature
                ));
                return;
            }
            stats.error_verified += 1;

            if let Some(repair_spec) = &spec.repair {
                assert_eq!(repair_spec.expect, "ok", "{rel}: repair.expect must be ok");
                let out = repair_diagram_with_limits(lang, input, ctx.limits);
                let applied: Vec<&str> = out.applied_fixes.iter().map(|f| f.code).collect();
                for fc in &repair_spec.fix_codes {
                    if !applied.contains(&fc.as_str()) {
                        stats.failures.push(format!(
                            "{rel}: repair missing fix code `{fc}`, applied={applied:?}"
                        ));
                        return;
                    }
                    ctx.exercised_fix_codes.insert(fc.clone());
                }
                let has_error = out
                    .remaining
                    .iter()
                    .any(|i| i.severity == DiagramSeverity::Error);
                if has_error {
                    stats.failures.push(format!(
                        "{rel}: repair still has errors: {:?}",
                        out.remaining
                    ));
                    return;
                }
                match render_diagram_with_limits(
                    lang,
                    &out.source,
                    &DiagramRenderOptions::default(),
                    ctx.limits,
                ) {
                    Ok(svg) if svg.starts_with("<svg") && svg.ends_with("</svg>") => {
                        stats.repair_verified += 1;
                    }
                    other => {
                        stats.failures.push(format!(
                            "{rel}: repaired diagram failed to render: {other:?}"
                        ));
                    }
                }
            }
        }
        other => panic!("{rel}: unknown expect value `{other}`"),
    }
}

fn run_chart_json_case(
    ctx: &mut CorpusContext<'_>,
    chart_type: &str,
    input: &str,
    spec: &ExpectSpec,
    rel: &str,
    stats: &mut GroupStats,
) {
    if !spec.requires_features.iter().all(|f| feature_enabled(f)) {
        stats.skipped += 1;
        return;
    }

    let value: serde_json::Value =
        serde_json::from_str(input).unwrap_or_else(|e| panic!("{rel}: invalid JSON fixture: {e}"));

    match spec.expect.as_str() {
        "ok" => {
            stats.ok_total += 1;
            let issues = validate_chart_json_with_limits(chart_type, &value, ctx.limits)
                .unwrap_or_else(|e| panic!("{rel}: validate_chart_json_with_limits failed: {e}"));
            let render = render_chart_from_value_with_limits(chart_type, &value, ctx.limits);
            match (issues.is_empty(), render) {
                (true, Ok(svg)) if svg.starts_with("<svg") && svg.ends_with("</svg>") => {
                    stats.ok_passed += 1;
                }
                (_, res) => {
                    stats.failures.push(format!(
                        "{rel}: expected ok chart render for `{chart_type}`, issues={issues:?}, render={}",
                        res.map(|s| format!("svg({} bytes)", s.len()))
                            .unwrap_or_else(|e| e.to_string())
                    ));
                }
            }
        }
        "error" => {
            let expected_code = spec
                .code
                .as_deref()
                .unwrap_or_else(|| panic!("{rel}: expect=error requires `code`"));
            assert!(
                ctx.reg_codes.contains(expected_code),
                "{rel}: code `{expected_code}` not registered in error_codes()"
            );
            if let Some(tag) = spec.feature.as_deref() {
                assert!(
                    ctx.reg_tags.contains(tag),
                    "{rel}: feature `{tag}` not registered in feature_tags()"
                );
            }

            let issues = validate_chart_json_with_limits(chart_type, &value, ctx.limits)
                .unwrap_or_else(|e| panic!("{rel}: validate_chart_json_with_limits failed: {e}"));
            let render = render_chart_from_value_with_limits(chart_type, &value, ctx.limits);
            if render.is_ok() || issues.is_empty() {
                stats.failures.push(format!(
                    "{rel}: expected error `{expected_code}`, but render/validate succeeded (issues={issues:?})"
                ));
                return;
            }
            let Some(matched) = issues.iter().find(|i| i.code == expected_code) else {
                stats.failures.push(format!(
                    "{rel}: expected issue code `{expected_code}`, got {issues:?}"
                ));
                return;
            };
            if matched.message.is_empty() {
                stats
                    .failures
                    .push(format!("{rel}: issue has empty message"));
                return;
            }
            if let Some(expected_tag) = spec.feature.as_deref()
                && matched.feature != Some(expected_tag)
            {
                stats.failures.push(format!(
                    "{rel}: expected feature tag `{expected_tag}`, got {:?}",
                    matched.feature
                ));
                return;
            }
            stats.error_verified += 1;

            if let Some(repair_spec) = &spec.repair {
                assert_eq!(repair_spec.expect, "ok", "{rel}: repair.expect must be ok");
                let out = repair_chart_json_with_limits(chart_type, &value, ctx.limits)
                    .unwrap_or_else(|e| panic!("{rel}: repair failed: {e}"));
                let applied: Vec<&str> = out.applied_fixes.iter().map(|f| f.code).collect();
                for fc in &repair_spec.fix_codes {
                    if !applied.contains(&fc.as_str()) {
                        stats.failures.push(format!(
                            "{rel}: repair missing fix code `{fc}`, applied={applied:?}"
                        ));
                        return;
                    }
                    ctx.exercised_fix_codes.insert(fc.clone());
                }
                if !out.remaining.is_empty() {
                    stats.failures.push(format!(
                        "{rel}: repair still has remaining issues: {:?}",
                        out.remaining
                    ));
                    return;
                }
                match render_chart_from_value_with_limits(chart_type, &out.value, ctx.limits) {
                    Ok(svg) if svg.starts_with("<svg") && svg.ends_with("</svg>") => {
                        stats.repair_verified += 1;
                    }
                    other => {
                        stats.failures.push(format!(
                            "{rel}: repaired chart JSON failed to render: {other:?}"
                        ));
                    }
                }
            }
        }
        other => panic!("{rel}: unknown expect value `{other}`"),
    }
}

fn run_sources_case(
    ctx: &CorpusContext<'_>,
    format_slug: &str,
    input: &str,
    spec: &ExpectSpec,
    rel: &str,
    stats: &mut GroupStats,
) {
    #[cfg(not(feature = "sources"))]
    {
        let _ = (ctx, format_slug, input, spec, rel);
        stats.skipped += 1;
    }
    #[cfg(feature = "sources")]
    {
        if !spec.requires_features.iter().all(|f| feature_enabled(f)) {
            stats.skipped += 1;
            return;
        }
        let fmt = SourceFormat::parse(format_slug)
            .unwrap_or_else(|| panic!("{rel}: unknown source format `{format_slug}`"));

        match spec.expect.as_str() {
            "ok" => {
                stats.ok_total += 1;
                match convert_source_with_limits(fmt, input, ctx.limits) {
                    Ok(converted) => {
                        if feature_enabled(converted.language.as_str()) {
                            match render_diagram_with_limits(
                                converted.language,
                                &converted.source,
                                &DiagramRenderOptions::default(),
                                ctx.limits,
                            ) {
                                Ok(svg) if svg.starts_with("<svg") && svg.ends_with("</svg>") => {
                                    stats.ok_passed += 1;
                                }
                                other => {
                                    stats.failures.push(format!(
                                        "{rel}: converted source failed to render: {other:?}"
                                    ));
                                }
                            }
                        } else {
                            stats.ok_passed += 1;
                        }
                    }
                    Err(e) => {
                        stats
                            .failures
                            .push(format!("{rel}: convert_source_with_limits failed: {e}"));
                    }
                }
            }
            "error" => {
                let expected_code = spec
                    .code
                    .as_deref()
                    .unwrap_or_else(|| panic!("{rel}: expect=error requires `code`"));
                assert!(
                    ctx.reg_codes.contains(expected_code),
                    "{rel}: code `{expected_code}` not registered in error_codes()"
                );
                if let Some(tag) = spec.feature.as_deref() {
                    assert!(
                        ctx.reg_tags.contains(tag),
                        "{rel}: feature `{tag}` not registered in feature_tags()"
                    );
                }

                match convert_source_with_limits(fmt, input, ctx.limits) {
                    Ok(converted) => {
                        stats.failures.push(format!(
                            "{rel}: expected source error `{expected_code}`, got {}",
                            converted.language.as_str()
                        ));
                    }
                    Err(err) => {
                        if err.code() != expected_code || err.to_string().is_empty() {
                            stats.failures.push(format!(
                                "{rel}: expected source error code `{expected_code}`, got `{}` ({err})",
                                err.code()
                            ));
                        } else {
                            stats.error_verified += 1;
                        }
                    }
                }
            }
            other => panic!("{rel}: unknown expect value `{other}`"),
        }
    }
}

#[test]
fn llm_corpus_meets_regression_gate_and_contract() {
    let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/corpus"));
    assert!(root.is_dir(), "missing corpus root at {}", root.display());

    let mut expect_files = Vec::new();
    collect_expect_files(root, &mut expect_files);
    assert!(
        !expect_files.is_empty(),
        "no *.expect.json files found under {}",
        root.display()
    );

    let reg_codes: BTreeSet<&str> = error_codes().iter().map(|c| c.code).collect();
    let reg_tags: BTreeSet<&str> = feature_tags().iter().map(|t| t.tag).collect();
    let limits = RenderLimits::default();
    let mut ctx = CorpusContext {
        limits: &limits,
        reg_codes: &reg_codes,
        reg_tags: &reg_tags,
        exercised_fix_codes: BTreeSet::new(),
    };

    let mut groups: BTreeMap<String, GroupStats> = BTreeMap::new();
    let mut core_chart_types_seen: BTreeSet<String> = BTreeSet::new();
    let mut source_formats_seen: BTreeSet<String> = BTreeSet::new();

    for expect_path in expect_files {
        let rel = expect_path
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .to_string();
        let raw_expect = fs::read_to_string(&expect_path)
            .unwrap_or_else(|e| panic!("read {}: {e}", expect_path.display()));
        let spec: ExpectSpec = serde_json::from_str(&raw_expect)
            .unwrap_or_else(|e| panic!("parse {}: {e}", expect_path.display()));
        assert!(!spec.model.trim().is_empty(), "{rel}: empty model");
        assert!(
            !spec.prompt_category.trim().is_empty(),
            "{rel}: empty prompt_category"
        );

        let input_path = find_sibling_input(&expect_path);
        let mut input = fs::read_to_string(&input_path)
            .unwrap_or_else(|e| panic!("read {}: {e}", input_path.display()));
        if spec
            .repair
            .as_ref()
            .is_some_and(|r| r.fix_codes.iter().any(|c| c == "normalize_crlf"))
            && !input.contains('\r')
        {
            // `.gitattributes` normalizes checked-in text fixtures to LF; restore CRLF when verifying CRLF repair.
            input = input.replace('\n', "\r\n");
        }

        let mut parts = expect_path.strip_prefix(root).unwrap().components();
        let top = parts
            .next()
            .expect("top-level corpus dir")
            .as_os_str()
            .to_string_lossy()
            .to_string();

        let stats = groups.entry(top.clone()).or_default();
        stats.total += 1;

        if let Some(lang) = DiagramLanguage::parse(&top) {
            run_diagram_case(&mut ctx, lang, &input, &spec, &rel, stats);
        } else if top == "chart_json" {
            let chart_type = parts
                .next()
                .expect("chart_json/<chart_type> dir")
                .as_os_str()
                .to_string_lossy()
                .to_string();
            core_chart_types_seen.insert(chart_type.clone());
            run_chart_json_case(&mut ctx, &chart_type, &input, &spec, &rel, stats);
        } else if top == "sources" {
            let fmt_slug = parts
                .next()
                .expect("sources/<format> dir")
                .as_os_str()
                .to_string_lossy()
                .to_string();
            source_formats_seen.insert(fmt_slug.clone());
            run_sources_case(&ctx, &fmt_slug, &input, &spec, &rel, stats);
        } else {
            panic!("unexpected top-level corpus directory `{top}` ({rel})");
        }
    }

    println!("\n=== charts-rs LLM Corpus Summary ===");
    println!(
        "{:<12} {:>7} {:>11} {:>8} {:>7} {:>8} {:>8}",
        "group", "total", "ok_pass", "rate%", "err_ok", "rep_ok", "skipped"
    );
    let mut all_failures = Vec::new();
    let mut total_skipped = 0usize;
    for (group, stats) in &groups {
        let rate = if stats.ok_total > 0 {
            (stats.ok_passed as f64 / stats.ok_total as f64) * 100.0
        } else {
            100.0
        };
        println!(
            "{:<12} {:>7} {:>5}/{:<5} {:>7.2}% {:>8} {:>7} {:>8}",
            group,
            stats.total,
            stats.ok_passed,
            stats.ok_total,
            rate,
            stats.error_verified,
            stats.repair_verified,
            stats.skipped
        );
        if stats.ok_total > 0 {
            assert!(
                stats.ok_passed * 100 >= stats.ok_total * 98,
                "corpus group `{group}` pass rate {:.2}% fell below 98% gate",
                rate
            );
        }
        total_skipped += stats.skipped;
        all_failures.extend(stats.failures.iter().cloned());
    }

    assert!(
        all_failures.is_empty(),
        "corpus failures ({}):\n{}",
        all_failures.len(),
        all_failures.join("\n")
    );

    #[cfg(all(
        feature = "mermaid",
        feature = "dot",
        feature = "dbml",
        feature = "wavedrom",
        feature = "svgbob",
        feature = "plantuml",
        feature = "c4",
        feature = "d2",
        feature = "sources"
    ))]
    {
        assert_eq!(
            total_skipped, 0,
            "all-features build must execute every corpus case without skips"
        );
        for lang in [
            "mermaid", "dot", "dbml", "wavedrom", "svgbob", "plantuml", "c4", "d2",
        ] {
            let count = groups.get(lang).map_or(0, |s| s.total);
            assert!(
                count >= 50,
                "diagram group `{lang}` must have >= 50 pairs, found {count}"
            );
        }
        let json_count = groups.get("chart_json").map_or(0, |s| s.total);
        assert!(
            json_count >= 67,
            "chart_json must have >= 67 pairs, found {json_count}"
        );
        assert_eq!(
            core_chart_types_seen.len(),
            33,
            "chart_json must cover all 33 core chart types, got {core_chart_types_seen:?}"
        );
        let src_count = groups.get("sources").map_or(0, |s| s.total);
        assert!(
            src_count >= 20,
            "sources must have >= 20 pairs, found {src_count}"
        );
        assert_eq!(
            source_formats_seen.len(),
            10,
            "sources must cover all 10 SourceFormats, got {source_formats_seen:?}"
        );
        for fix_code in [
            "rename_field",
            "number_from_string",
            "bool_from_string",
            "normalize_enum_case",
            "prepend_color_hash",
            "strip_bom",
            "normalize_crlf",
            "strip_markdown_fence",
        ] {
            assert!(
                ctx.exercised_fix_codes.contains(fix_code),
                "corpus repair cases must exercise `{fix_code}` (exercised: {:?})",
                ctx.exercised_fix_codes
            );
        }
    }
    #[cfg(not(all(
        feature = "mermaid",
        feature = "dot",
        feature = "dbml",
        feature = "wavedrom",
        feature = "svgbob",
        feature = "plantuml",
        feature = "c4",
        feature = "d2",
        feature = "sources"
    )))]
    {
        let _ = (
            total_skipped,
            &core_chart_types_seen,
            &source_formats_seen,
            &ctx.exercised_fix_codes,
        );
    }
}
