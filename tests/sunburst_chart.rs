mod common;

use charts_rs::SunburstChart;

const DATA: &str = r##"
    "inner_radius": 20,
    "series_data": [
        {
            "name": "Grandpa",
            "children": [
                {"name": "Uncle Leo", "children": [
                    {"name": "Cousin Jack", "value": 18},
                    {"name": "Cousin Mary", "value": 12}
                ]},
                {"name": "Father", "children": [
                    {"name": "Me", "value": 40},
                    {"name": "Brother Peter", "value": 20}
                ]}
            ]
        },
        {
            "name": "Nancy",
            "children": [
                {"name": "Uncle Nike", "children": [
                    {"name": "Cousin Betty", "value": 10},
                    {"name": "Cousin Jenny", "value": 30}
                ]}
            ]
        }
    ]
"##;

#[test]
fn sunburst_chart_basic_json() {
    let chart =
        SunburstChart::from_json(&format!(r##"{{"title_text": "Sunburst",{DATA}}}"##)).unwrap();
    common::assert_snapshot!("sunburst_chart/basic_json.svg", chart.svg().unwrap());
}

#[test]
fn sunburst_chart_grafana_json() {
    let chart = SunburstChart::from_json(&format!(
        r##"{{"theme": "grafana", "title_text": "Sunburst",{DATA}}}"##
    ))
    .unwrap();
    common::assert_snapshot!("sunburst_chart/grafana_json.svg", chart.svg().unwrap());
}

/// The names written on the arcs, each with the degrees it is turned by.
fn labels(svg: &str) -> Vec<(String, f32)> {
    svg.split("<text")
        .skip(1)
        .filter(|tag| !tag.contains("class=\"ct-tip\""))
        .filter_map(|tag| {
            let start = tag.find("transform=\"rotate(")? + 18;
            let turn = tag[start..start + tag[start..].find(' ')?].parse().ok()?;
            let body_start = tag.find('>')? + 1;
            let body_end = body_start + tag[body_start..].find("</text>")?;
            Some((tag[body_start..body_end].trim().to_string(), turn))
        })
        .collect()
}

/// A ring of 120 pixels around a hole of 60, the roots as its slices: a
/// degree of it for each unit of their values.
fn ring(slices: &[(&str, u32)], options: &str) -> Vec<(String, f32)> {
    assert_eq!(360, slices.iter().map(|(_, value)| value).sum::<u32>());
    let data: Vec<String> = slices
        .iter()
        .map(|(name, value)| format!(r#"{{"name": "{name}", "value": {value}}}"#))
        .collect();
    let json = format!(
        r#"{{"width": 400, "height": 400, "margin": 0, "legend_show": false,
            "radius": 180, "inner_radius": 60{options}, "series_data": [{}]}}"#,
        data.join(",")
    );
    labels(&SunburstChart::from_json(&json).unwrap().svg().unwrap())
}

#[test]
fn sunburst_label_too_long_for_its_arc_is_along_the_radius() {
    let turn = |labels: &[(String, f32)], name: &str| -> Option<f32> {
        labels
            .iter()
            .find(|(text, _)| text == name)
            .map(|(_, turn)| *turn)
    };
    // Slices from 12 o'clock on: 200 degrees, 20, 4 and 136.
    let slices = [
        ("Wide slice", 200),
        ("A narrow slice", 20),
        ("tiny", 4),
        ("Left side", 136),
    ];
    let found = ring(&slices, "");
    // A name that its arc is long enough for is along the arc, as it was:
    // turned as the middle of the slice is, and by half a turn less on the
    // lower half of the chart, where it would be upside down.
    assert_eq!(Some(100.0 - 180.0), turn(&found, "Wide slice"));
    assert_eq!(Some(292.0), turn(&found, "Left side"));
    // The arc of 20 degrees is 42 pixels at the middle of the ring and the
    // name more than twice that: it was left out. The ring is thick enough
    // for it, and it is written along the radius now — on the left half
    // of the chart towards the middle, a quarter turn on from its slice.
    assert_eq!(Some(210.0 + 90.0), turn(&found, "A narrow slice"));
    // A slice that is not as wide as a line of text has no name still.
    assert_eq!(None, turn(&found, "tiny"));
    assert_eq!(3, found.len());

    // On the right half it reads from the middle outwards: a quarter turn
    // back from its slice, whose middle is at 10 degrees here and at 170.
    let found = ring(&[("A narrow slice", 20), ("Wide slice", 340)], "");
    assert_eq!(Some(10.0 - 90.0), turn(&found, "A narrow slice"));
    let found = ring(
        &[("First", 160), ("A narrow slice", 20), ("Wide slice", 180)],
        "",
    );
    assert_eq!(Some(170.0 - 90.0), turn(&found, "A narrow slice"));
    // And straight down or up, from the middle and to it.
    let found = ring(
        &[("First", 170), ("A narrow slice", 20), ("Wide slice", 170)],
        "",
    );
    assert_eq!(Some(270.0), turn(&found, "A narrow slice"));

    // In a ring that is thinner than the name is long there is no room for
    // it that way either.
    let found = ring(&slices, r#", "level_thickness": [1], "inner_radius": 140"#);
    assert_eq!(None, turn(&found, "A narrow slice"));
    assert_eq!(Some(-80.0), turn(&found, "Wide slice"));
    // A short name has room in it: "tiny" in a slice of 30 degrees, which
    // is too short an arc for it along a ring of 40 pixels.
    let found = ring(
        &[("Wide slice", 200), ("tiny", 30), ("Left side", 130)],
        r#", "inner_radius": 30, "radius": 70"#,
    );
    assert_eq!(Some(215.0 + 90.0), turn(&found, "tiny"));
    // At the end of the name that is nearer to the middle the slice has to
    // be as wide as the text is high: the same slice of a ring nearer to
    // the middle is not.
    let found = ring(
        &[
            ("Wide slice", 200),
            ("A narrow slice", 20),
            ("Left side", 140),
        ],
        r#", "inner_radius": 5, "radius": 125"#,
    );
    assert_eq!(None, turn(&found, "A narrow slice"));
}

#[test]
fn sunburst_icicle_json() {
    let chart =
        SunburstChart::from_json(include_str!("../asset/sunburst_chart/icicle.json")).unwrap();
    let svg = chart.svg().unwrap();
    assert!(!svg.contains("<path"), "icicle should emit rects, not arcs");
    assert!(svg.contains("<rect"), "{svg}");
    common::assert_snapshot!("sunburst_chart/icicle_json.svg", svg);
}

#[test]
fn sunburst_flame_folded_json() {
    let chart = SunburstChart::from_json(include_str!("../asset/sunburst_chart/flame_folded.json"))
        .unwrap();
    let svg = chart.svg().unwrap();
    assert!(!svg.contains("<path"), "flame graph should emit rects");
    assert!(svg.contains("<rect"), "{svg}");
    common::assert_snapshot!("sunburst_chart/flame_folded_json.svg", svg);
}

fn frame_rect_xyw(svg: &str, name: &str) -> (f32, f32, f32) {
    let tag = svg
        .split("<rect")
        .skip(1)
        .find(|t| {
            let head = t.split('>').next().unwrap_or("");
            head.contains(&format!("data-name=\"{name}\""))
        })
        .unwrap_or_else(|| panic!("missing rect for frame `{name}` in:\n{svg}"));
    let head = tag.split('>').next().unwrap();
    let attr_f32 = |tag: &str, name: &str| -> f32 {
        common::attr_str(tag, name)
            .unwrap_or("0")
            .parse::<f32>()
            .unwrap_or(0.0)
    };
    (
        attr_f32(head, "x"),
        attr_f32(head, "y"),
        attr_f32(head, "width"),
    )
}

#[test]
fn sunburst_icicle_orient_self_time_cpp_alphabetical_and_culling() {
    // 1. Verify TopDown vs BottomUp vertical ordering, self-time plateau, C++ spaces, and alpha order.
    let folded = "\
root;zeta_fn 10
root;alpha_fn;std::vector<int>::push_back(int const&) 40
root;alpha_fn 20
root;beta_fn 30
";
    let bottom_up = SunburstChart::from_json(
        &serde_json::json!({
            "width": 600,
            "height": 300,
            "margin": 0,
            "layout": "icicle",
            "icicle_orient": "bottom_up",
            "folded": folded
        })
        .to_string(),
    )
    .unwrap()
    .svg()
    .unwrap();

    let (_, y_root_bu, w_root) = frame_rect_xyw(&bottom_up, "root");
    let (x_alpha, y_alpha_bu, w_alpha) = frame_rect_xyw(&bottom_up, "alpha_fn");
    let (x_beta, _, _) = frame_rect_xyw(&bottom_up, "beta_fn");
    let (x_zeta, _, _) = frame_rect_xyw(&bottom_up, "zeta_fn");
    let (_, y_cpp_bu, w_cpp) = frame_rect_xyw(
        &bottom_up,
        "std::vector&lt;int&gt;::push_back(int const&amp;)",
    );

    // Bottom-up flame graph: root sits below alpha_fn, which sits below leaf cpp frame.
    assert!(y_root_bu > y_alpha_bu && y_alpha_bu > y_cpp_bu);
    // Alphabetical sibling order left-to-right: alpha_fn < beta_fn < zeta_fn.
    assert!(x_alpha < x_beta && x_beta < x_zeta);
    // Self-time: alpha_fn = 20 self + 40 child = 60 out of 100 root; cpp = 40/60 of alpha_fn.
    assert!((w_alpha / w_root - 0.6).abs() < 0.02);
    assert!((w_cpp / w_alpha - (40.0 / 60.0)).abs() < 0.02);

    let top_down = SunburstChart::from_json(
        &serde_json::json!({
            "width": 600,
            "height": 300,
            "margin": 0,
            "layout": "icicle",
            "icicle_orient": "top_down",
            "folded": folded
        })
        .to_string(),
    )
    .unwrap()
    .svg()
    .unwrap();
    let (_, y_root_td, _) = frame_rect_xyw(&top_down, "root");
    let (_, y_alpha_td, _) = frame_rect_xyw(&top_down, "alpha_fn");
    assert!(y_root_td < y_alpha_td);

    // 2. min_frame_width culls narrow frames while keeping sibling x offset, and never draws lone "…".
    let culled = SunburstChart::from_json(
        r#"{
            "width": 200,
            "height": 120,
            "margin": 0,
            "layout": "icicle",
            "min_frame_width": 50.0,
            "folded": "a_narrow 10\nb_wide 90"
        }"#,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert!(!culled.contains(r#"data-name="a_narrow""#));
    let (x_b, _, w_b) = frame_rect_xyw(&culled, "b_wide");
    assert!(
        (x_b - 20.0).abs() < 0.5 && (w_b - 180.0).abs() < 0.5,
        "{culled}"
    );

    let tiny_label_guard = SunburstChart::from_json(
        r#"{
            "width": 200,
            "height": 120,
            "margin": 0,
            "layout": "icicle",
            "folded": "alpha_tiny 3\nbeta_big 97"
        }"#,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert!(!tiny_label_guard.contains(">…<"), "{tiny_label_guard}");
}

#[test]
fn sunburst_folded_validation_limits_themes_and_modes() {
    // 1. Mutual exclusion between series_data and folded in validate_chart_json + from_json.
    let both = serde_json::json!({
        "series_data": [{"name": "A", "value": 10}],
        "folded": "a;b 10"
    });
    let issues = charts_rs::validate_chart_json("sunburst", &both).unwrap();
    assert_eq!(issues[0].code, "params");
    assert!(SunburstChart::from_json(&both.to_string()).is_err());

    // Malformed folded syntax reports line-numbered params error.
    for bad in ["missing_count", "a;b not_a_num", "a;b 0", "a;b -5", "; 10"] {
        let v = serde_json::json!({ "folded": format!("ok;good 5\n{bad}") });
        let issues = charts_rs::validate_chart_json("sunburst", &v).unwrap();
        assert_eq!(issues[0].code, "params", "bad={bad}: {issues:?}");
        assert_eq!(issues[0].line, Some(2), "bad={bad}: {issues:?}");
        assert!(SunburstChart::from_json(&v.to_string()).is_err());
    }

    // 2. RenderLimits enforcement without double-charging (exact node budget succeeds).
    let folded = "main;work;leaf 10\nmain;other 5";
    // Trie has 4 unique nodes (main, work, leaf, other), 2 lines -> charge = 4, max_depth = 2.
    let mut exact = charts_rs::RenderLimits::default();
    exact.max_nodes = 4;
    exact.max_nesting_depth = 2;
    let ok = charts_rs::render_chart_from_value_with_limits(
        "sunburst",
        &serde_json::json!({"layout": "icicle", "folded": folded}),
        &exact,
    );
    assert!(ok.is_ok(), "should not double charge: {:?}", ok.err());

    let mut tight_nodes = charts_rs::RenderLimits::default();
    tight_nodes.max_nodes = 3;
    let issues = charts_rs::validate_chart_json_with_limits(
        "sunburst",
        &serde_json::json!({"layout": "icicle", "folded": folded}),
        &tight_nodes,
    )
    .unwrap();
    assert!(issues.iter().any(|i| i.feature == Some("limit.max_nodes")));
    assert!(
        charts_rs::render_chart_from_value_with_limits(
            "sunburst",
            &serde_json::json!({"layout": "icicle", "folded": folded}),
            &tight_nodes
        )
        .is_err()
    );

    let mut tight_depth = charts_rs::RenderLimits::default();
    tight_depth.max_nesting_depth = 1;
    let issues = charts_rs::validate_chart_json_with_limits(
        "sunburst",
        &serde_json::json!({"layout": "icicle", "folded": folded}),
        &tight_depth,
    )
    .unwrap();
    assert!(
        issues
            .iter()
            .any(|i| i.feature == Some("limit.max_nesting_depth"))
    );

    // 3. Deterministic color across depth & themes, tooltip_show, animation, sketch, text_as_paths, dark_theme, polar folded, MultiChart.
    for theme in charts_rs::list_themes() {
        let s = SunburstChart::from_json(
            &serde_json::json!({
                "theme": theme,
                "layout": "icicle",
                "icicle_orient": "bottom_up",
                "folded": folded
            })
            .to_string(),
        )
        .unwrap()
        .svg()
        .unwrap();
        assert!(s.starts_with("<svg"), "theme {theme}");
    }

    let rich = SunburstChart::from_json(
        r#"{
            "layout": "icicle",
            "icicle_orient": "bottom_up",
            "tooltip_show": true,
            "dark_theme": "dark",
            "animation": {"duration": 500, "easing": "ease", "delay": 40},
            "folded": "main;worker 30\nmain;idle 10"
        }"#,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert!(rich.contains(".ct-trigger:hover+.ct-tip"));
    assert!(rich.contains("sunburst-fade"));
    assert!(rich.contains("@media (prefers-color-scheme: dark)"));
    assert!(rich.contains("animation-delay:0ms"));
    assert!(rich.contains("animation-delay:40ms"));

    // Adjacent-sibling order on ct-trigger -> ct-tip.
    let tip_only = SunburstChart::from_json(
        r#"{"layout": "icicle", "tooltip_show": true, "folded": "main;worker 30"}"#,
    )
    .unwrap()
    .svg()
    .unwrap();
    for chunk in tip_only.split(r#"class="ct-trigger""#).skip(1) {
        let after = chunk.split("</rect>").nth(1).unwrap_or("").trim_start();
        assert!(
            after.starts_with("<text")
                && after
                    .split('>')
                    .next()
                    .unwrap_or("")
                    .contains("class=\"ct-tip\""),
            "ct-tip must immediately follow ct-trigger rect: {chunk}"
        );
    }

    // Polar sunburst also works directly from folded stacks, and MultiChart embeds icicle.
    let polar_folded = SunburstChart::from_json(r#"{"folded": "main;a 10\nmain;b 20"}"#)
        .unwrap()
        .svg()
        .unwrap();
    assert!(polar_folded.contains("<path"));

    let paths_svg = SunburstChart::from_json(
        r#"{"layout": "icicle", "text_as_paths": true, "folded": "main;worker 30"}"#,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert!(!paths_svg.contains("<text"));

    let multi = charts_rs::MultiChart::from_json(
        r#"{
            "child_charts": [{
                "type": "sunburst",
                "layout": "icicle",
                "icicle_orient": "bottom_up",
                "folded": "main;worker 30"
            }]
        }"#,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert!(multi.contains("<rect"));
}
