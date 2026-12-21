mod common;

use charts_rs::{BarChart, ChildChart, MultiChart};

#[test]
fn multi_chart() {
    let multi_chart = MultiChart::from_json(
        r###"{
        "child_charts": [
            {
            "quality": 80,
            "width": 600,
            "height": 400,
            "margin": {
                "left": 5,
                "top": 5,
                "right": 5,
                "bottom": 5
            },
            "font_family": "Roboto",
            "title_font_size": 18,
            "title_font_weight": "bold",
            "title_margin": {
                "left": 0,
                "top": 0,
                "right": 0,
                "bottom": 0
            },
            "title_align": "center",
            "title_height": 30,
            "sub_title_text": "Sub Title",
            "sub_title_font_size": 14,
            "sub_title_margin": {
                "left": 0,
                "top": 0,
                "right": 0,
                "bottom": 0
            },
            "sub_title_align": "center",
            "sub_title_height": 20,
            "legend_font_size": 14,
            "legend_align": "left",
            "legend_margin": {
                "left": 0,
                "top": 0,
                "right": 0,
                "bottom": 0
            },
            "legend_category": "normal",
            "legend_show": true,
            "x_axis_height": 30,
            "x_axis_font_size": 14,
            "x_axis_name_gap": 5,
            "x_axis_name_rotate": 0,
            "x_boundary_gap": true,
            "x_axis_margin": {
                "left": 0,
                "top": 0,
                "right": 0,
                "bottom": 0
            },
            "type": "bar",
            "title_text": "Bar Chart",
            "x_axis_data": [
                "Mon",
                "Tue",
                "Wed",
                "Thu",
                "Fri",
                "Sat",
                "Sun"
            ],
            "series_list": [
                {
                "name": "Email",
                "label_show": true,
                "data": [
                    120,
                    132,
                    101,
                    134,
                    90,
                    230,
                    210
                ]
                },
                {
                "name": "Union Ads",
                "label_show": true,
                "data": [
                    220,
                    182,
                    191,
                    234,
                    290,
                    330,
                    310
                ]
                }
            ]
            },
            {
            "quality": 80,
            "width": 600,
            "height": 400,
            "margin": {
                "left": 15,
                "top": 15,
                "right": 15,
                "bottom": 15
            },
            "font_family": "Roboto",
            "title_font_size": 18,
            "title_font_weight": "bold",
            "title_margin": {
                "left": 0,
                "top": 0,
                "right": 0,
                "bottom": 0
            },
            "title_align": "center",
            "title_height": 30,
            "sub_title_text": "Sub Title",
            "sub_title_font_size": 14,
            "sub_title_margin": {
                "left": 0,
                "top": 0,
                "right": 0,
                "bottom": 0
            },
            "sub_title_align": "center",
            "sub_title_height": 20,
            "legend_font_size": 14,
            "legend_align": "right",
            "legend_margin": {
                "left": 0,
                "top": 0,
                "right": 0,
                "bottom": 0
            },
            "legend_category": "round_rect",
            "legend_show": true,
            "x_axis_height": 30,
            "x_axis_font_size": 14,
            "x_axis_name_gap": 5,
            "x_axis_name_rotate": 0,
            "x_boundary_gap": false,
            "x_axis_margin": {
                "left": 0,
                "top": 0,
                "right": 0,
                "bottom": 0
            },
            "type": "line",
            "title_text": "Line Chart",
            "x_axis_data": [
                "Mon",
                "Tue",
                "Wed",
                "Thu",
                "Fri",
                "Sat",
                "Sun"
            ],
            "series_list": [
                {
                "name": "Email",
                "label_show": true,
                "data": [
                    120,
                    132,
                    101,
                    134,
                    90,
                    230,
                    210
                ]
                },
                {
                "name": "Union Ads",
                "label_show": true,
                "data": [
                    220,
                    182,
                    191,
                    234,
                    290,
                    330,
                    310
                ]
                }
            ]
            },
            {
            "quality": 80,
            "width": 600,
            "height": 400,
            "margin": {
                "left": 5,
                "top": 5,
                "right": 5,
                "bottom": 5
            },
            "font_family": "Roboto",
            "title_font_size": 18,
            "title_font_weight": "bold",
            "title_margin": {
                "left": 0,
                "top": 0,
                "right": 0,
                "bottom": 0
            },
            "title_align": "center",
            "title_height": 30,
            "sub_title_text": "Sub Title",
            "sub_title_font_size": 14,
            "sub_title_margin": {
                "left": 0,
                "top": 0,
                "right": 0,
                "bottom": 0
            },
            "sub_title_align": "center",
            "sub_title_height": 20,
            "legend_font_size": 14,
            "legend_align": "center",
            "legend_margin": {
                "top": 50
            },
            "legend_category": "normal",
            "legend_show": true,
            "x_axis_height": 30,
            "x_axis_font_size": 14,
            "x_axis_name_gap": 5,
            "x_axis_name_rotate": 0,
            "x_boundary_gap": true,
            "x_axis_margin": {
                "left": 0,
                "top": 0,
                "right": 0,
                "bottom": 0
            },
            "type": "pie",
            "title_text": "Nightingale Chart",
            "series_list": [
                {
                "name": "rose 1",
                "data": [
                    40
                ]
                },
                {
                "name": "rose 2",
                "data": [
                    38
                ]
                },
                {
                "name": "rose 3",
                "data": [
                    32
                ]
                },
                {
                "name": "rose 4",
                "data": [
                    30
                ]
                },
                {
                "name": "rose 5",
                "data": [
                    28
                ]
                },
                {
                "name": "rose 6",
                "data": [
                    26
                ]
                },
                {
                "name": "rose 7",
                "data": [
                    22
                ]
                },
                {
                "name": "rose 8",
                "data": [
                    18
                ]
                }
            ]
            }
        ],
        "theme": "grafana"
        }"###,
    )
    .unwrap();

    common::assert_snapshot!("multi_chart/basic_json.svg", multi_chart.svg().unwrap());
}

