use charts_rs::{
    DiagramLanguage, DiagramRenderOptions, render_chart_from_json, render_chart_from_value,
    render_diagram,
};
#[cfg(feature = "png")]
use charts_rs::{chart_example, list_chart_types};
use serde_json::{Value, json};

#[cfg(feature = "png")]
fn assert_raster_zero_diff(label: &str, svg_off: &str, svg_on: &str) {
    let (w0, h0, rgba0) = charts_rs::svg_to_rgba(svg_off, None, None)
        .unwrap_or_else(|e| panic!("{label}: static svg_to_rgba failed: {e}"));
    let (w1, h1, rgba1) = charts_rs::svg_to_rgba(svg_on, None, None)
        .unwrap_or_else(|e| panic!("{label}: animated svg_to_rgba failed: {e}"));
    assert_eq!((w0, h0), (w1, h1), "{label}: raster dimensions diverged");
    assert_eq!(rgba0, rgba1, "{label}: RGBA pixels differed");

    let png0 = charts_rs::svg_to_png(svg_off)
        .unwrap_or_else(|e| panic!("{label}: static svg_to_png failed: {e}"));
    let png1 = charts_rs::svg_to_png(svg_on)
        .unwrap_or_else(|e| panic!("{label}: animated svg_to_png failed: {e}"));
    assert_eq!(png0, png1, "{label}: PNG bytes differed");
}

#[allow(dead_code)]
fn assert_no_duplicate_titles_in_links(label: &str, svg: &str) {
    let mut rest = svg;
    let mut link_count = 0usize;
    while let Some(start) = rest.find("<a ") {
        let after_start = &rest[start..];
        let end = after_start
            .find("</a>")
            .unwrap_or_else(|| panic!("{label}: unclosed <a> tag in SVG"));
        let anchor_block = &after_start[..end];
        let title_count = anchor_block.matches("<title>").count();
        assert!(
            title_count <= 1,
            "{label}: expected at most 1 <title> inside <a>, got {title_count} in {anchor_block}"
        );
        link_count += 1;
        rest = &after_start[end + 4..];
    }
    assert!(link_count > 0, "{label}: expected at least one <a> element");
}

fn render_with_flag(chart_type: &str, mut value: Value, key: &str, val: Value) -> String {
    let obj = value.as_object_mut().expect("object fixture");
    obj.insert(key.to_string(), val);
    render_chart_from_value(chart_type, &value)
        .unwrap_or_else(|e| panic!("{chart_type} ({key}): render failed: {e}"))
}

