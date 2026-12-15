use charts_rs::{
    BarChart, Color, Error, MultiChart, TableChart, add_theme, get_theme, render_chart_from_json,
    validate_chart_json,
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
