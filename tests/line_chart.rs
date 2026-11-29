mod common;

use charts_rs::LineChart;

#[test]
fn line_chart_animation() {
    let line_chart = LineChart::from_json(
        r###"{
            "width": 630, "height": 410,
            "title_text": "Line Chart with Animation",
            "series_list": [
                {"name": "Email",         "data": [120.0, 132.0, 101.0, 134.0,  90.0, 230.0, 210.0]},
                {"name": "Union Ads",     "data": [220.0, 182.0, 191.0, 234.0, 290.0, 330.0, 310.0]},
                {"name": "Direct",        "data": [150.0, 232.0, 201.0, 154.0, 190.0, 330.0, 410.0]},
                {"name": "Search Engine", "data": [320.0, 332.0, 301.0, 334.0, 390.0, 330.0, 320.0]}
            ],
            "x_axis_data": ["Mon","Tue","Wed","Thu","Fri","Sat","Sun"],
            "animation": {"duration": 1000, "easing": "ease", "delay": 80}
        }"###,
    )
    .unwrap();
    common::assert_snapshot!("line_chart/animation_json.svg", line_chart.svg().unwrap());
}

#[test]
fn line_chart_stacked_area() {
    let line_chart = LineChart::from_json(
        r###"{
            "width": 630, "height": 410,
            "title_text": "Stacked Area Chart",
            "series_fill": true,
            "series_list": [
                {"name": "Email",         "data": [120.0, 132.0, 101.0, 134.0,  90.0, 230.0, 210.0], "stack": "total"},
                {"name": "Union Ads",     "data": [220.0, 182.0, 191.0, 234.0, 290.0, 330.0, 310.0], "stack": "total"},
                {"name": "Direct",        "data": [150.0, 232.0, 201.0, 154.0, 190.0, 330.0, 410.0], "stack": "total"},
                {"name": "Search Engine", "data": [320.0, 332.0, 301.0, 334.0, 390.0, 330.0, 320.0], "stack": "total"}
            ],
            "x_axis_data": ["Mon","Tue","Wed","Thu","Fri","Sat","Sun"]
        }"###,
    )
    .unwrap();
    common::assert_snapshot!(
        "line_chart/stacked_area_json.svg",
        line_chart.svg().unwrap()
    );
}

#[test]
fn line_chart() {
    let line_chart = LineChart::from_json(
        r###"{
        "title_text": "Stacked Area Chart",
        "sub_title_text": "Hello World",
        "legend_margin": {
            "top": 50,
            "bottom": 10
        },
        "margin": {
            "top": 10,
            "right": 50,
            "bottom": 10,
            "left": 10
        },
        "series_list": [
            {
                "name": "Email",
                "data": [120.0, 132.0, 101.0, 134.0, 90.0, 230.0, 210.0]
            },
            {
                "name": "Union Ads",
                "data": [220.0, 182.0, 191.0, 234.0, 290.0, 330.0, 310.0]
            },
            {
                "name": "Direct",
                "mark_points": [
                    {
                        "category": "max"
                    },
                    {
                        "category": "min"
                    }
                ],
                "data": [320.0, 332.0, 301.0, 334.0, 390.0, 330.0, 320.0]
            },
            {
                "name": "Search Engine",
                "label_show": true,
                "mark_lines": [
                    {
                        "category": "average"
                    }
                ],
                "data": [820.0, 932.0, 901.0, 934.0, 1290.0, 1330.0, 1320.0]
            }
        ],
        "x_axis_name_gap": 0,
        "x_axis_name_rotate": 0.785,
        "x_axis_data": [
            "Monday",
            "Tue",
            "Wed",
            "Thu",
            "Fri",
            "Sat",
            "Sun"
        ]
    }"###,
    )
    .unwrap();
    common::assert_snapshot!("line_chart/basic_json.svg", line_chart.svg().unwrap());
}