#[test]
fn r46_five_core_charts_hover_tooltips_and_feature_matrix() {
    let cases: [(&str, Value); 8] = [
        (
            "calendar",
            json!({
                "start_date": "2024-01-01",
                "end_date": "2024-02-15",
                "data": [["2024-01-05", 4], ["2024-01-12", 9]]
            }),
        ),
        (
            "gauge_multi_ring",
            json!({
                "multi_ring": true,
                "series_list": [
                    {"name": "CPU", "data": [72]},
                    {"name": "Mem", "data": [54]},
                    {"name": "Zero", "data": [0]}
                ]
            }),
        ),
        (
            "gauge_pointer",
            json!({
                "series_list": [
                    {"name": "Primary", "data": [64]},
                    {"name": "Secondary", "data": [38]}
                ]
            }),
        ),
        (
            "gauge_pointerless",
            json!({
                "show_pointer": false,
                "series_list": [{"name": "Completion", "data": [78]}]
            }),
        ),
        (
            "gauge_pointerless_thresholds",
            json!({
                "show_pointer": false,
                "thresholds": [40, 80, 100],
                "colors": ["#22c55e", "#f59e0b", "#ef4444"],
                "series_list": [
                    {"name": "StageA", "data": [65]},
                    {"name": "StageB", "data": [45]}
                ]
            }),
        ),
        (
            "parallel",
            json!({
                "x_axis_data": ["Cost", "Speed", "Quality"],
                "series_list": [
                    {"name": "Plan A", "data": [12, 85, 92]},
                    {"name": "Plan B", "data": [25, 60, null]}
                ]
            }),
        ),
        (
            "radar",
            json!({
                "indicators": [
                    {"name": "Latency", "max": 100},
                    {"name": "Throughput", "max": 100},
                    {"name": "Cost", "max": 100}
                ],
                "series_list": [
                    {"name": "v2", "data": [80, 90, null]}
                ]
            }),
        ),
        (
            "theme_river",
            json!({
                "x_axis_data": ["Q1", "Q2", "Q3"],
                "series_list": [
                    {"name": "Search", "data": [15, 25, 30]},
                    {"name": "Social", "data": [10, 0, 20]}
                ]
            }),
        ),
    ];

    for (label, base_val) in cases {
        let chart_type = if label.starts_with("gauge") {
            "gauge"
        } else {
            label
        };

        let default_svg = render_chart_from_value(chart_type, &base_val).unwrap();
        assert!(
            !default_svg.contains("ct-trigger")
                && !default_svg.contains("ct-tip")
                && !default_svg.contains("<title>"),
            "{label}: default tooltip_show=false emitted tooltip markup"
        );

        let tip_svg = render_with_flag(chart_type, base_val.clone(), "tooltip_show", json!(true));
        assert!(
            tip_svg.contains("ct-trigger"),
            "{label}: missing ct-trigger"
        );
        assert!(tip_svg.contains("<title>"), "{label}: missing <title>");
        assert!(
            tip_svg.contains("<text") && tip_svg.contains("ct-tip"),
            "{label}: missing .ct-tip text"
        );
        assert!(
            tip_svg.contains(".ct-trigger:hover+.ct-tip"),
            "{label}: missing TOOLTIP_STYLE"
        );

        // Combine tooltip_show with animation, sketch, text_as_paths, compact, and dark_theme.
        let mut combined = base_val.clone();
        let obj = combined.as_object_mut().unwrap();
        obj.insert("tooltip_show".into(), json!(true));
        obj.insert("animation".into(), json!(true));
        obj.insert("sketch".into(), json!(true));
        obj.insert("compact".into(), json!(true));
        obj.insert("dark_theme".into(), json!("dark"));
        let combined_svg = render_chart_from_value(chart_type, &combined).unwrap();
        assert!(
            combined_svg.contains("ct-trigger")
                && combined_svg.contains("ct-tip")
                && combined_svg.contains("<title>")
                && combined_svg.contains("@media (prefers-color-scheme: dark)")
                && combined_svg.contains("@keyframes"),
            "{label}: combined mode dropped tooltip/animation/dark markup"
        );

        let mut paths_doc = base_val;
        let pobj = paths_doc.as_object_mut().unwrap();
        pobj.insert("tooltip_show".into(), json!(true));
        pobj.insert("text_as_paths".into(), json!(true));
        let paths_svg = render_chart_from_value(chart_type, &paths_doc).unwrap();
        assert!(
            paths_svg.contains("ct-trigger")
                && paths_svg.contains("ct-tip")
                && paths_svg.contains("<title>"),
            "{label}: text_as_paths mode dropped tooltip markup"
        );
    }
}

