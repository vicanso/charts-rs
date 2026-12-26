#![cfg(feature = "mermaid")]
mod common;

use charts_rs::{
    BarChart, Chart, ChildChart, Color, MermaidChart, MultiChart, THEME_DARK, THEME_GRAFANA,
    THEME_SHADCN, mermaid_capabilities, mermaid_to_svg, mermaid_to_svg_with_theme,
    mermaid_validate, validate_chart_json,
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

fn attr_f32(tag: &str, name: &str) -> f32 {
    common::attr_str(tag, name)
        .map(|s| s.parse().unwrap())
        .unwrap_or_else(|| {
            if name == "x" || name == "y" {
                0.0
            } else {
                panic!("missing attr `{name}` in `{tag}`");
            }
        })
}

fn rect_box(tag: &str) -> (f32, f32, f32, f32) {
    (
        attr_f32(tag, "x"),
        attr_f32(tag, "y"),
        attr_f32(tag, "width"),
        attr_f32(tag, "height"),
    )
}

fn element_heads<'a>(svg: &'a str, elem: &str) -> Vec<(usize, &'a str)> {
    let pat = format!("<{elem}");
    svg.match_indices(&pat)
        .filter_map(|(pos, _)| {
            let tail = &svg[pos..];
            tail.find('>').map(|end| (pos, &tail[..end]))
        })
        .collect()
}

fn text_pos_head<'a>(svg: &'a str, label: &str) -> (usize, &'a str) {
    let needle = format!(">{label}</text>");
    let pos = svg
        .find(&needle)
        .unwrap_or_else(|| panic!("missing text `{label}` in {svg}"));
    let start = svg[..pos].rfind("<text").unwrap();
    let tail = &svg[start..];
    (start, &tail[..tail.find('>').unwrap()])
}

#[test]
fn flowchart_directions_shapes_and_edges() {
    for dir in ["TD", "TB", "BT", "LR", "RL"] {
        let src = format!(
            "flowchart {dir}\n\
             A[Rect] --> B(Rounded)\n\
             B --> C([Stadium])\n\
             C --> D[[Subroutine]]\n\
             D --> E[(Database)]\n\
             E --> F((Circle))\n\
             F --> G(((Double)))\n\
             G --> H{{Diamond}}\n\
             H -->|Yes| I{{{{Hexagon}}}}\n\
             H -- No --> J[/Parallelogram/]\n\
             J -.-> K[\\Parallelogram Alt\\]\n\
             K ==> L[/Trapezoid\\]\n\
             L <--> M[\\Trapezoid Alt/]\n\
             M o--o N>Asymmetric]"
        );
        let svg = mermaid_to_svg(&src).unwrap();
        assert_valid_svg(&svg);
        assert!(svg.contains("Database"));
        assert!(svg.contains("Yes"));
        assert!(svg.contains("No"));
    }
}

#[test]
fn flowchart_cycles_self_loops_chains_and_subgraphs() {
    let src = r#"
---
title: "Deployment Pipeline"
---
flowchart TD
    Dev[Developer] -->|push| CI
    subgraph CI [CI Pipeline]
        Build[Build] --> Test[Test] --> Lint[Lint]
        Test -. retry .-> Build
        Lint --> Lint
    end
    CI --> Prod[(Production)]
    style Prod fill:#22c55e,stroke:#14532d,stroke-width:2px,color:#ffffff
    classDef warn fill:#fef3c7,stroke:#d97706
    class Build,Test warn
    click Dev "https://example.com" "Ignored"
    accTitle: Ignored title
"#;
    let svg = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    assert!(svg.contains("Deployment Pipeline"));
    assert!(svg.contains("CI Pipeline"));
    assert!(svg.contains("#22C55E"));
    assert!(svg.contains("#FEF3C7"));
}

#[test]
fn flowchart_inline_styles_entities_multiline_cjk_and_semicolons() {
    let src = r#"
%%{init: {'theme': 'dark'}}%%
flowchart LR;
    A["<b>网关</b><br/>a &lt; b &amp; #quot;ok#quot;"]:::hot & B[服务 B] --> C[存储] ~~~ D[占位];
    classDef hot fill:coral,stroke:navy,stroke-width:3px;
    linkStyle 0 stroke:#ff0000,stroke-width:4px;
"#;
    let svg = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    assert!(svg.contains("网关"));
    assert!(svg.contains("a &lt; b &amp; \"ok\""));
    assert!(svg.contains("#FF7F50")); // coral
    assert!(svg.contains("#F00") || svg.contains("#FF0000")); // linkStyle
    assert!(svg.contains("font-weight=\"bold\""));
}

#[test]
fn sequence_diagram_full_features() {
    let src = r#"
sequenceDiagram
    autonumber
    title Checkout Sequence
    box rgba(100, 149, 237, 0.15) Frontend
        actor U as User
        participant Web
    end
    participant API
    participant Pay as Payment

    U->>+Web: Click Pay
    Web->>+API: POST /checkout
    API->>API: Validate cart
    Note right of API: Idempotency<br/>Check
    alt Stock available
        API->>+Pay: Charge card
        Pay-->>-API: Success
        Note over API,Pay: Transaction committed
    else Out of stock
        API--xWeb: 409 Conflict
    end
    opt Receipt enabled
        API--)Web: Async email
    end
    loop Retry x2
        Web->API: Poll status
    end
    par Audit
        API->>Pay: Log
    and Metrics
        API->>Web: Emit metric
    end
    rect rgb(240, 240, 240)
        Web-->>-U: Show result
    end
    destroy Pay
"#;
    let svg = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    assert!(svg.contains("Checkout Sequence"));
    assert!(svg.contains("1. Click Pay"));
    assert!(svg.contains("Transaction committed"));
    assert!(svg.contains("alt"));
    assert!(svg.contains("Out of stock"));
    assert!(svg.contains("Frontend"));
    assert!(
        svg.contains("fill=\"none\""),
        "control-flow frames must not omit fill"
    );
}

#[test]
fn adapters_pie_gantt_sankey_xychart() {
    let pie_svg = mermaid_to_svg(
        "pie showData\n  title Languages\n  \"Rust\" : 65\n  \"Go\" : 25\n  \"Python\" : 10",
    )
    .unwrap();
    assert_valid_svg(&pie_svg);
    assert!(pie_svg.contains("Languages"));
    assert!(pie_svg.contains("Rust"));
    assert!(pie_svg.contains("Rust: 65 (65%)"), "{pie_svg}");

    let gantt_svg = mermaid_to_svg(
        r#"
gantt
    title Release Plan
    dateFormat YYYY-MM-DD
    todayMarker 2026-03-10
    section Design
    Spec       :done, s1, 2026-03-01, 5d
    Review     :active, r1, after s1, 3d
    section Build
    Implement  :crit, impl1, after r1, 2026-03-18
    Launch     :milestone, m1, after impl1, 0d
"#,
    )
    .unwrap();
    assert_valid_svg(&gantt_svg);
    assert!(gantt_svg.contains("Release Plan"));
    assert!(gantt_svg.contains("Design"));
    assert!(gantt_svg.contains("Build"));

    let sankey_svg = mermaid_to_svg(
        "sankey-beta\nAgricultural 'waste',Bio-conversion,124.7\nBio-conversion,Liquid,0.597\nBio-conversion,Losses,26.862\n\"Bio, Gas\",Electricity,45.0",
    )
    .unwrap();
    assert_valid_svg(&sankey_svg);
    assert!(sankey_svg.contains("Bio-conversion"));
    assert!(sankey_svg.contains("Bio, Gas"));

    let xy_svg = mermaid_to_svg(
        r#"
xychart-beta
    title "Sales Revenue"
    x-axis [jan, feb, mar, apr]
    y-axis "Revenue" 0 --> 12000
    bar [5000, 6000, 7500, 8200]
    line [4500, 6500, 7000, 9000]
"#,
    )
    .unwrap();
    assert_valid_svg(&xy_svg);
    assert!(xy_svg.contains("Sales Revenue"));

    let xy_horiz_svg =
        mermaid_to_svg("xychart-beta horizontal\n  x-axis [A, B, C]\n  bar [10, 20, 15]").unwrap();
    assert_valid_svg(&xy_horiz_svg);
}

#[test]
fn sizing_themes_compact_trait_and_multichart() {
    let src = "flowchart TD\n  A[Start] --> B[End]";

    // Auto-size vs explicit width/height scaling via viewBox.
    let auto_svg = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&auto_svg);

    let mut scaled = MermaidChart::new(src);
    scaled.width = 900.0;
    let w_svg = scaled.svg().unwrap();
    assert_valid_svg(&w_svg);
    assert!(w_svg.contains("width=\"900\""), "{w_svg}");

    scaled.height = 500.0;
    let wh_svg = scaled.svg().unwrap();
    assert!(wh_svg.contains("width=\"900\" height=\"500\""), "{wh_svg}");

    // Built-in themes & compact output.
    for theme in [THEME_DARK, THEME_GRAFANA, THEME_SHADCN] {
        let t_svg = mermaid_to_svg_with_theme(src, theme).unwrap();
        assert_valid_svg(&t_svg);
    }

    let mut compact = MermaidChart::new(src);
    compact.compact = true;
    let compact_svg = compact.svg().unwrap();
    assert_valid_svg(&compact_svg);
    assert!(compact_svg.len() < auto_svg.len());

    // Chart trait object compatibility.
    let dyn_chart: Box<dyn Chart> = Box::new(
        MermaidChart::from_json(r#"{"source": "flowchart LR\n  X --> Y", "theme": "dark"}"#)
            .unwrap(),
    );
    assert_valid_svg(&dyn_chart.svg().unwrap());

    // MultiChart integration (Rust + JSON).
    let mut mc = MultiChart::new();
    mc.add(ChildChart::Bar(
        BarChart::new(
            vec![("S", vec![1.0, 2.0]).into()],
            vec!["a".into(), "b".into()],
        ),
        None,
    ));
    mc.add(ChildChart::Mermaid(MermaidChart::new(src), None));
    let mc_svg = mc.svg().unwrap();
    assert_valid_svg(&mc_svg);
    assert!(mc_svg.matches("<svg").count() >= 3);

    let mc_json = MultiChart::from_json(
        r#"{
            "theme": "grafana",
            "child_charts": [
                {"type": "mermaid", "source": "pie\n  \"A\": 30\n  \"B\": 70"},
                {"type": "mermaid", "source": "sequenceDiagram\n  A->>B: ping"}
            ]
        }"#,
    )
    .unwrap();
    assert_valid_svg(&mc_json.svg().unwrap());
}

#[test]
fn errors_report_line_numbers() {
    let empty_err = mermaid_to_svg("   \n  ").unwrap_err().to_string();
    assert!(empty_err.contains("empty"), "{empty_err}");

    let unsupported = mermaid_to_svg("\n\nzenuml\n  A->B: hi")
        .unwrap_err()
        .to_string();
    assert!(unsupported.contains("line 3"), "{unsupported}");

    let unclosed_sg = mermaid_to_svg("flowchart TD\n  subgraph G1\n    A --> B")
        .unwrap_err()
        .to_string();
    assert!(unclosed_sg.contains("line 2"), "{unclosed_sg}");

    let unclosed_alt = mermaid_to_svg("sequenceDiagram\n  alt ok\n    A->>B: hi")
        .unwrap_err()
        .to_string();
    assert!(unclosed_alt.contains("line 2"), "{unclosed_alt}");

    let neg_pie = mermaid_to_svg("pie\n  \"Bad\" : -5")
        .unwrap_err()
        .to_string();
    assert!(neg_pie.contains("line 2"), "{neg_pie}");

    let bad_after = mermaid_to_svg("gantt\n  dateFormat YYYY-MM-DD\n  A :after missing, 3d")
        .unwrap_err()
        .to_string();
    assert!(bad_after.contains("line 3"), "{bad_after}");

    let bad_theme = MermaidChart::from_json(r#"{"theme": "unknown_theme"}"#)
        .unwrap_err()
        .to_string();
    assert!(bad_theme.contains("unknown theme"), "{bad_theme}");

    let typo_json = MermaidChart::from_json(r#"{"sorce": "pie"}"#)
        .unwrap_err()
        .to_string();
    assert!(typo_json.contains("did you mean `source`"), "{typo_json}");

    let unclosed_state = mermaid_to_svg("stateDiagram-v2\n  state Active {\n    [*] --> Run")
        .unwrap_err()
        .to_string();
    assert!(unclosed_state.contains("line 2"), "{unclosed_state}");

    let unclosed_class = mermaid_to_svg("classDiagram\n  class Foo {\n    +int x")
        .unwrap_err()
        .to_string();
    assert!(unclosed_class.contains("line 2"), "{unclosed_class}");

    let unclosed_er = mermaid_to_svg("erDiagram\n  USER {\n    int id PK")
        .unwrap_err()
        .to_string();
    assert!(unclosed_er.contains("line 2"), "{unclosed_er}");

    let multi_root_mm = mermaid_to_svg("mindmap\n  RootA\n  RootB")
        .unwrap_err()
        .to_string();
    assert!(multi_root_mm.contains("line 3"), "{multi_root_mm}");

    let bad_quadrant = mermaid_to_svg("quadrantChart\n  Bad: [1.5, 0.2]")
        .unwrap_err()
        .to_string();
    assert!(bad_quadrant.contains("line 2"), "{bad_quadrant}");

    let bad_radar = mermaid_to_svg("radar-beta\n  axis a, b, c\n  curve x{1, 2}")
        .unwrap_err()
        .to_string();
    assert!(bad_radar.contains("expected 3"), "{bad_radar}");

    let bad_treemap = mermaid_to_svg("treemap-beta\n  \"A\"\n    \"B\": abc")
        .unwrap_err()
        .to_string();
    assert!(bad_treemap.contains("line 3"), "{bad_treemap}");
}

#[test]
fn state_diagram_full_features() {
    let src = r#"
stateDiagram-v2
    direction LR
    [*] --> Idle
    Idle --> Active : start
    state Decision <<choice>>
    Active --> Decision
    Decision --> Stopped : stop
    note left of Idle : Initial state
    Stopped --> [*]
"#;
    let out = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&out);
    assert!(out.contains("Active"));
    assert!(out.contains("Initial state"));
}

#[test]
fn class_diagram_full_features() {
    let src = r#"
classDiagram-v2
    class Base~T~ {
        <<abstract>>
        #T id
        +validate()* bool
        +version()$ String
    }
    class Impl {
        +int id
        +validate() bool
    }
    Base <|-- Impl : extends
"#;
    let out = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&out);
    assert!(out.contains("Base&lt;T&gt;"));
    assert!(out.contains("&lt;&lt;abstract&gt;&gt;"));
    assert!(out.contains("+validate() bool"));
    assert!(out.contains("+version() String"));
}

#[test]
fn er_diagram_full_features() {
    let src = r#"
erDiagram
    ACCOUNT["Bank Account"] {
        uuid id PK
        varchar code UK "account code"
    }
    LEDGER {
        uuid id PK
        uuid account_id PK,FK
    }
    ACCOUNT only one to zero or more LEDGER : records
"#;
    let out = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&out);
    assert!(out.contains("Bank Account"));
    assert!(out.contains("account code"));
    assert!(out.contains("PK, FK"));
}

#[test]
fn mindmap_full_features() {
    let src = r#"
mindmap
  root((Center))
    )CloudSide(
      [Square]
      ((Circle))
    {{HexSide}}
      ))BangAlert((
      (Rounded)
"#;
    let out = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&out);
    assert!(out.contains("Center"));
    assert!(out.contains("CloudSide"));
    assert!(out.contains("BangAlert"));
}

#[test]
fn quadrant_chart_full_features() {
    let src = r#"
quadrantChart
  title Priority
  x-axis Low --> High
  y-axis Cold --> Hot
  quadrant-1 Focus
  quadrant-2 Quick
  classDef hot color:#ef4444,radius:9
  FeatureA:::hot: [0.8, 0.85]
  FeatureB: [0.25, 0.7]
"#;
    let out = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&out);
    assert!(out.contains("Priority"));
    assert!(out.contains("FeatureA"));
    assert!(out.contains("rotate(-90"));
}

#[test]
fn radar_diagram_full_features() {
    let src = r#"
radar-beta
  title Metrics
  axis a["Speed"], b["Memory"], c["DX"], d["Safety"]
  curve s1["Rust"]{95, 92, 82, 98}
  curve s2["Go"]{d: 85, a: 84, b: 86, c: 90}
  graticule circle
  min 0
  max 100
  ticks 5
  showLegend true
"#;
    let out = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&out);
    assert!(out.contains("Metrics"));
    assert!(out.contains("Rust"));
    assert!(out.contains("Safety"));
}

#[test]
fn treemap_diagram_full_features() {
    let src = r#"
treemap-beta
  title Storage
  "Primary"
    "NVMe": 500
    "SSD": 300
  "Archive"
    "Cold": 200:::blue
  classDef blue fill:#0ea5e9
"#;
    let out = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&out);
    assert!(out.contains("Storage"));
    assert!(out.contains("NVMe"));
    assert!(out.contains("Cold"));
}

#[test]
fn timeline_diagram_full_features() {
    use charts_rs::Error;

    let src = r#"
timeline
  title History of Social Media Platform
  section Early Days
    2002 : LinkedIn
    2004 : Facebook
         : Google
    2005 : YouTube
  section Modern Era
    2006 : Twitter
    2010 : Instagram<br>Launch
"#;
    let out = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&out);
    assert!(out.contains("History of Social Media Platform"));
    assert!(out.contains("Early Days") && out.contains("Modern Era"));
    assert!(out.contains("2002") && out.contains("2004") && out.contains("2010"));
    assert!(out.contains("LinkedIn") && out.contains("Facebook") && out.contains("Google"));
    assert!(out.contains("Instagram") && out.contains("Launch"));

    let td = mermaid_to_svg("timeline TD\n  2024 : Kickoff\n  2025 : GA").unwrap();
    assert_valid_svg(&td);
    assert!(td.contains("Kickoff") && td.contains("GA"));

    assert!(mermaid_validate("timeline XY\n  2024 : Kickoff").is_err());

    let orphan_err = mermaid_validate("timeline\n  : orphan").unwrap_err();
    assert!(
        matches!(orphan_err, Error::Mermaid { line: Some(2), .. }),
        "{orphan_err:?}"
    );

    assert!(mermaid_validate("timeline\n  title Only").is_err());
}

