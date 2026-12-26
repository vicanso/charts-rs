use charts_rs::{
    BarChart, Color, Error, MultiChart, RenderLimits, TableChart, add_theme, get_theme,
    render_chart_from_json, render_chart_from_json_with_limits, validate_chart_json,
};
#[cfg(any(
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "wavedrom",
    feature = "svgbob",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
use charts_rs::{DiagramLanguage, DiagramRenderOptions, render_diagram};

fn assert_adaptive_svg(svg: &str, context: &str) {
    assert!(
        svg.contains("@media (prefers-color-scheme: dark)"),
        "{context}: expected @media (prefers-color-scheme: dark) in:\n{svg}"
    );
    assert!(
        svg.contains("<style"),
        "{context}: expected embedded <style> block"
    );
    assert!(svg.contains("</svg>"), "{context}: expected closing </svg>");
}

#[test]
fn core_charts_tables_and_gradients_emit_adaptive_dark_theme_css() {
    let cases = [
        (
            "bar",
            "bar",
            r#"{
                "title_text": "Sales",
                "x_axis_data": ["Jan", "Feb", "Mar"],
                "series_list": [{"name": "A", "data": [10, 25, 18]}],
                "dark_theme": "dark"
            }"#,
        ),
        (
            "line",
            "line_area",
            r#"{
                "title_text": "Traffic",
                "x_axis_data": ["Jan", "Feb", "Mar"],
                "series_fill": true,
                "series_list": [{"name": "Users", "data": [100, 160, 140]}],
                "dark_theme": "dark"
            }"#,
        ),
        (
            "sankey",
            "sankey_gradient",
            r#"{
                "title_text": "Flow",
                "link_gradient": true,
                "nodes": [{"name": "A"}, {"name": "B"}],
                "links": [{"source": "A", "target": "B", "value": 40}],
                "dark_theme": "dark"
            }"#,
        ),
    ];

    for (chart_type, name, json) in cases {
        let value: serde_json::Value = serde_json::from_str(json).unwrap();
        let issues = validate_chart_json(chart_type, &value).unwrap();
        assert!(issues.is_empty(), "{name} invalid: {issues:?}");
        let svg = render_chart_from_json(chart_type, json).unwrap();
        assert_adaptive_svg(&svg, name);
        let lower = svg.to_ascii_lowercase();
        // Dark theme background (#100c2a) must appear inside the media query.
        assert!(
            lower.contains("#100c2a"),
            "{name}: expected dark background in media block:\n{svg}"
        );
        if name == "sankey_gradient" {
            assert!(
                svg.contains("id=\"ag0\""),
                "expected canonical normalized gradient id ag0 in:\n{svg}"
            );
        }
    }

    let table_json = r#"{
        "title_text": "Metrics",
        "data": [["Key", "Val"], ["Latency", "12ms"], ["Uptime", "99.9%"]],
        "dark_theme": "dark"
    }"#;
    let table_svg = TableChart::from_json(table_json).unwrap().svg().unwrap();
    assert_adaptive_svg(&table_svg, "table");
}

#[test]
fn transparent_light_bg_and_y_axis_stroke_align_with_opaque_dark() {
    let mut clear_light = (*get_theme("light")).clone();
    clear_light.background_color = Color::transparent();
    clear_light.y_axis.stroke_color = Color::transparent();
    add_theme("AdaptiveClearLight", clear_light);

    let json = r##"{
        "theme": "AdaptiveClearLight",
        "dark_theme": {
            "extends": "dark",
            "background_color": "#0b1120",
            "y_axis_stroke_color": "#64748b",
            "title_font_color": "#f8fafc"
        },
        "title_text": "Transparent vs Opaque",
        "x_axis_data": ["A", "B", "C"],
        "series_list": [{"name": "S", "data": [5, 12, 8]}]
    }"##;
    let svg = BarChart::from_json(json).unwrap().svg().unwrap();
    assert_adaptive_svg(&svg, "transparent_vs_opaque");
    let lower = svg.to_ascii_lowercase();
    assert!(lower.contains("#0b1120"));
    assert!(lower.contains("#64748b"));
    assert!(lower.contains("#f8fafc"));
    assert!(
        lower.contains("fill:none") || lower.contains("fill-opacity:0"),
        "expected transparent light class rule in:\n{svg}"
    );
    assert!(
        lower.contains("stroke:none") || lower.contains("stroke-opacity:0"),
        "expected transparent light stroke class rule in:\n{svg}"
    );
}

#[test]
fn inline_dark_theme_object_rejects_non_color_layout_keys() {
    for bad_key in [
        "width",
        "height",
        "font_family",
        "title_font_size",
        "margin",
    ] {
        let val = if bad_key == "font_family" {
            r#""Roboto""#
        } else {
            "24"
        };
        let json = format!(
            r#"{{
                "x_axis_data": ["A", "B"],
                "series_list": [{{"name": "S", "data": [1, 2]}}],
                "dark_theme": {{"extends": "dark", "{bad_key}": {val}}}
            }}"#
        );
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        let issues = validate_chart_json("bar", &value).unwrap();
        assert!(
            !issues.is_empty(),
            "expected `{bad_key}` to fail validation"
        );
        assert!(
            issues.iter().any(|i| i.code == "unknown_field"),
            "expected unknown_field for `{bad_key}`, got {issues:?}"
        );
        assert!(BarChart::from_json(&json).is_err());
    }
}

