# v2.8（托管）实施计划（R-36 – R-42）

本计划将 [路线图](roadmap.md) 中的 **v2.8（托管）——选型准确度与真实生态闭环**（`R-36`–`R-42`）拆分为 3 个可独立合入、渐进验证的工程批次。术语遵循 [CONTEXT.md](../CONTEXT.md)。

> 前置基础：`v2.7（托管）`（`R-30`–`R-35`）已完成并合入（见 [v2.7 实施计划](hosted-v2.7-plan.md)）。

---

## 0. 全局工程红线（所有批次共同遵守）

1. **零新增依赖**：`Cargo.toml` 不新增任何第三方 crate 依赖；`text_as_paths` 直接复用现有 `ttf-parser`，`dark_theme` 直接复用现有 `src/charts/compact.rs` 零依赖 XML DOM，Markdown 围栏剥离复用 `src/charts/markdown.rs` 的扫描逻辑。
2. **Feature 矩阵与门禁**：
   - `cargo fmt --all --check`（始终用 `cargo fmt --all`，禁止裸跑 `rustfmt <file>`）
   - `cargo clippy` 全特性组合零 warning（`--all-features`、`--no-default-features`、`--features=png`、`--features=raster`、`--features=image-encoder`）
   - `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features`
   - `cargo check --manifest-path fuzz/Cargo.toml --bins`
   - `cargo test` 全特性组合（`--all-features`、`--no-default-features`、`--features png`、`--features "mermaid,image-encoder"`）+ `worst_case` release 预算 + `python3 ./scripts/export_gallery.py --check`
   - `make llms`：每次修改 `docs/json.md` 或 `docs/guide.md` 后必须同步重新生成 `llms-full.txt`。
3. **向后兼容**：现有 API、已公开结构体/枚举字段默认行为、`docs/json.md` 与 `docs/guide.md` 原有键值契约一律保持兼容；结构化错误码同步登记到 `src/charts/error_codes.rs` 与 `docs/guide.md`。
4. **代码与文档语言**：所有 Rust doc comment、源码注释与公开面向用户的英文参考写英文；本计划与中文对照文档写中文。

---

## 1. 分批策略与总览

按依赖关系、代码耦合度与可独立验收边界拆成 3 个 Batch：

| 批次 | 任务 ID | 路线图编号 | 主题 | 主要改动范围 | 状态 |
|---|---|---|---|---|---|
| **Batch 1** | `T1` | `R-38` | 选图与消歧知识前置到 `ChartInfo` 与 `docs/json.md` | `docs/json.md`、`docs/json-zh.md`、`schema_doc.rs`、`schema.rs`、`charts.rs`、`lib.rs`、`tests/mcp_api.rs` | 已完成 |
| **Batch 1** | `T2` | `R-42` | Mermaid 补齐 `journey` 与 `requirementDiagram`（21 / 26 种） | `diagram/journey.rs`、`diagram/class.rs`、`mermaid/{journey,requirement,mod,preprocess}.rs`、`diagram_lang.rs`、`error_codes.rs` | 已完成 |
| **Batch 1** | `T3` | `R-40` | 请求级内联主题（`theme: string \| object` + `custom_theme`） | `theme.rs`、`schema.rs`、`base.rs`、31 种数据图表 + `MultiChart` + 8 种图语言、文档 | 已完成 |
| **Batch 2** | `T4` | `R-36` | LLM 真实语料库测试集与 `>= 98%` 回归门 | `tests/corpus/`、`tests/corpus.rs`、`scripts/corpus/`、`Cargo.toml` | 已完成 |
| **Batch 2** | `T5` | `R-37` | 确定性输入修复模式（`repair_chart_json` / `repair_diagram`） | `schema.rs`、`diagram_lang.rs`、`charts.rs`、`lib.rs`、`tests/repair.rs`、文档 | 已完成 |
| **Batch 3** | `T6` | `R-39` | `text_as_paths` 字体转曲自包含 SVG | `font.rs`、`component.rs`、`canvas.rs`、`base.rs`、`diagram_lang.rs`、`schema.rs`、8 种图语言 + `MultiChart` | 已完成 |
| **Batch 3** | `T7` | `R-41` | `dark_theme` 自适应深浅 SVG（`@media prefers-color-scheme`） | `adaptive.rs`、`compact.rs`、`canvas.rs`、`component.rs`、`schema.rs`、`error.rs`、`error_codes.rs`、全端导出 | 已完成 |