fn child_svgs(svg: &str) -> Vec<(f32, f32, f32, f32)> {
    fn attr(tag: &str, name: &str) -> f32 {
        let key = format!(" {name}=\"");
        let start = tag.find(&key).map(|i| i + key.len()).unwrap();
        let end = start + tag[start..].find('"').unwrap();
        tag[start..end].parse().unwrap()
    }
    svg.split("<svg")
        .skip(2)
        .map(|part| {
            let tag = part.split('>').next().unwrap();
            (
                attr(tag, "x"),
                attr(tag, "y"),
                attr(tag, "width"),
                attr(tag, "height"),
            )
        })
        .collect()
}

#[test]
fn multi_chart_grid_json() {
    let multi_chart =
        MultiChart::from_json(include_str!("../asset/multi_chart/grid.json")).unwrap();
    let svg = multi_chart.svg().unwrap();
    let boxes = child_svgs(&svg);
    assert_eq!(4, boxes.len(), "expected 4 child svgs");
    let cell_w = (900.0 - 20.0 - 12.0) / 2.0;
    // line (row 0, col_span 2)
    assert_eq!(10.0, boxes[0].0);
    assert_eq!(10.0, boxes[0].1);
    assert_eq!(880.0, boxes[0].2);
    // pie (row 1, col 0) and bar (row 1, col 1)
    assert_eq!(10.0, boxes[1].0);
    assert_eq!(10.0 + cell_w + 12.0, boxes[2].0);
    assert_eq!(boxes[1].1, boxes[2].1);
    // table (row 2, col_span 2)
    assert_eq!(10.0, boxes[3].0);
    assert_eq!(880.0, boxes[3].2);

    common::assert_snapshot!("multi_chart/grid_json.svg", svg);
}

#[test]
fn multi_chart_grid_row_span() {
    let make_bar = |height: f32| {
        let mut c = BarChart::new(
            vec![("S", vec![10.0, 20.0]).into()],
            vec!["A".into(), "B".into()],
        );
        c.height = height;
        c
    };
    let mut multi = MultiChart::new();
    multi.columns = 2;
    multi.width = Some(600.0);
    multi.add_with_span(ChildChart::Bar(make_bar(300.0), None), 1, 2);
    multi.add_with_span(ChildChart::Bar(make_bar(120.0), None), 1, 1);
    multi.add_with_span(ChildChart::Bar(make_bar(120.0), None), 1, 1);

    let svg = multi.svg().unwrap();
    let boxes = child_svgs(&svg);
    assert_eq!(3, boxes.len());
    // A is in col 0, B and C are both in col 1 with C below B.
    assert!(boxes[1].0 > boxes[0].0);
    assert_eq!(boxes[1].0, boxes[2].0);
    assert!(boxes[2].1 > boxes[1].1);
}