#[test]
fn incompatible_dark_theme_returns_dark_theme_incompatible() {
    let mut bad_dark = (*get_theme("dark")).clone();
    bad_dark.title.font.size = 28.0;
    add_theme("IncompatibleDarkFontSize", bad_dark);

    let json = r#"{
        "theme": "light",
        "dark_theme": "IncompatibleDarkFontSize",
        "x_axis_data": ["A", "B"],
        "series_list": [{"name": "S", "data": [1, 2]}]
    }"#;
    let err = BarChart::from_json(json).unwrap_err();
    assert!(
        matches!(err, Error::DarkThemeIncompatible { .. }),
        "unexpected error: {err:?}"
    );
    assert_eq!(err.code(), "dark_theme_incompatible");

    // Also test Builder API error path.
    let mut chart = BarChart::new(
        vec![("S", vec![1.0, 2.0]).into()],
        vec!["A".into(), "B".into()],
    );
    chart.dark_theme = Some(get_theme("IncompatibleDarkFontSize"));
    let render_err = chart.svg().unwrap_err();
    assert_eq!(render_err.code(), "dark_theme_incompatible");
}

#[test]
fn dark_theme_composes_with_text_as_paths_compact_and_tooltip() {
    let json = r#"{
        "text_as_paths": true,
        "compact": true,
        "tooltip_show": true,
        "dark_theme": "dark",
        "title_text": "Composed Adaptive Chart",
        "x_axis_data": ["Jan", "Feb", "Mar"],
        "series_list": [{"name": "Orders", "data": [12, 24, 18]}]
    }"#;
    let svg = BarChart::from_json(json).unwrap().svg().unwrap();
    assert_adaptive_svg(&svg, "composed");
    assert!(!svg.contains("<text"));
    assert!(!svg.contains("<tspan"));
    assert!(svg.contains(".ct-trigger"));
    assert!(svg.contains(".ct-tip"));
    assert!(svg.to_ascii_lowercase().contains("#100c2a"));
}

#[test]
fn multichart_supports_root_and_per_child_dark_theme() {
    // Root-level dark_theme applied across grid children.
    let root_json = r#"{
        "theme": "light",
        "dark_theme": "dark",
        "columns": 2,
        "width": 700,
        "texts": [{"text": "Footer", "left": 8, "bottom": 6}],
        "child_charts": [
            {
                "type": "bar",
                "title_text": "Bars",
                "x_axis_data": ["A", "B"],
                "series_list": [{"name": "S1", "data": [10, 20]}]
            },
            {
                "type": "line",
                "title_text": "Line",
                "x_axis_data": ["A", "B"],
                "series_list": [{"name": "S2", "data": [15, 25]}]
            }
        ]
    }"#;
    let svg = MultiChart::from_json(root_json).unwrap().svg().unwrap();
    assert_adaptive_svg(&svg, "multichart_root");
    assert_eq!(
        svg.matches("@media (prefers-color-scheme: dark)").count(),
        1
    );

    // Per-child dark_theme without root dark_theme still adapts cleanly at root.
    let child_only_json = r#"{
        "child_charts": [
            {
                "type": "bar",
                "title_text": "Adaptive Child",
                "x_axis_data": ["A", "B"],
                "series_list": [{"name": "S1", "data": [10, 20]}],
                "dark_theme": "dark"
            },
            {
                "type": "pie",
                "title_text": "Static Child",
                "series_list": [{"name": "X", "data": [30]}, {"name": "Y", "data": [70]}]
            }
        ]
    }"#;
    let child_svg = MultiChart::from_json(child_only_json)
        .unwrap()
        .svg()
        .unwrap();
    assert_adaptive_svg(&child_svg, "multichart_child");
    assert_eq!(
        child_svg
            .matches("@media (prefers-color-scheme: dark)")
            .count(),
        1
    );
}

#[cfg(any(
    feature = "mermaid",
    feature = "dot",
    feature = "dbml",
    feature = "wavedrom",
    feature = "svgbob",
    feature = "plantuml",
    feature = "c4",
    feature = "d2"
))]
#[test]
fn diagram_languages_support_dark_theme_and_incompatible_error() {
    let mut bad_dark = (*get_theme("dark")).clone();
    bad_dark.margin = charts_rs::Box::from(25.0);
    add_theme("IncompatibleDarkDiagramMargin", bad_dark);

    let cases: &[(DiagramLanguage, &str, &str)] = &[
        #[cfg(feature = "mermaid")]
        (
            DiagramLanguage::Mermaid,
            "mermaid",
            "flowchart LR\n  A[Start] --> B[End]",
        ),
        #[cfg(feature = "dot")]
        (DiagramLanguage::Dot, "dot", "digraph G { A -> B; }"),
        #[cfg(feature = "dbml")]
        (
            DiagramLanguage::Dbml,
            "dbml",
            "Table users { id int [pk]\n name varchar }",
        ),
        #[cfg(feature = "wavedrom")]
        (
            DiagramLanguage::WaveDrom,
            "wavedrom",
            r#"{ signal: [{ name: "clk", wave: "p..." }] }"#,
        ),
        #[cfg(feature = "svgbob")]
        (DiagramLanguage::Svgbob, "svgbob", "+---+\n| A |\n+---+"),
        #[cfg(feature = "plantuml")]
        (
            DiagramLanguage::PlantUml,
            "plantuml",
            "@startuml\nAlice -> Bob: hi\n@enduml",
        ),
        #[cfg(feature = "c4")]
        (
            DiagramLanguage::C4,
            "c4",
            "C4Context\n  Person(u, \"User\")\n  System(s, \"Sys\")\n  Rel(u, s, \"Uses\")",
        ),
        #[cfg(feature = "d2")]
        (DiagramLanguage::D2, "d2", "a -> b: call"),
    ];

    for &(lang, chart_type, src) in cases {
        let mut opts = DiagramRenderOptions::default();
        opts.dark_theme = Some("dark".to_string());
        let svg_opts = render_diagram(lang, src, &opts).unwrap();
        assert_adaptive_svg(&svg_opts, &format!("diagram_opts:{chart_type}"));

        let json = serde_json::json!({
            "source": src,
            "dark_theme": "dark",
            "text_as_paths": true,
        })
        .to_string();
        let svg_json = render_chart_from_json(chart_type, &json).unwrap();
        assert_adaptive_svg(&svg_json, &format!("diagram_json:{chart_type}"));
        assert!(!svg_json.contains("<text"));

        let mut bad_opts = DiagramRenderOptions::default();
        bad_opts.dark_theme = Some("IncompatibleDarkDiagramMargin".to_string());
        let err = render_diagram(lang, src, &bad_opts).unwrap_err();
        assert_eq!(
            err.code(),
            "dark_theme_incompatible",
            "{chart_type}: unexpected error code: {err:?}"
        );
    }
}

