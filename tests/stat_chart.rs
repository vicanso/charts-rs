//! KPI / stat cards showing big figures, period-over-period deltas, and
//! optional sparklines.
mod common;

use charts_rs::{NIL_VALUE, StatChart, StatItem};

fn texts(svg: &str) -> Vec<String> {
    svg.split("<text")
        .skip(1)
        .map(|tag| {
            let start = tag.find('>').unwrap() + 1;
            let end = tag.find("</text>").unwrap();
            tag[start..end].trim().to_string()
        })
        .collect()
}

#[test]
fn stat_chart_basic_json() {
    let chart = StatChart::from_json(include_str!("../asset/stat_chart/basic.json")).unwrap();
    assert_eq!(4, chart.items.len());
    common::assert_snapshot!("stat_chart/basic_json.svg", chart.svg().unwrap());
}

#[test]
fn stat_chart_dark_json() {
    let dark_json = include_str!("../asset/stat_chart/basic.json").replacen(
        '{',
        "{\n  \"theme\": \"dark\",",
        1,
    );
    let chart = StatChart::from_json(&dark_json).unwrap();
    common::assert_snapshot!("stat_chart/dark_json.svg", chart.svg().unwrap());
}

#[test]
fn stat_chart_columns_wrap() {
    let items: Vec<StatItem> = vec![
        ("A", 10.0).into(),
        ("B", 20.0).into(),
        ("C", 30.0).into(),
        ("D", 40.0).into(),
    ];
    let one_row = StatChart::new(items.clone());
    let mut two_cols = StatChart::new(items);
    two_cols.columns = 2;

    assert!(two_cols.natural_height() > one_row.natural_height());
    two_cols.height = two_cols.natural_height();
    let svg = two_cols.svg().unwrap();
    assert!(svg.contains("A") && svg.contains("D"));
}

#[test]
fn stat_chart_natural_height() {
    let auto = StatChart::from_json(
        r#"{"items":[{"label":"Orders","value":120},{"label":"Revenue","value":990}]}"#,
    )
    .unwrap();
    assert_eq!(auto.height, auto.natural_height());

    let fixed = StatChart::from_json(
        r#"{"height":260,"items":[{"label":"Orders","value":120},{"label":"Revenue","value":990}]}"#,
    )
    .unwrap();
    assert_eq!(fixed.height, 260.0);
}

#[test]
fn stat_chart_delta_colors_and_nil() {
    let chart = StatChart::new(vec![
        StatItem {
            label: "Up".to_string(),
            value: 100.0,
            delta: Some(5.2),
            ..Default::default()
        },
        StatItem {
            label: "Down".to_string(),
            value: 80.0,
            delta: Some(-3.1),
            ..Default::default()
        },
        StatItem::from(("Missing", NIL_VALUE)),
    ]);
    let svg = chart.svg().unwrap();
    let has_color = |c: charts_rs::Color| {
        let full = c.hex();
        if svg.contains(&full) {
            return true;
        }
        let b = full.as_bytes();
        b.len() == 7
            && b[1] == b[2]
            && b[3] == b[4]
            && b[5] == b[6]
            && svg.contains(&format!(
                "#{}{}{}",
                b[1] as char, b[3] as char, b[5] as char
            ))
    };
    assert!(has_color(chart.up_color));
    assert!(has_color(chart.down_color));
    assert!(texts(&svg).iter().any(|t| t == "-"));
}

#[test]
fn stat_chart_tooltip() {
    let mut chart = StatChart::new(vec![StatItem {
        label: "Orders".to_string(),
        value: 3204.0,
        delta: Some(12.5),
        ..Default::default()
    }]);
    chart.tooltip.show = true;
    let svg = chart.svg().unwrap();
    assert!(svg.contains("<title>"));
}

