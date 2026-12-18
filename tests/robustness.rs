//! Regression tests for edge cases that used to panic, emit invalid SVG
//! (`NaN`/`inf`/negative sizes) or silently draw the wrong thing.
mod common;

use charts_rs::{
    Align, BarChart, CandlestickChart, Color, GaugeChart, HistogramChart, HorizontalBarChart,
    LineChart, MarkPoint, MarkPointCategory, MultiChart, NIL_VALUE, PieChart, SankeyChart,
    ScatterChart, Series, SunburstChart, TableChart, TreemapChart,
};

fn attr(tag: &str, name: &str) -> f32 {
    common::attr_str(tag, name)
        .map(|s| s.parse().unwrap())
        .unwrap_or_else(|| {
            if name == "x" || name == "y" {
                0.0
            } else {
                panic!("missing {name} in {tag}");
            }
        })
}

/// `(x, y, width, height)` of every `<rect>` after the background.
fn rects(svg: &str) -> Vec<(f32, f32, f32, f32)> {
    svg.split("<rect")
        .skip(2)
        .map(|t| {
            (
                attr(t, "x"),
                attr(t, "y"),
                attr(t, "width"),
                attr(t, "height"),
            )
        })
        .collect()
}

fn assert_valid_numbers(svg: &str) {
    for bad in ["NaN", "inf", "width=\"-", "height=\"-", " r=\"-"] {
        assert!(!svg.contains(bad), "svg contains {bad:?}");
    }
}

const EPSILON: f32 = 0.15;

#[test]
fn bar_negative_values_hang_from_zero_line() {
    let chart = BarChart::new(
        vec![("A", vec![-7.0, 10.0, -3.0, 5.0]).into()],
        vec!["a".into(), "b".into(), "c".into(), "d".into()],
    );
    let svg = chart.svg().unwrap();
    assert_valid_numbers(&svg);
    assert!(
        common::text_contents(&svg).contains(&"0"),
        "0 must be an axis tick"
    );
    let bars = rects(&svg);
    assert_eq!(4, bars.len());
    for (i, (_, _, w, h)) in bars.iter().enumerate() {
        assert!(*w > 0.0 && *h > 0.0, "bar {i} has size {w}x{h}");
    }
    // Positive bars end where negative bars start: the zero line.
    let zero = bars[1].1 + bars[1].3;
    assert!((bars[0].1 - zero).abs() < EPSILON, "-7 starts at zero line");
    assert!((bars[2].1 - zero).abs() < EPSILON, "-3 starts at zero line");
    assert!(
        (bars[3].1 + bars[3].3 - zero).abs() < EPSILON,
        "5 ends at zero line"
    );
    assert!(bars[0].3 > bars[2].3, "-7 is taller than -3");
}

#[test]
fn bar_stacked_negative_values() {
    let mut a: Series = ("A", vec![-5.0, 3.0]).into();
    a.stack = Some("s".into());
    let mut b: Series = ("B", vec![10.0, -4.0]).into();
    b.stack = Some("s".into());
    let chart = BarChart::new(vec![a, b], vec!["a".into(), "b".into()]);
    let svg = chart.svg().unwrap();
    assert_valid_numbers(&svg);
    let bars = rects(&svg);
    assert_eq!(4, bars.len());
    assert!(bars.iter().all(|r| r.2 > 0.0 && r.3 > 0.0));
    // Column "a": -5 hangs below zero, +10 stands above it, sharing the line.
    assert!((bars[0].1 - (bars[2].1 + bars[2].3)).abs() < EPSILON);
    // Column "b": +3 above, -4 below.
    assert!(((bars[1].1 + bars[1].3) - bars[3].1).abs() < EPSILON);
}

#[test]
fn horizontal_bar_negative_values_and_unequal_series() {
    let chart = HorizontalBarChart::new(
        vec![("A", vec![-5.0, 3.0]).into()],
        vec!["a".into(), "b".into()],
    );
    let svg = chart.svg().unwrap();
    assert_valid_numbers(&svg);
    let bars = rects(&svg);
    assert_eq!(2, bars.len());
    assert!(bars.iter().all(|r| r.2 > 0.0));
    // The negative bar ends where the positive one starts.
    assert!((bars[0].0 + bars[0].2 - bars[1].0).abs() < EPSILON);

    // A shorter series keeps its bars on the rows of its own categories.
    let chart = HorizontalBarChart::new(
        vec![
            ("A", vec![1.0, 2.0, 3.0]).into(),
            ("B", vec![1.0, 2.0]).into(),
        ],
        vec!["a".into(), "b".into(), "c".into()],
    );
    let svg = chart.svg().unwrap();
    let bars = rects(&svg);
    assert_eq!(5, bars.len());
    let (a0, a1, b0) = (bars[0].1, bars[1].1, bars[3].1);
    let row = a0 - a1;
    assert!(
        b0 > a0 && b0 - a0 < row / 2.0,
        "B[0] shares the row of A[0]"
    );
}