#[cfg(feature = "png")]
#[test]
fn adaptive_svg_rasterizes_cleanly_in_light_mode() {
    use charts_rs::{svg_to_png, svg_to_rgba};

    let json = r#"{
        "width": 400,
        "height": 260,
        "theme": "light",
        "dark_theme": "dark",
        "title_text": "Raster Light Fallback",
        "x_axis_data": ["A", "B", "C"],
        "series_list": [{"name": "S", "data": [10, 20, 15]}]
    }"#;
    let svg = BarChart::from_json(json).unwrap().svg().unwrap();
    assert_adaptive_svg(&svg, "raster_fallback");

    let png = svg_to_png(&svg).unwrap();
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));

    let (w, h, rgba) = svg_to_rgba(&svg, None, None).unwrap();
    assert_eq!((w, h), (400, 260));
    // Corner background pixel (2, 2) must be light white (255, 255, 255), NOT dark (#100c2a).
    let idx = (2 * 400 + 2) * 4;
    assert_eq!(&rgba[idx..idx + 4], &[255, 255, 255, 255]);
}

#[test]
fn dark_theme_charges_render_limits_once_and_early_stops_symmetrically() {
    let sankey_base = r#"{
        "nodes": [
            {"name": "A"}, {"name": "B"}, {"name": "C"}, {"name": "D"},
            {"name": "E"}, {"name": "F"}, {"name": "G"}, {"name": "H"}
        ],
        "links": [
            {"source": "A", "target": "C", "value": 10},
            {"source": "A", "target": "D", "value": 8},
            {"source": "B", "target": "D", "value": 6},
            {"source": "B", "target": "E", "value": 5},
            {"source": "C", "target": "F", "value": 7},
            {"source": "D", "target": "F", "value": 4},
            {"source": "D", "target": "G", "value": 9},
            {"source": "E", "target": "H", "value": 5},
            {"source": "F", "target": "H", "value": 6},
            {"source": "G", "target": "H", "value": 7}
        ]
    }"#;
    let multi_base = r#"{
        "columns": 2,
        "child_charts": [
            {
                "type": "sankey",
                "nodes": [{"name": "A"}, {"name": "B"}, {"name": "C"}, {"name": "D"}],
                "links": [{"source": "A", "target": "B", "value": 5}, {"source": "C", "target": "D", "value": 3}]
            },
            {
                "type": "treemap",
                "series_list": [
                    {"name": "X", "data": [10]},
                    {"name": "Y", "data": [6]},
                    {"name": "Z", "data": [4]}
                ]
            }
        ]
    }"#;
    let graph_base = r#"{
        "nodes": [
            {"name": "N1"}, {"name": "N2"}, {"name": "N3"},
            {"name": "N4"}, {"name": "N5"}, {"name": "N6"}
        ],
        "links": [
            {"source": "N1", "target": "N2"},
            {"source": "N2", "target": "N3"},
            {"source": "N3", "target": "N4"},
            {"source": "N4", "target": "N5"},
            {"source": "N5", "target": "N6"},
            {"source": "N1", "target": "N4"},
            {"source": "N2", "target": "N5"},
            {"source": "N3", "target": "N6"}
        ]
    }"#;

    #[cfg_attr(not(feature = "mermaid"), allow(unused_mut))]
    let mut cases: Vec<(&str, &str, String)> = vec![
        ("sankey", "sankey", sankey_base.to_string()),
        ("multi", "multi", multi_base.to_string()),
        ("graph", "graph", graph_base.to_string()),
    ];

    #[cfg(feature = "mermaid")]
    cases.push((
        "mermaid_sankey",
        "mermaid",
        serde_json::json!({
            "source": "sankey-beta\nA,B,10\nA,C,5\nB,D,8\nC,D,5\nD,E,13"
        })
        .to_string(),
    ));

    // 1. Exact 1x node budget: find exact single-pass minimum `max_nodes` and
    // verify `dark_theme` fails below it and succeeds at the exact same 1x limit.
    for (name, chart_type, plain_json) in cases {
        let mut min_single = 1usize;
        while min_single <= 64 {
            let mut limits = RenderLimits::default();
            limits.max_nodes = min_single;
            if render_chart_from_json_with_limits(chart_type, &plain_json, &limits).is_ok() {
                break;
            }
            min_single += 1;
        }
        assert!(min_single <= 64, "{name}: exceeded probe limit");

        let dark_json = plain_json.replacen('{', r#"{"dark_theme": "dark", "#, 1);

        if min_single > 1 {
            let mut too_tight = RenderLimits::default();
            too_tight.max_nodes = min_single - 1;
            let err =
                render_chart_from_json_with_limits(chart_type, &dark_json, &too_tight).unwrap_err();
            assert_eq!(
                err.code(),
                "limit_exceeded",
                "{name}: expected limit_exceeded below 1x"
            );
        }

        let mut exact_1x = RenderLimits::default();
        exact_1x.max_nodes = min_single;
        let svg = render_chart_from_json_with_limits(chart_type, &dark_json, &exact_1x)
            .unwrap_or_else(|e| {
                panic!("{name}: dark_theme must fit in exact 1x budget ({min_single}): {e:?}")
            });
        assert_adaptive_svg(&svg, &format!("limits_1x:{name}"));
    }

    // 2. Symmetric layout work-budget early-stop under `dark_theme`:
    // Force/relaxation loops stop early at the exact same iteration in both passes,
    // so SVG trees align without `dark_theme_incompatible` structural drift.
    let dark_graph = graph_base.replacen('{', r#"{"dark_theme": "dark", "#, 1);
    let mut tiny_work = RenderLimits::default();
    tiny_work.max_layout_work = 5;
    let graph_svg = render_chart_from_json_with_limits("graph", &dark_graph, &tiny_work).unwrap();
    assert_adaptive_svg(&graph_svg, "work_early_stop:graph");

    let dark_sankey = sankey_base.replacen('{', r#"{"dark_theme": "dark", "#, 1);
    let sankey_svg =
        render_chart_from_json_with_limits("sankey", &dark_sankey, &tiny_work).unwrap();
    assert_adaptive_svg(&sankey_svg, "work_early_stop:sankey");

    #[cfg(feature = "mermaid")]
    {
        let dark_fc = serde_json::json!({
            "source": "flowchart LR\n  A-->B\n  B-->C\n  C-->D\n  D-->E\n  A-->C\n  B-->D\n  C-->E\n  A-->E",
            "dark_theme": "dark",
        })
        .to_string();
        let fc_svg = render_chart_from_json_with_limits("mermaid", &dark_fc, &tiny_work).unwrap();
        assert_adaptive_svg(&fc_svg, "work_early_stop:mermaid_flowchart");
    }
}

#[test]
fn explicit_background_preserved_across_bar_dot_and_multichart_dark_theme() {
    let assert_white_bg_preserved = |svg: &str, expected_rects: usize, name: &str| {
        assert_adaptive_svg(svg, name);
        let bg_rects: Vec<&str> = svg
            .split("<rect")
            .skip(1)
            .map(|p| &p[..p.find('>').unwrap()])
            .filter(|tag| !tag.contains("data-series="))
            .collect();
        assert_eq!(
            expected_rects,
            bg_rects.len(),
            "{name}: expected {expected_rects} background <rect> elements:\n{svg}"
        );
        for tag in bg_rects {
            let lower = tag.to_ascii_lowercase();
            assert!(
                lower.contains(r##"fill="#fff""##) || lower.contains(r##"fill="#ffffff""##),
                "{name}: background <rect> must keep inline white fill instead of dark-adaptive class ({tag}):\n{svg}"
            );
            assert!(
                !lower.contains("class="),
                "{name}: preserved background <rect> must not flip via dark-mode class ({tag}):\n{svg}"
            );
        }
    };

    let bar_svg = render_chart_from_json(
        "bar",
        r##"{
            "theme": "light",
            "dark_theme": "dark",
            "background_color": "#ffffff",
            "title_text": "Explicit White Bar",
            "x_axis_data": ["Jan", "Feb"],
            "series_list": [{"name": "A", "data": [10, 20]}]
        }"##,
    )
    .unwrap();
    assert_white_bg_preserved(&bar_svg, 1, "explicit_bg:bar");

    #[cfg(feature = "dot")]
    {
        let dot_svg = charts_rs::DotChart::from_json(
            r##"{
                "theme": "light",
                "dark_theme": "dark",
                "background_color": "#ffffff",
                "source": "digraph G { A -> B; }"
            }"##,
        )
        .unwrap()
        .svg()
        .unwrap();
        assert_white_bg_preserved(&dot_svg, 1, "explicit_bg:dot");
    }

    let multi_svg = MultiChart::from_json(
        r##"{
            "theme": "light",
            "dark_theme": "dark",
            "background_color": "#ffffff",
            "columns": 2,
            "child_charts": [
                {
                    "type": "bar",
                    "background_color": "#ffffff",
                    "title_text": "Child A",
                    "x_axis_data": ["A", "B"],
                    "series_list": [{"name": "S1", "data": [5, 10]}]
                },
                {
                    "type": "line",
                    "background_color": "#ffffff",
                    "title_text": "Child B",
                    "x_axis_data": ["A", "B"],
                    "series_list": [{"name": "S2", "data": [8, 12]}]
                }
            ]
        }"##,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert_white_bg_preserved(&multi_svg, 3, "explicit_bg:multi");
}

#[test]
fn explicit_sketch_and_animation_false_opt_out_of_multichart_inheritance() {
    let has_sketch_bars = |svg: &str| {
        svg.split("<path")
            .skip(1)
            .any(|p| p[..p.find('>').unwrap()].contains("data-series="))
    };
    let has_crisp_rect_bars = |svg: &str| {
        svg.split("<rect")
            .skip(1)
            .any(|p| p[..p.find('>').unwrap()].contains("data-series="))
    };

    let inherited = MultiChart::from_json(
        r#"{
            "theme": "light",
            "dark_theme": "dark",
            "sketch": true,
            "animation": true,
            "child_charts": [
                {
                    "type": "bar",
                    "x_axis_data": ["A", "B"],
                    "series_list": [{"name": "S", "data": [10, 20]}]
                }
            ]
        }"#,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert_adaptive_svg(&inherited, "inherit:on");
    assert!(
        has_sketch_bars(&inherited) && !has_crisp_rect_bars(&inherited),
        "expected inherited sketchy <path> bars instead of crisp <rect>:\n{inherited}"
    );
    assert!(
        inherited.contains("@keyframes"),
        "expected inherited animation keyframes:\n{inherited}"
    );

    for dark_clause in ["", r#""dark_theme": "dark","#] {
        let opt_out_json = format!(
            r#"{{
                "theme": "light",
                {dark_clause}
                "sketch": true,
                "animation": true,
                "child_charts": [
                    {{
                        "type": "bar",
                        "sketch": false,
                        "animation": false,
                        "x_axis_data": ["A", "B"],
                        "series_list": [{{"name": "S", "data": [10, 20]}}]
                    }}
                ]
            }}"#
        );
        let opt_out = MultiChart::from_json(&opt_out_json).unwrap().svg().unwrap();
        if !dark_clause.is_empty() {
            assert_adaptive_svg(&opt_out, "inherit:opt_out_dark");
        }
        assert!(
            has_crisp_rect_bars(&opt_out) && !has_sketch_bars(&opt_out),
            "explicit sketch: false must opt out of MultiChart inheritance:\n{opt_out}"
        );
        assert!(
            !opt_out.contains("@keyframes"),
            "explicit animation: false must opt out of MultiChart inheritance:\n{opt_out}"
        );
    }
}