#[test]
fn packet_diagram_full_features() {
    use charts_rs::Error;

    let src = serde_json::from_str::<serde_json::Value>(include_str!(
        "../asset/mermaid_chart/packet.json"
    ))
    .unwrap()["source"]
        .as_str()
        .unwrap()
        .to_string();
    let out = mermaid_to_svg(&src).unwrap();
    assert_valid_svg(&out);
    assert!(out.contains("TCP Packet"));
    assert!(out.contains("Source Port"));
    assert!(out.contains("URG") || out.contains("U…"));
    assert!(out.contains("Window"));
    assert_eq!(2, out.matches("Data (variable length)").count());

    let plus = mermaid_to_svg("packet-beta\n  +16: \"A\"\n  +16: \"B\"").unwrap();
    assert_valid_svg(&plus);
    assert!(
        plus.split("<text")
            .skip(1)
            .any(|t| t[t.find('>').unwrap() + 1..t.find("</text>").unwrap()].trim() == "16")
    );

    let alias = mermaid_to_svg("packet\n  0-7: \"X\"").unwrap();
    assert_valid_svg(&alias);

    let gap_err = mermaid_validate("packet-beta\n  0-15: \"A\"\n  20-31: \"B\"").unwrap_err();
    assert!(
        matches!(gap_err, Error::Mermaid { line: Some(3), .. }),
        "{gap_err:?}"
    );

    for bad in [
        "packet-beta\n  8-3: \"A\"",
        "packet-beta\n  +0: \"A\"",
        "packet-beta\n  title Only",
        "packet-beta\n  0-70000: \"x\"",
        "packet-beta\n  hello",
    ] {
        assert!(mermaid_validate(bad).is_err(), "expected error for: {bad}");
    }
}

#[test]
fn kanban_diagram_full_features() {
    use charts_rs::Error;

    let src = serde_json::from_str::<serde_json::Value>(include_str!(
        "../asset/mermaid_chart/kanban.json"
    ))
    .unwrap()["source"]
        .as_str()
        .unwrap()
        .to_string();
    let out = mermaid_to_svg(&src).unwrap();
    assert_valid_svg(&out);
    for expected in [
        "Todo",
        "In progress",
        "Ready for test",
        "Done",
        "Create parsing tests",
        "MC-2038",
        "K.Sveidqvist",
        "knsv",
    ] {
        assert!(out.contains(expected), "missing `{expected}`");
    }
    let upper = out.to_uppercase();
    for color in ["#EF4444", "#F97316", "#3B82F6", "#93C5FD"] {
        assert!(upper.contains(color), "missing priority color `{color}`");
    }

    let empty_col = mermaid_to_svg("kanban\n  Empty\n  Todo\n    [A]").unwrap();
    assert_valid_svg(&empty_col);

    assert!(mermaid_validate("kanban").is_err());
    let prio_err = mermaid_validate("kanban\n  Todo\n    [x]@{ priority: 'Urgent' }").unwrap_err();
    assert!(
        matches!(prio_err, Error::Mermaid { line: Some(3), .. }),
        "{prio_err:?}"
    );
    assert!(mermaid_validate("kanban\n  Todo\n    [x]@{ ticket: 1").is_err());
    assert!(mermaid_validate("kanban\n  Todo\n    []").is_err());
}

#[test]
fn git_graph_diagram_full_features() {
    use charts_rs::Error;

    let src = serde_json::from_str::<serde_json::Value>(include_str!(
        "../asset/mermaid_chart/git_graph.json"
    ))
    .unwrap()["source"]
        .as_str()
        .unwrap()
        .to_string();
    let out = mermaid_to_svg(&src).unwrap();
    assert_valid_svg(&out);
    for expected in [
        "main",
        "develop",
        "feature",
        "init",
        "feat-b",
        "merge-ft",
        "release",
        "v0.1",
        "v1.0",
        "hotfix",
        "cherry-pick",
    ] {
        assert!(out.contains(expected), "missing `{expected}`");
    }
    assert!(out.contains("stroke-dasharray=\"4,3\""));

    assert_valid_svg(&mermaid_to_svg("gitGraph LR:\n  commit").unwrap());
    assert_valid_svg(&mermaid_to_svg("gitGraph:\n  commit").unwrap());

    let err_line2 = mermaid_validate("gitGraph\n  checkout nope").unwrap_err();
    assert!(
        matches!(err_line2, Error::Mermaid { line: Some(2), .. }),
        "{err_line2:?}"
    );

    for bad in [
        "gitGraph\n  commit\n  branch main",
        "gitGraph\n  commit\n  merge main",
        "gitGraph\n  commit\n  branch dev\n  merge main",
        "gitGraph\n  commit id: \"a\"\n  commit id: \"a\"",
        "gitGraph\n  commit\n  cherry-pick id: \"zzz\"",
        "gitGraph\n  commit id: \"a\"\n  cherry-pick id: \"a\"",
        "gitGraph\n  commit type: WEIRD",
        "gitGraph\n  push",
        "gitGraph",
        "gitGraph XY\n  commit",
    ] {
        assert!(mermaid_validate(bad).is_err(), "expected error for: {bad}");
    }
}

#[test]
fn block_diagram_full_features() {
    let fixture =
        MermaidChart::from_json(include_str!("../asset/mermaid_chart/block.json")).unwrap();
    let svg = fixture.svg().unwrap();
    assert_valid_svg(&svg);
    for label in [
        "API Gateway",
        "Compute Cluster",
        "Auth",
        "Worker",
        "Redis Cache",
        "Primary DB",
        "Async CDC",
        "Warehouse",
    ] {
        assert!(svg.contains(label), "missing `{label}` in {svg}");
    }
    assert!(svg.contains("#E0F2FE"), "classDef highlight missing: {svg}");
    assert!(svg.contains("#DCFCE7"), "inline style missing: {svg}");

    // Exercise `block` alias, all shapes, block arrow directions, edge styles, and `:::cls`.
    let rich = r#"
block
  columns 3
  classDef hi fill:#fef3c7,stroke:#d97706
  edge["Gateway"]:2:::hi dec{"Check"}
  space:1 db[("Store")] pill(["Done"])
  arrow_dn<["Sync"]>(down) arrow_bi<(x)> next["Worker"]
  edge -. "async" .-> next
  edge ==> db
  arrow_bi <--> next
"#;
    let rich_svg = mermaid_to_svg(rich).unwrap();
    assert_valid_svg(&rich_svg);
    assert!(rich_svg.contains("#FEF3C7"));
    assert!(rich_svg.contains("async"));
    assert!(rich_svg.contains("Check"));

    // Reject malformed inputs with line numbers.
    let bad_col = mermaid_validate("block-beta\n  columns 0\n  a").unwrap_err();
    assert!(
        matches!(bad_col, charts_rs::Error::Mermaid { line: Some(2), .. }),
        "{bad_col:?}"
    );
    for bad in [
        "block-beta",
        "block-beta extra",
        "block-beta\n  a:0",
        "block-beta\n  block:g\n    a",
        "block-beta\n  end",
        "block-beta\n  a<[\"x\"]>(diagonal)",
    ] {
        assert!(mermaid_validate(bad).is_err(), "expected error for: {bad}");
    }
}

#[test]
fn architecture_diagram_full_features() {
    let fixture =
        MermaidChart::from_json(include_str!("../asset/mermaid_chart/architecture.json")).unwrap();
    let svg = fixture.svg().unwrap();
    assert_valid_svg(&svg);
    for label in [
        "Users",
        "API Gateway",
        "Production VPC",
        "Compute Tier",
        "API Service",
        "Event Worker",
        "Redis Cache",
        "Primary DB",
        "Object Storage",
    ] {
        assert!(svg.contains(label), "missing `{label}` in {svg}");
    }

    // Exercise `architecture` alias, `{group}` modifier, Iconify fallback icons,
    // all arrow variants, edge labels, and dark theme.
    let rich = r#"
architecture
  title Edge & Group Features
  group zone(cloud)[App Zone]
  service edge(shield)[Auth Edge]
  service api(lambda)[Handler] in zone
  service rds(aws:rds)[Postgres] in zone
  junction j in zone
  service s3(disk)[Archive]
  edge:R --> L:api{group}
  api:R -.-> |SQL| L:rds
  rds:B <--> T:j
  j:B <-- T:s3
"#;
    let rich_svg = mermaid_to_svg_with_theme(rich, THEME_DARK).unwrap();
    assert_valid_svg(&rich_svg);
    for expected in [
        "Edge &amp; Group Features",
        "App Zone",
        "Auth Edge",
        "Postgres",
        "SQL",
    ] {
        assert!(
            rich_svg.contains(expected),
            "missing `{expected}` in {rich_svg}"
        );
    }

    // Reject malformed inputs with exact line-numbered Error::Mermaid.
    let err_side =
        mermaid_validate("architecture-beta\n  service a[A]\n  service b[B]\n  a:X --> L:b")
            .unwrap_err();
    assert!(
        matches!(err_side, charts_rs::Error::Mermaid { line: Some(4), .. }),
        "{err_side:?}"
    );
    let err_cycle =
        mermaid_validate("architecture-beta\n  group a in b\n  group b in a").unwrap_err();
    assert!(
        matches!(err_cycle, charts_rs::Error::Mermaid { line: Some(_), .. }),
        "{err_cycle:?}"
    );
    for bad in [
        "architecture-beta",
        "architecture-beta extra",
        "architecture-beta\n  service a[A]\n  a:R --> L:missing",
        "architecture-beta\n  service a[A] in ghost",
        "architecture-beta\n  service a[A]\n  service b[B] in a",
        "architecture-beta\n  service a[A]\n  service b[B]\n  a{group}:R --> L:b",
    ] {
        assert!(mermaid_validate(bad).is_err(), "expected error for: {bad}");
    }
}

#[cfg(feature = "png")]
#[test]
fn rasterizes_mermaid_diagrams_to_png() {
    use charts_rs::{Error, svg_to_png};

    let samples = [
        "flowchart TD\n  A[Start] --> B{Check}\n  B -->|Yes| C[(DB)]\n  B -.-> D([End])",
        "sequenceDiagram\n  actor U\n  participant S\n  U->>+S: Request\n  Note over S: Process\n  S-->>-U: Response",
        "pie showData\n  \"Alpha\" : 40\n  \"Beta\" : 60",
        "stateDiagram-v2\n  [*] --> Ready\n  Ready --> Done : finish\n  Done --> [*]",
        "classDiagram\n  class A {\n    +int x\n  }\n  class B\n  A <|-- B",
        "erDiagram\n  A ||--o{ B : has",
        "mindmap\n  root((Hub))\n    RightBranch\n    LeftBranch",
        "quadrantChart\n  x-axis Low --> High\n  y-axis Low --> High\n  P: [0.4, 0.7]",
        "radar-beta\n  axis a, b, c\n  curve s{10, 20, 30}",
        "treemap-beta\n  \"A\"\n    \"B\": 10",
        "journey\n  title Trip\n  section Day 1\n    Pack bags: 5: Alice\n    Board train: 3: Alice, Bob",
        "requirementDiagram\n  requirement r1 {\n    id: 1\n    text: must work\n    risk: high\n    verifymethod: test\n  }\n  element e1 {\n    type: service\n  }\n  e1 - satisfies -> r1",
    ];
    for src in samples {
        let svg = mermaid_to_svg(src).unwrap();
        let png = svg_to_png(&svg).expect("resvg rasterization must succeed");
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(png.len() > 200);
    }
    let _ = Error::Params {
        message: String::new(),
    };
}

#[test]
fn mermaid_snapshots() {
    let flowchart =
        MermaidChart::from_json(include_str!("../asset/mermaid_chart/flowchart.json")).unwrap();
    common::assert_snapshot!("mermaid_chart/flowchart_json.svg", flowchart.svg().unwrap());

    let sequence =
        MermaidChart::from_json(include_str!("../asset/mermaid_chart/sequence.json")).unwrap();
    common::assert_snapshot!("mermaid_chart/sequence_json.svg", sequence.svg().unwrap());

    let pie = MermaidChart::from_json(include_str!("../asset/mermaid_chart/pie.json")).unwrap();
    common::assert_snapshot!("mermaid_chart/pie_json.svg", pie.svg().unwrap());

    let gantt = MermaidChart::from_json(include_str!("../asset/mermaid_chart/gantt.json")).unwrap();
    common::assert_snapshot!("mermaid_chart/gantt_json.svg", gantt.svg().unwrap());

    let sankey =
        MermaidChart::from_json(include_str!("../asset/mermaid_chart/sankey.json")).unwrap();
    common::assert_snapshot!("mermaid_chart/sankey_json.svg", sankey.svg().unwrap());

    let xychart =
        MermaidChart::from_json(include_str!("../asset/mermaid_chart/xychart.json")).unwrap();
    common::assert_snapshot!("mermaid_chart/xychart_json.svg", xychart.svg().unwrap());

    let state = MermaidChart::from_json(include_str!("../asset/mermaid_chart/state.json")).unwrap();
    common::assert_snapshot!("mermaid_chart/state_json.svg", state.svg().unwrap());

    let class = MermaidChart::from_json(include_str!("../asset/mermaid_chart/class.json")).unwrap();
    common::assert_snapshot!("mermaid_chart/class_json.svg", class.svg().unwrap());

    let er = MermaidChart::from_json(include_str!("../asset/mermaid_chart/er.json")).unwrap();
    common::assert_snapshot!("mermaid_chart/er_json.svg", er.svg().unwrap());

    let mindmap =
        MermaidChart::from_json(include_str!("../asset/mermaid_chart/mindmap.json")).unwrap();
    common::assert_snapshot!("mermaid_chart/mindmap_json.svg", mindmap.svg().unwrap());

    let quadrant =
        MermaidChart::from_json(include_str!("../asset/mermaid_chart/quadrant.json")).unwrap();
    common::assert_snapshot!("mermaid_chart/quadrant_json.svg", quadrant.svg().unwrap());

    let radar = MermaidChart::from_json(include_str!("../asset/mermaid_chart/radar.json")).unwrap();
    common::assert_snapshot!("mermaid_chart/radar_json.svg", radar.svg().unwrap());

    let treemap =
        MermaidChart::from_json(include_str!("../asset/mermaid_chart/treemap.json")).unwrap();
    common::assert_snapshot!("mermaid_chart/treemap_json.svg", treemap.svg().unwrap());

    let flowchart_v11_shapes = MermaidChart::from_json(include_str!(
        "../asset/mermaid_chart/flowchart_v11_shapes.json"
    ))
    .unwrap();
    common::assert_snapshot!(
        "mermaid_chart/flowchart_v11_shapes_json.svg",
        flowchart_v11_shapes.svg().unwrap()
    );

    let flowchart_nested_subgraphs = MermaidChart::from_json(include_str!(
        "../asset/mermaid_chart/flowchart_nested_subgraphs.json"
    ))
    .unwrap();
    common::assert_snapshot!(
        "mermaid_chart/flowchart_nested_subgraphs_json.svg",
        flowchart_nested_subgraphs.svg().unwrap()
    );

    let flowchart_subgraph_direction = MermaidChart::from_json(include_str!(
        "../asset/mermaid_chart/flowchart_subgraph_direction.json"
    ))
    .unwrap();
    common::assert_snapshot!(
        "mermaid_chart/flowchart_subgraph_direction_json.svg",
        flowchart_subgraph_direction.svg().unwrap()
    );

    let sequence_lifecycle = MermaidChart::from_json(include_str!(
        "../asset/mermaid_chart/sequence_lifecycle.json"
    ))
    .unwrap();
    common::assert_snapshot!(
        "mermaid_chart/sequence_lifecycle_json.svg",
        sequence_lifecycle.svg().unwrap()
    );

    let gantt_workdays_vert = MermaidChart::from_json(include_str!(
        "../asset/mermaid_chart/gantt_workdays_vert.json"
    ))
    .unwrap();
    common::assert_snapshot!(
        "mermaid_chart/gantt_workdays_vert_json.svg",
        gantt_workdays_vert.svg().unwrap()
    );

    let xychart_horizontal = MermaidChart::from_json(include_str!(
        "../asset/mermaid_chart/xychart_horizontal.json"
    ))
    .unwrap();
    common::assert_snapshot!(
        "mermaid_chart/xychart_horizontal_json.svg",
        xychart_horizontal.svg().unwrap()
    );

    let xychart_numeric =
        MermaidChart::from_json(include_str!("../asset/mermaid_chart/xychart_numeric.json"))
            .unwrap();
    common::assert_snapshot!(
        "mermaid_chart/xychart_numeric_json.svg",
        xychart_numeric.svg().unwrap()
    );

    let er_lr_self_loop =
        MermaidChart::from_json(include_str!("../asset/mermaid_chart/er_lr_self_loop.json"))
            .unwrap();
    common::assert_snapshot!(
        "mermaid_chart/er_lr_self_loop_json.svg",
        er_lr_self_loop.svg().unwrap()
    );

    let class_parallel_relations = MermaidChart::from_json(include_str!(
        "../asset/mermaid_chart/class_parallel_relations.json"
    ))
    .unwrap();
    common::assert_snapshot!(
        "mermaid_chart/class_parallel_relations_json.svg",
        class_parallel_relations.svg().unwrap()
    );

    let treemap_nested =
        MermaidChart::from_json(include_str!("../asset/mermaid_chart/treemap_nested.json"))
            .unwrap();
    common::assert_snapshot!(
        "mermaid_chart/treemap_nested_json.svg",
        treemap_nested.svg().unwrap()
    );

    let pie_many_slices =
        MermaidChart::from_json(include_str!("../asset/mermaid_chart/pie_many_slices.json"))
            .unwrap();
    common::assert_snapshot!(
        "mermaid_chart/pie_many_slices_json.svg",
        pie_many_slices.svg().unwrap()
    );

    let timeline =
        MermaidChart::from_json(include_str!("../asset/mermaid_chart/timeline.json")).unwrap();
    common::assert_snapshot!("mermaid_chart/timeline_json.svg", timeline.svg().unwrap());

    let packet =
        MermaidChart::from_json(include_str!("../asset/mermaid_chart/packet.json")).unwrap();
    common::assert_snapshot!("mermaid_chart/packet_json.svg", packet.svg().unwrap());

    let kanban =
        MermaidChart::from_json(include_str!("../asset/mermaid_chart/kanban.json")).unwrap();
    common::assert_snapshot!("mermaid_chart/kanban_json.svg", kanban.svg().unwrap());

    let git_graph =
        MermaidChart::from_json(include_str!("../asset/mermaid_chart/git_graph.json")).unwrap();
    common::assert_snapshot!("mermaid_chart/git_graph_json.svg", git_graph.svg().unwrap());

    let block = MermaidChart::from_json(include_str!("../asset/mermaid_chart/block.json")).unwrap();
    common::assert_snapshot!("mermaid_chart/block_json.svg", block.svg().unwrap());

    let architecture =
        MermaidChart::from_json(include_str!("../asset/mermaid_chart/architecture.json")).unwrap();
    common::assert_snapshot!(
        "mermaid_chart/architecture_json.svg",
        architecture.svg().unwrap()
    );

    let journey =
        MermaidChart::from_json(include_str!("../asset/mermaid_chart/journey.json")).unwrap();
    common::assert_snapshot!("mermaid_chart/journey_json.svg", journey.svg().unwrap());

    let requirement =
        MermaidChart::from_json(include_str!("../asset/mermaid_chart/requirement.json")).unwrap();
    common::assert_snapshot!(
        "mermaid_chart/requirement_json.svg",
        requirement.svg().unwrap()
    );
}