#[test]
fn animation_easing_is_sanitized_in_every_chart() {
    let easing = r#""easing": "ease}} </style><script>alert(1)</script>""#;
    let anim = format!(r#""animation": {{"duration": 500, {easing}, "delay": 10}}"#);
    let svgs = [
        TreemapChart::from_json(&format!(
            r#"{{"series_list": [{{"name": "a", "data": [3]}}, {{"name": "b", "data": [1]}}], {anim}}}"#
        ))
        .unwrap()
        .svg()
        .unwrap(),
        SunburstChart::from_json(&format!(
            r#"{{"series_data": [{{"name": "p", "children": [{{"name": "c", "value": 3}}]}}], {anim}}}"#
        ))
        .unwrap()
        .svg()
        .unwrap(),
        SankeyChart::from_json(&format!(
            r#"{{"nodes": [{{"name": "a"}}, {{"name": "b"}}], "links": [{{"source": "a", "target": "b", "value": 3}}], {anim}}}"#
        ))
        .unwrap()
        .svg()
        .unwrap(),
    ];
    for svg in svgs {
        assert!(
            svg.contains("500ms ease both"),
            "easing falls back to the default"
        );
        assert!(!svg.contains("<script") && !svg.contains("alert(1)"));
    }
}

#[test]
fn multi_chart_json_theme_handling() {
    let child = r#"{"type": "bar", "series_list": [{"name": "A", "data": [1, 2]}], "x_axis_data": ["a", "b"]}"#;
    // Neither the top level nor the child names a theme.
    let chart = MultiChart::from_json(&format!(r#"{{"child_charts": [{child}]}}"#)).unwrap();
    chart.svg().unwrap();

    // The top-level theme is inherited by the child.
    let inherited = MultiChart::from_json(&format!(
        r#"{{"theme": "dark", "child_charts": [{child}]}}"#
    ))
    .unwrap()
    .svg()
    .unwrap();
    let explicit = MultiChart::from_json(&format!(
        r#"{{"child_charts": [{}]}}"#,
        child.replacen('{', r#"{"theme": "dark", "#, 1)
    ))
    .unwrap()
    .svg()
    .unwrap();
    assert_eq!(explicit, inherited);

    let err = match MultiChart::from_json(r#"{"child_charts": [{"type": "nope"}]}"#) {
        Err(err) => err,
        Ok(_) => panic!("an unknown child type must be rejected"),
    };
    assert!(err.to_string().contains("nope"), "{err}");
}

#[test]
fn extreme_inputs_do_not_panic() {
    // Values far beyond i32 used to overflow the tick rounding.
    let svg = BarChart::from_json(
        r#"{"series_list": [{"name": "A", "data": [1e10, 2e10]}], "x_axis_data": ["a", "b"]}"#,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert_valid_numbers(&svg);

    // A huge start index must not allocate a vector that long (JSON rejects
    // it up front; the builder API still has to cope).
    assert!(
        BarChart::from_json(
            r#"{"series_list": [{"name": "A", "data": [1], "stack": "s", "start_index": 4000000000000000000}], "x_axis_data": ["a"]}"#,
        )
        .is_err()
    );
    let mut series: Series = ("A", vec![1.0]).into();
    series.stack = Some("s".into());
    series.start_index = 4_000_000_000_000_000_000;
    BarChart::new(vec![series], vec!["a".into()]).svg().unwrap();

    // No categories with `x_boundary_gap = false` used to underflow.
    let mut chart = LineChart::new(vec![("A", Vec::<f32>::new()).into()], vec![]);
    chart.x_axis.boundary_gap = Some(false);
    assert_valid_numbers(&chart.svg().unwrap());

    // A single point without boundary gap divided by zero.
    let mut chart = LineChart::new(vec![("A", vec![3.0]).into()], vec!["a".into()]);
    chart.x_axis.boundary_gap = Some(false);
    assert_valid_numbers(&chart.svg().unwrap());

    // An empty row palette used to divide by zero.
    TableChart::from_json(r#"{"data": [["h"], ["r"]], "body_background_colors": []}"#)
        .unwrap()
        .svg()
        .unwrap();
}

#[test]
fn a_chart_without_room_for_a_plot_does_not_panic() {
    // Margins that leave nothing of the chart, on one side or between two,
    // and a chart smaller than its axes: the plot had a negative size, which
    // the bars, the lines and the axis labels were then fitted into.
    let series = r#""x_axis_data": ["a", "b"], "series_list": [{"name": "s", "data": [1, -2]}]"#;
    let candles = r#""x_axis_data": ["a"], "series_list": [{"name": "k", "data": [1, 3, 0, 4]}]"#;
    let values = r#""series_list": [{"name": "s", "data": [1, 2, 2, 3]}]"#;
    for options in [
        r#""margin": {"bottom": 380}"#,
        r#""margin": {"top": 200, "bottom": 200}"#,
        r#""margin": {"left": 590}"#,
        r#""margin": {"left": 300, "right": 300}"#,
        r#""margin": {"left": 5000, "top": 5000, "right": 5000, "bottom": 5000}"#,
        r#""margin": 1e30"#,
        r#""width": 20, "height": 20"#,
        r#""width": 1, "height": 1, "title_text": "T", "legend_position": "bottom""#,
    ] {
        macro_rules! draw {
            ($chart:ty, $data:expr) => {{
                let json = format!("{{{}, {options}}}", $data);
                let svg = <$chart>::from_json(&json).unwrap().svg().unwrap();
                assert_valid_numbers(&svg);
            }};
        }
        draw!(BarChart, series);
        draw!(LineChart, series);
        draw!(HorizontalBarChart, series);
        draw!(CandlestickChart, candles);
        draw!(HistogramChart, values);
    }
}

#[test]
fn non_finite_values_are_treated_as_missing() {
    let svg = PieChart::new(vec![
        ("A", vec![10.0]).into(),
        Series::new_nullable("B".into(), vec![None]),
    ])
    .svg()
    .unwrap();
    assert_valid_numbers(&svg);

    let svg = CandlestickChart::new(
        vec![("A", vec![1.0, NIL_VALUE, 0.5, 2.0, 1.0, 1.5, 0.5, 2.0]).into()],
        vec!["a".into(), "b".into()],
    )
    .svg()
    .unwrap();
    assert_valid_numbers(&svg);

    let svg = LineChart::new(
        vec![("A", vec![f32::NAN, f32::INFINITY, 2.0, 3.0]).into()],
        vec!["a".into(), "b".into(), "c".into(), "d".into()],
    )
    .svg()
    .unwrap();
    assert_valid_numbers(&svg);
}

#[test]
fn mark_point_skips_missing_points() {
    let mut series: Series = ("A", vec![NIL_VALUE, 11.0, 47.0, 23.0]).into();
    series.mark_points = vec![MarkPoint {
        category: MarkPointCategory::Max,
    }];
    let chart = LineChart::new(
        vec![series],
        vec!["a".into(), "b".into(), "c".into(), "d".into()],
    );
    let svg = chart.svg().unwrap();
    let texts = common::text_contents(&svg);
    assert!(texts.contains(&"47"), "max marker shows 47");
    assert!(!texts.contains(&"23"), "23 is not the max");
}

#[test]
fn bar_hidden_y_axis_keeps_right_axis_scale() {
    let mut b: Series = ("B", vec![100.0, 200.0]).into();
    b.y_axis_index = 1;
    let mut chart = BarChart::new(
        vec![("A", vec![1.0, 2.0]).into(), b],
        vec!["a".into(), "b".into()],
    );
    chart.y_axis_configs.push(chart.y_axis_configs[0].clone());
    chart.y_axis_hidden = true;
    let svg = chart.svg().unwrap();
    let bars = rects(&svg);
    assert_eq!(4, bars.len());
    assert!(
        bars.iter().all(|r| r.3 > 0.0),
        "every bar has a height: {bars:?}"
    );
}

#[test]
fn table_sub_title_uses_its_own_alignment() {
    let mut chart = TableChart::new(vec![vec!["h".into()], vec!["r".into()]]);
    chart.title.text = "Title".into();
    chart.sub_title.text = "Sub".into();
    chart.sub_title.align = Align::Right;
    let right = chart.svg().unwrap();
    chart.sub_title.align = Align::Center;
    let center = chart.svg().unwrap();
    assert_ne!(right, center);
}

#[test]
fn gauge_label_shows_out_of_range_value() {
    let svg = GaugeChart::from_json(
        r#"{"min": 0, "max": 100, "series_list": [{"name": "Speed", "data": [250]}]}"#,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert!(
        common::text_contents(&svg).contains(&"250"),
        "label keeps the raw value"
    );
}

#[test]
fn json_colors_are_validated() {
    // A bad color is an error rather than a silently transparent title.
    assert!(BarChart::from_json(r#"{"title_font_color": "red"}"#).is_err());
    assert!(BarChart::from_json(r##"{"series_colors": ["#f00", 5]}"##).is_err());
    // `null` entries keep their position (and the default color).
    let chart = BarChart::from_json(
        r##"{
            "series_colors": ["#f00", null, "#0f0"],
            "series_list": [{"name": "A", "data": [1, 2, 3], "colors": ["#f00", null, "#0f0"]}],
            "x_axis_data": ["a", "b", "c"]
        }"##,
    )
    .unwrap();
    assert_eq!(3, chart.series.colors.len());
    assert_eq!(Color::from("#0f0"), chart.series.colors[2]);
    assert_eq!(
        Some(vec![
            Some(Color::from("#f00")),
            None,
            Some(Color::from("#0f0"))
        ]),
        chart.series_list[0].colors
    );
}

#[test]
fn log_axis_without_values_does_not_panic() {
    // A log axis has no ticks without values: nothing may ask for the first.
    let empty = r#"{"x_axis_data": [], "series_list": [{"name": "A", "data": []}],
        "y_axis_configs": [{"axis_scale": "log"}]}"#;
    let none = r#"{"y_axis_configs": [{"axis_scale": "log"}]}"#;
    for json in [empty, none] {
        let svgs = [
            BarChart::from_json(json).unwrap().svg(),
            LineChart::from_json(json).unwrap().svg(),
            HorizontalBarChart::from_json(json).unwrap().svg(),
            charts_rs::ScatterChart::from_json(json).unwrap().svg(),
            charts_rs::BoxPlotChart::from_json(json).unwrap().svg(),
            CandlestickChart::from_json(json).unwrap().svg(),
            charts_rs::HistogramChart::from_json(json).unwrap().svg(),
            charts_rs::PolarBarChart::from_json(json).unwrap().svg(),
            charts_rs::WaterfallChart::from_json(json).unwrap().svg(),
        ];
        for svg in svgs.into_iter().flatten() {
            assert_valid_numbers(&svg);
        }
    }
}

#[test]
fn log_axis_grid_lines_follow_labels() {
    // One exact power, four decades (fewer than `split_number`), and seven
    // (more, so the labels skip every other power): a point on a labelled
    // power is on a grid line.
    for (data, labels) in [
        (vec![100.0], 2),
        (vec![1.0, 10.0, 100.0, 1000.0, 10000.0], 5),
        (vec![1.0, 100.0, 1e4, 1e6, 1e7], 5),
    ] {
        let mut chart = LineChart::new(
            vec![("A", data.clone()).into()],
            (0..data.len()).map(|i| i.to_string()).collect(),
        );
        chart.legend.show = Some(false);
        chart.y_axis_configs[0].scale = charts_rs::AxisScale::Log(10.0);
        let svg = chart.svg().unwrap();
        let grid: Vec<f32> = common::lines(&svg)
            .into_iter()
            .filter(|(x1, y1, x2, y2)| y1 == y2 && x2 - x1 > 100.0)
            .map(|(_, y, _, _)| y)
            .collect();
        // One line per label: the grid lines and the x axis line under them.
        assert_eq!(labels, grid.len(), "{data:?}: {grid:?}");
        let points: Vec<f32> = svg
            .split("<circle")
            .skip(1)
            .map(|t| attr(t, "cy"))
            .collect();
        // 1e7 is between the 1M and 100M labels; the others are on one.
        for (value, y) in data.iter().zip(&points) {
            if *value == 1e7 {
                continue;
            }
            assert!(
                grid.iter().any(|g| (g - y).abs() < EPSILON),
                "{value} at y={y} is not on a grid line {grid:?}"
            );
        }
    }
}

#[test]
fn log_value_x_axis_grid_lines_follow_labels() {
    let verticals = |svg: &str| -> Vec<f32> {
        common::lines(svg)
            .into_iter()
            .filter(|(x1, y1, x2, y2)| x1 == x2 && y2 - y1 > 100.0)
            .map(|(x, _, _, _)| x)
            .collect()
    };
    let on_grid = |grid: &[f32], x: f32| grid.iter().any(|g| (g - x).abs() < EPSILON);

    // Horizontal bars: the bar of 1000 ends on the grid line of the 1k label.
    let mut chart = HorizontalBarChart::new(
        vec![("A", vec![1.0, 1000.0, 10000.0]).into()],
        vec!["a".into(), "b".into(), "c".into()],
    );
    chart.legend.show = Some(false);
    chart.y_axis_configs[0].scale = charts_rs::AxisScale::Log(10.0);
    let svg = chart.svg().unwrap();
    let (x, _, w, _) = rects(&svg)[1];
    assert!(on_grid(&verticals(&svg), x + w), "{:?}", verticals(&svg));

    // Scatter: the point at x = 10 is on the grid line of the 10 label.
    let mut chart = ScatterChart::new(vec![("A", vec![1.0, 1.0, 10.0, 5.0, 10000.0, 9.0]).into()]);
    chart.legend.show = Some(false);
    chart.x_axis_config.scale = charts_rs::AxisScale::Log(10.0);
    let svg = chart.svg().unwrap();
    let cx = svg
        .split("<circle")
        .find(|t| t.contains("data-x=\"10\""))
        .map(|t| attr(t, "cx"))
        .unwrap();
    assert!(on_grid(&verticals(&svg), cx), "{:?}", verticals(&svg));

    // Single exact-power scatter point: one interval gives one vertical grid
    // line at the right edge (1k) and the y-axis line at the left (100).
    let mut chart = ScatterChart::new(vec![("A", vec![100.0, 100.0]).into()]);
    chart.legend.show = Some(false);
    chart.x_axis_config.scale = charts_rs::AxisScale::Log(10.0);
    let svg = chart.svg().unwrap();
    let v = verticals(&svg);
    assert_eq!(2, v.len(), "{v:?}");
    let cx = svg
        .split("<circle")
        .find(|t| t.contains("data-x=\"100\""))
        .map(|t| attr(t, "cx"))
        .unwrap();
    assert!(on_grid(&v, cx), "{cx} not on {v:?}");
}

#[test]
fn all_core_charts_survive_empty_zero_negative_single_extreme_and_tiny_inputs() {
    use charts_rs::{
        AxisScale, BoxPlotChart, BoxPlotSeries, BoxPlotStyle, Bullet, BulletChart, CalendarChart,
        ChildChart, ChordChart, ChordLink, ChordNode, FlowLine, FunnelChart, GanttChart, GanttTask,
        GraphChart, GraphLink, GraphNode, HeatmapChart, LinesChart, MapChart, MapRegion,
        ParallelChart, PolarBarChart, RadarChart, RadarIndicator, SankeyLink, SankeyNode,
        ScatterChart, StatChart, StatItem, SunburstData, SunburstLayout, ThemeRiverChart,
        TimelineChart, TimelinePeriod, TreeChart, TreeData, VennChart, VennData, WaterfallChart,
        WaterfallData, WordCloudChart, WordCloudItem,
    };

    let tiny = |base: &mut charts_rs::ChartBase| {
        base.width = 12.0;
        base.height = 12.0;
    };

    // Exercise all 32 core chart constructors + MultiChart under degenerate, extreme, and tiny inputs.
    let stress_svgs: Vec<(&str, Vec<String>)> = vec![
        (
            "bar",
            vec![
                BarChart::new(vec![], vec![]).svg().unwrap(),
                BarChart::new(vec![("S", vec![0.0]).into()], vec!["a".into()])
                    .svg()
                    .unwrap(),
                {
                    let mut c = BarChart::new(
                        vec![
                            ("Neg", vec![-f32::MAX, f32::NAN, f32::INFINITY, NIL_VALUE]).into(),
                            ("Pos", vec![f32::MAX, -1e-38, 0.0]).into(),
                        ],
                        vec!["a".into(), "b".into(), "c".into(), "d".into()],
                    );
                    c.y_axis_configs[0].inverse = true;
                    tiny(&mut c);
                    c.svg().unwrap()
                },
            ],
        ),
        (
            "horizontal_bar",
            vec![HorizontalBarChart::new(vec![], vec![]).svg().unwrap(), {
                let mut c = HorizontalBarChart::new(
                    vec![
                        ("A", vec![-5.0, 0.0, f32::NAN, f32::MAX]).into(),
                        ("B", vec![f32::MAX, NIL_VALUE]).into(),
                    ],
                    vec!["x".into(), "y".into()],
                );
                c.y_axis_configs[0].inverse = true;
                tiny(&mut c);
                c.svg().unwrap()
            }],
        ),
        (
            "line",
            vec![LineChart::new(vec![], vec![]).svg().unwrap(), {
                let mut c = LineChart::new(
                    vec![("S", vec![f32::NAN, -10.0, 0.0, f32::INFINITY]).into()],
                    vec!["a".into()],
                );
                c.y_axis_configs[0].inverse = true;
                tiny(&mut c);
                c.svg().unwrap()
            }],
        ),
        (
            "pie",
            vec![
                PieChart::new(vec![]).svg().unwrap(),
                PieChart::new(vec![
                    ("Zero", vec![0.0]).into(),
                    ("Neg", vec![-10.0]).into(),
                ])
                .svg()
                .unwrap(),
                {
                    let mut c = PieChart::new(vec![
                        ("Missing", vec![f32::NAN]).into(),
                        ("Overflow", vec![f32::INFINITY]).into(),
                        ("Ok", vec![5.0]).into(),
                    ]);
                    c.start_angle = f32::NAN;
                    c.radius = f32::NAN;
                    tiny(&mut c);
                    c.svg().unwrap()
                },
            ],
        ),
        (
            "radar",
            vec![
                {
                    assert!(RadarChart::new(vec![], vec![]).svg().is_err());
                    assert!(
                        RadarChart::new(
                            vec![("S", vec![-5.0]).into()],
                            vec![RadarIndicator {
                                name: "Single".into(),
                                min: 10.0,
                                max: 10.0,
                            }],
                        )
                        .svg()
                        .is_err()
                    );
                    RadarChart::new(
                        vec![],
                        vec![
                            RadarIndicator {
                                name: "A".into(),
                                min: 0.0,
                                max: 100.0,
                            },
                            RadarIndicator {
                                name: "B".into(),
                                min: 0.0,
                                max: 100.0,
                            },
                            RadarIndicator {
                                name: "C".into(),
                                min: 0.0,
                                max: 100.0,
                            },
                        ],
                    )
                    .svg()
                    .unwrap()
                },
                {
                    let mut c = RadarChart::new(
                        vec![("S", vec![-5.0, f32::NAN, f32::INFINITY]).into()],
                        vec![
                            RadarIndicator {
                                name: "Extreme".into(),
                                min: 10.0,
                                max: 10.0,
                            },
                            RadarIndicator {
                                name: "Flat".into(),
                                min: 0.0,
                                max: 0.0,
                            },
                            RadarIndicator {
                                name: "Normal".into(),
                                min: -10.0,
                                max: 10.0,
                            },
                        ],
                    );
                    tiny(&mut c);
                    c.svg().unwrap()
                },
            ],
        ),
        (
            "scatter",
            vec![ScatterChart::new(vec![]).svg().unwrap(), {
                let mut c = ScatterChart::new(vec![
                    ("S", vec![-f32::MAX, f32::MAX, 10.0, f32::MAX, -5.0, 2.0]).into(),
                ]);
                c.bubble = true;
                c.series_symbol_sizes = vec![f32::NAN];
                c.bubble_min_size = f32::NAN;
                tiny(&mut c);
                c.svg().unwrap()
            }],
        ),
        (
            "candlestick",
            vec![CandlestickChart::new(vec![], vec![]).svg().unwrap(), {
                let mut c = CandlestickChart::new(
                    vec![("K", vec![-5.0, -2.0, -8.0, 1.0, f32::NAN, 1.0, 0.0, 2.0]).into()],
                    vec!["d1".into(), "d2".into()],
                );
                c.y_axis_configs[0].inverse = true;
                tiny(&mut c);
                c.svg().unwrap()
            }],
        ),
        (
            "table",
            vec![
                {
                    assert!(TableChart::new(vec![]).svg().is_err());
                    assert!(TableChart::new(vec![vec![]]).svg().is_err());
                    assert!(
                        TableChart::new(vec![vec!["A".into()], vec!["1".into(), "2".into()]])
                            .svg()
                            .is_err()
                    );
                    TableChart::new(vec![vec!["Only".into()]]).svg().unwrap()
                },
                {
                    let mut c = TableChart::new(vec![vec!["H".into()], vec!["10".into()]]);
                    tiny(&mut c);
                    c.svg().unwrap()
                },
            ],
        ),
        (
            "heatmap",
            vec![
                {
                    assert!(HeatmapChart::new(vec![], vec![], vec![]).svg().is_err());
                    let mut c = HeatmapChart::new(
                        vec![(0, 5.0), (2, f32::NAN), (3, f32::INFINITY)],
                        vec!["x1".into(), "x2".into()],
                        vec!["y1".into(), "y2".into()],
                    );
                    c.background_color = Color::from("#ffff00"); // bright light yellow -> b=0 underflow regression
                    c.heatmap_series.min = 5.0;
                    c.heatmap_series.max = 5.0; // min == max regression
                    c.svg().unwrap()
                },
                {
                    let mut c =
                        HeatmapChart::new(vec![(0, -10.0)], vec!["x".into()], vec!["y".into()]);
                    c.background_color = Color::from("#0000ff"); // dark saturated blue -> b=255 overflow regression
                    c.svg().unwrap()
                },
                {
                    let mut c =
                        HeatmapChart::new(vec![(0, 1.0)], vec!["x".into()], vec!["y".into()]);
                    tiny(&mut c);
                    c.svg().unwrap()
                },
            ],
        ),
        (
            "funnel",
            vec![
                FunnelChart::new(vec![("Z", vec![0.0]).into(), ("Neg", vec![-1.0]).into()])
                    .svg()
                    .unwrap(),
                {
                    let mut c = FunnelChart::new(vec![
                        ("A", vec![100.0]).into(),
                        ("B", vec![NIL_VALUE]).into(),
                    ]);
                    tiny(&mut c);
                    c.svg().unwrap()
                },
            ],
        ),
        (
            "waterfall",
            vec![
                {
                    let c = WaterfallChart::from_json(
                        r#"{"y_axis_configs":[{"axis_inverse":true}],"x_axis_data":["Zero"],"data":[[0,true]]}"#,
                    )
                    .unwrap();
                    c.svg().unwrap()
                },
                {
                    let mut c = WaterfallChart::new(
                        vec![
                            WaterfallData {
                                value: -20.0,
                                is_total: false,
                            },
                            WaterfallData {
                                value: f32::INFINITY,
                                is_total: false,
                            },
                        ],
                        vec!["A".into(), "B".into()],
                    );
                    tiny(&mut c);
                    c.svg().unwrap()
                },
            ],
        ),
        (
            "calendar",
            vec![
                CalendarChart::new(vec![], 2024).svg().unwrap(),
                CalendarChart::new(
                    vec![
                        ("2024-01-01".into(), -f32::MAX),
                        ("2024-01-02".into(), f32::MAX),
                        ("2024-01-03".into(), f32::NAN),
                    ],
                    2024,
                )
                .svg()
                .unwrap(),
            ],
        ),
        (
            "gauge",
            vec![
                GaugeChart::new(vec![]).svg().unwrap(),
                {
                    // Many rings on tiny canvas -> negative arc_r regression
                    let mut c = GaugeChart::new(
                        (0..20)
                            .map(|i| Series::new(format!("R{i}"), vec![(i as f32) * 5.0]))
                            .collect(),
                    );
                    c.multi_ring = true;
                    tiny(&mut c);
                    c.svg().unwrap()
                },
                {
                    let mut c = GaugeChart::new(vec![("BadVal", vec![f32::NAN]).into()]);
                    c.start_angle = f32::NAN;
                    c.sweep_angle = f32::NAN;
                    c.arc_width = 500.0;
                    c.svg().unwrap()
                },
            ],
        ),
        (
            "treemap",
            vec![TreemapChart::new(vec![]).svg().unwrap(), {
                let mut c = TreemapChart::new(vec![
                    ("Zero", vec![0.0]).into(),
                    ("Neg", vec![-5.0]).into(),
                    ("Single", vec![1.0]).into(),
                ]);
                tiny(&mut c);
                c.svg().unwrap()
            }],
        ),
        (
            "box_plot",
            vec![
                BoxPlotChart::new(vec![], vec![]).svg().unwrap(),
                {
                    let mut c = BoxPlotChart::new(
                        vec![BoxPlotSeries {
                            name: "B".into(),
                            data: vec![[-10.0, -5.0, 0.0, 5.0, 10.0]],
                            index: None,
                        }],
                        vec!["A".into()],
                    );
                    c.box_style = BoxPlotStyle::Violin;
                    tiny(&mut c);
                    c.svg().unwrap()
                },
                {
                    let mut c = BoxPlotChart::new(
                        vec![BoxPlotSeries {
                            name: "B".into(),
                            data: vec![[5.0, 5.0, 5.0, 5.0, 5.0]],
                            index: None,
                        }],
                        vec!["Flat".into()],
                    );
                    c.box_style = BoxPlotStyle::Ridgeline;
                    c.svg().unwrap()
                },
            ],
        ),
        (
            "sunburst",
            vec![SunburstChart::new(vec![]).svg().unwrap(), {
                let mut c = SunburstChart::new(vec![SunburstData {
                    name: "Zero".into(),
                    value: 0.0,
                    children: vec![],
                    color: None,
                }]);
                c.layout = SunburstLayout::Icicle;
                tiny(&mut c);
                c.svg().unwrap()
            }],
        ),
        (
            "sankey",
            vec![SankeyChart::new(vec![], vec![]).svg().unwrap(), {
                let mut c = SankeyChart::new(
                    vec![SankeyNode::from("A"), SankeyNode::from("B")],
                    vec![
                        SankeyLink::from(("A", "B", f32::INFINITY)),
                        SankeyLink::from(("A", "B", 10.0)),
                        SankeyLink::from(("A", "B", -5.0)),
                    ],
                );
                tiny(&mut c);
                c.svg().unwrap()
            }],
        ),
        (
            "tree",
            vec![TreeChart::new(vec![]).svg().unwrap(), {
                let mut c = TreeChart::new(vec![TreeData {
                    name: "Single".into(),
                    value: -1.0,
                    children: vec![],
                    color: None,
                }]);
                tiny(&mut c);
                c.svg().unwrap()
            }],
        ),
        (
            "graph",
            vec![GraphChart::new(vec![], vec![]).svg().unwrap(), {
                let mut c = GraphChart::new(
                    vec![GraphNode {
                        name: "N".into(),
                        value: -3.0,
                        color: None,
                        category: None,
                    }],
                    vec![GraphLink::from(("N", "M", f32::NAN))],
                );
                tiny(&mut c);
                c.svg().unwrap()
            }],
        ),
        (
            "parallel",
            vec![
                ParallelChart::new(vec![], vec![]).svg().unwrap(),
                ParallelChart::new(
                    vec![("S", vec![f32::NAN, -10.0, f32::INFINITY]).into()],
                    vec!["D1".into(), "D2".into(), "D3".into()],
                )
                .svg()
                .unwrap(),
            ],
        ),
        (
            "theme_river",
            vec![
                ThemeRiverChart::new(vec![], vec![]).svg().unwrap(),
                ThemeRiverChart::new(
                    vec![("S", vec![-5.0, f32::INFINITY, 10.0]).into()],
                    vec!["T1".into()],
                )
                .svg()
                .unwrap(),
            ],
        ),
        (
            "histogram",
            vec![HistogramChart::new(vec![]).svg().unwrap(), {
                let mut c =
                    HistogramChart::new(vec![("Single", vec![-5.0, -5.0, f32::NAN]).into()]);
                c.y_axis_configs[0].inverse = true;
                tiny(&mut c);
                c.svg().unwrap()
            }],
        ),
        (
            "polar_bar",
            vec![PolarBarChart::new(vec![], vec![]).svg().unwrap(), {
                let mut c = PolarBarChart::new(
                    vec![("S", vec![-10.0, f32::NAN, f32::INFINITY]).into()],
                    vec!["A".into()],
                );
                c.start_angle = f32::NAN;
                tiny(&mut c);
                c.svg().unwrap()
            }],
        ),
        (
            "chord",
            vec![ChordChart::new(vec![], vec![]).svg().unwrap(), {
                let mut c = ChordChart::new(
                    vec![ChordNode::from("A"), ChordNode::from("B")],
                    vec![ChordLink::from(("A", "B", f32::NAN))],
                );
                tiny(&mut c);
                c.svg().unwrap()
            }],
        ),
        (
            "gantt",
            vec![GanttChart::new(vec![]).svg().unwrap(), {
                let mut c = GanttChart::new(vec![GanttTask::from(("M", 10.0, 10.0))]);
                tiny(&mut c);
                c.svg().unwrap()
            }],
        ),
        (
            "map",
            vec![MapChart::new(vec![], vec![]).svg().unwrap(), {
                let mut c = MapChart::new(
                    vec![MapRegion {
                        name: "R".into(),
                        polygons: vec![vec![vec![(0.0, 0.0), (1.0, 0.0), (1.0, 1.0)]]],
                    }],
                    vec![("R".into(), f32::NAN)],
                );
                tiny(&mut c);
                c.svg().unwrap()
            }],
        ),
        (
            "lines",
            vec![LinesChart::new(vec![]).svg().unwrap(), {
                let mut c = LinesChart::new(vec![FlowLine {
                    from: (0.0, 0.0),
                    to: (10.0, 5.0),
                    value: f32::NAN,
                    name: "Flow".into(),
                }]);
                c.tooltip.show = true;
                tiny(&mut c);
                c.svg().unwrap()
            }],
        ),
        (
            "bullet",
            vec![BulletChart::new(vec![]).svg().unwrap(), {
                let mut c = BulletChart::new(vec![Bullet::from(("B", -5.0, 10.0))]);
                tiny(&mut c);
                c.svg().unwrap()
            }],
        ),
        (
            "stat",
            vec![StatChart::new(vec![]).svg().unwrap(), {
                let mut c = StatChart::new(vec![StatItem::from(("KPI", f32::NAN))]);
                tiny(&mut c);
                c.svg().unwrap()
            }],
        ),
        (
            "timeline",
            vec![TimelineChart::new(vec![]).svg().unwrap(), {
                let mut c = TimelineChart::new(vec![TimelinePeriod::from(("2025", vec!["Evt"]))]);
                tiny(&mut c);
                c.svg().unwrap()
            }],
        ),
        (
            "venn",
            vec![VennChart::new(vec![]).svg().unwrap(), {
                let mut c = VennChart::new(vec![
                    VennData::new(vec!["A".into()], 0.0),
                    VennData::new(vec!["B".into()], 20.0),
                    VennData::new(vec!["A".into(), "B".into()], 0.0),
                ]);
                tiny(&mut c);
                c.svg().unwrap()
            }],
        ),
        (
            "word_cloud",
            vec![WordCloudChart::new(vec![]).svg().unwrap(), {
                let mut c = WordCloudChart::new(vec![WordCloudItem::new("Hi", 0.0)]);
                tiny(&mut c);
                c.svg().unwrap()
            }],
        ),
        (
            "multi",
            vec![MultiChart::new().svg().unwrap(), {
                let mut m = MultiChart::new();
                m.columns = 2;
                m.width = Some(24.0);
                m.add(ChildChart::Bar(
                    BarChart::new(vec![("A", vec![-1.0, 2.0]).into()], vec!["x".into()]),
                    None,
                ));
                m.svg().unwrap()
            }],
        ),
    ];

    assert_eq!(
        33,
        stress_svgs.len(),
        "cover all 32 core charts + MultiChart"
    );
    for (name, svgs) in stress_svgs {
        for (i, svg) in svgs.into_iter().enumerate() {
            assert!(svg.starts_with("<svg"), "{name}[{i}] missing <svg>");
            for bad in ["NaN", "inf", "width=\"-", "height=\"-", " r=\"-"] {
                assert!(
                    !svg.contains(bad),
                    "{name}[{i}] svg contains {bad:?}: {svg}"
                );
            }
        }
    }

    // Logarithmic axis edge cases: <= 0 values, INFINITY, f32::MAX, single point, and invalid bases.
    for scale in [
        AxisScale::Log(10.0),
        AxisScale::Log(0.0),
        AxisScale::Log(1.0),
        AxisScale::Log(-2.0),
        AxisScale::Log(f32::NAN),
        AxisScale::Log(f32::INFINITY),
    ] {
        for values in [
            vec![],
            vec![0.0, -5.0, -100.0],
            vec![100.0],
            vec![1.0, f32::MAX, f32::INFINITY, 0.0, -3.0],
        ] {
            let mut bar = BarChart::new(vec![("S", values.clone()).into()], vec!["A".into()]);
            bar.y_axis_configs[0].scale = scale.clone();
            assert_valid_numbers(&bar.svg().unwrap());

            let mut line = LineChart::new(vec![("S", values).into()], vec!["A".into()]);
            line.y_axis_configs[0].scale = scale.clone();
            assert_valid_numbers(&line.svg().unwrap());
        }
    }
}

#[test]
fn lines_chart_tooltips_preserve_default_and_emit_hover_when_enabled() {
    use charts_rs::{FlowLine, LinesChart};

    let off = LinesChart::from_json(
        r#"{"lines": [{"from": [0, 0], "to": [10, 10], "value": 4, "name": "Edge"}]}"#,
    )
    .unwrap()
    .svg()
    .unwrap();
    // Backward compatibility: arrowheads still keep `<title>` and no `.ct-tip` when tooltip_show is off.
    assert!(off.contains("<title>Edge: 4</title>"), "{off}");
    assert!(!off.contains("ct-tip") && !off.contains("ct-trigger"));

    let mut on_chart = LinesChart::new(vec![FlowLine {
        from: (0.0, 0.0),
        to: (10.0, 10.0),
        value: 4.0,
        name: "Edge".into(),
    }]);
    on_chart.tooltip.show = true;
    let on = on_chart.svg().unwrap();
    assert!(on.contains("ct-trigger"), "{on}");
    assert!(on.contains("<text") && on.contains("ct-tip"), "{on}");
    assert!(on.contains(".ct-trigger:hover+.ct-tip"), "{on}");
}

#[test]
fn inline_theme_dark_theme_and_custom_font_combine_cleanly() {
    let json = r##"{
        "theme": {"extends": "light", "series_colors": ["#0f766e", "#f59e0b"], "title_font_color": "#111827"},
        "dark_theme": {"extends": "dark", "series_colors": ["#2dd4bf", "#fbbf24"], "background_color": "#0b1120"},
        "x_axis_data": ["Jan", "Feb", "Mar"],
        "series_list": [{"name": "Revenue", "data": [10, 20, 30]}],
        "tooltip_show": true,
        "animation": true,
        "compact": true,
        "texts": [{"text": "Draft", "bottom": 4, "right": 8}]
    }"##;
    let svg = BarChart::from_json(json).unwrap().svg().unwrap();
    assert_valid_numbers(&svg);
    assert!(svg.contains("@media (prefers-color-scheme: dark)"));
    assert!(svg.contains("#0b1120") || svg.contains("#0B1120"));
    assert!(svg.contains("Draft"));
    assert!(svg.contains("ct-trigger") && svg.contains("ct-tip"));
}
