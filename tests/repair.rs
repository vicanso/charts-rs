#[cfg(feature = "d2")]
use charts_rs::DiagramSeverity;
use charts_rs::{
    DiagramLanguage, RenderLimits, RepairOptions, render_chart_from_value, render_diagram,
    repair_chart_json, repair_chart_json_with_limits, repair_chart_json_with_options,
    repair_diagram, repair_diagram_with_limits,
};
use serde_json::json;

#[test]
fn repair_chart_json_handles_all_five_json_fix_rules_and_renders() {
    let broken = json!({
        "theme": "Dark",
        "widht": "640",
        "height": "420",
        "background_color": "0f172a",
        "series_colors": ["38bdf8", "a855f7ff"],
        "title_align": "Left",
        "x_axis_data": ["Q1", "Q2", "Q3"],
        "series_list": [
            {
                "name": "Revenue",
                "lable_show": "True",
                "data": ["120", "185.5", "-12"]
            }
        ]
    });

    // Default renderer must NEVER repair implicitly.
    assert!(render_chart_from_value("bar", &broken).is_err());

    let out = repair_chart_json("bar", &broken).unwrap();
    assert!(
        out.remaining.is_empty(),
        "unexpected remaining issues: {:?}",
        out.remaining
    );
    assert_eq!(out.value["theme"], "dark");
    assert_eq!(out.value["width"], 640);
    assert_eq!(out.value["height"], 420);
    assert_eq!(out.value["background_color"], "#0f172a");
    assert_eq!(out.value["series_colors"], json!(["#38bdf8", "#a855f7ff"]));
    assert_eq!(out.value["title_align"], "left");
    assert_eq!(out.value["series_list"][0]["label_show"], true);
    assert_eq!(
        out.value["series_list"][0]["data"],
        json!([120, 185.5, -12])
    );

    let codes: Vec<&str> = out.applied_fixes.iter().map(|f| f.code).collect();
    for expected in [
        "normalize_enum_case",
        "rename_field",
        "number_from_string",
        "prepend_color_hash",
        "bool_from_string",
    ] {
        assert!(
            codes.contains(&expected),
            "missing fix code `{expected}` in {codes:?}"
        );
    }

    let svg = render_chart_from_value("bar", &out.value).unwrap();
    assert!(svg.starts_with("<svg"));
    assert!(svg.ends_with("</svg>"));
}