#[test]
fn stat_chart_natural_height_includes_subtitle_margin_and_large_fonts() {
    let mut chart = StatChart::new(vec![StatItem {
        label: "Monthly Recurring Revenue".to_string(),
        value: 48200.0,
        delta: Some(12.5),
        ..Default::default()
    }]);
    chart.title.text = "KPI Summary".to_string();
    chart.sub_title.text = "Q4 Actuals".to_string();
    chart.label_font_size = 24.0;
    chart.value_font_size = 52.0;

    let base_h = chart.natural_height();
    chart.sub_title.margin = Some(charts_rs::Margin {
        bottom: 30.0,
        ..Default::default()
    });
    let with_margin_h = chart.natural_height();
    assert!(
        (with_margin_h - base_h - 30.0).abs() < 0.5,
        "base={base_h}, with_margin={with_margin_h}"
    );

    chart.height = with_margin_h;
    let svg = chart.svg().unwrap();
    let delta_text = svg
        .split("<text")
        .skip(1)
        .find(|part| part.contains("12.5%"))
        .expect("missing delta text");
    let head = &delta_text[..delta_text.find('>').unwrap()];
    let yi = head.find(" y=\"").unwrap() + 4;
    let y: f32 = head[yi..][..head[yi..].find('"').unwrap()].parse().unwrap();
    assert!(
        y + chart.label_font_size * 0.5 < chart.height,
        "delta baseline y={y} clipped by chart.height={}",
        chart.height
    );
}

#[test]
fn stat_chart_long_value_scales_or_ellipsizes_within_card() {
    let mut chart = StatChart::new(vec![
        StatItem {
            label: "Scaled".to_string(),
            value: 0.0,
            value_text: Some("$1,234,567,890".to_string()),
            ..Default::default()
        },
        StatItem {
            label: "With Sparkline".to_string(),
            value: 0.0,
            value_text: Some("$98,765,432".to_string()),
            sparkline: vec![10.0, 22.0, 15.0, 30.0],
            ..Default::default()
        },
        StatItem {
            label: "Ellipsized".to_string(),
            value: 0.0,
            value_text: Some("999,999,999,999,999,999.99 USD EXTRA LONG".to_string()),
            ..Default::default()
        },
    ]);
    chart.width = 660.0;
    chart.columns = 3;
    chart.value_font_size = 46.0;
    chart.height = chart.natural_height();
    let svg = chart.svg().unwrap();

    let mut rendered = Vec::new();
    for part in svg.split("<text").skip(1) {
        let head_end = part.find('>').unwrap();
        let close = part.find("</text>").unwrap();
        let head = &part[..head_end];
        let body = part[head_end + 1..close].trim().to_string();
        if body.contains("1,234,567,890") || body.contains("98,765,432") || body.contains("999,999")
        {
            let fs_i = head.find("font-size=\"").unwrap() + 11;
            let fs: f32 = head[fs_i..][..head[fs_i..].find('"').unwrap()]
                .parse()
                .unwrap();
            let xi = head.find(" x=\"").unwrap() + 4;
            let x: f32 = head[xi..][..head[xi..].find('"').unwrap()].parse().unwrap();
            let w = charts_rs::measure_text_width_family("Roboto", fs, &body)
                .unwrap()
                .width();
            rendered.push((x, x + w, fs, body));
        }
    }
    assert_eq!(rendered.len(), 3, "{svg}");
    assert!(rendered[0].2 < 46.0 && rendered[0].2 > 12.0, "{rendered:?}");
    assert_eq!(rendered[0].3, "$1,234,567,890", "{rendered:?}");
    assert!(rendered[1].2 < 46.0 && rendered[1].2 > 12.0, "{rendered:?}");
    assert_eq!(rendered[1].3, "$98,765,432", "{rendered:?}");
    assert_eq!(rendered[2].2, 12.0, "{rendered:?}");
    assert!(
        rendered[2].3.contains('…'),
        "expected ellipsis: {rendered:?}"
    );
    // Every value stays inside its card column instead of overflowing right.
    assert!(rendered[0].1 < 220.0, "{rendered:?}");
    assert!(rendered[1].1 < 440.0, "{rendered:?}");
    assert!(rendered[2].1 < 655.0, "{rendered:?}");
}

#[test]
fn stat_chart_grafana_theme_dark_surface_border() {
    let grafana_svg = StatChart::from_json(
        r#"{"theme":"grafana","items":[{"label":"Latency","value":42},{"label":"Errors","value":0}]}"#,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert!(
        grafana_svg.contains("stroke=\"#343741\""),
        "expected subtle dark border #343741 on grafana stat cards: {grafana_svg}"
    );
    assert!(
        !grafana_svg.contains("stroke=\"#EFEFF4\""),
        "stark light border #EFEFF4 must not appear on grafana stat cards: {grafana_svg}"
    );

    let custom_svg = StatChart::from_json(
        r##"{"theme":"grafana","card_border_color":"#abcdef","items":[{"label":"Latency","value":42}]}"##,
    )
    .unwrap()
    .svg()
    .unwrap();
    assert!(custom_svg.contains("stroke=\"#ABCDEF\""), "{custom_svg}");
}
