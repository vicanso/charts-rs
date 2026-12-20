# charts-rs

[English](./README.md) · [图表一览](./docs/gallery.md) · [在线试用](https://charts.vicanso.dev/)

**不依赖浏览器的 Rust 图表与图语言渲染库。** 几行 Rust 代码或一份 JSON，就能生成 32 种图表、`MultiChart` 组合图与 8 种图语言（`mermaid`、`dot`、`dbml`、`wavedrom`、`svgbob`、`plantuml`、`c4`、`d2` — 全部启用共 41 种类型名称）的 SVG，或导出 PDF、PNG、JPEG、WebP、AVIF，并内置 10 种源格式确定性转译器（`sources` feature）。

[![Crates.io][crates-badge]][crates-url]
[![Apache licensed][apache-badge]][apache-url]
[![Build status](https://github.com/vicanso/charts-rs/actions/workflows/test.yml/badge.svg?branch=main)](https://github.com/vicanso/charts-rs/actions/workflows/test.yml)

[crates-badge]: https://img.shields.io/crates/v/charts-rs.svg
[crates-url]: https://crates.io/crates/charts-rs
[apache-badge]: https://img.shields.io/badge/license-apache2-blue.svg
[apache-url]: https://github.com/vicanso/charts-rs/blob/main/LICENSE

<p align="center">
  <a href="https://github.com/vicanso/charts-rs/blob/main/docs/gallery.md"><img src="https://raw.githubusercontent.com/vicanso/charts-rs/main/asset/image/mix-line-bar.png" width="32%" alt="双 y 轴的柱状图与折线"></a>
  <a href="https://github.com/vicanso/charts-rs/blob/main/docs/gallery.md"><img src="https://raw.githubusercontent.com/vicanso/charts-rs/main/asset/image/map.png" width="32%" alt="地图"></a>
  <a href="https://github.com/vicanso/charts-rs/blob/main/docs/gallery.md"><img src="https://raw.githubusercontent.com/vicanso/charts-rs/main/asset/image/chord.png" width="32%" alt="和弦图"></a>
</p>

<p align="center">
  <a href="https://github.com/vicanso/charts-rs/blob/main/docs/gallery.md"><img src="https://raw.githubusercontent.com/vicanso/charts-rs/main/asset/image/candlestick.png" width="32%" alt="蜡烛图"></a>
  <a href="https://github.com/vicanso/charts-rs/blob/main/docs/gallery.md#mermaid"><img src="https://raw.githubusercontent.com/vicanso/charts-rs/main/asset/image/mermaid-class.png" width="32%" alt="Mermaid 类图"></a>
  <a href="https://github.com/vicanso/charts-rs/blob/main/docs/gallery.md#polar-bar"><img src="https://raw.githubusercontent.com/vicanso/charts-rs/main/asset/image/polar-bar-radial.png" width="32%" alt="极坐标环形柱状图"></a>
</p>

<p align="center">
  <a href="https://github.com/vicanso/charts-rs/blob/main/docs/gallery.md#mermaid"><img src="https://raw.githubusercontent.com/vicanso/charts-rs/main/asset/image/mermaid-flowchart.png" width="98%" alt="Mermaid 流程图"></a>
</p>

<p align="center">
  <a href="https://github.com/vicanso/charts-rs/blob/main/docs/gallery.md"><b>查看全部图表与 8 种图语言示例 →</b></a>
  &nbsp;·&nbsp;
  <a href="https://charts.vicanso.dev/"><b>在线试用 →</b></a>
</p>

<details>
<summary><b>▶ 观看 27 秒演示视频</b>（图表、Mermaid 与主题切换效果）</summary>

https://github.com/user-attachments/assets/104382e7-1279-4fb1-9598-05c98844fff0

</details>

## 为什么选择 charts-rs

- **只需要一个 crate。** 不用无头浏览器，也不用 Node.js：生成图表就是一次函数调用，返回 SVG。适合在服务端生成报表、邮件、机器人消息和看板。
- **快。** 生成 SVG 远低于 1 毫秒，生成 PNG 只需几毫秒（见[性能](#性能)）。
- **32 种图表 + `MultiChart` + 8 种图语言**（共 41 种类型名称），涵盖柱状图、折线图、饼图、蜡烛图、热力图、桑基图、甘特图、地图和流向线，以及零额外依赖、纯 Rust 渲染的 21 种 Mermaid 图表、Graphviz DOT、DBML、WaveDrom、svgbob、PlantUML、C4 与 D2，外加 10 种源格式转译器（`sources`）与多图拼合。
- **Rust 或 JSON。** 可以用类型化的 API，也可以传入参数相同的 JSON。每个参数都有[文档](./docs/json-zh.md)并经过校验：写错参数名会报错并给出提示，而不是悄悄被忽略。
- **面向服务端、机器人与 AI / MCP。** 提供分档（`Essential` / `Full`）JSON Schema、`chart_catalog()`、结构化多错误校验（`validate_chart_json`）、`RenderLimits` 资源限制、命名地图注册（`register_geo_json`）与 [`llms.txt`](./llms.txt)，方便直接接入 LLM / MCP 工作流。
- **主题与字体。** 内置十种主题，可自定义；支持加载自己的字体（TTF、OTF、TTC），包括中日韩字体，占用的内存只有字体文件本身大小。

## 快速上手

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

同一张图表也可以用 JSON 生成——适合直接使用请求参数或配置文件：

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

导出图片需要开启 `png` feature（`jpeg`、`webp`、`avif` 以及矢量 `pdf` 各有对应的 feature）：

```toml
[dependencies]
charts-rs = { version = "2", features = ["png"] }
```

```rust
use charts_rs::{LineChart, add_fonts, svg_to_png};

// 中文需要先加载中文字体，字体族名称取自字体文件
let font = std::fs::read("NotoSansSC-Regular.ttf").unwrap();
add_fonts(&[&font]).unwrap();

let chart = LineChart::from_json(
    r#"{
        "font_family": "Noto Sans SC",
        "title_text": "访问量",
        "x_axis_data": ["周一", "周二", "周三"],
        "series_list": [{"name": "邮件", "data": [120, 132, 101]}]
    }"#,
)
.unwrap();

let png = svg_to_png(&chart.svg().unwrap()).unwrap();
std::fs::write("visits.png", png).unwrap();
```

字体的加载与命名规则见[使用指南的字体一节](./docs/guide-zh.md#字体)。

也可以开启 `mermaid` feature，在无浏览器环境下直接渲染 Mermaid 图表（用法见[使用指南的 Mermaid 一节](./docs/guide-zh.md#mermaid-图表)）：

```toml
[dependencies]
charts-rs = { version = "2", features = ["mermaid"] }
```

```rust
use charts_rs::{mermaid_to_svg, mermaid_validate};

let src = "flowchart LR\n  A[Client] --> B{Gateway}\n  B -->|OK| C[(DB)]";
mermaid_validate(src).unwrap();
let svg = mermaid_to_svg(src).unwrap();
```

（渲染不可信输入时可通过 `MermaidChart::allow_links = false` 禁用 SVG `<a>` 超链接，详见[使用指南](./docs/guide-zh.md#mermaid-图表)。所有 8 种图语言（`mermaid`、`dot`、`dbml`、`wavedrom`、`svgbob`、`plantuml`、`c4`、`d2`）均可通过统一的 `DiagramLanguage` / `diagram_to_svg` / `validate_diagram` 入口调用，`sources` 提供 10 种源格式转译器 `convert_source`，详见[使用指南](./docs/guide-zh.md#统一图语言-api)。）

## 功能一览

- **图表**：柱状图、条形图、折线图、饼图、雷达图、散点图与气泡图、蜡烛图、表格（单元格可内嵌迷你图）、热力图、漏斗图、瀑布图、日历图、仪表盘、矩形树图、箱线图 / 小提琴图与岭线图、旭日图（含冰柱图与火焰图）、桑基图、树图、关系图、平行坐标图、主题河流图、直方图、极坐标柱状图、和弦图、甘特图、地图、流向线、子弹图、指标卡、时间轴、韦恩图、词云图，以及把多个图表拼在同一画布上、绘图区上下对齐的 `MultiChart`。
- **Mermaid**（可选 `mermaid` feature）：零额外依赖、纯 Rust SVG 渲染与语法校验（`mermaid_validate`），覆盖 21 种 Mermaid 图表（`flowchart`、`sequenceDiagram`、`stateDiagram`、`classDiagram`、`erDiagram`、`mindmap`、`quadrantChart`、`pie`、`gantt`、`sankey`、`xychart`、`radar`、`treemap`、`timeline`、`packet`、`kanban`、`gitGraph`、`block`、`architecture`、`journey`、`requirementDiagram`）。自动继承当前主题并可嵌入 `MultiChart`，支持圆角正交路由与子图独立 `direction`、frontmatter / `%%{init}%%` 配置透传、`accTitle` / `accDescr`、v11 节点形状与多行 Markdown 标签（[使用指南](./docs/guide-zh.md#mermaid-图表)、[架构设计](./docs/mermaid-design.md)）。
- **Graphviz DOT、DBML、WaveDrom、svgbob、PlantUML、C4 与 D2**（可选零额外依赖 feature：`dot`、`dbml`、`wavedrom`、`svgbob`、`plantuml`、`c4`、`d2`）：纯 Rust SVG 渲染与带行号校验，覆盖有向/无向 DOT 图、DBML 数据库 ER 图、WaveDrom 时序波形与寄存器位域、svgbob ASCII/Unicode 框图、PlantUML 子集（开启 `c4` 后自动路由 PlantUML C4）、C4 架构图（Structurizr DSL / Mermaid C4 / PlantUML C4）以及 D2 声明式架构图（[使用指南](./docs/guide-zh.md#统一图语言-api)）。
- **统一图语言 API 与源格式转译**：始终编译的 `DiagramLanguage` / `validate_diagram` / `render_diagram` / `list_diagram_languages` 能力自省与统一渲染入口，以及可选 `sources` feature（`SourceFormat` / `convert_source` / `list_source_formats`），支持 SQL DDL、Markdown 大纲、JSON、OpenAPI、JSON Schema、GraphQL SDL、Protobuf、`cargo metadata`、`go mod graph` 与 `package-lock.json` 确定性转译（[使用指南](./docs/guide-zh.md#源格式转译器)）。
- **系列**：堆叠与百分比堆叠、柱线混合、双 y 轴、平滑线与阶梯线、面积、区间带与误差线、标记线 / 标记点 / 标记区域、回归曲线、边际直方图、密度等高线、空值。
- **坐标轴**：类目轴、数值轴、时间轴和对数轴，支持轴标题与标签格式化。
- **外观**：主题、渐变填充、图例可放在任意一侧、数据标签自动避让、SVG 动画、悬停提示，以及可放在任意位置的版权声明与水印。
- **输出**：SVG（可选精简输出，体积小 20–30%）、矢量 PDF（`pdf` feature）、任意尺寸的 PNG、JPEG、WebP、AVIF，或供原生 GPU / Canvas 渲染端直接绘制的布局原语列表（`canvas()` / `to_components()` / `primitives()`）。
- **命令行工具**：`cargo install charts-rs --features cli` 提供 `charts-rs` 单文件二进制，支持 mmdc 风格参数、`--language`、`--source-format` 与 `--check` 校验，可将 `.mmd`、`.dot`/`.gv`、`.dbml`、`.wavedrom`、`.puml`/`.plantuml`/`.iuml`、`.dsl`/`.c4`、`.d2`、`.bob`/`.svgbob`、JSON 图表以及 Markdown 文档中的 `mermaid` / `dot` / `graphviz` / `dbml` / `wavedrom` / `svgbob` / `bob` / `plantuml` / `puml` / `c4` / `structurizr` / `d2` / `charts-rs` / `chart` 代码块（亦可通过 Rust API `render_markdown` 批量重写为内联 SVG 或外置缓存图片）渲染为 SVG/PDF/PNG/JPEG/WebP/AVIF（[使用指南](./docs/guide-zh.md#命令行)）。

## 文档

| | |
|---|---|
| [使用指南](./docs/guide-zh.md) | 用 Rust 和 JSON 创建图表，坐标轴、标签、字体、PDF/图片与自定义渲染后端 |
| [JSON 参数参考](./docs/json-zh.md) | 每种图表的每个参数：类型、默认值、作用 |
| [llms.txt](./llms.txt) | 面向 LLM 与 MCP 的精简索引（API、JSON Schema、图表与图语言目录） |
| [llms-full.txt](./llms-full.txt) | 完整 LLM 汇总文档（`llms.txt` + 使用指南 + JSON 参考，用 `make llms` 生成） |
| [图表一览](./docs/gallery.md) | 所有图表类型及其变体 |
| [Mermaid 架构设计](./docs/mermaid-design.md) | Mermaid 图语言前端与共享图引擎的架构方案、21 类图种支持范围与演进设计 |
| [主题](./theme.md) | 十种内置主题 |
| [中国地图数据](./asset/geo/china/README.md) | 全国各省及各省下属市的 GeoJSON，可直接用于 `MapChart`；仅在仓库中，不随 crate 发布 |
| [示例](./examples) | `cargo run --example bar`、`cargo run --example mermaid --features mermaid`、`cargo run --example showcase --features "mermaid,png"` 等可运行示例 |
| [API 文档](https://docs.rs/charts-rs) | docs.rs 上的 Rust API |
| [更新日志](./CHANGELOG.md) | 版本变更，以及从 1.x 迁移到 2.0 的说明 |
| [在线示例](https://charts.vicanso.dev/) | 修改 JSON 即时查看图表（[源码](https://github.com/vicanso/charts-rs-web)） |

## 性能

生成一张图表或图语言图形的 SVG 通常只需几十微秒；转成 PNG 约需 1–2.5 毫秒，耗时主要花在解析 SVG、光栅化和编码上。以下为默认 600 × 400 像素图表（及自适应尺寸图语言输出）在 Apple M4 Pro 单线程、Rust 1.100 下的实测数据：

| 图表 / 图语言 | SVG | PNG（由该 SVG 生成） |
|---------------|----:|--------------------:|
| 柱状图：4 个系列各 7 个值，其中一个系列为折线，带数据标签 | 12.9 µs | 1.3 ms |
| 折线图：2 个系列各 100 个点，平滑并填充 | 33.8 µs | 2.5 ms |
| 饼图：12 个扇区 | 13.2 µs | 1.0 ms |
| 桑基图：8 个节点、10 条连线 | 21.6 µs | 1.1 ms |
| 上面的柱状图，输出为 1200 × 800 像素 | 12.9 µs | 2.5 ms |
| Mermaid 流程图：7 个节点、8 条边、含子图与样式 | 21.0 µs | 1.0 ms |
| Mermaid 时序图：4 个参与者、含分组、自动编号与条件分支 | 18.7 µs | 2.0 ms |
| Graphviz DOT 有向图：7 个节点、2 个聚类及 HTML 表格端口 | 45.4 µs | 1.4 ms |
| D2 架构图：7 个节点、2 个嵌套容器与多种图形 | 37.6 µs | 1.2 ms |

数据来自 `cargo bench --features "mermaid,dot,d2,png"`（[`benches/bench.rs`](./benches/bench.rs)，其中还包含 1k/10k 点折线图、表格与力导向图基准），具体数值取决于运行环境。

## 最低 Rust 版本

charts-rs 2.x 需要 Rust 1.92 及以上（edition 2024）。

## 开源协议声明

本项目基于 [Apache-2.0 协议] 开源。

[Apache-2.0 协议]: https://github.com/vicanso/charts-rs/blob/main/LICENSE
