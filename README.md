# charts-rs

[中文](./README-zh.md) · [Gallery](./docs/gallery.md) · [Try it in the browser](https://charts.vicanso.dev/)

**Charts &amp; Diagrams for Rust, without a browser.** `charts-rs` renders 32 chart types, `MultiChart` compositions, and 8 diagram languages (`mermaid`, `dot`, `dbml`, `wavedrom`, `svgbob`, `plantuml`, `c4`, `d2` — 41 total type names when all features are enabled) as SVG, PDF, PNG, JPEG, WebP, or AVIF, plus 10 source-format transpilers (`sources` feature) — from a few lines of Rust or an ECharts-style JSON document.

[![Crates.io][crates-badge]][crates-url]
[![Apache licensed][apache-badge]][apache-url]
[![Build status](https://github.com/vicanso/charts-rs/actions/workflows/test.yml/badge.svg?branch=main)](https://github.com/vicanso/charts-rs/actions/workflows/test.yml)

[crates-badge]: https://img.shields.io/crates/v/charts-rs.svg
[crates-url]: https://crates.io/crates/charts-rs
[apache-badge]: https://img.shields.io/badge/license-apache2-blue.svg
[apache-url]: https://github.com/vicanso/charts-rs/blob/main/LICENSE

<p align="center">
  <a href="https://github.com/vicanso/charts-rs/blob/main/docs/gallery.md"><img src="https://raw.githubusercontent.com/vicanso/charts-rs/main/asset/image/mix-line-bar.png" width="32%" alt="Bars and a line on two y axes"></a>
  <a href="https://github.com/vicanso/charts-rs/blob/main/docs/gallery.md"><img src="https://raw.githubusercontent.com/vicanso/charts-rs/main/asset/image/map.png" width="32%" alt="Map chart"></a>
  <a href="https://github.com/vicanso/charts-rs/blob/main/docs/gallery.md"><img src="https://raw.githubusercontent.com/vicanso/charts-rs/main/asset/image/chord.png" width="32%" alt="Chord chart"></a>
</p>

<p align="center">
  <a href="https://github.com/vicanso/charts-rs/blob/main/docs/gallery.md"><img src="https://raw.githubusercontent.com/vicanso/charts-rs/main/asset/image/candlestick.png" width="32%" alt="Candlestick chart"></a>
  <a href="https://github.com/vicanso/charts-rs/blob/main/docs/gallery.md#mermaid"><img src="https://raw.githubusercontent.com/vicanso/charts-rs/main/asset/image/mermaid-class.png" width="32%" alt="Mermaid class diagram"></a>
  <a href="https://github.com/vicanso/charts-rs/blob/main/docs/gallery.md#polar-bar"><img src="https://raw.githubusercontent.com/vicanso/charts-rs/main/asset/image/polar-bar-radial.png" width="32%" alt="Radial polar bar chart"></a>
</p>

<p align="center">
  <a href="https://github.com/vicanso/charts-rs/blob/main/docs/gallery.md#mermaid"><img src="https://raw.githubusercontent.com/vicanso/charts-rs/main/asset/image/mermaid-flowchart.png" width="98%" alt="Mermaid flowchart"></a>
</p>

<p align="center">
  <a href="https://github.com/vicanso/charts-rs/blob/main/docs/gallery.md"><b>All 32 chart types, MultiChart &amp; 8 diagram languages →</b></a>
  &nbsp;·&nbsp;
  <a href="https://charts.vicanso.dev/"><b>Try it in the browser →</b></a>
</p>

<details>
<summary><b>▶ Watch 27s showcase video</b> (charts, Mermaid diagrams &amp; theme switching)</summary>

https://github.com/user-attachments/assets/104382e7-1279-4fb1-9598-05c98844fff0

</details>

## Why charts-rs

- **Nothing to install but the crate.** No headless browser, no Node.js: a
  chart is a function call that returns SVG. Made for reports, e-mails, bots
  and dashboards that are rendered on a server.
- **Fast.** An SVG in well under a millisecond, a PNG in a few milliseconds
  ([benchmark](#benchmark)).
- **32 chart types + `MultiChart` + 8 diagram languages** (41 total type
  names), from bars, lines and pies to candlesticks, heatmaps, sankey, gantt
  charts and maps — plus pure-Rust, zero-dependency rendering for 21 Mermaid
  diagrams (`mermaid`), Graphviz DOT (`dot`), DBML (`dbml`), WaveDrom
  (`wavedrom`), svgbob (`svgbob`), PlantUML (`plantuml`), C4 (`c4`), and D2
  (`d2`), plus 10 source-format transpilers (`sources`) — and several of them in
  one picture.
- **Rust or JSON.** A typed API, or a JSON document with the same options.
  Every key is [documented](./docs/json.md) and checked: a typo returns an error
  with a hint instead of silently ignoring options.
- **Built for servers, bots &amp; AI / MCP.** Exposes two-tier
  (`Essential` / `Full`) JSON Schemas, `chart_catalog()`, multi-issue
  validation (`validate_chart_json`), `RenderLimits`, named GeoJSON
  registration (`register_geo_json`), and [`llms.txt`](./llms.txt) for LLM &amp;
  MCP workflows.
- **Themes and fonts.** Ten themes and your own; your own fonts (TTF, OTF,
  TTC), Chinese, Japanese and Korean ones included, for the memory of the
  file.

## Quick start

```toml
[dependencies]
charts-rs = "2"
```

```rust
use charts_rs::BarChart;

let mut chart = BarChart::new(
    vec![
        ("Email", vec![120.0, 132.0, 101.0, 134.0, 90.0]).into(),
        ("Search", vec![220.0, 182.0, 191.0, 234.0, 290.0]).into(),
    ],
    ["Mon", "Tue", "Wed", "Thu", "Fri"].map(String::from).to_vec(),
);
chart.title.text = "Visits".to_string();

let svg = chart.svg().unwrap();
```

The same chart from JSON — what a service gets from a request, or a
configuration file:

```rust
use charts_rs::BarChart;

let chart = BarChart::from_json(
    r#"{
        "title_text": "Visits",
        "x_axis_data": ["Mon", "Tue", "Wed", "Thu", "Fri"],
        "series_list": [
            {"name": "Email", "data": [120, 132, 101, 134, 90]},
            {"name": "Search", "data": [220, 182, 191, 234, 290]}
        ]
    }"#,
)
.unwrap();

let svg = chart.svg().unwrap();
```

As an image, with the `png` feature (`jpeg`, `webp`, `avif`, and vector `pdf` are features
of their own):

```toml
[dependencies]
charts-rs = { version = "2", features = ["png"] }
```

```rust,no_run
use charts_rs::{LineChart, svg_to_png};

let chart = LineChart::from_json(
    r#"{
        "x_axis_data": ["Mon", "Tue", "Wed"],
        "series_list": [{"name": "Email", "data": [120, 132, 101]}]
    }"#,
)
.unwrap();

let png = svg_to_png(&chart.svg().unwrap()).unwrap();
std::fs::write("visits.png", png).unwrap();
```

Or render a Mermaid diagram without a browser (with the `mermaid` feature; see
[Guide](./docs/guide.md#mermaid-diagrams)):

```toml
[dependencies]
charts-rs = { version = "2", features = ["mermaid"] }
```

```rust
# #[cfg(feature = "mermaid")]
# {
use charts_rs::{mermaid_to_svg, mermaid_validate};

let src = "flowchart LR\n  A[Client] --> B{Gateway}\n  B -->|OK| C[(DB)]";
mermaid_validate(src).unwrap();
let svg = mermaid_to_svg(src).unwrap();
assert!(svg.starts_with("<svg"));
# }
```

(For untrusted input, `MermaidChart::allow_links = false` disables SVG `<a>` links — see the [Guide](./docs/guide.md#mermaid-diagrams). All 8 diagram languages (`mermaid`, `dot`, `dbml`, `wavedrom`, `svgbob`, `plantuml`, `c4`, `d2`) share a unified `DiagramLanguage` / `diagram_to_svg` / `validate_diagram` API, and `sources` transpiles 10 structured inputs via `convert_source` — see the [Guide](./docs/guide.md#unified-diagram-language-api).)

## Features

- **Charts**: bar, horizontal bar, line, pie, radar, scatter and bubble,
  candlestick, table (with sparklines in its cells), heatmap, funnel,
  waterfall, calendar, gauge, treemap, box, violin and ridgeline plot,
  sunburst (with icicle and flame), sankey, tree, graph, parallel, theme river,
  histogram, polar bar, chord, gantt, map, lines, bullet, stat (KPI cards),
  timeline, venn, word cloud — and `MultiChart`, which puts several on one
  canvas, their plots lined up one above the other.
- **Mermaid** (optional `mermaid` feature): pure-Rust, zero-extra-dependency
  SVG rendering and syntax validation (`mermaid_validate`) for 21 diagram types
  (`flowchart`, `sequenceDiagram`, `stateDiagram`, `classDiagram`, `erDiagram`,
  `mindmap`, `quadrantChart`, `pie`, `gantt`, `sankey`, `xychart`, `radar`,
  `treemap`, `timeline`, `packet`, `kanban`, `gitGraph`, `block`,
  `architecture`, `journey`, `requirementDiagram`). Inherits active themes, composes in `MultiChart`, and supports
  rounded orthogonal routing, per-subgraph `direction`, frontmatter /
  `%%{init}%%` config, `accTitle` / `accDescr`, v11 shapes, and Markdown labels
  ([Guide](./docs/guide.md#mermaid-diagrams), [Design](./docs/mermaid-design.md)).
- **Graphviz DOT, DBML, WaveDrom, svgbob, PlantUML, C4 &amp; D2** (optional
  zero-dependency features `dot`, `dbml`, `wavedrom`, `svgbob`, `plantuml`, `c4`,
  `d2`): pure-Rust SVG rendering and line-numbered validation for directed and
  undirected DOT graphs, DBML ER schemas, WaveDrom timing waveforms &amp;
  bitfields, svgbob ASCII/Unicode art, PlantUML subset (including C4 stdlib
  routing when `c4` is enabled), C4 architecture (Structurizr DSL, Mermaid C4,
  PlantUML C4), and D2 diagrams ([Guide](./docs/guide.md#unified-diagram-language-api)).
- **Unified diagram API &amp; source transpilers**: always-compiled
  `DiagramLanguage` / `validate_diagram` / `render_diagram` /
  `list_diagram_languages` discovery and rendering across all enabled backends,
  plus optional `sources` feature (`SourceFormat` / `convert_source` /
  `list_source_formats`) for deterministic SQL DDL, Markdown outline, JSON,
  OpenAPI, JSON Schema, GraphQL SDL, Protobuf, `cargo metadata`, `go mod graph`,
  and `package-lock.json` transpilation ([Guide](./docs/guide.md#source-format-transpilers)).
- **Series**: stacked and 100% stacked, bars mixed with lines, two y axes,
  smooth and step lines, areas, bands and error bars, mark lines, points and
  areas, regression curves, marginal histograms, density contours, missing values.
- **Axes**: categories, values, time and logarithmic scales, with titles and
  label formats.
- **Looks**: themes, gradients, a legend on any side, labels that keep out
  of each other's way, SVG animation, hover tooltips, a copyright line or a
  watermark anywhere on the chart.
- **Output**: SVG — compact on request, 20–30% smaller — vector PDF (`pdf` feature),
  PNG, JPEG, WebP or AVIF at any size, or a laid-out component list (`canvas()` /
  `to_components()` / `primitives()`) for native GPU and Canvas renderers.
- **Command line**: `cargo install charts-rs --features cli` gives a `charts-rs` binary that renders `.mmd`, `.dot`/`.gv`, `.dbml`, `.wavedrom`, `.puml`/`.plantuml`/`.iuml`, `.dsl`/`.c4`, `.d2`, `.bob`/`.svgbob`, JSON, `--source-format` inputs, and Markdown files (batch rewriting `mermaid` / `dot` / `graphviz` / `dbml` / `wavedrom` / `svgbob` / `bob` / `plantuml` / `puml` / `c4` / `structurizr` / `d2` / `charts-rs` / `chart` blocks to inline SVG or cached image files, also exposed in Rust via `render_markdown`) to SVG/PDF/PNG/JPEG/WebP/AVIF with mmdc-style flags ([Guide](./docs/guide.md#command-line)).

## Documentation

| | |
|---|---|
| [Guide](./docs/guide.md) | Building charts in Rust and from JSON, axes, labels, fonts, PDF/images, custom backends |
| [JSON reference](./docs/json.md) | Every option of every chart: its type, its default, what it does |
| [llms.txt](./llms.txt) | Compact LLM &amp; MCP-ready reference (APIs, schemas, chart &amp; diagram catalog) |
| [llms-full.txt](./llms-full.txt) | Full LLM bundle (`llms.txt` + Guide + JSON reference, built with `make llms`) |
| [Gallery](./docs/gallery.md) | Every chart type and its variants |
| [Mermaid architecture & design](./docs/mermaid-design.md) | Pure-Rust Mermaid engine architecture, layout engines, and adapter design |
| [Themes](./theme.md) | The ten built-in themes |
| [Maps of China](./asset/geo/china/README.md) | GeoJSON of the provinces of China and of the cities of each, ready for a `MapChart` — in the repository, not in the crate |
| [Examples](./examples) | `cargo run --example bar`, `cargo run --example mermaid --features mermaid`, `cargo run --example showcase --features "mermaid,png"`, and more runnable examples |
| [API docs](https://docs.rs/charts-rs) | The Rust API on docs.rs |
| [Changelog](./CHANGELOG.md) | What changed, and how to move from 1.x to 2.0 |
| [Web demo](https://charts.vicanso.dev/) | Edit the JSON, see the chart ([source](https://github.com/vicanso/charts-rs-web)) |

## Benchmark

The SVG of a chart or diagram is generated in tens of microseconds. Turning
it into a PNG takes about 1–2.5 milliseconds: parsing the SVG, rasterizing and
encoding it. Default 600 × 400 pixel charts (or auto-sized diagrams) on one
thread of an Apple M4 Pro, with Rust 1.100:

| Chart / Diagram | SVG | PNG, from the SVG |
|-----------------|----:|------------------:|
| Bar: 4 series of 7 values, one of them a line, with labels | 12.9 µs | 1.3 ms |
| Line: 2 series of 100 points, smooth and filled | 33.8 µs | 2.5 ms |
| Pie: 12 slices | 13.2 µs | 1.0 ms |
| Sankey: 8 nodes, 10 links | 21.6 µs | 1.1 ms |
| The bar chart at 1200 × 800 pixels | 12.9 µs | 2.5 ms |
| Mermaid flowchart: 7 nodes, 8 edges, subgraph & styles | 21.0 µs | 1.0 ms |
| Mermaid sequence: 4 participants, box, autonumber & alt/else | 18.7 µs | 2.0 ms |
| Graphviz DOT digraph: 7 nodes, 2 clusters, HTML table ports | 45.4 µs | 1.4 ms |
| D2 architecture: 7 nodes, 2 nested containers & shapes | 37.6 µs | 1.2 ms |

These are the numbers of `cargo bench --features "mermaid,dot,d2,png"`
([`benches/bench.rs`](./benches/bench.rs)), which measures larger line charts
(1k/10k points), tables and force graphs as well. They depend on the machine.

## Minimum supported Rust version

charts-rs 2.x builds with Rust 1.92 or newer (edition 2024). The MSRV may
rise in a minor release; the change is noted in the changelog.

## License

This project is licensed under the [Apache-2.0 license].

[Apache-2.0 license]: https://github.com/vicanso/charts-rs/blob/main/LICENSE
