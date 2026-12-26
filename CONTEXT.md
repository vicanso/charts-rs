# charts-rs

charts-rs 把结构化输入确定性地渲染为静态 SVG / 矢量 PDF / 位图，供文档、服务端与 LLM（经 MCP）使用。

## Language

### 输入
**图表类型（Chart Type）**：
charts-rs 自定义的、以 JSON 选项描述的数据图（如 bar、line、sankey）。
_Avoid_: 图语言、DSL

**图语言（Diagram Language）**：
业界已有、LLM 训练语料中常见的第三方文本图记法（如 Mermaid、Graphviz DOT、PlantUML、DBML、WaveDrom、D2），charts-rs 只支持其声明的子集。
_Avoid_: DSL、图表类型、diagram type

**图项（Chart Entry）**：
目录发现、文档块转换与多图组合统一调度的最小可视单元，既可以是一种图表类型，也可以是承载源码的图语言。
_Avoid_: 子图类型、以图表类型统称图语言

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

**场景（Scene）**：
布局完成、尚未编码为具体输出格式的可视几何图元与嵌套视口树。
_Avoid_: SVG 树、DOM、画布字符串

**转译器（Transpiler）**：
把一种源格式确定性转换为某种图语言文本的部分。
_Avoid_: converter、adapter

### 托管与资源
**结构上限（Structural Limit）**：
通过 `RenderLimits`（及光栅侧 `RasterOptions`）对输入规模、节点数、边数、嵌套深度、工作量与输出体积施加的确定性硬边界，用以取代墙钟超时并保证同输入同输出。
_Avoid_: 超时、deadline、限流

**工作量预算（Work Budget）**：
纯整数计数的布局与计算步骤上限，耗尽时优化型循环（如交叉最小化、力导向、松弛迭代）确定性地提前停止并继续输出当前布局，不直接报错；仅构造型超限才返回 `limit_exceeded`。
_Avoid_: 时间预算、尽力降级

**修复模式（Repair Mode）**：
仅修复无歧义机械错误（如可严格解析的数字字符串、裸 hex 颜色缺 `#`、唯一 typo 键名、源码围栏与 BOM/CRLF）并返回 `applied_fixes` 记录的可选前置步骤，默认渲染路径永不自动改写输入。
_Avoid_: 宽松模式、静默容错

**feature 标签（Feature Tag）**：
挂载在 `ValidationIssue` / `DiagramIssue` 上、遵循 `<语言或域>.<构造>` 命名且纳入 semver 契约的稳定机器可读标识，供托管服务在不保存原文的前提下统计高频失败语法。
_Avoid_: 错误详情、自定义 tag

**渲染指纹（Render Fingerprint）**：
由 crate 版本与已注册字体、主题、GeoJSON 地图哈希拼接而成的确定性标识（不写入 SVG 输出），供服务端拼入 HTTP `ETag` 与缓存键以在升级或资源变更后自动失效缓存。
_Avoid_: SVG 元数据版本号

**内联主题（Inline Theme）**：
以 `{"extends": "...", ...}` 形式传入当次请求的临时主题覆写对象，仅作用于本次渲染且不写入全局主题注册表。
_Avoid_: 动态注册主题、租户主题持久化

**渲染环境（Chart Environment）**：
隔离承载一组字体、主题、GeoJSON 地图与可选默认结构上限的独立上下文，拥有独立的渲染指纹且与进程全局注册表互不干扰。
_Avoid_: 全局锁沙箱、租户单例