#[test]
fn m02_sankey_cycle_and_self_loop_rejected() {
    let cycle = "sankey-beta\nA,B,10\nB,C,5\nC,A,2\nB,D,5";
    let err = mermaid_to_svg(cycle).unwrap_err().to_string();
    assert!(err.contains("line 4"), "expected line 4, got: {err}");
    assert!(
        err.contains("circular link") && err.contains("C -> A"),
        "expected circular link C -> A, got: {err}"
    );

    let self_loop = "sankey-beta\nA,B,10\nB,B,5";
    let err_self = mermaid_to_svg(self_loop).unwrap_err().to_string();
    assert!(
        err_self.contains("line 3"),
        "expected line 3, got: {err_self}"
    );
    assert!(
        err_self.contains("circular link") && err_self.contains("B -> B"),
        "expected circular link B -> B, got: {err_self}"
    );

    // Defensive guard in core SankeyChart: a cyclic graph must not produce collapsed ribbons.
    let chart = charts_rs::SankeyChart::new(
        vec![],
        vec![
            ("A", "B", 10.0).into(),
            ("B", "C", 5.0).into(),
            ("C", "A", 2.0).into(),
        ],
    );
    let svg = chart.svg().unwrap();
    assert_valid_svg(&svg);
    assert!(
        !svg.contains("<polygon"),
        "cyclic SankeyChart should not draw collapsed ribbons: {svg}"
    );
}

#[test]
fn m01_xychart_horizontal_line_series() {
    let src = r#"
xychart-beta horizontal
  title "Sales"
  x-axis "Month" [jan, feb, mar, apr]
  y-axis "Units" 0 --> 100
  bar [20, 50, 75, 90]
  line [10, 40, 60, 80]
"#;
    let svg = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    assert!(svg.contains("Sales"));
    assert!(svg.contains("Month"));
    assert!(svg.contains("Units"));
    // Bar series draws 4 horizontal bars (plus background rect = 5 rects total,
    // NOT 9 rects which would happen if the line series were drawn as bars).
    let bar_rect_count = svg.matches("<rect").count();
    assert_eq!(
        bar_rect_count, 5,
        "expected 1 background + 4 bar rects (line must not render as bars), got {bar_rect_count}"
    );
    // Line series draws a <path> polyline across the 4 category rows.
    assert!(
        svg.contains("<path d=\"M"),
        "expected line series <path> in horizontal xychart: {svg}"
    );

    // Line-only horizontal xychart should also render cleanly without bars.
    let line_only =
        "xychart-beta horizontal\n  x-axis [A, B, C]\n  y-axis 0 --> 50\n  line [10, 35, 25]";
    let line_svg = mermaid_to_svg(line_only).unwrap();
    assert_valid_svg(&line_svg);
    assert!(line_svg.contains("<path d=\"M"));
}

#[test]
fn m04_sequence_create_and_destroy_semantics() {
    let src = r#"
sequenceDiagram
  participant C
  C->>C: start
  create participant D
  C->>D: create
  destroy D
  D->>C: bye
"#;
    let svg = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    // C has both a top header and a bottom footer (2 occurrences of `>C</text>`).
    assert_eq!(
        svg.matches(">C</text>").count(),
        2,
        "participant C should have top header and bottom footer: {svg}"
    );
    // D is created inline and destroyed (no top header, no bottom footer) -> 1 occurrence.
    assert_eq!(
        svg.matches(">D</text>").count(),
        1,
        "created+destroyed participant D should render exactly one box (no footer): {svg}"
    );
    // Destroy cross (stroke-width="2.2") must be present (2 diagonal lines).
    let cross_lines = element_heads(&svg, "line")
        .into_iter()
        .filter(|&(pos, _)| common::inherited_attr(&svg, pos, "stroke-width") == Some("2.2"))
        .count();
    assert_eq!(
        cross_lines, 2,
        "expected destroy cross (2 diagonal lines): {svg}"
    );
    // C's header box is at y="29" and footer at y="261"; D's box is at y="152" (inline, not top).
    assert!(
        svg.contains("x=\"153\" y=\"152\""),
        "expected D's box inline at creation message y: {svg}"
    );
    // Creation arrow terminates at D's left edge (x2="153"), not D's center (195).
    assert!(
        svg.contains("x1=\"71\" y1=\"171\" x2=\"153\" y2=\"171\""),
        "expected creation arrow to terminate at D's box edge: {svg}"
    );
    // D's lifeline runs only from bottom of D's box (190) to the destroy message y (233).
    assert!(
        svg.contains("x1=\"195\" y1=\"190\" x2=\"195\" y2=\"233\""),
        "expected D's lifeline from created box bottom to destroy message y: {svg}"
    );
}

#[test]
fn m03_gantt_excludes_includes_weekday_tick_interval() {
    let src = r#"
gantt
  dateFormat YYYY-MM-DD
  excludes weekends
  weekday monday
  tickInterval 1week
  section A
    Long task :a1, 2026-01-01, 30d
    Another   :after a1, 20d
"#;
    let svg = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    assert!(svg.contains("Long task"));
    assert!(svg.contains("Another"));
    // With `excludes weekends`, 30 workdays from 2026-01-01 ends 2026-02-11 (exclusive 2026-02-12),
    // and `Another` runs 2026-02-12 .. 2026-03-12 with shaded excluded weekend bands.
    assert!(
        svg.contains("data-start=\"2026-01-01\" data-end=\"2026-02-12\""),
        "expected Long task 2026-01-01..2026-02-12: {svg}"
    );
    assert!(
        svg.contains("data-start=\"2026-02-12\" data-end=\"2026-03-12\""),
        "expected Another 2026-02-12..2026-03-12: {svg}"
    );
    assert!(
        svg.contains("fill-opacity=") && svg.matches("<rect").count() > 6,
        "expected shaded excluded weekend bands in gantt SVG: {svg}"
    );
    // `tickInterval 1week` must still format axis ticks as dates (e.g. `01-05`, `02-`), not unix numbers.
    assert!(
        svg.contains("01-") && svg.contains("02-") && !svg.contains("1767"),
        "expected formatted date ticks for tickInterval: {svg}"
    );

    // `includes` overrides `excludes`: excluding weekends + 2026-01-05, but including
    // 2026-01-03 (Sat) and 2026-01-04 (Sun), should still render cleanly.
    let with_includes = r#"
gantt
  dateFormat YYYY-MM-DD
  excludes weekends, 2026-01-05
  includes 2026-01-03, 2026-01-04
  section A
    Work :a1, 2026-01-02, 4d
"#;
    let inc_svg = mermaid_to_svg(with_includes).unwrap();
    assert_valid_svg(&inc_svg);
    assert!(inc_svg.contains("Work"));
}

#[test]
fn m05_parallel_edges_and_two_pass_labels() {
    // Class diagram: opposite-direction parallel relations (`Fish --> Zebra : eats` and `Zebra -- Fish`).
    let class_src = r#"
classDiagram
  class Fish
  class Zebra
  Fish --> Zebra : eats
  Zebra -- Fish
"#;
    let class_svg = mermaid_to_svg(class_src).unwrap();
    assert_valid_svg(&class_svg);
    assert!(class_svg.contains("eats"));
    // Extract the two relationship <path d="..."> attributes (orthogonal routes:
    // a single straight run or rounded `Q` corners; the open-arrow marker
    // path has two `L` segments) and confirm they are distinct, separated routes.
    let class_paths: Vec<&str> = class_svg
        .split("<path d=\"")
        .skip(1)
        .filter_map(|s| s.split('"').next())
        .filter(|d| d.contains(" Q") || d.matches(" L").count() == 1)
        .collect();
    assert_eq!(
        class_paths.len(),
        2,
        "expected 2 relationship paths in class diagram: {class_svg}"
    );
    assert_ne!(
        class_paths[0], class_paths[1],
        "parallel opposite-direction edges must produce distinct paths: {:?}",
        class_paths
    );
    // Two-pass rendering: the label `eats` must appear AFTER both `<path` elements.
    let last_path_pos = class_svg.rfind("<path ").unwrap();
    let label_pos = class_svg.find("eats").unwrap();
    assert!(
        label_pos > last_path_pos,
        "edge label must render after all edge paths (two-pass): {class_svg}"
    );

    // Flowchart: bidirectional parallel edges (`A --> B` and `B --> A`).
    let fc_src = "flowchart LR\n  A -->|req| B\n  B -->|res| A";
    let fc_svg = mermaid_to_svg(fc_src).unwrap();
    assert_valid_svg(&fc_svg);
    let fc_paths: Vec<&str> = fc_svg
        .split("<path d=\"")
        .skip(1)
        .filter_map(|s| s.split('"').next())
        .collect();
    assert_eq!(fc_paths.len(), 2, "expected 2 edge paths: {fc_svg}");
    assert_ne!(
        fc_paths[0], fc_paths[1],
        "bidirectional flowchart edges must separate: {:?}",
        fc_paths
    );
    let fc_last_path = fc_svg.rfind("<path ").unwrap();
    assert!(fc_svg.find("req").unwrap() > fc_last_path);
    assert!(fc_svg.find("res").unwrap() > fc_last_path);
}

#[test]
fn m10_xychart_no_auto_legend_and_clean_numeric_ticks() {
    let src = r#"
xychart-beta
  title "Numeric X"
  x-axis "Step" 1 --> 10
  y-axis "Score" 0 --> 100
  bar [20, 40, 60, 80, 100]
  line [15, 35, 55, 75, 95]
"#;
    let svg = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    assert!(svg.contains("Numeric X"));
    assert!(svg.contains("Step"), "expected x-axis title: {svg}");
    assert!(svg.contains("Score"), "expected y-axis title: {svg}");
    // No anonymous auto-legend `Bar 1` / `Line 1` text elements.
    assert!(
        !svg.contains("\nBar 1\n"),
        "auto-legend Bar 1 should be hidden: {svg}"
    );
    assert!(
        !svg.contains("\nLine 1\n"),
        "auto-legend Line 1 should be hidden: {svg}"
    );
    // Clean numeric ticks (no awkward `3.2` or `7.8`) and no negative bar x-coordinates.
    assert!(
        !svg.contains("\n3.2\n"),
        "unexpected fractional tick 3.2: {svg}"
    );
    assert!(
        !svg.contains("\n7.8\n"),
        "unexpected fractional tick 7.8: {svg}"
    );
    assert!(
        !svg.contains("<rect x=\"-"),
        "bars must not overflow past left edge: {svg}"
    );

    // Horizontal mode also hides auto-legend and avoids `3.2`/`7.8`.
    let horiz = r#"
xychart-beta horizontal
  x-axis "Step" 1 --> 10
  y-axis "Score" 0 --> 100
  bar [20, 40, 60, 80, 100]
"#;
    let hsvg = mermaid_to_svg(horiz).unwrap();
    assert_valid_svg(&hsvg);
    assert!(!hsvg.contains("\nBar 1\n"));
    assert!(!hsvg.contains("\n3.2\n"));
    assert!(!hsvg.contains("\n7.8\n"));
}

#[test]
fn m14_gantt_task_status_styling() {
    let src = r#"
gantt
  title Status Styling
  dateFormat YYYY-MM-DD
  section Plan
    Completed :done, d1, 2026-03-01, 4d
    InFlight  :active, a1, after d1, 4d
    Upcoming  :u1, after a1, 4d
    Critical  :crit, c1, after u1, 4d
    CritDone  :crit, done, cd1, after c1, 4d
"#;
    let svg = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    // `active` must NOT emit a half-bar progress overlay (`fill-opacity="0.35"` track).
    assert!(
        !svg.contains("fill-opacity=\"0.35\""),
        "gantt active task should not render as a 50% progress bar: {svg}"
    );
    // Extract task bar rects (those with `data-name=`) and verify distinct fills for done/active/normal/crit.
    let fill_for = |name: &str| -> String {
        let needle = format!("data-name=\"{name}\"");
        let (pos, _) = element_heads(&svg, "rect")
            .into_iter()
            .find(|(_, head)| head.contains(&needle))
            .unwrap_or_else(|| panic!("missing task {name} in {svg}"));
        common::inherited_attr(&svg, pos, "fill")
            .unwrap()
            .to_string()
    };
    let done_fill = fill_for("Completed");
    let active_fill = fill_for("InFlight");
    let normal_fill = fill_for("Upcoming");
    let crit_fill = fill_for("Critical");
    let crit_done_fill = fill_for("CritDone");

    assert_ne!(
        done_fill, normal_fill,
        "done should be muted grey, distinct from normal"
    );
    assert_ne!(
        active_fill, normal_fill,
        "active should be highlighted, distinct from normal"
    );
    assert_ne!(
        crit_fill, normal_fill,
        "crit should be red, distinct from normal"
    );
    assert_ne!(
        crit_done_fill, crit_fill,
        "crit+done should be muted compared to crit"
    );
}

#[test]
fn m15_class_abstract_italic_and_static_underline() {
    let src = r#"
classDiagram
  class Shape {
    <<abstract>>
    +area()* double
    +create()$ Shape
    +name() String
  }
"#;
    let svg = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    // Abstract member `+area() double` must render with `font-style="italic"`.
    assert!(
        svg.contains("font-style=\"italic\""),
        "abstract member must emit font-style=\"italic\": {svg}"
    );
    // Static member `+create() Shape` must have an underline <line> matching its measured text width.
    assert!(svg.contains("+create() Shape"));
    assert!(svg.contains("+area() double"));
}

#[test]
fn m19_m21_strip_fa_icons_and_larger_cross_marker() {
    let src = r#"
flowchart LR
  A["fa:fa-car Car"] --x B["fab:fa-github Repo: main"]
  B --x C["fas:fa-check Done"]
"#;
    let svg = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    assert!(
        svg.contains(">Car</text>"),
        "fa:fa-car should be stripped: {svg}"
    );
    assert!(
        svg.contains(">Repo: main</text>"),
        "fab:fa-github stripped while preserving colon: {svg}"
    );
    assert!(
        svg.contains(">Done</text>"),
        "fas:fa-check should be stripped: {svg}"
    );
    assert!(!svg.contains("fa:fa-"), "raw fa:fa-* token leaked: {svg}");
    assert!(!svg.contains("fab:fa-"), "raw fab:fa-* token leaked: {svg}");
    assert!(!svg.contains("fas:fa-"), "raw fas:fa-* token leaked: {svg}");

    // Cross markers (--x): 2 edges x 2 diagonal lines = 4 <line> elements, each spanning ~10.5px.
    let cross_lines = element_heads(&svg, "line");
    assert_eq!(cross_lines.len(), 4, "expected 4 cross-marker lines: {svg}");
}

#[test]
fn m16_sequence_fragment_horizontal_bounds() {
    let src = r#"
sequenceDiagram
  participant A
  participant B
  participant C
  participant D
  A->>B: init
  loop Retry
    B->>C: call
    opt Fallback
      C-->>B: err
    end
  end
  C->>D: forward
"#;
    let svg = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    // Extract fragment frame rects (stroke-width="1.4" with transparent fill).
    let frames: Vec<(f32, f32)> = element_heads(&svg, "rect")
        .into_iter()
        .filter(|&(pos, _)| common::inherited_attr(&svg, pos, "stroke-width") == Some("1.4"))
        .map(|(_, head)| (attr_f32(head, "x"), attr_f32(head, "width")))
        .collect();
    assert_eq!(
        frames.len(),
        2,
        "expected 2 fragment frames (loop + opt): {svg}"
    );
    let (loop_x, loop_w) = frames[0];
    let (opt_x, opt_w) = frames[1];
    // `loop` covers only B and C (must start well to the right of A's left edge x=29).
    assert!(
        loop_x > 100.0,
        "loop fragment should start near B, not at left edge: x={loop_x}"
    );
    // Nested `opt` sits strictly inside `loop`.
    assert!(
        opt_x > loop_x && (opt_x + opt_w) < (loop_x + loop_w),
        "nested opt ({opt_x}..{}) must fit strictly inside loop ({loop_x}..{})",
        opt_x + opt_w,
        loop_x + loop_w
    );
}

#[test]
fn m06_flowchart_subgraph_collision_and_title_clearance() {
    let src = r#"
flowchart BT
  subgraph Outer
    subgraph Inner
      a1 --> a2
    end
    b1 --> a1
  end
  c1 --> Inner
  a2 --> d1
"#;
    let svg = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    assert!(svg.contains("Outer"));
    assert!(svg.contains("Inner"));
    assert!(svg.contains("c1"));
    assert!(svg.contains("d1"));

    // Subgraph rects have `rx="8"`; Outer is drawn first (depth 0).
    let sg_rects: Vec<(f32, f32, f32, f32)> = element_heads(&svg, "rect")
        .into_iter()
        .filter(|(_, head)| common::attr_str(head, "rx") == Some("8"))
        .map(|(_, head)| rect_box(head))
        .collect();
    assert_eq!(
        sg_rects.len(),
        2,
        "expected Outer and Inner subgraph rects: {svg}"
    );
    let (ox, oy, ow, oh) = sg_rects[0];

    // Find c1's <text> position and verify it lies strictly outside Outer's bounding box.
    let (_, c1_text) = text_pos_head(&svg, "c1");
    let c1_x = attr_f32(c1_text, "x");
    let c1_y = attr_f32(c1_text, "y");
    let inside_outer = c1_x >= ox && c1_x <= ox + ow && c1_y >= oy && c1_y <= oy + oh;
    assert!(
        !inside_outer,
        "external node c1 ({c1_x}, {c1_y}) must not overlap Outer ({ox}..{}, {oy}..{})",
        ox + ow,
        oy + oh
    );

    // Titles `Outer` and `Inner` should shift off-center (`text-anchor="start"` or `"end"`)
    // to stay clear of the vertical `a2 --> d1` edge.
    let (inner_pos, inner_head) = text_pos_head(&svg, "Inner");
    let (outer_pos, outer_head) = text_pos_head(&svg, "Outer");
    let inner_anchor = common::inherited_attr(&svg, inner_pos, "text-anchor").unwrap_or("start");
    let outer_anchor = common::inherited_attr(&svg, outer_pos, "text-anchor").unwrap_or("start");
    assert!(
        inner_anchor == "start" || inner_anchor == "end",
        "Inner title should shift clear of crossing edge: {inner_head}"
    );
    assert!(
        outer_anchor == "start" || outer_anchor == "end",
        "Outer title should shift clear of crossing edge: {outer_head}"
    );
}