#[test]
fn multichart_inherited_theme_and_root_dark_theme_compatibility() {
    let mut env = charts_rs::ChartEnv::new();
    let mut wide_light = (*env.get_theme("light")).clone();
    wide_light.width = 800.0;
    env.add_theme("wide_light", wide_light);

    let mut wide_dark = (*env.get_theme("dark")).clone();
    wide_dark.width = 800.0;
    env.add_theme("wide_dark", wide_dark);

    // 1. Parent wide_light (800) + child dark_theme wide_dark (800) succeeds in both
    // validate_chart_json and MultiChart::from_json -> .svg().
    let compat_doc = serde_json::json!({
        "theme": "wide_light",
        "child_charts": [
            {
                "type": "bar",
                "dark_theme": "wide_dark",
                "x_axis_data": ["A", "B"],
                "series_list": [{"name": "S", "data": [10, 20]}]
            }
        ]
    });
    let compat_issues = env.validate_chart_json("multi", &compat_doc).unwrap();
    assert!(compat_issues.is_empty(), "{compat_issues:?}");
    let compat_svg = env
        .scope(|| MultiChart::from_json(&compat_doc.to_string())?.svg())
        .unwrap();
    assert_adaptive_svg(&compat_svg, "multi_wide_compat");
    assert!(compat_svg.contains("width=\"820\""), "{compat_svg}");

    // 2. Parent wide_light (800) + child dark_theme "dark" (600) reports
    // dark_theme_incompatible in validate_chart_json and returns Error::DarkThemeIncompatible.
    let child_incompat_doc = serde_json::json!({
        "theme": "wide_light",
        "child_charts": [
            {
                "type": "bar",
                "dark_theme": "dark",
                "x_axis_data": ["A", "B"],
                "series_list": [{"name": "S", "data": [10, 20]}]
            }
        ]
    });
    let child_issues = env
        .validate_chart_json("multi", &child_incompat_doc)
        .unwrap();
    assert_eq!(child_issues.len(), 1, "{child_issues:?}");
    assert_eq!(child_issues[0].code, "dark_theme_incompatible");
    assert_eq!(child_issues[0].path, "child_charts[0].dark_theme");
    let child_err = env
        .scope(|| MultiChart::from_json(&child_incompat_doc.to_string()))
        .unwrap_err();
    assert!(
        matches!(child_err, Error::DarkThemeIncompatible { .. }),
        "expected Error::DarkThemeIncompatible, got {child_err:?}"
    );

    // 3. Root wide_light (800) + root wide_dark (800) + child overriding theme "light" (600).
    let child_override_incompat = serde_json::json!({
        "theme": "wide_light",
        "dark_theme": "wide_dark",
        "child_charts": [
            {
                "type": "bar",
                "theme": "light",
                "x_axis_data": ["A", "B"],
                "series_list": [{"name": "S", "data": [10, 20]}]
            }
        ]
    });
    let override_issues = env
        .validate_chart_json("multi", &child_override_incompat)
        .unwrap();
    assert_eq!(override_issues.len(), 1, "{override_issues:?}");
    assert_eq!(override_issues[0].code, "dark_theme_incompatible");
    assert_eq!(override_issues[0].path, "child_charts[0].theme");
    let override_err = env
        .scope(|| MultiChart::from_json(&child_override_incompat.to_string()))
        .unwrap_err();
    assert!(
        matches!(override_err, Error::DarkThemeIncompatible { .. }),
        "expected Error::DarkThemeIncompatible, got {override_err:?}"
    );

    // 4. Root MultiChart incompatible dark_theme reported by validate_chart_json and from_json.
    for root_incompat in [
        serde_json::json!({
            "theme": "wide_light",
            "dark_theme": "dark",
            "child_charts": []
        }),
        serde_json::json!({
            "theme": "light",
            "dark_theme": "wide_dark",
            "child_charts": []
        }),
    ] {
        let root_issues = env.validate_chart_json("multi", &root_incompat).unwrap();
        assert_eq!(root_issues.len(), 1, "{root_incompat}: {root_issues:?}");
        assert_eq!(root_issues[0].code, "dark_theme_incompatible");
        assert_eq!(root_issues[0].path, "dark_theme");
        let root_err = env
            .scope(|| MultiChart::from_json(&root_incompat.to_string()))
            .unwrap_err();
        assert!(
            matches!(root_err, Error::DarkThemeIncompatible { .. }),
            "expected Error::DarkThemeIncompatible, got {root_err:?}"
        );
    }

    // 5. Invalid parent theme reports once on root without leaking into child_charts[0].theme.
    let bad_parent_theme = serde_json::json!({
        "theme": "nonexistent_parent_theme",
        "child_charts": [
            {
                "type": "bar",
                "x_axis_data": ["A", "B"],
                "series_list": [{"name": "S", "data": [10, 20]}]
            }
        ]
    });
    let parent_issues = env.validate_chart_json("multi", &bad_parent_theme).unwrap();
    assert_eq!(parent_issues.len(), 1, "{parent_issues:?}");
    assert_eq!(parent_issues[0].code, "unknown_theme");
    assert_eq!(parent_issues[0].path, "theme");
}