> 执行顺序说明：Batch 1 内先落地 `T2`（让 Mermaid 能力集冻结为 21 / 26 种），再落地 `T3`（完成请求级主题与 `DiagramRenderOptions` 扩展），最后落地 `T1`（在最终 40 类图 + 21 种 Mermaid 能力完全就绪后编写并程序化校验选图/消歧文档与 `ChartInfo`）。Batch 2 的 `T5` 依赖 `T3` 已确立的 `Kind::Theme` 与内联对象校验，并可与 `T4` 协同验证坏 JSON 修复。

---

## 2. Batch 1 详细设计（T1 / T2 / T3）

### 2.1 T2 (`R-42`)：Mermaid `journey` 与 `requirementDiagram`

1. **User Journey (`diagram::journey` + `mermaid::journey`)**：
   - 新增 `src/charts/diagram/journey.rs`（`#[cfg(feature = "mermaid")]` 门控）与 `src/charts/mermaid/journey.rs`：
     - 语法解析：`journey` 头、`title ...`、`accTitle:` / `accDescr:`（复用/对齐 `preprocess.rs` 规则）、`section <name>`、`<task>: <score>: <actor1>, <actor2>`（允许无 `section` 的默认无标题分组；支持仅 `<task>: <score>` 无 actor、任意 1–5 分值及小数钳位 `1.0..=5.0`；actor 颜色表确定性分配并支持主题调色板）。
     - `diagram::journey::render`：复用 `DiagramRenderContext`、`DiagramPalette::from_theme`、`timeline_chart::wrap_text`、`ensure_readable_text`、`mix_color` 与缩放画布。
     - **关键陷阱规避**：内置 `Roboto.ttf` 不含 Unicode emoji，Score 1–5 表情 **禁止输出 emoji 字符**，必须用纯矢量 `Circle` + `RawPath` 绘制五档表情（1 悲伤 ~ 5 笑脸），保证 PNG 栅格化不出现方框。
     - 通过 `limits::charge_nodes_diagram` 按 task + actor 计数并接入 `RenderLimits`。
2. **Requirement Diagram (`mermaid::requirement` -> `diagram::class`)**：
   - 新增 `src/charts/mermaid/requirement.rs`，解析：
     - 块定义：`requirement`、`functionalRequirement`、`interfaceRequirement`、`performanceRequirement`、`physicalRequirement`、`designConstraint`、`element`（含引号/无引号名称），块内属性 `Id:`、`Text:`、`Risk:`（High/Medium/Low）、`VerifyMethod:`、`Type:`、`DocRef:`（大小写兼容）。
     - 双向关系语法：`<src> - <rel> -> <dst>` 与 `<dst> <- <rel> - <src>`（`contains`、`copies`、`derives`、`satisfies`、`verifies`、`refines`、`traces`），映射为 `diagram::class` 的 `ClassRelation`（`<<stereotype>>` + 对应虚/实线与箭头）。
     - **关键陷阱规避**：
       1. `diagram::class::render` 在 `nodes.is_empty()` 时会返回 `Error::Params`，因此在 `mermaid::requirement` 内显式返回 `Error::Mermaid`（附带行列与错误码）。
       2. `diagram::class::render` 每条 `ClassMember` 固定占用单行行高，长 `Text:` 必须先调用 `timeline_chart::wrap_text` 拆分成多条 `ClassMember` 避免文字溢出节点框。
       3. 按节点和边调用 `limits::charge_nodes_diagram` / `charge_edges_diagram` / `check_nesting_diagram`。
