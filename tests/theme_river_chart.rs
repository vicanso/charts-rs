mod common;

use charts_rs::{AnimationConfig, NIL_VALUE, Series, SketchConfig, ThemeRiverChart, get_theme};

#[test]
fn theme_river_chart_json() {
    let chart =
        ThemeRiverChart::from_json(include_str!("../asset/theme_river_chart/integration.json"))
            .unwrap();
    common::assert_snapshot!(
        "theme_river_chart/integration_json.svg",
        chart.svg().unwrap()
    );
}

#[test]
fn theme_river_builder_smooth_single_step_and_edge_cases() {
    let mut smooth = ThemeRiverChart::new(
        vec![
            Series::new_nullable("A".into(), vec![Some(10.0), None, Some(30.0)]),
            Series::new("B".into(), vec![-5.0, f32::NAN, f32::INFINITY, 20.0]),
        ],
        vec!["Q1".into(), "Q2".into(), "Q3".into(), "Q4".into()],
    );
    smooth.series.smooth = true;
    smooth.stream_opacity = 0.7;
    smooth.tooltip.show = true;
    smooth.animation = Some(AnimationConfig::default());
    smooth.sketch = Some(SketchConfig::default());
    smooth.dark_theme = Some(get_theme("dark"));

    let svg = smooth.svg().unwrap();
    for bad in ["NaN", "inf", "width=\"-", "height=\"-", " r=\"-"] {
        assert!(!svg.contains(bad), "smooth theme river has {bad}: {svg}");
    }
    assert!(svg.contains("ct-trigger") && svg.contains("ct-tip"));
    assert!(svg.contains("@media (prefers-color-scheme: dark)"));

    // Single time step, all-zero, and extreme overflow values stay finite.
    let single = ThemeRiverChart::new(
        vec![("S1", vec![42.0]).into(), ("S2", vec![18.0]).into()],
        vec!["Now".into()],
    )
    .svg()
    .unwrap();
    for bad in ["NaN", "inf"] {
        assert!(!single.contains(bad));
    }

    let zeros = ThemeRiverChart::new(
        vec![
            ("Zero", vec![0.0, NIL_VALUE]).into(),
            ("Huge", vec![f32::MAX, f32::MAX]).into(),
        ],
        vec!["T1".into(), "T2".into()],
    );
    let zeros_svg = zeros.svg().unwrap();
    for bad in ["NaN", "inf", "width=\"-", "height=\"-"] {
        assert!(!zeros_svg.contains(bad), "extreme theme river has {bad}");
    }
}