#[test]
fn multi_chart_grid_keeps_explicit_positions() {
    let make_bar = || {
        let mut c = BarChart::new(
            vec![("S", vec![10.0, 20.0]).into()],
            vec!["A".into(), "B".into()],
        );
        c.height = 180.0;
        c
    };
    let mut multi = MultiChart::new();
    multi.columns = 2;
    multi.width = Some(600.0);
    multi.add(ChildChart::Bar(make_bar(), None));
    multi.add(ChildChart::Bar(make_bar(), Some((42.0, 77.0))));
    multi.add(ChildChart::Bar(make_bar(), None));

    let svg = multi.svg().unwrap();
    let boxes = child_svgs(&svg);
    assert_eq!(3, boxes.len());
    // The explicit child keeps its exact (x, y) and does not occupy a grid cell.
    assert_eq!((42.0, 77.0), (boxes[1].0, boxes[1].1));
    assert_eq!(boxes[0].1, boxes[2].1);
    assert!(boxes[2].0 > boxes[0].0);
}

#[test]
fn multi_chart_grid_recomputes_narrowed_timeline_height() {
    let make_long_timeline = || {
        let mut tl = charts_rs::TimelineChart::new(vec![
            (
                "Q1",
                vec![
                    "Ship multi-region failover across all production clusters before the end of quarter",
                    "Complete SOC2 Type II external security audit and publish compliance report",
                ],
            )
                .into(),
            (
                "Q2",
                vec!["Roll out zero-downtime schema migration pipeline across shards"],
            )
                .into(),
        ]);
        tl.event_max_lines = 4;
        tl
    };

    let auto_tl = make_long_timeline();
    let wide_h = auto_tl.natural_height();
    let mut expected_narrow = make_long_timeline();
    expected_narrow.width = 280.0;
    let narrow_h = expected_narrow.natural_height();
    assert!(
        narrow_h > wide_h,
        "expected narrowed width to wrap taller: wide={wide_h}, narrow={narrow_h}"
    );

    let mut custom_tl = make_long_timeline();
    custom_tl.height = 175.0;

    let mut multi = MultiChart::new();
    multi.width = Some(600.0);
    multi.columns = 2;
    multi.row_gap = Some(20.0);
    multi.column_gap = Some(20.0);
    multi.add(ChildChart::Timeline(auto_tl, None));
    multi.add(ChildChart::Timeline(custom_tl, None));
    multi.add(ChildChart::Bar(
        charts_rs::BarChart::new(
            vec![("S", vec![10.0, 20.0]).into()],
            vec!["A".into(), "B".into()],
        ),
        None,
    ));

    let svg = multi.svg().unwrap();
    let boxes = child_svgs(&svg);
    assert_eq!(3, boxes.len());
    assert!((boxes[0].2 - 280.0).abs() < 0.1, "{boxes:?}");
    assert!(
        (boxes[0].3 - narrow_h).abs() < 0.5,
        "expected recomputed height {narrow_h}, got {}",
        boxes[0].3
    );
    // Custom height override must be preserved instead of recomputed.
    assert!((boxes[1].3 - 175.0).abs() < 0.5, "{boxes:?}");
    // Second row must start below the tallest recomputed row 1 child + gap.
    assert!(
        boxes[2].1 >= boxes[0].1 + boxes[0].3 + 20.0 - 0.5,
        "row 2 overlapped row 1: {boxes:?}"
    );
}