#[test]
fn r46_diagram_tooltips_emit_titles_without_ct_tip_or_duplicates() {
    struct DiagramCase {
        lang: DiagramLanguage,
        type_name: &'static str,
        source: &'static str,
        linked_source: Option<&'static str>,
    }

    let cases: &[DiagramCase] = &[
        #[cfg(feature = "mermaid")]
        DiagramCase {
            lang: DiagramLanguage::Mermaid,
            type_name: "mermaid",
            source: "flowchart LR\n  A[Client App] -->|HTTPS| B[API Gateway]",
            linked_source: Some(
                "flowchart LR\n  A[Client App] --> B[API Gateway]\n  click A \"https://example.com\" \"Open docs\"",
            ),
        },
        #[cfg(feature = "dot")]
        DiagramCase {
            lang: DiagramLanguage::Dot,
            type_name: "dot",
            source: "digraph G { subgraph cluster_c { label=\"Core\"; A [label=\"Alpha\"]; B [label=\"Beta\"]; } A -> B [label=\"calls\"]; }",
            linked_source: Some(
                "digraph G { A [label=\"Alpha\" URL=\"https://example.com\" tooltip=\"Custom Alpha\"]; A -> B [label=\"go\"]; }",
            ),
        },
        #[cfg(feature = "dbml")]
        DiagramCase {
            lang: DiagramLanguage::Dbml,
            type_name: "dbml",
            source: "Table users {\n  id int [pk]\n  email varchar\n}\nTable orders {\n  id int [pk]\n  user_id int\n}\nRef: orders.user_id > users.id",
            linked_source: None,
        },
        #[cfg(feature = "wavedrom")]
        DiagramCase {
            lang: DiagramLanguage::WaveDrom,
            type_name: "wavedrom",
            source: "{ signal: [ { name: \"clk\", wave: \"p...\" }, { name: \"req\", wave: \"01.0\", node: \".a..\" }, { name: \"ack\", wave: \"0.10\", node: \"..b.\" } ], edge: [\"a->b latency\"] }",
            linked_source: None,
        },
        #[cfg(feature = "svgbob")]
        DiagramCase {
            lang: DiagramLanguage::Svgbob,
            type_name: "svgbob",
            source: "+--------+     +--------+\n| Client | --> | Server |\n+--------+     +--------+",
            linked_source: Some(
                "+----------------------+\n| https://example.com  |\n+----------------------+",
            ),
        },
        #[cfg(feature = "plantuml")]
        DiagramCase {
            lang: DiagramLanguage::PlantUml,
            type_name: "plantuml",
            source: "@startuml\nAlice -> Bob: Hello\n@enduml",
            #[cfg(feature = "c4")]
            linked_source: Some(
                "@startuml\n!include <C4/C4_Context>\nPerson(u, \"User\", \"Client\")\nSystem(s, \"API\", \"Service\", $link=\"https://example.com\")\nRel(u, s, \"Calls\")\n@enduml",
            ),
            #[cfg(not(feature = "c4"))]
            linked_source: None,
        },
        #[cfg(feature = "c4")]
        DiagramCase {
            lang: DiagramLanguage::C4,
            type_name: "c4",
            source: "workspace {\n  model {\n    u = person \"User\" \"Browser client\"\n    s = softwareSystem \"API\" \"Handles traffic\"\n    u -> s \"Calls\" \"HTTPS\"\n  }\n  views {\n    systemContext s { include * autolayout lr }\n  }\n}",
            linked_source: Some(
                "C4Context\nPerson(u, \"User\", \"Browser\")\nSystem(s, \"API\", \"Backend\", $link=\"https://example.com\")\nRel(u, s, \"Uses\")",
            ),
        },
        #[cfg(feature = "d2")]
        DiagramCase {
            lang: DiagramLanguage::D2,
            type_name: "d2",
            source: "box: Outer {\n  a: Node A\n  b: Node B\n  a -> b: Step\n}",
            linked_source: Some(
                "box: Outer {\n  link: https://example.com\n  tooltip: Container Tip\n  a: Node A {\n    link: https://example.com/a\n    tooltip: Node Tip\n  }\n}",
            ),
        },
    ];

    for case in cases {
        let mut opts = DiagramRenderOptions::default();
        opts.tooltip_show = true;
        let rust_svg = render_diagram(case.lang, case.source, &opts).unwrap();
        assert!(
            rust_svg.contains("<title>"),
            "{}: DiagramRenderOptions.tooltip_show=true missing <title>",
            case.type_name
        );
        assert!(
            !rust_svg.contains("ct-tip") && !rust_svg.contains(".ct-trigger"),
            "{}: diagram must not emit .ct-tip or .ct-trigger",
            case.type_name
        );

        let json_svg = render_chart_from_value(
            case.type_name,
            &json!({
                "source": case.source,
                "tooltip_show": true,
                "compact": true
            }),
        )
        .unwrap();
        assert!(
            json_svg.contains("<title>") && !json_svg.contains("ct-tip"),
            "{}: compact=true + tooltip_show=true must preserve <title> without ct-tip",
            case.type_name
        );

        if let Some(linked_src) = case.linked_source {
            let mut lopts = DiagramRenderOptions::default();
            lopts.allow_links = true;
            lopts.tooltip_show = true;
            let linked_svg = render_diagram(case.lang, linked_src, &lopts).unwrap();
            assert!(linked_svg.contains("<title>"));
            assert!(!linked_svg.contains("ct-tip"));
            assert_no_duplicate_titles_in_links(case.type_name, &linked_svg);
        }
    }
}