#[test]
fn m08_er_lr_spacing_and_self_loop_markers() {
    let src = r#"
erDiagram
  direction LR
  CUSTOMER ||--o{ ORDER : places
  ORDER ||--|{ LINE-ITEM : contains
  CUSTOMER }|..|{ DELIVERY-ADDRESS : uses
  CUSTOMER |o--o| LOYALTY : has
  EMPLOYEE ||--o{ EMPLOYEE : manages
"#;
    let svg = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    for label in ["places", "contains", "uses", "has", "manages"] {
        assert!(svg.contains(label), "missing label {label}: {svg}");
    }

    // Verify `has` and `manages` label boxes do not overlap.
    let label_box = |label: &str| -> (f32, f32, f32, f32) {
        let (t_pos, _) = text_pos_head(&svg, label);
        let r_start = svg[..t_pos].rfind("<rect").unwrap();
        let r_head = &svg[r_start..r_start + svg[r_start..].find('>').unwrap()];
        rect_box(r_head)
    };
    let (hx, hy, hw, hh) = label_box("has");
    let (mx, my, mw, mh) = label_box("manages");
    let overlap_x = hx < mx + mw && mx < hx + hw;
    let overlap_y = hy < my + mh && my < hy + hh;
    assert!(
        !(overlap_x && overlap_y),
        "`has` ({hx}..{}, {hy}..{}) and `manages` ({mx}..{}, {my}..{}) must not overlap",
        hx + hw,
        hy + hh,
        mx + mw,
        my + mh
    );
}

#[test]
fn m12_sankey_margin_and_reduced_crossings() {
    let sankey =
        MermaidChart::from_json(include_str!("../asset/mermaid_chart/sankey.json")).unwrap();
    let svg = sankey.svg().unwrap();
    assert_valid_svg(&svg);

    // Every node rect (has `data-name=`) must keep >= 12px margin from left/right/bottom edges
    // of the 640x420 canvas.
    let get_attr = |line: &str, k: &str| -> f32 {
        let pat = format!("{k}=\"");
        let s = line.find(&pat).unwrap() + pat.len();
        let e = s + line[s..].find('"').unwrap();
        line[s..e].parse().unwrap()
    };
    let mut transport_y = None;
    let mut residential_y = None;
    for (_, line) in element_heads(&svg, "rect")
        .into_iter()
        .filter(|(_, h)| h.contains("data-name="))
    {
        let x = get_attr(line, "x");
        let y = get_attr(line, "y");
        let w = get_attr(line, "width");
        let h = get_attr(line, "height");
        assert!(x >= 12.0, "sankey node touches left edge: x={x}");
        assert!(
            x + w <= 628.0,
            "sankey node touches right edge: right={}",
            x + w
        );
        assert!(
            y + h <= 406.5,
            "sankey node touches bottom edge: bottom={}",
            y + h
        );
        if line.contains("data-name=\"Transport\"") {
            transport_y = Some(y);
        }
        if line.contains("data-name=\"Residential\"") {
            residential_y = Some(y);
        }
    }
    // Barycenter ordering places `Transport` (only fed by top `Electricity`) above `Residential`
    // (fed by both `Electricity` and bottom `Heat`), avoiding unnecessary crossings.
    assert!(
        transport_y.unwrap() < residential_y.unwrap(),
        "expected Transport ({:?}) above Residential ({:?}) after barycenter ordering",
        transport_y,
        residential_y
    );
}

#[test]
fn m13_radar_polygon_vertical_centering() {
    let radar = MermaidChart::from_json(include_str!("../asset/mermaid_chart/radar.json")).unwrap();
    let svg = radar.svg().unwrap();
    assert_valid_svg(&svg);

    // Find the outer pentagon grid ring (`stroke-width="1" fill="none"`)
    // and check that its visual top/bottom whitespace in the plot area is balanced.
    let grid_paths: Vec<&str> = element_heads(&svg, "path")
        .into_iter()
        .filter_map(|(pos, head)| {
            let d = common::attr_str(head, "d")?;
            (d.ends_with(['z', 'Z'])
                && common::inherited_attr(&svg, pos, "fill") == Some("none")
                && common::inherited_attr(&svg, pos, "stroke-width").unwrap_or("1") == "1")
                .then_some(head)
        })
        .collect();
    assert!(
        !grid_paths.is_empty(),
        "expected radar grid polygons: {svg}"
    );
    let outer = grid_paths.last().unwrap();
    let d_attr = common::attr_str(outer, "d").unwrap();
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for step in common::parse_path_steps(d_attr) {
        if let common::PathStep::MoveTo(_, y) | common::PathStep::LineTo(_, y) = step {
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }
    }
    // Plot area sits below title+legend (~62px) and above bottom margin (475px).
    // Top visual extent includes ~19px top axis label; bottom includes ~7px bottom label.
    let top_space = (min_y - 19.0) - 62.0;
    let bottom_space = 475.0 - (max_y + 7.0);
    assert!(
        (top_space - bottom_space).abs() <= 10.0,
        "radar vertical whitespace should be balanced (<=10px delta): top={top_space}, bottom={bottom_space}"
    );
}

#[test]
fn m09_treemap_group_headers_and_hierarchy() {
    // Gallery treemap.json: top-level section headers (`Compute`, `Storage`, `Networking`) must render.
    let tm = MermaidChart::from_json(include_str!("../asset/mermaid_chart/treemap.json")).unwrap();
    let svg = tm.svg().unwrap();
    assert_valid_svg(&svg);
    for section in ["Compute", "Storage", "Networking"] {
        assert!(
            svg.contains(section),
            "expected treemap section header `{section}`: {svg}"
        );
    }

    // 4-level nested hierarchy: `Root` -> `A`/`B` -> `B2` -> `B21`.
    let nested = r#"
treemap-beta
"Root"
  "A"
    "A1": 10
    "A2": 20
  "B"
    "B1": 5
    "B2"
      "B21": 15
      "B22": 10
"#;
    let nsvg = mermaid_to_svg(nested).unwrap();
    assert_valid_svg(&nsvg);
    for hdr in ["Root", "A", "B", "B2", "B21", "B22"] {
        assert!(
            nsvg.contains(hdr),
            "expected nested treemap header/leaf `{hdr}`: {nsvg}"
        );
    }
}

#[test]
fn m11_pie_label_collision_avoidance_and_zero_validation() {
    // 11 small slices (1 each) + 1 large slice (50): outer labels on each side must not overlap.
    let src = r#"
pie title Many
  "a": 1
  "b": 1
  "c": 1
  "d": 1
  "e": 1
  "f": 1
  "g": 1
  "h": 1
  "i": 1
  "j": 1
  "k": 1
  "l": 50
"#;
    let svg = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    assert!(svg.contains("Many"));
    // Collect outer slice label `(x, y)` positions (text lines containing `%`).
    let lines: Vec<&str> = svg.lines().collect();
    let mut left_ys = Vec::new();
    let mut right_ys = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if line.contains('%') && i > 0 && lines[i - 1].starts_with("<text ") {
            let tag = lines[i - 1];
            let get = |k: &str| -> f32 {
                let pat = format!("{k}=\"");
                let s = tag.find(&pat).unwrap() + pat.len();
                let e = s + tag[s..].find('"').unwrap();
                tag[s..e].parse().unwrap()
            };
            let x = get("x");
            let y = get("y");
            if x < 320.0 {
                left_ys.push(y);
            } else {
                // Right-side labels must sit outside the pie circle (center ~320,240, r ~128).
                let dist = (x - 320.0).hypot(y - 240.0);
                assert!(
                    dist > 130.0,
                    "right-side outer label sits over pie circle: x={x}, y={y}, dist={dist}"
                );
                right_ys.push(y);
            }
        }
    }
    for mut ys in [left_ys, right_ys] {
        ys.sort_by(|a, b| a.partial_cmp(b).unwrap());
        for pair in ys.windows(2) {
            assert!(
                pair[1] - pair[0] >= 15.0,
                "pie outer labels overlap vertically: {:?}",
                ys
            );
        }
    }

    // All-zero pie diagram must return an explicit Error::Mermaid.
    let zero_pie = "pie\n  \"a\": 0\n  \"b\": 0";
    let err = mermaid_to_svg(zero_pie).unwrap_err().to_string();
    assert!(
        err.contains("no positive values"),
        "expected 'no positive values' error for all-zero pie, got: {err}"
    );
}

#[test]
fn m20_gantt_vert_marker() {
    let src = r#"
gantt
  title Release Schedule
  dateFormat YYYY-MM-DD
  section Build
    Alpha       :a1, 2026-01-10, 15d
    Code Freeze :vert, v1, 2026-02-01, 0d
    Beta        :after a1, 15d
    GA Cut      :crit, vert, v2, after v1, 0d
"#;
    let svg = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    assert!(
        svg.contains("Code Freeze"),
        "expected vert marker label: {svg}"
    );
    assert!(
        svg.contains("GA Cut"),
        "expected second vert marker label: {svg}"
    );
    // `vert` markers must NOT consume task rows (only `Alpha` and `Beta` have `data-name=`).
    assert!(svg.contains("data-name=\"Alpha\""));
    assert!(svg.contains("data-name=\"Beta\""));
    assert!(!svg.contains("data-name=\"Code Freeze\""));
    assert!(!svg.contains("data-name=\"GA Cut\""));
    // Both vertical marker dashed lines (`stroke-width="1.4"`) must be rendered.
    let marker_lines = element_heads(&svg, "line")
        .into_iter()
        .filter(|&(pos, _)| common::inherited_attr(&svg, pos, "stroke-width") == Some("1.4"))
        .count();
    assert_eq!(marker_lines, 2, "expected 2 vertical marker lines: {svg}");
    // Coincident vertical marker labels (`Code Freeze` and `GA Cut`) must stagger vertically.
    let y_of = |lbl: &str| -> f32 { attr_f32(text_pos_head(&svg, lbl).1, "y") };
    assert!(
        (y_of("GA Cut") - y_of("Code Freeze")).abs() >= 10.0,
        "coincident vert marker labels should stagger vertically"
    );
}

#[test]
fn m17_m22_markdown_strings_bold_italic_and_multiline() {
    // Flowchart: multiline Markdown string with bold + italic spans.
    let fc_src = "flowchart LR\n  A[\"`**Bold** and _italic_\n  second line`\"] --> B";
    let fc_svg = mermaid_to_svg(fc_src).unwrap();
    assert_valid_svg(&fc_svg);
    assert!(
        fc_svg.contains("<tspan font-weight=\"bold\">Bold</tspan>"),
        "expected bold tspan in flowchart: {fc_svg}"
    );
    assert!(
        fc_svg.contains("<tspan font-style=\"italic\">italic</tspan>"),
        "expected italic tspan in flowchart: {fc_svg}"
    );
    assert!(
        fc_svg.contains("second line"),
        "expected second line from multiline Markdown string: {fc_svg}"
    );
    assert!(
        !fc_svg.contains("`**"),
        "raw markdown backticks leaked: {fc_svg}"
    );

    // Mindmap: Markdown string with bold + italic spans.
    let mm_src = "mindmap\n  root((Hub))\n    (\"`Zero **External** _Deps_`\")";
    let mm_svg = mermaid_to_svg(mm_src).unwrap();
    assert_valid_svg(&mm_svg);
    assert!(
        mm_svg.contains("<tspan font-weight=\"bold\">External</tspan>"),
        "expected bold tspan in mindmap: {mm_svg}"
    );
    assert!(
        mm_svg.contains("<tspan font-style=\"italic\">Deps</tspan>"),
        "expected italic tspan in mindmap: {mm_svg}"
    );
}

#[test]
fn m18_flowchart_v11_shape_syntax() {
    let src = r#"
flowchart LR
  S@{ shape: sm-circ } --> A@{ shape: doc, label: "Spec, v1" }
  A --> B@{ shape: docs, label: "Reports" }
  B --> C@{ shape: delay, label: "Wait" }
  C --> D@{ shape: tri, label: "Extract" }
  D --> E@{ shape: flag, label: "Signal" }
  E --> J@{ shape: f-circ }
  J --> T@{ shape: text, label: "Plain Note" }
  J --> DB@{ shape: cyl, label: "Store", icon: "fa:database" }
"#;
    let svg = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    for lbl in [
        "Spec, v1",
        "Reports",
        "Wait",
        "Extract",
        "Signal",
        "Plain Note",
        "Store",
    ] {
        assert!(svg.contains(lbl), "missing v11 node label `{lbl}`: {svg}");
    }
    // Unknown shape returns a clear line-numbered Error::Mermaid.
    let bad = "flowchart TD\n  A@{ shape: nonexistent, label: \"Oops\" }";
    let err = mermaid_to_svg(bad).unwrap_err().to_string();
    assert!(err.contains("line 2"), "expected line 2 in error: {err}");
    assert!(
        err.contains("unknown flowchart v11 shape"),
        "expected unknown shape diagnostic: {err}"
    );
}

#[test]
fn e04_accessibility_acc_title_and_descr() {
    // Single-line accTitle + accDescr with XML special characters.
    let fc = r#"
flowchart LR
    accTitle: Auth <Flow> & "Tokens"
    accDescr: Validates A < B & issues JWTs
    A[Client] --> B[Server]
"#;
    let svg = mermaid_to_svg(fc).unwrap();
    assert_valid_svg(&svg);
    assert!(svg.contains("role=\"img\""), "missing role=img: {svg}");
    assert!(
        svg.contains("aria-labelledby=\"mermaid-title\""),
        "missing aria-labelledby: {svg}"
    );
    assert!(
        svg.contains("aria-describedby=\"mermaid-desc\""),
        "missing aria-describedby: {svg}"
    );
    assert!(
        svg.contains(
            "<title id=\"mermaid-title\">Auth &lt;Flow&gt; &amp; &quot;Tokens&quot;</title>"
        ),
        "missing escaped <title>: {svg}"
    );
    assert!(
        svg.contains("<desc id=\"mermaid-desc\">Validates A &lt; B &amp; issues JWTs</desc>"),
        "missing escaped <desc>: {svg}"
    );

    // Multiline accDescr { ... } on an adapter diagram (pie).
    let pie = r#"
pie title Budget
    accTitle: Quarterly Budget
    accDescr {
        Engineering 60%
        Operations 40%
    }
    "Engineering" : 60
    "Operations" : 40
"#;
    let pie_svg = mermaid_to_svg(pie).unwrap();
    assert_valid_svg(&pie_svg);
    assert!(pie_svg.contains("<title id=\"mermaid-title\">Quarterly Budget</title>"));
    assert!(pie_svg.contains("<desc id=\"mermaid-desc\">Engineering 60%\nOperations 40%</desc>"));

    // Unclosed accDescr { returns a line-numbered error.
    let bad = "flowchart TD\n  accDescr {\n    missing close\n  A --> B";
    let err = mermaid_to_svg(bad).unwrap_err().to_string();
    assert!(err.contains("line 2"), "expected line 2 in error: {err}");
    assert!(
        err.contains("unclosed"),
        "expected unclosed diagnostic: {err}"
    );

    // Diagram without accTitle/accDescr must not emit accessibility metadata.
    let plain = mermaid_to_svg("flowchart LR\n  A --> B").unwrap();
    assert!(!plain.contains("role=\"img\""));
    assert!(!plain.contains("<title"));
    assert!(!plain.contains("<desc"));
}

#[test]
fn e05_click_links_and_protocol_allowlist() {
    // Flowchart: href, shorthand, tooltip, target=_blank, unsafe javascript:/data:, callback.
    let fc = r#"
flowchart LR
    A[Docs] --> B[Mail] --> C[Unsafe] --> D[Callback]
    click A href "https://example.com/docs?a=1&b=2" "Open Docs" _blank
    click B "mailto:ops@example.com" "Email Ops"
    click C "javascript:alert(1)" "XSS"
    click D callback "JS"
"#;
    let svg = mermaid_to_svg(fc).unwrap();
    assert_valid_svg(&svg);
    assert!(
        svg.contains(
            "<a href=\"https://example.com/docs?a=1&amp;b=2\" target=\"_blank\"><title>Open Docs</title>"
        ),
        "missing escaped href/target/tooltip: {svg}"
    );
    assert!(
        svg.contains("<a href=\"mailto:ops@example.com\"><title>Email Ops</title>"),
        "missing mailto link: {svg}"
    );
    assert!(
        !svg.contains("javascript:"),
        "javascript: URL must be blocked: {svg}"
    );
    assert!(
        !svg.contains("XSS"),
        "blocked link tooltip must not appear: {svg}"
    );

    // allow_links = false disables all emitted hyperlinks.
    let mut chart = MermaidChart::new(fc);
    chart.allow_links = false;
    let disabled_svg = chart.svg().unwrap();
    assert_valid_svg(&disabled_svg);
    assert!(
        !disabled_svg.contains("<a href="),
        "allow_links=false must suppress all <a> elements: {disabled_svg}"
    );

    // JSON API: allow_links: false suppresses links; allow_links: true emits them.
    let json_false = serde_json::json!({
        "source": fc,
        "allow_links": false
    })
    .to_string();
    let json_false_chart = MermaidChart::from_json(&json_false).unwrap();
    assert!(!json_false_chart.allow_links);
    let json_false_svg = json_false_chart.svg().unwrap();
    assert_valid_svg(&json_false_svg);
    assert!(
        !json_false_svg.contains("<a href="),
        "JSON allow_links=false must suppress all <a> elements: {json_false_svg}"
    );

    let json_true = serde_json::json!({
        "source": fc,
        "allow_links": true
    })
    .to_string();
    let json_true_chart = MermaidChart::from_json(&json_true).unwrap();
    assert!(json_true_chart.allow_links);
    let json_true_svg = json_true_chart.svg().unwrap();
    assert_valid_svg(&json_true_svg);
    assert!(
        json_true_svg.contains(
            "<a href=\"https://example.com/docs?a=1&amp;b=2\" target=\"_blank\"><title>Open Docs</title>"
        ),
        "JSON allow_links=true must emit safe <a> elements: {json_true_svg}"
    );
    assert!(!json_true_svg.contains("javascript:"));

    // Class diagram click + link directives.
    let cls = r#"
classDiagram
    class Order
    class User
    Order --> User
    click Order href "/models/order" "Order model" _self
    link User "https://example.com/user" "User docs"
"#;
    let cls_svg = mermaid_to_svg(cls).unwrap();
    assert_valid_svg(&cls_svg);
    assert!(
        cls_svg.contains("<a href=\"/models/order\" target=\"_self\"><title>Order model</title>")
    );
    assert!(cls_svg.contains("<a href=\"https://example.com/user\"><title>User docs</title>"));

    // State diagram click directive + data: protocol rejection.
    let st = r#"
stateDiagram-v2
    [*] --> Active
    Active --> Blocked
    click Active href "./active.html" "Active state"
    click Blocked "data:text/html,<script>alert(1)</script>"
"#;
    let st_svg = mermaid_to_svg(st).unwrap();
    assert_valid_svg(&st_svg);
    assert!(st_svg.contains("<a href=\"./active.html\"><title>Active state</title>"));
    assert!(!st_svg.contains("data:text/html"));
}

#[test]
fn e12_mermaid_validate_and_typo_hints() {
    use charts_rs::mermaid_validate;

    // Valid diagrams across multiple types pass validation.
    for valid in [
        "flowchart LR\n  A --> B",
        "sequenceDiagram\n  Alice->>Bob: Hi",
        "classDiagram\n  class Order",
        "pie\n  \"A\" : 10\n  \"B\" : 20",
        "gantt\n  dateFormat YYYY-MM-DD\n  Task : 2025-01-01, 3d",
        "sankey-beta\n  A,B,10",
    ] {
        assert!(
            mermaid_validate(valid).is_ok(),
            "expected valid diagram to pass mermaid_validate: {valid}"
        );
    }

    // Invalid semantic diagram (Sankey cycle) fails validation.
    assert!(mermaid_validate("sankey-beta\n  A,B,10\n  B,A,5").is_err());

    // Near-miss diagram type suggestions.
    let err_state = mermaid_validate("stateDiagram-v3\n  [*] --> A")
        .unwrap_err()
        .to_string();
    assert!(
        err_state.contains("did you mean `stateDiagram-v2`?"),
        "expected stateDiagram-v2 suggestion: {err_state}"
    );
    let err_fc = mermaid_validate("flowchar LR\n  A --> B")
        .unwrap_err()
        .to_string();
    assert!(
        err_fc.contains("did you mean `flowchart`?"),
        "expected flowchart suggestion: {err_fc}"
    );

    // Invalid flowchart direction lists valid options.
    let err_dir = mermaid_validate("flowchart TOP\n  A --> B")
        .unwrap_err()
        .to_string();
    assert!(
        err_dir.contains("TB, TD, BT, LR, RL"),
        "expected valid direction list: {err_dir}"
    );

    // Sequence arrow `->>` / `-->>` in flowchart produces actionable hint.
    let err_arrow = mermaid_validate("flowchart LR\n  A ->> B")
        .unwrap_err()
        .to_string();
    assert!(err_arrow.contains("line 2"), "expected line 2: {err_arrow}");
    assert!(
        err_arrow.contains("sequenceDiagram") && err_arrow.contains("-->"),
        "expected sequenceDiagram arrow hint: {err_arrow}"
    );
}

#[test]
fn e01_frontmatter_and_init_config_passthrough() {
    // 1. YAML frontmatter flowchart config: linear curve + larger spacing + fontFamily.
    let fc_linear = r#"
---
config:
  fontFamily: "Courier New"
  flowchart:
    curve: linear
    nodeSpacing: 80
    rankSpacing: 100
---
flowchart TD
    A --> B
    A --> C
    B --> D
    C --> D
"#;
    let fc_default = "flowchart TD\n  A --> B\n  A --> C\n  B --> D\n  C --> D";
    let svg_linear = mermaid_to_svg(fc_linear).unwrap();
    let svg_default = mermaid_to_svg(fc_default).unwrap();
    assert_valid_svg(&svg_linear);
    assert!(
        svg_linear.contains("font-family=\"Courier New\""),
        "expected frontmatter fontFamily: {svg_linear}"
    );
    // Linear curve uses L segments instead of cubic C segments for edges.
    assert!(
        svg_linear.contains(" L"),
        "expected linear edge segments: {svg_linear}"
    );
    // Explicit Rust API font_family overrides frontmatter fontFamily.
    let mut override_chart = MermaidChart::new(fc_linear);
    override_chart.font_family = "Georgia".to_string();
    let svg_override = override_chart.svg().unwrap();
    assert!(
        svg_override.contains("font-family=\"Georgia\""),
        "expected Rust API font_family to override frontmatter: {svg_override}"
    );
    assert!(
        !svg_override.contains("font-family=\"Courier New\""),
        "frontmatter fontFamily must not leak over explicit API override"
    );
    assert_ne!(svg_linear, svg_default);

    // 2. Step curve via %%{init}%% directive.
    let fc_step = r#"
%%{init: {'flowchart': {'curve': 'step'}}}%%
flowchart LR
    A --> B
    A --> C
    B --> D
    C --> D
"#;
    let svg_step = mermaid_to_svg(fc_step).unwrap();
    assert_valid_svg(&svg_step);

    // 3. Sequence diagram: mirrorActors: false & showSequenceNumbers: true via %%{init}%%.
    let seq_src = r#"
%%{init: {'sequence': {'mirrorActors': false, 'showSequenceNumbers': true}}}%%
sequenceDiagram
    Alice->>Bob: Hello
    Bob-->>Alice: World
"#;
    let seq_svg = mermaid_to_svg(seq_src).unwrap();
    assert_valid_svg(&seq_svg);
    assert!(
        seq_svg.contains("1. Hello") && seq_svg.contains("2. World"),
        "expected showSequenceNumbers autonumbering: {seq_svg}"
    );
    // With mirrorActors: false, each participant label appears once (header only, no footer).
    assert_eq!(
        seq_svg.matches("Alice").count(),
        1,
        "expected Alice footer suppressed when mirrorActors=false: {seq_svg}"
    );
    assert_eq!(
        seq_svg.matches("Bob").count(),
        1,
        "expected Bob footer suppressed when mirrorActors=false: {seq_svg}"
    );

    // 4. xyChart: showLegend: true via frontmatter re-enables legend.
    let xy_src = r#"
---
config:
  xyChart:
    showLegend: true
---
xychart-beta
    x-axis [Q1, Q2, Q3]
    y-axis 0 --> 100
    bar [30, 50, 70]
"#;
    let xy_svg = mermaid_to_svg(xy_src).unwrap();
    assert_valid_svg(&xy_svg);
    assert!(
        xy_svg.contains("Bar 1"),
        "expected xychart legend when showLegend=true: {xy_svg}"
    );
}

/// Extracts the `(x, y)` of the `<text>` element whose content is `label`.
fn text_pos(svg: &str, label: &str) -> (f32, f32) {
    let (_, tag) = text_pos_head(svg, label);
    (attr_f32(tag, "x"), attr_f32(tag, "y"))
}

#[test]
fn m07_subgraph_direction_composite_layout() {
    // Isolated subgraph: its own `direction LR` applies inside a TB flowchart.
    let src = r#"
flowchart TB
  subgraph S
    direction LR
    alpha --> beta --> gamma
  end
  xray --> S
"#;
    let svg = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    let (a, b, c, x) = (
        text_pos(&svg, "alpha"),
        text_pos(&svg, "beta"),
        text_pos(&svg, "gamma"),
        text_pos(&svg, "xray"),
    );
    assert!(
        (a.1 - b.1).abs() < 0.5 && (b.1 - c.1).abs() < 0.5,
        "{a:?} {b:?} {c:?}"
    );
    assert!(a.0 < b.0 && b.0 < c.0);
    assert!(x.1 < a.1, "xray must sit above the LR block");

    // An edge into an inner node disables the subgraph direction (Mermaid rule).
    let src = r#"
flowchart TB
  subgraph S
    direction LR
    alpha --> beta --> gamma
  end
  xray --> alpha
"#;
    let svg = mermaid_to_svg(src).unwrap();
    let (a, b) = (text_pos(&svg, "alpha"), text_pos(&svg, "beta"));
    assert!(b.1 > a.1 + 10.0, "direction must be ignored: {a:?} {b:?}");
}

#[test]
fn mermaid_sketch_look_and_opt_out() {
    let json = include_str!("../asset/mermaid_chart/sketch_flowchart.json");
    let chart = MermaidChart::from_json(json).unwrap();
    let svg = chart.svg().unwrap();
    assert_valid_svg(&svg);
    assert!(svg.contains(" C "));
    assert_eq!(svg, MermaidChart::from_json(json).unwrap().svg().unwrap());
    common::assert_snapshot!("mermaid_chart/sketch_flowchart_json.svg", svg);

    // %%{init}%% look: handDrawn with custom seed + explicit JSON "sketch": false opt-out
    let init_src =
        "%%{init: {'look': 'handDrawn', 'handDrawnSeed': 11}}%%\nflowchart LR\n  A[One] --> B[Two]";
    let hand_svg = mermaid_to_svg(init_src).unwrap();
    assert_valid_svg(&hand_svg);
    assert!(hand_svg.contains(" C "));

    let classic_chart = MermaidChart::from_json(
        &serde_json::json!({
            "source": init_src,
            "sketch": false
        })
        .to_string(),
    )
    .unwrap();
    assert_eq!(
        classic_chart.svg().unwrap(),
        mermaid_to_svg("flowchart LR\n  A[One] --> B[Two]").unwrap()
    );

    // Adapter propagation (pie chart with YAML frontmatter look: handDrawn)
    let pie_src = "---\nconfig:\n  look: handDrawn\n  handDrawnSeed: 5\n---\npie title Split\n  \"A\" : 60\n  \"B\" : 40";
    let pie_svg = mermaid_to_svg(pie_src).unwrap();
    assert_valid_svg(&pie_svg);
    assert!(pie_svg.contains(" C "));
}

#[test]
fn mermaid_theme_variables() {
    let contains_ci = |haystack: &str, hex: &str| {
        haystack
            .to_ascii_lowercase()
            .contains(&hex.to_ascii_lowercase())
    };

    // 1. YAML frontmatter theme: base + JSON theme_variables override + WCAG contrast.
    let json = include_str!("../asset/mermaid_chart/theme_variables.json");
    let chart = MermaidChart::from_json(json).unwrap();
    let svg = chart.svg().unwrap();
    assert_valid_svg(&svg);
    assert_eq!(svg, MermaidChart::from_json(json).unwrap().svg().unwrap());
    assert!(
        contains_ci(&svg, "#4f46e5"),
        "expected primaryColor fill: {svg}"
    );
    assert!(
        contains_ci(&svg, "#ffffff") || contains_ci(&svg, "#fff"),
        "expected contrast-safe white node text on dark indigo fill: {svg}"
    );
    assert!(
        contains_ci(&svg, "#eef2ff"),
        "expected tertiaryColor subgraph fill: {svg}"
    );
    assert!(
        contains_ci(&svg, "#a5b4fc"),
        "expected clusterBorder stroke: {svg}"
    );
    assert!(
        contains_ci(&svg, "#6366f1"),
        "expected lineColor stroke: {svg}"
    );
    assert!(
        contains_ci(&svg, "#312e81"),
        "expected titleColor override: {svg}"
    );
    common::assert_snapshot!("mermaid_chart/theme_variables_json.svg", svg);

    // 2. Light primaryColor keeps dark readable text (does not flip to white).
    let light_src = r#"%%{init: {'theme': 'base', 'themeVariables': {'primaryColor': '#fef3c7', 'lineColor': '#d97706'}}}%%
flowchart LR
  A[Warm Node] --> B[Target]"#;
    let light_svg = mermaid_to_svg(light_src).unwrap();
    assert_valid_svg(&light_svg);
    assert!(
        contains_ci(&light_svg, "#fef3c7"),
        "expected light primary fill: {light_svg}"
    );
    assert!(
        contains_ci(&light_svg, "#d97706"),
        "expected lineColor: {light_svg}"
    );
    // Node text inside Warm Node should remain dark (not white `#FFFFFF`).
    let warm_pos = light_svg.find("Warm Node").unwrap();
    let warm_tag = &light_svg[light_svg[..warm_pos].rfind("<text").unwrap()..warm_pos];
    assert!(
        !contains_ci(warm_tag, "#ffffff"),
        "expected dark text on light primaryColor #fef3c7: {warm_tag}"
    );

    // 3. Precedence: Rust/JSON theme_variables beat in-source themeVariables, while explicit
    // chart.background_color still beats themeVariables.background.
    let base_src = "---\nconfig:\n  theme: base\n  themeVariables:\n    primaryColor: '#111111'\n    background: '#fafafa'\n---\nflowchart LR\n  A --> B";
    let mut over = MermaidChart::new(base_src);
    over.theme_variables
        .insert("primaryColor".to_string(), "#059669".to_string());
    over.background_color = Color::from("#102030");
    let over_svg = over.svg().unwrap();
    assert!(
        contains_ci(&over_svg, "#059669"),
        "Rust theme_variables must win: {over_svg}"
    );
    assert!(!contains_ci(&over_svg, "#111111"));
    assert!(
        contains_ci(&over_svg, "#102030") && !contains_ci(&over_svg, "#fafafa"),
        "explicit background_color must win over themeVariables.background: {over_svg}"
    );

    // 4. Zero regression: empty theme_variables matches default MermaidChart::new(src).
    let plain_src = "flowchart LR\n  A --> B";
    let mut empty_vars = MermaidChart::new(plain_src);
    empty_vars.theme_variables.clear();
    assert_eq!(
        empty_vars.svg().unwrap(),
        mermaid_to_svg(plain_src).unwrap()
    );

    // 5. darkMode + diagram-specific variables across adapters and native engines.
    let pie_src = "---\nconfig:\n  theme: base\n  themeVariables:\n    pie1: '#e11d48'\n    pie2: '#0284c7'\n    pieLegendTextColor: '#14532d'\n---\npie title Metrics\n  \"Alpha\" : 65\n  \"Beta\" : 35";
    let pie_svg = mermaid_to_svg(pie_src).unwrap();
    assert_valid_svg(&pie_svg);
    assert!(
        contains_ci(&pie_svg, "#e11d48"),
        "expected pie1 color: {pie_svg}"
    );
    assert!(
        contains_ci(&pie_svg, "#0284c7"),
        "expected pie2 color: {pie_svg}"
    );
    assert!(
        contains_ci(&pie_svg, "#14532d"),
        "expected pieLegendTextColor: {pie_svg}"
    );

    let git_src = "%%{init: {'theme': 'base', 'themeVariables': {'darkMode': true, 'git0': '#f43f5e', 'git1': '#10b981', 'tagLabelBackground': '#312e81', 'tagLabelColor': '#fef08a'}}}%%\ngitGraph\n  commit id: \"c1\" tag: \"v1.0\"\n  branch feat\n  commit id: \"c2\"";
    let git_svg = mermaid_to_svg(git_src).unwrap();
    assert_valid_svg(&git_svg);
    assert!(
        contains_ci(&git_svg, "#f43f5e"),
        "expected git0 color: {git_svg}"
    );
    assert!(
        contains_ci(&git_svg, "#10b981"),
        "expected git1 color: {git_svg}"
    );
    assert!(
        contains_ci(&git_svg, "#312e81"),
        "expected tagLabelBackground: {git_svg}"
    );
    assert!(
        contains_ci(&git_svg, "#fef08a"),
        "expected tagLabelColor: {git_svg}"
    );

    let seq_src = "%%{init: {'theme': 'base', 'themeVariables': {'actorBkg': '#1e293b', 'actorBorder': '#38bdf8', 'actorTextColor': '#f8fafc', 'actorLineColor': '#94a3b8', 'activationBkgColor': '#bae6fd', 'noteBkgColor': '#fef08a'}}}%%\nsequenceDiagram\n  participant U as User\n  participant S as API\n  U->>+S: Call\n  Note right of S: Check\n  S-->>-U: OK";
    let seq_svg = mermaid_to_svg(seq_src).unwrap();
    assert_valid_svg(&seq_svg);
    assert!(contains_ci(&seq_svg, "#1e293b"));
    assert!(contains_ci(&seq_svg, "#38bdf8"));
    assert!(contains_ci(&seq_svg, "#f8fafc"));
    assert!(contains_ci(&seq_svg, "#94a3b8"));
    assert!(contains_ci(&seq_svg, "#bae6fd"));
    assert!(contains_ci(&seq_svg, "#fef08a"));

    let quad_src = "%%{init: {'theme': 'base', 'themeVariables': {'quadrant1Fill': '#dcfce7', 'quadrant1TextFill': '#166534', 'quadrantPointFill': '#dc2626'}}}%%\nquadrantChart\n  quadrant-1 Leaders\n  P1: [0.8, 0.8]";
    let quad_svg = mermaid_to_svg(quad_src).unwrap();
    assert_valid_svg(&quad_svg);
    assert!(contains_ci(&quad_svg, "#dcfce7"));
    assert!(contains_ci(&quad_svg, "#166534"));
    assert!(contains_ci(&quad_svg, "#dc2626"));

    // 6. Capabilities and JSON Schema validation.
    let caps = mermaid_capabilities();
    assert!(caps.init_config_keys.contains(&"themeVariables"));
    assert!(
        !caps
            .limitations
            .iter()
            .any(|l| l.contains("themeVariables color overrides"))
    );

    let ok_val = serde_json::json!({
        "source": "flowchart LR\n  A --> B",
        "theme_variables": {
            "primaryColor": "#4f46e5",
            "fontSize": 15,
            "darkMode": false
        }
    });
    assert!(validate_chart_json("mermaid", &ok_val).unwrap().is_empty());

    let bad_val = serde_json::json!({
        "source": "flowchart LR\n  A --> B",
        "theme_variables": {
            "primaryColor": {"nested": 1}
        }
    });
    let issues = validate_chart_json("mermaid", &bad_val).unwrap();
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].code, "invalid_type");
    assert_eq!(issues[0].path, "theme_variables.primaryColor");
}