#[test]
fn multichart_per_child_compact_under_dark_theme_compacts_only_marked_children() {
    for (name, root_dark, child0_dark) in [
        ("root_dark_theme", r#""dark_theme": "dark","#, ""),
        ("child_only_dark_theme", "", r#""dark_theme": "dark","#),
    ] {
        let json = format!(
            r##"{{
                "theme": "light",
                {root_dark}
                "background_color": "#ffffff",
                "compact": false,
                "child_charts": [
                    {{
                        "type": "bar",
                        {child0_dark}
                        "compact": true,
                        "title_text": "Compact Child",
                        "x_axis_data": ["A", "B"],
                        "series_list": [{{"name": "S1", "data": [10, 20]}}]
                    }},
                    {{
                        "type": "bar",
                        "compact": false,
                        "title_text": "Plain Child",
                        "x_axis_data": ["A", "B"],
                        "series_list": [{{"name": "S2", "data": [15, 25]}}]
                    }}
                ]
            }}"##
        );
        let svg = MultiChart::from_json(&json).unwrap().svg().unwrap();
        assert_adaptive_svg(&svg, name);

        let mut parts = svg.split("<svg ");
        let _before = parts.next().unwrap();
        let root_open = parts.next().unwrap();
        let child0 = parts.next().expect("expected child 0 <svg>");
        let child1 = parts.next().expect("expected child 1 <svg>");
        assert!(parts.next().is_none(), "{name}: unexpected extra <svg>");

        // Root itself is uncompacted (keeps its <rect> background, no font-family hoisted).
        assert!(root_open.contains("<rect "), "{name}: {root_open}");
        assert!(
            !root_open[..root_open.find('>').unwrap()].contains("font-family="),
            "{name}: {root_open}"
        );

        // Child 0 has compact: true -> its subtree IS compacted after adaptive alignment.
        assert!(
            !child0.contains("<rect "),
            "{name}: child 0 should compact <rect> into <path>:\n{child0}"
        );
        assert!(
            child0.contains("d=\"M0 0h600v400H0z\""),
            "{name}: child 0 background should compact to <path>:\n{child0}"
        );

        // Child 1 has compact: false -> remains uncompacted.
        assert!(
            child1.contains("<rect "),
            "{name}: child 1 should keep <rect> uncompacted:\n{child1}"
        );
        assert!(
            !child1.contains("d=\"M0 0h600v400H0z\""),
            "{name}: child 1 background should stay <rect>:\n{child1}"
        );
    }
}

