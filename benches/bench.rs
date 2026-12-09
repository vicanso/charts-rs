#[cfg(feature = "d2")]
use charts_rs::d2_to_svg;
#[cfg(feature = "dot")]
use charts_rs::dot_to_svg;
#[cfg(feature = "mermaid")]
use charts_rs::mermaid_to_svg;
use charts_rs::{
    BarChart, Box, DEFAULT_FONT_FAMILY, GraphChart, GraphLink, GraphNode, LegendCategory,
    LineChart, PieChart, SankeyChart, SeriesCategory, TableChart, measure_text_width_family,
};
#[cfg(feature = "png")]
use charts_rs::{svg_to_png, svg_to_png_with_size};
use criterion::{Criterion, criterion_group, criterion_main};
use std::hint::black_box;

fn measure_text_benchmark(c: &mut Criterion) {
    c.bench_function("measure text", |b| {
        b.iter(|| measure_text_width_family(DEFAULT_FONT_FAMILY, 14.0, "Hello World!").unwrap())
    });
}

fn make_bar_chart() -> BarChart {
    let mut bar_chart = BarChart::new(
        vec![
            (
                "Email",
                vec![120.0, 132.0, 101.0, 134.0, 90.0, 230.0, 210.0],
            )
                .into(),
            (
                "Union Ads",
                vec![220.0, 182.0, 191.0, 234.0, 290.0, 330.0, 310.0],
            )
                .into(),
            (
                "Direct",
                vec![320.0, 332.0, 301.0, 334.0, 390.0, 330.0, 320.0],
            )
                .into(),
            (
                "Search Engine",
                vec![820.0, 932.0, 901.0, 934.0, 1290.0, 1330.0, 1320.0],
            )
                .into(),
        ],
        vec![
            "Mon".to_string(),
            "Tue".to_string(),
            "Wed".to_string(),
            "Thu".to_string(),
            "Fri".to_string(),
            "Sat".to_string(),
            "Sun".to_string(),
        ],
    );
    bar_chart.series_list[0].category = Some(SeriesCategory::Line);
    bar_chart.y_axis_configs[0].width = Some(55.0);
    bar_chart.title.text = "Bar Chart".to_string();
    bar_chart.legend.margin = Some(Box {
        top: 35.0,
        bottom: 10.0,
        ..Default::default()
    });
    bar_chart.legend.category = LegendCategory::Rect;
    bar_chart.y_axis_configs[0].formatter = Some("{c} ml".to_string());
    bar_chart.series_list[0].label_show = true;
    bar_chart.series_list[3].label_show = true;
    bar_chart
}

/// A line chart with `points` data points per series: the path is the
/// largest piece of output, so this is where allocation costs show.
fn make_line_chart(points: usize, tooltip: bool) -> LineChart {
    let data: Vec<f32> = (0..points)
        .map(|i| ((i as f32) * 0.1).sin() * 50.0 + 60.0)
        .collect();
    let categories: Vec<String> = (0..points).map(|i| format!("t{i}")).collect();
    let mut chart = LineChart::new(
        vec![("A", data.clone()).into(), ("B", data).into()],
        categories,
    );
    chart.series.smooth = true;
    chart.series.fill = true;
    chart.tooltip.show = tooltip;
    chart.title.text = "Line".to_string();
    chart
}

fn make_table_chart() -> TableChart {
    let mut rows = vec![vec![
        "Name".to_string(),
        "Description".to_string(),
        "Price".to_string(),
    ]];
    for i in 0..40 {
        rows.push(vec![
            format!("Item {i}"),
            "A fairly long description that has to be wrapped over several lines to fit"
                .to_string(),
            format!("{}.99", i * 7),
        ]);
    }
    let mut chart = TableChart::new(rows);
    chart.title.text = "Table".to_string();
    chart
}