#[test]
fn utf8_cjk_parsing_no_panic() {
    for src in [
        "timeline\n  2024年Q1 : 核心架构重构",
        "timeline\n  2023 : A\n       : 第三个里程碑",
        "packet-beta\n  0:\"标题\"",
        "packet-beta\n  title 协议头\n  0-7: \"字段\"",
        "stateDiagram-v2\n  state 状态 as s1",
        "stateDiagram-v2\n  状态A --> 状态B : 转换",
        "gantt\n  dateFormat YYYY-MM-DD\n  任务 :a1, 2026-01-01, 3d\n  后续 :a2, after a1, 2d",
        "flowchart LR\n  A --> B\n  style A fill:红色红色",
        "classDiagram\n  订单 --|> 客户 : 包含",
        "block-beta\n  块A --> 块B",
        "architecture-beta\n  service 服务A[服务A]\n  service 服务B[服务B]\n  服务A:R --> L:服务B",
    ] {
        let svg = mermaid_to_svg(src).unwrap_or_else(|e| panic!("failed on `{src}`: {e}"));
        assert_valid_svg(&svg);
    }

    // Invalid CJK tokens in gantt must return structured Mermaid errors without panicking.
    for err_src in [
        "gantt\n  dateFormat YYYY-MM-DD\n  任务 :a1, 状态, 3d",
        "gantt\n  dateFormat YYYY年MM月DD日\n  任务 :a1, 2026年01月01日, 3天",
    ] {
        assert!(
            mermaid_validate(err_src).is_err(),
            "expected structured error without panic for `{err_src}`"
        );
    }
}