#[cfg(feature = "mermaid")]
#[test]
fn mermaid_rich_text_preserves_inter_span_spaces_under_dark_theme_and_compact() {
    use charts_rs::compact_svg;

    for (src, expected) in [
        (
            "flowchart LR\n  A[\"`Hello **world** now`\"]",
            r#"Hello <tspan font-weight="bold">world</tspan> now</text>"#,
        ),
        (
            "flowchart LR\n  A[\"`**Hello** *world*`\"]",
            r#"<tspan font-weight="bold">Hello</tspan> <tspan font-style="italic">world</tspan></text>"#,
        ),
    ] {
        let plain = render_diagram(
            DiagramLanguage::Mermaid,
            src,
            &DiagramRenderOptions::default(),
        )
        .unwrap();
        assert!(plain.contains(expected), "plain:\n{plain}");
        assert!(
            compact_svg(&plain).contains(expected),
            "compact_svg(plain):\n{}",
            compact_svg(&plain)
        );

        for compact in [false, true] {
            let mut opts = DiagramRenderOptions::default();
            opts.dark_theme = Some("dark".to_string());
            opts.compact = compact;
            let svg = render_diagram(DiagramLanguage::Mermaid, src, &opts).unwrap();
            assert_adaptive_svg(&svg, &format!("mermaid_rich_spans:compact={compact}"));
            assert!(
                svg.contains(expected),
                "compact={compact} lost inter-span spaces:\n{svg}"
            );
        }
    }
}