fn make_sankey_chart() -> SankeyChart {
    SankeyChart::from_json(
        r##"{
            "nodes": [{"name": "Coal"}, {"name": "Gas"}, {"name": "Solar"}, {"name": "Electricity"},
                      {"name": "Heat"}, {"name": "Residential"}, {"name": "Industrial"}, {"name": "Commercial"}],
            "links": [
                {"source": "Coal", "target": "Electricity", "value": 25},
                {"source": "Coal", "target": "Heat", "value": 10},
                {"source": "Gas", "target": "Electricity", "value": 15},
                {"source": "Gas", "target": "Heat", "value": 20},
                {"source": "Solar", "target": "Electricity", "value": 10},
                {"source": "Electricity", "target": "Residential", "value": 18},
                {"source": "Electricity", "target": "Industrial", "value": 22},
                {"source": "Electricity", "target": "Commercial", "value": 10},
                {"source": "Heat", "target": "Residential", "value": 12},
                {"source": "Heat", "target": "Industrial", "value": 18}
            ]
        }"##,
    )
    .unwrap()
}

fn make_pie_chart() -> PieChart {
    let mut chart = PieChart::new(
        (0..12)
            .map(|i| (format!("Slice {i}").as_str(), vec![10.0 + i as f32 * 3.0]).into())
            .collect(),
    );
    chart.title.text = "Pie".to_string();
    chart
}

fn make_graph_chart() -> GraphChart {
    let nodes: Vec<GraphNode> = (0..60)
        .map(|i| GraphNode {
            name: format!("N{i}"),
            value: (i % 5 + 1) as f32,
            ..Default::default()
        })
        .collect();
    let mut links = Vec::new();
    for i in 0..59 {
        links.push(GraphLink {
            source: format!("N{i}"),
            target: format!("N{}", i + 1),
            value: 1.0,
        });
        if i + 7 < 60 && i % 3 == 0 {
            links.push(GraphLink {
                source: format!("N{i}"),
                target: format!("N{}", i + 7),
                value: 2.0,
            });
        }
    }
    let mut chart = GraphChart::new(nodes, links);
    chart.title.text = "Graph".to_string();
    chart
}

const BAR_JSON: &str = r##"{
    "title_text": "Bar Chart",
    "legend_category": "rect",
    "series_list": [
        {"name": "Email", "label_show": true, "data": [120, 132, 101, 134, 90, 230, 210]},
        {"name": "Union Ads", "data": [220, 182, 191, 234, 290, 330, 310]},
        {"name": "Direct", "data": [320, 332, 301, 334, 390, 330, 320]},
        {"name": "Search Engine", "data": [820, 932, 901, 934, 1290, 1330, 1320]}
    ],
    "x_axis_data": ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
    "y_axis_configs": [{"axis_width": 55, "axis_formatter": "{c} ml"}]
}"##;

fn svg_benchmarks(c: &mut Criterion) {
    let bar = make_bar_chart();
    c.bench_function("bar chart svg", |b| {
        b.iter(|| black_box(&bar).svg().unwrap())
    });
    let line_100 = make_line_chart(100, false);
    c.bench_function("line chart svg (100 points, smooth+fill)", |b| {
        b.iter(|| black_box(&line_100).svg().unwrap())
    });
    let line_1k = make_line_chart(1_000, true);
    c.bench_function("line chart svg (1k points, smooth+fill+tooltip)", |b| {
        b.iter(|| black_box(&line_1k).svg().unwrap())
    });
    let line_10k = make_line_chart(10_000, false);
    c.bench_function("line chart svg (10k points, smooth+fill)", |b| {
        b.iter(|| black_box(&line_10k).svg().unwrap())
    });
    let table = make_table_chart();
    c.bench_function("table chart svg (text wrapping)", |b| {
        b.iter(|| black_box(&table).svg().unwrap())
    });
    let sankey = make_sankey_chart();
    c.bench_function("sankey chart svg (layout)", |b| {
        b.iter(|| black_box(&sankey).svg().unwrap())
    });
    let graph = make_graph_chart();
    c.bench_function("graph chart svg (force layout)", |b| {
        b.iter(|| black_box(&graph).svg().unwrap())
    });
    let pie = make_pie_chart();
    c.bench_function("pie chart svg (paths)", |b| {
        b.iter(|| black_box(&pie).svg().unwrap())
    });
    let mut line_compact = make_line_chart(1_000, true);
    line_compact.compact = true;
    c.bench_function("line chart svg (1k points, compact)", |b| {
        b.iter(|| black_box(&line_compact).svg().unwrap())
    });
    c.bench_function("bar chart from_json", |b| {
        b.iter(|| BarChart::from_json(black_box(BAR_JSON)).unwrap())
    });
}