3. **注册表、错误码、负向测试迁移与画廊示例**：
   - `src/charts/mermaid/preprocess.rs`：`DiagramKind` 新增 `Journey` / `Requirement`，加入 `KNOWN` 与头关键字匹配；`src/charts/diagram_lang.rs` 的 `looks_like_mermaid_header` 加入 `journey` 与 `requirementdiagram`。
   - `src/charts/mermaid/mod.rs`：接入渲染分支与 `mermaid_capabilities()`（支持子图 `19 -> 21`、总声明识别类型 `24 -> 26`，`journey` / `requirementDiagram` 从 `unsupported_diagrams` 移入 `supported_diagrams`；`zenuml` 仍保留在不支持列表）。
   - `src/charts/error_codes.rs` & `docs/guide.md`：保留 `"mermaid.journey"` 与 `"mermaid.requirement_diagram"` 两条记录并设置 `retired_in: Some("2.8.0")`。
   - 迁移原以 `journey` 作为「不支持 Mermaid 子集」代表的所有测试与文档断言（`tests/error_codes.rs`、`tests/mcp_api.rs`、`tests/diagram_lang.rs`、`tests/mermaid.rs`、`tests/cli.rs`、`src/charts/markdown.rs`、`src/charts/mermaid/preprocess.rs`），改用 `"zenuml\n  A->B: hi"`。
   - 更新 `Cargo.toml` / `README.md` / `README-zh.md` / `docs/guide*.md` 中 Mermaid `19 -> 21` 描述，并新增 `asset/mermaid_chart/{journey,requirement}.json` 及对应 `.svg` 与测试快照。

---

### 2.2 T3 (`R-40`)：请求级内联主题（`theme: string | object`）

1. **数据结构与白名单 (`schema.rs` + `theme.rs`)**：
   - 为 `Theme`（`src/charts/theme.rs`）派生 `PartialEq`（其嵌套配置结构在 `common.rs` 已实现 `PartialEq`）。
   - 新增 `THEME_OBJECT_FIELDS`：包含可选 `"extends"`（仅限已注册主题名 `Kind::ThemeName` / 字符串，禁止递归嵌套对象）以及 `Theme` 顶层全量字段的扁平键（`is_light`、`font_family`、`margin`、`width`、`height`、`background_color`、`title_*`、`sub_title_*`、`legend_*`、`x_axis_*`、`y_axis_*`、`grid_*`、`series_*`、`texts`、`table_header_color`、`table_body_colors`、`table_border_color`）。
   - 主题合并语义：以 `"extends"`（缺省 `"light"`）对应的 `get_theme(base)` 为基底逐项覆写；若覆写了 `background_color` 且未显式传 `"is_light"`，自动按 `background_color.is_light()` 同步 `theme.is_light`，避免对照/深浅色判断失真。
   - **线程/并发与状态隔离**：请求级解析仅返回 `Arc<Theme>` 局部变量，**严禁调用 `add_theme()` 或写入全局 `THEME_MAP`**；多次并发请求交替传入不同内联主题，互不污染且 `theme::render_fingerprint()` 保持不变。
2. **Schema 校验与 JSON Schema 导出**：
   - `Kind::Theme` 在 `collect_value`（`schema.rs`）同时接受字符串（已注册主题名校验）与 JSON 对象（校验 `THEME_OBJECT_FIELDS`，未知字段及错误值类型立即返回结构化 `ValidationIssue`）。
   - `chart_json_schema_with` 对 `Kind::Theme` 输出标准 Draft 2020-12 `"oneOf": [{enum / string}, {type: "object", properties: ..., additionalProperties: false}]`。
   - **Schema 单测陷阱**：保持 `nested_object(Kind::Theme) => None`（避免 `every_key_changes_the_chart` 误要求 `TableChart` 读取 `x_axis_*`），另增专项测试 `every_theme_key_changes_resolved_theme()` 遍历并引用 `THEME_OBJECT_FIELDS`（同时满足 `every_table_is_checked`）。
3. **全链路贯通（31 种数据图 + `MultiChart` + 8 种图语言）**：
   - `ChartBase::fill_option` 改用 `resolve_theme_value`。
   - 补齐目前仍按字符串重读 `"theme"` 的 6 个图表类型：`TableChart`、`StatChart`、`TimelineChart`、`RadarChart`、`ScatterChart`、`MultiChart`（确保 `child_charts[i].theme` 和根 `"theme"` 均支持对象；若 `child_charts[i]` 未指定 `"theme"` 则继承 `MultiChart` 的请求级解析主题）。
   - `DiagramRenderOptions`（`diagram_lang.rs`）新增 `pub custom_theme: Option<Arc<Theme>>`，并在 8 个 `*Chart`（`MermaidChart`、`DotChart`、`DbmlChart`、`WaveDromChart`、`SvgbobChart`、`PlantUmlChart`、`C4Chart`、`D2Chart`）、7 个 Mermaid 适配器（`adapters/{pie,gantt,xychart,sankey,timeline,radar,treemap}.rs`）与 `plantuml/gantt.rs` 中透传该 `Arc<Theme>` 覆盖 `get_theme(&self.theme)`。
   - 更新 `docs/json.md`、`docs/json-zh.md`、`docs/guide.md`、`docs/guide-zh.md`，并在 `tests/mcp_api.rs`、`tests/diagram_lang.rs` 补充跨引擎内联主题与并发隔离测试。