#[test]
fn sankey_and_chord_link_gradient_align_across_walden_and_colliding_colors() {
    let sankey_json = r##"{
        "theme": "walden",
        "dark_theme": "dark",
        "link_gradient": true,
        "nodes": [
            {"name": "N0"},
            {"name": "N1"},
            {"name": "N2"},
            {"name": "N3"},
            {"name": "N4"},
            {"name": "N5"},
            {"name": "N6"},
            {"name": "C0", "color": "#ff0000"},
            {"name": "C1", "color": "#ff0000"}
        ],
        "links": [
            {"source": "N0", "target": "N6", "value": 10},
            {"source": "N1", "target": "N5", "value": 8},
            {"source": "N6", "target": "N1", "value": 6},
            {"source": "N0", "target": "N2", "value": 5},
            {"source": "N2", "target": "N3", "value": 4},
            {"source": "N3", "target": "N4", "value": 4},
            {"source": "C0", "target": "C1", "value": 7}
        ]
    }"##;
    let sankey_svg = render_chart_from_json("sankey", sankey_json).unwrap();
    assert_adaptive_svg(&sankey_svg, "sankey_walden_dark_gradient");
    assert!(sankey_svg.contains("id=\"ag0\""), "{sankey_svg}");
    assert!(!sankey_svg.contains("id=\"grad_"), "{sankey_svg}");

    let chord_json = r##"{
        "theme": "walden",
        "dark_theme": "dark",
        "link_gradient": true,
        "nodes": [
            {"name": "N0"},
            {"name": "N1"},
            {"name": "N2"},
            {"name": "N3"},
            {"name": "N4"},
            {"name": "N5"},
            {"name": "N6"},
            {"name": "C0", "color": "#ff0000"},
            {"name": "C1", "color": "#ff0000"}
        ],
        "links": [
            {"source": "N0", "target": "N6", "value": 12},
            {"source": "N0", "target": "N1", "value": 8},
            {"source": "N2", "target": "N4", "value": 6},
            {"source": "C0", "target": "C1", "value": 5}
        ]
    }"##;
    let chord_svg = render_chart_from_json("chord", chord_json).unwrap();
    assert_adaptive_svg(&chord_svg, "chord_walden_dark_gradient");
    assert!(chord_svg.contains("id=\"ag0\""), "{chord_svg}");
    assert!(!chord_svg.contains("id=\"grad_"), "{chord_svg}");
}

#[test]
fn sketch_charts_with_transparent_light_background_and_dark_theme() {
    use charts_rs::Symbol;

    let mut clear_light = (*get_theme("light")).clone();
    clear_light.background_color = Color::transparent();
    clear_light.x_axis.stroke_color = Color::transparent();
    clear_light.y_axis.stroke_color = Color::transparent();
    clear_light.table_border_color = Color::transparent();
    if let Some(Symbol::Circle(r, _)) = clear_light.series.symbol {
        clear_light.series.symbol = Some(Symbol::Circle(r, Some(Color::transparent())));
    }
    add_theme("SketchAdaptiveClearLight", clear_light);

    let bar_json = r#"{
        "theme": "SketchAdaptiveClearLight",
        "dark_theme": "dark",
        "sketch": true,
        "title_text": "Sketch Bar",
        "x_axis_data": ["Jan", "Feb", "Mar"],
        "series_list": [{"name": "A", "data": [10, 20, 15]}]
    }"#;
    assert_adaptive_svg(
        &render_chart_from_json("bar", bar_json).unwrap(),
        "sketch_clear_bar",
    );

    let line_json = r#"{
        "theme": "SketchAdaptiveClearLight",
        "dark_theme": "dark",
        "sketch": true,
        "series_fill": true,
        "title_text": "Sketch Line",
        "x_axis_data": ["Jan", "Feb", "Mar"],
        "series_list": [{"name": "B", "data": [5, 18, 12]}]
    }"#;
    assert_adaptive_svg(
        &render_chart_from_json("line", line_json).unwrap(),
        "sketch_clear_line",
    );

    let table_json = r#"{
        "theme": "SketchAdaptiveClearLight",
        "dark_theme": "dark",
        "sketch": true,
        "title_text": "Sketch Table",
        "data": [["K", "V"], ["A", "1"], ["B", "2"]]
    }"#;
    assert_adaptive_svg(
        &render_chart_from_json("table", table_json).unwrap(),
        "sketch_clear_table",
    );

    let polar_json = r#"{
        "theme": "SketchAdaptiveClearLight",
        "dark_theme": "dark",
        "sketch": true,
        "title_text": "Sketch PolarBar",
        "x_axis_data": ["N", "E", "S", "W"],
        "series_list": [{"name": "Wind", "data": [12, 24, 18, 9]}]
    }"#;
    let polar_svg = render_chart_from_json("polar_bar", polar_json).unwrap();
    assert_adaptive_svg(&polar_svg, "sketch_clear_polar_bar");
    assert!(polar_svg.contains("<path d="), "{polar_svg}");

    let map_sketch_json = r#"{
        "theme": "SketchAdaptiveClearLight",
        "dark_theme": "dark",
        "sketch": true,
        "visual_map_show": false,
        "data": [["R", 10]],
        "geo_json": {"type": "FeatureCollection", "features": [
            {"type": "Feature", "properties": {"name": "R"},
             "geometry": {"type": "Polygon", "coordinates": [[[0, 0], [10, 0], [10, 10], [0, 10], [0, 0]]]}}
        ]}
    }"#;
    assert_adaptive_svg(
        &render_chart_from_json("map", map_sketch_json).unwrap(),
        "sketch_clear_map",
    );
}