#[cfg(feature = "mermaid")]
#[test]
fn r46_mermaid_adapters_and_special_diagrams_emit_title_only() {
    let mermaid_diagrams = [
        "sequenceDiagram\n  Alice->>Bob: Ping\n  Note right of Bob: Quick note",
        "mindmap\n  root((Core))\n    Branch A\n    Branch B",
        "journey\n  title Onboarding\n  section Signup\n    Fill form: 5: User",
        "packet-beta\n  0-15: \"Source Port\"\n  16-31: \"Dest Port\"",
        "kanban\n  Todo\n    id1[Implement tooltips]@{ ticket: \"R-46\", assigned: \"dev\" }",
        "gitGraph\n  commit id: \"init\"\n  branch feat\n  commit id: \"work\"",
        "quadrantChart\n  x-axis Low --> High\n  y-axis Low --> High\n  Campaign A: [0.3, 0.7]",
        "block-beta\n  a[\"Service A\"] b[\"Service B\"]\n  a --> b",
        "architecture-beta\n  service api(server)[API]\n  service db(database)[DB]\n  api:R --> L:db",
        "pie title Share\n  \"Rust\": 70\n  \"Go\": 30",
        "gantt\n  title Release\n  section Build\n  Ship :a1, 2024-01-01, 5d",
        "sankey-beta\n  Raw,Refined,40\n  Refined,Product,30",
        "treemap-beta\n  \"Root\"\n    \"Leaf\": 25",
        "xychart-beta\n  x-axis [Mon, Tue]\n  bar [10, 20]\n  line [12, 18]",
        "radar-beta\n  axis a, b, c\n  curve s{10, 20, 30}",
        "timeline\n  title Roadmap\n  2024 : v1 : v2",
    ];

    for src in mermaid_diagrams {
        let mut opts = DiagramRenderOptions::default();
        opts.tooltip_show = true;
        opts.animation = Some(charts_rs::AnimationConfig::default());
        let svg = render_diagram(DiagramLanguage::Mermaid, src, &opts).unwrap();
        assert!(
            svg.contains("<title>"),
            "Mermaid diagram missing <title>: {src}"
        );
        assert!(
            !svg.contains("ct-tip") && !svg.contains(".ct-trigger"),
            "Mermaid diagram must suppress .ct-tip/.ct-trigger: {src}"
        );
        assert!(
            svg.contains("@keyframes") && svg.contains("prefers-reduced-motion:reduce"),
            "Mermaid diagram missing animation CSS / reduced-motion: {src}"
        );
    }
}

#[cfg(feature = "plantuml")]
#[test]
fn r46_plantuml_gantt_emits_title_without_ct_tip() {
    let mut opts = DiagramRenderOptions::default();
    opts.tooltip_show = true;
    opts.animation = Some(charts_rs::AnimationConfig::default());
    let svg = render_diagram(
        DiagramLanguage::PlantUml,
        "@startgantt\n[Design] lasts 5 days\n[Build] lasts 10 days\n[Build] starts at [Design]'s end\n@endgantt",
        &opts,
    )
    .unwrap();
    assert!(svg.contains("<title>"));
    assert!(!svg.contains("ct-tip") && !svg.contains(".ct-trigger"));
    assert!(svg.contains("@keyframes") && svg.contains("prefers-reduced-motion:reduce"));
}