---

### 2.3 T1 (`R-38`)：选图与消歧知识前置到 `ChartInfo` 与 `docs/json.md`

1. **文档单源化 (`docs/json.md` + `docs/json-zh.md`)**：
   - **关键陷阱（`schema.rs` 测试解析器）**：`schema.rs::tests::reference()` 会将任何 `| \`key\` |` 表格行追加到前一个 `<!-- keys: ... -->` 段，`## Heading` 不会重置状态。因此 `## Choosing a chart`（及中文版 `## 如何选图`）**必须放在 `## Common options`（`<!-- keys: base -->`）之前**，且其中的 `<!-- disambiguation: <topic> -->` 块**只使用有序/无序列表与分段正文，绝不使用 Markdown 表格**。
   - 新增 7 个高频场景消歧块（`Core JSON charts vs mermaid chart adapters`、`KPIs`、`Hierarchies`、`Flows & networks`、`Distributions`、`Bars`、`Diagrams`），给出「选型规则」与推荐图表类型。
   - 为全部 40 种图表（31 数据图 + `multi` + 8 图语言）补齐结构化 `<!-- guide: <chart> -->` 块，覆盖 `category`、`best_for`（适用场景）、`avoid_when`（不适用场景）、`alternatives`（替代图表列表）、`primary_keys`（主数据键）、`key_options`（高频配置键）与 `note`（关键限制/注意事项），并修正原外部摘要中的键名偏差（如 `funnel` 使用真实键 `"sort_ascending"` 而非 `"sort"`，数组/对象子键采用 `series_list.stack`、`y_axis_configs.axis_inverse`、`y_axis_configs.axis_precision`、`series.thresholds` 等点分路径；`mermaid` 对齐 21 种核心图 + C4）。
   - 修复 `docs/json.md` 与 `docs/json-zh.md` 顶部目录链接以完整覆盖全部 40 种图表（补充 6 个漏链的图语言）并链接 `[Choosing a chart](#choosing-a-chart)` / `[如何选图](#如何选图)`。
2. **`schema_doc.rs` + `schema.rs` API 扩展**：
   - `schema_doc.rs` 解析 `<!-- disambiguation: <topic> -->` 与 `<!-- guide: <chart> -->`（提取 `category`、`best_for`、`avoid_when`、`alternatives`、`primary_keys`、`key_options`、`note` 等字段）。
   - `ChartInfo` 扩展 `category`、`best_for`、`avoid_when`、`alternatives`（按当前 feature 过滤为 `list_chart_types()` 启用项）、`primary_keys`、`key_options`、`note`；新增导出 `DisambiguationRule` 与 `chart_disambiguation_rules() -> Vec<DisambiguationRule>`（在 `src/charts.rs` 顶层重导出）。
   - 新增单测程序化校验：40 种图表 `intro` 与 `guide` 全部非空；所有 `alternatives` 指向合法图表；所有 `primary_keys` / `key_options` 中声明的键名/点分路径均可在本图表对应的 schema（`*_FIELDS` + `BASE_FIELDS`）中真实解析到；7 条消歧规则均含不少于 2 个合法图种。

---

## 3. Batch 2 详细设计（T4 / T5）

### 3.1 T4 (`R-36`)：LLM 真实语料库测试集与 `>= 98%` 回归门