#[test]
fn multi_chart_rejects_non_positive_or_non_finite_width() {
    for bad in ["0", "-10"] {
        let json = format!(r#"{{"width": {bad}, "child_charts": []}}"#);
        let err = MultiChart::from_json(&json).unwrap_err();
        assert!(
            matches!(err, charts_rs::Error::Params { .. }),
            "expected Params error for width={bad}, got {err:?}"
        );
    }

    for bad in [0.0_f32, -5.0, f32::NAN, f32::INFINITY] {
        let mut multi = MultiChart::new();
        multi.width = Some(bad);
        let err = multi.svg().unwrap_err();
        assert!(
            matches!(err, charts_rs::Error::Params { .. }),
            "expected Params error for width={bad}, got {err:?}"
        );
    }
}

#[test]
fn multi_chart_grid_dark_theme_fills_background() {
    for (theme, expected_bg) in [("dark", "#100C2A"), ("grafana", "#1F1D1D")] {
        let json = format!(
            r#"{{
                "theme": "{theme}",
                "columns": 2,
                "width": 640,
                "row_gap": 16,
                "column_gap": 16,
                "child_charts": [
                    {{"type": "stat", "items": [{{"label": "A", "value": 10}}]}},
                    {{"type": "stat", "items": [{{"label": "B", "value": 20}}]}},
                    {{"type": "bar", "x_axis_data": ["X", "Y"], "series_list": [{{"name": "S", "data": [1, 2]}}]}}
                ]
            }}"#
        );
        let svg = MultiChart::from_json(&json).unwrap().svg().unwrap();
        let prefix = &svg[..svg.find("/>").unwrap() + 2];
        assert!(
            prefix.contains(&format!("fill=\"{expected_bg}\"")),
            "expected outer theme background {expected_bg} for {theme}: {prefix}"
        );
    }

    let explicit = MultiChart::from_json(
        r##"{
            "theme": "dark",
            "background_color": "#112233",
            "columns": 2,
            "width": 640,
            "child_charts": [
                {"type": "stat", "items": [{"label": "A", "value": 10}]}
            ]
        }"##,
    )
    .unwrap()
    .svg()
    .unwrap();
    let prefix = &explicit[..explicit.find("/>").unwrap() + 2];
    assert!(prefix.contains("fill=\"#123\""), "{prefix}");
}

#[cfg(feature = "dot")]
#[test]
fn multi_chart_grid_omitted_width_measures_auto_dot_child() {
    fn root_width(svg: &str) -> f32 {
        let tag = svg.split("<svg").nth(1).unwrap().split('>').next().unwrap();
        let start = tag.find(" width=\"").unwrap() + 8;
        let end = start + tag[start..].find('"').unwrap();
        tag[start..end].parse().unwrap()
    }

    let dot_src = "digraph G {\n  rankdir=LR;\n  Client -> Gateway -> Auth -> Database;\n}";
    let expected_dot = charts_rs::DotChart::new(dot_src).svg().unwrap();
    let expected_dot_w = root_width(&expected_dot);
    assert!(
        expected_dot_w > 150.0,
        "expected auto dot width > 150, got {expected_dot_w}"
    );

    let json = r#"{
        "columns": 2,
        "column_gap": 16,
        "child_charts": [
            {
                "type": "dot",
                "source": "digraph G {\n  rankdir=LR;\n  Client -> Gateway -> Auth -> Database;\n}"
            },
            {
                "type": "dot",
                "source": "digraph B {\n  X -> Y;\n}"
            }
        ]
    }"#;
    let svg = MultiChart::from_json(json).unwrap().svg().unwrap();
    let total_w = root_width(&svg);
    let boxes = child_svgs(&svg);
    assert_eq!(2, boxes.len(), "{svg}");
    assert!(
        (boxes[0].2 - expected_dot_w).abs() < 1.0,
        "auto-sized dot child collapsed: got {}, expected {expected_dot_w}\n{svg}",
        boxes[0].2
    );
    assert!(
        total_w >= expected_dot_w * 2.0 + 16.0,
        "multi chart total width collapsed: total_w={total_w}, expected_dot_w={expected_dot_w}\n{svg}"
    );
    assert!(boxes[1].0 > boxes[0].0 + boxes[0].2, "{boxes:?}");
}

#[cfg(feature = "mermaid")]
#[test]
fn multi_chart_grid_omitted_width_measures_auto_mermaid_child() {
    fn root_width(svg: &str) -> f32 {
        let tag = svg.split("<svg").nth(1).unwrap().split('>').next().unwrap();
        let start = tag.find(" width=\"").unwrap() + 8;
        let end = start + tag[start..].find('"').unwrap();
        tag[start..end].parse().unwrap()
    }

    let mm_src = "flowchart LR\n  Client --> Gateway --> Service --> Store";
    let expected_mm = charts_rs::MermaidChart::new(mm_src).svg().unwrap();
    let expected_mm_w = root_width(&expected_mm);
    assert!(
        expected_mm_w > 150.0,
        "expected auto mermaid width > 150, got {expected_mm_w}"
    );

    let mut multi = MultiChart::new();
    multi.columns = 2;
    multi.column_gap = Some(12.0);
    multi.add_with_span(
        ChildChart::Mermaid(charts_rs::MermaidChart::new(mm_src), None),
        2,
        1,
    );
    multi.add(ChildChart::Mermaid(
        charts_rs::MermaidChart::new("flowchart TD\n  A --> B"),
        None,
    ));

    let svg = multi.svg().unwrap();
    let total_w = root_width(&svg);
    let boxes = child_svgs(&svg);
    assert_eq!(2, boxes.len(), "{svg}");
    assert!(
        (boxes[0].2 - expected_mm_w).abs() < 1.0,
        "col_span=2 auto mermaid child collapsed: got {}, expected {expected_mm_w}\n{svg}",
        boxes[0].2
    );
    assert!(
        total_w >= expected_mm_w + 19.0,
        "multi chart total width collapsed: total_w={total_w}, expected_mm_w={expected_mm_w}\n{svg}"
    );
    assert!(
        boxes[1].2 > 100.0,
        "row 2 mermaid child collapsed: {boxes:?}"
    );
}