#[test]
fn map_chart_point_labels_and_builder_label_color_under_dark_theme() {
    use charts_rs::{MapChart, MapPoint, MapProjection, MapRegion};

    // 1. Point near dark region edge: candidate straddles dark region and light canvas
    // in light pass (!uniform -> halo visible) while uniform in dark pass (halo transparent).
    let edge_json = r##"{
        "theme": "light",
        "dark_theme": "dark",
        "projection": "equirectangular",
        "visual_map_show": false,
        "colors": ["#0f172a", "#1e293b"],
        "point_label_show": true,
        "point_color": "#38bdf8",
        "data": [["West", 50]],
        "points": [{"name": "EdgePoP", "coord": [9.0, 5.0]}],
        "geo_json": {
            "type": "FeatureCollection",
            "features": [
                {
                    "type": "Feature",
                    "properties": {"name": "West"},
                    "geometry": {"type": "Polygon", "coordinates": [[[0, 0], [10, 0], [10, 10], [0, 10], [0, 0]]]}
                },
                {
                    "type": "Feature",
                    "properties": {"name": "EastAnchor"},
                    "geometry": {"type": "Polygon", "coordinates": [[[19, 0], [20, 0], [20, 1], [19, 1], [19, 0]]]}
                }
            ]
        }
    }"##;
    let edge_svg = MapChart::from_json(edge_json).unwrap().svg().unwrap();
    assert_adaptive_svg(&edge_svg, "map_edge_point_label");
    assert_eq!(
        2,
        edge_svg.matches(">EdgePoP</text>").count(),
        "expected halo + foreground <text> nodes for EdgePoP:\n{edge_svg}"
    );
    assert!(
        edge_svg.contains("fill-opacity:0"),
        "expected transparent halo class rule in dark mode:\n{edge_svg}"
    );

    // 2. Builder API explicit series.label.font.color = "#eeeeee" (matching dark theme color)
    // must NOT flip theme_label_color and invert labels in the dark pass.
    let regions = vec![MapRegion {
        name: "LightBox".to_string(),
        polygons: vec![vec![vec![
            (0.0, 0.0),
            (10.0, 0.0),
            (10.0, 10.0),
            (0.0, 10.0),
            (0.0, 0.0),
        ]]],
    }];
    let mut map = MapChart::new(regions, vec![("LightBox".to_string(), 10.0)]);
    map.projection = MapProjection::Equirectangular;
    map.min_color = "#f1f5f9".into();
    map.max_color = "#f1f5f9".into();
    map.empty_color = "#f8fafc".into();
    map.label_show = true;
    map.point_label_show = true;
    map.series.label.font.color = "#eeeeee".into();
    map.points = vec![MapPoint::from(("CenterPoP", (5.0, 5.0)))];
    map.dark_theme = Some(get_theme("dark"));

    let builder_svg = map.svg().unwrap();
    assert_adaptive_svg(&builder_svg, "map_builder_explicit_label_color");
    assert!(
        builder_svg.contains(">CenterPoP</text>"),
        "expected point label:\n{builder_svg}"
    );
    let lower = builder_svg.to_ascii_lowercase();
    assert!(
        lower.contains("#eee") || lower.contains("#eeeeee"),
        "explicit #eeeeee point label color must be preserved:\n{builder_svg}"
    );
    assert!(
        !lower.contains("#1f2328"),
        "explicit #eeeeee point label must NOT contrast-flip to #1f2328 in dark pass:\n{builder_svg}"
    );
}

#[test]
fn builder_explicit_background_and_child_opt_out_under_dark_theme() {
    use charts_rs::{AnimationConfig, ChildChart, SketchConfig};

    let mut mc = MultiChart::new();
    mc.columns = 2;
    mc.set_explicit_background(Some(Color::white()));
    mc.dark_theme = Some(get_theme("dark"));
    mc.sketch = Some(SketchConfig::default());
    mc.animation = Some(AnimationConfig::default());

    let mut child_opt_out = BarChart::new(
        vec![("S", vec![10.0, 20.0]).into()],
        vec!["A".into(), "B".into()],
    );
    child_opt_out.set_explicit_background(Color::white());
    child_opt_out.set_explicit_sketch(None);
    child_opt_out.set_explicit_animation(None);
    mc.add(ChildChart::Bar(child_opt_out, None));

    let svg = mc.svg().unwrap();
    assert_adaptive_svg(&svg, "builder_explicit_bg_and_opt_out");
    let bg_rects: Vec<&str> = svg
        .split("<rect")
        .skip(1)
        .map(|p| &p[..p.find('>').unwrap()])
        .filter(|tag| !tag.contains("data-series="))
        .collect();
    assert_eq!(2, bg_rects.len(), "expected root + child bg rects:\n{svg}");
    for tag in bg_rects {
        let lower = tag.to_ascii_lowercase();
        assert!(
            lower.contains(r##"fill="#fff""##) || lower.contains(r##"fill="#ffffff""##),
            "builder explicit white background must stay white ({tag}):\n{svg}"
        );
        assert!(
            !lower.contains("class="),
            "builder explicit white background must not adapt via dark class ({tag}):\n{svg}"
        );
    }
    let has_crisp_bars = svg
        .split("<rect")
        .skip(1)
        .any(|p| p[..p.find('>').unwrap()].contains("data-series="));
    let has_sketch_bars = svg
        .split("<path")
        .skip(1)
        .any(|p| p[..p.find('>').unwrap()].contains("data-series="));
    assert!(
        has_crisp_bars && !has_sketch_bars,
        "child set_explicit_sketch(None) must keep crisp bars:\n{svg}"
    );
    assert!(
        !svg.contains("@keyframes"),
        "child set_explicit_animation(None) must suppress animation:\n{svg}"
    );

    // Builder `set_explicit_background(None)` keeps grid MultiChart transparent even under dark_theme.
    let mut transparent_mc = MultiChart::new();
    transparent_mc.columns = 2;
    transparent_mc.set_explicit_background(None);
    transparent_mc.dark_theme = Some(get_theme("dark"));
    let mut child_t = BarChart::new(vec![("S", vec![5.0]).into()], vec!["X".into()]);
    child_t.set_explicit_background(Color::transparent());
    transparent_mc.add(ChildChart::Bar(child_t, None));

    let t_svg = transparent_mc.svg().unwrap();
    assert_adaptive_svg(&t_svg, "builder_explicit_transparent_bg");
    let non_bar_rects: Vec<&str> = t_svg
        .split("<rect")
        .skip(1)
        .map(|p| &p[..p.find('>').unwrap()])
        .filter(|tag| !tag.contains("data-series="))
        .collect();
    assert!(
        non_bar_rects
            .iter()
            .all(|tag| tag.contains("none") || tag.contains("fill-opacity")),
        "set_explicit_background(None) must not inject opaque dark background rect: {non_bar_rects:?}\n{t_svg}"
    );
}
