mod common;

use charts_rs::{
    AnimationConfig, NIL_VALUE, ParallelChart, Series, SketchConfig, YAxisConfig, get_theme,
};

#[test]
fn parallel_chart_json() {
    let chart =
        ParallelChart::from_json(include_str!("../asset/parallel_chart/integration.json")).unwrap();
    common::assert_snapshot!("parallel_chart/integration_json.svg", chart.svg().unwrap());
}

#[test]
fn parallel_chart_builder_features_and_edge_cases() {
    let mut chart = ParallelChart::new(
        vec![
            Series::new_nullable(
                "Plan A".into(),
                vec![Some(10.0), Some(80.0), Some(5.0), Some(f32::NAN)],
            ),
            Series::new("Plan B".into(), vec![10.0, f32::INFINITY, NIL_VALUE, 100.0]),
        ],
        vec![
            "Flat".into(),
            "Latency".into(),
            "Cost".into(),
            "Score".into(),
        ],
    );
    chart.y_axis_configs = vec![
        YAxisConfig::default(),
        YAxisConfig {
            min: Some(0.0),
            max: Some(120.0),
            formatter: Some("{c}ms".into()),
            ..Default::default()
        },
    ];
    chart.tooltip.show = true;
    chart.animation = Some(AnimationConfig::default());
    chart.sketch = Some(SketchConfig::default());
    chart.dark_theme = Some(get_theme("dark"));
    chart.text_as_paths = true;
    chart.compact = true;

    let svg = chart.svg().unwrap();
    for bad in ["NaN", "inf", "width=\"-", "height=\"-", " r=\"-"] {
        assert!(!svg.contains(bad), "parallel svg has {bad}: {svg}");
    }
    assert!(svg.contains("ct-trigger") && svg.contains("ct-tip"));
    assert!(svg.contains("@media (prefers-color-scheme: dark)"));
    assert!(svg.contains("@keyframes"));
    assert!(!svg.contains("<text"));

    // Fewer than 2 dimensions or tiny canvas never panics.
    let single_dim = ParallelChart::new(vec![("S", vec![42.0]).into()], vec!["Only".into()])
        .svg()
        .unwrap();
    for bad in ["NaN", "inf"] {
        assert!(!single_dim.contains(bad));
    }

    let mut tiny = ParallelChart::new(
        vec![("S", vec![1.0, 2.0]).into()],
        vec!["A".into(), "B".into()],
    );
    tiny.width = 12.0;
    tiny.height = 12.0;
    let tiny_svg = tiny.svg().unwrap();
    for bad in ["NaN", "inf", "width=\"-", "height=\"-"] {
        assert!(
            !tiny_svg.contains(bad),
            "tiny parallel has {bad}: {tiny_svg}"
        );
    }
}
