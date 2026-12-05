# charts-rs 演进路线图

> - 核对基线：`v2.4.1`
> - 文档日期：2026-11-29（2026-12-05 补充 R-20–R-29：面向 MCP 的图语言 / 源格式扩展）
> - 定位说明：本文是 `charts-rs` 的总体演进路线图，汇总并校准了基于 `v2.4.1` 的能力盘点与多方交互确认后的版本排期。Mermaid 引擎的架构设计、已知问题及各增强项技术细节统一维护在 [mermaid-issues.md](./mermaid-issues.md)（本文仅记录优先级与版本归属，避免两处重复维护）。相关领域术语见 [CONTEXT.md](../CONTEXT.md)。

## 目录

- [一、评审结论](#一评审结论)
- [二、总览表](#二总览表)
- [三、各版本详述](#三各版本详述)
  - [v2.5：补齐报表与 AI 高频短板、落地 CLI 工具链](#v25补齐报表与-ai-高频短板落地-cli-工具链)
  - [v2.6：深化架构图、统计地理表达与视觉风格](#v26深化架构图统计地理表达与视觉风格)
  - [v2.7：内部布局层下沉与 Graphviz DOT 接入](#v27内部布局层下沉与-graphviz-dot-接入)
  - [v2.8：图引擎层下沉与图语言统一入口](#v28图引擎层下沉与图语言统一入口)
  - [v2.9：PlantUML 子集](#v29plantuml-子集)
  - [v2.10：C4、svgbob、D2 与源格式扩展](#v210c4svgbobd2-与源格式扩展)
- [四、完成定义（Definition of Done）](#四完成定义definition-of-done)
- [五、待定池（Backlog）](#五待定池backlog)
- [六、非目标（Non-Goals）](#六非目标non-goals)

---

## 一、评审结论

对照 `v2.4.1` 代码库实况，对「charts-rs 图表能力盘点与演进路线分析」逐项核实与校准，结论如下：

### 采纳

| 主题 | 核实结论与代码依据 |
| :--- | :--- |
| 纯 Rust 服务端核心定位 | 28 种数据图 + `MultiChart` 组合 + 13 种 Mermaid 图（`mermaid` feature）、10 套内置主题（[theme.rs](../src/charts/theme.rs)）、自定义字体测量 `measure_text_width_family`（[font.rs:700](../src/charts/font.rs#L700)）、双层 JSON Schema（`Essential` / `Full`）与 `RenderLimits`（[schema.rs](../src/charts/schema.rs)），整体底座成熟。 |
| 散点与统计复用基础 | `ScatterChart` 已内置高斯 KDE 密度等高线（`MIN_CONTOUR_POINTS` / `density_grid`，[scatter_chart.rs:532](../src/charts/scatter_chart.rs#L532)）、多项式回归（`fit_polynomial`，[scatter_chart.rs:110](../src/charts/scatter_chart.rs#L110)）与边缘直方图（`marginal_bins`，[scatter_chart.rs:325](../src/charts/scatter_chart.rs#L325)）。 |
| `MultiChart` 网格缺口 | 当前 `MultiChart` 仅支持纵向自动堆叠或 `ChildChart::*(chart, Option<(f32, f32)>)` 绝对定位，缺少声明式网格（[multi_chart.rs:39-131](../src/charts/multi_chart.rs#L39-L131)）。 |
| 局部原语与地理投影可复用 | `TableSparkline` 与 `render_sparkline`（[table_chart.rs:41](../src/charts/table_chart.rs#L41)、[table_chart.rs:458](../src/charts/table_chart.rs#L458)）可直接支撑指标卡趋势图；`MapChart::project`（[map_chart.rs:374](../src/charts/map_chart.rs#L374)）与 `project_geo`（[lines_chart.rs:334](../src/charts/lines_chart.rs#L334)）可直接支撑地理点/气泡图层。 |
| 报表与 AI 高频方向 | 指标卡、声明式网格、棒棒糖/哑铃变体、时间轴与轻量 Mermaid 图类型（`timeline`/`kanban`/`packet-beta`/`gitGraph`）优先级判断准确。 |

### 调整（附理由）

| 原分析判断 | 调整后决策 | 调整理由 |
| :--- | :--- | :--- |
| 「常规 BI 与 ECharts 高频类型覆盖率 85% 以上」 | 删除该百分比表述 | 缺乏统一可量化的分母与统计口径，无法在仓库内客观核实。 |
| `TimelineChart` 与 Mermaid `timeline` 分别实现 | 合并为一套实现，放入 `v2.5`（R-04） | 沿用现有 `gantt`（[gantt.rs](../src/charts/mermaid/adapters/gantt.rs)）与 `sankey`（[sankey.rs](../src/charts/mermaid/adapters/sankey.rs)）的适配器模式：新增 `TimelineChart` 数据图，Mermaid `timeline` 作为适配器复用同一套渲染。 |
| 词云图（`WordCloudChart`）工作量「中低」、放 `v2.5` | 工作量修正为 `M`，调整至 `v2.6`（R-12） | 虽然文本宽度测量可直接复用，但确定性螺旋排布、CJK 分词/混排、紧密碰撞检测与可读性调优复杂度不低。 |
| 坡度图（Slope）列为 P0 | 下放至 `v2.6`（R-13），仅补 `LineChart` 端点系列名标签 | 现有 `LineChart` 配合双类目即可表达坡度图，主要缺口是端点处的系列名称标签，无需单列 P0。 |
| Mermaid `architecture-beta` 工作量「中」、列为 P0 | 工作量修正为 `L`，调整至 `v2.6`（R-15）；`gitGraph` 工作量修正为 `M–L` | 对齐 [mermaid-issues.md E-09](./mermaid-issues.md#e-09-新增图表类型)：`architecture-beta` 需要约束布局、四向端口连线与内置基础设施图标集，实现成本为 `L`，安排在 `block-beta`（R-14）之后。 |
| 手绘风格（Sketch）完整实现放 `v2.6` | 保留在 `v2.6`（R-16），但收窄首版范围 | 对照 [E-18](./mermaid-issues.md#e-18-手绘风格look-handdrawn) 原评估（低优先级、`L`），首版收窄为 `component` 原语层统一描边扰动（固定种子保证输出确定性）+ 可选手写字体，覆盖数据图与 Mermaid `look: handDrawn`；hachure 斜线填充后置，完成后关闭 E-18。 |
| 阶段三版本号定为 `v3.0`，同时做 D2 + DOT | 版本调整为 `v2.7`（R-18、R-19）；先做 DOT，D2 进待定池 | 内部布局下沉与新增可选 `dot` feature 无破坏性变更，无需升大版本。另外 Sugiyama 当前位于 [layout/sugiyama.rs](../src/charts/layout/sugiyama.rs) 且受 `mermaid` feature 门控（[charts.rs:70](../src/charts.rs#L70)），力导向（Fruchterman–Reingold）位于 [graph_chart.rs:330](../src/charts/graph_chart.rs#L330) 内部，需先统一抽离。 |
| 遗漏已有规划的高价值工具链/配置项 | 补入路线图：`E-07` CLI 与 `E-06` Markdown 批量渲染进 `v2.5`（R-08、R-09）；`E-02` `themeVariables` 进 `v2.6`（R-17）；`E-14` 布局质量并入 `v2.7`（R-18） | CLI 与 Markdown 批量渲染对服务端/文档落地见效极快；`themeVariables` 是 Mermaid 用户粘贴配置高频需求；`E-14` 适合与 Sugiyama 下沉重构同步完成。 |

### 不采纳 / 待定

| 建议项 | 结论 | 理由 |
| :--- | :--- | :--- |
| D2 语法子集 | 进入[待定池](#五待定池backlog) | D2 语言规范体量大且仍在演进；相比之下 Graphviz DOT 语法稳定、存量工程输出（Cargo/编译器/数据库执行计划）极多，优先落地 DOT。 |
| 冰柱图 / 火焰图（Icicle / Flame Graph） | 进入[待定池](#五待定池backlog) | Rust 生态已有 `inferno` 等成熟专用火焰图工具，独立投入差异化有限。 |
| 岭线图（Ridgeline）、韦恩图（Venn） | 进入[待定池](#五待定池backlog) | 属中低频专业表达，待核心报表与架构能力补齐后按用户反馈再排。 |
| Mermaid `journey` / C4 / `requirementDiagram` | 进入[待定池](#五待定池backlog) | 保留在 [E-09](./mermaid-issues.md#e-09-新增图表类型) 观察池，按需求反馈触发。 |
| ASCII / Unicode 终端输出、手绘 hachure 填充 | 进入[待定池](#五待定池backlog) | 首版优先保确定性与核心渲染链路，扩展视觉/终端形态后置。 |
| 3D 图表、浏览器重交互钻取、ZenUML | 列为[非目标](#六非目标non-goals) | 与纯 Rust 静态矢量/位图输出定位冲突，或语法体系完全不兼容。 |

---

## 二、总览表

| ID | 版本 | 类别 | 内容 | 工作量 | 依赖 | 状态 |
| :--- | :---: | :--- | :--- | :---: | :--- | :--- |
| [R-01](#r-01-statchart-指标卡) | v2.5 | 数据图 | `StatChart` 指标卡 | M | — | 已完成 |
| [R-02](#r-02-multichart-声明式网格布局) | v2.5 | 组合 | `MultiChart` 声明式网格布局 | M | — | 已完成 |
| [R-03](#r-03-棒棒糖图--哑铃图变体) | v2.5 | 数据图（变体） | 棒棒糖图 / 哑铃图（`BarChart` / `HorizontalBarChart` 样式变体） | S | — | 已完成 |
| [R-04](#r-04-timelinechart-与-mermaid-timeline-适配器) | v2.5 | 数据图 / Mermaid | `TimelineChart` 与 Mermaid `timeline` 适配器（对齐 [E-09](./mermaid-issues.md#e-09-新增图表类型)） | M | — | 已完成 |
| [R-05](#r-05-mermaid-kanban-看板图) | v2.5 | Mermaid | Mermaid `kanban` 看板图（对齐 [E-09](./mermaid-issues.md#e-09-新增图表类型)） | S–M | — | 已完成 |
| [R-06](#r-06-mermaid-packet-beta-报文位图) | v2.5 | Mermaid | Mermaid `packet-beta` 报文位图（对齐 [E-09](./mermaid-issues.md#e-09-新增图表类型)） | S | — | 已完成 |
| [R-07](#r-07-mermaid-gitgraph-分支演进图) | v2.5 | Mermaid | Mermaid `gitGraph` 分支演进图（对齐 [E-09](./mermaid-issues.md#e-09-新增图表类型)） | M–L | — | 已完成 |
| [R-08](#r-08-cli-命令行工具mmdc-替代--json-出图) | v2.5 | 工具链 | CLI 工具（`mmdc` 替代，同时支持 JSON 图表；对应 [E-07](./mermaid-issues.md#e-07-命令行工具mmdc-替代)） | M | — | 已完成 |
| [R-09](#r-09-markdown-文档批量渲染) | v2.5 | 工具链 | Markdown 文档批量渲染（对应 [E-06](./mermaid-issues.md#e-06-markdown-文档批量渲染)） | M | R-08 | 已完成 |
| [R-10](#r-10-boxplotchart-violin-小提琴图变体) | v2.6 | 数据图（变体） | `BoxPlotChart` `violin` 小提琴图变体 | S–M | — | 已完成 |
| [R-11](#r-11-mapchart-地理散点--气泡图层) | v2.6 | 数据图（图层） | `MapChart` 地理散点 / 气泡叠加图层 | S–M | — | 已完成 |
| [R-12](#r-12-wordcloudchart-词云图) | v2.6 | 数据图 | `WordCloudChart` 词云图 | M | — | 已完成 |
| [R-13](#r-13-linechart-端点系列名标签坡度图) | v2.6 | 数据图（变体） | `LineChart` 端点系列名标签（支持坡度图） | S | — | 已完成 |
| [R-14](#r-14-mermaid-block-beta-框图) | v2.6 | Mermaid | Mermaid `block-beta` 框图（对齐 [E-09](./mermaid-issues.md#e-09-新增图表类型)） | M | — | 已完成 |
| [R-15](#r-15-mermaid-architecture-beta-系统架构图) | v2.6 | Mermaid | Mermaid `architecture-beta` 系统架构图（对齐 [E-09](./mermaid-issues.md#e-09-新增图表类型)） | L | R-14 | 已完成 |
| [R-16](#r-16-手绘风格-sketch-模式) | v2.6 | 渲染引擎 | 手绘风格 Sketch 模式（数据图 + Mermaid `look: handDrawn`；对应 [E-18](./mermaid-issues.md#e-18-手绘风格look-handdrawn)） | M–L | — | 已完成 |
| [R-17](#r-17-mermaid-themevariables-自定义主题变量) | v2.6 | Mermaid | `themeVariables` 自定义主题变量（对应 [E-02](./mermaid-issues.md#e-02-themevariables-自定义主题变量)） | M | — | 已完成 |
| [R-18](#r-18-内部布局层下沉与质量提升) | v2.7 | 内部重构 | 内部布局层下沉（抽离 Sugiyama 与力导向，解除 `mermaid` feature 绑定，顺带推进 [E-14](./mermaid-issues.md#e-14-布局质量提升)） | L–XL | — | 已完成 |
| [R-19](#r-19-graphviz-dot-子集渲染器) | v2.7 | 新 DSL | Graphviz DOT 子集渲染器（`dot` feature） | L | R-18 | 已完成 |
| [R-20](#r-20-图引擎层下沉与-mermaid-解耦) | v2.8 | 内部重构 | 图引擎层下沉（Mermaid 降为前端，见 [ADR-0001](./adr/0001-diagram-engine-layer.md)） | L | R-18 | 已完成 |
| [R-21](#r-21-统一图语言-api-与能力自省) | v2.8 | API | 统一图语言 API：`DiagramLanguage`（`#[non_exhaustive]`）、统一 validate/render、`list_diagram_languages` 能力自省 | M | R-20 | 已完成 |
| [R-22](#r-22-dbml-图语言前端) | v2.8 | 图语言 | DBML → `er` 引擎 | S | R-21 | 已完成 |
| [R-23](#r-23-wavedrom-波形与寄存器位域) | v2.8 | 图语言 | WaveDrom（波形 + 寄存器位域，独立渲染） | M | R-21 | 已完成 |
| [R-24](#r-24-源格式-p0-转译器) | v2.8 | 源格式 | 源格式 P0：SQL DDL → `erDiagram`、Markdown 标题大纲 → `mindmap`、任意 JSON → `mindmap`/树 | M | R-21 | 已完成 |
| [R-25](#r-25-plantuml-子集前端) | v2.9 | 图语言 | PlantUML 子集 | L–XL | R-20, R-21 | 已完成 |
| [R-26](#r-26-c4-图引擎与多入口适配) | v2.10 | 图引擎 | C4 引擎（Mermaid `C4Context` 系列、PlantUML C4 stdlib、Structurizr DSL 三入口） | L | R-25 | 已完成 |
| [R-27](#r-27-svgbob-ascii-图转-svg) | v2.10 | 图语言 | svgbob（ASCII 图 → SVG，独立渲染） | M | R-21 | 已完成 |
| [R-28](#r-28-d2-子集前端) | v2.10 | 图语言 | D2 子集 → `sugiyama` + 嵌套容器 | L | R-20 | 已完成 |
| [R-29](#r-29-源格式-p1-转译器) | v2.10 | 源格式 | 源格式 P1：OpenAPI(JSON)/JSON Schema、GraphQL SDL、Protobuf → `classDiagram`；`cargo metadata` JSON、`go mod graph`、`package-lock.json` → DOT `digraph` | M | R-24 | 已完成 |

---

## 三、各版本详述

### v2.5：补齐报表与 AI 高频短板、落地 CLI 工具链

#### R-01 `StatChart` 指标卡
- **场景**：运营日报、监控总览与 AI 报告顶部核心指标展示（大数字 + 对比变化 + 迷你趋势）。
- **设计要点**：新增 `StatChart`，通过 `items` 承载多张卡片并自带单行或 N 列网格排布；每张卡片包含主标签、大数字（支持 `{t}` 千分位与单位格式化）、同比/环比徽章及可选 sparkline；涨跌配色可配置，以兼容国内「涨红跌绿」与海外「涨绿跌红」习惯。
- **可复用代码**：复用 [table_chart.rs:41](../src/charts/table_chart.rs#L41) `TableSparkline` 与 [table_chart.rs:458](../src/charts/table_chart.rs#L458) `render_sparkline` 绘制逻辑，以及 [base.rs](../src/charts/base.rs) 数值格式化能力。

#### R-02 `MultiChart` 声明式网格布局
- **场景**：单份 JSON 生成「顶部 KPI 卡 + 中部趋势/分布图 + 底部表格」的一页纸报表，减少 AI/调用方手动拼接绝对坐标的出错率。
- **设计要点**：在 `MultiChart` 顶层增加可选 `columns`、`width`、`row_gap`/`column_gap`，子图增加可选 `col_span`/`row_span`；启用网格时子图宽度由单元格决定，高度取自身高度或行内最大值；不设 `columns` 时保持现有纵向堆叠与绝对坐标行为完全不变（非破坏性扩展）。
- **可复用代码**：基于 [multi_chart.rs:39](../src/charts/multi_chart.rs#L39) `ChildChart` 与 [multi_chart.rs:103](../src/charts/multi_chart.rs#L103) `MultiChart` 现有排版循环扩展。

#### R-03 棒棒糖图 / 哑铃图变体
- **场景**：优化前后对比、A/B 实验差值与多分类排名对比（比纯柱状图更轻量、低墨水比）。
- **设计要点**：作为 `BarChart` 与 `HorizontalBarChart` 的样式变体引入（如细杆 + 端点圆点、双序列哑铃连杆），不新增独立图表类型，避免接口膨胀。
- **可复用代码**：复用 [bar_chart.rs](../src/charts/bar_chart.rs)、[horizontal_bar_chart.rs](../src/charts/horizontal_bar_chart.rs) 与 [base.rs:2042](../src/charts/base.rs#L2042) `render_bar` 坐标系与轴布局。

#### R-04 `TimelineChart` 与 Mermaid `timeline` 适配器
- **场景**：产品路线图、故障复盘时间线、项目关键里程碑汇报，同时补齐 Mermaid 高频 `timeline` 语法。
- **设计要点**：新增 `TimelineChart` 数据图（支持横向时间轴、section 分段着色、时间节点下纵向堆叠事件卡片）；Mermaid `timeline` 通过适配器解析并映射到 `TimelineChart` 渲染，统一维护一套排版引擎。
- **可复用代码**：沿用 [adapters/gantt.rs](../src/charts/mermaid/adapters/gantt.rs) 与 [adapters/sankey.rs](../src/charts/mermaid/adapters/sankey.rs) 的适配器模式及 [component.rs](../src/charts/component.rs) 基础图元。

#### R-05 Mermaid `kanban` 看板图
- **场景**：研发迭代任务看板、AI 生成项目计划与状态流转展示。
- **设计要点**：列 + 卡片结构，支持卡片元数据（`assigned`、`ticket`、`priority` 等）；纯网格确定性布局，无需通用图论求解（细节见 [E-09](./mermaid-issues.md#e-09-新增图表类型)）。
- **可复用代码**：复用 [mermaid/style.rs](../src/charts/mermaid/style.rs) 主题调色板与 [mermaid/text.rs](../src/charts/mermaid/text.rs) 多行文本排版。

#### R-06 Mermaid `packet-beta` 报文位图
- **场景**：网络协议报文头、二进制帧结构与字节/比特位字段说明文档。
- **设计要点**：按位宽排布的定宽 32-bit 网格矩形，支持跨行字段切片与位偏移标注，纯计算布局（细节见 [E-09](./mermaid-issues.md#e-09-新增图表类型)）。
- **可复用代码**：复用 [component.rs:658](../src/charts/component.rs#L658) `Rect` / `Text` 与 [mermaid/style.rs](../src/charts/mermaid/style.rs) 配色。

#### R-07 Mermaid `gitGraph` 分支演进图
- **场景**：Git 分支模型、发版说明、merge 与 cherry-pick 历史教学图。
- **设计要点**：分支泳道 + commit 节点 + merge / cherry-pick 曲线 + tag 标签，按时间顺序线性排布（细节见 [E-09](./mermaid-issues.md#e-09-新增图表类型)）。
- **可复用代码**：复用 [mermaid/draw.rs](../src/charts/mermaid/draw.rs) 曲线绘制与圆角标签组件。

#### R-08 CLI 命令行工具（`mmdc` 替代 + JSON 出图）
- **场景**：无 Node.js / Chromium 依赖的单文件命令行工具，服务 CI 流水线、静态站点构建与本地脚本批处理。
- **设计要点**：对应 [E-07](./mermaid-issues.md#e-07-命令行工具mmdc-替代)，提供与 `mmdc` 兼容的常用参数（`-i`、`-o`、`-t`、`-w`、`-H`、`-b`、`-s`、`--check` 等），除 Mermaid 子命令外同时支持读取 JSON 配置渲染数据图表，按扩展名输出 SVG/PNG/JPEG/WebP/AVIF。
- **可复用代码**：复用 [schema.rs](../src/charts/schema.rs) `render_chart_from_json`、[mermaid/mod.rs](../src/charts/mermaid/mod.rs) `mermaid_to_svg_with_theme` 与 [encoder.rs](../src/charts/encoder.rs) 光栅编码能力。

#### R-09 Markdown 文档批量渲染
- **场景**：README、技术文档与静态站点发布前一键将文档内图表代码块渲染为内联 SVG 或外置图片。
- **设计要点**：对应 [E-06](./mermaid-issues.md#e-06-markdown-文档批量渲染)，扫描围栏代码块并支持内联 SVG / 外置哈希缓存图片两种模式，报错携带 Markdown 绝对行号，并接入 R-08 CLI（如 `-i README.md -o out/`）。
- **可复用代码**：基于轻量行状态机与 R-08 CLI 参数体系实现，不引入重型 Markdown 解析依赖。

---

### v2.6：深化架构图、统计地理表达与视觉风格

#### R-10 `BoxPlotChart` `violin` 小提琴图变体
- **场景**：接口耗时 P50/P95/P99 多峰形态展示、模型评测分布对比，弥补箱线图无法体现密度分布的不足。
- **设计要点**：作为 `BoxPlotChart` 的 `violin` 变体引入（一维 KDE 镜像轮廓，支持叠加箱体/中位线），不新增独立图表类型。
- **可复用代码**：从 [scatter_chart.rs:521-565](../src/charts/scatter_chart.rs#L521-L565) `bandwidth` / `density_grid` 抽取通用核密度计算，复用 [box_plot_chart.rs](../src/charts/box_plot_chart.rs) 坐标与序列管理。

#### R-11 `MapChart` 地理散点 / 气泡图层
- **场景**：门店分布、机房节点延迟、区域订单热点等需要在行政区划底图上叠加经纬度坐标点的场景。
- **设计要点**：在 `MapChart` 中增加点/气泡叠加图层（支持按数值映射半径与配色），与已有区域分级设色共用投影与视口。
- **可复用代码**：直接复用 [map_chart.rs:374](../src/charts/map_chart.rs#L374) `MapChart::project` 投影计算及 [lines_chart.rs:334](../src/charts/lines_chart.rs#L334) 经纬度映射约定。

#### R-12 `WordCloudChart` 词云图
- **场景**：舆情监控、日志高频错误关键词、用户反馈与 AI 摘要高频词可视化。
- **设计要点**：新增 `WordCloudChart`，采用固定种子的确定性阿基米德螺旋与网格碰撞排布，支持横向/纵向角度、边距及 CJK 与英文混排；依赖确定性输出保证快照测试稳定。
- **可复用代码**：复用 [font.rs:700](../src/charts/font.rs#L700) `measure_text_width_family` 做精准包围盒测量。

#### R-13 `LineChart` 端点系列名标签（坡度图）
- **场景**：两期排名或前后指标对比（坡度图 Slope Chart），在折线左右两端直接标注系列名与数值，免去来回对照图例。
- **设计要点**：在 `LineChart` 与 [base.rs:2345](../src/charts/base.rs#L2345) `render_line` 补充端点系列名标签及防重叠避让配置。
- **可复用代码**：复用 [line_chart.rs](../src/charts/line_chart.rs) 与 [base.rs](../src/charts/base.rs) 现有标签渲染管线。

#### R-14 Mermaid `block-beta` 框图
- **场景**：分层架构框图、内存与硬件模块布局，弥补 `flowchart` 难以精确控制列宽与跨列对齐的问题。
- **设计要点**：实现 `columns N` 网格布局、跨列块、嵌套复合块与块间箭头连线（细节见 [E-09](./mermaid-issues.md#e-09-新增图表类型)），同时沉淀网格块布局原语供 R-15 复用。
- **可复用代码**：复用 [mermaid/draw.rs](../src/charts/mermaid/draw.rs) 节点形状与连线绘制。

#### R-15 Mermaid `architecture-beta` 系统架构图
- **场景**：云原生与微服务系统架构图（最痛的架构图绘制场景，LLM 调用频次高）。
- **设计要点**：支持 `group` 分组、`service` 节点、四向端口连线（`L`/`R`/`T`/`B`）与一组内置精简基础设施 SVG 图标（细节见 [E-09](./mermaid-issues.md#e-09-新增图表类型)）；基于 R-14 布局经验实现约束网格与正交连线。
- **可复用代码**：复用 R-14 网格块机制与 [mermaid/draw.rs](../src/charts/mermaid/draw.rs) 正交路由与样式。

#### R-16 手绘风格 Sketch 模式
- **场景**：技术博客配图、方案评审与架构草图，提升视觉亲和力（对应 [E-18](./mermaid-issues.md#e-18-手绘风格look-handdrawn)）。
- **设计要点**：在 [component.rs](../src/charts/component.rs) 原语层（`Line`、`Rect`、`Circle`、`Polygon`、`RawPath` 等）统一接入可控描边微扰动开关与可选手写字体；基于内容/索引的固定种子确保输出确定性（不破坏快照测试）；首版不做 hachure 斜线填充，同时覆盖数据图配置与 Mermaid `look: handDrawn`，完成后关闭 E-18。
- **可复用代码**：统一在 [component.rs:458](../src/charts/component.rs#L458) `Component` 与 [canvas.rs](../src/charts/canvas.rs) 输出路径处理，数据图与 Mermaid 共用同一底层实现。

#### R-17 Mermaid `themeVariables` 自定义主题变量
- **场景**：用户从 Mermaid 官方文档或前端项目直接粘贴含 `%%{init: {'theme': 'base', 'themeVariables': {...}}}%%` 的源码时保持配色还原。
- **设计要点**：对应 [E-02](./mermaid-issues.md#e-02-themevariables-自定义主题变量)，支持常用及图表专用变量覆盖 `MermaidPalette`（[style.rs](../src/charts/mermaid/style.rs)），对未指定变量按 `base` 派生规则自动计算，并在 `MermaidChart` Rust API 与 JSON Schema 中透出。
- **可复用代码**：复用 [mermaid/preprocess.rs](../src/charts/mermaid/preprocess.rs) 配置透传与 [mermaid/style.rs](../src/charts/mermaid/style.rs) 调色板构建。

---

### v2.7：内部布局层下沉与 Graphviz DOT 接入

#### R-18 内部布局层下沉与质量提升
- **场景**：解除高质量有向分层与力导向布局对特定图表的绑定，为多 DSL 接入与图类增强提供共享底座。
- **设计要点**：已将 Sugiyama 分层引擎抽离至内部共享模块 [layout/sugiyama.rs](../src/charts/layout/sugiyama.rs)，将力导向（Fruchterman–Reingold）与无重叠盒布局抽离至 [layout/force.rs](../src/charts/layout/force.rs)，解除与 `mermaid` feature 的绑定；同步落地 [E-14](./mermaid-issues.md#e-14-布局质量提升) 中的 `same_rank_groups` 同层约束、`label_size` 边标签通道预留、Brandes–Köpf Type-2 冲突标记与大图迭代预算上限。全为内部模块重组，不产生破坏性 API 变更。
- **可复用代码**：统一复用 `charts::layout`（`sugiyama` + `force`）与现有回归快照用例。

#### R-19 Graphviz DOT 子集渲染器
- **场景**：在无系统级 `graphviz` 二进制的 CI、服务端与 Rust 工具链环境中直接渲染 Cargo 依赖树、编译器 CFG、数据库执行计划与 Agent 推理图。
- **设计要点**：已新增可选 `dot` feature（零额外依赖），提供 [DotChart](../src/charts/dot/mod.rs)、`dot_to_svg`、`dot_to_svg_with_theme` 与 `dot_validate`，支持 `strict` / `digraph` / `graph`、作用域 `graph`/`node`/`edge` 默认属性、嵌套 `subgraph cluster_*`、`rank=same|min|max|source|sink`、`record` / `Mrecord` 与 HTML `<table ...>` 端口、22 种节点形状、CSS/HSV 配色、contrast 安全文字、安全超链接白名单（`allow_links` 默认关闭）、`MultiChart`、`Markdown`（````dot````/````graphviz````）、JSON Schema（`RenderLimits.max_dot_source`）及 CLI `.dot`/`.gv` 支持；分别映射到 R-18 抽离的 Sugiyama 与 Force/Circular 布局引擎。
- **可复用代码**：直接复用 R-18 内部布局层、[color.rs](../src/charts/color.rs)、[base.rs](../src/charts/base.rs)、[component.rs](../src/charts/component.rs) 图元与 [theme.rs](../src/charts/theme.rs) 主题系统。

---

### v2.8：图引擎层下沉与图语言统一入口

> **面向 MCP 扩展的总原则**：
> 1. 主攻软件工程与架构文档场景，并覆盖硬件时序领域的 WaveDrom；
> 2. 新图语言默认采用「前端降级」复用共享图引擎，仅在现有图引擎无法覆盖的图种（WaveDrom、svgbob）上采用独立渲染；
> 3. 源格式（Source Format）用于让 LLM 把手上的结构化产物原样转交，须具备明确语义且可无损确定性转译，其输出永远是某种图语言的**文本**（MCP 返回中间文本以便 LLM 继续迭代修改），不直接输出 SVG；
> 4. 所有图语言与转译接口均要求显式指定 `language` / `source_format`，不做自动嗅探；若内容明显与声明语言不符（例如声明 `mermaid` 但源码以 `@startuml` 开头），在校验报错的 `suggestion` 中给出提示。

#### R-20 图引擎层下沉与 Mermaid 解耦
- **场景**：让 PlantUML、DBML、D2 等新图语言零重复地复用时序、类、ER、流程、状态等现有引擎，且不强迫只使用单一图语言的调用方引入 Mermaid 前端（见 [ADR-0001](./adr/0001-diagram-engine-layer.md)）。
- **设计要点**：参照 R-18 抽离 `layout/` 的模式，将 `src/charts/mermaid/` 下各图种模块（`sequence`、`class`、`er`、`flowchart`、`state`、`mindmap`、`block`、`architecture` 等）内部的私有 `Parsed*` 结构提升为 crate 内共享中间表示（IR），`render()` 改为消费 IR 并将渲染下沉到中立内部模块（暂名 `charts::diagram::*`）；Mermaid 降为与其它语言平级的图语言前端；每种图语言各自占一个零依赖 feature（`plantuml`、`dbml`、`wavedrom`、`c4`、`svgbob`、`d2`），源格式统一放在 `sources` feature，`cli` 打开全部；现有 Mermaid 快照测试作为回归保护，不改动公共 API。
- **可复用代码**：复用 [layout/sugiyama.rs](../src/charts/layout/sugiyama.rs)、[layout/force.rs](../src/charts/layout/force.rs)、[mermaid/draw.rs](../src/charts/mermaid/draw.rs)、[mermaid/style.rs](../src/charts/mermaid/style.rs) 与 [mermaid/text.rs](../src/charts/mermaid/text.rs)。

#### R-21 统一图语言 API 与能力自省
- **场景**：为库调用方、CLI、Markdown 渲染器与 MCP 服务端提供一致的图语言发现、校验与渲染入口，避免工具数按语言线性膨胀。
- **设计要点**：新增 `DiagramLanguage` 枚举（标注 `#[non_exhaustive]`），提供统一的 `validate` / `render` 接口以及 `list_diagram_languages` 能力自省（返回每种图语言支持的图种、明确不支持项与最小示例）；显式传入 `language` 且不做自动嗅探，明显错配时在报错 `suggestion` 中提示；扩展 [markdown.rs](../src/charts/markdown.rs) 的 `render_markdown` 以识别 ````plantuml````、````dbml````、````wavedrom````、````svgbob````、````d2```` 围栏代码块；扩展 CLI（[src/bin/charts-rs.rs](../src/bin/charts-rs.rs)）按扩展名识别 `.puml`、`.dbml`、`.d2`、`.bob`（WaveDrom 的 `.json` 文件需显式传 `--language`）。
- **可复用代码**：复用 [mermaid/mod.rs](../src/charts/mermaid/mod.rs) `mermaid_capabilities()` / `mermaid_validate()` 模式、[dot/mod.rs](../src/charts/dot/mod.rs) 与 [markdown.rs](../src/charts/markdown.rs)。

#### R-22 DBML 图语言前端
- **场景**：LLM 在数据库设计与表结构评审中高频产出 DBML（dbdiagram.io 语法），通过复用 `er` 引擎低成本补齐除 Mermaid `erDiagram` 外的另一大 ER 入口。
- **设计要点**：实现 DBML 子集前端（`dbml` feature），解析 `Table`、列类型与约束（`pk`、`not null`、`unique`）、`Ref` 关系基数及 `TableGroup`，直接产出 R-20 下沉后的 `er` 引擎 IR。
- **可复用代码**：直接复用 R-20 下沉后的 `er` 图引擎与主题调色板。

#### R-23 WaveDrom 波形与寄存器位域
- **场景**：芯片、FPGA、嵌入式协议与驱动文档中时序波形图和寄存器位域（bitfield）展示；JSON 输入天然契合 LLM 稳定生成，补齐纯 Rust 硬件波形渲染空白。
- **设计要点**：新增 `wavedrom` feature，采用独立渲染器，覆盖时序波形（`signal` / `wave` / `data` / `node` / `edge` 周期采样与时钟沿箭头）与寄存器位域（`reg` 位宽字段分布与高低位标注）；复用现有主题配色与 `font.rs` 测量，保证确定性 SVG 输出。
- **可复用代码**：复用 [component.rs](../src/charts/component.rs) 基础图元、[font.rs](../src/charts/font.rs) 与 [theme.rs](../src/charts/theme.rs)。

#### R-24 源格式 P0 转译器
- **场景**：让 LLM 把手上现成的 DDL、文档大纲或 JSON 结构原样交由工具转为图语言文本，避免模型手动改写 DSL 消耗大量 token 或在改写过程中产生幻觉。
- **设计要点**：新增 `sources` feature 下的确定性转译器，提供 `convert_source` 核心能力，输出 `{language, source}`：
  - SQL DDL（仅 PG / MySQL / SQLite 公共子集：`CREATE TABLE`、列、主外键与 `REFERENCES`）→ Mermaid `erDiagram`；
  - Markdown 标题大纲（`#` 层级与列表项）→ Mermaid `mindmap`；
  - 任意 JSON 文档 → Mermaid `mindmap` 或树图。
- **可复用代码**：复用 `serde_json` 与 R-21 统一图语言渲染入口。

---

### v2.9：PlantUML 子集

#### R-25 PlantUML 子集前端
- **场景**：PlantUML 是除 Mermaid 外 LLM 训练语料最丰富的文本图语言，也是大量企业存量技术文档的标准；提供纯 Rust、无 Java / Graphviz 外部依赖的稳定渲染能力。
- **设计要点**：新增 `plantuml` feature，按「前端降级」方式映射到 R-20 共享图引擎，严格执行子集边界：
  - **纳入支持**：时序图 → `sequence`；类图 / 对象图 → `class`；活动图**仅支持新语法**（`:action;`、`if/else/endif`、`fork`、泳道）→ `flowchart`；状态图 → `state`；组件图 / 部署图 / 用例图 → `flowchart` 或 `architecture`；`@startmindmap` / `@startwbs` → `mindmap`；`@startgantt` → 现有 gantt 适配器；
  - **明确不做**：旧版活动图语法、timing 图（由 R-23 WaveDrom 覆盖）、`salt` 线框图、`archimate`、`nwdiag`、`regex`/`ebnf`、JSON/YAML 可视化；
  - **预处理器与 `!include`**：不实现通用预处理器（`!define` / `!procedure` 等）；`!include` 仅识别内置 stdlib 名称（如 `<C4/C4_Container>`，路由至 R-26），**永不读本地文件、永不发网络请求**；
  - **`skinparam` 白名单例外**：仅支持一小批白名单键（如背景色、`handwritten` 映射到 R-16 Sketch 模式），其余 `skinparam` 键一律忽略并在 `validate` 结果中返回 warning 而非报错（这是「子集外语法一律报错」规则的唯一例外）。
- **可复用代码**：全面复用 R-20 下沉的 `sequence`、`class`、`flowchart`、`state`、`mindmap`、`architecture` 引擎，以及现有 [adapters/gantt.rs](../src/charts/mermaid/adapters/gantt.rs) 和 [sketch.rs](../src/charts/sketch.rs)。

---

### v2.10：C4、svgbob、D2 与源格式扩展

#### R-26 C4 图引擎与多入口适配
- **场景**：软件系统上下文、容器与组件分层架构图（覆盖原待定池中的 Mermaid C4 需求与企业架构文档）。
- **设计要点**：新增 `c4` feature 与专用 `c4` 图引擎（支持 `Person`、`System`、`Container`、`Component`、`Boundary` 与关系标注，复用 `sugiyama` 与正交边路由），由同一套引擎同时承接三个语言入口：Mermaid `C4Context` 系列、PlantUML C4 stdlib 宏、Structurizr DSL 子集。
- **可复用代码**：复用 [layout/sugiyama.rs](../src/charts/layout/sugiyama.rs)、[mermaid/draw.rs](../src/charts/mermaid/draw.rs) 与 [theme.rs](../src/charts/theme.rs)。

#### R-27 svgbob ASCII 图转 SVG
- **场景**：LLM 对话与代码注释中常见手绘风格 ASCII 框图/连线图，通过纯 Rust svgbob 渲染将其固化为清晰可发布的 SVG。
- **设计要点**：新增 `svgbob` feature，采用独立栅格几何识别与矢量路径渲染器，识别框线、箭头、交叉桥接、圆角矩形与文本标签；全主题配色映射并保证确定性 SVG 输出。
- **可复用代码**：复用 [component.rs](../src/charts/component.rs) 图元、[font.rs](../src/charts/font.rs) 与 [theme.rs](../src/charts/theme.rs)。

#### R-28 D2 子集前端
- **场景**：随着 R-15（`architecture-beta`）与 R-19（DOT）完成，补齐现代云原生/后端文档偏好的嵌套容器声明式图语言 D2。
- **设计要点**：新增 `d2` feature，解析 D2 常用子集（嵌套容器、`shape`、双向/带标签连线、基础样式属性），映射到 `layout/sugiyama` 与 `block`/`architecture` 嵌套容器原语。
- **可复用代码**：复用 [layout/sugiyama.rs](../src/charts/layout/sugiyama.rs) 与 R-20 下沉后的 `block` / `architecture` 引擎原语。

#### R-29 源格式 P1 转译器
- **场景**：覆盖接口模型文档与工程依赖拓扑分析的高频输入源。
- **设计要点**：在 `sources` feature 下补充 P1 确定性转译器：
  - OpenAPI（仅 JSON 格式）/ JSON Schema、GraphQL SDL、Protobuf（手写轻量解析）→ Mermaid `classDiagram`；
  - `cargo metadata` JSON、`go mod graph`、`package-lock.json` → Graphviz DOT `digraph`。
- **可复用代码**：复用 `serde_json` 与 R-21 统一图语言入口。

---

## 四、完成定义（Definition of Done）

所有新增图表类型或新增配置选项，在合并前须满足以下清单：

1. **双路径构建**：同时支持 Rust Builder API 与 `from_json()` 反序列化；JSON 键遵循仓库命名规范且只增不改。
2. **Schema 与文档单源同步**：在 [docs/json.md](./json.md) 与 [docs/json-zh.md](./json-zh.md) 补充完整键说明、合法 JSON 默认值与可渲染示例（由 [schema_doc.rs](../src/charts/schema_doc.rs) 读取驱动 Schema），同步更新 [schema.rs](../src/charts/schema.rs) 中的 `*_FIELDS` 校验表，确保 `reference_documents_every_key`（[schema.rs:3121](../src/charts/schema.rs#L3121)）通过。
3. **AI / MCP 发现接口**：新图表类型须注册到 `chart_catalog()`（[schema.rs:2671](../src/charts/schema.rs#L2671)）与 `chart_example()`（[schema.rs:2210](../src/charts/schema.rs#L2210)），并维护 `Essential` / `Full` Schema 档位。
4. **`MultiChart` 组合支持**：新图表类型须在 [multi_chart.rs:39](../src/charts/multi_chart.rs#L39) `ChildChart` 中增加对应变体并支持嵌入排版。
5. **全主题适配**：适配全部 10 套内置主题（`light`、`dark`、`ant`、`grafana`、`vintage`、`walden`、`westeros`、`chalk`、`shine`、`shadcn`，见 [theme.rs](../src/charts/theme.rs)）。
6. **测试验证**：在 `tests/` 新增快照测试，且通过 `tests/mcp_api.rs`（含 `schema_examples_and_defaults_render`）与 `tests/json_reference.rs` 校验；无新增 `clippy` 警告。
7. **图库文档**：在 [docs/gallery.md](./gallery.md) 补充图库示例。

**Mermaid 新图表类型附加要求**：
- 更新 `mermaid_capabilities()`（[mermaid/mod.rs:588](../src/charts/mermaid/mod.rs#L588)）能力自省返回值；
- 在 [tests/mermaid.rs](../tests/mermaid.rs) 补充解析与渲染快照用例。

**图语言 / 源格式附加要求（R-20 起）**：
- **严格子集与明确报错**：声明支持的子集内语法须全部接受；子集外语法一律报错，错误须携带行号、错误码和 `suggestion`（如明确指出不支持的语法与替代方案），绝不静默丢弃；唯一例外是 PlantUML 的非白名单 `skinparam`（忽略并在校验结果中返回 warning）；
- **LLM 语料回归集**：每种图语言收集约 50 份真实 LLM 输出（覆盖多个主流模型与典型提示词）作为 `tests/` fixtures，要求子集内样本渲染成功率 ≥ 95%、子集外样本 100% 给出可读报错；
- **现有能力与风格对齐**：沿用确定性快照、全部 10 套内置主题适配、`list_diagram_languages` 能力自省、`render_markdown` 围栏代码块识别、CLI 扩展名识别及 [docs/gallery.md](./gallery.md) 示例；不追求与上游官方渲染视觉一致，只要求语义正确，视觉风格统一为 charts-rs 风格。

---

## 五、待定池（Backlog）

以下方向暂不排入当前版本，满足触发条件时再重新评估并排期：

| 方向 | 暂缓原因 | 重新评估触发条件 |
| :--- | :--- | :--- |
| 岭线图（Ridgeline） | 属于中低频统计分布展示，可先通过 `BoxPlotChart` `violin` 变体（R-10）覆盖主力需求。 | 统计分布多组对比出现高频 issue，或 `violin` 上线后收到明确的堆叠密度对比诉求。 |
| 冰柱图 / 火焰图（Icicle / Flame Graph） | Rust 生态已有 `inferno` 等成熟专用剖析工具，独立维护收益有限。 | 出现需要在同一 SVG/JSON 报表管道（如 `MultiChart` 日报）中直接消费 `folded-stack` 数据的明确需求。 |
| 韦恩图（Venn，2/3 集合） | 业务频次相对集中于少数分群重叠分析，且严格按面积比例计算多集合圆交集复杂度较高。 | 出现较多集合交集可视化需求，且用户接受近似几何或明确提出 2/3 集合用例。 |
| Mermaid `journey` / `requirementDiagram` | 使用频次与投入产出比低于已排期图种（参见 [E-09](./mermaid-issues.md#e-09-新增图表类型)；C4 已排入 R-26）。 | 对应关键字出现高频用户/LLM 解析报错反馈，或有外部 PR 贡献。 |
| ASCII / Unicode 终端文本输出 | 当前核心用户面向浏览器、文档与光栅截图导出，CLI/TUI 纯文本渲染并非刚需。 | CLI 工具（R-08）上线后出现终端预览、日志嵌入或 Agent 纯文本输出场景需求。 |
| 手绘风格 hachure 斜线填充（R-16 后置项） | 首版优先保描边扰动与跨图一致性，hachure 填充显著增加 SVG 路径体积与算法复杂度。 | R-16 首版落地后，用户反馈大面积纯色柱体/区块与手绘边框风格割裂。 |

---

## 六、非目标（Non-Goals）

以下能力与 `charts-rs` 的「纯 Rust、无浏览器依赖、确定性静态 SVG/位图输出」定位不符，明确不作为演进目标：

1. **3D 图表（如 ECharts GL 类三维柱状/曲面图）**：静态输出与 AI 报告场景下 3D 遮挡严重、信息密度低且渲染/维护成本极高。
2. **浏览器端重交互与动态下钻**：如动态悬浮 tooltip 回调、实时地图下钻、复杂缩放拖拽交互等，应交由前端图表库处理。
3. **ZenUML（`zenuml`）**：语法体系与其余 Mermaid 图表完全不同（参见 [E-09](./mermaid-issues.md#e-09-新增图表类型)），建议保持不支持。
4. **数据分析类图语言（Vega-Lite）**：与现有 JSON 图表类型（Chart Type）高度重叠，不另引入冗余规范。
5. **业务流程 BPMN 2.0 XML**：XML 过于冗长、LLM 直接编写极易出错，交由流程/泳道图语言覆盖。
6. **科学 / 教育类专用记法（SMILES、ABC 记谱、FEN、TikZ）**：受众过窄且各自需要独立领域渲染引擎。
7. **nomnoml、Pikchr、ditaa**：LLM 训练语料少，且 ditaa 场景已被 svgbob（R-27）覆盖。
8. **YAML 类源格式与源码 AST / 调用图**：K8s、Terraform、YAML 版 OpenAPI 等需引入额外 YAML 依赖且图标/映射语义不明确；源码 AST / 调用图需要各编程语言解析器，均超出 `charts-rs` 定位。
