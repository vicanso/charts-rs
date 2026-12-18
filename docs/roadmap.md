# charts-rs 演进路线图

> - 核对基线：`v2.4.1`（托管 API 增补部分核对基线：`v2.6.1`）
> - 文档日期：2026-11-29（2026-12-05 补充 R-20–R-29：面向 MCP 的图语言 / 源格式扩展；2026-12-15 补充 R-30–R-48：面向托管渲染 API `api.charts.vicanso.dev` 与云端 MCP 的硬化、成功率与广度计划）
> - 定位边界：`charts-rs` 只负责图表能力（渲染、校验、Schema、指纹与语言前端）；鉴权、配额、计费、短链、请求日志统计等增值与运维能力属于 `charts-rs-web`，不进入本库。
> - 定位说明：本文是 `charts-rs` 的总体演进路线图，汇总并校准了基于 `v2.4.1` 的能力盘点与多方交互确认后的版本排期（R-30–R-48 为基于 `v2.6.1` 增补的托管场景路线）。Mermaid 引擎的架构设计、已知问题及各增强项技术细节统一维护在 [mermaid-issues.md](./mermaid-issues.md)（本文仅记录优先级与版本归属，避免两处重复维护）。相关领域术语见 [CONTEXT.md](../CONTEXT.md)。

## 目录