#[test]
fn repair_chart_json_refuses_ambiguous_inputs_and_preserves_table_and_dates() {
    // 1. Ambiguous typo ties (`mix` vs `min`/`max`, `z` vs `x`/`y`), distance >= 3,
    //    existing target collision, and dual unknown keys targeting same canonical field.
    let ambiguous = json!({
        "mix": 10,
        "z": 5,
        "x_axis": ["A"],
        "widht": 500,
        "width": 600,
        "x_axis_data": ["A"],
        "series_list": [{"name": "S", "data": [1]}]
    });
    let out = repair_chart_json("gauge", &ambiguous).unwrap();
    assert!(out.applied_fixes.is_empty(), "{:?}", out.applied_fixes);
    assert_eq!(out.value, ambiguous);
    assert!(out.remaining.iter().any(|i| i.code == "unknown_field"));

    let dual_typo = json!({
        "widht": 500,
        "widt": 600,
        "x_axis_data": ["A"],
        "series_list": [{"name": "S", "data": [1]}]
    });
    let out_dual = repair_chart_json("bar", &dual_typo).unwrap();
    assert!(out_dual.applied_fixes.is_empty());
    assert_eq!(out_dual.remaining.len(), 2);

    // 2. Ambiguous / invalid number, bool, enum, and color strings are NOT rewritten.
    let bad_scalars = json!({
        "width": "1,200",
        "height": "NaN",
        "legend_show": "yes",
        "title_align": "middle",
        "background_color": "red",
        "series_colors": ["12345", "gggggg"],
        "x_axis_data": ["A"],
        "series_list": [{"name": "S", "data": ["inf", "12px"]}]
    });
    let out_bad = repair_chart_json("bar", &bad_scalars).unwrap();
    assert!(
        out_bad.applied_fixes.is_empty(),
        "{:?}",
        out_bad.applied_fixes
    );
    assert_eq!(out_bad.value, bad_scalars);
    assert!(!out_bad.remaining.is_empty());

    // 3. Date strings in XValue/XValues and string cells in TableChart must not be touched.
    let timeline = json!({
        "x_axis_type": "time",
        "x_axis_min": "2024-03-01",
        "x_axis_values": ["2024-03-01", "2024-03-02", "1709337600"],
        "series_list": [{"name": "S", "data": [10, 20, 30]}]
    });
    let out_time = repair_chart_json("line", &timeline).unwrap();
    assert_eq!(out_time.value["x_axis_min"], "2024-03-01");
    assert_eq!(
        out_time.value["x_axis_values"],
        json!(["2024-03-01", "2024-03-02", 1709337600])
    );

    let table = json!({
        "title_text": "Scores",
        "data": [
            ["Metric", "Value", "Flag", "Trend"],
            ["Coverage", "97.32", "true", [1, "2", 3]]
        ]
    });
    let out_table = repair_chart_json("table", &table).unwrap();
    assert_eq!(out_table.value["data"][1][1], "97.32");
    assert_eq!(out_table.value["data"][1][2], "true");
    assert_eq!(out_table.value["data"][1][3], json!([1, 2, 3]));
    assert_eq!(out_table.applied_fixes.len(), 1);
    assert!(out_table.remaining.is_empty());

    // 4. Waterfall Tuple and Scatter Symbol AnyOf cases.
    let wf = json!({
        "x_axis_data": ["Start", "Total"],
        "data": ["100", ["100", "false"]]
    });
    let out_wf = repair_chart_json("waterfall", &wf).unwrap();
    assert!(out_wf.remaining.is_empty(), "{:?}", out_wf.remaining);
    assert_eq!(out_wf.value["data"], json!([100, [100, false]]));

    let scatter = json!({
        "series_symbols": ["Diamond"],
        "series_list": [{"name": "P", "data": [1, 2, 3, 4]}]
    });
    let out_scatter = repair_chart_json("scatter", &scatter).unwrap();
    assert!(out_scatter.remaining.is_empty());
    assert_eq!(out_scatter.value["series_symbols"], json!(["diamond"]));
}

#[test]
fn repair_chart_json_handles_inline_theme_trees_multi_and_options() {
    let treemap = json!({
        "theme": {
            "extends": "Dark",
            "background_color": "111827"
        },
        "series_data": [{
            "name": "Root",
            "children": [{"name": "Leaf", "value": "42"}]
        }]
    });
    let out_tree = repair_chart_json("treemap", &treemap).unwrap();
    assert!(out_tree.remaining.is_empty(), "{:?}", out_tree.remaining);
    assert_eq!(out_tree.value["theme"]["extends"], "dark");
    assert_eq!(out_tree.value["theme"]["background_color"], "#111827");
    assert_eq!(out_tree.value["series_data"][0]["children"][0]["value"], 42);

    let mut multi = json!({
        "columns": "2",
        "child_charts": [
            {
                "type": "Bar",
                "widht": "300",
                "x_axis_data": ["A"],
                "series_list": [{"name": "S", "data": ["12"]}]
            },
            {
                "type": "Pie",
                "rose_type": "false",
                "series_list": [{"name": "Share", "data": ["100"]}]
            }
        ]
    });
    if cfg!(feature = "mermaid") {
        multi["child_charts"].as_array_mut().unwrap().push(json!({
            "type": "Mermaid",
            "source": "\u{feff}```mermaid\r\nflowchart LR\r\n  A --> B\r\n```"
        }));
    }
    let out_multi = repair_chart_json("multi", &multi).unwrap();
    assert!(out_multi.remaining.is_empty(), "{:?}", out_multi.remaining);
    assert_eq!(out_multi.value["columns"], 2);
    assert_eq!(out_multi.value["child_charts"][0]["type"], "bar");
    assert_eq!(out_multi.value["child_charts"][0]["width"], 300);
    assert_eq!(out_multi.value["child_charts"][1]["rose_type"], false);
    if cfg!(feature = "mermaid") {
        assert_eq!(
            out_multi.value["child_charts"][2]["source"],
            "flowchart LR\n  A --> B"
        );
    }

    // max_fixes cap & limits variant
    let mut opts = RepairOptions::default();
    opts.max_fixes = 2;
    let capped = repair_chart_json_with_options(
        "bar",
        &json!({
            "widht": "500",
            "height": "400",
            "title_align": "Left",
            "x_axis_data": ["A"],
            "series_list": [{"name": "S", "data": [1]}]
        }),
        &opts,
        None,
    )
    .unwrap();
    assert_eq!(capped.applied_fixes.len(), 2);
    assert!(!capped.remaining.is_empty());

    let limited = repair_chart_json_with_limits(
        "bar",
        &json!({
            "width": "6000",
            "x_axis_data": ["A"],
            "series_list": [{"name": "S", "data": [1]}]
        }),
        &RenderLimits::default(),
    )
    .unwrap();
    assert!(limited.remaining.is_empty());
}

