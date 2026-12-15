mod common;

use charts_rs::{
    AnimationConfig, Color, GraphChart, GraphLink, GraphNode, SketchConfig, TextConfig, get_theme,
};

#[test]
fn graph_chart_json() {
    let chart =
        GraphChart::from_json(include_str!("../asset/graph_chart/integration.json")).unwrap();
    common::assert_snapshot!("graph_chart/integration_json.svg", chart.svg().unwrap());
}

#[test]
fn graph_chart_builder_layouts_features_and_edge_cases() {
    // Rust builder: derived nodes from links + explicit categories/colors + circular layout.
    let mut circular = GraphChart::new(
        vec![
            GraphNode {
                name: "API".into(),
                value: 30.0,
                color: None,
                category: Some(0),
            },
            GraphNode {
                name: "DB".into(),
                value: 50.0,
                color: Some(Color::from("#3ba272")),
                category: Some(1),
            },
        ],
        vec![
            ("API", "Auth", 10.0).into(),
            ("API", "DB", 25.0).into(),
            ("Auth", "DB", 5.0).into(),
            ("API", "API", 99.0).into(), // self-loop skipped
        ],
    );
    circular.categories = vec!["Edge".into(), "Store".into()];
    circular.layout = Some("circular".into());
    circular.tooltip.show = true;
    circular.animation = Some(AnimationConfig::default());
    circular.sketch = Some(SketchConfig::default());
    circular.dark_theme = Some(get_theme("dark"));
    circular.texts.push(TextConfig {
        text: "Network".into(),
        ..Default::default()
    });
    let svg = circular.svg().unwrap();
    for bad in ["NaN", "inf", "width=\"-", "height=\"-", " r=\"-"] {
        assert!(!svg.contains(bad), "circular svg has {bad}: {svg}");
    }
    assert!(svg.contains("ct-trigger") && svg.contains("ct-tip"));
    assert!(svg.contains("@media (prefers-color-scheme: dark)"));
    assert!(svg.contains("Network"));
    assert!(svg.contains("Edge") && svg.contains("Store"));

    // Non-finite node/edge weights and tiny canvas must remain safe and finite.
    let mut extreme = GraphChart::new(
        vec![
            GraphNode {
                name: "N1".into(),
                value: f32::NAN,
                color: None,
                category: None,
            },
            GraphNode {
                name: "N2".into(),
                value: f32::INFINITY,
                color: None,
                category: None,
            },
        ],
        vec![GraphLink {
            source: "N1".into(),
            target: "N2".into(),
            value: f32::INFINITY,
        }],
    );
    extreme.symbol_size = f32::NAN;
    extreme.width = 16.0;
    extreme.height = 16.0;
    extreme.compact = true;
    extreme.text_as_paths = true;
    let ext_svg = extreme.svg().unwrap();
    for bad in ["NaN", "inf", "width=\"-", "height=\"-", " r=\"-"] {
        assert!(!ext_svg.contains(bad), "extreme svg has {bad}: {ext_svg}");
    }

    // Empty graph does not panic.
    let empty = GraphChart::new(vec![], vec![]).svg().unwrap();
    for bad in ["NaN", "inf"] {
        assert!(!empty.contains(bad));
    }
}