#[test]
fn r48_animation_configs_stagger_cap_variants_and_multichart_inheritance() {
    // 1. Boolean, object (`duration_ms`/`stagger_ms`), legacy (`duration`/`delay`), cap, and easing sanitization.
    let bar_bool = render_chart_from_json(
        "bar",
        r#"{"animation":true,"x_axis_data":["A","B","C"],"series_list":[{"name":"S","data":[10,20,30]}]}"#,
    )
    .unwrap();
    assert!(bar_bool.contains("600ms ease-out"));
    assert!(bar_bool.contains("animation-delay:0ms"));
    assert!(bar_bool.contains("animation-delay:30ms"));
    assert!(bar_bool.contains("animation-delay:60ms"));
    assert!(
        bar_bool.contains("@media (prefers-reduced-motion:reduce){*{animation:none!important}}")
    );
    assert!(!bar_bool.contains("<animate") && !bar_bool.contains("<script"));

    let bar_new_keys = render_chart_from_json(
        "bar",
        r#"{"animation":{"duration_ms":480,"stagger_ms":40,"easing":"linear"},"x_axis_data":["A","B"],"series_list":[{"name":"S","data":[10,20]}]}"#,
    )
    .unwrap();
    assert!(bar_new_keys.contains("480ms linear"));
    assert!(bar_new_keys.contains("animation-delay:40ms"));

    let bar_legacy = render_chart_from_json(
        "bar",
        r#"{"animation":{"duration":520,"delay":25,"easing":"ease;}</style><script>"},"x_axis_data":["A","B"],"series_list":[{"name":"S","data":[10,20]}]}"#,
    )
    .unwrap();
    assert!(bar_legacy.contains("520ms ease"));
    assert!(bar_legacy.contains("animation-delay:25ms"));
    assert!(!bar_legacy.contains("<script"));

    // 2. 1200ms stagger cap on a 60-item chart.
    let cats: Vec<String> = (0..60).map(|i| format!("C{i}")).collect();
    let vals: Vec<i32> = (1..=60).collect();
    let capped = render_chart_from_value(
        "bar",
        &json!({
            "animation": {"stagger_ms": 50},
            "x_axis_data": cats,
            "series_list": [{"name": "Big", "data": vals}]
        }),
    )
    .unwrap();
    assert!(capped.contains("animation-delay:1200ms"));
    assert!(!capped.contains("animation-delay:1250ms"));

    // 3. Variants: lollipop, dumbbell, line (no pathLength), icicle, ridgeline (preserves stroke-width), venn, table.
    for (ty, val) in [
        (
            "bar",
            json!({
                "bar_style": "lollipop",
                "animation": true,
                "x_axis_data": ["A", "B"],
                "series_list": [{"name": "S", "data": [10, 20]}, {"name": "Trend", "category": "line", "data": [12, 18]}]
            }),
        ),
        (
            "horizontal_bar",
            json!({
                "bar_style": "dumbbell",
                "animation": true,
                "x_axis_data": ["A", "B"],
                "series_list": [{"name": "Before", "data": [10, 20]}, {"name": "After", "data": [25, 30]}]
            }),
        ),
        (
            "sunburst",
            json!({
                "layout": "icicle",
                "icicle_orient": "bottom_up",
                "folded": "main;foo;bar 12\nmain;baz 8\n",
                "animation": true
            }),
        ),
        (
            "box_plot",
            json!({
                "box_style": "ridgeline",
                "animation": true,
                "box_series": [{"name": "G", "data": [[10, 14, 18, 22, 26], [12, 16, 20, 24, 28]]}]
            }),
        ),
        (
            "table",
            json!({
                "animation": true,
                "data": [["Item", "Trend"], ["CPU", [10, 20, 15, 30]], ["Mem", [20, 25, 22, 28]]]
            }),
        ),
        (
            "venn",
            json!({
                "animation": true,
                "data": [{"sets": ["A"], "value": 30}, {"sets": ["B"], "value": 25}, {"sets": ["A", "B"], "value": 10}]
            }),
        ),
    ] {
        let svg = render_chart_from_value(ty, &val).unwrap();
        assert!(svg.contains("@keyframes"), "{ty}: missing @keyframes");
        assert!(
            svg.contains("prefers-reduced-motion:reduce"),
            "{ty}: missing prefers-reduced-motion"
        );
        if ty == "box_plot" {
            assert!(
                svg.contains("stroke-width:") && svg.contains("animation-delay:"),
                "ridgeline must keep stroke-width alongside animation-delay"
            );
        }
    }

    let line_svg = render_chart_from_value(
        "line",
        &json!({
            "animation": true,
            "x_axis_data": ["A", "B", "C", "D"],
            "series_list": [
                {"name": "Solid", "data": [10, 30, 20, 40]},
                {"name": "Smooth", "smooth": true, "data": [15, 25, 35, 30]},
                {"name": "Dashed", "stroke_dash_array": "4,3", "data": [8, 12, 16, 14]}
            ]
        }),
    )
    .unwrap();
    assert!(!line_svg.contains("pathLength"));
    assert!(line_svg.contains("stroke-dasharray:") && line_svg.contains("backwards"));

    // 4. MultiChart inheritance & explicit child opt-out in both stack and grid modes.
    for columns in [0usize, 2usize] {
        let multi_svg = render_chart_from_value(
            "multi",
            &json!({
                "columns": columns,
                "animation": {"duration_ms": 500, "stagger_ms": 20},
                "child_charts": [
                    {
                        "type": "bar",
                        "x_axis_data": ["X", "Y"],
                        "series_list": [{"name": "Animated", "data": [10, 20]}]
                    },
                    {
                        "type": "pie",
                        "animation": false,
                        "series_list": [{"name": "OptOut", "data": [60, 40]}]
                    }
                ]
            }),
        )
        .unwrap();
        assert!(multi_svg.contains("500ms"));
        assert!(multi_svg.contains("bar-anim"));
        assert!(!multi_svg.contains("pie-anim"));
    }
}