#[test]
fn repair_diagram_handles_bom_crlf_fences_and_safety_guards() {
    #[cfg(feature = "mermaid")]
    {
        let raw = "\u{feff}  ```mermaid\r\n  flowchart LR\r\n    A --> B\r\n  ```\r\n";
        assert!(render_diagram(DiagramLanguage::Mermaid, raw, &Default::default()).is_err());

        let out = repair_diagram(DiagramLanguage::Mermaid, raw);
        let codes: Vec<&str> = out.applied_fixes.iter().map(|f| f.code).collect();
        assert_eq!(
            codes,
            vec!["strip_bom", "normalize_crlf", "strip_markdown_fence"]
        );
        assert_eq!(out.source, "flowchart LR\n  A --> B");
        assert!(out.remaining.is_empty(), "{:?}", out.remaining);
        let svg =
            render_diagram(DiagramLanguage::Mermaid, &out.source, &Default::default()).unwrap();
        assert!(svg.starts_with("<svg"));

        // Must NOT strip mismatched fence language tags.
        let wrong_fence = "```dot\nflowchart LR\n  A --> B\n```";
        let kept_wrong = repair_diagram(DiagramLanguage::Mermaid, wrong_fence);
        assert!(kept_wrong.applied_fixes.is_empty());
        assert_eq!(kept_wrong.source, wrong_fence);

        // Must NOT strip across multiple separate fenced blocks.
        let multi_fence =
            "```mermaid\nflowchart LR\n  A --> B\n```\n\n```mermaid\nflowchart LR\n  C --> D\n```";
        let kept_multi = repair_diagram(DiagramLanguage::Mermaid, multi_fence);
        assert!(kept_multi.applied_fixes.is_empty());
        assert_eq!(kept_multi.source, multi_fence);
    }

    #[cfg(feature = "svgbob")]
    {
        let bob = "\u{feff}~~~\n+---+   +---+\n| A |-->| B |\n+---+   +---+\n~~~";
        let out =
            repair_diagram_with_limits(DiagramLanguage::Svgbob, bob, &RenderLimits::default());
        assert!(out.remaining.is_empty(), "{:?}", out.remaining);
        assert!(
            out.applied_fixes.iter().any(|f| f.code == "strip_bom")
                && out
                    .applied_fixes
                    .iter()
                    .any(|f| f.code == "strip_markdown_fence")
        );
        let svg =
            render_diagram(DiagramLanguage::Svgbob, &out.source, &Default::default()).unwrap();
        assert!(svg.starts_with("<svg"));
    }

    #[cfg(feature = "d2")]
    {
        // Outer ```` protects inner ``` inside D2 |md ... | markdown block.
        let d2_md = "````d2\nnote: |md\n```rust\nfn hi() {}\n```\n|\na -> b\n````";
        let out = repair_diagram(DiagramLanguage::D2, d2_md);
        assert!(
            out.applied_fixes
                .iter()
                .any(|f| f.code == "strip_markdown_fence")
        );
        assert!(
            !out.remaining
                .iter()
                .any(|i| i.severity == DiagramSeverity::Error)
        );
    }

    // Also ensure un-gated repair_diagram works even when diagram features are off,
    // and disabling repair_diagram_source works cleanly.
    let raw_bom = "\u{feff}digraph {\r\n  A -> B;\r\n}";
    let diag_out =
        repair_diagram_with_limits(DiagramLanguage::Dot, raw_bom, &RenderLimits::default());
    assert_eq!(repair_diagram(DiagramLanguage::Dot, raw_bom), diag_out);
    assert_eq!(diag_out.source, "digraph {\n  A -> B;\n}");
    assert_eq!(
        diag_out
            .applied_fixes
            .iter()
            .map(|f| f.code)
            .collect::<Vec<_>>(),
        vec!["strip_bom", "normalize_crlf"]
    );

    #[cfg(feature = "dot")]
    {
        assert!(diag_out.remaining.is_empty());
        let svg =
            render_diagram(DiagramLanguage::Dot, &diag_out.source, &Default::default()).unwrap();
        assert!(svg.starts_with("<svg"));

        let mut no_src = RepairOptions::default();
        no_src.repair_diagram_source = false;
        let dot_json = json!({
            "widht": "500",
            "source": "```dot\ndigraph { A -> B; }\n```"
        });
        let out = repair_chart_json_with_options("dot", &dot_json, &no_src, None).unwrap();
        assert_eq!(out.value["width"], 500);
        assert_eq!(out.value["source"], "```dot\ndigraph { A -> B; }\n```");
        assert!(!out.remaining.is_empty());
    }
    #[cfg(not(feature = "dot"))]
    {
        let mut no_src = RepairOptions::default();
        no_src.repair_diagram_source = false;
        assert!(!no_src.repair_diagram_source);
        assert_eq!(diag_out.remaining[0].code, "feature_disabled");
    }
}