#[cfg(all(feature = "wavedrom", feature = "svgbob"))]
#[test]
fn multi_chart_combines_wavedrom_and_svgbob_children() {
    let json = r#"{
        "columns": 2,
        "column_gap": 16,
        "child_charts": [
            {
                "type": "wavedrom",
                "source": "{\"signal\":[{\"name\":\"clk\",\"wave\":\"p....\"},{\"name\":\"data\",\"wave\":\"x.==.\",\"data\":[\"H\",\"L\"]}]}"
            },
            {
                "type": "svgbob",
                "source": "+------+     +------+\n| Host | --> | Chip |\n+------+     +------+"
            }
        ]
    }"#;
    let svg = MultiChart::from_json(json).unwrap().svg().unwrap();
    assert!(svg.starts_with("<svg"), "{svg}");
    let boxes = child_svgs(&svg);
    assert_eq!(2, boxes.len(), "{svg}");
    assert!(boxes[1].0 > boxes[0].0 + boxes[0].2, "{boxes:?}");
    assert!(svg.contains("clk") && svg.contains("Host") && svg.contains("Chip"));

    let mut multi = MultiChart::new();
    multi.columns = 2;
    multi.add(ChildChart::WaveDrom(
        charts_rs::WaveDromChart::new(r#"{"signal":[{"name":"req","wave":"01..0"}]}"#),
        None,
    ));
    multi.add(ChildChart::Svgbob(
        charts_rs::SvgbobChart::new("+---+\n| A |\n+---+"),
        None,
    ));
    let programmatic = multi.svg().unwrap();
    assert!(programmatic.contains("req") && programmatic.contains('A'));
    assert_eq!(2, child_svgs(&programmatic).len());
}

#[cfg(feature = "c4")]
#[test]
fn multi_chart_supports_c4_child() {
    let json = r#"{
        "columns": 2,
        "column_gap": 16,
        "child_charts": [
            {
                "type": "c4",
                "source": "C4Context\n  Person(user, \"Customer\")\n  System(api, \"Store API\")\n  Rel(user, api, \"Uses\")"
            },
            {
                "type": "c4",
                "source": "workspace {\n  model {\n    a = person \"Admin\"\n    b = softwareSystem \"Portal\"\n    a -> b \"Opens\"\n  }\n  views {\n    systemContext b {\n      include *\n      autoLayout lr\n    }\n  }\n}"
            }
        ]
    }"#;
    let svg = MultiChart::from_json(json).unwrap().svg().unwrap();
    assert!(svg.starts_with("<svg"), "{svg}");
    let boxes = child_svgs(&svg);
    assert_eq!(2, boxes.len(), "{svg}");
    assert!(boxes[1].0 > boxes[0].0 + boxes[0].2, "{boxes:?}");
    assert!(svg.contains("Customer") && svg.contains("Portal"));

    let mut multi = MultiChart::new();
    multi.columns = 1;
    multi.add(ChildChart::C4(
        charts_rs::C4Chart::new(
            "C4Context\n  Person(u, \"Dev\")\n  System(s, \"Repo\")\n  Rel(u, s, \"Pushes\")",
        ),
        None,
    ));
    let programmatic = multi.svg().unwrap();
    assert!(programmatic.contains("Dev") && programmatic.contains("Repo"));
    assert_eq!(1, child_svgs(&programmatic).len());
}

