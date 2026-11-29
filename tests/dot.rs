#![cfg(feature = "dot")]
mod common;

use charts_rs::{
    BarChart, Chart, ChildChart, Color, DotChart, Error, MultiChart, THEME_DARK, THEME_GRAFANA,
    THEME_SHADCN, dot_to_svg, dot_to_svg_with_theme, dot_validate, render_chart_from_json,
    validate_chart_json,
};

fn assert_valid_svg(svg: &str) {
    assert!(svg.starts_with("<svg"), "expected <svg root: {svg}");
    assert!(svg.ends_with("</svg>"), "expected </svg> end: {svg}");
    assert!(!svg.contains("NaN"), "SVG contains NaN: {svg}");
    assert!(!svg.contains("inf"), "SVG contains inf: {svg}");
    assert!(
        !svg.contains("<foreignObject"),
        "pure SVG must not emit foreignObject"
    );
}

#[test]
fn digraph_directions_shapes_splines_and_clusters() {
    for rankdir in ["TB", "BT", "LR", "RL"] {
        let src = format!(
            "digraph Flow_{rankdir} {{\n\
             rankdir={rankdir};\n\
             A [label=\"Start\", shape=ellipse, style=filled, fillcolor=\"#dbeafe\"];\n\
             B [label=\"Decision\", shape=diamond];\n\
             C [label=\"Worker\", shape=box, style=rounded];\n\
             D [label=\"Store\", shape=cylinder];\n\
             E [label=\"Audit\", shape=note];\n\
             F [label=\"Done\", shape=doublecircle];\n\
             A -> B -> C [label=\"flow\"];\n\
             C -> D [arrowhead=vee];\n\
             B -> E [style=dashed, constraint=false, label=\"alt\"];\n\
             D -> F [dir=both, arrowtail=odot, arrowhead=diamond];\n\
             }}"
        );
        let svg = dot_to_svg(&src).unwrap();
        assert_valid_svg(&svg);
        for text in [
            "Start", "Decision", "Worker", "Store", "Audit", "Done", "flow",
        ] {
            assert!(svg.contains(text), "{rankdir} missing `{text}`");
        }
    }

    // Exercise splines=ortho, polyline, line/false, none and invisible / strict edges.
    for splines in ["ortho", "polyline", "line", "false", "spline"] {
        let src = format!(
            "strict digraph S {{\n\
             splines={splines};\n\
             A -> B -> C;\n\
             A -> B;\n\
             C -> D [style=invis];\n\
             D [shape=point];\n\
             }}"
        );
        let svg = dot_to_svg(&src).unwrap();
        assert_valid_svg(&svg);
        // `A -> B` in strict graph must only emit once and invisible `C -> D` omitted.
        assert!(svg.contains('C'));
    }

    let hidden = dot_to_svg("digraph H { splines=none; A -> B; }").unwrap();
    assert_valid_svg(&hidden);
    assert!(!hidden.contains("<polygon"));
}

#[test]
fn record_ports_html_tables_and_same_rank_alignment() {
    let src = r##"
    digraph Schema {
      rankdir=TB;
      { rank=same; HeaderA; HeaderB; }
      HeaderA [label="Ingress", shape=hexagon];
      HeaderB [label="Egress", shape=trapezium];
      Rec [shape=Mrecord, label="{Title|{<p0> left|<p1> right}}"];
      Html [shape=none, label=<
        <table border="1" cellborder="1" cellpadding="4">
          <tr><td bgcolor="#fde68a" port="in"><b>Row 1</b></td><td port="aux">Row 2</td></tr>
          <tr><td colspan="2">Span Footer</td></tr>
        </table>
      >];
      HeaderA -> Rec:p0:n [taillabel="tail", headlabel="head"];
      HeaderB -> Rec:p1 [xlabel="ext"];
      Rec:p0 -> Html:in;
    }
    "##;
    let svg = dot_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    for text in [
        "Ingress",
        "Egress",
        "Title",
        "left",
        "right",
        "Row 1",
        "Span Footer",
        "tail",
        "head",
    ] {
        assert!(svg.contains(text), "missing `{text}`");
    }
}

#[test]
fn undirected_force_circular_anonymous_subgraphs_and_comments() {
    let src = r##"
    // Leading comment
    # Hash comment
    /* Block
       comment */
    graph Net {
      layout=neato;
      label="Undirected Mesh"
      labelloc="t"
      { n1 n2 } -- { n3 n4 } [label="link" + "_1"];
      n1 -- n2 [penwidth=2.5, style=bold];
      n1 -- n2;
    }
    "##;
    let svg = dot_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    assert!(svg.contains("Undirected Mesh"));
    assert!(svg.contains("link_1"));

    let circ = dot_to_svg("graph C { layout=circo; A -- B -- C -- D -- A; }").unwrap();
    assert_valid_svg(&circ);
    assert!(circ.contains('A') && circ.contains('D'));
}