#[cfg(any(feature = "mermaid", feature = "dot", feature = "d2"))]
#[test]
fn r48_topological_rank_stagger_progression() {
    #[cfg(feature = "mermaid")]
    {
        let svg = render_chart_from_value(
            "mermaid",
            &json!({"source": "flowchart LR\n  A --> B --> C", "animation": true}),
        )
        .unwrap();
        assert!(svg.contains("animation-delay:0ms"));
        assert!(svg.contains("animation-delay:30ms"));
        assert!(svg.contains("animation-delay:60ms"));
        assert!(svg.contains("@keyframes diag-in"));
    }
    #[cfg(feature = "dot")]
    {
        let svg = render_chart_from_value(
            "dot",
            &json!({"source": "digraph G { A -> B -> C }", "animation": true}),
        )
        .unwrap();
        assert!(svg.contains("animation-delay:0ms"));
        assert!(svg.contains("animation-delay:30ms"));
        assert!(svg.contains("animation-delay:60ms"));
    }
    #[cfg(feature = "d2")]
    {
        let svg =
            render_chart_from_value("d2", &json!({"source": "A -> B -> C", "animation": true}))
                .unwrap();
        assert!(svg.contains("animation-delay:0ms"));
        assert!(svg.contains("animation-delay:30ms"));
        assert!(svg.contains("animation-delay:60ms"));
    }
}

