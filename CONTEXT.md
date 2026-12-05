# charts-rs

charts-rs 把结构化输入确定性地渲染为静态 SVG / 位图，供文档、服务端与 LLM（经 MCP）使用。

## Language

### 输入
**图表类型（Chart Type）**：
charts-rs 自定义的、以 JSON 选项描述的数据图（如 bar、line、sankey），由 `chart_catalog` 列出。
_Avoid_: 图语言、DSL

**图语言（Diagram Language）**：
业界已有、LLM 训练语料中常见的第三方文本图记法（如 Mermaid、Graphviz DOT、PlantUML、DBML、WaveDrom、D2），charts-rs 只支持其声明的子集。
_Avoid_: DSL、图表类型、diagram type

**源格式（Source Format）**：
本身不是为画图设计的结构化产物（如 SQL DDL、Markdown 大纲、OpenAPI），经确定性转译后输出某种图语言的**文本**，从不直接产出 SVG。
_Avoid_: 数据源、输入格式、adapter

**子集（Subset）**：
某图语言中被声明支持的语法范围；子集外语法一律报错，不静默丢弃。
_Avoid_: 兼容模式

### 实现分层
**图语言前端（Front-end）**：
把某种图语言的源码解析为图引擎中间表示的部分；Mermaid 与 PlantUML、DBML 等平级，都是前端。
_Avoid_: parser、adapter

**图引擎（Diagram Engine）**：
与具体图语言无关的某一图种（时序、类、ER、流程、状态、C4 等）的中间表示 + 布局 + 渲染。
_Avoid_: Mermaid 引擎、renderer

**转译器（Transpiler）**：
把一种源格式确定性转换为某种图语言文本的部分。
_Avoid_: converter、adapter
