mod common;

use charts_rs::{
    MultiChart, RenderLimits, VennChart, VennData, render_chart_from_value_with_limits,
    validate_chart_json, validate_chart_json_with_limits,
};

#[test]
fn venn_chart_basic_json() {
    let chart = VennChart::from_json(include_str!("../asset/venn_chart/basic.json")).unwrap();
    let svg = chart.svg().unwrap();
    assert_eq!(3, svg.matches("<circle").count(), "{svg}");
    for name in ["Web", "Mobile", "CLI"] {
        assert!(svg.contains(name), "missing set title `{name}`\n{svg}");
    }
    common::assert_snapshot!("venn_chart/basic_json.svg", svg);
}

#[test]
fn venn_chart_one_two_three_sets_proportional_and_classic() {
    // 1 set
    let one = VennChart::new(vec![VennData::new(vec!["Solo".into()], 25.0)])
        .svg()
        .unwrap();
    assert_eq!(1, one.matches("<circle").count());
    assert!(one.contains("Solo"));
    assert!(one.contains(">25<"));

    // 2 sets: distance shrinks monotonically as overlap grows.
    let render_2 = |overlap: f32| {
        VennChart::from_json(&format!(
            r#"{{
                "width": 500,
                "height": 340,
                "data": [
                    {{"sets": ["A"], "value": 40}},
                    {{"sets": ["B"], "value": 40}},
                    {{"sets": ["A", "B"], "value": {overlap}}}
                ]
            }}"#
        ))
        .unwrap()
        .svg()
        .unwrap()
    };
    let circle_cxs = |svg: &str| -> Vec<f32> {
        svg.split("<circle")
            .skip(1)
            .map(|t| {
                let head = t.split('>').next().unwrap();
                common::attr_str(head, "cx")
                    .unwrap_or("0")
                    .parse::<f32>()
                    .unwrap()
            })
            .collect()
    };
    let disjoint = render_2(0.0);
    let partial = render_2(12.0);
    let nested = render_2(40.0);
    let d_disjoint = (circle_cxs(&disjoint)[1] - circle_cxs(&disjoint)[0]).abs();
    let d_partial = (circle_cxs(&partial)[1] - circle_cxs(&partial)[0]).abs();
    let d_nested = (circle_cxs(&nested)[1] - circle_cxs(&nested)[0]).abs();
    assert!(d_disjoint > d_partial && d_partial > d_nested);

    // Non-proportional equal radii vs proportional skewed sizes.
    let eq = VennChart::from_json(
        r#"{
            "proportional": false,
            "data": [
                {"sets": ["Small"], "value": 5},
                {"sets": ["Big"], "value": 80},
                {"sets": ["Small", "Big"], "value": 2}
            ]
        }"#,
    )
    .unwrap()
    .svg()
    .unwrap();
    let eq_rs: Vec<&str> = eq
        .split("<circle")
        .skip(1)
        .map(|t| common::attr_str(t.split('>').next().unwrap(), "r").unwrap())
        .collect();
    assert_eq!(eq_rs[0], eq_rs[1], "classic equal-radius mode: {eq}");

    // Deterministic repeatability for 3 sets (including infeasible triangle constraints).
    let infeasible_json = r#"{
        "data": [
            {"sets": ["A"], "value": 10},
            {"sets": ["B"], "value": 10},
            {"sets": ["C"], "value": 10},
            {"sets": ["A", "B"], "value": 0},
            {"sets": ["A", "C"], "value": 9},
            {"sets": ["B", "C"], "value": 9}
        ]
    }"#;
    let run1 = VennChart::from_json(infeasible_json)
        .unwrap()
        .svg()
        .unwrap();
    let run2 = VennChart::from_json(infeasible_json)
        .unwrap()
        .svg()
        .unwrap();
    assert_eq!(run1, run2);
    assert!(!run1.contains("NaN"));
}

