# `v2.7（托管）` 实施拆分计划（R-30–R-35）

> 本文档是 `charts-rs` 面向托管渲染 API（`api.charts.vicanso.dev`）与云端 MCP 的 `v2.7（托管）` 阶段**可执行实施方案**（参照 [mcp-plan.md](./mcp-plan.md) 与 [mermaid-beautify-plan.md](./mermaid-beautify-plan.md) 的颗粒度拆分，供后续人或模型按批次独立实施与提交）。
>
> - 制定日期：2026-12-15
> - 实施基线：`v2.6.1`
> - 实施状态：全部三批（Batch 1–3，`T1`–`T7`）均已完成。
> - 上位路线图：[roadmap.md](./roadmap.md#v27托管上线阻塞与资源边界)（`R-30`–`R-35`）
> - 领域术语：[CONTEXT.md](../CONTEXT.md#托管与资源)

## 目录

- [0. 背景、目标与全局红线](#0-背景目标与全局红线)
- [1. 分批策略与任务总览](#1-分批策略与任务总览)
- [2. 第一批（Batch 1）：契约底座、光栅防护与缓存指纹](#2-第一批batch-1契约底座光栅防护与缓存指纹)
  - [T1. 稳定错误码与 `feature` 标签注册表（R-34）](#t1-稳定错误码与-feature-标签注册表r-34)
  - [T2. `RasterOptions` 光栅像素上限与统一入口（R-32）](#t2-rasteroptions-光栅像素上限与统一入口r-32)
  - [T3. `render_fingerprint()` 渲染指纹（R-35）](#t3-render_fingerprint-渲染指纹r-35)
- [3. 第二批（Batch 2）：统一结构上限与工作量预算](#3-第二批batch-2统一结构上限与工作量预算)
  - [T4. `RenderLimits` 扩展、线程局部守卫与数据图 / `MultiChart` / `sources` 接入（R-30a）](#t4-renderlimits-扩展线程局部守卫与数据图--multichart--sources-接入r-30a)
  - [T5. 8 种图语言与共享 `diagram::*` 引擎结构上限接入（R-30b）](#t5-8-种图语言与共享-diagram-引擎结构上限接入r-30b)
  - [T6. 布局引擎确定性工作量预算（R-31）](#t6-布局引擎确定性工作量预算r-31)
- [4. 第三批（Batch 3）：Fuzz、顶格延迟基准与默认上限校准](#4-第三批batch-3fuzz顶格延迟基准与默认上限校准)
  - [T7. `cargo-fuzz`、顶格基准（单核 ≤100ms）与 CI 门禁（R-33）](#t7-cargo-fuzz顶格基准单核-100ms与-ci-门禁r-33)

---

## 0. 背景、目标与全局红线

当前 `v2.6.1` 已具备双档 JSON Schema、`ValidationIssue`、`DiagramIssue`、基础版 `RenderLimits`（仅限制字节体积、画布边长、JSON 数组点数和源码长度）与 `resvg` 光栅导出，但仍不足以安全支撑面向公网多租户的 `spawn_blocking` 渲染池：
1. 节点/边/嵌套深度上限散落在部分模块的硬编码常量中，Mermaid（`flowchart`/`class`/`state`/`er`）、PlantUML、D2、C4、DBML、`graph`、`sankey`、`tree`、`chord` 等尚无节点/边上限；
2. 仅有 `layout/sugiyama.rs` 对迭代次数做了局部自适应缩放，力导向、Sankey、词云、KDE 等引擎缺乏统一工作量预算；
3. `svg_to_*` 没有像素总量拦截（`8192×8192×4` 倍缩放约 4 GiB RGBA 内存）；
4. 错误码未形成全仓注册表与 semver 契约，也缺少稳定 `feature` 统计标签；
5. 缺少与运行时注册表（字体/主题/GeoJSON）联动的缓存指纹，以及 `cargo-fuzz` 与顶格耗时红线测试。

**每项任务必须遵守以下 5 条全局红线**：

1. **纯确定性**：渲染与布局路径严禁读取系统时钟（`Instant::now` 等）做超时中断或预算控制（仅 `tests/worst_case.rs` 与 `benches/` 测速断言读取时间）。同一输入 + 同一 `RenderLimits` / `RasterOptions` 必须产生逐字节一致的输出。
2. **公共 API 只增不改，旧入口绝不收紧**：
   - 不带 `limits` / `options` 的既有入口（`render_chart_from_json`、`render_chart_from_value`、`render_diagram`、`convert_source`、`convert_and_render_source`、`svg_to_rgba`、`svg_to_{png,jpeg,webp,avif}[_with_size]` 以及各 `XxxChart::from_json` / `.svg()`）保持签名与接受范围不变，继续使用原有硬编码常量作为 legacy 上限。
   - **禁止修改 `Error::Diagram`、`Error::Mermaid`、`Error::Dot` 等既有公开枚举变体的字段**（给公开枚举变体加字段属于 semver 破坏性变更）。
   - **禁止改变 `render_chart_from_json_with_limits` / `render_chart_from_value_with_limits` 超限时返回 `Error::Params` 的现有行为**（[tests/mcp_api.rs:959](../tests/mcp_api.rs#L959) 显式断言了 `matches!(err, Error::Params { .. })`）。
3. **`llms-full.txt` 单源同步**：[tests/mcp_api.rs:1230](../tests/mcp_api.rs#L1230) 强制检查 `llms-full.txt == llms.txt + docs/guide.md + docs/json.md`。凡修改这三份文件之一（如 T1、T5、T7 更新 `docs/guide.md`），提交前必须运行 `make llms`（见 [Makefile](../Makefile#L13-L18)）。
4. **`Cargo.toml` 打包排除（`exclude`）**：在首个落码任务 **T1** 中将 `"docs/hosted-v2.7-plan.md"` 加入 [Cargo.toml](../Cargo.toml#L15-L35) 的 `exclude`；在 **T7** 中将 `"fuzz/*"` 加入 `exclude`，防止计划文档和独立 fuzz 工程打进 crates.io 发布包。
5. **每个任务提交前的统一验收命令**（对齐 [AGENTS.md](../AGENTS.md) 与 [.github/workflows/test.yml](../.github/workflows/test.yml)）：
   ```bash
   cargo fmt --all && cargo fmt --all --check
   cargo clippy --all-features --all-targets --all -- --deny=warnings
   cargo clippy --no-default-features --all-targets --all -- --deny=warnings
   cargo clippy --features=png --all-targets --all -- --deny=warnings
   cargo test --all-features
   cargo test --no-default-features
   cargo test --features png
   RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features
   ```

---

## 1. 分批策略与任务总览

按照依赖拓扑与单次提交规模，将 `R-30`–`R-35` 拆分为 **3 批、共 7 个任务（T1–T7）**：

- **为什么把 R-34（T1）放在最前**：`R-30` / `R-31` / `R-32` 的超限诊断都需要填上 `"limit.max_*"` 类的 `feature` 标签并接受注册表校验，因此先把 `R-34` 落地为第一批底座，避免后续各引擎反复补字段和改测试。
- **为什么 T1、T2、T3 组成第一批（Batch 1）**：`T1`（错误码与 `feature` 标签）、`T2`（`RasterOptions` 像素上限）、`T3`（`render_fingerprint()`）三者修改的模块互不重叠（`error_codes.rs` / `schema.rs` / `diagram_lang.rs` vs `encoder.rs` / `error.rs` vs `font.rs` / `theme.rs` / `map_chart.rs`），无前置依赖，既可按 `T1 → T2 → T3` 顺次小步提交，也可并行开发。
- **为什么把 R-30 拆成 T4 与 T5，再接 T6（Batch 2）**：`R-30` 覆盖核心图表、`sources` 与全部 8 种图语言，若合在一个任务里 Diff 过大。拆成 **T4（`RenderLimits` + `limits.rs` 守卫 + 数据图 / `MultiChart` / `sources`）** 与 **T5（8 种图语言 + `diagram::*` 引擎）** 后每步边界清晰；随后 **T6（R-31 布局工作量预算）** 直接复用 T4 提供的 `limits.rs` 计数通道，完成全部可控计算封装。
- **为什么 R-33 放到最后做 T7（Batch 3）**：待所有上限与工作量预算接入后，再以 `benches/worst_case.rs` 与 `tests/worst_case.rs` 做单核 release 实测，据此反向校准 `RenderLimits::default()` 默认数值，同步配齐 `fuzz/` 工程与 CI 定时工作流，形成闭环。

| 任务 | 批次 | 路线图 | 内容 | 主要改动范围 | 工作量 | 依赖 | 状态 |
| :--- | :---: | :---: | :--- | :--- | :---: | :---: | :---: |
| [T1](#t1-稳定错误码与-feature-标签注册表r-34) | Batch 1 | R-34 | 稳定错误码与 `feature` 标签注册表 | `error_codes.rs`（新建）、`schema.rs`、`diagram_lang.rs`、图语言前端、`guide*.md` | M | — | 已完成 |
| [T2](#t2-rasteroptions-光栅像素上限与统一入口r-32) | Batch 1 | R-32 | `RasterOptions` 光栅像素上限与统一入口 | `encoder.rs`、`error.rs`、`charts.rs`、`tests/raster.rs` | S | — | 已完成 |
| [T3](#t3-render_fingerprint-渲染指纹r-35) | Batch 1 | R-35 | `render_fingerprint()` 渲染指纹 | `fingerprint.rs`（新建）、`font.rs`、`theme.rs`、`map_chart.rs` | S | — | 已完成 |
| [T4](#t4-renderlimits-扩展线程局部守卫与数据图--multichart--sources-接入r-30a) | Batch 2 | R-30 | `RenderLimits` 扩展 + 守卫 + 数据图 / `MultiChart` / `sources` | `limits.rs`（新建）、`schema.rs`、`base.rs`、数据图、`sources/` | M | T1 | 已完成 |
| [T5](#t5-8-种图语言与共享-diagram-引擎结构上限接入r-30b) | Batch 2 | R-30 | 8 种图语言 + `diagram::*` 结构上限 + `validate_diagram_with_limits` | `diagram_lang.rs`、8 个图语言前端、`diagram/*`、`guide*.md` | M–L | T1, T4 | 已完成 |
| [T6](#t6-布局引擎确定性工作量预算r-31) | Batch 2 | R-31 | 10 个布局 / 核密度引擎工作量预算 | `limits.rs`、`layout/{sugiyama,force}.rs`、`sankey`/`graph`/`word_cloud`/`chord`/KDE/`diagram/{block,architecture}`/`svgbob` | M–L | T4, T5 | 已完成 |
| [T7](#t7-cargo-fuzz顶格基准单核-100ms与-ci-门禁r-33) | Batch 3 | R-33 | `cargo-fuzz` + 顶格基准（≤100ms）+ CI 门禁 + 默认上限校准 | `fuzz/`、`benches/worst_case.rs`、`tests/worst_case.rs`、`.github/workflows/` | M | T1–T6 | 已完成 |

---

## 2. 第一批（Batch 1）：契约底座、光栅防护与缓存指纹

> 本批次三个任务是 `v2.7（托管）` 的第一批实施内容，彼此独立，建议优先合入主干后再启动 Batch 2。

### T1. 稳定错误码与 `feature` 标签注册表（R-34）

#### 目标与现状
- [ValidationIssue](../src/charts/schema.rs#L963)（`#[non_exhaustive]`）与 [DiagramIssue](../src/charts/diagram_lang.rs#L149)（`#[non_exhaustive]`）当前只有 `code: &'static str`，缺少标识具体不支持构造的 `feature` 标签。
- [Error::Diagram](../src/charts/error.rs#L104) 当前公开字段为 `language`、`line`、`code`、`message`、`suggestion`，**本任务不修改公开枚举变体字段**（已记录至 [roadmap.md](./roadmap.md#五待定池backlog) `v3.0` 待办）。

#### 具体改动
1. **打包配置清理（[Cargo.toml](../Cargo.toml#L15-L35)）**：在 `exclude` 中补充 `"docs/hosted-v2.7-plan.md"`。
2. **扩展 Issue 结构体**：
   - 在 [src/charts/schema.rs](../src/charts/schema.rs#L963) 的 `ValidationIssue` 与 [src/charts/diagram_lang.rs](../src/charts/diagram_lang.rs#L149) 的 `DiagramIssue` 各新增字段：
     ```rust
     /// Stable machine-readable construct or limit tag (e.g. `"mermaid.journey"`,
     /// `"plantuml.legacy_activity"`, `"limit.max_nodes"`), when applicable.
     #[serde(skip_serializing_if = "Option::is_none")]
     pub feature: Option<&'static str>,
     ```
   - 同步补齐所有构造 `ValidationIssue`（`schema.rs`）与 `DiagramIssue`（`diagram_lang.rs`、`plantuml/mod.rs`、`plantuml/preprocess.rs` 等）的字面量初始化。
3. **新增注册表模块 `src/charts/error_codes.rs`**（在 [src/charts.rs](../src/charts.rs) 声明并在 [src/lib.rs](../src/lib.rs) 通过 `pub use charts::*;` 暴露）：
   - 结构体均标注 `#[non_exhaustive]` 并实现 `Clone, Copy, Debug, PartialEq, Eq, serde::Serialize`：
     ```rust
     #[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
     #[non_exhaustive]
     pub struct CodeInfo {
         pub code: &'static str,
         pub category: &'static str,
         pub description: &'static str,
         #[serde(skip_serializing_if = "Option::is_none")]
         pub retired_in: Option<&'static str>,
     }

     #[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
     #[non_exhaustive]
     pub struct FeatureTagInfo {
         pub tag: &'static str,
         pub domain: &'static str,
         pub description: &'static str,
         #[serde(skip_serializing_if = "Option::is_none")]
         pub retired_in: Option<&'static str>,
     }

     pub fn error_codes() -> &'static [CodeInfo] { ... }
     pub fn feature_tags() -> &'static [FeatureTagInfo] { ... }
     ```
   - 两个切片按 `code` / `tag` **字典序排列**，且与编译开启的 feature 无关（即使禁用某 feature，注册表仍包含全量契约条目）。
4. **完整登记现有 74 个错误码**（已逐文件核实全仓字面量，实现时全量入表）：
   - `Error::code()` 顶层码（11 个）：`dot`、`font_not_found`、`image_encode`、`image_raw`、`image_size`、`io`、`json`、`mermaid`、`params`、`parse_font`、`svg_parse`。
   - `schema.rs` 校验码（17 个）：`c4_syntax`、`d2_syntax`、`dbml_syntax`、`dot_syntax`、`invalid_color`、`invalid_enum`、`invalid_type`、`limit_exceeded`、`mermaid_syntax`、`missing_required`、`out_of_range`、`plantuml_syntax`、`svgbob_syntax`、`unknown_field`、`unknown_map`、`unknown_theme`、`wavedrom_syntax`（其中 `invalid_color`/`invalid_type`/`limit_exceeded`/`unknown_field` 与图语言共用）。
   - `diagram_lang.rs` 调度码（4 个）：`feature_disabled`、`invalid_option`、`language_mismatch`、`syntax_error`。
   - 图语言与 `sources` 专用码（42 个）：`ambiguous_diagram`、`duplicate_id`、`empty_diagram`、`empty_input`、`grid_too_large`、`ignored_skinparam`、`invalid_bitfield`、`invalid_cargo_metadata`、`invalid_character`、`invalid_config`、`invalid_constraint`、`invalid_data`、`invalid_dimensions`、`invalid_direction`、`invalid_edge`、`invalid_group`、`invalid_openapi`、`invalid_package_lock`、`invalid_root`、`invalid_schema`、`invalid_shape`、`invalid_style`、`invalid_wave_token`、`legacy_activity_unsupported`、`missing_diagram_body`、`nesting_limit`、`no_definitions`、`no_outline_items`、`no_packages`、`no_schemas`、`no_tables`、`unbalanced_brace`、`undefined_node`、`unknown_edge`、`unknown_element`、`unrenderable_grid`、`unsafe_import`、`unsafe_include`、`unsupported_preprocessor`、`unsupported_skin`、`unsupported_syntax`、`yaml_unsupported`。
5. **首批 `feature` 标签清单（`<domain>.<construct>`，全小写 `snake_case` 静态字符串）**：
   - **资源上限域 `limit.*`**（预注册全套供 T1/T2/T4/T5/T6 使用）：`limit.max_json_bytes`、`limit.max_canvas_side`、`limit.max_data_points`、`limit.max_source_bytes`、`limit.max_nodes`、`limit.max_edges`、`limit.max_nesting_depth`、`limit.max_layout_work`、`limit.max_svg_bytes`、`limit.max_pixels`。T1 先给 [schema.rs:3393-3514](../src/charts/schema.rs#L3393-L3514) 现有的 `check_canvas_sides` / `check_source_limit` / `max_data_points` 以及 [diagram_lang.rs:557](../src/charts/diagram_lang.rs#L557) 的源码字节超限加上对应 `feature`。
   - **图表调度域 `chart.*`**：`chart.unknown_type`（用于 `multi.child_charts[i].type` 非法类型；顶层 `validate_chart_json` 未知类型维持返回 `Err(Error::Params)` 不变）、`chart.feature_disabled`（请求未启用的图语言类型）。
   - **Mermaid 子集外构造 `mermaid.*`**：`mermaid.journey`、`mermaid.requirement_diagram`、`mermaid.zenuml`、`mermaid.c4_disabled`（`c4` feature 未开启时请求 `C4Context` 等）。
   - **PlantUML 子集外构造 `plantuml.*`**（核对 [src/charts/plantuml/preprocess.rs](../src/charts/plantuml/preprocess.rs#L910-L985) 与 [L1260-L1320](../src/charts/plantuml/preprocess.rs#L1260-L1320) 全部分支）：`plantuml.legacy_activity`、`plantuml.timing`、`plantuml.salt`、`plantuml.archimate`、`plantuml.nwdiag`、`plantuml.ebnf_regex`、`plantuml.json_yaml`、`plantuml.ditaa_dot`（以及预处理中拒绝的其他 `@start*` 图种）、`plantuml.preprocessor_define`、`plantuml.unsafe_include`、`plantuml.ignored_skinparam`。
   - **D2 子集外构造 `d2.*`**（核对 [src/charts/d2/parser.rs](../src/charts/d2/parser.rs)）：`d2.unsafe_import`、`d2.vars`、`d2.layers`、`d2.scenarios`、`d2.steps`、`d2.unsupported_shape`、`d2.unsupported_style`、`d2.unsupported_constraint`。
   - **C4 子集外构造 `c4.*`**（核对 `src/charts/c4/*`）：`c4.unsafe_include`、`c4.unsupported_view`、`c4.unsupported_syntax`。
   - **DBML / WaveDrom / DOT / svgbob `.*`**：`dbml.unsupported_syntax`、`wavedrom.unsupported_skin`、`wavedrom.unsupported_syntax`、`dot.unsupported_syntax`、`svgbob.grid_too_large`。
   - **源格式 `sources` 子集外构造**：`open_api.yaml_input`、`sql_ddl.unsupported_syntax`、`graphql_sdl.unsupported_syntax`、`protobuf.unsupported_syntax`。
   - **动态名称处理规则**：遇到未知形状名/关键字名时，将用户输入的动态文本放进 `message` / `expected`，`feature` 标签本身始终保持静态字面量（如 `"d2.unsupported_shape"`），保证聚合统计基数有界。
6. **不破 `Error::Diagram` 签名的内部传递方案**：
   - 在图语言前端内部错误结构体或校验返回结构中携带 `feature: Option<&'static str>`，并为尚未返回 `Vec<DiagramIssue>` 的图语言提供 `pub(crate) fn *_validate_issues(source: &str) -> Vec<DiagramIssue>`（`plantuml` 已有 `plantuml_validate_with_warnings` 返回 `DiagramValidation`，可直接扩展其填充 `feature`）。
   - [validate_diagram](../src/charts/diagram_lang.rs#L458) 与 [validate_chart_json](../src/charts/schema.rs#L2898)（经由 `push_diagram_validation_issue` 路径）直接消费内部 `*_validate_issues` 保留 `feature`；公开的 `*_validate` 与 `render_*` 返回 `Error` 时忽略内部 `feature`，从而保持所有公开 `Error` 变体字段零变化。
7. **文档与 `llms-full.txt` 同步**：
   - 在 [docs/guide.md](./guide.md) 与 [docs/guide-zh.md](./guide-zh.md) 新增“Error Codes & Feature Tags / 错误码与 feature 标签”一节，说明 semver 规则（新增 `code`/`tag` 属 minor；删除或改名属 major；不支持语法在后续版本支持后在注册表保留条目并填入 `retired_in`，永不删除），并用紧凑表格列出全部错误码与 `feature` 标签。
   - 运行 `make llms` 更新 `llms-full.txt`。

#### 验收清单
- 新增测试（`tests/mcp_api.rs` 或专门的 `tests/error_codes.rs`）：
  1. `error_codes()` 与 `feature_tags()` 无重复键、严格按字典序排列、全部 `tag` 满足 `<domain>.<name>` 小写 `snake_case` 规范。
  2. 解析 [docs/guide.md](./guide.md) 文档中的错误码与标签表格，断言与 `error_codes()` / `feature_tags()` 集合完全相等。
  3. 扫描 `src/charts/**/*.rs` 发出的稳定错误码（或对每个图语言运行代表性负例）：验证 `journey`、`requirementDiagram`、`zenuml`、PlantUML 旧活动图、`!define`、`skinparam` 忽略、D2 `layers` / `@import`、`multi.child_charts[0].type` 非法、超限 `width` 在 `validate_*` 中均携带预期 `code` 与 `feature` 标签，且所有 `code` / `feature` 均已登记。
- 跑通第 0 节全部统一验收命令（含 `tests/mcp_api.rs` 中的 `llms-full.txt` 同步检查）。

---

### T2. `RasterOptions` 光栅像素上限与统一入口（R-32）

#### 目标与现状
- [src/charts/encoder.rs](../src/charts/encoder.rs#L214) 当前仅有 `svg_to_rgba(svg, width, height)` 与 `svg_to_{png,jpeg,webp,avif}[_with_size]`，直接将推导出的 `(out_w, out_h)` 传给 `tiny_skia::Pixmap::new`，8192² × 4 倍缩放会瞬时申请 ~4 GiB 内存。
- **关键 feature 门控检查**：`charts-rs-web` 仅启用了 `charts-rs` 的 `raster` feature（未启用 `png`/`image-encoder`，自己在外部调用 `svg_to_rgba` 后做量化与编码）。因此 **`RasterOptions`、`svg_to_rgba_with` 与新的 `Error::LimitExceeded` 必须全部门控在 `#[cfg(feature = "raster")]` 下**，不可错误绑到 `image-encoder` 或 `png`。

#### 具体改动
1. **新增错误变体（[src/charts/error.rs](../src/charts/error.rs#L59)）**：
   - 在 `#[cfg(feature = "raster")]` 块内为 `Error`（已标注 `#[non_exhaustive]`）增加：
     ```rust
     /// A rasterization resource limit (such as [`RasterOptions::max_pixels`](crate::RasterOptions::max_pixels)) was exceeded.
     #[cfg(feature = "raster")]
     LimitExceeded {
         /// Name of the exceeded limit (e.g. `"max_pixels"`).
         limit: &'static str,
         /// Human-readable description of the violation.
         message: String,
     },
     ```
   - `fmt::Display` 输出 `write!(f, "Limit exceeded ({limit}): {message}")`；`Error::code()` 返回 `"limit_exceeded"`。
   - **注意**：不要改动 [schema.rs](../src/charts/schema.rs#L3540-L3584) 中 JSON/数值 `RenderLimits` 返回 `Error::Params` 的现有行为。
2. **新增 `RasterOptions` 与 `*_with` 入口（[src/charts/encoder.rs](../src/charts/encoder.rs)，在 [src/charts.rs](../src/charts.rs) 与 [src/lib.rs](../src/lib.rs) 重导出）**：
   ```rust
   /// Default maximum output pixel count enforced by [`RasterOptions::default`] (16M pixels, e.g. 4096×4096).
   #[cfg(feature = "raster")]
   #[cfg_attr(docsrs, doc(cfg(feature = "raster")))]
   pub const DEFAULT_MAX_RASTER_PIXELS: u64 = 16_777_216;

   #[cfg(feature = "raster")]
   #[cfg_attr(docsrs, doc(cfg(feature = "raster")))]
   #[derive(Clone, Debug, PartialEq)]
   #[non_exhaustive]
   pub struct RasterOptions {
       /// Multiplicative HiDPI scale factor applied after resolving `width`/`height` (default: `1.0`, valid: `(0.0, 4.0]`).
       pub scale: f32,
       /// Optional base output width in pixels before `scale`.
       pub width: Option<u32>,
       /// Optional base output height in pixels before `scale`.
       pub height: Option<u32>,
       /// Maximum allowed output pixel count `out_width * out_height` (default: `16_777_216`).
       pub max_pixels: u64,
       /// Optional background color painted before rendering the SVG onto the pixmap.
       pub background: Option<super::Color>,
   }
   ```
   - 新增公开函数（各自随对应 feature 门控并加 `#[cfg_attr(docsrs, doc(cfg(...)))]`）：
     - `#[cfg(feature = "raster")] pub fn svg_to_rgba_with(svg: &str, options: &RasterOptions) -> Result<(u32, u32, Vec<u8>)>`
     - `#[cfg(feature = "png")] pub fn svg_to_png_with(svg: &str, options: &RasterOptions) -> Result<Vec<u8>>`
     - `#[cfg(feature = "jpeg")] pub fn svg_to_jpeg_with(svg: &str, options: &RasterOptions) -> Result<Vec<u8>>`
     - `#[cfg(feature = "webp")] pub fn svg_to_webp_with(svg: &str, options: &RasterOptions) -> Result<Vec<u8>>`
     - `#[cfg(feature = "avif")] pub fn svg_to_avif_with(svg: &str, options: &RasterOptions) -> Result<Vec<u8>>`
3. **尺寸计算、分配前拦截与背景填充逻辑**：
   1. **先校验 `scale`**：要求 `options.scale.is_finite() && options.scale > 0.0 && options.scale <= 4.0`，否则返回 `Error::Params { message: ... }`。
   2. **先校验显式 0 尺寸**：若 `options.width == Some(0)` 或 `options.height == Some(0)`，直接返回 `Error::Size`。
   3. **解析 SVG 并推算基准尺寸**：沿用 [render_to_pixmap](../src/charts/encoder.rs#L68-L95) 的规则，先按 `(options.width, options.height)` 与 SVG 固有尺寸 `(svg_w, svg_h)` 计算 `(base_w, base_h, base_sx, base_sy)`。
   4. **应用 `scale`**：若 `(options.scale - 1.0).abs() <= f32::EPSILON`，保持 `(base_w, base_h, base_sx, base_sy)` 精确不变；否则使用 `f64` 避免大整数精度丢失：`out_w = (f64::from(base_w) * f64::from(options.scale)).round() as u32`、`out_h = (f64::from(base_h) * f64::from(options.scale)).round() as u32`、`sx = base_sx * options.scale`、`sy = base_sy * options.scale`。若 `out_w == 0 || out_h == 0` 返回 `Error::Size`。
   5. **分配内存之前执行像素上限检查**：计算 `let pixels = u64::from(out_w).checked_mul(u64::from(out_h));`；若为 `None` 或 `pixels > Some(options.max_pixels)`，**在调用 `tiny_skia::Pixmap::new` 之前**直接返回 `Error::LimitExceeded { limit: "max_pixels", message: ... }`。
   6. **分配并填充背景**：创建 `Pixmap::new(out_w, out_h)` 后，若 `let Some(bg) = options.background` 且 `bg.a > 0`，调用 `pixmap.fill(tiny_skia::Color::from_rgba8(bg.r, bg.g, bg.b, bg.a))`（`from_rgba8` 已按预乘 alpha 处理，可与后续 `demultiply_rgba_in_place` 正确抵消），再执行 `resvg::render`。
4. **旧入口兼容**：`svg_to_rgba` 与 `svg_to_*[_with_size]` 保持签名不变，内部构造 `RasterOptions { width, height, max_pixels: u64::MAX, ..RasterOptions::default() }` 转发至 `*_with`，确保既有调用方不被新默认像素上限意外拒绝。

#### 验收清单
- 在 [src/charts/encoder.rs](../src/charts/encoder.rs) 与 [tests/raster.rs](../tests/raster.rs) 补充测试：
  - 超大 SVG（如 `8192×8192`）配合 `scale: 4.0` 在默认 `RasterOptions` 下立即返回 `Err(Error::LimitExceeded { limit: "max_pixels", .. })` 且 `err.code() == "limit_exceeded"`（无 OOM / 大缓冲分配）；
  - `max_pixels` 自定义边界：`out_w * out_h == max_pixels` 通过，`+ 1` 像素失败；
  - 非法 `scale`（`0.0`、`-1.0`、`4.01`、`f32::NAN`、`f32::INFINITY`）返回 `Error::Params`；
  - `scale: 2.0` 与 `width: Some(300)` + `scale: 2.0` 输出尺寸精确为基准尺寸的 2 倍且保持纵横比；
  - 透明背景 SVG 传入 `background: Some(Color::from((255, 0, 0)))` 时采样边角像素为纯红 `(255, 0, 0, 255)`；
  - `--features raster`（无编码器）与 `--features png`（单编码器）下均编译通过。
- 跑通第 0 节全部统一验收命令。

---

### T3. `render_fingerprint()` 渲染指纹（R-35）

#### 目标与现状
- `charts-rs-web` 当前只依赖 `CARGO_PKG_VERSION` 与自身 `cache::bump_runtime_epoch()` 生成请求缓存键（[src/charts/markdown.rs:468](../src/charts/markdown.rs#L468) 也仅用了 crate 版本）。需要库原生导出统一指纹，把库版本以及动态注册的字体、主题、GeoJSON 地图变化全部纳入确定性摘要。
- 经核查：
  - 字体注册表 [src/charts/font.rs:465](../src/charts/font.rs#L465) **已有** `static FONT_GENERATION: AtomicU64` 与 `font_data_hash(bytes)`（[L553](../src/charts/font.rs#L553)）；
  - 主题注册表 [src/charts/theme.rs:1126](../src/charts/theme.rs#L1126) 的 `Theme` 已派生 `Serialize`，`add_theme`（[L1142](../src/charts/theme.rs#L1142)）暂无递增版本号；
  - GeoJSON 注册表 [src/charts/map_chart.rs:193](../src/charts/map_chart.rs#L193) 的 `register_geo_json`（[L203](../src/charts/map_chart.rs#L203)）暂无递增版本号与预计算哈希。

#### 具体改动
1. **稳定 64-bit 哈希原语**：在新建模块 `src/charts/fingerprint.rs` 中实现确定性 FNV-1a / splitmix64 混合哈希工具（**严禁使用 `std::collections::hash_map::RandomState` 或 `DefaultHasher`**；所有整数先转 `to_le_bytes()`，确保跨平台、跨进程确定性）。
2. **字体注册表摘要（[src/charts/font.rs](../src/charts/font.rs)）**：
   - 在 `FontFace`（[font.rs:38](../src/charts/font.rs#L38)）增加 `data_hash: u64` 字段，在 `FontFace::new` 中保存由 `font_data_hash(&data)` 算好的结果（全局唯一一次，热路径不再重算几 MB 字体文件）。
   - 暴露 `pub(crate) fn font_registry_digest() -> (u64, u64)`：读取 `FONT_GENERATION` 与 `global_fonts()` 快照，收集 `(family_name, face.index, face.data_hash)` 并按 `(family_name, face.index)` 排序后混入 64-bit 摘要，返回 `(generation, digest)`。
   - **注意**：`global_fonts()` 初始化本身是惰性的（首次读取内置 `Roboto` 字体），在 `font_registry_digest()` 中直接调用 `global_fonts()` 可确保内置字体与后注册字体均纳入哈希。
3. **主题注册表摘要（[src/charts/theme.rs](../src/charts/theme.rs)）**：
   - 新增 `static THEME_GENERATION: AtomicU64 = AtomicU64::new(0);`，在 `add_theme`（[theme.rs:1142](../src/charts/theme.rs#L1142)）完成 `THEME_MAP.rcu(...)` 后执行 `THEME_GENERATION.fetch_add(1, Ordering::Release)`。
   - 暴露 `pub(crate) fn theme_registry_digest() -> (u64, u64)`：读取 `THEME_GENERATION` 与 `THEME_MAP.load()`，按键名字典序排序后依次写入 `name` 与 `serde_json::to_vec(theme)`（覆盖所有内置主题与自定义主题），返回 `(generation, digest)`。
4. **GeoJSON 地图注册表摘要（[src/charts/map_chart.rs](../src/charts/map_chart.rs)）**：
   - 新增 `static GEO_JSON_GENERATION: AtomicU64 = AtomicU64::new(0);`。
   - 将 `GEO_JSON_MAP` 的值类型从 `Arc<serde_json::Value>` 改为内部结构 `RegisteredMap { data: Arc<serde_json::Value>, hash: u64 }`（不改动 `get_geo_json` 对外返回 `Option<Arc<serde_json::Value>>` 的逻辑）。在 `register_geo_json`（[map_chart.rs:203](../src/charts/map_chart.rs#L203)）注册时通过 `serde_json::to_vec(&geo_json)` 计算一次 64-bit 哈希，并在 `GEO_JSON_MAP.rcu(...)` 后递增 `GEO_JSON_GENERATION`。
   - 暴露 `pub(crate) fn geo_registry_digest() -> (u64, u64)`：读取 `GEO_JSON_GENERATION` 与 `GEO_JSON_MAP.load()`，按地图名称字典序混入 `(name, entry.hash)`，返回 `(generation, digest)`。
5. **公开 API 与缓存快路径（`src/charts/fingerprint.rs`，在 `src/charts.rs` / `src/lib.rs` 导出）**：
   - `pub fn render_fingerprint() -> String`
   - 格式：`<CARGO_PKG_VERSION>-<16位小写hex>`（例如 `"2.6.1-3a7f9c12e04b81d5"`）。
   - 使用 `OnceLock<ArcSwap<CachedFingerprint>>` 缓存 `(font_gen, theme_gen, geo_gen, value: String)`；每次调用先读取三组 epoch（快路径下只有字体和主题会查一次原子变量，无注册变更时不序列化主题、不遍历 HashMap）。
   - 再次确认：**不向任何渲染产出的 SVG 字符串注入指纹或版本号**。

#### 验收清单
- 单元测试 + 集成测试（`tests/mcp_api.rs` 或 `tests/robustness.rs`）：
  - `render_fingerprint()` 前缀等于 `env!("CARGO_PKG_VERSION")`，`-` 后缀恰为 16 个 `[0-9a-f]` 字符；
  - 未注册新资源时连续多次调用返回值完全相同；
  - 使用测试专属唯一名称（如 `"__fp_test_..."`）调用 `add_theme` 新增主题、再次同键名覆盖不同颜色、调用 `register_geo_json` 注册地图、注册新字体（可复用 `tests/font.rs` 中的测试字体）后，每次调用 `render_fingerprint()` 均产出不同指纹。
- 跑通第 0 节全部统一验收命令。

---

## 3. 第二批（Batch 2）：统一结构上限与工作量预算

### T4. `RenderLimits` 扩展、线程局部守卫与数据图 / `MultiChart` / `sources` 接入（R-30a）

#### 目标与现状
- [RenderLimits](../src/charts/schema.rs#L3310) 目前只包含 `max_json_bytes`、`max_canvas_side`、`max_data_points` 与 9 个 `*source` 字段。
- 现有受限数据图入口仅在 JSON 解析前做静态扫描（`check_limits`），一旦解析进入核心图内部，缺少统一节点数/边数/树深度/SVG 输出字节数限制；`sources` 中已有常量（`MAX_CARGO_PACKAGES` 等）未受 `RenderLimits` 控制。
- **关键兼容陷阱**：[render_diagram](../src/charts/diagram_lang.rs#L535-L541) 目前直接转发给了 `render_diagram_with_limits(..., &RenderLimits::default())`。由于 DOT 的 legacy 上限是 `4_000` 节点 / `16_000` 边，大于本任务为默认 `RenderLimits` 设定的 `2_000` 节点 / `8_000` 边，**必须在 T4 把 `render_diagram` 与 `render_diagram_with_limits` 拆开**，否则默认旧入口会在收编 DOT 上限后发生收紧回归。

#### 具体改动
1. **扩展 `RenderLimits`（[src/charts/schema.rs:3310](../src/charts/schema.rs#L3310)）**：
   - 新增 5 个字段（`Default` 初值先按如下建议设置，并在 T7 实测后最终校准）：
     - `pub max_nodes: usize`（初值：`2_000`）
     - `pub max_edges: usize`（初值：`8_000`）
     - `pub max_nesting_depth: usize`（初值：`64`）
     - `pub max_layout_work: u64`（初值：`2_000_000`）
     - `pub max_svg_bytes: usize`（初值：`16 * 1024 * 1024`，即 `16 MiB`）
2. **新增内部守卫模块 `src/charts/limits.rs`（全部 `pub(crate)`，不对外暴露）**：
   - 在 `thread_local!` 中维护 `Option<ActiveLimits>`，其中包含 `limits: RenderLimits`、累计计数器 `nodes: usize`、`edges: usize`、`work: u64` 与重入深度 `guard_depth: usize`。
   - 提供可重入 RAII 守卫 `LimitsGuard::enter(limits: &RenderLimits)`：
     - 外层首次进入时初始化 `ActiveLimits`；
     - 内层重入时（例如 `MultiChart` 渲染多个子图，或 `convert_and_render_source_with_limits` 先转译再渲染）只递增 `guard_depth`，**共享外层的 `limits` 与累计节点/边/工作量计数**；
     - `Drop` 时递减 `guard_depth`，归零时清空 `thread_local!`，确保早退 `Err` 或 panic 展开不会污染同一线程池的下一个 `spawn_blocking` 任务。
   - 提供 crate 内部查询与扣费函数：
     - `is_active() -> bool`、`active_limits() -> Option<RenderLimits>`
     - `effective_max_nodes(legacy: usize) -> usize`（守卫激活返回 `limits.max_nodes`，否则返回 `legacy`）
     - `effective_max_edges(legacy: usize) -> usize`、`effective_max_nesting(legacy: usize) -> usize`
     - `charge_nodes(count: usize) -> Result<()>`、`charge_edges(count: usize) -> Result<()>`、`check_nesting(depth: usize) -> Result<()>`（超限时产出统一格式错误信息，附带 `limit.max_*`）
     - `charge_work(units: u64) -> bool`（T6 使用，未激活守卫时恒返 `true`）
     - `check_svg_bytes(svg: &str) -> Result<()>`（守卫激活且 `svg.len() > limits.max_svg_bytes` 时报错）
3. **入口接线与旧 API 隔离**：
   - `schema.rs`：`validate_chart_json_with_limits`、`render_chart_from_json_with_limits`、`render_chart_from_value_with_limits` 安装 `LimitsGuard::enter(limits)`；另外在 `count_data_points` 与 `collect_object` 递归处增加深度参数，当守卫激活时受 `limits.max_nesting_depth` 约束（超限归入 `"limit_exceeded"` + `"limit.max_nesting_depth"`），防止极端深嵌套 JSON 爆栈。`render_*_with_limits` 在返回 `svg` 前检查 `svg.len() <= limits.max_svg_bytes`。
   - `diagram_lang.rs`：抽取内部 `render_diagram_inner(language, source, options, limits: Option<&RenderLimits>)`：`render_diagram` 传入 `None`（保留原有的 `64 KiB` 源码与 `8192` 画布防呆检查或既有行为，但不安装 `LimitsGuard`），`render_diagram_with_limits` 传入 `Some(limits)`、安装 `LimitsGuard` 并校验 `max_svg_bytes`。同步更新 `render_diagram` 的文档注释。
   - `sources/mod.rs`（在 `charts.rs` / `lib.rs` 导出，受 `#[cfg(feature = "sources")]` 门控）：新增 `pub fn convert_source_with_limits(format: SourceFormat, input: &str, limits: &RenderLimits) -> Result<ConvertedDiagram>`（入口校验字节上限并安装 `LimitsGuard`）及 `pub fn convert_and_render_source_with_limits(...)`。
4. **核心数据图与 `sources` 接入**：
   - **收编已有资源常量**（守卫激活时受 `RenderLimits` 控制，未激活时沿用原常量）：
     - [base.rs:427](../src/charts/base.rs#L427) `MAX_STACK_LENGTH`（`1_000_000` → 受限于 `max_data_points`）；
     - [histogram_chart.rs:25](../src/charts/histogram_chart.rs#L25) `MAX_BINS`（`1000` → 守卫下 `effective_max_nodes(1000).min(1000)` 或 `max_nodes`）；
     - [word_cloud_chart.rs:33](../src/charts/word_cloud_chart.rs#L33) `MAX_WORDS`（`300` → 守卫下 `limits.max_nodes.min(300)` 或由 `max_nodes` 控制并截断/报错，需与 `tests/` 现有单测对齐并在注释说明）；
     - [scatter_chart.rs:62](../src/charts/scatter_chart.rs#L62) `MAX_CONTOUR_GRID`（`128`）；
     - `sources/` 全部 10 个转译器：`cargo_metadata.rs`（`MAX_CARGO_PACKAGES = 3_500` → `max_nodes`）、`package_lock.rs`（`MAX_NPM_NODES = 3_500` → `max_nodes`）、`go_mod_graph.rs`（`MAX_GO_NODES = 3_500` → `max_nodes` + 边数 `max_edges`）、`json_mindmap.rs`（`MAX_NODES = 160`、`MAX_DEPTH = 8`）、`markdown_outline.rs`（`MAX_OUTLINE_NODES = 400` + 层级深度 `max_nesting_depth`），以及为 `sql_ddl`、`openapi`、`json_schema`、`graphql_sdl`、`protobuf` 补齐表/类/消息节点数（`max_nodes`）、关系/字段边数（`max_edges`）与嵌套深度（`max_nesting_depth`）。
   - **补齐此前无上限的核心图**：`graph_chart.rs`（节点 `max_nodes`、边 `max_edges`）、`sankey_chart.rs`（节点 `max_nodes`、流 `max_edges`）、`chord_chart.rs`（节点 `max_nodes`、弦 `max_edges`）、`tree_chart.rs` / `treemap_chart.rs` / `sunburst_chart.rs`（递归树总节点数 `max_nodes` 与最大树深度 `max_nesting_depth`）。
   - **保持不变的语义/质量常量**（明确不收进 `RenderLimits`）：`scatter_chart.rs`（`MAX_REGRESSION_ORDER = 6`、`MAX_MARGINAL_BINS = 40`、`MAX_CONTOUR_LEVELS = 8`）、`mermaid/kanban.rs`（`MAX_LINES = 6`）、`dbml/render.rs`（`MAX_LEN = 96`）、`util.rs`（`MAX_AXIS_PRECISION = 20`）、`map_chart.rs`（`MERCATOR_LIMIT = 85.0`）、`bullet_chart.rs`（`MAX_BAND = 40.0`）、`font.rs`（`GLYPH_CACHE_LIMIT`、`MEASURE_CACHE_LIMIT`）、`sources/json_mindmap.rs`（`MAX_CHILDREN = 32`、`MAX_LABEL_CHARS = 64`）、`sources/markdown_outline.rs`（`MAX_NODE_LABEL_CHARS = 72`）。

#### 验收清单
- 新增测试（`tests/mcp_api.rs` 与 `tests/sources.rs`）：
  - `MultiChart` 中 3 个 `graph` / `sankey` 子图各自合法但合计超过 `max_nodes` 时被拦截报错；
  - `max_svg_bytes` 设小后拦截 `render_chart_from_value_with_limits` 输出；
  - 深层嵌套 `tree` / `sunburst` JSON 触发 `limit_exceeded`（`limit.max_nesting_depth`）且不爆栈；
  - `sources` 下 `sql_ddl` / `open_api` / `cargo_metadata` 等通过 `convert_source_with_limits` 在超节点/超边/超深度时返回 `code == "limit_exceeded"`；
  - 既有不带 `_with_limits` API 与全部快照测试零变化。
- 跑通第 0 节全部统一验收命令。

---

### T5. 8 种图语言与共享 `diagram::*` 引擎结构上限接入（R-30b）

#### 目标与现状
- 在 T4 建立的 `LimitsGuard` 基础上，将 `max_nodes`、`max_edges`、`max_nesting_depth` 与 `max_svg_bytes` 接入全部 8 种图语言前端及 `src/charts/diagram/` 共享引擎，并补齐受限校验入口。

#### 具体改动
1. **新增公开校验入口（[src/charts/diagram_lang.rs](../src/charts/diagram_lang.rs)，并在 `src/charts.rs` / `src/lib.rs` 重导出）**：
   - `pub fn validate_diagram_with_limits(language: DiagramLanguage, source: &str, limits: &RenderLimits) -> DiagramValidation`
   - 流程：检查启用状态与 `limits.max_diagram_source`（超限产 `DiagramIssue { code: "limit_exceeded", feature: Some("limit.max_source_bytes"), ... }`）→ 安装 `LimitsGuard::enter(limits)` → 调用内部 `*_validate_issues`；解析中任何节点/边/嵌套超限直接映射为带源码 `line` 与 `feature: Some("limit.max_*")` 的 `DiagramIssue`。
   - 同步让 [schema.rs](../src/charts/schema.rs#L3519) 的 `validate_chart_json_with_limits` 在校验 `"mermaid"`、`"dot"` 等类型及其 `multi` 子图时同样处于 `LimitsGuard` 作用域内。
2. **8 种图语言映射与埋点细则**：
   - **DOT（`dot/parser.rs`）**：`MAX_DOT_NODES (4_000)` → `effective_max_nodes(4_000)`；`MAX_DOT_EDGES (16_000)` → `effective_max_edges(16_000)`；`MAX_SUBGRAPH_DEPTH (64)` → `effective_max_nesting(64)`。
   - **Mermaid（`mermaid/*` + `diagram/*`）**：
     - `flowchart`、`state`、`class`、`er`、`block`、`architecture`：节点数 → `max_nodes`；边/关系数 → `max_edges`；嵌套 `subgraph` / 复合状态 / 复合 `block` / `group` 层级 → `max_nesting_depth`。
     - `sequence`：参与者数 → `max_nodes`；消息+激活/备注数 → `max_edges`；嵌套 `alt`/`loop`/`par`/`opt`/`critical`/`break`/`rect` 块深度 → `max_nesting_depth`。
     - `mindmap`：总节点数 → `max_nodes`；最大缩进深度 → `max_nesting_depth`。
     - `git_graph`：`MAX_COMMITS (2_000)` → `effective_max_nodes(2_000)`；`kanban`：列+卡片总数 → `max_nodes`；`packet`：保留协议位宽上限 `MAX_BITS = 65_536`，字段块数 → `max_nodes`；`quadrant` 及各数据图适配器（`pie`/`gantt`/`sankey`/`xychart`/`radar`/`treemap`/`timeline`）同步计入 `max_nodes`。
   - **PlantUML（`plantuml/*`）**：在前端解析器（`sequence`/`class`/`activity`/`state`/`component`/`mindmap`/`gantt`）中直接计入 `charge_nodes` / `charge_edges` / `check_nesting`（含 `package`/`namespace`/组合状态/活动图嵌套 `if`-`fork`），确保带准确源码行号提前报错，无需等到 `diagram::*` 阶段。
   - **DBML（`dbml/parser.rs`）**：`Table` + `Enum` + `TableGroup` 数 → `max_nodes`；列数 + `Ref` 关系数 → `max_edges`。
   - **C4（`c4/*` + `diagram/c4.rs`）**：`Person`/`System`/`Container`/`Component`/Boundary 元素总数 → `max_nodes`；`Rel` 关系数 → `max_edges`；Boundary 嵌套深度 → `max_nesting_depth`。
   - **D2（`d2/parser.rs`）**：节点与容器总数 → `max_nodes`；边数 → `max_edges`；容器花括号/点分路径嵌套深度 → `max_nesting_depth`。
   - **WaveDrom（`wavedrom/json5.rs`, `wavedrom/parser.rs`）**：JSON5 嵌套深度 `MAX_NESTING_DEPTH (64)` → `effective_max_nesting(64)`；信号通道 + 位域字段数 → `max_nodes`；时序边箭头 `edge` → `max_edges`；保留格式物理边界 `MAX_WAVE_CYCLES = 2048`、`MAX_BITFIELD_BITS = 4096`，且总采样单元格 `lanes * cycles <= limits.max_nodes.saturating_mul(16)`。
   - **svgbob（`svgbob/grid.rs`）**：守卫激活时要求字符栅格总单元 `rows * cols <= limits.max_nodes.saturating_mul(40)`（默认 `2000 × 40 = 80_000`，与现有 `MAX_CELLS` 一致，且缩小 `max_nodes` 时联动生效），识别出的盒子/图形与连线数计入 `max_nodes` / `max_edges`。
3. **补充 `RenderLimits` 文档**：在 [docs/guide.md](./guide.md) 与 [docs/guide-zh.md](./guide-zh.md) 新增“Resource Limits / 资源上限”说明表，列出 `RenderLimits` 字段在每种图语言上的具体映射关系，运行 `make llms`。

#### 验收清单
- 在 [tests/diagram_lang.rs](../tests/diagram_lang.rs)（与各语言集成测试）中为 **8 种图语言逐一补全** `max_nodes`、`max_edges`、`max_nesting_depth`（适用语言）“恰好合规 vs +1 超限”用例，验证 `validate_diagram_with_limits` 返回 `code == "limit_exceeded"` 与对应的 `feature` 标签（`"limit.max_nodes"` / `"limit.max_edges"` / `"limit.max_nesting_depth"`）。
- 验证旧入口 `render_diagram(DiagramLanguage::Dot, ...)` 渲染 `2_500` 个节点的 DOT 图仍然成功（证明未收紧旧 API），而 `render_diagram_with_limits(..., &RenderLimits::default())` 按 `max_nodes = 2_000` 拦截。
- 跑通第 0 节全部统一验收命令。

---

### T6. 布局引擎确定性工作量预算（R-31）

#### 目标与现状
- 当前仅 [src/charts/layout/sugiyama.rs:1844](../src/charts/layout/sugiyama.rs#L1844) 按图规模调整 sweep/transpose 轮次，力导向、Sankey、词云螺旋碰撞、弦图、KDE 等均无统一计算步数上限。
- 需通过纯整数步数计数器 `limits::charge_work(units)` 控制最坏情况计算时间，且**绝不读时钟**。

#### 具体改动
在所有 10 处布局 / 密度计算模块接入 `charge_work(units)`，严格按**两类策略**执行：

1. **优化型迭代循环与放不下即止型放置（耗尽预算后确定性地提前停止，继续以当前结果完成渲染，绝不报错）**：
   - [src/charts/layout/sugiyama.rs](../src/charts/layout/sugiyama.rs)（交叉最小化 `sweep` / `transpose` 内层及坐标分配循环）：每轮或每次相邻节点对比较调用 `charge_work`；返回 `false` 时立即 `break` 出剩余迭代，使用当前层序进入坐标生成与正交边路由。
   - [src/charts/layout/force.rs](../src/charts/layout/force.rs)（`layout_points` L122/L151、`layout_boxes` L343/L361）与 [src/charts/graph_chart.rs](../src/charts/graph_chart.rs)（L349）：每轮迭代按实际计算点对数或单元格扫数扣减；预算耗尽立即退出迭代循环。
   - [src/charts/sankey_chart.rs](../src/charts/sankey_chart.rs)（L450 `RELAX_ITERATIONS` 松弛循环与 L815 `sweep`）：每轮按节点+连线数扣减；耗尽即停止松弛并直接排版出图。
   - [src/charts/diagram/block.rs](../src/charts/diagram/block.rs)（L1599 网格搜索）与 [src/charts/diagram/architecture.rs](../src/charts/diagram/architecture.rs)（L376 路由搜索）：寻路或通道展开步数耗尽时，确定性退化为简单 L/Z 形正交折线直连，不报错。
   - [src/charts/word_cloud_chart.rs](../src/charts/word_cloud_chart.rs)（L791 `0..1800` 螺旋尝试 × 碰撞框检测）：每次矩形碰撞测试扣减；预算耗尽后停止继续排布后续低频词，保留已排布词正常出图。
2. **构造型工作（超限无法产出合理半成品，直接中止并返回 `limit_exceeded` + `feature: "limit.max_layout_work"`）**：
   - [src/charts/chord_chart.rs](../src/charts/chord_chart.rs)：弦/弧构造步数累计；
   - [src/charts/svgbob/grid.rs](../src/charts/svgbob/grid.rs)：单元格扫描与线段合并步数累计；
   - [src/charts/scatter_chart.rs](../src/charts/scatter_chart.rs)（高斯 KDE `density_grid`）与 [src/charts/box_plot_chart.rs](../src/charts/box_plot_chart.rs) / [src/charts/kde.rs](../src/charts/kde.rs)（一维 `violin` KDE）：在进入双层样本×网格循环之前，预先计算工作量 `samples * grid_cells` 并调用 `charge_work`，超限立即返回 `limit_exceeded` 错误。

#### 验收清单
- 为优化型引擎（`sugiyama` / Mermaid flowchart、`force` / `graph`、`sankey`、`word_cloud`、`block`、`architecture`）各自构造一个 `max_layout_work = 500` 的测试用例：
  - 断言 `render_*_with_limits` 返回 `Ok(svg)`，不含 `NaN`/`inf`；
  - 连续运行两次，断言两次返回的 SVG 字符串**逐字节完全一致**。
- 为构造型引擎（如高样本 `scatter` 开启 `density_contour`、`box_plot` 开启 `violin`、大图 `chord`）构造小 `max_layout_work` 负例测试：断言快速返回 `limit_exceeded` 且 `validate_*` 中带有 `feature: Some("limit.max_layout_work")`。
- 跑通第 0 节全部统一验收命令。

---

## 4. 第三批（Batch 3）：Fuzz、顶格延迟基准与默认上限校准

### T7. `cargo-fuzz`、顶格基准（单核 ≤100ms）与 CI 门禁（R-33）

#### 目标与现状
- 仓库现有 [benches/bench.rs](../benches/bench.rs) 仅测试中等规模典型图表；尚无 `fuzz/` 工程、顶格耗时红线测试以及 CI 定时 fuzz 工作流。

#### 具体改动
1. **顶格 Criterion 基准 `benches/worst_case.rs`**：
   - 在 [Cargo.toml](../Cargo.toml) 注册 `[[bench]] name = "worst_case" harness = false`。
   - 构造贴近默认 `RenderLimits::default()` 上限的确定性顶格输入生成器，至少覆盖：
     - 核心重型图表：`bar`、`line`、`scatter`（含 KDE 与回归）、`box_plot`（`violin` 模式）、`word_cloud`、`sankey`、`graph`、`table`（含 sparkline）、`multi`（网格组合）；
     - 全部 8 种图语言：`mermaid`（含大型 `flowchart` 与 `sequence`）、`dot`、`dbml`、`wavedrom`（`signal` + `reg`）、`svgbob`、`plantuml`、`c4`、`d2`；
     - 重型 `sources`：`cargo_metadata`、`package_lock`、`sql_ddl`。
2. **Release 延迟红线集成测试 `tests/worst_case.rs`**：
   - 所有用例标 `#[ignore]`，通过 `CHARTS_RS_PERF_FACTOR=2.0 cargo test --release --all-features --test worst_case -- --ignored` 运行。
   - 读取 `CHARTS_RS_PERF_FACTOR`（未设置默认 `1.0`，非法值报错），对每个顶格输入执行 `render_*_with_limits` / `convert_source_with_limits`（统一在 `RenderLimits::default()` 下），断言：
     - 耗时 `<= Duration::from_secs_f64(0.100 * factor)`（单核本地基准 ≤ 100ms）；
     - 若产出 SVG，校验无 `NaN`/`inf` 且 `svg.len() <= limits.max_svg_bytes`。
3. **默认 `RenderLimits` 实测校准定稿**：
   - 在本机单核 release 构建下跑完 `benches/worst_case.rs` 与 `tests/worst_case.rs`，微调 [src/charts/schema.rs](../src/charts/schema.rs) 中的 `RenderLimits::default()` 默认值（如 `max_nodes`、`max_edges`、`max_layout_work`），确保最慢的顶格用例在单核本地稳定处于 `40–80ms`（留出充足安全余量守住 100ms 红线），并将最终数值回填同步到 [docs/guide.md](./guide.md)、[docs/guide-zh.md](./guide-zh.md)（运行 `make llms`）与 [docs/roadmap.md](./roadmap.md)。
4. **独立 `fuzz/` 工程（`cargo-fuzz`）**：
   - 新建 `fuzz/Cargo.toml`，包含空 `[workspace]` 表使根工作区忽略它，并在根 [Cargo.toml](../Cargo.toml) 的 `exclude` 加入 `"fuzz/*"`。
   - 在 `fuzz/fuzz_targets/` 建立 **19 个 fuzz target**：
     - `chart_json.rs`：取首字节映射到 `list_chart_types()` 选中图种，剩余字节按 UTF-8 传给 `validate_chart_json_with_limits`（若合法 JSON）与 `render_chart_from_json_with_limits(..., &RenderLimits::default())`；
     - 8 个图语言 target（`mermaid`、`dot`、`dbml`、`wavedrom`、`svgbob`、`plantuml`、`c4`、`d2`）：调用 `validate_diagram_with_limits` 与 `render_diagram_with_limits(..., &RenderLimits::default())`；
     - 10 个 `sources` target（`source_sql_ddl`、`source_markdown_outline`、`source_json`、`source_open_api`、`source_json_schema`、`source_graphql_sdl`、`source_protobuf`、`source_cargo_metadata`、`source_go_mod_graph`、`source_package_lock`）：调用 `convert_source_with_limits(..., &RenderLimits::default())`。
   - 断言不变量：任意输入零 panic、零栈溢出。
5. **CI 工作流配置**：
   - 更新 [.github/workflows/test.yml](../.github/workflows/test.yml)：新增 `worst-case` job（`ubuntu-latest`、`stable` toolchain），执行 `CHARTS_RS_PERF_FACTOR=2.0 cargo test --release --all-features --test worst_case -- --ignored`。
   - 新建 `.github/workflows/fuzz.yml`：配置定时 `schedule`（如每周日 UTC 02:00）与 `workflow_dispatch`，使用 nightly 工具链 + `cargo-fuzz` 对每个 target 运行 `-max_total_time=60 -timeout=5`（不阻塞普通 PR）。

#### 验收清单
- 本地 release 执行 `cargo test --release --all-features --test worst_case -- --ignored` 全部用例 ≤ 100ms 通过；
- 若本地已安装 nightly 与 `cargo-fuzz`，对每个 fuzz target 冒烟运行（如 `cargo +nightly fuzz run mermaid -- -max_total_time=10`）无 panic/崩溃；
- 跑通第 0 节全部统一验收命令（包括验证 `cargo test --all` 不会因 `fuzz/` 目录失败）。