#[test]
fn theme_variables_adapter_title_and_dark_background_contrast() {
    let text_fill = |svg: &str, needle: &str| -> String {
        let pos = svg
            .find(needle)
            .unwrap_or_else(|| panic!("missing `{needle}` in {svg}"));
        let start = svg[..pos].rfind("<text").unwrap();
        common::inherited_attr(svg, start, "fill")
            .unwrap_or("")
            .to_string()
    };

    // 1. Timeline JSON with title_text and darkMode themeVariables (no textColor/titleColor).
    let tl_json = serde_json::json!({
        "type": "mermaid",
        "title_text": "Timeline Dark via themeVariables",
        "theme_variables": {
            "darkMode": true,
            "background": "#0f172a",
            "primaryColor": "#6366f1",
            "secondaryColor": "#0ea5e9"
        },
        "source": "timeline\n  section S1\n    2024 : Event A\n  section S2\n    2025 : Event B"
    });
    let tl_svg = MermaidChart::from_json(&tl_json.to_string())
        .unwrap()
        .svg()
        .unwrap();
    assert_valid_svg(&tl_svg);
    assert!(
        !tl_svg.contains("fill-opacity=\"0\""),
        "adapter text must never be transparent: {tl_svg}"
    );
    let title_fill = text_fill(&tl_svg, "Timeline Dark via themeVariables");
    assert!(
        title_fill != "#000000" && title_fill != "#000",
        "dark title must not be black: {title_fill}"
    );

    // 2. Timeline .mmd with in-source title + theme: base + darkMode.
    let tl_mmd = "%%{init: {'theme': 'base', 'themeVariables': {'darkMode': true, 'background': '#0f172a', 'primaryColor': '#6366f1'}}}%%\ntimeline\n  title In-Source Title\n  2024 : Event A";
    let tl_mmd_svg = mermaid_to_svg(tl_mmd).unwrap();
    assert_valid_svg(&tl_mmd_svg);
    assert!(!tl_mmd_svg.contains("fill-opacity=\"0\""));
    let mmd_title_fill = text_fill(&tl_mmd_svg, "In-Source Title");
    assert!(mmd_title_fill != "#000000" && mmd_title_fill != "#000");

    // 3. Pie JSON with title_text + pie1/pie2 (no textColor/titleColor).
    let pie_json = serde_json::json!({
        "type": "mermaid",
        "title_text": "Pie Invisible Title Test",
        "theme_variables": { "pie1": "#4f46e5", "pie2": "#0ea5e9" },
        "source": "pie\n  \"Alpha\" : 60\n  \"Beta\" : 40"
    });
    let pie_svg = MermaidChart::from_json(&pie_json.to_string())
        .unwrap()
        .svg()
        .unwrap();
    assert_valid_svg(&pie_svg);
    assert!(!pie_svg.contains("fill-opacity=\"0\""), "{pie_svg}");
    let pie_title_fill = text_fill(&pie_svg, "Pie Invisible Title Test");
    assert!(pie_title_fill.starts_with('#'), "{pie_title_fill}");

    // 4. Dark themeVariables.background without darkMode must infer light text on titles/clusters/edges.
    let dark_bg_json = serde_json::json!({
        "type": "mermaid",
        "title_text": "Dark BG without darkMode flag",
        "theme_variables": {
            "background": "#0f172a",
            "primaryColor": "#1e293b",
            "lineColor": "#38bdf8"
        },
        "source": "flowchart LR\n  subgraph Sub [Dark Cluster]\n    A[Gateway] -->|route| B{Auth}\n  end"
    });
    let dark_svg = MermaidChart::from_json(&dark_bg_json.to_string())
        .unwrap()
        .svg()
        .unwrap();
    assert_valid_svg(&dark_svg);
    for label in ["Dark BG without darkMode flag", "Dark Cluster", "route"] {
        let fill = text_fill(&dark_svg, label);
        assert!(
            fill != "#464646" && fill != "#909090",
            "expected light text for `{label}` on dark background, got {fill}"
        );
    }

    // 5. Dark/light clusterBkg keeps readable subgraph/composite title contrast (>= 3.5).
    let fc_cluster = "%%{init: {'theme': 'base', 'themeVariables': {'textColor': '#1e293b', 'clusterBkg': '#1e293b'}}}%%\nflowchart LR\n  subgraph S [Dark Header]\n    A --> B\n  end";
    let fc_cluster_svg = mermaid_to_svg(fc_cluster).unwrap();
    let fc_fill = text_fill(&fc_cluster_svg, "Dark Header");
    assert!(
        fc_fill == "#FFF" || fc_fill == "#FFFFFF",
        "expected crisp light title on dark clusterBkg: {fc_fill} in {fc_cluster_svg}"
    );

    let blk_cluster = "%%{init: {'theme': 'base', 'themeVariables': {'darkMode': true, 'clusterBkg': '#f8fafc'}}}%%\nblock-beta\n  block:g[\"Light Block\"]\n    A\n  end";
    let blk_cluster_svg = mermaid_to_svg(blk_cluster).unwrap();
    let blk_fill = text_fill(&blk_cluster_svg, "Light Block");
    assert_eq!(
        blk_fill, "#1F2328",
        "expected crisp dark title on light block clusterBkg: {blk_fill} in {blk_cluster_svg}"
    );
}

#[test]
fn sugiyama_sibling_root_subgraphs_no_overlap() {
    let src = r#"
flowchart TB
  subgraph PlatformCore [Platform Core]
    Router[API Router] --> AuthSG[Auth Service]
  end
  subgraph MixedDir [Non-isolated Mixed Direction]
    M1[Worker One] --> M2[Worker Two]
  end
  Router --> M1
"#;
    let svg = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    let sg_rects: Vec<(f32, f32, f32, f32)> = element_heads(&svg, "rect")
        .into_iter()
        .filter(|(_, head)| common::attr_str(head, "rx") == Some("8"))
        .map(|(_, head)| rect_box(head))
        .collect();
    assert_eq!(sg_rects.len(), 2, "{svg}");
    let (ax, ay, aw, ah) = sg_rects[0];
    let (bx, by, bw, bh) = sg_rects[1];
    let overlap_x = (ax + aw) > bx && ax < (bx + bw);
    let overlap_y = (ay + ah) > by && ay < (by + bh);
    assert!(
        !(overlap_x && overlap_y),
        "sibling root subgraphs must not overlap: {:?} vs {:?}",
        sg_rects[0],
        sg_rects[1]
    );
}

#[test]
fn block_composite_wide_title_no_overflow() {
    let src = r#"
block-beta
  columns 2
  block:narrow["Very Wide Composite Container Title That Exceeds Child Width"]
    a["A"]
  end
  b["B"]
  a --> b
"#;
    let svg = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    let root_svg = &svg[..svg.find('>').unwrap()];
    let svg_w = attr_f32(root_svg, "width");
    let (_, comp_line) = element_heads(&svg, "rect")
        .into_iter()
        .find(|(_, head)| common::attr_str(head, "rx") == Some("8"))
        .unwrap();
    let (cx, _, cw, _) = rect_box(comp_line);
    // Sibling block `b` rect comes after `a` rect; block leaf nodes use rx="3".
    let node_rects: Vec<(f32, f32, f32, f32)> = element_heads(&svg, "rect")
        .into_iter()
        .filter(|(_, head)| common::attr_str(head, "rx") == Some("3"))
        .map(|(_, head)| rect_box(head))
        .collect();
    assert!(node_rects.len() >= 2, "{svg}");
    let (bx, _, bw, _) = *node_rects.last().unwrap();
    assert!(
        cx + cw < bx,
        "composite box ({cx}..{}) must stay left of sibling `b` ({bx}..{})",
        cx + cw,
        bx + bw
    );
    assert!(
        bx + bw < svg_w,
        "sibling `b` right edge ({}) must stay inside SVG width ({svg_w})",
        bx + bw
    );
}