1. **目录与打包隔离**：
   - 新增 `tests/corpus/` 与集成测试 `tests/corpus.rs`（`Cargo.toml` 已将 `"tests/*"` 与 `"scripts/*"` 排除出 crates.io 打包）。
   - 目录结构（与 `roadmap.md` R-36 约定保持一致）：
     - `tests/corpus/<language>/<id>.<ext>` + `<id>.expect.json`（8 种图语言各自 50 份，总计 400 对：Mermaid 21 种已支持子图全覆盖 + Mermaid C4 + `zenuml` 等不支持门，DOT、DBML、WaveDrom、Svgbob、PlantUML、C4、D2 覆盖正向主流语法、负向报错与围栏/BOM/CRLF 修复验证）。
     - `tests/corpus/chart_json/<chart_type>/<id>.json` + `<id>.expect.json`（覆盖全部 32 种核心 JSON 图表类型，正例 64 份含边界/内联主题/多子图/地理内联底图，负例与修复验证 12 份）。
     - `tests/corpus/sources/<format>/<id>.<ext>` + `<id>.expect.json`（覆盖全部 10 种 `sources` 格式的正负样例 20 对，共计 496 对 / 992 个文件）。
     - `.expect.json` 配对声明期望 `expect`、`model`、`prompt_category` 及可选 `code` / `feature` / `requires_features` / `repair`（负例通过 `validate_diagram_with_limits` / `validate_chart_json_with_limits` / `convert_source_with_limits` 校验 `code` 与 `feature`，再校验 `render_*` 返回 `Err`，带 `repair` 字段时联动验证修复后可渲染）。
   - 离线脚本 `scripts/corpus/collect_llm_samples.py`（`--check` 离线校验与无 CI 依赖的 LLM 采样生成器）及 `scripts/corpus/README.md`。
2. **关键陷阱规避**：
   - **CI 特性矩阵兼容**：`.github/workflows/test.yml` 会跑 `--no-default-features`、`--features mermaid`、`--features png`、`--features image-encoder`、`--all-features`。未编译图语言的语料目录与需要 `c4`/`sources` 的样例自动按 `cfg!(feature = ...)` 门控（未启用语言显式断言返回 `feature_disabled` / `chart.feature_disabled`），在 `--all-features` 下全量强制 `>= 98%` 通过且 `skipped == 0`。
   - **GeoJSON 地图样例**：`map` / `lines` 正向 JSON 语料自带内联 `geo_json`，避免依赖全局已注册地图状态导致误报 `unknown_map`。
   - **规模与耗时**：496 对语料在 debug 模式下跑完 `--all-features --test corpus` 仅约 0.24 秒。

---

### 3.2 T5 (`R-37`)：确定性输入修复模式

1. **公开 API（`schema.rs` + `diagram_lang.rs` + `charts.rs` 重导出）**：
   - JSON 修复：
     - `RepairOptions { max_fixes: usize, repair_diagram_source: bool }`（`Default` 启用安全白名单全量项）
     - `AppliedFix { pub code: &'static str, pub path: Option<String>, pub line: Option<usize>, pub from: String, pub to: String, pub message: String }`
     - `RepairOutcome { pub value: serde_json::Value, pub applied_fixes: Vec<AppliedFix>, pub remaining: Vec<ValidationIssue> }`
     - `repair_chart_json`、`repair_chart_json_with_limits`、`repair_chart_json_with_options`
   - 图语言源文本修复：
     - `DiagramRepairOutcome { pub source: String, pub applied_fixes: Vec<AppliedFix>, pub remaining: Vec<DiagramIssue> }`
     - `repair_diagram`、`repair_diagram_with_limits`