#[test]
fn venn_chart_four_plus_sets_rejected_with_suggestion() {
    let four_sets = serde_json::json!({
        "data": [
            {"sets": ["A"], "value": 10},
            {"sets": ["B"], "value": 12},
            {"sets": ["C"], "value": 8},
            {"sets": ["D"], "value": 6},
            {"sets": ["A", "B"], "value": 3}
        ]
    });
    let issues = validate_chart_json("venn", &four_sets).unwrap();
    assert!(
        issues.iter().any(|i| {
            i.code == "out_of_range"
                && i.suggestion
                    .as_deref()
                    .is_some_and(|s| s.contains("table") && s.contains("heatmap"))
        }),
        "expected out_of_range suggestion referencing table/heatmap: {issues:?}"
    );
    assert!(VennChart::from_json(&four_sets.to_string()).is_err());

    // MultiChart child also catches >3 sets at validation time.
    let multi_four = serde_json::json!({
        "child_charts": [{
            "type": "venn",
            "data": [
                {"sets": ["A"], "value": 10},
                {"sets": ["B"], "value": 10},
                {"sets": ["C"], "value": 10},
                {"sets": ["D"], "value": 10}
            ]
        }]
    });
    let child_issues = validate_chart_json("multi", &multi_four).unwrap();
    assert!(
        child_issues
            .iter()
            .any(|i| i.code == "out_of_range" && i.path.starts_with("child_charts[0]."))
    );

    // Direct Rust builder also rejects >3 sets cleanly.
    let bad_builder = VennChart::new(vec![
        (vec!["A"], 10.0).into(),
        (vec!["B"], 10.0).into(),
        (vec!["C"], 10.0).into(),
        (vec!["D"], 10.0).into(),
    ]);
    assert!(bad_builder.svg().is_err());
}

#[test]
fn venn_chart_themes_tooltips_sketch_paths_dark_multi_and_limits() {
    for theme in charts_rs::list_themes() {
        let s = VennChart::new_with_theme(
            vec![
                (vec!["Cloud"], 50.0).into(),
                (vec!["On-Prem"], 35.0).into(),
                (vec!["Cloud", "On-Prem"], 12.0).into(),
            ],
            theme,
        )
        .svg()
        .unwrap();
        assert!(s.starts_with("<svg"), "theme {theme}");
    }

    let rich = VennChart::from_json(
        r##"{
            "tooltip_show": true,
            "dark_theme": "dark",
            "value_formatter": "{t}",
            "fill_opacity": 0.4,
            "stroke_width": 2.5,
            "data": [
                {"sets": ["Email"], "value": 4200, "label": "Email Channel", "color": "#2563eb"},
                {"sets": ["SMS"], "value": 2800},
                {"sets": ["Email", "SMS"], "value": 1100, "label": "Both (1.1k)"}
            ]
        }"##,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert!(rich.contains(".ct-trigger:hover+.ct-tip"));
    assert!(rich.contains("@media (prefers-color-scheme: dark)"));
    assert!(rich.contains("Email Channel"));
    assert!(rich.contains("Both (1.1k)"));
    assert!(rich.contains("4,200"));

    // Verify ct-trigger immediately precedes ct-tip.
    let tip_only = VennChart::from_json(
        r#"{"tooltip_show": true, "data": [{"sets": ["A"], "value": 10}, {"sets": ["B"], "value": 10}, {"sets": ["A", "B"], "value": 4}]}"#,
    )
    .unwrap()
    .svg()
    .unwrap();
    for chunk in tip_only.split(r#"class="ct-trigger""#).skip(1) {
        let after = chunk.split("</circle>").nth(1).unwrap_or("").trim_start();
        assert!(
            after.starts_with("<text")
                && after
                    .split('>')
                    .next()
                    .unwrap_or("")
                    .contains("class=\"ct-tip\""),
            "ct-tip must immediately follow ct-trigger circle: {chunk}"
        );
    }

    // sketch + text_as_paths + compact + MultiChart
    let no_text = VennChart::from_json(
        r#"{"sketch": true, "text_as_paths": true, "compact": true, "data": [{"sets": ["A"], "value": 20}, {"sets": ["B"], "value": 15}, {"sets": ["A", "B"], "value": 5}]}"#,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert!(!no_text.contains("<text"));

    let multi = MultiChart::from_json(
        r#"{"child_charts": [{"type": "venn", "data": [{"sets": ["A"], "value": 10}, {"sets": ["B"], "value": 10}, {"sets": ["A", "B"], "value": 3}]}]}"#,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert!(multi.contains("<circle"));

    // RenderLimits max_nodes enforcement.
    let mut strict = RenderLimits::default();
    strict.max_nodes = 2;
    let three_entries = serde_json::json!({
        "data": [
            {"sets": ["A"], "value": 10},
            {"sets": ["B"], "value": 10},
            {"sets": ["A", "B"], "value": 3}
        ]
    });
    let limit_issues = validate_chart_json_with_limits("venn", &three_entries, &strict).unwrap();
    assert!(
        limit_issues
            .iter()
            .any(|i| i.feature == Some("limit.max_nodes"))
    );
    assert!(render_chart_from_value_with_limits("venn", &three_entries, &strict).is_err());
}