#[test]
fn line_chart_nil_value() {
    let line_chart = LineChart::from_json(
        r###"{
        "title_text": "Stacked Area Chart",
        "sub_title_text": "Hello World",
        "legend_margin": {
            "top": 50,
            "bottom": 10
        },
        "series_list": [
            {
                "name": "Email",
                "data": [120.0, null, 101.0, 134.0, 90.0, 230.0, 210.0]
            },
            {
                "name": "Union Ads",
                "data": [220.0, 182.0, null, 234.0, 290.0, 330.0, 310.0]
            },
            {
                "name": "Direct",
                "data": [320.0, 332.0, 301.0, 334.0, null, 330.0, 320.0]
            },
            {
                "name": "Search Engine",
                "label_show": true,
                "data": [820.0, 932.0, null, 934.0, 1290.0, 1330.0, 1320.0]
            }
        ],
        "x_axis_data": [
            "Mon",
            "Tue",
            "Wed",
            "Thu",
            "Fri",
            "Sat",
            "Sun"
        ]
    }"###,
    )
    .unwrap();

    common::assert_snapshot!("line_chart/nil_value_json.svg", line_chart.svg().unwrap());
}

fn parse_text_ys(svg: &str, needles: &[&str]) -> Vec<f32> {
    svg.split("<text ")
        .skip(1)
        .filter(|seg| needles.iter().any(|n| seg.contains(n)))
        .map(|seg| {
            let start = seg.find(" y=\"").expect("y attr") + 4;
            let end = start + seg[start..].find('"').expect("closing quote");
            seg[start..end].parse::<f32>().expect("numeric y")
        })
        .collect()
}

#[test]
fn line_chart_slope_json() {
    let chart = LineChart::from_json(include_str!("../asset/line_chart/slope.json")).unwrap();
    let svg = chart.svg().unwrap();
    for name in ["PostgreSQL", "MySQL", "SQLite", "MongoDB", "Redis"] {
        assert_eq!(2, svg.matches(name).count(), "expected 2 labels for {name}");
    }
    common::assert_snapshot!("line_chart/slope_json.svg", svg);
}

#[test]
fn line_chart_end_label_modes_and_avoidance() {
    let end_only = LineChart::from_json(
        r##"{
            "legend_show": false,
            "end_label": "end",
            "x_axis_data": ["2023", "2025"],
            "series_list": [{"name": "Alpha", "data": [10, 25]}]
        }"##,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert!(!end_only.contains("Alpha 10"));
    assert!(end_only.contains("Alpha 25"));

    let start_only = LineChart::from_json(
        r##"{
            "legend_show": false,
            "end_label": "start",
            "x_axis_data": ["2023", "2025"],
            "series_list": [{"name": "Alpha", "data": [10, 25]}]
        }"##,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert!(start_only.contains("Alpha 10"));
    assert!(!start_only.contains("Alpha 25"));

    let single_pt = LineChart::from_json(
        r##"{
            "legend_show": false,
            "end_label": "both",
            "x_axis_data": ["Only", "Empty"],
            "series_list": [{"name": "Solo", "data": [42, null]}]
        }"##,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert_eq!(1, single_pt.matches("Solo 42").count());

    let custom_fmt = LineChart::from_json(
        r##"{
            "legend_show": false,
            "end_label": "end",
            "end_label_formatter": "{a}: {c}%",
            "x_axis_data": ["A", "B"],
            "series_list": [{"name": "Share", "data": [12, 34]}]
        }"##,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert!(custom_fmt.contains("Share: 34%"));

    let collide_base = r##"{
        "legend_show": false,
        "x_axis_hidden": true,
        "y_axis_hidden": true,
        "end_label": "end",
        "x_axis_data": ["Before", "After"],
        "series_list": [
            {"name": "S1", "data": [20, 50]},
            {"name": "S2", "data": [20, 50.2]},
            {"name": "S3", "data": [20, 50.4]}
        ],"##;
    let avoided = LineChart::from_json(&format!(
        "{collide_base}\"end_label_avoid_overlap\": true}}"
    ))
    .unwrap()
    .svg()
    .unwrap();
    let unavoided = LineChart::from_json(&format!(
        "{collide_base}\"end_label_avoid_overlap\": false}}"
    ))
    .unwrap()
    .svg()
    .unwrap();
    assert_ne!(avoided, unavoided);

    let mut ys = parse_text_ys(&avoided, &["S1 50", "S2 50.2", "S3 50.4"]);
    assert_eq!(ys.len(), 3);
    ys.sort_by(f32::total_cmp);
    // Default label font size is 14 px.
    assert!(ys[1] - ys[0] >= 14.0, "ys={ys:?}");
    assert!(ys[2] - ys[1] >= 14.0, "ys={ys:?}");
}