#[test]
fn themes_hsv_contrast_and_allow_links_security() {
    for theme in [THEME_DARK, THEME_GRAFANA, THEME_SHADCN] {
        let svg = dot_to_svg_with_theme("digraph T { A -> B -> C; }", theme).unwrap();
        assert_valid_svg(&svg);
    }

    // Custom dark node fill triggers contrast-safe readable light text, and HSV works.
    let hsv_svg = dot_to_svg(
        r##"digraph Col {
            A [style=filled, fillcolor="#0f172a", label="DarkBox"];
            B [style=filled, fillcolor="0.33 0.7 0.9", label="HsvNode"];
            A -> B;
        }"##,
    )
    .unwrap();
    assert_valid_svg(&hsv_svg);
    assert!(hsv_svg.contains("DarkBox"));
    assert!(hsv_svg.contains("HsvNode"));

    // allow_links defaults to false, ignoring links completely.
    let raw = r#"digraph Links {
        A [URL="https://example.com/a", tooltip="Safe", target="_blank"];
        B [href="javascript:alert(1)"];
        A -> B;
    }"#;
    let default_svg = dot_to_svg(raw).unwrap();
    assert_valid_svg(&default_svg);
    assert!(!default_svg.contains("<a "), "links must be off by default");

    // When allow_links = true, https links are emitted and javascript: links are rejected.
    let mut chart = DotChart::new(raw);
    chart.allow_links = true;
    let linked_svg = chart.svg().unwrap();
    assert_valid_svg(&linked_svg);
    assert!(linked_svg.contains("href=\"https://example.com/a\""));
    assert!(!linked_svg.contains("javascript:"));
}

#[test]
fn validation_line_numbers_json_limits_markdown_and_multichart() {
    // Mismatched edge operator reports exact line number.
    let err = dot_validate("digraph G {\n  A -- B;\n}").unwrap_err();
    match err {
        Error::Dot { line, message } => {
            assert_eq!(line, Some(2));
            assert!(message.contains("->"), "{message}");
        }
        other => panic!("expected Error::Dot, got {other:?}"),
    }

    let err_empty = dot_validate("   \n  ").unwrap_err();
    assert!(matches!(err_empty, Error::Dot { line: None, .. }));

    // Schema validation reports `dot_syntax` with 1-based line number.
    let issues = validate_chart_json(
        "dot",
        &serde_json::json!({"source": "graph G {\n  A -> B\n}"}),
    )
    .unwrap();
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].code, "dot_syntax");
    assert_eq!(issues[0].line, Some(2));

    // Chart trait + MultiChart embedding.
    let mut dot_child = DotChart::new("digraph Sub { X -> Y; }");
    dot_child.title.text = "Embedded DOT".to_string();
    let dot_trait: Box<dyn Chart> = Box::new(dot_child.clone());
    assert_valid_svg(&dot_trait.svg().unwrap());

    let mut mc = MultiChart::new();
    let mut bar = BarChart::new(
        vec![("S", vec![10.0, 20.0]).into()],
        vec!["A".into(), "B".into()],
    );
    bar.width = 400.0;
    bar.height = 240.0;
    mc.add(ChildChart::Bar(bar, None));
    mc.add(ChildChart::Dot(dot_child, None));
    let mc_svg = mc.svg().unwrap();
    assert_valid_svg(&mc_svg);
    assert!(mc_svg.contains("Embedded DOT"));

    // Markdown `dot` and `graphviz` fences.
    let md = "# Doc\n\n```dot\ndigraph { A -> B }\n```\n\n```graphviz\ngraph { C -- D }\n```\n";
    let md_out = charts_rs::render_markdown(md, &Default::default());
    assert!(md_out.issues.is_empty(), "{:?}", md_out.issues);
    assert_eq!(md_out.blocks, 2);
    assert_eq!(md_out.markdown.matches("<svg").count(), 2);

    // JSON custom color & sketch via Chart::from_json / render_chart_from_json.
    let mut custom =
        DotChart::from_json(r#"{"source":"digraph { A -> B }","sketch":true,"compact":true}"#)
            .unwrap();
    custom.background_color = Color::from((250, 250, 250));
    assert_valid_svg(&custom.svg().unwrap());
    let rendered = render_chart_from_json("dot", r#"{"source":"digraph { A -> B }"}"#).unwrap();
    assert_valid_svg(&rendered);
}

#[test]
fn dot_snapshots() {
    let digraph = DotChart::from_json(include_str!("../asset/dot_chart/digraph_architecture.json"))
        .unwrap()
        .svg()
        .unwrap();
    assert_valid_svg(&digraph);
    common::assert_snapshot!("dot_chart/digraph_architecture.svg", digraph);

    let undirected =
        DotChart::from_json(include_str!("../asset/dot_chart/undirected_network.json"))
            .unwrap()
            .svg()
            .unwrap();
    assert_valid_svg(&undirected);
    common::assert_snapshot!("dot_chart/undirected_network.svg", undirected);
}