#[cfg(feature = "mermaid")]
const MERMAID_FLOWCHART: &str = r##"flowchart LR
  Client([Client]) --> GW[API Gateway]
  GW --> Auth{JWT Valid?}
  Auth -->|Yes| Cache[(Redis Cache)]
  Auth -. No .-> Reject([401 Unauthorized])
  subgraph Core [Backend Services]
    Cache -->|Miss| DB[(Primary DB)]
    Cache ==>|Hit| Resp[JSON Response]
    DB --> Resp
  end
  style Client fill:#E0F2FE,stroke:#0284C7,color:#0C4A6E
  style Reject fill:#FEE2E2,stroke:#DC2626,color:#7F1D1D
  classDef ok fill:#DCFCE7,stroke:#16A34A,color:#14532D
  class Resp ok"##;

#[cfg(feature = "mermaid")]
const MERMAID_SEQUENCE: &str = r#"sequenceDiagram
  autonumber
  title Order Checkout
  box rgba(59, 130, 246, 0.14) Edge
    actor User
    participant Web
  end
  participant API
  participant DB
  User->>+Web: Place order
  Web->>+API: POST /orders
  API->>+DB: INSERT order
  alt Payment OK
    DB-->>-API: order_id
    Note over API: Emit OrderCreated
    API-->>-Web: 201 Created
  else Declined
    API-->>Web: 402 Payment Required
  end
  Web-->>-User: Show receipt"#;

#[cfg(feature = "dot")]
const DOT_DIGRAPH: &str = r##"digraph Architecture {
  rankdir=LR;
  nodesep=0.45;
  ranksep=0.75;
  node [shape=box, style="rounded,filled", fontsize=12];
  edge [fontsize=10];

  client [label="Client\nBrowser / SDK", shape=ellipse, fillcolor="#eef2ff", color="#4f46e5"];

  subgraph cluster_edge {
    label="Edge & Auth";
    style="rounded,filled";
    fillcolor="#f8fafc";
    color="#94a3b8";
    gw [label="API Gateway", fillcolor="#dbeafe", color="#2563eb"];
    auth [label="JWT Verify?", shape=diamond, fillcolor="#fef3c7", color="#d97706"];
    gw -> auth [label="check"];
  }

  subgraph cluster_core {
    label="Core Services";
    style="rounded,filled";
    fillcolor="#f0fdf4";
    color="#86efac";
    api [label=<<b>Order Service</b><br/><font point-size="10">gRPC :8080</font>>, fillcolor="#dcfce7", color="#16a34a"];
    schema [shape=none, label=<
      <table border="1" cellborder="1" cellspacing="0" cellpadding="4" bgcolor="#ffffff" color="#0f766e">
        <tr><td bgcolor="#ccfbf1" port="pk"><b>orders_tbl</b></td></tr>
        <tr><td port="id" align="left">+ id: uuid (PK)</td></tr>
        <tr><td port="status" align="left">+ state: enum</td></tr>
      </table>
    >];
    db [label="Primary DB", shape=cylinder, fillcolor="#e0f2fe", color="#0284c7"];
    api -> schema:pk [label="write"];
    schema:id -> db [label="WAL"];
  }

  audit [label="Audit Log", shape=note, fillcolor="#f1f5f9", color="#64748b"];

  client -> gw [label="HTTPS"];
  auth -> api [label="ok"];
  auth -> audit [label="deny", style=dashed, color="#dc2626", constraint=false];
  api -> audit [label="emit", style=dotted];
}"##;

#[cfg(feature = "d2")]
const D2_ARCHITECTURE: &str = r##"
"""
Architecture Banner & Core Flow
"""
direction: right
classes: {
  service: {
    shape: rectangle
    style.border-radius: 6
    style.shadow: true
  }
  store: {
    shape: cylinder
  }
}