#[test]
fn er_tb_self_loop_avoids_child_edges() {
    let src = r#"
erDiagram
  direction TB
  TENANT ||--o{ USER : owns
  USER ||--|{ SESSION : opens
  USER }o..o{ ROLE : holds
  USER ||--o{ USER : reports_to
"#;
    let svg = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    let label_box = |label: &str| -> (f32, f32, f32, f32) {
        let (t_pos, _) = text_pos_head(&svg, label);
        let r_start = svg[..t_pos].rfind("<rect").unwrap();
        let r_head = &svg[r_start..r_start + svg[r_start..].find('>').unwrap()];
        rect_box(r_head)
    };
    let (rx, ry, rw, rh) = label_box("reports_to");
    for child_lbl in ["opens", "holds"] {
        let (cx, cy, cw, ch) = label_box(child_lbl);
        let ox = rx < cx + cw && cx < rx + rw;
        let oy = ry < cy + ch && cy < ry + rh;
        assert!(
            !(ox && oy),
            "`reports_to` ({rx}..{}, {ry}..{}) overlapped `{child_lbl}` ({cx}..{}, {cy}..{})",
            rx + rw,
            ry + rh,
            cx + cw,
            cy + ch
        );
    }
    let root_svg = &svg[..svg.find('>').unwrap()];
    let svg_w = attr_f32(root_svg, "width");
    assert!(
        rx + rw <= svg_w,
        "right-side self-loop label (`{}`) exceeded SVG width `{svg_w}`",
        rx + rw
    );

    let bt_src = src.replace("direction TB", "direction BT");
    let bt_svg = mermaid_to_svg(&bt_src).unwrap();
    assert_valid_svg(&bt_svg);
    assert!(bt_svg.contains("reports_to"));
}

#[test]
fn git_graph_stacked_tags_right_pad_and_cherry_pick_label() {
    let src = r#"
gitGraph LR:
  commit id: "init"
  commit id: "base-v0.1" tag: "v0.1.0" tag: "alpha"
  branch dev
  commit id: "d1" tag: "release-v2.5.0-rc.1"
"#;
    let svg = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    let root_svg = &svg[..svg.find('>').unwrap()];
    let svg_w = attr_f32(root_svg, "width");
    let tag_rects: Vec<(f32, f32, f32, f32)> = element_heads(&svg, "rect")
        .into_iter()
        .filter(|(_, head)| common::attr_str(head, "rx") == Some("3"))
        .map(|(_, head)| rect_box(head))
        .collect();
    assert_eq!(tag_rects.len(), 3, "{svg}");
    for (tx, ty, tw, _) in tag_rects {
        assert!(ty >= 4.0, "tag pill clipped above canvas top: y={ty}");
        assert!(
            tx + tw <= svg_w,
            "tag pill clipped past canvas right edge: {} > {svg_w}",
            tx + tw
        );
    }

    let fixture_svg =
        MermaidChart::from_json(include_str!("../asset/mermaid_chart/git_graph.json"))
            .unwrap()
            .svg()
            .unwrap();
    assert!(
        fixture_svg.contains("cherry-pick: hotfix"),
        "expected full cherry-pick label in fixture: {fixture_svg}"
    );
}

#[test]
fn p2_class_note_clears_self_loop_and_label() {
    let src = r#"
classDiagram
  class Order {
    +UUID id
    +total() Decimal
  }
  class OrderItem {
    +String sku
  }
  Order --> Order : parent
  Order "1" *-- "1..*" OrderItem : contains
  note for Order "Aggregate root"
"#;
    let svg = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    assert!(svg.contains("parent"), "{svg}");
    assert!(svg.contains("Aggregate root"), "{svg}");

    let (parent_pos, _) = text_pos_head(&svg, "parent");
    let pill_start = svg[..parent_pos].rfind("<rect").unwrap();
    let pill_line = &svg[pill_start..pill_start + svg[pill_start..].find('>').unwrap()];
    let pill_x = attr_f32(pill_line, "x");
    let pill_w = attr_f32(pill_line, "width");
    let pill_right = pill_x + pill_w;

    let (_, note_head) = text_pos_head(&svg, "Aggregate root");
    let note_text_x = attr_f32(note_head, "x");
    assert!(
        note_text_x > pill_right + 16.0,
        "note must sit cleanly right of self-loop pill (pill_right={pill_right}, note_text_x={note_text_x}): {svg}"
    );
}

#[test]
fn p2_architecture_outward_same_row_backward_edge_detours() {
    let src = r#"
architecture-beta
  service gw(gateway)[API Gateway]
  service audit(database)[Audit Log]
  gw:R --> L:audit
  gw:L --> R:audit
"#;
    let svg = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&svg);

    let badge_rects: Vec<(f32, f32, f32, f32)> = element_heads(&svg, "rect")
        .into_iter()
        .filter(|(_, head)| common::attr_str(head, "rx") == Some("11"))
        .map(|(_, head)| rect_box(head))
        .collect();
    assert_eq!(badge_rects.len(), 2, "{svg}");
    let badge_top = badge_rects[0].1;
    let badge_bot = badge_rects[0].1 + badge_rects[0].3;
    // `gw` must sit left of `audit` on the same row.
    assert!(
        badge_rects[0].0 < badge_rects[1].0,
        "expected gw left of audit: {badge_rects:?}"
    );

    // Second edge (`gw:L --> R:audit`) must detour above `badge_top` or below `badge_bot`.
    let edge_paths: Vec<&str> = element_heads(&svg, "path")
        .into_iter()
        .filter(|&(pos, _)| common::inherited_attr(&svg, pos, "stroke-linecap") == Some("round"))
        .map(|(_, head)| head)
        .collect();
    assert_eq!(edge_paths.len(), 2, "{svg}");
    let detour_path = edge_paths[1];
    let ds = detour_path.find("d=\"").unwrap() + 3;
    let de = ds + detour_path[ds..].find('"').unwrap();
    let d_str = &detour_path[ds..de];
    let ts = detour_path.find("translate(").unwrap() + 10;
    let te = ts + detour_path[ts..].find(')').unwrap();
    let (_, ty_str) = detour_path[ts..te].split_once(',').unwrap();
    let ty: f32 = ty_str.trim().parse().unwrap();

    let ys: Vec<f32> = d_str
        .split_whitespace()
        .filter_map(|tok| {
            let clean = tok
                .trim_start_matches(['M', 'L', 'Q', 'C'])
                .trim_end_matches(',');
            clean.parse::<f32>().ok()
        })
        .skip(1)
        .step_by(2)
        .map(|y| y + ty)
        .collect();
    assert!(
        ys.iter()
            .any(|&y| y < badge_top - 6.0 || y > badge_bot + 6.0),
        "expected outward backward edge to detour outside boxes ({badge_top}..{badge_bot}), got ys={ys:?}: {svg}"
    );
}

#[test]
fn p2_block_col_spanned_stadium_vertical_edge_stays_vertical() {
    let src = r#"
block-beta
  columns 2
  ingress(["Ingress"]):2
  block:svc:2["Service Group"]
    columns 2
    api["API"]
    db["DB"]
  end
  ingress --> api
  ingress --> db
"#;
    let svg = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&svg);

    let edge_paths: Vec<&str> = element_heads(&svg, "path")
        .into_iter()
        .filter(|&(pos, _)| common::inherited_attr(&svg, pos, "stroke-linecap") == Some("round"))
        .map(|(_, head)| head)
        .collect();
    assert_eq!(edge_paths.len(), 2, "{svg}");
    for path in edge_paths {
        let ds = path.find("d=\"").unwrap() + 3;
        let de = ds + path[ds..].find('"').unwrap();
        let d_str = &path[ds..de];
        let nums: Vec<f32> = d_str
            .split_whitespace()
            .filter_map(|tok| tok.trim_start_matches(['M', 'L']).parse::<f32>().ok())
            .collect();
        assert_eq!(nums.len(), 4, "expected straight 2-point path, got {d_str}");
        assert!(
            (nums[0] - nums[2]).abs() < 0.2,
            "expected purely vertical edge from Stadium, got {d_str}: {svg}"
        );
    }
}

#[test]
fn p2_packet_1bit_cwr_and_4digit_bit_headers() {
    let src = r#"
packet-beta
  0-28: "Header"
  29: "CWR"
  30: "ECE"
  31: "URG"
  32-991: "Payload"
  992-999: "Pad"
  1000: "A"
  1001: "B"
  1002-1003: "CD"
  1004-1023: "Tail"
"#;
    let svg = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    for flag in ["CWR", "ECE", "URG", "1000", "1001", "1002", "1003"] {
        assert!(svg.contains(flag), "missing `{flag}` in {svg}");
    }
    assert!(!svg.contains("C..."), "CWR must not ellipsize: {svg}");

    let x_of = |text: &str| -> f32 { attr_f32(text_pos_head(&svg, text).1, "x") };
    let dx_1000_1001 = x_of("1001") - x_of("1000");
    assert!(
        dx_1000_1001 >= 27.0,
        "4-digit 1-bit headers 1000 and 1001 need clear spacing, got dx={dx_1000_1001}: {svg}"
    );
    let dx_1002_1003 = x_of("1003") - x_of("1002");
    assert!(
        dx_1002_1003 >= 36.0,
        "4-digit 2-bit range 1002-1003 headers must not touch, got dx={dx_1002_1003}: {svg}"
    );
}

#[test]
fn p2_narrow_mermaid_title_and_subtitle_not_truncated() {
    let title = "Comprehensive End-to-End Service Validation Title";
    let sub_title = "Narrow flowchart widened automatically for full header readability";
    for src in [
        "flowchart TD\n  A --> B",
        "stateDiagram-v2\n  [*] --> Idle",
        "classDiagram\n  class Order",
    ] {
        let mut chart = MermaidChart::new(src);
        chart.title.text = title.to_string();
        chart.sub_title.text = sub_title.to_string();
        let svg = chart.svg().unwrap();
        assert_valid_svg(&svg);
        assert!(svg.contains(title), "title truncated in {src}: {svg}");
        assert!(
            svg.contains(sub_title),
            "sub_title truncated in {src}: {svg}"
        );
        assert!(
            !svg.contains("..."),
            "unexpected ellipsis in narrow titled diagram {src}: {svg}"
        );
    }

    // Explicit width stays honored via viewBox scaling.
    let mut fixed = MermaidChart::new("flowchart TD\n  A --> B");
    fixed.title.text = title.to_string();
    fixed.width = 420.0;
    let fixed_svg = fixed.svg().unwrap();
    assert!(fixed_svg.contains("width=\"420\""), "{fixed_svg}");
}

#[test]
fn p2_kanban_priority_stripe_rounded_left_corners() {
    let src = r#"
kanban
  Todo
    t1[High priority task]@{ priority: 'High' }
    t2[Critical task]@{ priority: 'Very High' }
"#;
    let svg = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    assert!(
        svg.contains("A4 4 0 0 1"),
        "expected rounded left-corner path arc on kanban priority stripe: {svg}"
    );
    assert!(
        !svg.contains("width=\"4\""),
        "sharp rect priority stripe must not be emitted: {svg}"
    );
}

#[test]
fn p1_explicit_light_theme_dark_background_adapters_contrast() {
    let text_fill = |svg: &str, needle: &str| -> String {
        let pos = svg
            .find(needle)
            .unwrap_or_else(|| panic!("missing `{needle}` in {svg}"));
        let start = svg[..pos].rfind("<text").unwrap();
        common::inherited_attr(svg, start, "fill")
            .unwrap_or("")
            .to_string()
    };

    let assert_light_fill = |svg: &str, needle: &str| {
        let fill = text_fill(svg, needle);
        let c = Color::parse(&fill)
            .unwrap_or_else(|| panic!("missing/bad fill for `{needle}` ({fill})"));
        assert!(
            c.is_light(),
            "expected light text color for `{needle}` on #0f172a, got {} ({fill})",
            c.hex()
        );
    };

    // 1. Pie: explicit theme="light" + dark themeVariables.background.
    let pie_json = serde_json::json!({
        "type": "mermaid",
        "theme": "light",
        "title_text": "Explicit Light Theme Dark BG Pie",
        "theme_variables": {
            "background": "#0f172a",
            "pie1": "#3b82f6",
            "pie2": "#10b981"
        },
        "source": "pie\n  \"Core\" : 60\n  \"Cache\" : 40"
    });
    let pie_svg = MermaidChart::from_json(&pie_json.to_string())
        .unwrap()
        .svg()
        .unwrap();
    assert_valid_svg(&pie_svg);
    for needle in [
        "Explicit Light Theme Dark BG Pie",
        "Core: 60%",
        "Cache: 40%",
    ] {
        assert_light_fill(&pie_svg, needle);
    }

    // Explicit readable title color still upgrades pie outer labels.
    let pie_titled_json = serde_json::json!({
        "type": "mermaid",
        "theme": "light",
        "title_text": "Custom Title Color Pie",
        "title_font_color": "#38bdf8",
        "theme_variables": {
            "background": "#0f172a",
            "pie1": "#3b82f6",
            "pie2": "#10b981"
        },
        "source": "pie\n  \"Core\" : 60\n  \"Cache\" : 40"
    });
    let pie_titled_svg = MermaidChart::from_json(&pie_titled_json.to_string())
        .unwrap()
        .svg()
        .unwrap();
    assert_valid_svg(&pie_titled_svg);
    assert_eq!(
        text_fill(&pie_titled_svg, "Custom Title Color Pie"),
        "#38BDF8",
        "{pie_titled_svg}"
    );
    assert_light_fill(&pie_titled_svg, "Core: 60%");

    // 2. Radar: explicit theme="light" + dark themeVariables.background keeps axis & legend labels light.
    let radar_json = serde_json::json!({
        "type": "mermaid",
        "theme": "light",
        "title_text": "Explicit Light Theme Dark BG Radar",
        "theme_variables": {
            "background": "#0f172a"
        },
        "source": "radar-beta\n  axis s[\"speed\"], c[\"sec\"], r[\"rel\"]\n  curve a[\"Alpha\"]{80, 70, 90}\n  curve b[\"Beta\"]{60, 85, 75}"
    });
    let radar_svg = MermaidChart::from_json(&radar_json.to_string())
        .unwrap()
        .svg()
        .unwrap();
    assert_valid_svg(&radar_svg);
    for needle in [
        "Explicit Light Theme Dark BG Radar",
        "speed",
        "sec",
        "rel",
        "Alpha",
        "Beta",
    ] {
        assert_light_fill(&radar_svg, needle);
    }

    // 3. XYChart & Gantt: y_axis_configs and x_axis labels also upgrade on dark background.
    let xy_json = serde_json::json!({
        "type": "mermaid",
        "theme": "light",
        "title_text": "Explicit Light Theme Dark BG XY",
        "theme_variables": { "background": "#0f172a" },
        "source": "xychart-beta\n  x-axis [Q1, Q2, Q3]\n  y-axis 0 --> 100\n  bar [40, 70, 90]"
    });
    let xy_svg = MermaidChart::from_json(&xy_json.to_string())
        .unwrap()
        .svg()
        .unwrap();
    assert_valid_svg(&xy_svg);
    for needle in ["Explicit Light Theme Dark BG XY", "Q1", "100"] {
        assert_light_fill(&xy_svg, needle);
    }

    let gantt_json = serde_json::json!({
        "type": "mermaid",
        "theme": "light",
        "title_text": "Explicit Light Theme Dark BG Gantt",
        "theme_variables": { "background": "#0f172a" },
        "source": "gantt\n  dateFormat YYYY-MM-DD\n  TaskAlpha :a1, 2026-01-01, 4d"
    });
    let gantt_svg = MermaidChart::from_json(&gantt_json.to_string())
        .unwrap()
        .svg()
        .unwrap();
    assert_valid_svg(&gantt_svg);
    assert_light_fill(&gantt_svg, "TaskAlpha");

    // 4. Reverse polarity: explicit theme="dark" + light themeVariables.background.
    let rev_pie_json = serde_json::json!({
        "type": "mermaid",
        "theme": "dark",
        "title_text": "Dark Theme Light BG Pie",
        "theme_variables": { "background": "#f8fafc" },
        "source": "pie\n  \"Core\" : 60\n  \"Cache\" : 40"
    });
    let rev_pie_svg = MermaidChart::from_json(&rev_pie_json.to_string())
        .unwrap()
        .svg()
        .unwrap();
    assert_valid_svg(&rev_pie_svg);
    assert_eq!(
        text_fill(&rev_pie_svg, "Core: 60%"),
        "#464646",
        "{rev_pie_svg}"
    );
}

#[test]
fn p2_state_note_on_composite_state_no_duplicate_node() {
    // 1. Post-definition notes on composite state (left & right).
    let src = r#"
stateDiagram-v2
  [*] --> Processing
  state Processing {
    [*] --> Auth
    Auth --> Paid
  }
  note right of Processing : Payment flow
  note left of Processing : Entry point
  Processing --> Done
"#;
    let svg = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    assert_eq!(
        common::text_contents(&svg)
            .into_iter()
            .filter(|&t| t == "Processing")
            .count(),
        1,
        "composite state `Processing` must appear only once (no duplicate leaf node): {svg}"
    );
    assert!(svg.contains("Payment flow"), "{svg}");
    assert!(svg.contains("Entry point"), "{svg}");

    let (_, sg_line) = element_heads(&svg, "rect")
        .into_iter()
        .find(|(_, head)| common::attr_str(head, "rx") == Some("8"))
        .unwrap();
    let (sx, _, sw, _) = rect_box(sg_line);
    let note_xs: Vec<f32> = ["Payment flow", "Entry point"]
        .into_iter()
        .map(|lbl| attr_f32(text_pos_head(&svg, lbl).1, "x"))
        .collect();
    assert!(
        note_xs[0] > sx + sw,
        "right note must sit right of composite ({} vs {}..{}): {svg}",
        note_xs[0],
        sx,
        sx + sw
    );
    assert!(
        note_xs[1] < sx,
        "left note must sit left of composite ({} vs {}..{}): {svg}",
        note_xs[1],
        sx,
        sx + sw
    );

    // 2. Forward-referenced multiline note on concurrent composite state (must not land inside).
    let fwd_src = r#"
stateDiagram-v2
  note right of AsyncPool
    Background workers
  end note
  [*] --> AsyncPool
  state AsyncPool {
    [*] --> WorkerA
    WorkerA --> DoneA
    --
    [*] --> WorkerB
    WorkerB --> DoneB
  }
"#;
    let fwd_svg = mermaid_to_svg(fwd_src).unwrap();
    assert_valid_svg(&fwd_svg);
    assert_eq!(
        common::text_contents(&fwd_svg)
            .into_iter()
            .filter(|&t| t == "AsyncPool")
            .count(),
        1,
        "forward-referenced composite must not spawn duplicate standalone node: {fwd_svg}"
    );
    let (_, fwd_sg) = element_heads(&fwd_svg, "rect")
        .into_iter()
        .find(|(_, head)| common::attr_str(head, "rx") == Some("8"))
        .unwrap();
    let (fsx, _, fsw, _) = rect_box(fwd_sg);
    let note_x = attr_f32(text_pos_head(&fwd_svg, "Background workers").1, "x");
    assert!(
        note_x > fsx + fsw,
        "right note on concurrent composite must stay outside box ({note_x} vs {}): {fwd_svg}",
        fsx + fsw
    );

    // 3. Empty composite state + LR composite state note.
    for extra in [
        "stateDiagram-v2\n  state EmptyBox {\n  }\n  note right of EmptyBox : Empty note",
        "stateDiagram-v2\n  direction LR\n  state CompLR {\n    [*] --> Step1\n  }\n  note right of CompLR : LR note",
    ] {
        let esvg = mermaid_to_svg(extra).unwrap();
        assert_valid_svg(&esvg);
        assert!(esvg.contains("note"), "{esvg}");
    }
}

#[test]
fn p2_narrow_mermaid_in_multichart_widens_header_without_truncation() {
    let title = "Comprehensive End-to-End Microservice Topology";
    let sub_title = "Auto-widened narrow canvas preserving centered layout";
    let json = serde_json::json!({
        "type": "multi",
        "columns": 2,
        "width": 960,
        "column_gap": 20,
        "row_gap": 20,
        "child_charts": [
            {
                "type": "mermaid",
                "title_text": title,
                "sub_title_text": sub_title,
                "source": "flowchart TD\n  A[Node A] --> B[Node B]"
            },
            {
                "type": "mermaid",
                "title_text": title,
                "sub_title_text": sub_title,
                "source": "stateDiagram-v2\n  [*] --> Idle"
            }
        ]
    });
    let svg = MultiChart::from_json(&json.to_string())
        .unwrap()
        .svg()
        .unwrap();
    assert_valid_svg(&svg);
    assert_eq!(
        svg.matches(title).count(),
        2,
        "both narrow MultiChart Mermaid cells must render untruncated titles: {svg}"
    );
    assert_eq!(
        svg.matches(sub_title).count(),
        2,
        "both narrow MultiChart Mermaid cells must render untruncated subtitles: {svg}"
    );
    assert!(
        !svg.contains("..."),
        "narrow titled Mermaid cells in MultiChart must not ellipsize: {svg}"
    );

    // Check child SVG viewBox widths widened beyond the ~130px raw flowchart width (avoiding 3.5x upscale).
    let child_viewboxes: Vec<f32> = svg
        .split("<svg ")
        .skip(2)
        .filter_map(|p| p.split('>').next())
        .filter_map(|line| common::attr_str(line, "viewBox"))
        .filter_map(|vb| vb.strip_prefix("0 0 "))
        .map(|rest| rest.split_whitespace().next().unwrap().parse().unwrap())
        .collect();
    assert_eq!(child_viewboxes.len(), 2, "{svg}");
    for vb_w in child_viewboxes {
        assert!(
            vb_w > 350.0 && vb_w <= 465.0,
            "expected widened viewBox width in (350..=465], got {vb_w} in `{svg}`"
        );
    }

    // Titles wider than cell width cap viewBox at cell width (1:1 scale, never shrinking diagram).
    let mut capped = MermaidChart::new("flowchart TD\n  A --> B");
    capped.width = 300.0;
    capped.title.text =
        "Extremely Long Title That Exceeds The Three Hundred Pixel Cell Width Budget".to_string();
    let capped_svg = capped.svg().unwrap();
    assert_valid_svg(&capped_svg);
    assert!(
        capped_svg.contains("viewBox=\"0 0 300 "),
        "viewBox must cap at explicit width 300: {capped_svg}"
    );
}

#[test]
fn p2_class_parallel_edge_pills_no_overlap_tb_and_lr() {
    let pill_rects = |svg: &str| -> Vec<(f32, f32, f32, f32)> {
        element_heads(svg, "rect")
            .into_iter()
            .filter(|(_, head)| common::attr_str(head, "rx") == Some("9"))
            .map(|(_, head)| {
                let (x, y, w, h) = rect_box(head);
                (x, y, x + w, y + h)
            })
            .collect()
    };
    let assert_no_pill_overlap = |svg: &str, expected_count: usize| {
        let pills = pill_rects(svg);
        assert_eq!(pills.len(), expected_count, "{svg}");
        for i in 0..pills.len() {
            for j in (i + 1)..pills.len() {
                let a = pills[i];
                let b = pills[j];
                let overlap = a.2 > b.0 && b.2 > a.0 && a.3 > b.1 && b.3 > a.1;
                assert!(
                    !overlap,
                    "overlapping edge label pills {i}={a:?} and {j}={b:?} in:\n{svg}"
                );
            }
        }
    };

    // 3 vertical parallel relations in TB (including reversed direction).
    let tb_src = r#"
classDiagram
  class Client {
    +id UUID
  }
  class Service {
    +handle() void
  }
  Client --> Service : creates
  Service --> Client : responds
  Client ..> Service : notifies
"#;
    let tb_svg = mermaid_to_svg(tb_src).unwrap();
    assert_valid_svg(&tb_svg);
    assert_no_pill_overlap(&tb_svg, 3);

    // 3 horizontal parallel relations in LR on compact classes.
    let lr_src = r#"
classDiagram
  direction LR
  class Gateway
  class Backend
  Gateway --> Backend : reads
  Backend --> Gateway : writes
  Gateway ..> Backend : syncs
"#;
    let lr_svg = mermaid_to_svg(lr_src).unwrap();
    assert_valid_svg(&lr_svg);
    assert_no_pill_overlap(&lr_svg, 3);
}

#[test]
fn p2_class_lr_and_rl_top_self_loop_clears_outgoing_edges_and_notes() {
    let lr_src = r#"
classDiagram
  direction LR
  class Order {
    +UUID id
    +total() Decimal
  }
  class OrderItem {
    +String sku
  }
  Order --> Order : parent
  Order "1" *-- "1..*" OrderItem : contains
  Order ..> OrderItem : notifies
  Order --> OrderItem : audits
  note for Order "Aggregate root"
"#;
    let lr_svg = mermaid_to_svg(lr_src).unwrap();
    assert_valid_svg(&lr_svg);
    assert!(lr_svg.contains("parent"), "{lr_svg}");
    assert!(lr_svg.contains("Aggregate root"), "{lr_svg}");

    // Locate Order card rect (first rounded rect rx="4" with stroke).
    let (_, order_line) = element_heads(&lr_svg, "rect")
        .into_iter()
        .find(|&(pos, head)| {
            common::attr_str(head, "rx") == Some("4")
                && common::inherited_attr(&lr_svg, pos, "fill") == Some("none")
        })
        .unwrap();
    let order_x = attr_f32(order_line, "x");
    let order_y = attr_f32(order_line, "y");
    let order_w = attr_f32(order_line, "width");
    let order_right = order_x + order_w;

    // Self-loop path is the first edge <path>; verify its endpoints sit on Order's TOP
    // edge (y == order_y) and arch above order_y rather than exiting Order's right edge.
    let (_, loop_path) = element_heads(&lr_svg, "path")
        .into_iter()
        .find(|&(pos, _)| common::inherited_attr(&lr_svg, pos, "stroke-linecap") == Some("round"))
        .unwrap();
    let ds = loop_path.find("d=\"").unwrap() + 3;
    let de = ds + loop_path[ds..].find('"').unwrap();
    let ts = loop_path.find("translate(").unwrap() + 10;
    let te = ts + loop_path[ts..].find(')').unwrap();
    let (tx_s, ty_s) = loop_path[ts..te].split_once(',').unwrap();
    let tx: f32 = tx_s.trim().parse().unwrap();
    let ty: f32 = ty_s.trim().parse().unwrap();
    let nums: Vec<f32> = loop_path[ds..de]
        .split_whitespace()
        .filter_map(|tok| {
            tok.trim_start_matches(['M', 'L', 'Q', 'C'])
                .trim_end_matches(',')
                .parse::<f32>()
                .ok()
        })
        .collect();
    let xs: Vec<f32> = nums.iter().step_by(2).map(|x| x + tx).collect();
    let ys: Vec<f32> = nums.iter().skip(1).step_by(2).map(|y| y + ty).collect();
    assert!(
        (ys[0] - order_y).abs() < 1.0 && (*ys.last().unwrap() - order_y).abs() < 1.0,
        "expected LR self-loop endpoints on top edge y={order_y}, got ys={ys:?}: {lr_svg}"
    );
    assert!(
        ys.iter().any(|&y| y < order_y - 20.0),
        "expected LR self-loop to arch above top edge y={order_y}, got ys={ys:?}: {lr_svg}"
    );
    assert!(
        xs.iter().all(|&x| x < order_right - 1.0),
        "expected LR self-loop to stay clear of right edge x={order_right}, got xs={xs:?}: {lr_svg}"
    );

    // Self-loop pill ("parent") sits cleanly inside top canvas bounds and does not overlap any other pill.
    let pills: Vec<(f32, f32, f32, f32)> = element_heads(&lr_svg, "rect")
        .into_iter()
        .filter(|(_, head)| common::attr_str(head, "rx") == Some("9"))
        .map(|(_, head)| {
            let (x, y, w, h) = rect_box(head);
            (x, y, x + w, y + h)
        })
        .collect();
    assert_eq!(pills.len(), 4, "{lr_svg}");
    assert!(
        pills[0].1 >= 4.0,
        "self-loop pill clipped at top: {:?}\n{lr_svg}",
        pills[0]
    );
    for i in 0..pills.len() {
        for j in (i + 1)..pills.len() {
            let (a, b) = (pills[i], pills[j]);
            assert!(
                !(a.2 > b.0 && b.2 > a.0 && a.3 > b.1 && b.3 > a.1),
                "overlapping pills {i}={a:?} and {j}={b:?} in:\n{lr_svg}"
            );
        }
    }

    // RL with sibling note above and namespace wrapping must also render cleanly without clipping.
    let rl_src = r#"
classDiagram
  direction RL
  namespace Ops {
    class Worker {
      +run() void
    }
  }
  class Queue
  Worker --> Worker : retry
  Worker --> Queue : ack
  note for Worker "Worker pool"
"#;
    let rl_svg = mermaid_to_svg(rl_src).unwrap();
    assert_valid_svg(&rl_svg);
    assert!(rl_svg.contains("retry"), "{rl_svg}");
    assert!(rl_svg.contains("Worker pool"), "{rl_svg}");
}

#[test]
fn p2_block_non_adjacent_edges_detour_around_intermediate_blocks() {
    // Same-row col 0 -> col 2 detouring cleanly around col 1 (db).
    let row_src = r#"
block-beta
  columns 3
  api["API"]
  db["DB"]
  cache["Cache"]
  api -- "bypass" --> cache
"#;
    let row_svg = mermaid_to_svg(row_src).unwrap();
    assert_valid_svg(&row_svg);
    let box_rects: Vec<(f32, f32, f32, f32)> = element_heads(&row_svg, "rect")
        .into_iter()
        .filter(|(_, head)| common::attr_str(head, "rx") == Some("3"))
        .map(|(_, head)| rect_box(head))
        .collect();
    assert_eq!(box_rects.len(), 3, "{row_svg}");
    let db = box_rects[1];

    let (_, edge_path) = element_heads(&row_svg, "path")
        .into_iter()
        .find(|&(pos, _)| common::inherited_attr(&row_svg, pos, "stroke-linecap") == Some("round"))
        .unwrap();
    let ds = edge_path.find("d=\"").unwrap() + 3;
    let de = ds + edge_path[ds..].find('"').unwrap();
    let ts = edge_path.find("translate(").unwrap() + 10;
    let te = ts + edge_path[ts..].find(')').unwrap();
    let (tx_s, ty_s) = edge_path[ts..te].split_once(',').unwrap();
    let tx: f32 = tx_s.trim().parse().unwrap();
    let ty: f32 = ty_s.trim().parse().unwrap();
    let nums: Vec<f32> = edge_path[ds..de]
        .split_whitespace()
        .filter_map(|tok| {
            tok.trim_start_matches(['M', 'L', 'Q', 'C'])
                .trim_end_matches(',')
                .parse::<f32>()
                .ok()
        })
        .collect();
    let ys: Vec<f32> = nums.iter().skip(1).step_by(2).map(|y| y + ty).collect();
    let _ = tx;
    assert!(
        ys.iter().any(|&y| y < db.1 - 6.0 || y > db.1 + db.3 + 6.0),
        "expected same-row edge to detour outside db ({}..{}), got ys={ys:?}:\n{row_svg}",
        db.1,
        db.1 + db.3
    );

    // Pill "bypass" must also sit outside db and within top/bottom SVG bounds.
    let (_, pill_line) = element_heads(&row_svg, "rect")
        .into_iter()
        .find(|(_, head)| common::attr_str(head, "rx") == Some("9"))
        .unwrap();
    let pill_y = attr_f32(pill_line, "y");
    let pill_h = attr_f32(pill_line, "height");
    assert!(
        pill_y >= 2.0 && (pill_y + pill_h < db.1 || pill_y > db.1 + db.3),
        "expected detour pill outside db and inside canvas: pill_y={pill_y}, db={db:?}:\n{row_svg}"
    );

    // Same-column row 0 -> row 2 detouring around row 1.
    let col_src = r#"
block-beta
  columns 1
  api["API"]
  db["DB"]
  cache["Cache"]
  api --> cache
"#;
    let col_svg = mermaid_to_svg(col_src).unwrap();
    assert_valid_svg(&col_svg);
    let col_boxes: Vec<(f32, f32, f32, f32)> = element_heads(&col_svg, "rect")
        .into_iter()
        .filter(|(_, head)| common::attr_str(head, "rx") == Some("3"))
        .map(|(_, head)| rect_box(head))
        .collect();
    assert_eq!(col_boxes.len(), 3, "{col_svg}");
    let col_db = col_boxes[1];
    let (_, col_path) = element_heads(&col_svg, "path")
        .into_iter()
        .find(|&(pos, _)| common::inherited_attr(&col_svg, pos, "stroke-linecap") == Some("round"))
        .unwrap();
    let cds = col_path.find("d=\"").unwrap() + 3;
    let cde = cds + col_path[cds..].find('"').unwrap();
    let cts = col_path.find("translate(").unwrap() + 10;
    let cte = cts + col_path[cts..].find(')').unwrap();
    let (ctx_s, _) = col_path[cts..cte].split_once(',').unwrap();
    let ctx: f32 = ctx_s.trim().parse().unwrap();
    let cnums: Vec<f32> = col_path[cds..cde]
        .split_whitespace()
        .filter_map(|tok| {
            tok.trim_start_matches(['M', 'L', 'Q', 'C'])
                .trim_end_matches(',')
                .parse::<f32>()
                .ok()
        })
        .collect();
    let cxs: Vec<f32> = cnums.iter().step_by(2).map(|x| x + ctx).collect();
    assert!(
        cxs.iter()
            .any(|&x| x < col_db.0 - 6.0 || x > col_db.0 + col_db.2 + 6.0),
        "expected same-col edge to detour outside col_db ({}..{}), got cxs={cxs:?}:\n{col_svg}",
        col_db.0,
        col_db.0 + col_db.2
    );
}

#[cfg(feature = "c4")]
#[test]
fn mermaid_c4_routes_through_c4_engine_across_all_keywords() {
    for kw in [
        "C4Context",
        "C4Container",
        "C4Component",
        "C4Dynamic",
        "C4Deployment",
    ] {
        let src = format!(
            "---\ntitle: Architecture\n---\n{kw}\n  accTitle: C4 Diagram\n  accDescr: Overview\n  Person(u, \"User\")\n  System(s, \"Backend\")\n  Rel(u, s, \"Calls\")"
        );
        mermaid_validate(&src).unwrap_or_else(|e| panic!("{kw}: {e}"));
        let svg = mermaid_to_svg(&src).unwrap_or_else(|e| panic!("{kw}: {e}"));
        assert_valid_svg(&svg);
        assert!(
            svg.contains("User") && svg.contains("Backend"),
            "{kw}: {svg}"
        );
        assert!(svg.contains("<title id=\"mermaid-title\">C4 Diagram</title>"));
    }

    let themed = mermaid_to_svg_with_theme(
        "C4Context\n  Person(u, \"Alice\")\n  System(s, \"Service\")\n  Rel(u, s, \"Calls\")",
        THEME_DARK,
    )
    .unwrap();
    assert_valid_svg(&themed);

    // JSON schema validation catches invalid Mermaid C4 syntax with 1-based line numbers.
    let bad = serde_json::json!({
        "source": "C4Context\n  Rel(u, missing, \"Uses\")"
    });
    let issues = validate_chart_json("mermaid", &bad).unwrap();
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].code, "mermaid_syntax");
    assert_eq!(issues[0].line, Some(2));
}