#[test]
fn repair_is_deterministic_idempotent_and_render_never_auto_repairs() {
    use charts_rs::{render_chart_from_json, validate_chart_json};

    // 1. Auto-repair never runs inside default render APIs.
    let repairable_json = r#"{"widht":"500","theme":"Dark","x_axis_data":["A","B"],"series_list":[{"name":"S","data":[1,2]}]}"#;
    assert!(render_chart_from_json("bar", repairable_json).is_err());
    let repairable_val: serde_json::Value = serde_json::from_str(repairable_json).unwrap();
    assert!(render_chart_from_value("bar", &repairable_val).is_err());
    assert!(
        render_diagram(
            DiagramLanguage::Mermaid,
            "\u{feff}```mermaid\r\nflowchart LR\r\n  A --> B\r\n```",
            &Default::default()
        )
        .is_err()
    );

    // 2. repair_chart_json* is deterministic & idempotent, including NonNegative ("0") fields.
    let limits = RenderLimits::default();
    let venn_str_zero = json!({
        "widht": "400",
        "stroke_width": "0",
        "data": [{"sets": ["A"], "value": 10}, {"sets": ["B"], "value": 8}]
    });
    let r1 = repair_chart_json_with_limits("venn", &venn_str_zero, &limits).unwrap();
    let r2 = repair_chart_json_with_limits("venn", &venn_str_zero, &limits).unwrap();
    assert_eq!(r1, r2);
    assert_eq!(r1.value["width"], 400);
    assert_eq!(r1.value["stroke_width"], 0);
    assert!(r1.remaining.is_empty(), "{:?}", r1.remaining);
    assert!(validate_chart_json("venn", &r1.value).unwrap().is_empty());

    let r_idem = repair_chart_json_with_limits("venn", &r1.value, &limits).unwrap();
    assert!(r_idem.applied_fixes.is_empty());
    assert_eq!(r_idem.value, r1.value);

    // 3. repair_diagram* is deterministic & idempotent across languages regardless of enabled features.
    let raw_diag = "\u{feff}```mermaid\r\nflowchart LR\r\n  A --> B\r\n```\r\n";
    let d1 = repair_diagram_with_limits(DiagramLanguage::Mermaid, raw_diag, &limits);
    let d2 = repair_diagram_with_limits(DiagramLanguage::Mermaid, raw_diag, &limits);
    assert_eq!(d1, d2);
    assert_eq!(d1.source, "flowchart LR\n  A --> B");
    let d_idem = repair_diagram_with_limits(DiagramLanguage::Mermaid, &d1.source, &limits);
    assert!(d_idem.applied_fixes.is_empty());
    assert_eq!(d_idem.source, d1.source);
}
