// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

//! Charts supports thirty-two chart types plus `MultiChart` composition (33
//! default type names, and 41 total when all 8 optional diagram languages are
//! enabled): bar, horizontal bar, line, lines, pie, radar, scatter,
//! candlestick, table, heatmap, funnel, waterfall, multi chart, calendar,
//! gauge, bullet, stat, timeline, treemap, venn, box plot, sunburst, sankey,
//! tree, graph, parallel, theme river, histogram, polar bar, chord, gantt, map
//! and word cloud.
//!
//! With zero-dependency optional diagram features enabled, it also renders and
//! validates 8 text-based diagram languages to pure SVG:
//!
//! - `mermaid`: 21 Mermaid diagram types (`flowchart` / `graph`,
//!   `sequenceDiagram`, `stateDiagram` / `stateDiagram-v2`, `classDiagram` /
//!   `classDiagram-v2`, `erDiagram`, `mindmap`, `quadrantChart`, `pie`, `gantt`,
//!   `sankey-beta`, `xychart-beta`, `radar-beta` / `radar`, `treemap-beta` /
//!   `treemap`, `timeline`, `packet-beta` / `packet`, `kanban`, `gitGraph`,
//!   `block-beta` / `block`, `architecture-beta` / `architecture`, `journey`,
//!   and `requirementDiagram`) via
//!   `MermaidChart`, `mermaid_to_svg`, `mermaid_to_svg_with_theme`, and
//!   `mermaid_validate`.
//! - `dot`: Graphviz DOT (`digraph` via Sugiyama layout and `graph` /
//!   `layout=neato|circo` via force-directed or circular layout) via
//!   `DotChart`, `dot_to_svg`, `dot_to_svg_with_theme`, and `dot_validate`.
//! - `dbml`: DBML entity-relationship diagrams (`Table`, `Ref`, `Enum`,
//!   `TableGroup`, `Project`) via `DbmlChart`, `dbml_to_svg`, and `dbml_validate`.
//! - `wavedrom`: WaveDrom timing waveforms (`signal`) and register bitfields
//!   (`reg`) via `WaveDromChart`, `wavedrom_to_svg`, and `wavedrom_validate`.
//! - `svgbob`: svgbob ASCII and Unicode box-and-arrow diagrams via `SvgbobChart`,
//!   `svgbob_to_svg`, and `svgbob_validate`.
//! - `plantuml`: PlantUML subset (sequence, class/object, modern activity,
//!   state, component/deployment/usecase, `@startmindmap`, `@startwbs`,
//!   `@startgantt`, plus C4 stdlib routing when `c4` is enabled) via
//!   `PlantUmlChart`, `plantuml_to_svg`, `plantuml_validate`, and
//!   `plantuml_validate_with_warnings`.
//! - `c4`: C4 architecture diagrams (Structurizr DSL, Mermaid C4, PlantUML C4)
//!   via `C4Chart`, `c4_to_svg`, and `c4_validate`.
//! - `d2`: D2 declarative diagrams (containers, edges, `sql_table`, `class`,
//!   21 shapes) via `D2Chart`, `d2_to_svg`, and `d2_validate`.
//!
//! Regardless of which backend features are compiled in, [`DiagramLanguage`],
//! [`list_diagram_languages`], [`validate_diagram`], [`render_diagram`],
//! [`render_diagram_with_limits`], [`diagram_to_svg`], and
//! [`diagram_to_svg_with_theme`] provide a unified discovery, validation, and
//! rendering API (defaulting `allow_links` to `false`, and reporting clear
//! `"feature_disabled"` or `"language_mismatch"` diagnostics).
//!
//! With the optional `sources` feature enabled, `SourceFormat`,
//! `list_source_formats`, `convert_source`, and
//! `convert_and_render_source` deterministically transpile 10 structured
//! engineering formats (`sql_ddl`, `markdown_outline`, `json`, `open_api`,
//! `json_schema`, `graphql_sdl`, `protobuf`, `cargo_metadata`, `go_mod_graph`,
//! and `package_lock`) into Mermaid or Graphviz DOT source text.
//!
//! It supports ten built-in themes (plus request-scoped inline themes via
//! [`resolve_theme_value`], adaptive light/dark SVGs via `dark_theme` and
//! [`resolve_dark_theme_value`], and self-contained glyph-outline SVGs via
//! `text_as_paths`), and exports to svg, pdf, png, jpeg, webp, or avif — or
//! exposes the laid-out [`Component`] list via `chart.canvas()`,
//! [`Canvas::to_components`], [`Canvas::to_primitive_components`],
//! [`Canvas::view_box`], and
//! [`Axis::primitives`] / [`Grid::primitives`] / [`Legend::primitives`] for
//! custom non-SVG rendering backends.
//! The chart can be new from json, which sets default value if the field is undefined.
//!
//! # New a bar chart from json, the other charts also support the function.
//! ```rust
//! use charts_rs::{BarChart};
//! let bar_chart = BarChart::from_json(
//!     r###"{
//!         "width": 630,
//!         "height": 410,
//!         "margin": {
//!             "left": 10,
//!             "top": 5,
//!             "right": 10
//!         },
//!         "title_text": "Bar Chart",
//!         "title_font_color": "#345",
//!         "title_align": "right",
//!         "sub_title_text": "demo",
//!         "legend_align": "left",
//!         "series_list": [
//!             {
//!                 "name": "Email",
//!                 "label_show": true,
//!                 "data": [120.0, 132.0, 101.0, 134.0, 90.0, 230.0, 210.0]
//!             },
//!             {
//!                 "name": "Union Ads",
//!                 "data": [220.0, 182.0, 191.0, 234.0, 290.0, 330.0, 310.0]
//!             }
//!         ],
//!         "x_axis_data": [
//!             "Mon",
//!             "Tue",
//!             "Wed",
//!             "Thu",
//!             "Fri",
//!             "Sat",
//!             "Sun"
//!         ]
//!     }"###,
//! ).unwrap();
//! println!("{}", bar_chart.svg().unwrap());
//! ```
//!
//! # New bar chart with theme
//!
//! There are ten built-in themes: light, dark, ant, grafana, vintage,
//! walden, westeros, chalk, shine and shadcn.
//! The light is the default theme.
//! ```rust
//! use charts_rs::{BarChart, Series, THEME_GRAFANA};
//! let bar_chart = BarChart::new_with_theme(
//!     vec![
//!         ("Email", vec![120.0, 132.0, 101.0, 134.0, 90.0, 230.0, 210.0]).into(),
//!     ],
//!     vec![
//!         "Mon".to_string(),
//!         "Tue".to_string(),
//!         "Wed".to_string(),
//!         "Thu".to_string(),
//!         "Fri".to_string(),
//!         "Sat".to_string(),
//!         "Sun".to_string(),
//!     ],
//!     THEME_GRAFANA,
//! );
//! println!("{}", bar_chart.svg().unwrap());
//!```
//!
//!
//! # Add more font
//! Fonts can be registered at any time; new fonts take effect for
//! subsequent renders.
//! ```rust
//! use charts_rs::{add_fonts, BarChart};
//! let data = include_bytes!("./Roboto.ttf") as &[u8];
//! add_fonts(&[data]).unwrap();
//! let bar_chart = BarChart::from_json(
//!     r###"{
//!         "width": 630,
//!         "height": 410,
//!         "font_family": "test",
//!         "margin": {
//!             "left": 10,
//!             "top": 5,
//!             "right": 10
//!         },
//!         "title_text": "Bar Chart",
//!         "title_font_color": "#345",
//!         "title_align": "right",
//!         "sub_title_text": "demo",
//!         "legend_align": "left",
//!         "series_list": [
//!             {
//!                 "name": "Email",
//!                 "label_show": true,
//!                 "data": [120.0, 132.0, 101.0, 134.0, 90.0, 230.0, 210.0]
//!             },
//!             {
//!                 "name": "Union Ads",
//!                 "data": [220.0, 182.0, 191.0, 234.0, 290.0, 330.0, 310.0]
//!             }
//!         ],
//!         "x_axis_data": [
//!             "Mon",
//!             "Tue",
//!             "Wed",
//!             "Thu",
//!             "Fri",
//!             "Sat",
//!             "Sun"
//!         ]
//!     }"###,
//! ).unwrap();
//! println!("{}", bar_chart.svg().unwrap());
//! ```
//!
//! # Basic bar chart
//! ```rust
//! use charts_rs::{BarChart, Margin, Series};
//! let mut bar_chart = BarChart::new(
//!     vec![
//!         Series::new(
//!             "Email".to_string(),
//!             vec![120.0, 132.0, 101.0, 134.0, 90.0, 230.0, 210.0],
//!         ),
//!         Series::new(
//!             "Union Ads".to_string(),
//!             vec![220.0, 182.0, 191.0, 234.0, 290.0, 330.0, 310.0],
//!         ),
//!         Series::new(
//!             "Direct".to_string(),
//!             vec![320.0, 332.0, 301.0, 334.0, 390.0, 330.0, 320.0],
//!         ),
//!         Series::new(
//!             "Search Engine".to_string(),
//!             vec![820.0, 932.0, 901.0, 934.0, 1290.0, 1330.0, 1320.0],
//!         )
//!     ],
//!     vec![
//!         "Mon".to_string(),
//!         "Tue".to_string(),
//!         "Wed".to_string(),
//!         "Thu".to_string(),
//!         "Fri".to_string(),
//!         "Sat".to_string(),
//!         "Sun".to_string(),
//!     ],
//! );
//! bar_chart.y_axis_configs[0].width = Some(55.0);
//! bar_chart.title.text = "Bar Chart".to_string();
//! bar_chart.legend.margin = Some(Margin {
//!     top: 35.0,
//!     bottom: 10.0,
//!     ..Default::default()
//! });
//! println!("{}", bar_chart.svg().unwrap());
//!```
//!
//! # Bar line mixin chart
//! ```rust
//! use charts_rs::{BarChart, Margin, Series, SeriesCategory};
//! let mut bar_chart = BarChart::new(
//!     vec![
//!         Series::new(
//!             "Email".to_string(),
//!             vec![120.0, 132.0, 101.0, 134.0, 90.0, 230.0, 210.0],
//!         ),
//!         Series::new(
//!             "Union Ads".to_string(),
//!             vec![220.0, 182.0, 191.0, 234.0, 290.0, 330.0, 310.0],
//!         ),
//!         Series::new(
//!             "Direct".to_string(),
//!             vec![320.0, 332.0, 301.0, 334.0, 390.0, 330.0, 320.0],
//!         ),
//!         Series::new(
//!             "Search Engine".to_string(),
//!             vec![820.0, 932.0, 901.0, 934.0, 1290.0, 1330.0, 1320.0],
//!         )
//!     ],
//!     vec![
//!         "Mon".to_string(),
//!         "Tue".to_string(),
//!         "Wed".to_string(),
//!         "Thu".to_string(),
//!         "Fri".to_string(),
//!         "Sat".to_string(),
//!         "Sun".to_string(),
//!     ],
//! );
//! bar_chart.series_list[0].category = Some(SeriesCategory::Line);
//! bar_chart.y_axis_configs[0].width = Some(55.0);
//! bar_chart.title.text = "Bar Line Chart".to_string();
//! bar_chart.legend.margin = Some(Margin {
//!     top: 35.0,
//!     bottom: 10.0,
//!     ..Default::default()
//! });
//! println!("{}", bar_chart.svg().unwrap());
//! ```
//!
//!
//! # Basic horizontal bar
//! ```rust
//! use charts_rs::{HorizontalBarChart, Series, Align};
//! let mut horizontal_bar_chart = HorizontalBarChart::new(
//!     vec![
//!         Series::new(
//!             "2011".to_string(),
//!             vec![18203.0, 23489.0, 29034.0, 104970.0, 131744.0, 630230.0],
//!         ),
//!         Series::new(
//!             "2012".to_string(),
//!             vec![19325.0, 23438.0, 31000.0, 121594.0, 134141.0, 681807.0],
//!         ),
//!     ],
//!     vec![
//!         "Brazil".to_string(),
//!         "Indonesia".to_string(),
//!         "USA".to_string(),
//!         "India".to_string(),
//!         "China".to_string(),
//!         "World".to_string(),
//!     ],
//! );
//! horizontal_bar_chart.title.text = "World Population".to_string();
//! horizontal_bar_chart.margin.right = 15.0;
//! horizontal_bar_chart.series_list[0].label_show = true;
//! horizontal_bar_chart.title.align = Align::Left;
//! println!("{}", horizontal_bar_chart.svg().unwrap());
//! ```
//!
//! # Basic line chart
//! ```rust
//! use charts_rs::{LineChart, Margin};
//! let mut line_chart = LineChart::new(
//!     vec![
//!         ("Email", vec![120.0, 132.0, 101.0, 134.0, 90.0, 230.0, 210.0]).into(),
//!         ("Union Ads", vec![220.0, 182.0, 191.0, 234.0, 290.0, 330.0, 310.0]).into(),
//!         ("Direct", vec![320.0, 332.0, 301.0, 334.0, 390.0, 330.0, 320.0]).into(),
//!         ("Search Engine", vec![820.0, 932.0, 901.0, 934.0, 1290.0, 1330.0, 1320.0]).into(),
//!     ],
//!     vec![
//!         "Mon".to_string(),
//!         "Tue".to_string(),
//!         "Wed".to_string(),
//!         "Thu".to_string(),
//!         "Fri".to_string(),
//!         "Sat".to_string(),
//!         "Sun".to_string(),
//!     ],
//! );
//! line_chart.title.text = "Stacked Area Chart".to_string();
//! line_chart.sub_title.text = "Hello World".to_string();
//! line_chart.legend.margin = Some(Margin {
//!     top: 50.0,
//!     bottom: 10.0,
//!     ..Default::default()
//! });
//! line_chart.series_list[3].label_show = true;
//! println!("{}", line_chart.svg().unwrap());
//! ```
//!
//! # Basic pie chart
//! ```rust
//! use charts_rs::{PieChart};
//! let mut pie_chart = PieChart::new(vec![
//!     ("rose 1", vec![40.0]).into(),
//!     ("rose 2", vec![38.0]).into(),
//!     ("rose 3", vec![32.0]).into(),
//!     ("rose 4", vec![30.0]).into(),
//!     ("rose 5", vec![28.0]).into(),
//!     ("rose 6", vec![26.0]).into(),
//!     ("rose 7", vec![22.0]).into(),
//!     ("rose 8", vec![18.0]).into(),
//! ]);
//! pie_chart.title.text = "Nightingale Chart".to_string();
//! pie_chart.sub_title.text = "Fake Data".to_string();
//! println!("{}", pie_chart.svg().unwrap());
//! ```
//!
//! # Basic radar chart
//! ```rust
//! use charts_rs::{RadarChart};
//! let radar_chart = RadarChart::new(
//!     vec![
//!         ("Allocated Budget", vec![4200.0, 3000.0, 20000.0, 35000.0, 50000.0, 18000.0, 9000.0]).into(),
//!         ("Actual Spending", vec![5000.0, 14000.0, 28000.0, 26000.0, 42000.0, 21000.0, 7000.0]).into(),
//!     ],
//!     vec![
//!         ("Sales", 6500.0).into(),
//!         ("Administration", 16000.0).into(),
//!         ("Information Technology", 30000.0).into(),
//!         ("Customer Support", 38000.0).into(),
//!         ("Development", 52000.0).into(),
//!         ("Marketing", 25000.0).into(),
//!         ("Online", 10000.0).into(),
//!     ],
//! );
//! println!("{}", radar_chart.svg().unwrap());
//! ```
//!
//! # Basic table
//! ```rust
//! use charts_rs::{TableChart};
//! let mut table_chart  = TableChart::new(vec![
//!     vec![
//!         "Name".to_string(),
//!         "Price".to_string(),
//!         "Change".to_string(),
//!     ],
//!     vec![
//!         "Datadog Inc".to_string(),
//!         "97.32".to_string(),
//!         "-7.49%".to_string(),
//!     ],
//!     vec![
//!         "Hashicorp Inc".to_string(),
//!         "28.66".to_string(),
//!         "-9.25%".to_string(),
//!     ],
//!     vec![
//!         "Gitlab Inc".to_string(),
//!         "51.63".to_string(),
//!         "+4.32%".to_string(),
//!     ],
//! ]);
//! table_chart.title.text = "NASDAQ".to_string();
//! println!("{}", table_chart.svg().unwrap());
//! ```
//!
//! # Basic funnel chart
//! ```rust
//! use charts_rs::FunnelChart;
//! let funnel_chart = FunnelChart::new(vec![
//!     ("Impression", vec![100.0]).into(),
//!     ("Click", vec![80.0]).into(),
//!     ("Order", vec![30.0]).into(),
//! ]);
//! println!("{}", funnel_chart.svg().unwrap());
//! ```
//!
//! # Basic treemap chart
//! ```rust
//! use charts_rs::TreemapChart;
//! let treemap_chart = TreemapChart::new(vec![
//!     ("A", vec![60.0]).into(),
//!     ("B", vec![30.0]).into(),
//!     ("C", vec![10.0]).into(),
//! ]);
//! println!("{}", treemap_chart.svg().unwrap());
//! ```
//!
//! # Basic sunburst chart
//! ```rust
//! use charts_rs::{SunburstChart, SunburstData};
//! let sunburst_chart = SunburstChart::new(vec![SunburstData {
//!     name: "Root".to_string(),
//!     children: vec![
//!         SunburstData { name: "A".to_string(), value: 3.0, ..Default::default() },
//!         SunburstData { name: "B".to_string(), value: 2.0, ..Default::default() },
//!     ],
//!     ..Default::default()
//! }]);
//! println!("{}", sunburst_chart.svg().unwrap());
//! ```
//!
//! # Basic sankey chart
//! ```rust
//! use charts_rs::SankeyChart;
//! // Nodes are derived from the link endpoints when left empty.
//! let sankey_chart = SankeyChart::new(
//!     vec![],
//!     vec![
//!         ("a", "b", 8.0).into(),
//!         ("a", "c", 4.0).into(),
//!         ("b", "d", 8.0).into(),
//!     ],
//! );
//! println!("{}", sankey_chart.svg().unwrap());
//! ```
//!
//! # Basic tree chart
//! ```rust
//! use charts_rs::{TreeChart, TreeData};
//! let tree_chart = TreeChart::new(vec![TreeData {
//!     name: "Root".to_string(),
//!     children: vec![
//!         TreeData { name: "A".to_string(), ..Default::default() },
//!         TreeData { name: "B".to_string(), ..Default::default() },
//!     ],
//!     ..Default::default()
//! }]);
//! println!("{}", tree_chart.svg().unwrap());
//! ```
//!
//! # Mermaid diagrams
//!
//! With the optional `mermaid` feature enabled (`charts-rs = { version = "2", features = ["mermaid"] }`),
//! `mermaid_to_svg`, `mermaid_to_svg_with_theme`, `mermaid_validate`, and `MermaidChart` render
//! and validate 21 Mermaid diagram types directly to pure SVG — including YAML frontmatter /
//! `%%{init}%%` config passthrough (`fontFamily`, `flowchart.{curve,nodeSpacing,rankSpacing}`,
//! `sequence.{mirrorActors,showSequenceNumbers}`, `xyChart.showLegend`), `accTitle` / `accDescr`
//! accessibility tags, protocol-allowlisted `click` links (toggleable with
//! `MermaidChart.allow_links`), v11 `@{ shape }` nodes, and multiline Markdown strings:
//! ```rust
//! # #[cfg(feature = "mermaid")]
//! # {
//! use charts_rs::{MermaidChart, mermaid_to_svg, mermaid_validate};
//! let src = "flowchart LR\n  A[Client] --> B@{ shape: diam, label: \"Gateway\" }\n  B -->|OK| C[(DB)]";
//! mermaid_validate(src).unwrap();
//! let svg = mermaid_to_svg(src).unwrap();
//! assert!(svg.starts_with("<svg"));
//!
//! let mut chart = MermaidChart::new(src);
//! chart.allow_links = false; // disable emitted <a> links for untrusted input
//! assert!(chart.svg().unwrap().starts_with("<svg"));
//! # }
//! ```
//!
//! # Graphviz DOT diagrams
//!
//! With the optional `dot` feature enabled (`charts-rs = { version = "2", features = ["dot"] }`),
//! `dot_to_svg`, `dot_to_svg_with_theme`, `dot_validate`, and `DotChart` validate and render
//! Graphviz `digraph` and `graph` diagrams directly to pure SVG — including `subgraph cluster_*`,
//! `rankdir`, `rank=same`, `record` / `Mrecord` and HTML `<table ...>` port anchors, CSS/HSV colors,
//! and protocol-allowlisted hyperlinks (`DotChart.allow_links`, defaulting to `false`):
//! ```rust
//! # #[cfg(feature = "dot")]
//! # {
//! use charts_rs::{DotChart, dot_to_svg, dot_validate};
//! let src = "digraph { rankdir=LR; Client -> Gateway -> Database; }";
//! dot_validate(src).unwrap();
//! let svg = dot_to_svg(src).unwrap();
//! assert!(svg.starts_with("<svg"));
//!
//! let chart = DotChart::new(src);
//! assert!(!chart.allow_links);
//! # }
//! ```
//!
//! # Unified diagram language API & source transpilers
//!
//! [`DiagramLanguage`], [`list_diagram_languages`], [`validate_diagram`], and
//! [`render_diagram`] are always compiled regardless of which diagram features
//! are enabled:
//! ```rust
//! use charts_rs::{
//!     DiagramLanguage, DiagramRenderOptions, list_diagram_languages,
//!     render_diagram, validate_diagram,
//! };
//!
//! let langs = list_diagram_languages();
//! assert!(langs.len() <= 8);
//! assert_eq!(DiagramLanguage::parse("puml"), Some(DiagramLanguage::PlantUml));
//!
//! let sample = "Table users {\n  id int [pk]\n}";
//! let val = validate_diagram(DiagramLanguage::Dbml, sample);
//! if cfg!(feature = "dbml") {
//!     assert!(val.valid);
//!     let svg = render_diagram(DiagramLanguage::Dbml, sample, &DiagramRenderOptions::default()).unwrap();
//!     assert!(svg.starts_with("<svg"));
//! } else {
//!     assert!(!val.valid);
//!     assert_eq!(val.issues[0].code, "feature_disabled");
//! }
//! ```
//!
//! With the `sources` feature enabled, `convert_source` transpiles 10
//! structured engineering formats into Mermaid or Graphviz DOT source text:
//! ```rust
//! # #[cfg(feature = "sources")]
//! # {
//! use charts_rs::{DiagramLanguage, SourceFormat, convert_source, list_source_formats};
//!
//! assert_eq!(list_source_formats().len(), 10);
//! let ddl = "CREATE TABLE users (id INT PRIMARY KEY);\nCREATE TABLE orders (id INT PRIMARY KEY, user_id INT REFERENCES users(id));";
//! let converted = convert_source(SourceFormat::SqlDdl, ddl).unwrap();
//! assert_eq!(converted.language, DiagramLanguage::Mermaid);
//! assert!(converted.source.contains("erDiagram"));
//! # }
//! ```
//!
//! # Discovery, JSON Schema & unified dispatch (MCP / LLM ready)
//!
//! For dynamic callers such as MCP servers or LLM tools, [`list_chart_types`],
//! [`chart_catalog`], [`chart_disambiguation_rules`], [`list_themes`], [`get_font_families`],
//! [`register_geo_json`], [`chart_json_schema_with`],
//! [`validate_chart_json_with_limits`],
//! [`render_chart_from_value_with_limits`], [`repair_chart_json`], and
//! [`repair_diagram`] expose machine-readable discovery,
//! two-tier Draft 2020-12 JSON Schemas (`Essential` and `Full`) populated
//! from `docs/json.md`, structured multi-issue validation, deterministic input
//! repair, and resource-bounded SVG rendering. With the `mermaid` feature enabled,
//! `mermaid_capabilities`
//! also returns a `Serialize`-able `MermaidCapabilities` summary of the 21
//! canonical diagrams, aliases, unsupported diagrams, v11 shapes, init config
//! keys, features, and limitations:
//! ```rust
//! use charts_rs::{
//!     RenderLimits, SchemaLevel, chart_catalog, chart_json_schema_with,
//!     list_chart_types, list_themes, render_chart_from_value_with_limits,
//!     validate_chart_json_with_limits,
//! };
//! assert!(list_chart_types().contains(&"bar"));
//! assert!(!chart_catalog().is_empty());
//! assert!(list_themes().contains(&"light"));
//! let full = chart_json_schema_with("bar", SchemaLevel::Full).unwrap();
//! let small = chart_json_schema_with("bar", SchemaLevel::Essential).unwrap();
//! assert!(small.to_string().len() < full.to_string().len());
//!
//! let options = serde_json::json!({
//!     "x_axis_data": ["A", "B"],
//!     "series_list": [{"name": "S", "data": [10, 20]}]
//! });
//! let limits = RenderLimits::default();
//! assert!(validate_chart_json_with_limits("bar", &options, &limits).unwrap().is_empty());
//! let svg = render_chart_from_value_with_limits("bar", &options, &limits).unwrap();
//! assert!(svg.starts_with("<svg"));
//! ```
//!
//! # Compatibility
//!
//! Guarantees that hold across all 2.x releases:
//!
//! - Missing data points are `None` in `Series::data` (`Vec<Option<f32>>`)
//!   and are skipped instead of drawn as zero. Flat `Vec<f32>` input and
//!   JSON keep accepting the legacy [`NIL_VALUE`] sentinel (= `f32::MIN`),
//!   which maps to a missing point; JSON `null` does too.
//! - Chart structs and the option structs they are made of (`TitleConfig`,
//!   `XAxisConfig`, …) keep their public fields, and new optional fields may
//!   be added in minor releases. Construct them via `new(…)`, `from_json`,
//!   or functional update syntax (`..Default::default()`); exhaustive struct
//!   literals are not covered by the compatibility guarantee.
//! - [`Component`] is `#[non_exhaustive]`; keep a wildcard arm when matching.
//!   Component structs ([`RawPath`], [`Arrow`], [`Bubble`], …) keep their
//!   public fields, and new optional fields may be added in minor releases;
//!   construct them with `..Default::default()` rather than exhaustive struct
//!   literals.
//! - [`Error`] is `#[non_exhaustive]`; keep a wildcard arm when matching.

mod charts;
pub use charts::*;

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Returns the crate version.
pub fn version() -> &'static str {
    VERSION
}

// Compiles the Rust snippets of the README and of the guide as doctests
// (with the raster feature they use), so the examples cannot drift from the
// API.
#[cfg(all(doctest, feature = "png"))]
#[doc = include_str!("../README.md")]
#[doc = include_str!("../docs/guide.md")]
pub struct ReadmeDoctests;
