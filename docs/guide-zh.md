# 使用指南

[English](./guide.md)

如何用 `charts-rs` 生成图表：两种创建方式、需要多解释几句的参数、字体与输出。所有 JSON 参数见 [JSON 参数参考](./json-zh.md)，各图表的效果见[图表一览](./gallery.md)。

- [创建图表](#创建图表)：[使用 Rust](#使用-rust)、[使用 JSON](#使用-json)、[两种方式的参数对应](#rust-与-json-中的参数)、[可运行的示例](#可运行的示例)
- [输出](#输出)：[图片](#图片)、[矢量 PDF](#矢量-pdf)、[精简 SVG](#精简-svg)、[请求级内联主题](#请求级内联主题)、[字体转曲自包含 SVG](#字体转曲自包含-svgtext_as_paths)、[自适应深浅色 SVG](#自适应深浅色-svgdark_theme)、[悬停提示](#悬停提示tooltip_show)、[入场动画](#入场动画animation)、[自定义渲染后端](#自定义渲染后端)
- [数据与标签](#数据与标签)：[空值](#空值数据点)、[标签格式化](#标签格式化占位符)、[标签防重叠](#数据标签防重叠)、[版权声明与水印](#版权声明与水印)
- [坐标轴](#坐标轴)：[数值轴与时间轴](#数值轴与时间轴)、[坐标轴标题](#坐标轴标题)
- [图表](#图表)：[折线区间带](#折线区间带)、[气泡图](#气泡图)、[边际直方图](#边际直方图)、[密度等高线](#密度等高线)、[直方图](#直方图)、[极坐标柱状图](#极坐标柱状图)、[和弦图](#和弦图)、[甘特图](#甘特图)、[地图](#地图)、[流向线](#流向线)、[子弹图](#子弹图)、[指标卡](#指标卡)、[时间轴](#时间轴)、[小提琴图](#小提琴图)、[岭线图](#岭线图)、[冰柱图与火焰图](#冰柱图与火焰图)、[坡度图](#坡度图与端点标签)、[韦恩图](#韦恩图)、[词云图](#词云图)、[表格中的迷你图](#表格中的迷你图)、[上下排列的图表](#上下排列的图表)、[网格布局](#网格布局)、[手绘草图模式](#手绘草图模式)、[Mermaid 图表](#mermaid-图表)、[Graphviz DOT 图表](#graphviz-dot-图表)、[统一图语言 API](#统一图语言-api)、[DBML 数据库 ER 图](#dbml-数据库-er-图)、[WaveDrom 波形与寄存器位域](#wavedrom-波形与寄存器位域)、[svgbob ASCII 框图](#svgbob-ascii-框图)、[PlantUML 子集图表](#plantuml-子集图表)、[C4 架构图](#c4-架构图)、[D2 图表](#d2-图表)、[源格式转译器](#源格式转译器)
- [命令行](#命令行)：[Markdown 文档](#markdown-文档)
- [字体](#字体)
- [资源上限](#资源上限)
- [错误码与 feature 标签](#错误码与-feature-标签)
- [确定性输入修复](#确定性输入修复)

## 创建图表

### 使用 Rust

```rust
use charts_rs::{
    BarChart, Margin, SeriesCategory, THEME_GRAFANA, svg_to_png,
};
let mut bar_chart = BarChart::new_with_theme(
    vec![
        ("Evaporation", vec![2.0, 4.9, 7.0, 23.2, 25.6, 76.7, 135.6]).into(),
        (
            "Precipitation",
            vec![2.6, 5.9, 9.0, 26.4, 28.7, 70.7, 175.6],
        )
            .into(),
        ("Temperature", vec![2.0, 2.2, 3.3, 4.5, 6.3, 10.2, 20.3]).into(),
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
    THEME_GRAFANA,
);
bar_chart.title.text = "Mixed Line and Bar".to_string();
bar_chart.legend.margin = Some(Margin {
    top: bar_chart.title.height,
    bottom: 5.0,
    ..Default::default()
});
bar_chart.series_list[2].category = Some(SeriesCategory::Line);
bar_chart.series_list[2].y_axis_index = 1;
bar_chart.series_list[2].label_show = true;

bar_chart
    .y_axis_configs
    .push(bar_chart.y_axis_configs[0].clone());
bar_chart.y_axis_configs[0].formatter = Some("{c} ml".to_string());
bar_chart.y_axis_configs[1].formatter = Some("{c} °C".to_string());

println!("{}", &bar_chart.svg().unwrap());
svg_to_png(&bar_chart.svg().unwrap()).unwrap();
```

### 使用 JSON

各图表的 JSON 文档可以使用的全部键（类型、默认值和作用）见 [JSON 参数参考](./json-zh.md)。

```rust,no_run
use charts_rs::{BarChart, svg_to_png};
let bar_chart = BarChart::from_json(
    r###"{
        "width": 630,
        "height": 410,
        "margin": {
            "left": 10,
            "top": 5,
            "right": 10
        },
        "title_text": "Bar Chart",
        "title_font_color": "#345",
        "title_align": "right",
        "sub_title_text": "demo",
        "legend_align": "left",
        "series_list": [
            {
                "name": "Email",
                "label_show": true,
                "data": [120.0, 132.0, 101.0, 134.0, 90.0, 230.0, 210.0]
            },
            {
                "name": "Union Ads",
                "data": [220.0, 182.0, 191.0, 234.0, 290.0, 330.0, 310.0]
            }
        ],
        "x_axis_data": [
            "Mon",
            "Tue",
            "Wed",
            "Thu",
            "Fri",
            "Sat",
            "Sun"
        ]
    }"###,
).unwrap();
println!("{}", bar_chart.svg().unwrap());
svg_to_png(&bar_chart.svg().unwrap()).unwrap();
```

### Rust 与 JSON 中的参数

两种方式的参数相同，本文档统一用 JSON 参数名来称呼它们。在 Rust 中，共享的参数按所属元素分组——`title`、`sub_title`、`legend`、`x_axis`、`grid`、`series`、`tooltip`——JSON 参数名就是字段路径用 `_` 连接：

| JSON | Rust |
|------|------|
| `"title_font_size": 18` | `chart.title.font.size = 18.0` |
| `"legend_position": "bottom"` | `chart.legend.position = Some(Position::Bottom)` |
| `"x_axis_data": [...]` | `chart.x_axis.data = vec![...]` |
| `"series_label_font_color": "#333"` | `chart.series.label.font.color = "#333".into()` |
| `"tooltip_show": true` | `chart.tooltip.show = true` |

例外：`x_boundary_gap` 对应 `x_axis.boundary_gap`，`x_axis_type` 对应 `x_axis.kind`，y 轴配置的参数去掉 `axis_` 前缀（`"axis_min"` 对应 `y_axis_configs[0].min`），热力图的 `series` 对象对应 `heatmap_series`（`series` 在所有图表上都是系列的样式分组）。所有 JSON 参数见 [JSON 参数文档](./json-zh.md)。

### 可运行的示例

可运行示例位于 [`examples/`](../examples) 目录，每个都会生成一个 `svg` 文件：

```bash
cargo run --example bar       # 基础柱状图
cargo run --example line      # 平滑折线 + 面积填充 + 均值线 / 标记点
cargo run --example pie       # 南丁格尔（玫瑰）图
cargo run --example sunburst  # 旭日图：标签格式化、分层厚度、动画
cargo run --example sankey     # 桑基流向图（节点由 links 自动推导）
cargo run --example tree       # 节点-连线树图（曲线连线，LR 布局）
cargo run --example histogram  # 直方图：样本在等宽分箱上的分布
cargo run --example polar_bar  # 极坐标柱状图：环绕堆叠的柱，以及圆头环形柱
cargo run --example chord      # 和弦图：节点之间的流量（渐变色带）
cargo run --example gantt      # 甘特图：带进度、里程碑和当前日期的项目计划
cargo run --example map        # 地图：区域（GeoJSON）按数值分段着色
cargo run --example mermaid --features mermaid  # Mermaid 图表（flowchart、sequenceDiagram 等）
```

## 输出

### 图片

默认构建即可生成 SVG。导出位图需要按格式开启 feature：`png`、`jpeg`、`webp`、`avif` 分别提供 `svg_to_png`、`svg_to_jpeg` 等函数（以及对应的 `_with_size` 版本）。按需开启即可，其中 `avif` 会引入较重的 `rav1e` 编码器。内置编码器已通过 [`RasterOptions`](https://docs.rs/charts-rs)（`quality`、`avif_speed`）原生支持 8-bit 调色板量化 PNG 与自定义 JPEG/AVIF 质量；仅在需要对接外部自定义编码器或直接消费原始 RGBA 像素时开启 `raster` feature，调用 `svg_to_rgba`（或 `svg_to_rgba_with`）获取非预乘 8-bit RGBA 像素 `(width, height, rgba)`，即可与库内复用同一份字体库且不引入 `image` 依赖：

```toml
[dependencies]
charts-rs = { version = "2", features = ["png"] }
```

`image-encoder` 是同时开启四种格式的总开关。

图片默认与图表同样大小，也可以指定尺寸：

```rust
use charts_rs::{BarChart, svg_to_png_with_size, svg_to_rgba};
let chart = BarChart::from_json(
    r###"{"series_list": [{"name": "Email", "data": [120, 132, 101]}], "x_axis_data": ["Mon", "Tue", "Wed"]}"###,
).unwrap();
let svg = chart.svg().unwrap();

// 缩放到指定的 800×400
let png = svg_to_png_with_size(&svg, Some(800), Some(400)).unwrap();

// 仅指定宽度，高度按比例自动计算
let png = svg_to_png_with_size(&svg, Some(800), None).unwrap();

// 或直接获取 (width, height, rgba8) 交由外部编码器压缩
let (w, h, rgba) = svg_to_rgba(&svg, Some(800), None).unwrap();
```

在多租户服务中，开启 `raster` feature 后可向 `svg_to_rgba_with`、`svg_to_png_with`、`svg_to_jpeg_with`、`svg_to_webp_with` 或 `svg_to_avif_with` 传入 [`RasterOptions`](https://docs.rs/charts-rs)（不带 `_with` 的旧入口保持 `max_pixels` 无上限以兼容现有调用方）：

| `RasterOptions` 字段 | 默认值 | 说明 |
|---|---|---|
| `scale` | `1.0` | 在确定 `width`/`height` 后的高分屏缩放倍率（有效范围 `(0.0, 4.0]`） |
| `width` | `None` | 缩放前可选基准像素宽度（`height` 为 `None` 时按比例缩放） |
| `height` | `None` | 缩放前可选基准像素高度（`width` 为 `None` 时按比例缩放） |
| `max_pixels` | `16_777_216`（`DEFAULT_MAX_RASTER_PIXELS`） | 分配像素缓冲前检查的最大 `out_width * out_height` 上限（超限报 `limit_exceeded` / `limit.max_pixels`） |
| `background` | `None` | 光栅化前填充在 SVG 底层的可选 [`Color`](https://docs.rs/charts-rs) 背景色 |
| `quality` | `None` | 可选输出质量 `0..=100`（`None` / `Some(0)`：无损 PNG、JPEG `92`、AVIF `90`、无损 WebP；`Some(1..=100)`：8-bit 调色板量化 PNG、指定质量 JPEG/AVIF；WebP 始终无损） |
| `avif_speed` | `None` | 可选 AVIF 编码速度预设 `1..=10`（`1` 最慢最小，`10` 最快；`None` 默认 `9`） |

### 矢量 PDF

开启 `pdf` feature（不依赖 `raster` 与 `image-encoder`）即可通过 `krilla` + `krilla-svg` 将任意图表或图语言 SVG 转换为纯矢量 PDF：

```toml
[dependencies]
charts-rs = { version = "2", features = ["pdf"] }
```

```rust
use charts_rs::{BarChart, PdfOptions, svg_to_pdf, svg_to_pdf_with};

let chart = BarChart::from_json(
    r###"{"series_list": [{"name": "Email", "data": [120, 132, 101]}], "x_axis_data": ["Mon", "Tue", "Wed"]}"###,
)
.unwrap();
let svg = chart.svg().unwrap();

let pdf = svg_to_pdf(&svg).unwrap();
assert!(pdf.starts_with(b"%PDF-1."));

let mut opts = PdfOptions::default();
opts.scale = 0.75;
let scaled = svg_to_pdf_with(&svg, &opts).unwrap();
assert!(scaled.starts_with(b"%PDF-1."));
```

`svg_to_pdf_with_size(&svg, width, height)` 可按整数 pt 尺寸缩放（仅传一边时按纵横比等比计算另一边），`svg_to_pdf_with(&svg, &PdfOptions)` 支持完整的页面与序列化参数控制：

| `PdfOptions` 字段 | 默认值 | 说明 |
|---|---|---|
| `width` | `None` | 缩放前可选基准页面宽度（单位 pt，`height` 为 `None` 时按比例缩放） |
| `height` | `None` | 缩放前可选基准页面高度（单位 pt，`width` 为 `None` 时按比例缩放） |
| `scale` | `1.0` | 在确定 `width`/`height` 后应用的有限正数缩放倍率 |
| `max_page_size` | `14_400.0`（`DEFAULT_MAX_PDF_PAGE_SIZE`） | 允许的最大页面宽/高上限（单位 pt，超限报 `limit_exceeded` / `limit.max_page_size`） |
| `background` | `None` | 绘制 SVG 前铺满整页的可选 [`Color`](https://docs.rs/charts-rs) 背景色 |
| `embed_text` | `true` | 将文字嵌入为可选中的 PDF 字体（`true`）或转为矢量路径轮廓（`false`） |
| `filter_scale` | `4.0` | SVG 滤镜需栅格化为位图时的采样缩放倍率 |
| `compress` | `true` | 是否对 PDF 内容流启用 deflate 压缩 |

### 精简 SVG

`chart.compact = true`（JSON `"compact": true`）会按优化器的方式输出 SVG：去掉空白、路径用相对坐标和 `h`/`v` 简写、网格线与刻度合并为单个 path、公共属性提升到分组、去掉默认值与长十六进制颜色。渲染结果不变，体积通常小 20–30%。对已有的输出可直接调用 `charts_rs::compact_svg(&svg)`。

### 请求级内联主题

在多租户服务端或单次自定义品牌配色场景下，不应向全局 [`add_theme`](https://docs.rs/charts-rs) 注册表写入状态：JSON 中 `"theme"` 可直接传入内联对象（可选 `"extends"` 继承某内置主题并覆写 [`Theme`](https://docs.rs/charts-rs) 的任意样式字段）。Rust 调用方可使用 `resolve_theme_value` 与 `resolve_dark_theme_value` 解析并传入 `DiagramRenderOptions.custom_theme` 和 `DiagramRenderOptions.custom_dark_theme`（`Arc<Theme>`），完全不影响全局主题列表与 `render_fingerprint()`。

```rust
use std::sync::Arc;
use charts_rs::{
    DiagramLanguage, DiagramRenderOptions, render_chart_from_value, render_diagram,
    resolve_dark_theme_value, resolve_theme_value,
};

let bar_svg = render_chart_from_value(
    "bar",
    &serde_json::json!({
        "theme": { "extends": "dark", "background_color": "#0f172a" },
        "x_axis_data": ["A"],
        "series_list": [{ "name": "S", "data": [10] }]
    }),
)
.unwrap();
assert!(bar_svg.contains("#0F172A") || bar_svg.contains("#0f172a"));

let theme = Arc::new(resolve_theme_value(&serde_json::json!({
    "extends": "dark",
    "background_color": "#0f172a",
    "series_colors": ["#38bdf8", "#a855f7"]
})).unwrap());
let dark = Arc::new(resolve_dark_theme_value(&serde_json::json!({
    "extends": "dark",
    "background_color": "#020617"
})).unwrap());
let mut opts = DiagramRenderOptions::default();
opts.custom_theme = Some(theme);
opts.custom_dark_theme = Some(dark);
if cfg!(feature = "dot") {
    let svg = render_diagram(DiagramLanguage::Dot, "digraph { A -> B }", &opts).unwrap();
    assert!(svg.contains("#0F172A") || svg.contains("#0f172a"));
    assert!(svg.contains("@media (prefers-color-scheme: dark)"));
}
```

### 字体转曲自包含 SVG（`text_as_paths`）

在 JSON 中设置 `"text_as_paths": true`（或 Rust API 中设置 `chart.text_as_paths = true` / `DiagramRenderOptions.text_as_paths = true`），所有 32 种核心图表、`MultiChart` 与 8 种图语言都会使用已加载字体将全部 `<text>` / `<tspan>` 转换为自包含字形 `<path>`，并在外层包裹 `<g aria-label="...">` 保留无障碍文本以及旋转 `transform`、悬停提示类（`.ct-trigger` / `.ct-tip`）、`role="img"` 与 `<title>`；同时省略根元素 `font-family`，确保客户端无对应字体时也零错位渲染。

### 自适应深浅色 SVG（`dark_theme`）

传入 `"dark_theme": "dark"` 或仅色域覆写对象（`{"extends": "dark", "background_color": "#0b1120", ...}`，以及 Rust 侧 `DiagramRenderOptions.dark_theme` / `resolve_dark_theme_value`），可在 32 种数据图表、`MultiChart` 与全部 8 种图语言中生成含 `@media (prefers-color-scheme: dark)` CSS 规则的单份自适应 SVG。双遍渲染要求浅色与暗色主题共享完全一致的几何与 DOM 结构（`dark_theme` 内联对象中的非颜色字段会在校验阶段报错；不兼容的已注册主题会返回稳定错误码 `dark_theme_incompatible`）。请注意：`svg_to_png` 等光栅导出按 `resvg` 浅色 CSS 规则渲染；浏览器内 `@media (prefers-color-scheme: dark)` 跟随系统/浏览器深色偏好，而不跟随站点内手动明暗开关。

### 悬停提示（`tooltip_show`）

在 JSON 中设置 `"tooltip_show": true`（或在 Rust 中设置 `chart.tooltip.show = true` / `DiagramRenderOptions.tooltip_show = true`），即可在零脚本情况下输出悬停与无障碍提示：

- 32 种核心数据图表中，30 种（含 `lines`）会在 `"tooltip_show": true` 时生成纯 CSS 触发器（`.ct-trigger`）、无障碍 `<title>` 与相邻 `.ct-tip` 悬停文本标签（支持 `tooltip_font_size`、`tooltip_font_color`、`tooltip_font_weight` 样式配置；`lines` 中非空 `name` 的流向箭头在关闭 `tooltip_show` 时仍保留 `<title>`）。其余两种中，`stat` 在开启 `tooltip_show` 时仅为卡片矩形写入原生 `<title>`（无 `.ct-tip`），`table` 不支持 `tooltip_show`。
- 全部 **8 种图语言**（`mermaid`、`dot`、`dbml`、`wavedrom`、`svgbob`、`plantuml`、`c4`、`d2`）都会为节点、容器及带标签边写入原生 `<title>` 提示（不渲染浮动 `.ct-tip` 文本框，且开启 `allow_links` 时不会在 `<a>` 内重复写入 `<title>`）。

### 入场动画（`animation`）

传入 `"animation": true` 或对象 `{"duration_ms": 600, "stagger_ms": 30, "easing": "ease-out"}`（同时向后兼容 `duration` / `delay` 旧键名），即可在全部 32 种核心图表、`MultiChart`（未显式设置或关闭的子图自动继承）与全部 8 种图语言上启用纯 CSS `@keyframes` 入场动画：

- 折线图按精确几何弧长生成描边 `@keyframes`（无静态 `stroke-dashoffset`），柱状图/瀑布图/子弹图自基线生长，其余图表与图语言按拓扑层级、树深度或时间顺序交错淡入（累计交错上限 `1200` ms）。
- 启用动画时会自动注入 `@media (prefers-reduced-motion:reduce){*{animation:none!important}}` 无障碍降级规则。
- 所有静止属性均保持末帧完整状态，`svg_to_png` / `svg_to_rgba` 光栅化输出与关闭动画时逐像素完全一致。

### 自定义渲染后端

所有单画布图表均提供 `chart.canvas()`，返回与 `chart.svg()` 完全同源的布局后 `Canvas`。外部非 SVG 渲染端（如原生 GPU UI 或 HTML Canvas）可直接读取布局结果绘制，无需重新计算几何或解析 SVG：

- `canvas.view_box()` 返回所有组件坐标所处的 `(width, height)` 逻辑坐标系尺寸。
- `canvas.to_components()` 按绘制顺序返回完整 `Vec<Component>`，末尾包含顶层覆盖文本（标题、副标题及 `texts`，而原始公开字段 `canvas.components` 不包含它们）。
- `canvas.to_primitive_components()` 会自动将复合组件 `Component::Axis`、`Component::Grid` 与 `Component::Legend` 原地展开为 `Component::Line`、`Component::Rect`、`Component::Circle` 与 `Component::Text`（含内联富文本片段时存储在 `Vec<TextSpan>` 中）；若只需按需展开部分复合组件，也可直接调用各自的 `.primitives()`。
- `Component` 已标记 `#[non_exhaustive]`，匹配时请始终保留通配分支 `_ => {}`。组合图表（`MultiChart`）、8 种文本图语言、`sketch` 手绘抖动及 `dark_theme` CSS 双遍模式工作在 SVG 层而非单个 `Canvas` 上。

```rust
use charts_rs::{BarChart, Component, TextSpan};

let mut chart = BarChart::new(
    vec![("Revenue", vec![120.0, 180.0, 150.0]).into()],
    vec!["Q1".into(), "Q2".into(), "Q3".into()],
);
chart.title.text = "Quarterly Revenue".to_string();

let canvas = chart.canvas().unwrap();
let (vw, vh) = canvas.view_box();
assert!(vw > 0.0 && vh > 0.0);

let flat = canvas.to_primitive_components().unwrap();
assert!(flat.iter().any(|c| matches!(c, Component::Rect(_))));
assert!(flat.iter().any(|c| {
    matches!(c, Component::Text(t) if t.text == "Quarterly Revenue" || !t.spans.is_empty() && t.spans.iter().all(|s: &TextSpan| !s.text.is_empty()))
}));
```

## 数据与标签

### 空值数据点

在 JSON 数组中使用 `null` 表示缺失数据，图表会跳过该位置的渲染。

```json
{
  "series_list": [{
    "name": "销售额",
    "data": [120.0, null, 101.0, null, 90.0]
  }]
}
```

在 Rust 中使用 `Option<f32>` 构造系列（`None` 即缺失点）：

```rust
use charts_rs::Series;
let series = Series::new_nullable(
    "销售额".to_string(),
    vec![Some(120.0), None, Some(101.0), None, Some(90.0)],
);
// 或使用元组转换
let series: Series = ("销售额", vec![Some(120.0), None, Some(101.0)]).into();
```

旧的 `NIL_VALUE` 哨兵值（`Series::new` / `Vec<f32>`）仍然可用，会被当作 `None` 处理。

### 标签格式化占位符

`series_label_formatter`、`axis_formatter`、`value_formatter`（仪表盘）等字段均支持以下占位符：

| 占位符 | 含义 |
|--------|------|
| `{c}` | 数据值 |
| `{a}` | 系列名称 |
| `{b}` | 分类名（X 轴标签） |
| `{d}` | 百分比（饼图 / 漏斗图） |
| `{t}` | 千位格式（1.2K、5.6M） |

### 数据标签防重叠

`"series_label_hide_overlap": true` 会隐藏与已绘制标签重叠的数据标签。

### 版权声明与水印

所有图表都支持 `texts`：叠加在图表上的文字，位置可以任意指定。

<p align="center">
  <img src="../asset/image/texts.png" width="60%" alt="带数据来源、版权声明和水印的图表">
</p>

```json
{
  "texts": [
    { "text": "数据来源：网站统计", "left": 10, "bottom": 6, "reserve": true },
    { "text": "© 2026 示例公司", "right": 10, "bottom": 6, "reserve": true },
    { "text": "草稿", "font_size": 72, "font_color": "#00000014", "font_weight": "bold", "rotate": -25 }
  ]
}
```

- 文字按它到图表各边的距离（像素）定位：给出 `left` 时从该处开始，给出 `right` 时在该处结束，两者都不给则水平居中；`top` 与 `bottom` 在垂直方向同理。四个都不给时位于正中央，适合放水印。
- `font_size`（默认 12）、`font_color`（默认与副标题相同）、`font_weight` 设置字体，`rotate` 设置旋转角度。水印建议使用带透明度的颜色，例如 `"#00000014"`。
- 文字最后绘制，位于其它内容之上，默认不占空间——水印本来就是要叠在图上的。想放在坐标轴下方或标题上方的一行文字，加上 `"reserve": true`，图表就会画在剩下的区域里：给了 `top` 或 `bottom` 的文字占用上方或下方的一条，只给了 `left` 或 `right` 的文字占用那一侧的一条。表格、日历图和组合图则是相应变大。
- `MultiChart` 顶层的 `texts` 叠加在整张图上，子图表的 `texts` 叠加在该子图表上。
- 主题也可以带 `texts`：注册一个带版权声明的主题，使用该主题的所有图表都会带上它。图表自己的 `texts` 会取代主题中的（`"texts": []` 表示不要）。

```rust
use charts_rs::{BarChart, TextConfig};

let mut chart = BarChart::new(
    vec![("邮件", vec![120.0, 132.0, 101.0]).into()],
    ["周一", "周二", "周三"].map(String::from).to_vec(),
);
chart.texts.push(TextConfig {
    text: "© 2026 示例公司".to_string(),
    right: Some(10.0),
    bottom: Some(6.0),
    // 放在坐标轴下方，而不是压在轴标签上
    reserve: true,
    ..Default::default()
});
let svg = chart.svg().unwrap();
```

## 坐标轴

### 数值轴与时间轴

折线图、柱状图的 x 轴默认是类目轴（各点等距）。给出 x 值后，x 轴变为连续轴：每个点按其 x 值定位，不等间隔的采样保持真实间距。

```json
{
  "x_axis_title": "时间 (UTC)",
  "y_axis_configs": [{ "axis_title": "温度 (°C)" }],
  "x_axis_values": ["2024-03-01 00:00", "2024-03-01 00:20", "2024-03-01 04:00", "2024-03-01 12:00"],
  "series_list": [
    { "name": "室内", "data": [21.5, 21.8, 20.1, 24.6] },
    { "name": "室外", "x_values": ["2024-03-01 02:00", "2024-03-01 11:00"], "data": [8.2, 14.9] }
  ]
}
```

- `x_axis_values` 由所有系列共享；采样时刻不同的系列可以自带 `x_values`。
- 日期字符串（`2024-03-01`、`2024-03-01 08:30`、`2024-03-01T08:30:00+08:00`）会自动使用时间轴；数字是普通数值，配合 `"x_axis_type": "time"` 时表示 unix 秒。
- 刻度落在整数值或整点时间上。`x_axis_min` / `x_axis_max` 固定范围，`x_axis_formatter` 设置标签格式（`"{c} km"`，时间轴可用 `"%m-%d %H:%M"` 这类模式），`x_axis_time_offset`（相对 UTC 的分钟数，东八区为 480）用于按本地时间显示时间戳。

Rust 中设置 `chart.x_axis.values`（`Vec<f64>`），时间戳再加上 `chart.x_axis.kind = AxisType::Time`。

### 坐标轴标题

`x_axis_title` 显示在 x 轴下方；y 轴配置中的 `axis_title` 沿该轴竖向显示。

## 图表

这里只列出需要多解释几句的图表；每种图表的全部参数见 [JSON 参数参考](./json-zh.md)。

### 折线区间带

折线系列可以附带 `band`：每个点一个下界和一个上界，两者之间的区域用系列颜色半透明填充，用于置信区间、预测范围、每日最低/最高值等场景。

```json
{
  "x_axis_data": ["周一", "周二", "周三", "周四"],
  "series_list": [{
    "name": "预测",
    "data": [120, 132, 128, 141],
    "band": { "lower": [116, 126, 119, 129], "upper": [124, 138, 137, 153] }
  }]
}
```

```rust
use charts_rs::{Series, SeriesBand};
let mut series: Series = ("预测", vec![120.0, 132.0, 128.0, 141.0]).into();
series.band = Some(SeriesBand::new(
    vec![116.0, 126.0, 119.0, 129.0],
    vec![124.0, 138.0, 137.0, 153.0],
));
```

- 区间带跟随折线：系列平滑时区间带也平滑；类目轴、数值轴、时间轴均可用，柱状图中的折线系列同样支持。y 轴范围会自动包含上下界。
- 上界或下界为 `null` 的位置，区间带会断开。
- 只有 `band`、没有 `data` 的系列只绘制区间带（如最低–最高范围）。
- 开启 `tooltip_show` 后，数据点的提示会带上区间，并输出 `data-lower` / `data-upper` 属性。
- 上下界是绝对值：区间带不参与系列堆叠。

### 气泡图

散点图设置 `"bubble": true` 后，系列数据按 `[x, y, size]` 三元组读取，圆的面积随 size 变化（`bubble_min_size` / `bubble_max_size` 设置半径范围）。

### 边际直方图

散点图设置 `"marginal": {}` 后，会画出它自己这些点的分布：图的上方是 x 的分布，图的右侧是 y 的分布。分箱从坐标轴的最小值铺到最大值，所以每根柱正好盖住它统计的那些点。直方图用的就是这张散点图的坐标轴和这些点。

```json
{
  "marginal": { "bin_count": 8, "size": 70 },
  "series_list": [
    {"name": "女性", "data": [161.2, 51.6, 167.5, 59, 159.5, 49.2]},
    {"name": "男性", "data": [174, 65.6, 175.3, 71.8, 193.5, 80.7]}
  ]
}
```

Rust 里是 `chart.marginal = Some(MarginalHistogram { bin_count: 8, ..Default::default() })`。

- `size` 是上方直方图的高度，也是右侧直方图的宽度，单位像素（默认 64）。绘图区至少保留 40 像素。
- `bin_count` 为 `0` 时按点数决定分箱数，最多 40 个。
- 多个系列共用分箱，各自用系列的颜色叠在一起。上下两张直方图各自按自己最高的柱来缩放。
- 气泡算一个点：它的 size 不是任何一条轴上的值。缺一个坐标的点不计入，落在坐标轴范围外的点也不计入。

### 密度等高线

散点图设置 `"contour": {}` 后，会画出它自己这些点的密度等高线，只画线、不填色。每个系列用高斯核估计密度，线画在点的下面，颜色与系列相同。等高线用的就是这张散点图的坐标轴和这些点。

```json
{
  "contour": { "levels": 4, "grid_size": 48 },
  "series_list": [
    {"name": "A", "data": [1, 2.1, 1.4, 1.8, 0.8, 2.4, 1.6, 2, 1.1, 1.7, 0.9, 2.2, 1.3, 2.5, 1.2, 1.9]}
  ]
}
```

Rust 里是 `chart.contour = Some(DensityContour::default())`。

- `levels` 为 `4`（默认）时，线落在最高密度的 20%、40%、60%、80%。`0` 同样是这四条，最多 8 条。
- `grid_size` 是估计密度的网格在每条轴上的格数（默认 64，范围 16 到 128）。
- 带宽按每个轴上点的分散程度来定（Scott 规则）。落在坐标轴上的点少于 8 个的系列不画线。
- 气泡算一个点：它的 size 不是坐标。缺一个坐标的点不计入，落在坐标轴范围外的点也不计入。对数轴在数值的对数上估计密度，所以线仍然盖在点上。

### 直方图

`HistogramChart` 的系列数据就是原始样本，图表会把它统计到等宽的分箱里：

```json
{
  "x_axis_title": "身高 (cm)",
  "series_list": [{ "name": "成年人", "data": [162.4, 171.0, 168.3, 175.9, 158.2, 169.7] }]
}
```

- 默认根据样本自动选择分箱（边界取整数）；可用 `bin_width` 或 `bin_count` 指定，`x_axis_min` / `x_axis_max` 固定范围。
- `"percent": true` 显示各样本内的占比而不是数量。
- 多个系列共用分箱并叠加显示（半透明）；设置相同的 `stack` 名称则改为堆叠。

### 极坐标柱状图

`PolarBarChart` 把柱状图画在极坐标上。类目来自 `x_axis_data`；同一类目内多个系列并排显示，设置相同的 `stack` 名称则堆叠。

```json
{
  "inner_radius": 30,
  "x_axis_data": ["一月", "二月", "三月", "四月"],
  "series_list": [
    { "name": "北部", "stack": "total", "data": [42, 38, 51, 64] },
    { "name": "南部", "stack": "total", "data": [30, 34, 40, 58] }
  ]
}
```

- 默认类目沿圆周排列，柱从圆心向外生长。设置 `"category_axis": "radius"` 后每个类目占一个圆环，柱沿圆周延伸：轴上最大值默认对应四分之三圈（可用 `end_angle` 调整），`"round_cap": true` 让柱的两端变为圆头。
- `start_angle`（从 12 点方向顺时针的角度）旋转图表，`inner_radius` 在中心留出空洞，`radius` 限制大小，`category_gap`（0 到 0.9，默认 0.2）设置类目之间的留白。
- 数值轴使用 `y_axis_configs` 的第一项（`axis_min`、`axis_max`、`axis_split_number`、`axis_formatter`）；`x_axis_hidden` / `y_axis_hidden` 分别隐藏类目标签和数值标签。
- `label_show`、`colors`（每根柱单独的颜色）、`tooltip_show`、`animation` 与柱状图用法一致。

Rust 中使用 `PolarBarChart::new(series_list, x_axis_data)`，再设置 `chart.category_axis = PolarAxis::Radius`。

### 和弦图

`ChordChart` 展示节点之间相互的流量：每个节点是圆周上的一段弧，弧长对应经过它的流量；每条连接是一条横跨圆内的色带，两端的宽度对应它的数值。

```json
{
  "link_gradient": true,
  "links": [
    { "source": "亚洲", "target": "欧洲", "value": 60 },
    { "source": "亚洲", "target": "美洲", "value": 45 },
    { "source": "欧洲", "target": "美洲", "value": 50 }
  ]
}
```

- 节点默认由 `links` 中出现的名称按首次出现的顺序生成；在 `nodes`（`{"name": ..., "color": ...}`）中列出可以固定顺序或颜色。允许节点连接到自身。
- 色带默认使用源节点的颜色；`"link_gradient": true` 时从源节点颜色渐变到目标节点颜色。`link_opacity`（默认 0.5）让重叠的色带互相透出。
- `node_width`（默认 12）是节点环的厚度，`node_gap`（默认 3）是节点之间的间隔角度，`start_angle` 旋转图表，`radius` 限制大小。
- 标签默认是节点名称；`series_label_formatter` 可以加上流量（`{c}`）或占比（`{d}`），例如 `"{b} ({d})"`。`tooltip_show`、`animation` 与其它图表用法一致。

Rust 中使用 `ChordChart::new(vec![], vec![("亚洲", "欧洲", 60.0).into()])`。

### 甘特图

`GanttChart` 把任务以横条形式画在时间轴上：

```json
{
  "now": "2024-03-19",
  "tasks": [
    { "name": "调研", "category": "计划", "start": "2024-03-04", "end": "2024-03-08", "progress": 1 },
    { "name": "设计", "category": "实施", "start": "2024-03-07", "end": "2024-03-22", "progress": 0.6 },
    { "name": "评审", "category": "实施", "start": "2024-03-22" }
  ]
}
```

- 每个任务默认独占一行，行名即任务名；`row` 相同的任务共用一行（如会议室的预订、登机口的航班），此时任务名显示在任务条上。
- `category` 决定任务颜色并作为图例，`progress`（0 到 1）表示完成进度，没有 `end` 的任务是里程碑，`now` 用虚线标出一个时刻。
- x 轴沿用折线图的时间轴：`x_axis_min` / `x_axis_max`、`x_axis_formatter`、`x_axis_time_offset` 均可使用，`"x_axis_type": "value"` 则改为普通数值轴。

Rust 中使用 `GanttChart::new(vec![("调研", start, end).into()])`，时间为 unix 秒。

### 地图

`MapChart` 按数值为地图上的各个区域着色。区域数据以 GeoJSON 形式随参数传入——库本身不内置任何地图数据：

```json
{
  "label_show": true,
  "thresholds": [100, 300],
  "colors": ["#deebf7", "#9ecae1", "#3182bd"],
  "data": [["West", 80], ["East", 420]],
  "geo_json": { "type": "FeatureCollection", "features": [] }
}
```

- `geo_json` 是由 `Polygon` 和 `MultiPolygon` 几何（支持孔洞和岛屿）组成的 `FeatureCollection`；`data` 通过区域名称给出数值，名称取自 feature 的 `name` 属性（可用 `name_property` 指定其它属性）。
- 色阶与热力图一致：从 `min_color` 到 `max_color`，或经过多个 `colors`，或分段（`steps`、`thresholds`）；色阶图例显示在地图旁边。没有数值的区域使用 `empty_color`。
- `projection` 可选 `mercator`（默认）或 `equirectangular`。

Rust 中使用 `MapChart::new(MapRegion::from_geo_json(text, "name")?, data)`。

**地理散点与气泡叠加图层。** 通过 `points`（Rust 中为 `MapPoint`）可在行政区域底图上叠加 `(经度, 纬度)` 点位或单独绘制地理散点。点位 `value` 会按面积比例缩放于 `point_min_size` 与 `point_max_size` 之间，`category` 自动按主题色板分组并生成图例，`point_label_show` 会自动避让绘制点位标签：

<p align="center">
  <img src="../asset/image/map-bubble.png" width="75%" alt="地图区域的地理气泡叠加图层">
</p>

```rust
use charts_rs::{MapChart, MapPoint};

let mut chart = MapChart::new(vec![], vec![]);
chart.point_label_show = true;
chart.points = vec![
    MapPoint::new("Core A", 110.2, 29.7, 760.0),
    MapPoint::new("Edge B", 102.2, 25.5, 210.0),
];
let svg = chart.svg().unwrap();
assert!(svg.contains("<circle"));
assert!(svg.contains("Core A"));
```

**服务端预置命名地图。** 在 HTTP / MCP 服务中，不必每次请求都传输完整的 GeoJSON：可以在启动时调用 `register_geo_json` 预加载，然后在 JSON 中通过名称引用（`list_geo_json()` 可列出已注册的地图名称）。注意仓库中的 `asset/geo/china` 数据仅存在于代码仓库中，不会打包进发布的 crate：

```rust,no_run
use charts_rs::{list_geo_json, register_geo_json, render_chart_from_json};

let geo: serde_json::Value = serde_json::from_str(
    &std::fs::read_to_string("asset/geo/china/100000_full.json").unwrap(),
)
.unwrap();
register_geo_json("china", geo).unwrap();
assert!(list_geo_json().contains(&"china".to_string()));
let svg = render_chart_from_json(
    "map",
    r#"{"geo_json": "china", "data": [["北京市", 100]]}"#,
)
.unwrap();
```

**区域数据从哪里来。** 画真实的地图需要一份对应区域的 GeoJSON 文件，库本身不提供。常见的来源：

| 来源 | 内容 | 使用条款 |
|---|---|---|
| [Natural Earth](https://www.naturalearthdata.com/) | 全球各国及其一级行政区（州、省），有 1:10m、1:50m、1:110m 三种精度；GeoJSON 在[它的仓库](https://github.com/nvkelso/natural-earth-vector)的 `geojson` 目录下。 | 公有领域。 |
| [geoBoundaries](https://www.geoboundaries.org/) | 各国各级行政区划，提供 GeoJSON，也有简化版。 | CC BY 4.0：需注明数据来源。 |
| [GADM](https://gadm.org/) | 各国多级行政区划，提供 GeoJSON 等多种格式。 | 学术及其它非商业用途免费；再分发和商用需事先获得许可。 |
| [DataV.GeoAtlas](https://datav.aliyun.com/portal/school/atlas/area_selector) | 中国的省、市、区县，GeoJSON 格式。全国各省及各省下属市的数据已下载到本仓库的 [`asset/geo/china`](../asset/geo/china/README.md)，其中说明了获取方法。 | 见该站点的使用说明。 |

拿到文件后，使用前留意几点：

- **格式**：读取的是经纬度（单位为度）的 GeoJSON，这也是 GeoJSON 标准的规定。Shapefile、TopoJSON 需要先转换，投影坐标（单位为米）需要先转回经纬度；[mapshaper](https://mapshaper.org/) 两样都能做。
- **大小**：边界上的每个点都会写进 SVG，几 MB 的文件会生成几 MB 的图。先简化到几百像素的图表能表现的精度：

  ```bash
  mapshaper provinces.shp -simplify 10% -o precision=0.001 provinces.geojson
  ```

- **名称**：`data` 按名称查找区域，写法要与文件中的完全一致。名称存在 feature 的哪个属性里因来源而异——`name`、`NAME`、`NAME_1`、`shapeName` 等——先看一下 feature 的 `properties`，再把对应的键传给 `name_property`。
- **条款**：各来源的使用条款不同，见上表。要求注明来源的，可以用 [`texts`](#版权声明与水印) 加一行说明。
- **边界画法**：不同来源对有争议边界的画法不同，一些国家对公开发布的地图另有规定：在中国，向社会公开的地图须经审核。发布前请确认适用的要求。

### 流向线

`LinesChart` 把流量从一点画到另一点。线宽是它的数值，落在 `min_width` 和 `max_width` 之间。`curveness` 让线弯曲（`0` 是直线），终点的箭头标出方向。

没有 `geo_json` 时点在平面上。有它时点是经纬度，投影方式和地图一样，区域画在线的下面。

```json
{
  "curveness": 0.3,
  "lines": [
    {"name": "North", "value": 80, "from": [0, 0], "to": [40, 30]}
  ]
}
```

Rust：`LinesChart::new(vec![((0.0, 0.0), (40.0, 30.0), 80.0).into()])`。
更完整的一张，十六条流向叠在示例国家上，见 `asset/lines_chart/flows.json`。

### 子弹图

`BulletChart` 把各项指标与目标对比，每个指标一行：横条是实际值，横穿它的短线是目标值，背后的色带表示差、中、良等区间。五个指标只占一个仪表盘的位置，适合放进 KPI 报表。

<p align="center">
  <img src="../asset/image/bullet.png" width="60%" alt="五个指标的子弹图">
</p>

```json
{
  "label_show": true,
  "bullets": [
    {"name": "按时办结率 (%)", "value": 92, "target": 95, "ranges": [80, 90, 100], "max": 100},
    {"name": "平均等待 (分钟)", "value": 12, "target": 10, "ranges": [10, 20, 30]}
  ]
}
```

- 每行有自己的刻度：从 0（有负值时从其下方）到最大值之后的第一个整数值，可以用 `min`、`max` 指定。刻度值都是整数值。
- 色带默认取文字颜色的深浅变化，第一段最深；`range_colors` 可以指定颜色。越小越好的指标（如等待时间）通常要把颜色反过来设置。
- `label_show` 在每行右侧写出数值，格式取 `series_label_formatter`；刻度使用 `y_axis_configs` 第一项的格式（`axis_formatter`），`x_axis_hidden` 可以隐藏刻度。

Rust：`BulletChart::new(vec![("CPU", 72.0, 80.0).into()])`，三个值依次是名称、实际值和目标值；`Bullet` 还可以设置色带、刻度范围和颜色。

### 指标卡

`StatChart` 用横向单行或 N 列网格卡片展示核心 KPI，每张卡片包含主标签、大号数值、同比/环比涨跌徽章以及可选迷你走势图。省略 `height` 时，图表会自动按行数计算高度；需要「涨红跌绿」时对调 `up_color` 和 `down_color` 即可。

<p align="center">
  <img src="../asset/image/stat.png" width="80%" alt="四张 KPI 指标卡">
</p>

```json
{
  "items": [
    {"label": "Revenue", "value_text": "$128.4K", "delta": 6.2, "delta_label": "vs yesterday", "sparkline": [92, 98, 105, 101, 114, 121, 128]},
    {"label": "Orders", "value": 3204, "delta": 12.5, "sparkline": [2400, 2650, 2520, 2890, 3010, 3120, 3204]}
  ]
}
```

Rust：`StatChart::new(vec![("Orders", 3204.0).into()])` 用标题和数值创建指标卡，还可在每个 `StatItem` 上设置 `delta`、`unit`、`value_text` 或 `sparkline`。

### 时间轴

`TimelineChart` 将各个时间节点沿水平轴从左到右排列，支持为相邻阶段绘制统一的分段色带，并在每个节点下方纵向堆叠事件卡片。较长的事件文本会按 `event_max_lines` 自动换行并在超出时截断；省略 `height` 时画布会自动适应内容高度。

<p align="center">
  <img src="../asset/image/timeline.png" width="80%" alt="产品路线图时间轴">
</p>

```json
{
  "periods": [
    {"label": "2024 Q1", "section": "Launch", "events": ["Beta"]},
    {"label": "2024 Q2", "section": "Launch", "events": ["GA", "1k users"]}
  ]
}
```

Rust：`TimelineChart::new(vec![("2024", vec!["Beta"]).into()])` 用节点标签和事件列表创建时间轴，也可在每个 `TimelinePeriod` 上设置 `section` 或 `color` 分组着色。

### 小提琴图

向 `BoxPlotChart` 的 `violin_series`（Rust 中使用 `ViolinSeries`）传入每个类目的原始样本数组，或在 `box_series` 上设置 `"box_style": "violin"`，即可绘制镜像一维高斯核密度小提琴图：

<p align="center">
  <img src="../asset/image/box-plot-violin.png" width="75%" alt="接口延迟小提琴图">
</p>

```rust
use charts_rs::{BoxPlotChart, ViolinSeries};

let chart = BoxPlotChart::new_violin(
    vec![ViolinSeries::new(
        "Latency",
        vec![vec![12.0, 14.0, 15.0, 18.0, 40.0, 42.0]],
    )],
    vec!["Search".to_string()],
);
let svg = chart.svg().unwrap();
assert!(svg.contains("<polygon"));
```

可通过 `"inner_box_show": false` 关闭内部 IQR 箱体与中位数圆点，或通过 `"bandwidth"` 手动指定核密度带宽（覆盖 Silverman 经验法则）。

### 岭线图

在 `BoxPlotChart` 上设置 `"box_style": "ridgeline"`（Rust 中使用 `BoxPlotStyle::Ridgeline`）即可将多组一维核密度曲线沿水平数值轴逐行叠放，`ridgeline_overlap`（`0.0..=1.0`，默认 `0.5`）控制峰高交叠程度：

<p align="center">
  <img src="../asset/image/box-plot-ridgeline.png" width="75%" alt="服务延迟岭线图">
</p>

```rust
use charts_rs::{BoxPlotChart, BoxPlotStyle, ViolinSeries};

let mut chart = BoxPlotChart::new_violin(
    vec![
        ViolinSeries::new("Gateway", vec![vec![10.0, 12.0, 14.0, 16.0, 19.0]]),
        ViolinSeries::new("Checkout", vec![vec![24.0, 28.0, 31.0, 35.0, 42.0]]),
    ],
    vec!["Latency".to_string()],
);
chart.box_style = BoxPlotStyle::Ridgeline;
chart.ridgeline_overlap = 0.55;
let svg = chart.svg().unwrap();
assert!(svg.contains("<polygon"));
```

### 冰柱图与火焰图

在 `SunburstChart` 中设置 `"layout": "icicle"` 可切换为矩形分层布局（默认 `"icicle_orient": "top_down"` 自顶向下，设为 `"bottom_up"` 即经典自底向上火焰图），支持传入结构化 `series_data` 或直接传入 `perf` / `inferno` 的 `folded` 栈文本：

<p align="center">
  <img src="../asset/image/sunburst-icicle.png" width="49%" alt="自顶向下冰柱图">
  <img src="../asset/image/sunburst-flame.png" width="49%" alt="folded 栈文本生成的自底向上火焰图">
</p>

```rust
use charts_rs::{IcicleOrient, SunburstChart, SunburstLayout};

let chart = SunburstChart::from_json(
    r#"{
        "layout": "icicle",
        "icicle_orient": "bottom_up",
        "folded": "main;parse_json 120\nmain;render_svg 180"
    }"#,
)
.unwrap();
assert_eq!(chart.layout, SunburstLayout::Icicle);
assert_eq!(chart.icicle_orient, IcicleOrient::BottomUp);
let svg = chart.svg().unwrap();
assert!(svg.contains("<rect"));
```

### 坡度图与端点标签

在 `LineChart` 上设置 `"end_label": "both"`（或 `"end"` / `"start"`），可在折线起点和/或终点旁直接标注系列名与数值，将两期折线转换为坡度图（Slope Chart），并自动进行纵向避让：

<p align="center">
  <img src="../asset/image/line-slope.png" width="75%" alt="云数据库份额坡度图">
</p>

```rust
use charts_rs::{EndLabelPosition, LineChart};

let mut chart = LineChart::new(
    vec![
        ("PostgreSQL", vec![38.0, 49.0]).into(),
        ("MySQL", vec![34.0, 26.0]).into(),
    ],
    vec!["2023".to_string(), "2025".to_string()],
);
chart.end_label = EndLabelPosition::Both;
chart.end_label_formatter = Some("{a} {c}%".to_string());
chart.y_axis_hidden = true;
chart.legend.show = Some(false);
let svg = chart.svg().unwrap();
assert!(svg.contains("PostgreSQL 49%"));
```

### 韦恩图

`VennChart` 按 `venn.js` 的 `{sets, value}` 格式绘制 1–3 个集合及交集的比例面积（默认）或等半径重叠圆：

<p align="center">
  <img src="../asset/image/venn.png" width="75%" alt="按平台划分的活跃用户韦恩图">
</p>

```rust
use charts_rs::{VennChart, VennData};

let mut chart = VennChart::new(vec![
    VennData::from((vec!["Web"], 48.0)),
    (vec!["Mobile"], 38.0).into(),
    (vec!["CLI"], 24.0).into(),
    (vec!["Web", "Mobile"], 16.0).into(),
    (vec!["Web", "CLI"], 9.0).into(),
    (vec!["Mobile", "CLI"], 6.0).into(),
    (vec!["Web", "Mobile", "CLI"], 3.0).into(),
]);
chart.title.text = "Active Users by Platform (k)".to_string();
let svg = chart.svg().unwrap();
assert!(svg.contains("<circle"));
```

- 将 `"proportional"` 设为 `false` 可改用等半径经典韦恩布局。
- 支持 `fill_opacity`、`stroke_width`、`label_show`、单区域 `label` / `color` 与 `value_formatter`（`{c}` / `{t}`）。
- 传入 4 个及以上不同集合名称时会返回 `out_of_range` 校验错误，并建议改用 `"table"` 或 `"heatmap"`。

### 词云图

`WordCloudChart` 使用固定种子的阿基米德螺旋与方向包围盒防重叠算法排版词条（`seed` 保证确定性输出，`rotation_angles` 可混排横排与竖排角度，并同时适配英文与 CJK 字符宽度）：

<p align="center">
  <img src="../asset/image/word-cloud.png" width="75%" alt="Rust 与 AI 系统架构词云图">
</p>

```rust
use charts_rs::{WordCloudChart, WordCloudItem};

let mut chart = WordCloudChart::new(vec![
    WordCloudItem::new("Rust", 100.0),
    WordCloudItem::new("SVG", 78.0),
    WordCloudItem::new("Mermaid", 64.0),
    WordCloudItem::new("Schema", 48.0),
]);
chart.rotation_angles = vec![0.0, -90.0];
let svg = chart.svg().unwrap();
assert!(svg.contains("Rust"));
```

### 表格中的迷你图

`TableChart` 中值为数字数组的单元格会画成迷你图：代替文字画一条反映这组数值走势的小折线，最小值在单元格底部、最大值在顶部，最后一个值上有圆点。

<p align="center">
  <img src="../asset/image/table-sparkline.png" width="60%" alt="带走势迷你图的服务器表格">
</p>

```json
{
  "data": [
    ["服务器", "CPU", "近 24 小时"],
    ["api-1", "72%", [42, 45, 51, 48, 60, 66, 63, 71, 69, 74, 70, 72]],
    ["api-2", "38%", [30, 34, 31, 29, 35, 41, null, null, 37, 38]]
  ]
}
```

- 每个迷你图有自己的刻度：它表现的是这组数值的走势，不用于和其它行比较大小。
- `null` 会让折线断开。`"sparkline_type": "bar"` 改为每个值一根从 0 开始的柱子；`sparkline_color` 设置颜色。
- 单元格里的数字原样显示，`null` 为空单元格。

Rust：`table.sparklines.push(TableSparkline { indexes: vec![1, 2], values: vec![42.0, 45.0, 51.0] })`，`indexes` 依次是行和列。

### 上下排列的图表

`MultiChart` 把子图表上下排列；每个子图表画自己的坐标轴，绘图区从各自 y 轴标签之后开始——股票成交量的标签就比价格的宽。开启 `align_plots` 后绘图区会对齐：都从最靠右的左边缘开始、到最靠左的右边缘结束，同一天在每个子图表里都在同一位置。

<p align="center">
  <img src="../asset/image/multi-aligned.png" width="60%" alt="对齐的一个月价格、成交量和 MACD">
</p>

```json
{
  "align_plots": true,
  "child_charts": [
    {"type": "candlestick", "height": 300, "x_axis_hidden": true, "x_axis_data": ["10-01", "10-02"],
     "series_list": [{"name": "日 K", "data": [100, 101.5, 99.2, 102.1, 101.5, 99.8, 99.1, 102.4]}]},
    {"type": "bar", "height": 120, "legend_show": false, "x_axis_data": ["10-01", "10-02"],
     "series_list": [{"name": "成交量", "data": [1830000, 2240000]}]}
  ]
}
```

- 作用于上下排列的柱状图、折线图、蜡烛图、直方图、散点图、箱线图和瀑布图子图表；用 `x`、`y` 指定了位置的子图表保持各自的绘图区。
- 它是通过这些图表都支持的 `grid_left`、`grid_right` 实现的：绘图区左右边缘离图表边缘的最小距离。分开绘制的图表也可以用它对齐，例如同一页面上的两个 SVG。
- 子图表自己设置了更大的 `grid_left` 时以它为准，其它子图表跟着对齐。

图库中的完整示例见 `asset/multi_chart/aligned.json`：一个月的价格和均线、下方的成交量、再下方的 MACD。成交量柱和 MACD 柱按当天涨跌着红色或绿色（系列的 `colors`，每根柱一个颜色），调色板第一个颜色（图例里 K 线和柱子用的颜色）设为灰色。

### 网格布局

在 `MultiChart` 顶层设置 `columns`（可搭配 `width`、`row_gap`、`column_gap`），并在子图表上指定 `col_span` 和 `row_span`，即可按网格自动排布一页纸报表。网格模式下将忽略 `align_plots` 并以单元格宽度覆盖子图表自身的 `width`；带有显式 `x`、`y` 的子图表仍停留在固定位置；Mermaid 子图表若超出单元格宽度则直接溢出而不缩放。

<p align="center">
  <img src="../asset/image/multi-grid.png" width="75%" alt="两列网格排布的多图表组合">
</p>

```json
{
  "columns": 2,
  "width": 900,
  "gap": 12,
  "child_charts": [
    {"type": "line", "col_span": 2, "height": 260, "x_axis_data": ["Mon", "Tue", "Wed"],
     "series_list": [{"name": "Web", "data": [120, 182, 191]}]},
    {"type": "pie", "height": 280, "series_list": [{"name": "Search", "data": [45]}, {"name": "Direct", "data": [28]}]},
    {"type": "bar", "height": 280, "x_axis_data": ["N", "S"], "series_list": [{"name": "Orders", "data": [180, 240]}]}
  ]
}
```

### 手绘草图模式

在 JSON 中设置 `"sketch": true`（或 `{"roughness": 1.1, "seed": 7}`），或在 Rust 中设置 `chart.sketch = Some(SketchConfig::default())`，即可让数据图表、表格、`MultiChart` 组合图与 Mermaid 图表以决定性的多遍手绘描边与微微泛笔轮廓渲染：

<p align="center">
  <img src="../asset/image/bar-sketch.png" width="60%" alt="手绘风格柱折混合图">
</p>

```rust
use charts_rs::{BarChart, SketchConfig};

let mut chart = BarChart::new(
    vec![("Visits", vec![120.0, 185.0, 160.0]).into()],
    vec!["Mon".into(), "Tue".into(), "Wed".into()],
);
chart.sketch = Some(SketchConfig {
    roughness: 1.1,
    seed: 7,
    font_family: None,
});
let svg = chart.svg().unwrap();
assert!(svg.starts_with("<svg"));
```

- **继承与单图关闭**：`MultiChart` 会将 `sketch` 自动继承给未显式配置或关闭（`"sketch": false`）的子图表。
- **Mermaid `look: handDrawn`**：在 Mermaid 源码的 YAML frontmatter 或 `%%{init}%%` 中设置 `look: handDrawn`（可选 `handDrawnSeed`）即可开启手绘模式；JSON 中显式传入 `"sketch": false` 可关闭回默认风格。

### Mermaid 图表

在 `Cargo.toml` 中开启可选 feature `mermaid`，即可无浏览器纯 Rust 渲染全部 21 类 Mermaid 图种（`flowchart` / `graph`、`sequenceDiagram`、`stateDiagram-v2` / `stateDiagram`、`classDiagram` / `classDiagram-v2`、`erDiagram`、`mindmap`、`quadrantChart`、`pie`、`gantt`、`sankey-beta` / `sankey`、`xychart-beta` / `xychart`、`radar-beta` / `radar`、`treemap-beta` / `treemap`、`timeline`、`packet-beta` / `packet`、`kanban`、`gitGraph`、`block-beta` / `block`、`architecture-beta` / `architecture`、`journey` 与 `requirementDiagram`——同时开启 `c4` feature 时还支持 `C4Context`..`C4Deployment`）：

```toml
[dependencies]
charts-rs = { version = "2", features = ["mermaid"] }
```

```rust
use charts_rs::{MermaidChart, THEME_DARK, mermaid_to_svg, mermaid_validate};

let flow = r#"
---
title: 结账流程
config:
  flowchart:
    curve: linear
    nodeSpacing: 60
---
flowchart LR
  accTitle: 结账流程
  accDescr: 校验购物车并写入数据库
  A["`**Client** _app_`"] --> B@{ shape: diam, label: "Gateway" }
  B -->|OK| C@{ shape: doc, label: "Receipt" }
  click A href "https://example.com/docs" "查看文档" _blank
"#;

// 渲染前校验语法与语义（带行号与拼写提示）
mermaid_validate(flow).unwrap();
let svg = mermaid_to_svg(flow).unwrap();

// 渲染不可信输入时关闭 SVG <a> 链接（JSON 中对应 `"allow_links": false`）
let mut safe_chart = MermaidChart::new(flow);
safe_chart.allow_links = false;
let _safe_svg = safe_chart.svg().unwrap();

let mut chart = MermaidChart::new_with_theme(
    "sequenceDiagram\n  Alice->>Bob: Hello!\n  Bob-->>Alice: Hi!",
    THEME_DARK,
);
chart.width = 720.0;
let _themed_svg = chart.svg().unwrap();
```

- **自适应尺寸与缩放**：`flowchart`、`sequenceDiagram`、`stateDiagram`、`classDiagram`、`erDiagram`、`mindmap`、`packet-beta`、`kanban`、`gitGraph`、`block-beta`、`architecture-beta`、`journey` 与 `requirementDiagram` 在 `width`/`height` 为 `0` 时按内容自适应大小；显式设置宽高时通过 `viewBox` 等比缩放。
- **语法校验与诊断**：`mermaid_validate(source)` 覆盖全部 21 类图表的预处理、语法与语义校验（如 Sankey 环检测、Pie 全零值校验），出错时返回带行号及拼写提示的 `Error::Mermaid`（如 `stateDiagram-v3` 提示 `stateDiagram-v2`，flowchart 中误用 `->>` 提示改用 `-->`）。
- **Frontmatter 与 `%%{init}%%` 配置透传**：支持 `title`、`config.theme`（`base` / `default` / `neutral` / `dark` / `forest`）、`config.themeVariables`（`primaryColor`、`primaryTextColor`、`primaryBorderColor`、`secondaryColor`、`tertiaryColor`、`lineColor`、`textColor`、`titleColor`、`background`、`darkMode`、`clusterBkg`、`clusterBorder`、`edgeLabelBackground`、`noteBkgColor`、`noteBorderColor`、`noteTextColor` 以及 `pie1`–`pie12`、`git0`–`git7`、`cScale0`–`cScale11`、`actor*`、`quadrant*`）、`config.fontFamily`、`config.fontSize`、`config.look`（`handDrawn` / `classic`）、`config.handDrawnSeed`、`config.flowchart.{curve, nodeSpacing, rankSpacing}`（`basis` / `linear` / `step`）、`config.sequence.{mirrorActors, showSequenceNumbers}` 与 `config.xyChart.showLegend`。使用 `theme: base` 或仅设置 `primaryColor` 时，系统会自动推导边框、标题栏、子图底色以及符合对比度的节点文字颜色；Rust (`chart.theme_variables`) 与 JSON (`"theme_variables"`) 显式传入的选项优先级高于源码配置。
- **连线路由**：flowchart、state、class 和 ER 的连线默认是带圆角的正交折线，从节点朝向布局方向的那一侧出入，并在平直的边上均匀分布。flowchart 写 `curve: basis` 时改为平滑曲线（仍然垂直离开节点）；`curve: linear` 保持中心到中心的直线；`curve: step` 等同于默认的正交折线。
- **子图方向**：在 flowchart 的 `subgraph` 内写 `direction TB|BT|LR|RL`，该子图会按自己的方向独立布局，再作为一个整体放进外层（支持嵌套）。与 Mermaid 一致：如果有边把子图内部节点连到外部，子图方向会被忽略；连到子图本身的边不受影响。
- **无障碍与安全超链接**：`accTitle:` 与 `accDescr:` / `accDescr { ... }` 会在根 `<svg>` 上输出 `role="img"`、`aria-labelledby`、`aria-describedby`、`<title>` 与 `<desc>`。`flowchart` / `classDiagram` / `stateDiagram` 中的 `click` / `link` 指令会按协议白名单（仅允许 `http://`、`https://`、`mailto:` 和相对路径，拦截 `javascript:` / `data:`）输出 `<a href="...">`，可通过 `chart.allow_links = false` 或 JSON `"allow_links": false` 全局关闭。
- **语法与样式**：默认继承 `charts-rs` 当前主题配色，支持 `style`、`classDef`、`class`、`:::`、`linkStyle`、v11 `A@{ shape: doc, label: "..." }` 节点语法、多行 Markdown 富文本标签（`` "`...`" ``，支持 `**粗体**` / `*斜体*`），以及甘特图 `excludes` / `includes` / `weekday` / `tickInterval` / `vert` 纵向参考线。
- **组合图表**：`MermaidChart` 实现了 `Chart` trait，并可直接作为 `"type": "mermaid"` 嵌入 `MultiChart`。

### Graphviz DOT 图表

在 `Cargo.toml` 中开启可选 feature `dot`，即可无系统 `graphviz` 依赖、纯 Rust 校验并渲染 Graphviz DOT 图表（`digraph` 走内部 Sugiyama 分层引擎，`graph` 与 `layout=neato|circo` 走力导向 / 环形无重叠布局）：

```toml
[dependencies]
charts-rs = { version = "2", features = ["dot"] }
```

```rust
use charts_rs::{DotChart, dot_to_svg, dot_to_svg_with_theme, dot_validate};

let src = r##"
digraph Architecture {
  rankdir=LR;
  node [shape=box, style="rounded,filled", fillcolor="#eef2ff"];
  Client -> Gateway [label="HTTPS"];
  Gateway -> Database [label="SQL"];
}
"##;

dot_validate(src).unwrap();
let svg = dot_to_svg(src).unwrap();
let dark_svg = dot_to_svg_with_theme(src, "dark").unwrap();

let mut chart = DotChart::new(src);
chart.allow_links = true; // 如需保留安全 URL/href 超链接可显式开启
let _linked = chart.svg().unwrap();
```

- **支持的语法子集**：`strict`、`digraph`（`->`）与无向 `graph`（`--`）、作用域级 `graph`/`node`/`edge` 默认属性、嵌套 `subgraph cluster_*`、`rank=same|min|max|source|sink`、`record`/`Mrecord` 与 HTML `<table ...>` 端口锚点（`node:port[:compass]`）、CSS/X11/HSV 配色、自动文本对比度兜底以及 `splines=ortho|spline|polyline|line|none`。
- **超链接安全策略**：为避免不受信任的 DOT 文本注入链接，`allow_links` 默认为 `false`；设为 `true` 后会对符合协议白名单的 `URL`/`href` 渲染 `<a href="...">`。

### 统一图语言 API

无论编译时启用了哪些图语言 feature，`DiagramLanguage`、`list_diagram_languages`、`validate_diagram`、`render_diagram`、`render_diagram_with_limits`、`diagram_to_svg` 与 `diagram_to_svg_with_theme` 始终可用：

```rust
use charts_rs::{
    DiagramLanguage, DiagramRenderOptions, RenderLimits, list_diagram_languages,
    render_diagram_with_limits, validate_diagram,
};

let enabled = list_diagram_languages();
assert!(enabled.len() <= 8);
assert_eq!(DiagramLanguage::parse("puml"), Some(DiagramLanguage::PlantUml));

let src = "Table users {\n  id int [pk]\n}";
let validation = validate_diagram(DiagramLanguage::Dbml, src);
if cfg!(feature = "dbml") {
    assert!(validation.valid);
    let mut opts = DiagramRenderOptions::default();
    opts.compact = true;
    let svg = render_diagram_with_limits(
        DiagramLanguage::Dbml,
        src,
        &opts,
        &RenderLimits::default(),
    )
    .unwrap();
    assert!(svg.starts_with("<svg"));
} else {
    assert!(!validation.valid);
    assert_eq!(validation.issues[0].code, "feature_disabled");
}
```

- **显式语言与错配诊断**：`validate_diagram` 与 `render_diagram` 从不静默切换语言；例如把 Mermaid 传给 `DiagramLanguage::Dot` 或 `DiagramLanguage::Dbml` 时，会返回 `code: "language_mismatch"` 及包含检测结果的 `suggestion`。
- **默认禁用超链接**：`DiagramRenderOptions::default()` 默认将 `allow_links` 设为 `false`，确保不可信输入不会输出可点击 `<a href>`。
- **新项目与多语言服务推荐入口**：建议优先使用 `DiagramLanguage` + `validate_diagram` / `render_diagram_with_limits`，而非单独调用 `mermaid_to_svg`、`dot_to_svg` 等单语言入口——统一接口会将全部 8 种语言归一到 `Error::Diagram`（携带 `code` 与 `suggestion`）及 `DiagramValidation`，并统一默认禁用超链接。

### DBML 数据库 ER 图

开启可选 `dbml` feature（`features = ["dbml"]`），可通过共享 ER 图引擎渲染 DBML 表结构（`Table`、`Ref`、`Enum`、`TableGroup`、`Project`、`Note`、`indexes`）：

<p align="center">
  <img src="../asset/image/dbml-ecommerce.png" width="70%" alt="DBML 电商表结构 ER 图">
</p>

```rust
use charts_rs::{DbmlChart, dbml_to_svg, dbml_validate};

let src = r#"
Table users {
  id int [pk, increment]
  email varchar [unique, not null]
}
Table orders {
  id int [pk]
  user_id int [ref: > users.id]
}
"#;
dbml_validate(src).unwrap();
let svg = dbml_to_svg(src).unwrap();
let chart = DbmlChart::new(src);
let _svg2 = chart.svg().unwrap();
```

### WaveDrom 波形与寄存器位域

开启可选 `wavedrom` feature（`features = ["wavedrom"]`），可渲染 JSON/JSON5 硬件时序波形（`signal`）与寄存器位域（`reg`）：

<p align="center">
  <img src="../asset/image/wavedrom-timing.png" width="46%" alt="WaveDrom 时序波形图">
  <img src="../asset/image/wavedrom-bitfield.png" width="52%" alt="WaveDrom 寄存器位域图">
</p>

```rust
use charts_rs::{WaveDromChart, wavedrom_to_svg, wavedrom_validate};

let src = r#"{
  signal: [
    { name: 'clk', wave: 'p....' },
    { name: 'req', wave: '01..0' },
    { name: 'data', wave: 'x3.x.', data: ['0x42'] }
  ]
}"#;
wavedrom_validate(src).unwrap();
let svg = wavedrom_to_svg(src).unwrap();
let _svg2 = WaveDromChart::new(src).svg().unwrap();
```

### svgbob ASCII 框图

开启可选 `svgbob` feature（`features = ["svgbob"]`），可将 ASCII 与 Unicode 盒线箭头草图转换为干净的矢量 SVG：

<p align="center">
  <img src="../asset/image/svgbob-architecture.png" width="65%" alt="svgbob ASCII 系统架构图">
</p>

```rust
use charts_rs::{SvgbobChart, svgbob_to_svg, svgbob_validate};

let src = "+--------+     +--------+\n| Client | --> | Server |\n+--------+     +--------+";
svgbob_validate(src).unwrap();
let svg = svgbob_to_svg(src).unwrap();
let _svg2 = SvgbobChart::new(src).svg().unwrap();
```

### PlantUML 子集图表

开启可选 `plantuml` feature（`features = ["plantuml"]`），可校验并渲染 PlantUML 时序图、类图/对象图、现代活动图（`start`、`:action;`、`if/else/endif`、`fork`、`|swimlane|`）、状态图、组件/部署/用例图、`@startmindmap`、`@startwbs` 与 `@startgantt`：

<p align="center">
  <img src="../asset/image/plantuml-sequence.png" width="51%" alt="PlantUML 时序图">
  <img src="../asset/image/plantuml-class.png" width="47%" alt="PlantUML 类图">
</p>

```rust
use charts_rs::{
    DiagramSeverity, PlantUmlChart, plantuml_to_svg, plantuml_validate,
    plantuml_validate_with_warnings,
};

let src = "@startuml\nskinparam sequenceArrowThickness 2\nAlice -> Bob : Hello\nBob --> Alice : Hi\n@enduml";
plantuml_validate(src).unwrap();
let diag = plantuml_validate_with_warnings(src);
assert!(diag.valid);
assert!(diag.issues.iter().any(|i| i.severity == DiagramSeverity::Warning));

let svg = plantuml_to_svg(src).unwrap();
let _svg2 = PlantUmlChart::new(src).svg().unwrap();
```

- **安全边界与子集规则**：禁止读取本地文件与网络 URL 的 `!include`，并拒绝 `!define` / `!procedure` / `!if` / `!foreach` 等通用预处理指令；白名单外的 `skinparam` 指令会忽略并发出 `DiagramSeverity::Warning`，同时保持 `valid: true`。
- **PlantUML C4 联动**：同时启用 `plantuml` 与 `c4` feature 时，`@startuml` 内的 `!include <C4/C4_*>` 与 C4 stdlib 宏（`Person`、`System`、`Container`、`Rel` 等）会自动路由至共享 C4 引擎渲染。

### C4 架构图

开启可选 `c4` feature（`features = ["c4"]`），可通过同一套 C4 引擎渲染 **Structurizr DSL**、**Mermaid C4**（`C4Context`..`C4Deployment`）与 **PlantUML C4** 五级架构视图：

<p align="center">
  <img src="../asset/image/c4-structurizr.png" width="75%" alt="基于 Structurizr DSL 的 C4 容器图">
</p>

```rust
use charts_rs::{C4Chart, c4_to_svg, c4_validate};

let src = r#"
workspace {
  model {
    user = person "Customer"
    api = softwareSystem "Order API"
    user -> api "Places orders" "HTTPS"
  }
  views {
    systemContext api {
      include *
      autoLayout lr
    }
  }
}
"#;
c4_validate(src).unwrap();
let svg = c4_to_svg(src).unwrap();
let _svg2 = C4Chart::new(src).svg().unwrap();
```

### D2 图表

开启可选 `d2` feature（`features = ["d2"]`），可渲染声明式 D2 架构图、嵌套容器、21 种内置形状、`sql_table`、`class` 类图及 `style.*` 样式：

<p align="center">
  <img src="../asset/image/d2-architecture.png" width="85%" alt="D2 嵌套容器架构图">
</p>

```rust
use charts_rs::{D2Chart, d2_to_svg, d2_validate};

let src = "direction: right\nweb: Web App\napi: API Gateway\ndb: Postgres { shape: cylinder }\nweb -> api: HTTPS\napi -> db: SQL";
d2_validate(src).unwrap();
let svg = d2_to_svg(src).unwrap();
let mut chart = D2Chart::new(src);
chart.allow_links = false;
let _svg2 = chart.svg().unwrap();
```

### 源格式转译器

开启可选 `sources` feature（`features = ["sources"]`），可将 10 种结构化工程制品确定性转译为 Mermaid 或 Graphviz DOT 源码（`convert_source` / `convert_source_with_limits` 仅产出图语言文本；如需通过 `convert_and_render_source` / `convert_and_render_source_with_limits` 直接出图，还需同时开启目标图语言 feature `mermaid` 或 `dot`，例如 `features = ["sources", "mermaid"]`）：

| 源格式（`SourceFormat`） | 标识（Slug） | 目标图语言与图种 |
|---|---|---|
| `SqlDdl` | `sql_ddl` | Mermaid `erDiagram` |
| `MarkdownOutline` | `markdown_outline` | Mermaid `mindmap` |
| `Json` | `json` | Mermaid `mindmap` |
| `OpenApi` | `open_api` | Mermaid `classDiagram` |
| `JsonSchema` | `json_schema` | Mermaid `classDiagram` |
| `GraphqlSdl` | `graphql_sdl` | Mermaid `classDiagram` |
| `Protobuf` | `protobuf` | Mermaid `classDiagram` |
| `CargoMetadata` | `cargo_metadata` | Graphviz DOT `digraph` |
| `GoModGraph` | `go_mod_graph` | Graphviz DOT `digraph` |
| `PackageLock` | `package_lock` | Graphviz DOT `digraph` |

```rust
use charts_rs::{
    DiagramLanguage, DiagramRenderOptions, SourceFormat, convert_and_render_source,
    convert_source, list_source_formats,
};

assert_eq!(list_source_formats().len(), 10);
let ddl = "CREATE TABLE users (id INT PRIMARY KEY);\nCREATE TABLE posts (id INT PRIMARY KEY, user_id INT REFERENCES users(id));";
let converted = convert_source(SourceFormat::SqlDdl, ddl).unwrap();
assert_eq!(converted.language, DiagramLanguage::Mermaid);

if cfg!(feature = "mermaid") {
    let (_conv, svg) = convert_and_render_source(
        SourceFormat::SqlDdl,
        ddl,
        &DiagramRenderOptions::default(),
    )
    .unwrap();
    assert!(svg.starts_with("<svg"));
}
```

## 命令行

安装单文件 `charts-rs` 命令行工具（无需 Node.js 或无头浏览器；`--features cli` 会启用全部 8 种图语言、`sources`、`image-encoder` 与 `pdf`，也可按需使用 `--no-default-features --features mermaid` 或 `--features "mermaid,png"` 等最小 feature 组合编译）：

```sh
cargo install charts-rs --features cli
```

常用用法（渲染 Mermaid、JSON 图表、标准输入输出管道与 CI 校验）：

```sh
# 将 Mermaid 文件渲染为深色主题、2 倍分辨率的 PNG
charts-rs -i flow.mmd -o flow.png -t dark -s 2

# 将 JSON 图表配置（含 "type": "bar" 等）渲染为 SVG
charts-rs -i chart.json -o chart.svg

# 无 "type" 字段的 JSON 可通过 --type 指定图表类型
charts-rs -i metrics.json --type line -o metrics.png

# 从标准输入读取并输出到标准输出
cat a.mmd | charts-rs -i - -o - > a.svg

# 仅校验不输出文件，报错带行号，适合 CI 与 pre-commit
charts-rs --check docs/*.mmd
```

运行 `charts-rs --help` 查看完整参数列表（`-i`/`--input`、`-o`/`--output`、`-e`/`--outputFormat`、`--type`、`--language`、`--source-format`、`--check`、`-t`/`--theme`、`-w`/`--width`、`-H`/`--height`、`-b`/`--backgroundColor`、`-s`/`--scale`、`--quality`、`-c`/`--configFile`、`--font`、`--font-family`、`-q`/`--quiet`、`--list-types`、`--list-languages`、`--list-themes`）。

- **输入与输出识别**：`.mmd`/`.mermaid` 识别为 Mermaid，`.dot`/`.gv` 识别为 Graphviz DOT，`.dbml` 识别为 DBML，`.wavedrom` 识别为 WaveDrom，`.puml`/`.plantuml`/`.iuml`/`.pu` 识别为 PlantUML，`.dsl`/`.c4` 识别为 C4，`.d2` 识别为 D2，`.bob`/`.svgbob` 识别为 svgbob，`.json` 识别为 JSON（未含 `"type"` 字段时用 `--type` 指定；WaveDrom `.json` 文件需显式传 `--language wavedrom`）；`--source-format <fmt>` 可将 `sql_ddl`、`markdown_outline`、`json`、`open_api`、`json_schema`、`graphql_sdl`、`protobuf`、`cargo_metadata`、`go_mod_graph`、`package_lock` 转译后再渲染；stdin（`-`）与其他扩展名在去除前导空白与注释后，以 `{` 开头按 JSON 解析，以 `[strict] digraph` 或 `[strict] graph [id]? {` 开头按 DOT 解析，否则按 Mermaid 解析（显式 `--language` 时优先）。未传 `-o` 时，文件输出到 `<input>.<ext>`（如 `flow.mmd.svg`），stdin 输出到 stdout。输出格式优先取 `-e`，其次取 `-o` 扩展名（`.svg`、`.pdf`、`.png`、`.jpg`/`.jpeg`、`.webp`、`.avif`）。
- **配置优先级**：`-c` 配置文件 < 输入文档 < 命令行参数。命令行覆盖项（`-t`、`-w`、`-H`、`-b`/`--backgroundColor`、`--font-family`）同时适用于全部数据图表与 8 种图语言。
- **退出码**：`0` 成功，`1` 输入无效 / 校验失败 / 渲染或读写错误，`2` 参数用法错误。
- **与 `mmdc` 的差异**：`-t`/`--theme` 使用 `charts-rs` 主题名（`--list-themes` 查看），其中 `default` 会自动映射为 `light`；`-c` 接收 `charts-rs` 图表 JSON 选项而非 Mermaid JS 配置（Mermaid 配置请在源码中使用 YAML frontmatter 或 `%%{init}%%`）；暂不包含 `--watch`、预编译二进制 / Homebrew / Docker、`-C` CSS 与 `-p` puppeteer 配置；支持 `-o out.pdf` / `-e pdf` 导出矢量 PDF（`-s` 按比例缩放页面尺寸）以及 Markdown 外链模式 `-e pdf`。

### Markdown 文档

输入 `.md` / `.markdown` 文件时，CLI 会扫描围栏代码块中的 `mermaid`（`mermaid`）、`dot` / `graphviz`（`dot`）、`dbml`（`dbml`）、`wavedrom`（`wavedrom`）、`svgbob` / `bob`（`svgbob`）、`plantuml` / `puml`（`plantuml`）、`c4` / `structurizr`（`c4`）、`d2`（`d2`）、`charts-rs` 与 `chart`（需含顶层 `"type"` 字段的 JSON）；其他语言代码块以及更外层嵌套围栏（如四反引号包裹的三反引号示例）会原样保留：

```sh
# 将代码块渲染为按内容哈希命名的 SVG 文件，连同输出文档写入 out/
charts-rs -i README.md -o out/

# 将光栅 PNG 图片输出到相对于输出文档的 img/ 目录
charts-rs -i README.md -o out/ -a img -e png

# 将 SVG 直接内联写入输出 Markdown，或通过 stdout 输出内联结果
charts-rs -i README.md --inline -o README.rendered.md
charts-rs -i README.md -o - > README.rendered.md

# 仅校验文档中的全部图表代码块，报错附带 Markdown 绝对行号
charts-rs --check docs/*.md
```

- **缓存与防误覆盖**：外置图片按 `<chart_type>-<hash>.<ext>` 命名（哈希基于图表类型、合并后的配置、库版本以及非默认的 `MarkdownOptions` `scale` / `quality` / `font_salt` 计算）；目标文件已存在时会直接复用（计入 `cached`）。若 `-o` 指向输入文件本身，CLI 会拒绝覆盖并报错退出（状态码 `2`）。
- **逐块上限与行号诊断**：传入 `MarkdownOptions::limits`（`Option<RenderLimits>`）可对每个代码块施加统一的资源上限检查。单个代码块出错不会中断整篇文档渲染；失败块会原样保留并在前方插入 HTML 诊断注释（`<!-- charts-rs: line N: ... -->`），同时按 Markdown 绝对行号输出错误并返回退出码 `1`。

也可在 Rust 代码中直接调用无 IO 的 `render_markdown`：

```rust
use charts_rs::{MarkdownOptions, render_markdown};

let md = r#"
# Report

~~~charts-rs
{"type": "bar", "series_list": [{"name": "A", "data": [10, 20]}], "x_axis_data": ["X", "Y"]}
~~~
"#;

let out = render_markdown(md, &MarkdownOptions::default());
assert!(out.issues.is_empty());
assert!(out.markdown.contains("<svg"));
```

## 字体

```rust
use charts_rs::{DEFAULT_FONT_DATA, add_font_buffers, add_font_files, add_fonts};

// 直接从磁盘读取并移交所有权（零额外拷贝）：
add_font_files(["path/to/Regular.otf", "path/to/Bold.otf"]).unwrap();

// 或把已读出的 Vec<u8> 直接移交：
let buf = std::fs::read("path/to/font.ttf").unwrap();
add_font_buffers([buf]).unwrap();

// 也支持传入切片借用（例如静态嵌入的字节）：
add_fonts(&[DEFAULT_FONT_DATA]).unwrap();
```

字体按其字体族名称注册，并且包含各种语言的名称：`"font_family": "PingFang SC"` 与 `"苹方-简"` 是同一个字体。字体集合（`.ttc`）中的每个字体都会注册，文字宽度按该字体族的常规体测量。`get_font_families()` 可列出全部名称。字体注册内部按字节内容幂等去重，重复传入相同字体不会多占内存，且光栅化（`raster` feature / `svg_to_rgba`）与矢量 PDF 导出（`pdf` feature / `svg_to_pdf`）均通过 `Arc` 共享同一份底层字节。

未注册的 `font_family` 仍会写入 SVG（由查看器解析），但文字宽度按默认字体测量。

字体只保留原始字节，字形在测量文字时按需读取，因此加载大体积的中文字体也只占用字体文件本身大小的内存。

**HTTP / MCP 服务端部署提示：** 如果需要渲染包含中文、日文或韩文字符的图表，请在服务启动时用 `add_font_files` / `add_font_buffers` 预加载对应字体，并用 `get_font_families()` 向客户端暴露可用字体列表；若服务需要对接外部自定义编码器或直接消费像素，仅开启 `raster` 调用 `svg_to_rgba` 即可复用同一份字体内存（内置位图压缩可直接使用 `RasterOptions` 的 `quality` / `avif_speed`）；否则文字宽度测量会回退到 `Roboto` 导致排版偏差，光栅图导出（如 PNG）也可能缺字。

## 资源上限

在多租户 HTTP API 或云端 MCP 服务中渲染不受信任的 JSON、图语言源码或结构化源文件时，请向 `RenderLimits` 传入受限入口（`validate_chart_json_with_limits`、`render_chart_from_json_with_limits`、`render_chart_from_value_with_limits`、`validate_diagram_with_limits`、`render_diagram_with_limits`、`convert_source_with_limits`、`convert_and_render_source_with_limits` 以及 `MarkdownOptions::limits`），光栅导出则调用接收 `RasterOptions` 的 `svg_to_*_with`，矢量 PDF 导出则传入 `PdfOptions` 至 `svg_to_pdf_with`。

不带 `_with_limits` / `_with` 的既有入口（`render_chart_from_json`、`render_diagram`、`convert_source`、`<Chart>::svg`、`svg_to_png`）刻意保留各后端原有的 legacy 上限，绝不收紧既有调用方。

### 默认值与映射规则

| 字段 | 默认值 | 约束内容 |
|---|---|---|
| `max_json_bytes` | `1 MiB`（`1_048_576`） | JSON 图表请求体与 JSON 类 `sources`（`json`、`open_api`、`json_schema`、`cargo_metadata`、`package_lock`） |
| `max_canvas_side` | `8192.0` | 图表或图语言画布 `width` / `height` 像素边长 |
| `max_data_points` | `100_000` | JSON 数组总元素数（同时约束 `apply_stack_percent` 堆叠数组上界） |
| `max_*_source` | `64 KiB`（`65_536`） | 内嵌在 JSON `mermaid` / `dot` / `dbml` / `wavedrom` / `svgbob` / `c4` / `plantuml` / `d2` 图表中的 `source` 字符串字节长度 |
| `max_diagram_source` | `64 KiB`（`65_536`） | `validate_diagram_with_limits` / `render_diagram_with_limits` 源码与文本型 `sources`（`sql_ddl`、`markdown_outline`、`graphql_sdl`、`protobuf`、`go_mod_graph`） |
| `max_nodes` | `2_000` | 节点 / 参与者 / 实体 / 块 / 任务 / 树节点 / 词云词条 / 直方图分箱 / 栅格单元格倍率预算（`multi` 多子图累计；预测量不重复计数） |
| `max_edges` | `8_000` | 边 / 状态转移 / 类关系 / 外键引用 / DBML 列与 Ref / svgbob 非边框连线（`multi` 多子图累计） |
| `max_nesting_depth` | `64` | 递归 JSON 树、容器、`subgraph`、复合状态、C4 边界、信号组、JSON5 与 DDL/SDL/Proto 嵌套层级 |
| `max_layout_work` | `2_000_000` | 纯确定性整数工作量预算（严禁读系统时钟）：优化迭代型引擎提前收敛正常出图；构造型计算（KDE / `chord` / `svgbob`）超限返回 `limit_exceeded` |
| `max_svg_bytes` | `16 MiB`（`16_777_216`） | `_with_limits` 渲染器输出 SVG 字符串的最大字节数 |

各后端具体映射与超限行为（详见英文指南 [Resource limits](./guide.md#resource-limits)）：

- **数据图与 `MultiChart`**：`graph`/`sankey`/`chord`/`tree`/`treemap`/`sunburst`（含 `series_data` 与 `folded` 栈行数/合并节点数）/`word_cloud`/`venn`/`histogram` 按结构元素计入 `max_nodes` / `max_edges` / `max_nesting_depth`；`force`、`sankey` / `venn` 松弛与词云螺旋碰撞在耗尽 `max_layout_work` 时确定性提前停止并出图；`scatter` 二维 KDE、`box_plot` 一维小提琴与岭线 KDE 及 `chord` 布局超限返回 `limit_exceeded`（`limit.max_layout_work`）。`MultiChart` 的测量预跑会自动回滚节点/边计数只保留工作量消耗，并跨子图累计总结构预算。
- **10 种 `sources` 转译器**：按实际包/表/类型/模块/大纲节点/JSON 节点计入 `max_nodes` / `max_edges` / `max_nesting_depth`；`convert_and_render_source_with_limits` 在“转译阶段”与“图渲染阶段”使用独立计数范围，不重复扣减同一张图。
- **8 种图语言**：`mermaid`（含全部 21 类图种与 C4）、`dot`、`plantuml`（全 7 个子解析器与 C4）、`dbml`、`c4`、`d2`、`wavedrom`（`signal` 通道与 `reg` 位域，且要求 `lanes * cycles <= max_nodes * 16`）、`svgbob`（图形与非边框连线，`rows * cols <= max_nodes * 40` 且栅格扫描/提取受 `max_layout_work` 构造预算保护）。`sugiyama`、`force`、`architecture` 端口布线与 `block` Hanan 绕障均在 `max_layout_work` 耗尽后确定性退化出图，不报错且两次输出逐字节一致。

## 错误码与 feature 标签

`charts-rs` 将机器可读的错误码（`ValidationIssue::code`、`DiagramIssue::code`、`Error::code()`）与子集外构造 / 资源上限 `feature` 标签（`ValidationIssue::feature`、`DiagramIssue::feature`）作为面向托管服务与云端 MCP 的 semver 公共契约：

- 新增错误码或 `feature` 标签属于 **minor** 兼容变更；
- 删除或改名已有错误码或 `feature` 标签属于 **major** 破坏性变更；
- 当某项不支持语法在后续版本实现后，对应标签会设置 `retired_in` 并继续保留在 `feature_tags()` 注册表中，永不删除。

通过 `error_codes()` 与 `feature_tags()` 可在运行时获取完整登记表，全量条目与英文文档 [guide.md](./guide.md#error-codes-and-feature-tags) 一致：

- **错误码分类**：`core`（`params`、`json`、`font_not_found`、`parse_font`、`io`、`dark_theme_incompatible`）、`validation`（JSON Schema 校验与各图语言 `*_syntax`、`limit_exceeded` 等）、`diagram`（`feature_disabled`、`language_mismatch`、`syntax_error`、`unsupported_syntax`、`legacy_activity_unsupported`、`unsafe_include`、`unsafe_import`、`nesting_limit`、`grid_too_large` 等）、`raster`（`image_size`、`image_raw`、`svg_parse`、`image_encode`）、`pdf`（`pdf_encode`）与 `source`（`invalid_json`、`yaml_unsupported`、`invalid_openapi`、`no_tables` 等共 77 个）。
- **已登记的 `feature` 标签域**：`limit.*`（`max_json_bytes`、`max_canvas_side`、`max_data_points`、`max_source_bytes`、`max_nodes`、`max_page_size`、`max_edges`、`max_nesting_depth`、`max_layout_work`、`max_svg_bytes`、`max_pixels`）、`chart.*`（`unknown_type`、`feature_disabled`）、`mermaid.*`（`zenuml`、`c4_disabled`、`unsupported_syntax`，另含已随 v2.8.0 实现保留的历史标签 `journey` 与 `requirement_diagram`）、`plantuml.*`（`legacy_activity`、`timing`、`salt`、`nwdiag`、`archimate`、`ditaa_dot`、`ebnf_regex`、`json_yaml`、`preprocessor_define`、`unsafe_include`、`ignored_skinparam`、`unsupported_syntax`）、`d2.*`、`c4.*`、`dbml.*`、`wavedrom.*`、`dot.*`、`svgbob.*`，以及源格式域 `open_api.*`（`yaml_input`）、`sql_ddl.*`（`unsupported_syntax`）、`graphql_sdl.*`（`unsupported_syntax`）、`protobuf.*`（`unsupported_syntax`）。

完整条目明细见英文指南 [Error codes and feature tags](./guide.md#error-codes-and-feature-tags)。

## 确定性输入修复

默认渲染与校验入口**绝不静默改写**输入；托管 API 或上层调用方可通过 [`repair_chart_json`](https://docs.rs/charts-rs)（`repair_chart_json_with_limits`、`repair_chart_json_with_options`）与 [`repair_diagram`](https://docs.rs/charts-rs)（`repair_diagram_with_limits`）显式启用确定性纠偏，并向模型返回 `applied_fixes` 与 `remaining`：

- **JSON 白名单修复**：唯一候选且编辑距离 `<= 2` 的拼写纠错（跳过平局/冲突，fix code `rename_field`）、严格数值字符串转换（拒绝千分位逗号/`NaN`/`inf` 并保护表格文本格与日期串，`number_from_string`）、`"true"`/`"false"` 转布尔（`bool_from_string`）、枚举/内置主题/子图类型大小写归一（`normalize_enum_case`）、3/4/6/8 位裸 Hex 颜色补 `#`（`prepend_color_hash`），并支持 `multi` 与内联 `theme` 递归以及图语言 `"source"` 联动修复。
- **图语言源码修复**：剥离前导 UTF-8 BOM（`strip_bom`）、CRLF/CR 统一为 LF（`normalize_crlf`），以及在匹配语言标签且不含内部闭围栏冲突时安全剥离最外层 Markdown 围栏（`strip_markdown_fence`）。

```rust
use charts_rs::{
    DiagramLanguage, RenderLimits, render_chart_from_value_with_limits,
    render_diagram_with_limits, repair_chart_json_with_limits,
    repair_diagram_with_limits,
};

let limits = RenderLimits::default();
let broken_json = serde_json::json!({
    "theme": "Dark",
    "widht": "480",
    "background_color": "0f172a",
    "title_align": "Left",
    "x_axis_data": ["A", "B"],
    "series_list": [{"name": "S", "lable_show": "true", "data": ["10", "20"]}]
});
let json_outcome = repair_chart_json_with_limits("bar", &broken_json, &limits).unwrap();
assert!(json_outcome.remaining.is_empty());
assert!(!json_outcome.applied_fixes.is_empty());
let svg = render_chart_from_value_with_limits("bar", &json_outcome.value, &limits).unwrap();
assert!(svg.starts_with("<svg"));

let fenced = "\u{feff}```mermaid\r\nflowchart LR\r\n  A --> B\r\n```";
let diag_outcome = repair_diagram_with_limits(DiagramLanguage::Mermaid, fenced, &limits);
if cfg!(feature = "mermaid") {
    assert!(diag_outcome.remaining.is_empty());
    let d_svg = render_diagram_with_limits(
        DiagramLanguage::Mermaid,
        &diag_outcome.source,
        &Default::default(),
        &limits,
    )
    .unwrap();
    assert!(d_svg.starts_with("<svg"));
}
```