- [一、评审结论](#一评审结论)
- [一之二、托管 API 评审结论（2026-12-15）](#一之二托管-api-评审结论2026-12-15)
- [二、总览表](#二总览表)
- [三、各版本详述](#三各版本详述)
  - [v2.5：补齐报表与 AI 高频短板、落地 CLI 工具链](#v25补齐报表与-ai-高频短板落地-cli-工具链)
  - [v2.6：深化架构图、统计地理表达与视觉风格](#v26深化架构图统计地理表达与视觉风格)
  - [v2.7：内部布局层下沉与 Graphviz DOT 接入](#v27内部布局层下沉与-graphviz-dot-接入)
  - [v2.8：图引擎层下沉与图语言统一入口](#v28图引擎层下沉与图语言统一入口)
  - [v2.9：PlantUML 子集](#v29plantuml-子集)
  - [v2.10：C4、svgbob、D2 与源格式扩展](#v210c4svgbobd2-与源格式扩展)
  - [v2.7（托管）：上线阻塞与资源边界](#v27托管上线阻塞与资源边界)
  - [v2.8（托管）：LLM 成功率与嵌入体验](#v28托管llm-成功率与嵌入体验)
  - [v2.9（托管）：图表广度与输出补齐](#v29托管图表广度与输出补齐)
- [三之二、charts-rs-web 配套](#三之二charts-rs-web-配套)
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

## 一之二、托管 API 评审结论（2026-12-15）

> **版本命名说明**：下文原有的 `v2.7`–`v2.10`（R-18–R-29）为基于 `v2.4.1` 编排的历史排期标签，对应功能已合入并在 `v2.6.0` / `v2.6.1` 中发布。为避免小节标题冲突，自 `v2.6.1` 基线起新增的托管场景路线统一使用 `v2.7（托管）`、`v2.8（托管）`、`v2.9（托管）` 标识。

围绕将 `charts-rs` 作为 `api.charts.vicanso.dev` 托管渲染 API 与云端 MCP 的底层渲染库，经逐项对齐后确认以下决策：

| 主题 | 评审结论 | 决策依据 |
| :--- | :--- | :--- |
| 1. 库与服务的职责边界 | `charts-rs` 仅聚焦图表能力（渲染、校验、Schema、指纹与语言前端）；鉴权、配额、计费、短链与访问统计均放在 `charts-rs-web`。 | 保持核心库轻量、零 Web/存储依赖，让独立库使用者与托管服务各自演进。 |
| 2. 近期投入重心 | **先做深度，再补广度**：优先保障托管最坏情况可控、LLM 一次成功率与 SVG 嵌入渲染质量，随后按服务线上统计到的真实需求增补图表。 | 当前已覆盖 31 种数据图 + `multi` + 8 种图语言 + 10 种源格式，广度充足；多租户上线瓶颈在于稳定性与一次可用率。 |
| 3. 资源控制机制 | 只采用**确定性结构上限 + 工作量计数预算**，不引入墙钟超时（deadline）或取消令牌。 | 渲染必须保持纯确定性（同输入必得同输出），HTTP ETag / CDN 缓存与快照测试才能可靠成立。 |
| 4. 最坏情况延迟目标 | 默认 `RenderLimits` 下，任意输入的 SVG 渲染单核 release 构建 **≤ 100ms**，由顶格输入基准 + `cargo-fuzz` 在 CI 守住；“微秒级”仅指典型图表的 SVG（数十 µs），光栅化通常为 SVG 耗时的 10–100 倍，另由像素上限约束。 | 区分“典型微秒级”与“最坏有上界”，避免把 `spawn_blocking` 线程池拖垮。 |
| 5. 校验与自动修复 | 默认维持严格校验（子集外一律报错）；新增可选的**确定性修复模式**，仅修复无歧义错误并返回 `applied_fixes`。 | 既不静默吞错、掩盖问题，也能减少 LLM 因微小格式偏差重试消耗的轮次。 |
| 6. 稳定契约与统计信号 | 错误码（`code`）与新增 `feature` 标签升级为 semver 公共契约，由库内注册表与文档同步校验。 | `charts-rs-web` 需依赖稳定的机器可读标签来统计“哪类语法/图种最常被请求却失败”。 |
| 7. 成功率度量与隐私边界 | 库内建立 `tests/corpus/` LLM 语料回归集（目标子集内 ≥ 95%）；线上服务仅记录 `(code, feature)`，不保存用户请求原文。 | 兼顾可量化的回归护栏与用户数据零留存承诺。 |
| 8. 自动图表推荐（不做） | 明确不做“根据数据形态自动推荐图表类型”；选图继续交给 LLM，但把选图知识从 `charts-rs-web` 下沉到库内（R-38）。 | 启发式猜图与“确定性、语义明确”的库定位冲突。 |
| 9. 新图表设计原则 | 沿用“变体优先”，仅 `VennChart`（R-43）作为独立新类型；岭线图（R-44）归入 `box_plot`，冰柱/火焰图（R-45）归入 `sunburst`。 | 复用现有坐标系、Schema 与主题体系，避免类型表与 MCP 工具上下文无限膨胀。 |
| 10. 版本切分策略 | `v2.7（托管）` 为上线阻塞项（安全边界、稳定契约、指纹与基准）；`v2.8（托管）` 聚焦成功率与嵌入体验；`v2.9（托管）` 补齐广度与附加输出形态。 | 所有增强均设计为非破坏性增量变更，优先确保服务安全上线再扩充特性。 |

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
| [R-30](#r-30-统一-renderlimits-结构上限) | v2.7（托管） | 资源防护 | 统一 `RenderLimits` 结构上限（收编各解析器常量、补齐图引擎上限、输出体积上限） | M–L | — | 已完成 |
| [R-31](#r-31-布局引擎工作量预算) | v2.7（托管） | 布局引擎 | 布局引擎工作量预算（纯计数预算，耗尽时优化循环确定性提前收敛） | M–L | R-30 | 已完成 |
| [R-32](#r-32-rasteroptions-光栅像素上限) | v2.7（托管） | 光栅防护 | `RasterOptions` 光栅像素上限（分配缓冲前拒绝超限像素，`scale`/`background` 统一入口） | S | — | 已完成 |
| [R-33](#r-33-cargo-fuzz-与顶格基准) | v2.7（托管） | 测试与基准 | `cargo-fuzz` + 顶格基准（守住单核 ≤100ms 最坏延迟并校准默认上限） | M | R-30, R-31 | 已完成 |
| [R-34](#r-34-稳定错误码与-feature-标签) | v2.7（托管） | API 契约 | 稳定错误码与 `feature` 标签（注册表 + 文档一致性校验 + semver 退场规则） | M | — | 已完成 |
| [R-35](#r-35-render_fingerprint-渲染指纹) | v2.7（托管） | 缓存契约 | `render_fingerprint()`（版本 + 字体/主题/地图哈希，供 ETag 使用） | S | — | 已完成 |
| [R-36](#r-36-llm-语料回归集) | v2.8（托管） | 语料测试 | LLM 语料回归集（`tests/corpus/`，分语言 ~50 份，子集内成功率 ≥95%） | M | R-34 | 已完成 |
| [R-37](#r-37-确定性修复模式) | v2.8（托管） | API | 确定性修复模式（可选修复无歧义错误，返回 `applied_fixes`） | M | R-34, R-36 | 已完成 |
| [R-38](#r-38-选图知识下沉到文档与-chartinfo) | v2.8（托管） | MCP / 文档 | 选图知识下沉到 `docs/json.md` 与 `ChartInfo`（迁移 `charts-rs-web` 副本） | S–M | — | 已完成 |
| [R-39](#r-39-text_as_paths-自包含-svg) | v2.8（托管） | 渲染引擎 | `text_as_paths` 自包含 SVG（`ttf-parser` 字形转 `<path>` + `aria-label` 可访问性） | M–L | — | 已完成 |
| [R-40](#r-40-请求级内联主题) | v2.8（托管） | 主题 | 请求级内联主题（`theme: {"extends": ..., ...}`，覆盖数据图与 8 种图语言） | M | — | 已完成 |
| [R-41](#r-41-自适应深浅色-svg) | v2.8（托管） | 主题 / 渲染 | 自适应深浅色 SVG（`dark_theme` 双色渲染抽取 CSS 变量与 `@media`） | M–L | R-40 | 已完成 |
| [R-42](#r-42-mermaid-journey-与-requirementdiagram) | v2.8（托管） | Mermaid | Mermaid `journey`（新引擎）与 `requirementDiagram`（降级 `class` 引擎） | M | R-34 | 已完成 |
| [R-43](#r-43-vennchart-韦恩图) | v2.9（托管） | 数据图 | `VennChart` 韦恩图（1–3 集合，比例面积二分/三角定位或经典布局） | M | — | 已完成 |
| [R-44](#r-44-boxplotchart-岭线图变体) | v2.9（托管） | 数据图（变体） | `BoxPlotChart` 岭线图变体（`box_style: "ridgeline"`，横向单侧重叠 KDE） | S–M | — | 已完成 |
| [R-45](#r-45-sunburstchart-冰柱与火焰图变体) | v2.9（托管） | 数据图（变体） | `SunburstChart` 冰柱 / 火焰图变体（`layout: "icicle"` + `folded` 原生栈文本） | M | R-30 | 已完成 |
| [R-46](#r-46-悬停提示补齐) | v2.9（托管） | 交互 / 可访问性 | 悬停提示补齐（`calendar`/`gauge`/`parallel`/`radar`/`theme_river` + 图语言 `<title>`） | S–M | — | 已完成 |
| [R-47](#r-47-pdf-矢量输出) | v2.9（托管） | 输出格式 | PDF 矢量输出（`pdf` feature + `krilla`/`krilla-svg`，`svg_to_pdf*` / `PdfOptions`，零拷贝共享注册字体） | S–M | — | 已完成 |
| [R-48](#r-48-入场动画-svg) | v2.9（托管） | 输出格式 | 入场动画 SVG（纯 CSS `@keyframes`，末帧静态属性保持光栅一致性） | M | — | 已完成 |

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

### v2.7（托管）：上线阻塞与资源边界

#### R-30 统一 `RenderLimits` 结构上限
- **场景**：在多租户 `spawn_blocking` 渲染池中，防止任意构造的超大图或深嵌套文档导致 OOM、栈溢出或秒级以上卡顿，确保不依赖墙钟超时的情况下实现确定性防护。
- **现状核查**：[RenderLimits](../src/charts/schema.rs#L3310)（`#[non_exhaustive]`）当前仅限制 `max_json_bytes`、`max_canvas_side`、`max_data_points` 与各类源码字节长度（`max_*_source`）；各子系统的上限以硬编码常量分散在多处：
  - [dot/parser.rs](../src/charts/dot/parser.rs)：`MAX_DOT_NODES = 4_000`、`MAX_DOT_EDGES = 16_000`、`MAX_SUBGRAPH_DEPTH = 64`
  - [wavedrom/json5.rs](../src/charts/wavedrom/json5.rs)：`MAX_NESTING_DEPTH = 64`；[wavedrom/parser.rs](../src/charts/wavedrom/parser.rs)：`MAX_SIGNAL_LANES = 512`、`MAX_WAVE_CYCLES = 2048`、`MAX_BITFIELD_BITS = 4096`
  - [word_cloud_chart.rs](../src/charts/word_cloud_chart.rs)：`MAX_WORDS = 300`；[scatter_chart.rs](../src/charts/scatter_chart.rs)：`MAX_CONTOUR_GRID = 128`；[base.rs](../src/charts/base.rs#L427)：`MAX_STACK_LENGTH = 1_000_000`；[histogram_chart.rs](../src/charts/histogram_chart.rs)：`MAX_BINS = 1000`
  - [mermaid/git_graph.rs](../src/charts/mermaid/git_graph.rs)：`MAX_COMMITS = 2000`；[mermaid/packet.rs](../src/charts/mermaid/packet.rs)：`MAX_BITS = 65_536`
  - [svgbob/grid.rs](../src/charts/svgbob/grid.rs)：`MAX_SOURCE_BYTES = 256 * 1024`、`MAX_ROWS = 400`、`MAX_COLS = 400`、`MAX_CELLS = 80_000`
  - `src/charts/sources/`：`cargo_metadata.rs` `MAX_CARGO_PACKAGES = 3_500`、`package_lock.rs` `MAX_NPM_NODES = 3_500`、`go_mod_graph.rs` `MAX_GO_NODES = 3_500`、`json_mindmap.rs` `MAX_NODES = 160` / `MAX_DEPTH = 8`、`markdown_outline.rs` `MAX_OUTLINE_NODES = 400`
  - 而 Mermaid（`flowchart`/`class`/`state`/`er`）、PlantUML、D2、C4、DBML 以及 `graph` / `sankey` / `tree` / `chord` 等目前**尚未设节点或边上限**。
- **常量分类边界**：仅将**资源上限**收编入 `RenderLimits`；以下**语义与视觉质量常量**保持原样、不纳入 `RenderLimits`：
  - `scatter_chart.rs`：`MAX_REGRESSION_ORDER = 6`、`MAX_MARGINAL_BINS = 40`、`MAX_CONTOUR_LEVELS = 8`
  - `mermaid/kanban.rs`：`MAX_LINES = 6`；`dbml/render.rs`：`MAX_LEN = 96`
  - `util.rs`：`MAX_AXIS_PRECISION = 20`；`map_chart.rs`：`MERCATOR_LIMIT = 85.0`；`bullet_chart.rs`：`MAX_BAND = 40.0`
  - `font.rs`：`GLYPH_CACHE_LIMIT = 16384`、`MEASURE_CACHE_LIMIT = 4096`
  - `sources/json_mindmap.rs`：`MAX_CHILDREN = 32`、`MAX_LABEL_CHARS = 64`；`sources/markdown_outline.rs`：`MAX_NODE_LABEL_CHARS = 72`
- **设计要点**：
  1. **新增字段**（`RenderLimits` 已标记 `#[non_exhaustive]`，属于非破坏性增量扩展）：
     - `max_nodes: usize`（建议初值 `2_000`）
     - `max_edges: usize`（建议初值 `8_000`）
     - `max_nesting_depth: usize`（建议初值 `64`，覆盖嵌套子图、容器、层级树、JSON5 等递归解析）
     - `max_layout_work: u64`（布局工作量单位上限，详见 R-31）
     - `max_svg_bytes: usize`（输出 SVG 体积上限，默认 `16 * 1024 * 1024` 即 `16 MiB`）
     - 以上初值均在完成 R-33 顶格基准实测后最终定稿；针对 WaveDrom（lanes/cycles/bits）、svgbob（cells）等语言专属量纲，由实现者评估“是否可由 `max_nodes` 统一映射或保留独立字段”，并在文档中维护完整映射表。
  2. **旧 API 向后兼容**：不带 `limits` 参数的现有入口（`render_chart_from_json`、`render_diagram` 等）保持既有行为不变，内部沿用现有硬编码常量作为 legacy 上限，**决不收紧既有调用的接受范围**；新上限仅在 `*_with_limits` 路径生效。
  3. **内部传递机制**：在 `*_with_limits` 入口通过 `thread_local!` + RAII 作用域守卫（Scope Guard）安装当前 `RenderLimits` 与工作量计数器，深层解析器与布局引擎通过 crate 内部辅助函数读取（避免改动数十个内部函数签名）。`MultiChart` 渲染所有子图时共享同一份外层 `limits` 与累计计数；该机制在 `spawn_blocking` 单线程任务内天然安全，并明确标注为**crate 内部实现细节，不对外公开**。
  4. **超限错误契约**：超出任一上限统一返回 `Error::Params` 或 `Error::Diagram`，`code` 统一为 `"limit_exceeded"`；在 `ValidationIssue` / `DiagramIssue` 中填全 `path` / `line`，`expected` 明确写出对应上限数值，`feature` 标签采用 `"limit.<field>"`（如 `"limit.max_nodes"`，见 R-34）。
- **涉及代码**：[schema.rs](../src/charts/schema.rs)、[diagram_lang.rs](../src/charts/diagram_lang.rs)、各图语言解析器、`sources/` 与核心图表渲染路径。
- **验收**：每种图语言针对每个新增 `RenderLimits` 字段至少提供 1 个“恰好超限 1 单位即报 `limit_exceeded`”的测试；`asset/**/*.json`、`docs/json.md` 示例与现有全部快照回归测试保持 100% 不变。

#### R-31 布局引擎工作量预算
- **场景**：仅有节点/边数上限不足以约束稠密图或高迭代次数的布局耗时（例如交叉最小化、力导向、松弛求解与词云螺旋碰撞）；需要一套确定性计算预算来封顶最坏时间复杂度。
- **现状核查**：当前仅 [sugiyama.rs](../src/charts/layout/sugiyama.rs#L1844) 按 `total_items` 分段调整 `max_sweeps` / `max_transpose`，其余引擎无统一工作量计量。
- **设计要点**：
  1. **纯计数“工作量单位”**：只按确定性运算次数累加（严禁读取系统时钟），在以下引擎埋点计量：
     - [sugiyama.rs](../src/charts/layout/sugiyama.rs)：交叉最小化 sweep / transpose 比较步数；
     - [force.rs](../src/charts/layout/force.rs)（`layout_points` / `layout_boxes`）与 [graph_chart.rs](../src/charts/graph_chart.rs)：力导向迭代步（`iterations × n²` 或斥力对数）；
     - [sankey_chart.rs](../src/charts/sankey_chart.rs)：松弛迭代与 sweep 步数；
     - [word_cloud_chart.rs](../src/charts/word_cloud_chart.rs)：阿基米德螺旋尝试步 × 碰撞框检测次数；
     - [chord_chart.rs](../src/charts/chord_chart.rs)、[architecture.rs](../src/charts/diagram/architecture.rs) 与 [block.rs](../src/charts/diagram/block.rs) 网格约束求解、[svgbob/grid.rs](../src/charts/svgbob/grid.rs) 栅格几何扫描、[scatter_chart.rs](../src/charts/scatter_chart.rs) KDE 密度网格、[box_plot_chart.rs](../src/charts/box_plot_chart.rs) / [kde.rs](../src/charts/kde.rs) 核密度估算网格。
  2. **预算耗尽的确定性分级策略**：
     - **优化型迭代循环**（交叉最小化、力导向迭代、Sankey 松弛等）：达到预算后**确定性地提前停止迭代**，基于当前已有坐标继续完成后续渲染，**不报错**；
     - **词云放置**：超出单次放置尝试预算时沿用现有逻辑丢弃放不下的词，不报错；
     - **构造型工作**（节点/边/栅格单元/SVG 构造自身超出结构上限或硬上限）：直接中止并返回 `"limit_exceeded"` 错误。
     - 所有分支必须严格满足：同一输入 + 同一 `RenderLimits` → 逐字节一致的输出。
- **涉及代码**：[sugiyama.rs](../src/charts/layout/sugiyama.rs)、[force.rs](../src/charts/layout/force.rs)、[graph_chart.rs](../src/charts/graph_chart.rs)、[sankey_chart.rs](../src/charts/sankey_chart.rs)、[word_cloud_chart.rs](../src/charts/word_cloud_chart.rs)、[chord_chart.rs](../src/charts/chord_chart.rs)、[architecture.rs](../src/charts/diagram/architecture.rs)、[block.rs](../src/charts/diagram/block.rs)、[svgbob/grid.rs](../src/charts/svgbob/grid.rs)、[scatter_chart.rs](../src/charts/scatter_chart.rs)、[box_plot_chart.rs](../src/charts/box_plot_chart.rs)、[kde.rs](../src/charts/kde.rs)。
- **验收**：为每个接入引擎构造一个极小 `max_layout_work` 预算用例，断言两次运行输出逐字节完全一致且不报错；构造超过硬上限用例断言返回 `limit_exceeded`。

#### R-32 `RasterOptions` 光栅像素上限
- **场景**：`8192 × 8192` 画布配合 `scale = 4` 会生成 `32768 × 32768` 像素（约 4 GiB RGBA 缓冲），极易在光栅化前一步打爆容器内存；需要把缩放比例、背景与像素上限统一封装进库 API。
- **现状核查**：[encoder.rs](../src/charts/encoder.rs#L214) 目前提供 `svg_to_rgba` 与 `svg_to_{png,jpeg,webp,avif}[_with_size]`，无像素总量上限与统一 `scale` / `background` 选项。
- **设计要点**：
  1. 新增 `#[non_exhaustive] pub struct RasterOptions`：
     - `pub scale: f32`（默认 `1.0`，合法范围 `(0.0, 4.0]`；若同时指定 `width`/`height` 按约定尺寸或配合 `scale` 处理并写明优先级）；
     - `pub width: Option<u32>`、`pub height: Option<u32>`；
     - `pub max_pixels: u64`（默认 `16_777_216`，即 16M 像素，如 `4096 × 4096`）；
     - `pub background: Option<Color>`（光栅画布底色覆盖，便于透明图转 JPEG 或统一样式）。
  2. 新增统一入口：`svg_to_rgba_with(svg: &str, options: &RasterOptions)`，以及按各自 feature 门控的 `svg_to_png_with`、`svg_to_jpeg_with`、`svg_to_webp_with`、`svg_to_avif_with`（JPEG 质量等参数延续现有编码约定）。
  3. **分配前拦截**：在计算出输出宽高 `(out_w, out_h)` 后、调用 `tiny_skia::Pixmap::new` **之前**，使用溢出安全的整数乘法校验 `out_w * out_h <= options.max_pixels`；超限返回错误，且 `code()` 为 `"limit_exceeded"`。
  4. **向后兼容**：现有 `svg_to_rgba` 及 `svg_to_*[_with_size]` 签名保持不变，内部转发至 `*_with` 且不施加新的默认像素上限。
- **涉及代码**：[encoder.rs](../src/charts/encoder.rs)、[error.rs](../src/charts/error.rs)，以及 `charts-rs-web/src/raster.rs`（切换为调用本套 API）。
- **验收**：超大画布或高 `scale` 在未分配像素缓冲的情况下快速被拒绝；零/负 `scale` 明确报错；原有光栅测试全部通过。

#### R-33 `cargo-fuzz` 与顶格基准
- **场景**：仅有代码审查无法保证面向公网的解析器/布局器不存在 panic、无限递归栈溢出或性能退化；需要自动化 fuzz 与性能红线门禁。
- **设计要点**：
  1. **Fuzz 目标（`fuzz/` 目录）**：基于 `cargo-fuzz`（nightly）独立建立，**不加入 Cargo workspace**，并写入 [Cargo.toml](../Cargo.toml) 的 `exclude`。为每个入口解析器建立独立 target：
     - `chart_json`（按 `chart_type` 分发调用 `render_chart_from_json_with_limits`）；
     - 8 种图语言各自 1 个 target：`mermaid`、`dot`、`dbml`、`wavedrom`、`svgbob`、`plantuml`、`c4`、`d2`（均走 `render_diagram_with_limits`）；
     - `sources` 下 10 种源格式各自 1 个 target。
     - 断言不变量：零 panic、零栈溢出（依赖 `max_nesting_depth`）、任意输入在受限路径下的单次处理耗时不超过 `100ms × 系数`。
  2. **顶格 Criterion 基准（`benches/worst_case.rs`）**：为每种图表与图语言编写生成器，构造节点数、边数、数据点恰好贴近默认 `RenderLimits` 上限的“顶格输入”。
  3. **CI 延迟门禁（`tests/worst_case.rs`）**：测试用例标记 `#[ignore]`，在 `.github/workflows/` 中增加独立 release job 执行 `cargo test --release --all-features --test worst_case -- --ignored`。断言每个顶格用例耗时 `<= 100ms × CHARTS_RS_PERF_FACTOR`（环境变量默认 `1.0`，CI 共享 runner 可设 `2.0`）。
  4. **CI Fuzz 策略**：在 `.github/workflows/` 新增定时（cron / 手动）fuzz workflow，每个 target 运行 `60s`，不阻塞普通 PR 合并。
  5. 根据本项在标准硬件上的实测结果，反向微调并最终敲定 R-30 中 `RenderLimits` 各字段的默认值。
- **涉及代码**：新增 `fuzz/`、`benches/worst_case.rs`、`tests/worst_case.rs`，更新 [Cargo.toml](../Cargo.toml)（`exclude`）与 `.github/workflows/`。
- **验收**：`worst_case` 集成测试在 release 下全项通过 ≤ 100ms 基线；全部 fuzz target 本地冒烟运行无 panic/栈溢出。

#### R-34 稳定错误码与 `feature` 标签
- **场景**：`charts-rs-web` 不保存用户请求原文，必须依赖稳定、细粒度的错误码与 `feature` 标签，才能从线上失败日志中准确统计“用户和 LLM 最常触发哪类不支持语法/图种”，用于指导后续需求排期。
- **现状核查**：
  - [ValidationIssue](../src/charts/schema.rs#L963)（`#[non_exhaustive]`）与 [DiagramIssue](../src/charts/diagram_lang.rs#L149)（`#[non_exhaustive]`）已有 `code: &'static str`；
  - [Error::code](../src/charts/error.rs#L182) 返回错误码字符串；当前库内已使用的 `code` 包括：`syntax_error`、`invalid_style`、`limit_exceeded`、`invalid_type`、`feature_disabled`、`unsupported_syntax`、`unknown_edge`、`missing_required`、`language_mismatch`、`ignored_skinparam`、`unsafe_include`、`unknown_theme`、`unknown_map`、`unknown_field`、`nesting_limit`、`invalid_shape`、`invalid_option`、`invalid_enum`、`invalid_direction`、`invalid_dimensions`、`invalid_constraint`、`empty_input`、`empty_diagram`、`out_of_range`、`invalid_color`、`mermaid_syntax`、`dot_syntax` 等（实现前需全仓 grep 核齐全部变体）。
  - [Error::Diagram](../src/charts/error.rs#L104) 当前公开字段为 `language`、`line`、`code`、`message`、`suggestion`，不含 `feature` 字段。
- **设计要点**：
  1. **扩展 Issue 结构体**：为 `ValidationIssue` 与 `DiagramIssue` 新增 `#[serde(skip_serializing_if = "Option::is_none")] pub feature: Option<&'static str>`（二者均为 `#[non_exhaustive]`，属于非破坏性增量）。
  2. **标签命名规范**：`<语言或域>.<构造>`，全小写 `snake_case`，例如：`mermaid.journey`、`mermaid.requirement_diagram`、`mermaid.zenuml`、`plantuml.legacy_activity`、`plantuml.salt`、`plantuml.preprocessor_define`、`d2.layers`、`limit.max_nodes`、`chart.unknown_type`（当出现未知图表类型时，被请求的动态名称只放入 `message`/`expected`，`feature` 标签自身保持静态字符串以便聚合统计）。
  3. **保持 `Error::Diagram` 签名稳定**：直接向公开枚举变体 `Error::Diagram` 添加字段属于 semver 破坏性变更，**本阶段不改 `Error::Diagram` 公开结构**。改为在内部错误传递链中携带 `feature`：在 `validate_*` 路径转为 `ValidationIssue` / `DiagramIssue` 时保留 `feature`；在 `render_*` 路径转为 `Error` 时丢弃。`charts-rs-web` 在渲染失败后仅于错误分支再调一次 `validate_*` 提取标签（无正常路径开销）。“为 `Error::Diagram` 增加 `feature` 字段”记入 `v3.0` 待办。
  4. **注册表与文档单一同步**：新增 `src/charts/error_codes.rs`，提供 `pub fn error_codes() -> &'static [CodeInfo]` 与 `pub fn feature_tags() -> &'static [FeatureTagInfo]`（包含 `name`、`description`、`retired_in: Option<&'static str>`）。在 [guide.md](./guide.md) 与 [guide-zh.md](./guide-zh.md) 新增“Error Codes & Feature Tags / 错误码与 feature 标签”章节列出全部条目；新增单测验证注册表、文档与代码中实际发出的全部 `code`/`feature` 三者严格一致。
  5. **Semver 演进契约**：新增 `code` 或 `feature` 标签允许在 minor 版本发布；删除或改名属于 major 破坏性变更；某项不支持语法在后续版本实现后（如 R-42 支持 `journey`），在注册表中保留该标签并设置 `retired_in: Some("2.8.0")`，**永不删除**。
- **涉及代码**：[error.rs](../src/charts/error.rs)、[schema.rs](../src/charts/schema.rs)、[diagram_lang.rs](../src/charts/diagram_lang.rs)、各前端校验逻辑、新增 `src/charts/error_codes.rs`、[guide.md](./guide.md)、[guide-zh.md](./guide-zh.md)。
- **验收**：注册表自检与文档同步测试通过；所有子集外语法测试用例同时断言 `code` 与 `feature` 标签非空且已在注册表登记。

#### R-35 `render_fingerprint` 渲染指纹
- **场景**：`charts-rs-web` 依赖 URL 查询参数与 HTTP `ETag` / CDN 做渲染结果缓存；当 `charts-rs` 升级或服务端运行时动态注册了新字体、主题、GeoJSON 地图后，需要一个确定性指纹来自动使旧缓存失效。
- **设计要点**：
  1. 新增公开函数 `pub fn render_fingerprint() -> String`，输出格式为 `"<crate_version>-<16_hex_chars>"`（例如 `"2.7.0-3a7f9c12e04b81d5"`）。
  2. **哈希覆盖范围**：
     - 已注册字体集合（字体家族名 + 字体字节在注册时预计算的哈希）；
     - 全局主题注册表中的全部主题（序列化确定性顺序后哈希）；
     - 全局地图注册表中的全部已注册 GeoJSON 名称及其内容哈希。
  3. **缓存与失效**：将计算结果缓存于全局状态，通过内部单调递增值 `epoch` 在字体/主题/地图注册发生变更时自动失效重算（读取热路径零分配或仅浅拷贝）。
  4. **不污染 SVG**：版本号与指纹**不写入渲染产出的 SVG**，确保跨版本（无视觉改动时）以及现有集成快照测试完全稳定。
  5. **视觉变更契约**：凡影响相同输入下渲染视觉结果（坐标、路径、默认颜色等）的变更，只在 minor 版本引入并在 [CHANGELOG.md](../CHANGELOG.md) 明确标注（通过 `cliff.toml` 约定式提交体现）。
- **涉及代码**：[lib.rs](../src/lib.rs)、[font.rs](../src/charts/font.rs)、[theme.rs](../src/charts/theme.rs)、[schema.rs](../src/charts/schema.rs)（GeoJSON 注册表）。
- **验收**：注册新字体、主题或 GeoJSON 地图前后 `render_fingerprint()` 必然发生变化；未发生注册变化时多次调用返回值严格一致。

---

### v2.8（托管）：LLM 成功率与嵌入体验

#### R-36 LLM 语料回归集
- **场景**：落实[四、完成定义](#四完成定义definition-of-done)中“每种图语言约 50 份真实 LLM 样本”的长期质量护栏，避免改解析器或升级子集时在真实模型输出上产生回归，也避免修复模式（R-37）凭主观猜测拍脑袋加规则。
- **设计要点**：
  1. **语料目录结构**：建立 `tests/corpus/<language>/<id>.<ext>`，同目录配对 `<id>.expect.json`：
     - 成功样本：`{"expect": "ok", "model": "...", "prompt_category": "..."}`；
     - 拒绝样本：`{"expect": "error", "code": "...", "feature": "...", "model": "...", "prompt_category": "..."}`；
     - `<language>` 覆盖 `mermaid`、`dot`、`dbml`、`wavedrom`、`svgbob`、`plantuml`、`c4`、`d2`，以及 `chart_json/<chart_type>/`。每种约 50 份，覆盖多家主流 LLM 与典型提示词类别。
  2. **回归测试门禁（`tests/corpus.rs`）**：遍历全部语料，按语言统计并打印成功率汇总表。以下任一情形判定测试失败：
     - 声明支持的子集内样本渲染/校验通过率 `< 95%`；
     - 子集外期望失败样本未返回带稳定 `code` 的可读错误；
     - 期望带有 `feature` 标签的样本缺失标签或与期望不符。
  3. **种子生产与线上闭环**：在 `scripts/corpus/` 下提供离线批量生成脚本（调用多个模型生成初始样本，**脚本本身不进 CI**）；服务上线后由 `charts-rs-web` 统计高频 `(code, feature)`，人工据此构造复现输入补入语料库，不收集用户请求原文。
- **涉及代码**：新增 `tests/corpus/`、`tests/corpus.rs`、`scripts/corpus/`。
- **验收**：`cargo test --all-features --test corpus` 跑通并打印各语言通过率 ≥ 95%。

#### R-37 确定性修复模式
- **场景**：LLM 常在细节上犯无歧义的小错（如把数字写成 `"120"`、颜色漏 `#`、枚举首字母大写、键名有 1–2 个字符拼写错误、或把围栏 ` ```mermaid ` 直接粘进 `source`）；若能安全纠偏并把具体修正记录返回给模型，即可一次出图同时让模型后续纠错。
- **设计要点**：
  1. **公开 API**（所有返回类型标记 `#[non_exhaustive]` 并实现 `serde::Serialize`）：
     - `pub fn repair_chart_json(chart_type: &str, options: &serde_json::Value) -> Result<RepairOutcome>`
     - `pub struct RepairOutcome { pub value: serde_json::Value, pub applied_fixes: Vec<AppliedFix>, pub remaining: Vec<ValidationIssue> }`
     - `pub fn repair_diagram(language: DiagramLanguage, source: &str) -> DiagramRepairOutcome`（含 `source: String`、`applied_fixes: Vec<AppliedFix>`、`remaining: Vec<DiagramIssue>`）
     - `pub struct AppliedFix { pub code: &'static str, pub path: Option<String>, pub line: Option<usize>, pub from: String, pub to: String, pub message: String }`
  2. **组合方式**：默认渲染入口**永不自动修复**；由调用方（如 `charts-rs-web`）在显式开启 repair 开关时串联 `repair_*` → `render_*`，并将 `applied_fixes` 一并返回给调用者/LLM。
  3. **首批白名单规则**（每条规则必须同时配正反单测；此后每新增一条规则都必须关联至少一份 R-36 语料样本）：
     - **JSON 图表**：数字字符串转为数值（仅接受 `f64` 严格可解析字符串，**不处理千分位逗号**等有歧义格式）；`"true"` / `"false"` 转为布尔值；枚举字符串大小写归一（如 `"Left"` → `"left"`）；3 位或 6 位裸 hex 颜色（如 `"ff5500"`）补前导 `#`；未知键名在存在**唯一**候选且编辑距离 `≤ 2` 时自动改名。
     - **图语言源码**：剥除首尾 Markdown 围栏（如 ` ```mermaid ` … ` ``` `）、去除 UTF-8 BOM、CRLF 统一转为 LF。
  4. **明确禁止**：有歧义的猜测、静默删除未知字段、把单值擅自包成数组、重写语义；无法确定性修复的问题原样保留在 `remaining` 中返回。
- **涉及代码**：[schema.rs](../src/charts/schema.rs)（复用到编辑距离 `suggestion` 逻辑）、[diagram_lang.rs](../src/charts/diagram_lang.rs)。
- **验收**：对每条白名单规则验证“可修场景准确改写 + 产生 `AppliedFix`”与“歧义输入保持原样留在 `remaining`”；与 `render_*` 串联后不再报错。

#### R-38 选图知识下沉到文档与 `ChartInfo`
- **场景**：目前 `charts-rs-web` 的 `src/mcp/mod.rs` 单独硬编码了一套 `CHART_SELECTION_GUIDE` 与 `DISAMBIGUATION_RULES`，与 `charts-rs` 内部的 `docs/json.md` / `chart_catalog()` 分离，新增图表或变体时极易出现两份文案漂移。
- **现状核查**：[ChartInfo](../src/charts/schema.rs#L3590) 已标注 `#[non_exhaustive]`，当前含 `name`、`title`、`description`、`example`；[schema_doc.rs](../src/charts/schema_doc.rs) 已通过 `<!-- keys: ... -->` 与 `<!-- example: ... -->` 从 [docs/json.md](./json.md) 解析结构化文档。
- **设计要点**：
  1. **单源标记扩展**：在 `docs/json.md` 每种图表的简介段之后新增 `<!-- guide: <chart> -->` 块：
     ```markdown
     <!-- guide: bar -->
     - category: core
     - best_for: ...
     - avoid_when: ...
     - alternatives: horizontal_bar, waterfall, histogram
     - primary_keys: x_axis_data, series_list
     - key_options: ...
     - note: ...
     ```
     并在 `docs/json.md` 增设 `## Choosing a chart` 一节，用 `<!-- disambiguation: <topic> -->` 块承载全部消歧规则。`docs/json-zh.md` 同步中文文案（`schema_doc.rs` 仍只解析英文 `docs/json.md`）。
  2. **API 扩展**：在 `ChartInfo`（已确认 `#[non_exhaustive]`，不破兼容性；变更写入 [CHANGELOG.md](../CHANGELOG.md)）中新增 `category`、`best_for`、`avoid_when`、`alternatives`、`primary_keys`、`key_options`、`note` 字段；新增 `pub fn chart_disambiguation_rules() -> Vec<DisambiguationRule>`（`#[non_exhaustive] pub struct DisambiguationRule { pub topic, pub chart_types, pub rule }`）。
  3. **迁移与测试门禁**：将 `charts-rs-web/src/mcp/mod.rs` 中现有的选图指南与消歧规则迁入 `docs/json.md` 并删除服务侧副本。在 [json_reference.rs](../tests/json_reference.rs) / [mcp_api.rs](../tests/mcp_api.rs) 增加强制校验：每种图表类型必须存在 guide 块、`alternatives` 中的每一项均为合法图表类型、`primary_keys` / `key_options` 均存在于对应字段表。
- **涉及代码**：[json.md](./json.md)、[json-zh.md](./json-zh.md)、[schema_doc.rs](../src/charts/schema_doc.rs)、[schema.rs](../src/charts/schema.rs)、[json_reference.rs](../tests/json_reference.rs)、[mcp_api.rs](../tests/mcp_api.rs)。
- **验收**：`chart_catalog()` 返回的每项选图元数据完整、消歧规则非空；`charts-rs-web` 删除重复表后 MCP 工具输出等价。

#### R-39 `text_as_paths` 自包含 SVG
- **场景**：托管 API 输出的 SVG 嵌入 GitHub README、Notion 或邮件客户端后，接收端往往没有安装服务端所用字体（尤其是 CJK 字体），导致客户端渲染与服务端测量宽度错位、文字溢出或变方框。
- **现状核查**：[font.rs](../src/charts/font.rs#L158) 中的 `read_glyph_from_face` 已调用 `ttf_parser::Face::outline_glyph`，但目前仅记录包围盒；[component.rs](../src/charts/component.rs#L419) 已提供 `role="img"` 与 `<title>` 支持。
- **设计要点**：
  1. **配置入口**：新增顶层 JSON 键 `text_as_paths: bool`（默认 `false`，与 `compact` / `sketch` 同级）、`ChartBase` 对应字段，以及 `DiagramRenderOptions.text_as_paths: bool`（`DiagramRenderOptions` 已标记 `#[non_exhaustive]`）。
  2. **字形轮廓转路径**：在 `font.rs` 新增共享导出函数，复用与文字宽度测量**完全一致**的字形查找、`advance` 步进与缺字/粗体回退逻辑，将字形轮廓转化为 SVG `<path d="...">`；完整支持 `font_size`、`font_weight`、`text-anchor`、基线对齐、旋转 `transform` 与多行文本。
  3. **渲染层接入**：核心图表在 `component.rs` 的 `Text` 渲染处接入，图语言在 `diagram::text` / `diagram::draw` 渲染处接入；**禁止**对最终生成的 SVG 字符串做正则后处理替换。
  4. **保留可访问性**：每段转为路径的文本外层包裹 `<g aria-label="原文">`（做好 XML 属性转义），根节点保留 `<title>` 与 `role="img"`。
- **涉及代码**：[font.rs](../src/charts/font.rs)、[component.rs](../src/charts/component.rs)、[base.rs](../src/charts/base.rs)、[diagram/text.rs](../src/charts/diagram/text.rs)、[diagram/draw.rs](../src/charts/diagram/draw.rs)、[diagram_lang.rs](../src/charts/diagram_lang.rs)、[schema.rs](../src/charts/schema.rs)、[json.md](./json.md)。
- **验收**：开启 `text_as_paths: true` 后 SVG 中不再包含 `<text` 标签；在默认 `Roboto` 与中文字体用例下，开启前后光栅化 PNG 像素差异低于设定阈值；文本包含特殊 XML 字符时输出合法 SVG。

#### R-40 请求级内联主题
- **场景**：托管用户常需按企业或产品品牌色出图，但多租户服务端不能允许用户向全局 `add_theme` 注册表写入持久化状态；需要在单次请求 JSON / 选项内直接覆写主题色板与样式。
- **现状核查**：[schema.rs](../src/charts/schema.rs#L1344) 中 `Kind::Theme` 当前仅接受字符串；`Theme` 结构体定义在 [theme.rs](../src/charts/theme.rs#L87)；图语言通过 [diagram/style.rs](../src/charts/diagram/style.rs#L87) `MermaidPalette::from_theme` 从 `Theme` 派生调色板。
- **设计要点**：
  1. **放宽 `theme` 类型**：`Kind::Theme` 从 `string` 放宽为 `string | object`（只放宽、不收紧），对应 JSON Schema 改为 `oneOf`。对象形式支持 `{"extends": "dark", ...覆盖键}`（不传 `extends` 时默认继承当前默认主题）。
  2. **键名与校验**：覆盖键名严格对齐图表 JSON 选项键名（如 `background_color`、`font_family`、`title_font_color`、`series_colors`、`grid_stroke_color`，即 Rust 字段路径用 `_` 连接），**仅允许 `Theme` 结构体实际拥有的字段**；`validate_chart_json` 校验该对象，未知键返回 `unknown_field` 并附带 typo `suggestion`。
  3. **跨引擎统一生效**：新增 `pub fn resolve_theme_value(value: &serde_json::Value) -> Result<Theme>`（不写全局注册表）；在 `DiagramRenderOptions`（`#[non_exhaustive]`）中新增 `pub custom_theme: Option<Arc<Theme>>`，设置时优先于 `theme` 名称。确认 8 种图语言的调色板派生入口（`MermaidPalette::from_theme` 及其他独立图语言如 DOT、WaveDrom、svgbob、D2）全部消费同一份解析后的 `Theme`，Mermaid 的 `themeVariables` 仍在其上叠加。
  4. **与指纹隔离**：内联主题属于当次请求输入，不影响 `render_fingerprint()`。
- **涉及代码**：[theme.rs](../src/charts/theme.rs)、[schema.rs](../src/charts/schema.rs)、[base.rs](../src/charts/base.rs)、[diagram_lang.rs](../src/charts/diagram_lang.rs)、[diagram/style.rs](../src/charts/diagram/style.rs)、各独立图语言主题适配、[json.md](./json.md)。
- **验收**：内联主题在核心图表与全部 8 种图语言上均按覆盖色渲染；未修改全局 `list_themes()`；传入非法覆盖键返回 `unknown_field` 与准确路径。

#### R-41 自适应深浅色 SVG
- **场景**：技术文档或 GitHub README 在用户切换系统深/浅色外观时，单一配色的 SVG 会出现黑字配黑底或过刺眼的问题；需要一份 SVG 同时携带亮/暗两套配色并自适应媒体查询。
- **设计要点**：
  1. **声明式参数**：新增顶层 JSON 键 `dark_theme: string | object`（object 复用 R-40 规则），`DiagramRenderOptions` 同步增加 `dark_theme` 字段。当存在 `dark_theme` 时自动产出自适应 SVG（以 `theme` 作为浅色基准），**不引入 `"auto"` 之类魔法值**。
  2. **双 pass 结构对齐与 CSS 抽取**：分别用浅色主题与暗色主题各渲染一次，要求两份输出保持**完全一致的几何与元素树结构**（`dark_theme` 对象中的非颜色字段如字体、字号、边距应在校验阶段明确拒绝或忽略并写入文档——**建议在校验阶段直接拒绝非颜色字段**，以免产生修改字号却被忽略的误解）。逐节点比对颜色属性（`fill`、`stroke`、`stop-color`、`background` 等），将存在差异的颜色抽取为短类 `.cN`，注入 `<style>.cN{fill:...} @media (prefers-color-scheme: dark){.cN{fill:...}}</style>`。若两次渲染节点结构不一致，返回新稳定错误码 `"dark_theme_incompatible"`（登记入 R-34）。
  3. **兼容与边界说明**：光栅导出（PNG/JPEG/WebP/AVIF）与 PDF 忽略 `dark_theme`、按浅色主题渲染（写入 `docs/json.md`）；与 `text_as_paths`、`compact` 组合兼容。文档需明确提示限制：SVG 内部的 `@media (prefers-color-scheme: dark)` 跟随操作系统/浏览器偏好，不跟随 GitHub 页面手动主题开关；GitHub 场景若需跟随页面开关应配合 `<picture>` 使用。
- **涉及代码**：[canvas.rs](../src/charts/canvas.rs)、[component.rs](../src/charts/component.rs)、[diagram_lang.rs](../src/charts/diagram_lang.rs)、[schema.rs](../src/charts/schema.rs)、`src/charts/error_codes.rs`、[json.md](./json.md)。
- **验收**：开启 `dark_theme` 后输出包含 `@media (prefers-color-scheme: dark)` 与可切换 class；关闭 `dark_theme` 行为零变化；结构不一致用例触发 `dark_theme_incompatible`。

#### R-42 Mermaid `journey` 与 `requirementDiagram`
- **场景**：在[mermaid_capabilities().unsupported_diagrams](../src/charts/mermaid/mod.rs#L932) 中，`journey` 与 `requirementDiagram` 均为官方常用图种，LLM 在生成用户旅程与需求追踪图时极易直接输出，目前直接报错影响成功率。
- **设计要点**：
  1. **`journey`（用户旅程图）**：在 `src/charts/diagram/` 新增 `journey` 图引擎，支持 `title`、`section` 分段、任务节点、1–5 分制评分（表情或高度/位置编码）与多角色（actor）图例及着色；实现时评估复用 `TimelineChart` 的横轴分段布局原语。
  2. **`requirementDiagram`（需求图）**：作为前端降级到现有 [diagram/class.rs](../src/charts/diagram/class.rs) 引擎，复用分栏矩形与带标签连线：`requirement` / `functionalRequirement` / `interfaceRequirement` / `performanceRequirement` / `physicalRequirement` / `designConstraint` 渲染为带类型构造型及 `id`/`text`/`risk`/`verifymethod` 分栏的节点；`element` 渲染为元素节点；`satisfies` / `traces` / `contains` / `copies` / `derives` / `verifies` / `refines` 渲染为带 `«...»` 标签的有向边。
  3. **能力迁移与标签退场**：将二者从 `unsupported_diagrams` 移入 `supported_diagrams`，更新 `mermaid_capabilities()` 与 `list_diagram_languages()`；按 R-34 为 `mermaid.journey` 与 `mermaid.requirement_diagram` 标注 `retired_in: Some("2.8.0")`；补充 [tests/mermaid.rs](../tests/mermaid.rs) 快照、`tests/corpus/mermaid/` 语料与 [gallery.md](./gallery.md) 示例。`zenuml` 继续维持在 `unsupported_diagrams`（非目标）。
- **涉及代码**：[mermaid/mod.rs](../src/charts/mermaid/mod.rs)、`src/charts/diagram/journey.rs`、[diagram/class.rs](../src/charts/diagram/class.rs)、[tests/mermaid.rs](../tests/mermaid.rs)、[gallery.md](./gallery.md)。
- **验收**：两类图的典型语法在 10 套主题下均正确渲染并有快照回归保护；能力自省列表同步更新。

---

### v2.9（托管）：图表广度与输出补齐

#### R-43 `VennChart` 韦恩图
- **场景**：业务汇报与对话式分析中“画一个集合交集/韦恩图”属于高频独立请求，现有图表类型无法直接表达集合交叠面积比例。
- **设计要点**：
  1. **新增独立图表类型 `"venn"`**（`VennChart`），遵循 LLM 熟悉的 `venn.js` 数据约定：
     ```json
     { "data": [{ "sets": ["A"], "value": 12, "label": "Optional" }, { "sets": ["A", "B"], "value": 2 }] }
     ```
     支持 **1–3 个集合**；超过 3 个集合返回 `out_of_range` 错误并附带 `suggestion` 引导改用 `table` 或 `heatmap` 表达多元交集。
  2. **两种布局模式**：`proportional: bool`（默认 `true`）——两集合采用二分法精确求解圆心距使两圆交叠面积等于目标值；三集合先逐对求解目标间距再进行确定性三角定位，若三元约束几何不可行则在确定性优化后取最近似布局并保持坐标可重复。`proportional: false` 采用经典等圆对称布局。
  3. **标签定位**：集合名置于对应圆外侧空旷处；各交集区域数值放置于确定性网格采样求得的区域质心，确保不与边界压线。
- **涉及代码**：新增 `src/charts/venn_chart.rs`，接入 [multi_chart.rs](../src/charts/multi_chart.rs)（`ChildChart::Venn`）、[schema.rs](../src/charts/schema.rs)、[json.md](./json.md)、[json-zh.md](./json-zh.md)、[guide.md](./guide.md)、[gallery.md](./gallery.md)。
- **验收**：满足[四、完成定义](#四完成定义definition-of-done)全部 7 项清单（Builder + `from_json`、Schema/文档/选图引导、`MultiChart`、10 套主题、快照测试、图库）。

#### R-44 `BoxPlotChart` 岭线图变体
- **场景**：多分组或时间段分布对比（如逐月耗时、多模型分数分布曲线）时，岭线图（Ridgeline / Joyplot）比并排小提琴图更省空间、形态对比更直观。
- **设计要点**：
  1. **作为 `box_plot` 样式变体接入**：扩展 `box_style` 枚举，在 `"box"`、`"violin"` 之外新增 `"ridgeline"`，不新增独立图表类型。
  2. **输入与方向**：支持 `violin_series` 原始样本数组，同时也像 `violin` 一样兼容从 `box_series` 五数汇总合成单峰分布；**坐标轴方向需与竖向 `box` / `violin` 区分**：岭线图将**类目置于 y 轴、数值置于 x 轴**，每行向上绘制单侧 KDE 密度轮廓并允许相邻行纵向重叠。
  3. **新增配置键**：`ridgeline_overlap`（数值范围 `0.0..=1.0`，默认 `0.5`，控制行间重叠比例）；直接复用现有 [kde.rs](../src/charts/kde.rs) 与 `bandwidth` 配置。
- **涉及代码**：[box_plot_chart.rs](../src/charts/box_plot_chart.rs)、[kde.rs](../src/charts/kde.rs)、[schema.rs](../src/charts/schema.rs)、[json.md](./json.md)、[json-zh.md](./json-zh.md)。
- **验收**：覆盖 `violin_series` 与 `box_series` 两种输入的岭线图快照测试，`ridgeline_overlap` 边界校验（`0`–`1` 之外报错）及全主题适配。

#### R-45 `SunburstChart` 冰柱与火焰图变体
- **场景**：调用栈耗时剖面、磁盘空间层级与多级目录归因分析中，冰柱图（Icicle）与火焰图（Flame Graph）是比极坐标旭日图更易于对齐读取长文本与比例的矩形分层表达；同时性能分析工具（`perf` / `inferno`）的原始产物即为 `folded` 栈文本。
- **设计要点**：
  1. **布局变体**：在 `SunburstChart` 中新增 `layout: "sunburst" | "icicle"`（默认 `"sunburst"`）与 `icicle_orient: "top_down" | "bottom_up"`（默认 `"top_down"`；火焰图即 `layout: "icicle"` + `icicle_orient: "bottom_up"`）。沿用 `series_data` 层级结构。
  2. **原生 `folded` 栈输入**：新增字段 `folded: string`，直接解析每行 `a;b;c 123` 格式的 folded stacks 文本，**与 `series_data` 互斥**（同时提供时校验报错）。构建逻辑：按帧名合并共享前缀路径、同层兄弟节点按字母序排列（火焰图标准惯例）、帧宽与累计样本数成正比、帧颜色按函数名哈希确定性映射自当前主题调色板、过窄帧省略文字标签、宽于 `min_frame_width`（新增可配置阈值，默认 `0.5` px）才绘制。行数与合并后节点数均受 R-30 `max_nodes` 约束。
  3. **定位说明**：`folded` 作为图表数据字段接入，**不列入 `SourceFormat`**：按 [CONTEXT.md](../CONTEXT.md) 定义，源格式只能确定性转译为图语言文本，不能直接生成数据图 SVG。
- **涉及代码**：[sunburst_chart.rs](../src/charts/sunburst_chart.rs)、[schema.rs](../src/charts/schema.rs)、[json.md](./json.md)、[json-zh.md](./json-zh.md)。
- **验收**：同时覆盖 `series_data` 冰柱图与 `folded` 火焰图快照、互斥校验测试、极窄帧裁剪与 `max_nodes` 超限拦截。

#### R-46 悬停提示补齐
- **场景**：用户在浏览器/文档直接内嵌静态 SVG 时，无需 JavaScript 即可获得鼠标悬停数据读数与屏幕阅读器语义。
- **现状核查**：核心数据图**已实现** `tooltip_show`（见 [docs/json.md](./json.md#L155)，纯 CSS + `<title>`，默认关闭），但文档明确列出的 **5 种图表暂不支持**：`calendar`、`gauge`、`parallel`、`radar`、`theme_river`；8 种图语言目前无节点/边悬停提示开关。
- **设计要点**：
  1. 为 `calendar`、`gauge`、`parallel`、`radar`、`theme_river` 补齐 `tooltip_show` 渲染逻辑（与其余核心图表保持一致的纯 CSS + `<title>` 机制）。
  2. 在 `DiagramRenderOptions`（`#[non_exhaustive]`）中新增悬停提示开关（默认 `false`，避免膨胀默认 SVG 体积），开启后为图语言中的节点与带标签边生成 `<title>` 元素。
- **涉及代码**：[calendar_chart.rs](../src/charts/calendar_chart.rs)、[gauge_chart.rs](../src/charts/gauge_chart.rs)、[parallel_chart.rs](../src/charts/parallel_chart.rs)、[radar_chart.rs](../src/charts/radar_chart.rs)、[theme_river_chart.rs](../src/charts/theme_river_chart.rs)、[diagram_lang.rs](../src/charts/diagram_lang.rs)、[diagram/draw.rs](../src/charts/diagram/draw.rs) 与独立图语言渲染器、[json.md](./json.md)。
- **验收**：上述 5 种图表及图语言在开启提示后输出合法 `<title>` 内容，默认关闭时所有现有快照保持零改动。

#### R-47 PDF 矢量输出
- **场景**：周报归档、财务/学术导出与印刷级排版场景需要原生矢量 PDF，而非高倍光栅图。
- **设计要点**：
  1. **独立可选 feature**：独立可选 `pdf` feature（不进入 `default`，已纳入 `cli` feature），基于纯 Rust `krilla 0.8` + `krilla-svg 0.8` 实现（[pdf.rs](../src/charts/pdf.rs)），通过 `Arc<Vec<u8>>` 零拷贝共享 [font.rs](../src/charts/font.rs) 中已注册的字体字节（含动态新增字体 `rebuild_fontdb` 同步）。
  2. **API 与尺寸换算**：导出 `svg_to_pdf`、`svg_to_pdf_with_size`、`svg_to_pdf_with` 与 `PdfOptions`（默认页宽/页高上限 `DEFAULT_MAX_PDF_PAGE_SIZE = 14_400.0` pt，对应 `limit.max_page_size`；标准 `1px = 0.75pt` 换算；支持文本转矢量字形/嵌入与背景色）；`Error::Pdf` 返回稳定错误码 `"pdf_encode"`；CLI 支持 `-o out.pdf` / `-e pdf` 及 Markdown 外链 PDF 批量导出。
  3. **依赖版本过渡说明**：原规划的 `svg2pdf` 已由其演进继任库 `krilla` + `krilla-svg` 替代。当前 `krilla-svg 0.8.1` 锁定 `usvg 0.47`（`fontdb 0.23`），而 `raster` feature 的 `resvg 0.50.0` 锁定 `usvg 0.50`（`fontdb 0.24`）。单独启用 `pdf` 或单独启用 `raster` 时仅编译单一 `usvg`；同时启用两者（如 `cli` / `--all-features`）时，暂时通过 `krilla_usvg` 别名并存，待上游 `krilla-svg` 升级对齐 `usvg 0.50+` 后移除 `krilla_usvg` 并合并双侧 `fontdb`。
- **涉及代码**：[Cargo.toml](../Cargo.toml)、[pdf.rs](../src/charts/pdf.rs)、[charts-rs.rs](../src/bin/charts-rs.rs)、[error.rs](../src/charts/error.rs)、[error_codes.rs](../src/charts/error_codes.rs)、[font.rs](../src/charts/font.rs)、[lib.rs](../src/lib.rs)。
- **验收**：[tests/pdf.rs](../tests/pdf.rs) 与 [tests/cli.rs](../tests/cli.rs) 覆盖 `%PDF-` 头、尺寸缩放与页限、字体嵌入及 CLI/Markdown 导出；中文注册字体正确嵌入 PDF。

#### R-48 入场动画 SVG
- **场景**：产品演示、博客内嵌与网页报告希望 SVG 自带轻量的渐进入场动效，同时绝不破坏静态光栅化截图结果。
- **设计要点**：
  1. **配置形式**：新增顶层 JSON 键 `animation: bool | { duration_ms?: u32, stagger_ms?: u32, easing?: string }`，默认 `false`；对象缺省值：`duration_ms = 600`、`stagger_ms = 30`（总错峰累计上限封顶 `1200ms`）、`easing = "ease-out"`。**只使用纯 CSS `@keyframes`**，严禁 SMIL（`<animate>`）与 `<script>`。
  2. **各图种动效**：柱状图自基线生长（配合 `transform-box: fill-box`）；折线图由 Rust 侧预先精确计算折线几何路径总长，通过 `stroke-dasharray` / `stroke-dashoffset` 描边入场；饼图/旭日图扇区淡入或微缩放；图语言按拓扑层级分步淡入。
  3. **静态末帧不变量（关键）**：所有 SVG 元素的内联/基础属性**必须写为最终静止状态**，`@keyframes` 仅定义 `from { ... }` 起始帧。由于 `resvg` 不执行 CSS 动画，由此可保证同一份含动画 SVG 光栅化出的 PNG 与关闭动画时**完全一致**。
  4. **无障碍护栏**：启用动画时必须自动注入 `@media (prefers-reduced-motion: reduce) { * { animation: none; } }`。
- **涉及代码**：[base.rs](../src/charts/base.rs)、[component.rs](../src/charts/component.rs)、[canvas.rs](../src/charts/canvas.rs)、[diagram_lang.rs](../src/charts/diagram_lang.rs)、[schema.rs](../src/charts/schema.rs)、[json.md](./json.md)。
- **验收**：开启 `animation` 后包含标准 `@keyframes` 与 `prefers-reduced-motion` 规则；对比开启/关闭动画两份 SVG 经 `svg_to_png` 光栅化后的像素输出完全一致。

---

## 三之二、`charts-rs-web` 配套

`charts-rs-web` 承担托管服务 `api.charts.vicanso.dev` 的 HTTP/MCP 协议适配、缓存、短链与增值能力；以下列出与 R-30–R-48 对应的服务侧配套改造（均在 `charts-rs-web` 仓库实施，不进 `charts-rs`）：

| 库能力 | `charts-rs-web` 配套动作 |
| :--- | :--- |
| R-30 / R-31（`RenderLimits` + 预算） | 从 `configs/*.yml` 读取新增上限并透传给 `render_chart_from_value_with_limits` / `render_diagram_with_limits`。 |
| R-32（`RasterOptions`） | `src/raster.rs` 改为调用 `charts_rs::svg_to_*_with(&RasterOptions)`，由库统一前置拦截超高像素请求。 |
| R-34（稳定错误码与 `feature` 标签） | 渲染路径返回错误时按需调用一次 `validate_*` 提取 `code` 与 `feature` 标签，仅聚合计数、不落盘用户请求原文。 |
| R-35（`render_fingerprint()`） | 将 `render_fingerprint()` 拼入响应 `ETag` 与缓存键，协同或替代 `cache.rs` 中的运行时 epoch。 |
| R-37（确定性修复模式） | HTTP 接口与 MCP `render_chart` / `render_diagram` 增加可选 `repair` 参数，并在返回体/MCP 消息中附带 `applied_fixes`。 |
| R-38（选图知识下沉） | 删除 `src/mcp/mod.rs` 中的 `CHART_SELECTION_GUIDE` / `DISAMBIGUATION_RULES` 副本，改读 `chart_catalog()` 与 `chart_disambiguation_rules()`。 |
| R-39 / R-40 / R-41 / R-46 / R-48 | 随核心 Schema 自动或显式在 MCP `render_diagram` 参数中透出 `text_as_paths`、内联 `theme`、`dark_theme`、提示开关与 `animation`。 |
| R-47（`pdf` feature） | 新增 `POST /api/charts/pdf` 及（可选）MCP PDF 导出能力。 |
| 增值与运维（不进库） | 匿名限流 / API Key 鉴权 / 分级配额 / 计费 / 短链存储均在 `charts-rs-web` 独立维护。 |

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

**托管强化与契约要求（R-30 起，对应能力落地后强制生效）**：
- **资源与预算合规**：任何新渲染器、新图表或新语法必须接入 `RenderLimits` 结构上限与工作量计数预算（R-30 / R-31），并同步补充 `tests/worst_case.rs` 顶格用例与 `fuzz/` 覆盖（R-33）；
- **错误与标签登记**：新增错误码与任何子集外语法分支必须登记入 `error_codes()` / `feature_tags()` 注册表与文档（R-34），并在校验时准确吐出 `feature` 标签；
- **选图知识同步**：新增图表类型或高辨识度样式变体必须在 [docs/json.md](./json.md) / [docs/json-zh.md](./json-zh.md) 补充 `<!-- guide: -->` 块（R-38）；
- **自包含与双主题兼容**：在 R-39–R-41 落地后，所有图表与图语言必须支持 `text_as_paths`、内联 `theme` 与 `dark_theme`；
- **语料回归保护**：涉及图语言解析或子集边界的改动必须同步补充 `tests/corpus/` 正反语料样本（R-36）。

---

## 五、待定池（Backlog）

以下方向暂不排入当前版本，满足触发条件时再重新评估并排期（原待定池中的岭线图、冰柱/火焰图、韦恩图与 Mermaid `journey` / `requirementDiagram` 已于 2026-12-15 排入 R-44、R-45、R-43、R-42）：

| 方向 | 暂缓原因 | 重新评估触发条件 |
| :--- | :--- | :--- |
| ASCII / Unicode 终端文本输出 | 当前核心用户面向浏览器、文档与光栅截图导出，CLI/TUI 纯文本渲染并非刚需。 | CLI 工具（R-08）上线后出现终端预览、日志嵌入或 Agent 纯文本输出场景需求。 |
| 手绘风格 hachure 斜线填充（R-16 后置项） | 首版优先保描边扰动与跨图一致性，hachure 填充显著增加 SVG 路径体积与算法复杂度。 | R-16 首版落地后，用户反馈大面积纯色柱体/区块与手绘边框风格割裂。 |
| 为 `Error::Diagram` 增加 `feature` 字段 | 向公开枚举变体新增字段属于 semver 破坏性变更；当前通过 `validate_*` 路径的 `DiagramIssue` 暴露标签即可满足托管统计需求。 | 进入 `v3.0` 破坏性版本窗口时统一调整。 |
| 收敛 `krilla-svg` 与 `resvg` 的双版本 `usvg` / `fontdb` | `krilla-svg 0.8.1` 当前锁定 `usvg 0.47`，与 `resvg 0.50`（`usvg 0.50`）暂未对齐；同时启用 `raster` + `pdf` 时临时并存 `krilla_usvg` 与 `GLOBAL_PDF_FONT_DB`（底层字体字节仍零拷贝共享）。 | 上游 `krilla-svg` 发布对齐 `usvg 0.50+` 的版本后，移除 `krilla_usvg` 别名并合并 `fontdb`。 |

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
9. **根据数据形态自动推荐图表类型**：属于启发式猜测，与 `charts-rs`「确定性、语义明确」的核心定位冲突；选图交由上层 LLM 结合 R-38 下沉的选图知识与消歧规则完成。
10. **鉴权、配额、计费、短链与请求日志统计**：属于托管服务端（`charts-rs-web`）的增值与运维能力，不进入 `charts-rs` 核心库。