#[cfg(feature = "png")]
#[test]
fn r48_static_png_zero_pixel_diff_across_all_charts_variants_and_diagrams() {
    // 1. All default 33 (or full 41 with diagram features enabled) registered chart types via `chart_example`.
    for &chart_type in list_chart_types() {
        let ex = chart_example(chart_type)
            .unwrap()
            .unwrap_or_else(|| panic!("missing chart_example for {chart_type}"));
        let svg_off = render_with_flag(chart_type, ex.clone(), "animation", json!(false));
        let svg_on = render_with_flag(chart_type, ex, "animation", json!(true));
        assert!(
            svg_on.contains("@keyframes") && svg_on.contains("prefers-reduced-motion:reduce"),
            "{chart_type}: animated example missing @keyframes or reduced-motion rule"
        );
        assert_raster_zero_diff(chart_type, &svg_off, &svg_on);
    }

    // 2. Variants: lollipop, dumbbell, bar+line, stacked smooth/stepped/dashed line, candlestick, violin, ridgeline, icicle, grid multi, tooltip+animation.
    let variant_cases: [(&str, &str, Value); 14] = [
        (
            "bar_lollipop",
            "bar",
            json!({"bar_style":"lollipop","x_axis_data":["A","B","C"],"series_list":[{"name":"S","data":[10,25,18]}]}),
        ),
        (
            "bar_dumbbell_and_line",
            "bar",
            json!({"bar_style":"dumbbell","x_axis_data":["A","B"],"series_list":[{"name":"L","data":[10,20]},{"name":"H","data":[30,40]},{"name":"M","category":"line","data":[20,30]}]}),
        ),
        (
            "hbar_lollipop",
            "horizontal_bar",
            json!({"bar_style":"lollipop","x_axis_data":["A","B"],"series_list":[{"name":"S","data":[15,28]}]}),
        ),
        (
            "hbar_dumbbell",
            "horizontal_bar",
            json!({"bar_style":"dumbbell","x_axis_data":["A","B"],"series_list":[{"name":"Before","data":[10,15]},{"name":"After","data":[25,30]}]}),
        ),
        (
            "line_smooth_fill",
            "line",
            json!({"series_smooth":true,"series_fill":true,"x_axis_data":["A","B","C"],"series_list":[{"name":"S1","stack":"s","data":[10,25,15]},{"name":"S2","stack":"s","data":[12,18,22]}]}),
        ),
        (
            "line_step_dashed",
            "line",
            json!({"x_axis_data":["A","B","C"],"series_list":[{"name":"Step","step":"middle","data":[10,22,16]},{"name":"Dash","stroke_dash_array":"4,3","data":[18,12,24]}]}),
        ),
        (
            "candlestick_ohlc_with_ma",
            "candlestick",
            json!({"candlestick_style":"ohlc","x_axis_data":["D1","D2","D3"],"series_list":[{"name":"P","data":[10,14,9,15,14,12,11,16,12,17,11,18]},{"name":"MA","category":"line","data":[12,14,15]}]}),
        ),
        (
            "box_plot_violin",
            "box_plot",
            json!({"box_style":"violin","box_series":[{"name":"A","data":[[10,14,18,22,26],[12,16,20,24,28]]}]}),
        ),
        (
            "box_plot_ridgeline",
            "box_plot",
            json!({"box_style":"ridgeline","box_series":[{"name":"A","data":[[10,14,18,22,26],[12,16,20,24,28]]}]}),
        ),
        (
            "sunburst_icicle",
            "sunburst",
            json!({"layout":"icicle","icicle_orient":"bottom_up","folded":"root;a;b 10\nroot;c 5\n"}),
        ),
        (
            "table_sparklines",
            "table",
            json!({"data":[["Name","Trend"],["A",[1,4,2,5]],["B",[5,3,6,2]]]}),
        ),
        (
            "radar_with_tooltip",
            "radar",
            json!({"tooltip_show":true,"indicators":[{"name":"A","max":100},{"name":"B","max":100},{"name":"C","max":100}],"series_list":[{"name":"S","data":[40,75,60]}]}),
        ),
        (
            "gauge_multi_ring_with_tooltip",
            "gauge",
            json!({"tooltip_show":true,"multi_ring":true,"series_list":[{"name":"CPU","data":[72]},{"name":"Mem","data":[54]}]}),
        ),
        (
            "multi_grid",
            "multi",
            json!({"columns":2,"width":800,"child_charts":[{"type":"bar","x_axis_data":["A","B"],"series_list":[{"name":"S","data":[10,20]}]},{"type":"pie","series_list":[{"name":"P","data":[40,60]}]}]}),
        ),
    ];

    for (label, ty, val) in variant_cases {
        let svg_off = render_with_flag(ty, val.clone(), "animation", json!(false));
        let svg_on = render_with_flag(ty, val, "animation", json!(true));
        assert!(svg_on.contains("@keyframes"), "{label}: missing @keyframes");
        assert_raster_zero_diff(label, &svg_off, &svg_on);
    }

    // 3. Diagram sub-engines across all compiled diagram languages.
    let diagram_variants: &[(DiagramLanguage, &str, &str)] = &[
        #[cfg(feature = "mermaid")]
        (
            DiagramLanguage::Mermaid,
            "mermaid_sequence",
            "sequenceDiagram\n  A->>B: Hi\n  B-->>A: Ack",
        ),
        #[cfg(feature = "mermaid")]
        (
            DiagramLanguage::Mermaid,
            "mermaid_state",
            "stateDiagram-v2\n  [*] --> Ready\n  Ready --> Running: start",
        ),
        #[cfg(feature = "mermaid")]
        (
            DiagramLanguage::Mermaid,
            "mermaid_class",
            "classDiagram\n  Animal <|-- Duck\n  Animal : +int age",
        ),
        #[cfg(feature = "mermaid")]
        (
            DiagramLanguage::Mermaid,
            "mermaid_er",
            "erDiagram\n  USER ||--o{ ORDER : places",
        ),
        #[cfg(feature = "mermaid")]
        (
            DiagramLanguage::Mermaid,
            "mermaid_mindmap",
            "mindmap\n  Root\n    LeafA\n    LeafB",
        ),
        #[cfg(feature = "mermaid")]
        (
            DiagramLanguage::Mermaid,
            "mermaid_journey",
            "journey\n  section Day\n    Task: 4: Me",
        ),
        #[cfg(feature = "mermaid")]
        (
            DiagramLanguage::Mermaid,
            "mermaid_pie",
            "pie\n  \"A\": 60\n  \"B\": 40",
        ),
        #[cfg(feature = "mermaid")]
        (
            DiagramLanguage::Mermaid,
            "mermaid_xychart",
            "xychart-beta\n  x-axis [A, B]\n  bar [10, 20]\n  line [15, 25]",
        ),
        #[cfg(feature = "mermaid")]
        (
            DiagramLanguage::Mermaid,
            "mermaid_packet",
            "packet-beta\n  0-7: \"Ver\"\n  8-15: \"Flags\"",
        ),
        #[cfg(feature = "mermaid")]
        (
            DiagramLanguage::Mermaid,
            "mermaid_kanban",
            "kanban\n  Todo\n    id1[Work]",
        ),
        #[cfg(feature = "mermaid")]
        (
            DiagramLanguage::Mermaid,
            "mermaid_git",
            "gitGraph\n  commit\n  branch dev\n  commit",
        ),
        #[cfg(feature = "mermaid")]
        (
            DiagramLanguage::Mermaid,
            "mermaid_quadrant",
            "quadrantChart\n  Item: [0.4, 0.8]",
        ),
        #[cfg(feature = "dot")]
        (
            DiagramLanguage::Dot,
            "dot_undirected",
            "graph G { layout=neato; A -- B -- C; }",
        ),
        #[cfg(feature = "wavedrom")]
        (
            DiagramLanguage::WaveDrom,
            "wavedrom_reg",
            "{ reg: [{ bits: 8, name: \"data\" }, { bits: 8, name: \"ctrl\" }] }",
        ),
        #[cfg(feature = "plantuml")]
        (
            DiagramLanguage::PlantUml,
            "plantuml_gantt",
            "@startgantt\n[Task 1] lasts 3 days\n@endgantt",
        ),
    ];

    for &(lang, label, src) in diagram_variants {
        let mut opts_off = DiagramRenderOptions::default();
        opts_off.tooltip_show = true;
        let mut opts_on = opts_off.clone();
        opts_on.animation = Some(charts_rs::AnimationConfig::default());
        let svg_off = render_diagram(lang, src, &opts_off).unwrap();
        let svg_on = render_diagram(lang, src, &opts_on).unwrap();
        assert!(svg_on.contains("@keyframes"), "{label}: missing @keyframes");
        assert_raster_zero_diff(label, &svg_off, &svg_on);
    }
}