#[cfg(feature = "dbml")]
#[test]
fn multi_chart_supports_dbml_child() {
    let json = r#"{
        "columns": 1,
        "child_charts": [
            {
                "type": "dbml",
                "source": "Table users {\n  id int [pk]\n}\nTable posts {\n  id int [pk]\n  user_id int [ref: > users.id]\n}"
            }
        ]
    }"#;
    let svg = MultiChart::from_json(json).unwrap().svg().unwrap();
    assert!(svg.starts_with("<svg") && svg.contains("users") && svg.contains("posts"));
    assert_eq!(1, child_svgs(&svg).len());

    let mut multi = MultiChart::new();
    multi.add(ChildChart::Dbml(
        charts_rs::DbmlChart::new("Table items { id int [pk] }"),
        None,
    ));
    let programmatic = multi.svg().unwrap();
    assert!(programmatic.contains("items"));
    assert_eq!(1, child_svgs(&programmatic).len());
}

#[cfg(feature = "plantuml")]
#[test]
fn multi_chart_supports_plantuml_child() {
    let json = r#"{
        "columns": 1,
        "child_charts": [
            {
                "type": "plantuml",
                "source": "@startuml\nAlice -> Bob : Hello\n@enduml"
            }
        ]
    }"#;
    let svg = MultiChart::from_json(json).unwrap().svg().unwrap();
    assert!(svg.starts_with("<svg") && svg.contains("Alice") && svg.contains("Bob"));
    assert_eq!(1, child_svgs(&svg).len());

    let mut multi = MultiChart::new();
    multi.add(ChildChart::PlantUml(
        charts_rs::PlantUmlChart::new("@startmindmap\n* Root\n** Child\n@endmindmap"),
        None,
    ));
    let programmatic = multi.svg().unwrap();
    assert!(programmatic.contains("Root") && programmatic.contains("Child"));
    assert_eq!(1, child_svgs(&programmatic).len());
}

#[cfg(feature = "d2")]
#[test]
fn multi_chart_supports_d2_child() {
    let json = r#"{
        "columns": 2,
        "column_gap": 16,
        "child_charts": [
            {
                "type": "d2",
                "source": "direction: right\napi -> db: SQL"
            },
            {
                "type": "d2",
                "source": "web -> cache: GET"
            }
        ]
    }"#;
    let svg = MultiChart::from_json(json).unwrap().svg().unwrap();
    assert!(svg.starts_with("<svg") && svg.contains("api") && svg.contains("cache"));
    let boxes = child_svgs(&svg);
    assert_eq!(2, boxes.len(), "{svg}");
    assert!(boxes[1].0 > boxes[0].0 + boxes[0].2, "{boxes:?}");

    let mut multi = MultiChart::new();
    multi.add(ChildChart::D2(
        charts_rs::D2Chart::new("client -> server: RPC"),
        None,
    ));
    let programmatic = multi.svg().unwrap();
    assert!(programmatic.contains("client") && programmatic.contains("server"));
    assert_eq!(1, child_svgs(&programmatic).len());
}

#[cfg(feature = "mermaid")]
#[test]
fn multi_chart_sketch_parent_respects_mermaid_child_sketch_false() {
    fn nested_child_inners(svg: &str) -> Vec<&str> {
        svg.match_indices("<svg ")
            .skip(1)
            .map(|(start, _)| {
                let tail = &svg[start..];
                let open_end = tail.find('>').expect("closing >") + 1;
                let close = tail.find("</svg>").expect("</svg>");
                &tail[open_end..close]
            })
            .collect()
    }

    let baseline = MultiChart::from_json(
        r#"{
            "columns": 1,
            "child_charts": [
                {"type": "mermaid", "source": "flowchart LR\n  A --> B", "sketch": false}
            ]
        }"#,
    )
    .unwrap()
    .svg()
    .unwrap();
    let baseline_inners = nested_child_inners(&baseline);
    assert_eq!(1, baseline_inners.len(), "{baseline}");

    let multi = MultiChart::from_json(
        r#"{
            "sketch": true,
            "columns": 2,
            "child_charts": [
                {"type": "mermaid", "source": "flowchart LR\n  A --> B", "sketch": false},
                {"type": "mermaid", "source": "flowchart LR\n  A --> B"}
            ]
        }"#,
    )
    .unwrap()
    .svg()
    .unwrap();
    let inners = nested_child_inners(&multi);
    assert_eq!(2, inners.len(), "{multi}");
    assert_eq!(
        inners[0], baseline_inners[0],
        "mermaid child with explicit `\"sketch\": false` must not inherit parent sketch"
    );
    assert_ne!(
        inners[1], inners[0],
        "mermaid child without explicit sketch should inherit parent sketch"
    );
}