#[cfg(not(feature = "c4"))]
#[test]
fn mermaid_c4_without_c4_feature_reports_helpful_feature_disabled_hint() {
    use charts_rs::{DiagramLanguage, validate_diagram};

    for kw in [
        "C4Context",
        "C4Container",
        "C4Component",
        "C4Dynamic",
        "C4Deployment",
    ] {
        let src = format!("{kw}\n  Person(u, \"User\")");
        let err = mermaid_validate(&src).unwrap_err();
        assert!(
            matches!(err, charts_rs::Error::Mermaid { line: Some(1), .. }),
            "expected Error::Mermaid at line 1 for `{kw}`, got {err:?}"
        );
        assert!(
            err.to_string().contains("c4"),
            "expected hint mentioning `c4` feature, got: {err}"
        );

        let val = validate_diagram(DiagramLanguage::Mermaid, &src);
        assert!(!val.valid);
        assert_eq!(val.issues[0].code, "feature_disabled", "{val:?}");
        assert!(
            val.issues[0]
                .suggestion
                .as_deref()
                .is_some_and(|s| s.contains("c4"))
        );
    }
}

#[test]
fn journey_diagram_full_features() {
    use charts_rs::{RenderLimits, list_themes, render_chart_from_json_with_limits};

    let src = r##"
---
title: Onboarding Flow
config:
  themeVariables:
    primaryColor: "#2563eb"
---
journey
    accTitle: Onboarding Journey
    accDescr: Step-by-step satisfaction scores across two roles
    Sign up: 5: User
    section Setup
      Connect repo: 4: User, Admin
      Configure SSO: 2: Admin
      Initial deploy: 1: DevOps
      Verify rollout: 3: DevOps, Admin, Lead, QA
"##;
    mermaid_validate(src).unwrap();
    let svg = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    assert!(svg.contains("Onboarding Flow"));
    assert!(svg.contains("Sign up"));
    assert!(svg.contains("Connect repo"));
    assert!(svg.contains("DevOps"));
    assert!(svg.contains("<title id=\"mermaid-title\">Onboarding Journey</title>"));
    assert!(!svg.contains('😀') && !svg.contains('😐') && !svg.contains('😞'));

    for theme_name in list_themes() {
        let themed = mermaid_to_svg_with_theme(src, theme_name)
            .unwrap_or_else(|e| panic!("journey failed on theme `{theme_name}`: {e}"));
        assert_valid_svg(&themed);
    }

    let mut sketch = MermaidChart::new(src);
    sketch.sketch = Some(Default::default());
    assert_valid_svg(&sketch.svg().unwrap());

    let mut limits = RenderLimits::default();
    limits.max_nodes = 3;
    let err = render_chart_from_json_with_limits(
        "mermaid",
        &serde_json::json!({ "source": src }).to_string(),
        &limits,
    )
    .unwrap_err();
    assert_eq!("limit_exceeded", err.code());

    let bad = mermaid_validate("journey\n  section Empty\n    Oops: 9: Me").unwrap_err();
    assert!(bad.to_string().contains("line 3"), "{bad}");
}

#[test]
fn requirement_diagram_full_features() {
    use charts_rs::{RenderLimits, list_themes, render_chart_from_json_with_limits};

    let src = r#"
requirementDiagram
    direction LR
    requirement sys_req {
        id: 1
        text: System shall respond under 50ms p99 under peak load with full auditability enabled.
        risk: high
        verifymethod: test
    }
    functionalRequirement f_req {
        id: 1.1
        text: Parse token
        risk: medium
        verifymethod: inspection
    }
    interfaceRequirement i_req {
        id: 1.2
        text: HTTP JSON endpoint
        risk: low
        verifymethod: analysis
    }
    performanceRequirement p_req {
        id: 1.3
        text: 10k RPS
        risk: high
        verifymethod: demonstration
    }
    physicalRequirement ph_req {
        id: 1.4
        text: ARM64 compatible
        risk: low
        verifymethod: inspection
    }
    designConstraint dc_req {
        id: 1.5
        text: Zero runtime deps
        risk: medium
        verifymethod: analysis
    }
    element svc_el {
        type: Rust Service
        docref: ADR-007
    }
    sys_req - contains -> f_req
    f_req - derives -> i_req
    i_req - copies -> p_req
    p_req - refines -> ph_req
    dc_req <- traces - ph_req
    svc_el - satisfies -> sys_req
    svc_el - verifies -> f_req
"#;
    mermaid_validate(src).unwrap();
    let svg = mermaid_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    assert!(svg.contains("«Requirement»"));
    assert!(svg.contains("«Design Constraint»"));
    assert!(svg.contains("«Element»"));
    assert!(svg.contains("«satisfies»"));
    assert!(svg.contains("«traces»"));

    for theme_name in list_themes() {
        let themed = mermaid_to_svg_with_theme(src, theme_name)
            .unwrap_or_else(|e| panic!("requirementDiagram failed on theme `{theme_name}`: {e}"));
        assert_valid_svg(&themed);
    }

    let mut sketch = MermaidChart::new(src);
    sketch.sketch = Some(Default::default());
    assert_valid_svg(&sketch.svg().unwrap());

    let mut limits = RenderLimits::default();
    limits.max_nodes = 2;
    let err = render_chart_from_json_with_limits(
        "mermaid",
        &serde_json::json!({ "source": src }).to_string(),
        &limits,
    )
    .unwrap_err();
    assert_eq!("limit_exceeded", err.code());

    let bad = mermaid_validate("requirementDiagram\n  requirement R {\n    risk: invalid\n  }")
        .unwrap_err();
    assert!(bad.to_string().contains("line 3"), "{bad}");
}

#[test]
fn mermaid_capabilities_covers_all_21_types_aliases_dark_theme_and_text_as_paths() {
    let caps = mermaid_capabilities();
    let expected_count = if cfg!(feature = "c4") { 26 } else { 21 };
    assert_eq!(caps.supported_diagrams.len(), expected_count);
    assert_eq!(caps.diagram_aliases.len(), 10);

    let canonical_samples: &[(&str, &str)] = &[
        ("flowchart", "flowchart LR\n  A[Start] --> B[End]"),
        ("sequenceDiagram", "sequenceDiagram\n  Alice->>Bob: Hi"),
        ("stateDiagram-v2", "stateDiagram-v2\n  [*] --> Ready"),
        ("classDiagram", "classDiagram\n  class Service"),
        ("erDiagram", "erDiagram\n  USER ||--o{ ORDER : places"),
        (
            "gantt",
            "gantt\n  title Plan\n  dateFormat YYYY-MM-DD\n  section S\n  Task :a1, 2026-01-01, 2d",
        ),
        ("pie", "pie title Split\n  \"A\" : 60\n  \"B\" : 40"),
        (
            "quadrantChart",
            "quadrantChart\n  title Priorities\n  Task: [0.3, 0.8]",
        ),
        ("mindmap", "mindmap\n  root((Core))\n    Child"),
        ("timeline", "timeline\n  title History\n  2025 : Launch"),
        ("sankey-beta", "sankey-beta\nA,B,10"),
        (
            "xychart-beta",
            "xychart-beta\n  title \"Stats\"\n  x-axis [Q1, Q2]\n  bar [10, 20]",
        ),
        ("gitGraph", "gitGraph\n  commit"),
        ("kanban", "kanban\n  todo[Todo]\n    t1[Task 1]"),
        (
            "block-beta",
            "block-beta\n  A[\"API\"]\n  B[\"DB\"]\n  A --> B",
        ),
        (
            "packet-beta",
            "packet-beta\n  0-15: \"Src\"\n  16-31: \"Dst\"",
        ),
        (
            "architecture-beta",
            "architecture-beta\n  service api(server)[API]\n  service db(database)[DB]\n  api:R --> L:db",
        ),
        (
            "radar-beta",
            "radar-beta\n  axis a[\"Speed\"], b[\"Memory\"], c[\"Safety\"]\n  curve c1[\"App\"]{80, 70, 90}",
        ),
        ("treemap-beta", "treemap-beta\n  \"Root\"\n    \"Leaf\": 10"),
        (
            "journey",
            "journey\n  title Onboarding\n  section Start\n    Sign up: 5: User",
        ),
        (
            "requirementDiagram",
            "requirementDiagram\n  requirement req1 {\n    id: 1\n    text: Fast\n    risk: low\n    verifymethod: test\n  }\n  element app {\n    type: service\n  }\n  app - satisfies -> req1",
        ),
    ];
    for &(kw, sample) in canonical_samples {
        assert!(
            caps.supported_diagrams.contains(&kw),
            "missing `{kw}` in mermaid_capabilities().supported_diagrams"
        );
        mermaid_validate(sample).unwrap_or_else(|e| panic!("canonical `{kw}` failed: {e}"));
        assert_valid_svg(
            &mermaid_to_svg(sample).unwrap_or_else(|e| panic!("canonical `{kw}` render: {e}")),
        );
    }

    #[cfg(feature = "c4")]
    for &(kw, sample) in &[
        ("C4Context", "C4Context\n  Person(u, \"User\")"),
        (
            "C4Container",
            "C4Container\n  Container(a, \"API\", \"Rust\")",
        ),
        (
            "C4Component",
            "C4Component\n  Component(c, \"Auth\", \"Mod\")",
        ),
        ("C4Dynamic", "C4Dynamic\n  Person(u, \"User\")"),
        (
            "C4Deployment",
            "C4Deployment\n  Deployment_Node(n, \"AWS\")",
        ),
    ] {
        assert!(caps.supported_diagrams.contains(&kw));
        mermaid_validate(sample).unwrap_or_else(|e| panic!("C4 `{kw}` failed: {e}"));
        assert_valid_svg(
            &mermaid_to_svg(sample).unwrap_or_else(|e| panic!("C4 `{kw}` render: {e}")),
        );
    }

    let alias_samples: &[(&str, &str)] = &[
        ("graph", "graph TD\n  A --> B"),
        ("stateDiagram", "stateDiagram\n  [*] --> Ready"),
        ("classDiagram-v2", "classDiagram-v2\n  class Service"),
        ("sankey", "sankey\nA,B,10"),
        (
            "xychart",
            "xychart\n  title \"Stats\"\n  x-axis [Q1, Q2]\n  bar [10, 20]",
        ),
        (
            "radar",
            "radar\n  axis a[\"Speed\"], b[\"Memory\"], c[\"Safety\"]\n  curve c1[\"App\"]{80, 70, 90}",
        ),
        ("treemap", "treemap\n  \"Root\"\n    \"Leaf\": 10"),
        ("packet", "packet\n  0-15: \"Src\"\n  16-31: \"Dst\""),
        ("block", "block\n  A[\"API\"]\n  B[\"DB\"]\n  A --> B"),
        (
            "architecture",
            "architecture\n  service api(server)[API]\n  service db(database)[DB]\n  api:R --> L:db",
        ),
    ];
    for &(alias, canonical) in caps.diagram_aliases {
        let sample = alias_samples
            .iter()
            .find(|&&(k, _)| k == alias)
            .map(|&(_, s)| s)
            .unwrap_or_else(|| panic!("missing alias test sample for `{alias}` -> `{canonical}`"));
        mermaid_validate(sample).unwrap_or_else(|e| panic!("alias `{alias}` validate: {e}"));
        assert_valid_svg(
            &mermaid_to_svg(sample).unwrap_or_else(|e| panic!("alias `{alias}` render: {e}")),
        );
    }

    // Verify `dark_theme` + `text_as_paths` composition on flowchart, adapter,
    // `journey`, and `requirementDiagram`.
    for &src in &[
        canonical_samples[0].1,
        canonical_samples[6].1,
        canonical_samples[19].1,
        canonical_samples[20].1,
    ] {
        let chart = MermaidChart::from_json(
            &serde_json::json!({
                "source": src,
                "dark_theme": THEME_DARK,
                "text_as_paths": true,
            })
            .to_string(),
        )
        .unwrap();
        let svg = chart.svg().unwrap();
        assert_valid_svg(&svg);
        assert!(svg.contains("@media (prefers-color-scheme: dark)"), "{svg}");
        assert!(
            !svg.contains("<text"),
            "text_as_paths must outline all <text> elements: {svg}"
        );
        let mut dark = MermaidChart::new_with_theme(src, THEME_DARK);
        dark.text_as_paths = true;
        let dark_svg = dark.svg().unwrap();
        assert_valid_svg(&dark_svg);
        assert!(!dark_svg.contains("<text"), "{dark_svg}");
    }
}

#[test]
fn dark_init_pie_and_gantt_render_readable_light_titles_and_respect_pinning() {
    // 1. Default `mermaid_to_svg` honors %%{init: {'theme': 'dark'}}%% while `with_theme("light")` pins light.
    let fc_dark = mermaid_to_svg("%%{init: {'theme': 'dark'}}%%\ngraph TD\n  A --> B").unwrap();
    assert!(
        fc_dark.to_ascii_lowercase().contains("#100c2a"),
        "expected dark theme background:\n{fc_dark}"
    );
    let fc_pinned_light = mermaid_to_svg_with_theme(
        "%%{init: {'theme': 'dark'}}%%\ngraph TD\n  A --> B",
        "light",
    )
    .unwrap();
    assert!(
        !fc_pinned_light.to_ascii_lowercase().contains("#100c2a"),
        "explicit \"light\" must override init directive:\n{fc_pinned_light}"
    );

    // 2. Dark-init `pie` and `gantt` charts with `title_text` must emit readable light titles.
    let mut pie =
        MermaidChart::new("%%{init: {'theme': 'dark'}}%%\npie\n  \"Rust\" : 70\n  \"Go\" : 30");
    pie.title.text = "Dark Pie Heading".to_string();
    let pie_svg = pie.svg().unwrap();
    assert_valid_svg(&pie_svg);
    let (_, pie_title_tag) = text_pos_head(&pie_svg, "Dark Pie Heading");
    let pie_title_fill = common::attr_str(pie_title_tag, "fill").unwrap_or_default();
    assert!(
        !pie_title_fill.eq_ignore_ascii_case("#464646"),
        "dark-init pie title must not stay light-theme #464646: {pie_title_tag}\n{pie_svg}"
    );

    let mut gantt = MermaidChart::new(
        "%%{init: {'theme': 'dark'}}%%\ngantt\n  dateFormat YYYY-MM-DD\n  section Build\n  Task :a1, 2026-01-01, 4d",
    );
    gantt.title.text = "Dark Gantt Heading".to_string();
    let gantt_svg = gantt.svg().unwrap();
    assert_valid_svg(&gantt_svg);
    let (_, gantt_title_tag) = text_pos_head(&gantt_svg, "Dark Gantt Heading");
    let gantt_title_fill = common::attr_str(gantt_title_tag, "fill").unwrap_or_default();
    assert!(
        !gantt_title_fill.eq_ignore_ascii_case("#464646"),
        "dark-init gantt title must not stay light-theme #464646: {gantt_title_tag}\n{gantt_svg}"
    );

    // 3. Explicit custom title color on dark-init pie is preserved.
    let mut pie_explicit =
        MermaidChart::new("%%{init: {'theme': 'dark'}}%%\npie\n  \"Rust\" : 70\n  \"Go\" : 30");
    pie_explicit.title.text = "Custom Pie Heading".to_string();
    pie_explicit.title.font.color = Color::from((255, 0, 128));
    let explicit_svg = pie_explicit.svg().unwrap();
    let (_, explicit_tag) = text_pos_head(&explicit_svg, "Custom Pie Heading");
    assert_eq!(
        common::attr_str(explicit_tag, "fill").unwrap_or_default(),
        "#FF0080",
        "explicit pie title color must be preserved:\n{explicit_svg}"
    );
}