2. **明确允许与禁止的确定性规则**：
   - **JSON 修复规则**：
     1. **键名唯一近似匹配**：仅当在当前层级（+ 根级 `BASE_FIELDS`/`ENVELOPE_FIELDS`）去掉重名后，`edit_distance <= 2` 的候选字段 **有且仅有 1 个**，且对象中尚不存在目标规范键、同一对象中也没有另一未知键映射到同一目标键时才重命名（解决现有 `suggest()` 取 `min_by_key` 会在 `"mix"` vs `"min"`/`"max"`、`"z"` vs `"x"`/`"y"` 发生平局误选的问题）；重命名后递归校验/修复其子值。
     2. **Hex 颜色补 `#`**：对 `Kind::Color` / `Kind::ColorArray` 中的 3/6 位（或 4/8 位）纯 ASCII 十六进制字符串补 `#`（如 `"ff0000"` -> `"#ff0000"`）；148 个 CSS 命名色中不存在 3/6 位全 hex 字符串，零歧义。
     3. **严格布尔/有限数值字符串强转与类型对齐**：对 `Kind::Bool` 转 `"true"`/`"false"`；对 `Number`/`Size`/`Uint`/`Count`/`Index`/`IntRange`/`NumberRange` 先按无 `.`/`e`/`E` 尝试整数（保证 `serde_json::Value::as_u64()` 对 `Uint`/`Count`/`Index` 成立），否则用 `f64::parse` + `.is_finite()`（严格拒绝 `"NaN"`、`"inf"`），且仅在强转后满足目标 `Kind` 范围约束时才落盘并记录 `AppliedFix`；对 `AnyOf`（尤其 `TABLE_CELL` 包含 `"97.32"`/`"true"`）和 `XValue`（日期字符串如 `"2025-01-01"`）采用 **probe-first**：若原值已通过合法性检查则绝不改写。
     4. **Enum 大小写规范化**：复用 `Kind::Enum(values)` 不区分大小写匹配回填规范拼写（例如 `"Left"` -> `"left"`、`tree.orient` `"lr"` -> `"LR"`）；并支持 `Kind::Theme` 字符串（`"Dark"` -> `"dark"`）及 `multi.child_charts[i].type`（`"Bar"` -> `"bar"`）。
     5. `multi` 递归修复：遍历 `child_charts[i]` 各自修复；当配置允许且图表为 8 种图语言图表时，对 `"source"` 字段联动调用 `repair_diagram`。
   - **图语言修复规则**：
     1. 按顺序执行：剥离前导 UTF-8 BOM `\u{feff}`（注意 `svgbob` 会把未剥离的 `\u{feff}` 当作网格字符）；
     2. 统一 `\r\n` / 孤立 `\r` 为 `\n`；
     3. 安全剥离最外层 Markdown 代码围栏（`` ``` `` / `~~~`，`>=3`）：仅当首非空行为开围栏（空 info tag 或匹配该语言及公认别名，如 WaveDrom 的 `json`/`json5`、Svgbob 的 `ascii`/`text`/`bob`）、末非空行为配对闭围栏，**且中间不存在任何闭围栏行**时才剥离（保护多段粘贴和 D2 `|md ... |` 内嵌围栏）；
     4. 修复后调用 `validate_diagram` 填写 `remaining`。
   - **严格禁止猜测**：结构缺块/括号不闭合、多候选平局、语义二义、语法未知关键字一律保留原文并交由 `remaining` 返回结构化错误码与提示。
3. **`tests/error_codes.rs` 静态扫描陷阱规避**：
   - `tests/error_codes.rs::all_source_emitted_error_codes_are_registered` 会静态扫描 `src/charts/` 中所有 `code: "<literal>"` 字面量。`AppliedFix` 构造必须使用辅助函数 `AppliedFix::new(fix_code, ...)`（或同步将修复码表管理策略与测试契约显式对齐），确保不触发误报且不破坏既有错误码契约。

---

## 4. Batch 3 详细设计（T6 / T7）

### 4.1 T6 (`R-39`)：`text_as_paths` 字体转曲自包含 SVG

1. **中央发射点发现**：
   - 全仓 `<text>` / `<tspan>` 仅通过 `src/charts/component.rs` 发射（`Text::write_svg_with_font`、`Text::write_svg_in_group_opts`、`Axis::write_svg_with_font`、`Legend::write_svg_with_font`），`sketch` 模式亦通过 `Text` 绘制。因此只需在 `ChartBase`、`Canvas` 与 `DiagramRenderOptions` 透传 `text_as_paths: bool`，即可零遗漏覆盖全 31 数据图、`MultiChart` 与 8 种图语言。
2. **Schema 与文档**：
   - 在 `BASE_FIELDS`、`TABLE_FIELDS`、`MERMAID_FIELDS`、`DIAGRAM_SOURCE_FIELDS`（长度数组更新）、`MULTI_FIELDS` 增加 `"text_as_paths": false` (`Kind::Bool`)；同步补齐 `docs/json.md` 与 `docs/json-zh.md` 对应参数表。
3. **`ttf-parser` 转曲与与 `resvg` (`usvg 0.50`) 亚像素对齐实现（`font.rs` + `component.rs` + `canvas.rs`）**：
   - **FontRegistry 多字重/斜体/回退索引**：在保持现有 `Measure` 接口结果不变前提下，扩展存储全部已注册字体的 `(families, is_italic, weight, width, Arc<FontFace>)` 列表，使 `bold` / `italic` 选择与 CJK/符号缺失字形回退（按注册顺序查找 `glyph_index(c).is_some()`）和 `resvg` 一致。
   - **Y 轴翻转与路径生成**：`ttf-parser` 字形坐标 `+Y` 向上，SVG `+Y` 向下；对 `scale = font_size / units_per_em`，`y_svg = baseline_y - gy * scale`，输出紧凑 `<path d="M...L...Q...C...Z"/>` 合并（每行/每统一样式合并成一个 `<path>`，避免 200+ `<path>` DOM 膨胀）。
   - **精确字距（禁止 `.ceil()` 累加）**：`Extent::push` 历史上有 `.ceil()`，但 `resvg`/`rustybuzz` 按无舍入 `glyph.advance * scale`（加 `kern` 对字距表）推进，且 `text-anchor="middle"/"end"` 亦按精确总宽偏移 `-0.5 * adv` / `-adv`。转曲必须使用精确浮点 advance。
   - **严格对齐 `usvg 0.50` `dominant-baseline` / `alignment-baseline` 偏移**：
     - `"auto" | "alphabetic" | "baseline" | None` -> `0.0`
     - `"central"` -> `0.5 * (ascent + descent)`
     - `"middle"` -> `0.5 * x_height`（无表时 `(ascent - descent) * 0.45 * 0.5`）
     - `"hanging"` -> `0.8 * ascent`；`"mathematical"` -> `0.5 * ascent`；`"before-edge"` -> `ascent`；`"after-edge" | "ideographic"` -> `descent`。
   - **属性/交互/无障碍兼容**：
     - 外层 `<g aria-label="...">` 保留原文并完整透传 `transform`（覆盖 `Axis` `translate(...) rotate(...)` 与 `WordCloud`/`OverlayText` `rotate(deg x y)`）与 `class`（保护 `.ct-trigger:hover + .ct-tip` 悬停提示）；
     - 多行 `\n` 逐行推进 `line_height` 并按行算 `text-anchor`；
     - `spans: Vec<TextSpan>` 先统计整行总宽再分段按 span 的 `bold`/`italic`/`color` 着色与描边推进；
     - `text_as_paths == true` 时，`Canvas::resolve_root_font` 返回 `None`，`Canvas::write_components_grouped` 与 `Axis` 禁止向 `<g>` 提升字体属性，仅保留共享 `fill`/`fill-opacity`。
4. **验收指标**：
   - 输出 SVG 无 `<text>` / `<tspan>`，可保留 `aria-label` 与 hover class；
   - 基于 `resvg` 的像素对比测试验证相同英文/数字/CJK 图表在 `text_as_paths: false` vs `true` 栅格化差异极小。

---

### 4.2 T7 (`R-41`)：`dark_theme` 自适应深浅 SVG

1. **接口与仅色域 Schema 约束**：
   - `BASE_FIELDS`、`TABLE_FIELDS`、`MERMAID_FIELDS`、`DIAGRAM_SOURCE_FIELDS`、`MULTI_FIELDS` 新增 `"dark_theme"`（`Kind::DarkTheme`，`string | object`）；`DiagramRenderOptions` 新增深色主题字段。
   - `DARK_THEME_OBJECT_FIELDS` 仅允许 `"extends"`（字符串主题名）与颜色/极性相关字段（`is_light`、`background_color`、`title_font_color`、`sub_title_font_color`、`legend_font_color`、`x_axis_stroke_color`、`x_axis_font_color`、`y_axis_stroke_color`、`y_axis_font_color`、`grid_stroke_color`、`series_colors`、`series_label_font_color`、`table_header_color`、`table_body_colors`、`table_border_color`）。在内联对象中传入 `font_size`、`margin`、`width`、`height` 等非颜色字段时直接返回结构化校验错误。
   - 若 `"dark_theme"` 传入已注册主题名字符串且其几何尺寸与浅色 PASS 不一致，双遍对齐比对检测后返回 `"dark_theme_incompatible"`（`src/charts/error.rs` 新增 `Error::DarkThemeIncompatible` 并在 `src/charts/error_codes.rs` 按字母序登记在 `d2_syntax` 与 `dbml_syntax` 之间）。
2. **双遍渲染 + 零依赖 XML DOM 类抽取（核心陷阱逐一规避）**：
   - 复用 `src/charts/compact.rs` 中的 XML `Element` 解析/序列化器：
     1. **禁用双遍期 Paint 分组**：`Canvas` 在双遍生成期关闭“颜色相等才合并 `<g>`”（以及 `compact_svg` 延迟到合并完成后再对最终自适应 SVG 跑一次），解决 `LIGHT_THEME`（`bg != table_header` 2 个节点）与 `DARK_THEME`（`bg == table_header` 被包裹成 `<g>`）树形不一致问题；同时统一 `SmoothLine`/`StraightLine` 符号包装。
     2. **透明颜色占位保留**：在双遍模式下对被透明短路的背景 `<rect>` 等关键元素发出 `fill="none"` / `stroke="none"` 占位或保持一致节点结构，避免一侧有节点一侧无节点。
     3. **`<linearGradient id="grad_...">` 归一化**：按出现位置对 `(light_grad_id, dark_grad_id)` 分配配对 ID（如 `g0`, `g1`），重写引用的 `fill="url(#gN)"`，并将 `<stop>` 的 `stop-color` / `stop-opacity` 提取为 CSS 类。
     4. **颜色 + 透明度耦合与 `<style>` 合并**：当任一侧带 `fill-opacity` / `stroke-opacity` / `stop-opacity` 时，规则必须成对输出颜色与透明度（无显式透明度侧补 `1`），并剥离内联 `fill`/`stroke` 属性；若图表已有 `<style>`（tooltip/动画），将自适应 `.cN{...}` 与 `@media (prefers-color-scheme:dark){...}` 合并进同一 `<style>`，并将元素的 `.cN` **追加**到现有 `class` 后而非覆盖。
     5. **`MultiChart` 根级执行双遍**：由于 SVG `<style>` 在整份文档作用域共享（不能在子 `<svg>` 中各自声明 `.c0`），`MultiChart` 必须在最外层分别以浅色主题与 `dark_theme` 渲染全图（子图屏蔽各自 `dark_theme` 触发），在根 `<svg>` 统一去重 CSS 类表。
3. **栅格导出兼容性**：
   - 经验证 `resvg` / `usvg 0.50.0`（`simplecss 0.2.2`）解析 `<style>` 时会整块跳过 `@media ... { ... }` 并应用顶层浅色规则，故自适应 SVG 直接传入 `svg_to_png()` / `svg_to_jpeg()` / `svg_to_webp()` / `svg_to_avif()` 仍稳健输出浅色主题栅格图。

---

## 5. 推进状态追踪

| 批次 | 任务 | 状态 | 核心验收门禁 |
|---|---|---|---|
| Batch 1 | `T2` (`R-42`) | 已完成 | `journey` + `requirementDiagram` 单测/SVG 快照/能力计数 `21/26` + `export_gallery.py` |
| Batch 1 | `T3` (`R-40`) | 已完成 | 全 31 数据图 + `MultiChart` + 8 图语言支持 `theme` 对象、`every_theme_key_changes_resolved_theme`、并发隔离 |
| Batch 1 | `T1` (`R-38`) | 已完成 | `docs/json*.md` 7 消歧块 + 40 选图指南、`ChartInfo` / `chart_disambiguation_rules` 程序化键校验、`make llms` |
| Batch 2 | `T4` (`R-36`) | 已完成 | `--all-features --test corpus` `100%`（`>= 98%` 门禁）+ CI 全 feature 矩阵通过 |
| Batch 2 | `T5` (`R-37`) | 已完成 | `repair_chart_json` + `repair_diagram` 全量规则单测 + `error_codes` 静态扫描通过 |
| Batch 3 | `T6` (`R-39`) | 已完成 | 无 `<text>` 标签、SVG 与 `resvg` PNG 视觉对比、hover/CJK/rotate 验证 |
| Batch 3 | `T7` (`R-41`) | 已完成 | `@media (prefers-color-scheme: dark)` 规则、非颜色键拦截、`dark_theme_incompatible`、`resvg` 浅色回退 |
