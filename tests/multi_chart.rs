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
