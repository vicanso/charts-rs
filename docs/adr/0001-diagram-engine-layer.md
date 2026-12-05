# 图引擎层与 Mermaid 解耦

PlantUML、DBML、D2 等新图语言需要复用时序、类、ER、流程、状态等图种的渲染能力，但这些引擎当前位于 `src/charts/mermaid/` 并受 `mermaid` feature 门控。参照 R-18 抽离 `layout/` 的先例，我们决定把各图引擎的中间表示（现为各模块内部的私有 `Parsed*` 结构）与渲染下沉到中立的内部模块（暂名 `charts::diagram::*`），使 Mermaid 降为与 PlantUML、DBML 等平级的图语言前端。每种图语言各占一个零依赖 feature（`mermaid`、`dot`、`plantuml`、`dbml`、`wavedrom`、`c4`、`svgbob`、`d2`），源格式统一放在 `sources` feature，`cli` 打开全部；该重构为纯内部重组，公共 API 保持不变。

## Considered Options

- **新 feature 隐式依赖 `mermaid`（如 `plantuml = ["mermaid"]`）**：短期改动最小，但只使用 PlantUML 或 DBML 的调用方仍被迫编入完整的 Mermaid 前端，且 C4 等跨语言引擎的模块归属依然说不清，因此否决。

## Consequences

- 新图语言默认采用「前端降级」模式，解析产物直接映射到已有共享图引擎。
- 仅在现有图引擎无法覆盖的图种（WaveDrom、svgbob）上允许新增独立渲染。
- 源格式只做到「源格式文本 → 图语言文本」的确定性转译，不直接接入渲染层。