client: Web Client { shape: person }
edge: Edge Network {
  cdn: CDN
  waf: WAF { shape: hexagon }
  cdn -> waf: TLS
}
backend: Backend Cluster {
  api: API Server { class: service }
  worker: Queue Worker { class: service }
  mq: Job Queue { shape: queue }
  api -> mq: enqueue { style.stroke-dash: 4 }
  mq -> worker: consume
}
db: Postgres { class: store; style.3d: true }

client -> edge.cdn: HTTPS
edge.waf -> backend.api: Proxy
backend.api -> db: Read/Write
backend.worker -> db: Persist
"##;

#[allow(unused_variables)]
fn diagram_svg_benchmarks(c: &mut Criterion) {
    #[cfg(feature = "mermaid")]
    {
        c.bench_function("mermaid flowchart svg", |b| {
            b.iter(|| mermaid_to_svg(black_box(MERMAID_FLOWCHART)).unwrap())
        });
        c.bench_function("mermaid sequence svg", |b| {
            b.iter(|| mermaid_to_svg(black_box(MERMAID_SEQUENCE)).unwrap())
        });
    }
    #[cfg(feature = "dot")]
    c.bench_function("dot digraph svg", |b| {
        b.iter(|| dot_to_svg(black_box(DOT_DIGRAPH)).unwrap())
    });
    #[cfg(feature = "d2")]
    c.bench_function("d2 architecture svg", |b| {
        b.iter(|| d2_to_svg(black_box(D2_ARCHITECTURE)).unwrap())
    });
}

/// From a finished SVG to the bytes of a PNG: parsing, rasterizing and
/// encoding. The charts are 600 × 400 pixels; these are the numbers of the
/// "Benchmark" section of the README.
#[cfg(feature = "png")]
fn png_benchmark(c: &mut Criterion) {
    let bar = make_bar_chart().svg().unwrap();
    c.bench_function("bar chart png", |b| {
        b.iter(|| svg_to_png(black_box(&bar)).unwrap())
    });
    let line = make_line_chart(100, false).svg().unwrap();
    c.bench_function("line chart png (100 points, smooth+fill)", |b| {
        b.iter(|| svg_to_png(black_box(&line)).unwrap())
    });
    let pie = make_pie_chart().svg().unwrap();
    c.bench_function("pie chart png", |b| {
        b.iter(|| svg_to_png(black_box(&pie)).unwrap())
    });
    let sankey = make_sankey_chart().svg().unwrap();
    c.bench_function("sankey chart png", |b| {
        b.iter(|| svg_to_png(black_box(&sankey)).unwrap())
    });
    // Twice as large each way: 1200 × 800 pixels.
    c.bench_function("bar chart png (1200 x 800)", |b| {
        b.iter(|| svg_to_png_with_size(black_box(&bar), Some(1200), None).unwrap())
    });
    #[cfg(feature = "mermaid")]
    {
        let fc = mermaid_to_svg(MERMAID_FLOWCHART).unwrap();
        c.bench_function("mermaid flowchart png", |b| {
            b.iter(|| svg_to_png(black_box(&fc)).unwrap())
        });
        let seq = mermaid_to_svg(MERMAID_SEQUENCE).unwrap();
        c.bench_function("mermaid sequence png", |b| {
            b.iter(|| svg_to_png(black_box(&seq)).unwrap())
        });
    }
    #[cfg(feature = "dot")]
    {
        let dot = dot_to_svg(DOT_DIGRAPH).unwrap();
        c.bench_function("dot digraph png", |b| {
            b.iter(|| svg_to_png(black_box(&dot)).unwrap())
        });
    }
    #[cfg(feature = "d2")]
    {
        let d2 = d2_to_svg(D2_ARCHITECTURE).unwrap();
        c.bench_function("d2 architecture png", |b| {
            b.iter(|| svg_to_png(black_box(&d2)).unwrap())
        });
    }
}

#[cfg(feature = "png")]
criterion_group!(
    benches,
    measure_text_benchmark,
    svg_benchmarks,
    diagram_svg_benchmarks,
    png_benchmark
);
#[cfg(not(feature = "png"))]
criterion_group!(
    benches,
    measure_text_benchmark,
    svg_benchmarks,
    diagram_svg_benchmarks
);
criterion_main!(benches);
