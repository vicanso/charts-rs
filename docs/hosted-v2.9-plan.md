# charts-rs v2.9（托管）实施分批计划（R-43–R-48）

> - **来源依据**：[docs/roadmap.md](./roadmap.md)「v2.9（托管）：图表广度与输出补齐（R-43–R-48）」
> - **前置基线**：已完成 v2.7（R-30–R-35）与 v2.8（R-36–R-42，提交 `b3346c5`），当前内置 31 种核心数据图 + `MultiChart` + 8 种图语言（启用全部 feature 后共 40 种图表/图语言类型名称）、统一 `RenderLimits`、请求级内联 `theme`、`dark_theme` 自适应浅深 SVG、`text_as_paths` 字体转曲与 496 对 LLM 回归语料。
> - **目标读者**：负责按批推进 v2.9 的人类开发者与 AI 编程助手。所有代码风格、Schema 单源化与测试要求须遵守 [AGENTS.md](../AGENTS.md) 与 [docs/roadmap.md](./roadmap.md) 的完成定义。

---

## 0. 全局红线与先决核查（所有批次均须遵守）

1. **`R-47`（`pdf` feature / `svg_to_pdf`）明确延后**：经核查 `Cargo.lock` 与 crates.io `svg2pdf 0.13.0` 清单，`svg2pdf 0.13.0` 仍锁定 `usvg = "0.45"`、`resvg = "0.45"`、`fontdb = "0.23"`，而本仓库已锁定 `resvg 0.50.0`、`usvg 0.50.0` 与 `fontdb 0.24.0`。按 [roadmap.md](./roadmap.md) 约束，严禁在依赖树中同时引入两套不兼容版本的 `usvg`；`R-47` 待上游生态对齐 `resvg 0.50` 后再行单独规划，v2.9 聚焦 `R-43`–`R-46` 与 `R-48`。（注：后续 `R-47` 已在 `e113189` 中改用 `krilla` + `krilla-svg` 落地，暂时通过 `krilla_usvg` 与 `resvg 0.50` 并存，待上游 `krilla-svg` 升级对齐 `usvg 0.50` 后再合并收敛。）
2. **零新增依赖**：保持 `Cargo.toml` 依赖零增量，全部布局、几何、解析与渲染均为纯 Rust 实现。
3. **JSON 键向后兼容**：严格遵守 `AGENTS.md`「JSON keys never change with the Rust structs」原则。新增字段必须提供默认向后兼容值；既有图表的默认 SVG 快照与布局行为必须保持逐字节一致（`Box`/`Violin`/`Sunburst` 默认输出不变）。
4. **双遍渲染 / `RenderLimits` / 特性矩阵防线**：
   - 支持 `dark_theme` 的图表须保证浅色 Pass 与深色 Pass 输出 1:1 同构的 SVG 元素树；边框/阴影不得在双遍模式被省略，透明背景占位结构保持一致。
   - `RenderLimits` 在单次渲染请求（含 `from_json` + `canvas()`）内**不得双重扣减**预算；`MultiChart` 测量 pre-pass 期间通过 `with_measurement_pass` 自动回滚，构造期预检在 `check_child_structural_limits` 镜像校验。
   - `tests/error_codes.rs::all_source_emitted_error_codes_are_registered` 会静态扫描 `src/charts/` 中的 `code: "<lit>"`，仅使用已在 `error_codes.rs` 注册的错误码（如 `out_of_range`、`params`、`limit_exceeded`）及 `feature` 标签，或同步更新注册表与 `docs/guide.md`。
5. **文档与 Schema 单源同步**：所有新增配置键必须按字母序/对应表结构同步更新 `src/charts/schema.rs`、`docs/json.md`、`docs/json-zh.md`，并通过 `make llms` 更新 `llms-full.txt`，以及通过 `scripts/export_gallery.py --rebuild --check` 同步 `asset/gallery.html`。

---

## 1. 里程碑拆批总览

v2.9 按**独立单图增强 -> 新增核心图表类型 -> 全图库横切交互/动效补齐**分为 3 个批次：

| 批次 | 任务编号 | 对应需求 | 交付目标 | 预计工作量 | 状态 |
|---|---|---|---|---|---|
| **Batch 1** | `T1` + `T2` | `R-44`、`R-45` | `BoxPlotChart` 岭线图变体（`ridgeline`）；`SunburstChart` 冰柱/火焰图布局（`icicle`）与原生 `folded` 栈文本输入 | 1–2 天 | 已完成 |
| **Batch 2** | `T3` | `R-43` | 新增独立核心图 `VennChart`（`"venn"`，1–3 集合面积比例分布，>3 集合报错提示切换 `table`/`heatmap`，全仓库 15+ 计数/注册表同步 31->32 / 32->33 / 40->41） | 1.5–2 天 | 已完成 |
| **Batch 3** | `T4` + `T5` | `R-46`、`R-48` | `tooltip_show` 补齐 5 类数据图与 8 种图语言（节点与带标签边 `<title>`）；`animation` 纯 CSS 关键帧动效补齐、静态末帧等距（含 `LineChart` `pathLength` 修复）与 `prefers-reduced-motion` | 2 天 | 已完成 |
| **单独落地** | — | `R-47` | `svg_to_pdf*` + `PdfOptions`（`krilla` + `krilla-svg` 落地（`e113189`），待上游对齐 `usvg 0.50` 后收敛 `krilla_usvg`） | — | 已完成 |

---

## 2. Batch 1 详细设计（T1 / T2）

### 2.1 `T1` (`R-44`)：`BoxPlotChart` 岭线图变体（`"ridgeline"`）

1. **枚举与字段扩展（`src/charts/common.rs` + `src/charts/box_plot_chart.rs`）**：
   - `BoxPlotStyle`（`common.rs`）新增变体 `Ridgeline`。
   - `BoxPlotChart` 新增公开字段 `pub ridgeline_overlap: f32`（`Default` 默认值 `0.5`，自定义 `Default` 实现；`fill_default()` 对 `0.0..=1.0` 以外或非有限值保守裁剪并保留解析值）。
   - `from_json` 识别 `"box_style": "ridgeline"`（大小写不敏感）及 `"ridgeline_overlap"`；`SCHEMA` 中 `BOX_PLOT_FIELDS` 更新 `box_style` 枚举为 `&["box", "violin", "ridgeline"]` 并增加 `f("ridgeline_overlap", Kind::NumberRange(0.0, 1.0))`（`>1.0` 或 `<0.0` 直接返回 `out_of_range` 校验错误）。
2. **岭线图横轴坐标系与平滑山脊渲染（`render_ridgeline`）**：
   - 保持 `box_style == BoxPlotStyle::Box` 的快速路径与 `box_style == BoxPlotStyle::Violin` 路径**完全不变**，零破坏既有快照。
   - **坐标系**：模仿 `HorizontalBarChart` 语义，左侧 Y 轴为垂直分布的分类行（`series.name`，按输入顺序自上而下均匀分配 `row_height = plot_height / n`，`Axis` 放在 `Position::Left`）；底部 X 轴为升序连续数值刻度（复用 `get_axis_values(..., false)` 与主背景垂直 `Grid`）。
   - **KDE 密度复用与预算**：复用 `prepare_series(&scale)` 与 `kde::density_1d(&scaled_sorted, (s_min, s_max), steps, bw_override)`。所有非空系列样本在同一全局数值域 `[s_min, s_max]`（支持线性与对数缩放；对数轴仅保留正值样本，全局外扩少许带宽边距避免峰顶在边缘被截断）上计算单侧平滑 KDE 曲线。`check_child_structural_limits` 中 `"box_plot"` 需对 `box_style == "ridgeline"` 且使用 `box_series` 时同样计量 1D KDE 计算预算 `max_layout_work`。
   - **视觉与遮挡排序（Painter's Order）**：
     - 设 `overlap = self.ridgeline_overlap.clamp(0.0, 1.0)`，峰高系数 `peak_height = row_height * (0.85 + overlap * 1.15)`（`overlap = 0.0` 时峰高小于行高、互不遮挡；`overlap = 0.5` 时自然交叠约一半行距；`overlap = 1.0` 时可达约 2× 行高强烈叠山效）。
     - **自上而下绘制（Row 0 -> Row N-1）**：下方山脊的半透明/实色填充面片（alpha = `204` / 0.80，描边采用实体主题色）覆盖上方山脊底脚，呈现标准 Joyplot 景深层次；在基线处铺一条细水平基线与光滑闭合填充 `Polygon`（配合 `box_series` 的五数摘要边界平缓收尾，零方差/单值系列退化为以样本为中心的高斯窄峰，全空/全 `NIL` 系列绘制空基线不崩溃）。
     - 若 `inner_box_show == true`，在每行中位数 `q2` 位置从基线向上至对应密度高度绘制一条垂直中位线（便于对齐比较分布中位点）。
     - 支持 `tooltip_show`：每行山脊交互锚点（或闭合山脊多边形）挂载 `.ct-trigger` + `<title>`（`"{name}: median {q2} (min {min}, max {max})"`）并紧随 `.ct-tip` 与 `TOOLTIP_STYLE`；原生兼容 `sketch`、`text_as_paths`、`dark_theme`（通过 `to_dark_pass`）及 10 套内置主题。

---

### 2.2 `T2` (`R-45`)：`SunburstChart` 冰柱图 / 火焰图变体与 `folded` 栈输入

1. **枚举、字段与 `SunburstData::total` 兼容（`common.rs` + `sunburst_chart.rs`）**：
   - 新增两个 `#[non_exhaustive]` 公开枚举并从 `src/charts.rs` 顶层重导出：
     - `pub enum SunburstLayout { #[default] Sunburst, Icicle }`
     - `pub enum IcicleOrient { #[default] TopDown, BottomUp }`
   - `SunburstChart` 新增公开字段：`pub layout: SunburstLayout`、`pub icicle_orient: IcicleOrient`、`pub folded: Option<String>`、`pub min_frame_width: f32`（自定义 `Default` 使 `min_frame_width = 0.5`，与 `Sunburst` 极坐标默认快照零差异）。
   - **向后兼容 `SunburstData`**：保持 `SunburstData` 原有 4 个公开字段不变（不破坏 `mermaid/adapters/treemap.rs` 等结构体字面量初始化），更新 `SunburstData::total()` 为 `self.value.max(0.0) + self.children.iter().map(|c| c.total()).sum::<f32>()`：
     - 传统 `series_data` 中父节点通常 `value == 0.0`，计算结果 100% 不变；
     - 火焰图 `folded` 栈允许同一父帧既有自身自采样（self time）又有子调用栈，`b`'s `total = self_time + children_total`，使父帧在冰柱/火焰图中显示对应自采样「高台（plateau）」。
2. **原生 `folded` 栈解析器与 `RenderLimits`**：
   - `parse_folded_stacks(input: &str) -> canvas::Result<(Vec<SunburstData>, usize, usize)>`：
     - 剥离 `\r`、跳过空行及 `#` 注释行；每行按 `rsplit_once(char::is_whitespace)` 提取尾随有限正整数/正浮点数样本数（支持 C++ 符号帧名中含空格或括号的场景，如 `std::vector<int>::push_back(int const&) 42`）；
     - 帧路径按 `;` 拆分并跳过空帧段（拒绝全空帧路径与非有限/非正计数，返回清晰 `Error::Params` 报错）；
     - 使用有序 `BTreeMap` 按前缀路径合并相同调用帧，使**同层兄弟节点天然按字母序排列**（符合标准火焰图规范）；
     - **零双重计费**：解析过程中先校验活动 `RenderLimits` 的行/节点/深度硬上限但不消费 `LimitsGuard::charge_nodes`，统一在 `SunburstChart::canvas()` 结尾前或渲染入口执行一次 `charge_nodes(line_count.max(merged_nodes))?`，并在 `schema.rs` `check_child_structural_limits` 对 `"folded"` 执行同样静态统计；
     - 帧着色：按函数帧名做确定性 **64 位 FNV-1a 哈希**映射到当前主题 `self.series.colors` 调色板（严禁使用受随机种子影响的 `DefaultHasher`），使相同函数在不同深度保持一致的确定性色彩并自动适配 10 套主题与 `dark_theme` 双遍 CSS 抽取；保留 `flatten_alpha` / `lighten` 层级细微明度区分但保证对比度可读。
   - **互斥约束**：同时提供非空 `series_data` 与 `folded`（`!series_data.is_empty() && folded.is_some()`）时，`validate_chart_json_inner`（含根图与 `multi` 子图）与 `SunburstChart::from_json` 均返回 `"params"` 结构化校验错误。
3. **矩形 `icicle` / `bottom_up` 火焰图渲染与文本截断防线**：
   - 在 `SunburstChart::canvas()` 中根据 `self.layout` 分派：
     - `SunburstLayout::Sunburst`：保留既有极坐标弧渲染路径；
     - `SunburstLayout::Icicle`：计算内容矩形域 `content`（支持 `margin`、`title`、`sub_title`、全为空时 `render_empty_text`），最大树深度 `depth` 均分或按 `level_thickness` 加权分配每层高度 `row_h`，`TopDown` 从 `top` 向下推进、`BottomUp` 从 `bottom` 向上堆叠（标准火焰图自底向上生长）；
     - 宽度过滤：仅绘制 `rw >= self.min_frame_width.max(0.0)` 的矩形帧；
     - **文本裁剪守卫**：仅当 `rw >= label_font_size + 8.0` 且 `row_h >= label_font_size + 2.0` 时才调用 `font::text_ellipsis`，且结果必须 `!truncated.is_empty() && truncated != "…"` 才发射 `<text>`，避免窄帧出现孤立省略号字符；文本颜色按帧填充色亮度自动选择深/浅可读前景色；
     - **边框 / 动画 / 提示**：每帧边框使用显式实色或可感知描边（在 `in_dual_pass_mode()` 保留结构对齐），支持 `self.animation`（`.sunburst-fade` + `stagger_delay_ms`）与 `self.tooltip.show`（`.ct-trigger` + `<title>"{name}: {value} ({pct})"` + 紧邻 `.ct-tip`），天然适配 `sketch` 与 `text_as_paths`。
4. **Schema 陷阱规避（`src/charts/schema.rs`）**：
   - `SUNBURST_FIELDS` 新增 `folded`、`icicle_orient`、`layout`、`min_frame_width`（`0.0..=10_000.0`），并加入 `essential_paths("sunburst")`；
   - `tests::samples()` 增加 `("sunburst", "folded") => json!(["main;work 10"]),` 使 `every_key_changes_the_chart` 顺利探测并验证 `folded` 解析对状态的有效变更。

---

## 3. Batch 2 详细设计（T3 / R-43）

### 3.1 `T3` (`R-43`)：新增独立核心图 `VennChart`（`"venn"`）

1. **数据结构与 API 设计（`src/charts/venn_chart.rs`）**：
   - 公开数据项 `VennData`（`pub sets: Vec<String>`, `pub value: f32`, `pub label: Option<String>`, `pub color: Option<Color>`），兼容 `venn.js` 风格输入 `{"data": [{"sets": ["A"], "value": 30}, {"sets": ["A", "B"], "value": 8}]}`。
   - 公开图表结构体 `VennChart`（内嵌 `pub base: ChartBase` + `Deref`/`DerefMut`，包含 `pub data: Vec<VennData>`、`pub proportional: bool`（默认 `true`）等，以及 `new`、`new_with_theme`、`from_json`、`canvas`、`svg`、`to_dark_pass`）。
   - **集合数边界校验（1–3 集合）**：统计全部 `data[i].sets` 中去重后的集合名称；若超过 **3 个不同集合**，在 `validate_chart_json_inner`（根图及 `multi` 子图）与 `VennChart::from_json` / `canvas` 返回 `code: "out_of_range"`（已在 `error_codes.rs` 注册）并附带 `suggestion: "use \`table\` or \`heatmap\` to compare intersections across 4 or more sets"`；空集元素或非法负值亦给出明确 `ValidationIssue`。
2. **几何求解与交集标注（`1–3` 集合纯 Rust 求解）**：
   - **1 集合**：单一居中圆，半径随绘图区缩放。
   - **2 集合**：若 `proportional == true`，按 `radius_i ∝ sqrt(size_i)` 与二分法数值求解两圆心距 `d`，使圆形交叠面积（双弓形面积公式）精确等于 `|A ∩ B|`（对全包含 `|A ∩ B| == min(|A|,|B|)` 或完全相离 `|A ∩ B| == 0` 特殊收敛）；`proportional == false` 时使用均衡经典等径对称布局。
   - **3 集合**：以三对两两精确圆距为初值，在有界固定步数内跑确定性梯度下降 / 坐标松弛损失函数优化三圆中心，同时在 `RenderLimits` 下通过 `limits::charge_work` 守护循环步数，并通过中心采样栅格选取每个非空交集子区域（最多 `7` 个连通区域：`A`, `B`, `C`, `A∩B`, `A∩C`, `B∩C`, `A∩B∩C`）的最深内点（pole of inaccessibility 网格采样）作为区域数值/标签锚点，确保三圆交叠区文字清晰可读且不重叠。
   - 使用半透明填充 + 主题边框圆 + 图例（可选），兼容 `tooltip_show`（每个集合圆/区域支持 `.ct-trigger` + `<title>` + `.ct-tip`）、`sketch`、`text_as_paths`、`dark_theme` 及全 10 套主题。
3. **全仓库 15 处计数与注册表同步清单（由 `31 -> 32` 核心数据图 / `32 -> 33` 默认图 / `40 -> 41` 总图）**：
   - **`src/charts.rs`**：新增 `mod venn_chart;`、`pub use venn_chart::{VennChart, VennData};`、`impl_chart!(..., VennChart)`。
   - **`src/lib.rs`**：更新 crate 顶部文档注释（`thirty-one` -> `thirty-two`、`32 default` -> `33 default`、`40 total` -> `41 total` 并列出 `venn`）。
   - **`src/charts/schema.rs`**：定义 `VENN_DATA_FIELDS` 与 `VENN_FIELDS`；按字母序插入 `CHART_TYPES` 与 `CHILD_CHART_TYPES`（在 `"treemap"` 与 `"waterfall"` 之间）；补充 `chart_schema_meta`、`essential_paths`、`validate_chart_json_inner`（`>3` 集合 `out_of_range`）、`render_chart_from_json`、`check_child_structural_limits`；更新 `tests::charts()`、`tests::items("data")` 及 `ALL_CHART_TABLES`（断言 `40 -> 41`）。
   - **`src/charts/multi_chart.rs`**：`ChildChart::Venn` 变体及 `with_child_base!` / `position` / `to_dark_pass` / `render_at` / `from_json` / `svg` 7 处分发。
   - **`src/charts/canvas.rs`**：`charted()` 测试新增 `"venn" => chart!(VennChart)`。
   - **集成测试计数更新**：
     - `tests/mcp_api.rs`（`expected_len = 32 -> 33`、`fixture_for`、`llms_txt_minimal_examples_validate_and_render` `40 -> 41`）；
     - `tests/json_reference.rs`（`fn render` + `assert_eq!(40 -> 41)`）；
     - `tests/texts.rs`（`every_chart!` 插入 `"venn"` — **务必放在 `"table"` 之前**以保持 `svgs.last()` 为 `TableChart` 自动定高断言 — 且 `31 -> 32`）；
     - `tests/corpus.rs`（`core_chart_types_seen.len() == 32 -> 33`、`json_count >= 64 -> 66`）+ `tests/corpus/chart_json/venn/*`；
     - `scripts/corpus/collect_llm_samples.py`（`32 -> 33`、`64 -> 66`）+ `scripts/corpus/README.md`；
     - `tests/venn_chart.rs`、`asset/venn_chart/*`、`tests/image.rs`（`asset/image/venn.png`）。
   - **文档与图库**：`docs/json.md` / `docs/json-zh.md`（目录、`VennChart::from_json — ...`、`<!-- guide: venn -->`、`<!-- keys: venn -->`、`<!-- keys: venn.data -->`、`<!-- example: venn -->`、`multi.child_charts`）、`docs/guide.md` / `docs/guide-zh.md`、`docs/gallery.md`、`llms.txt` + `make llms`、`README.md` / `README-zh.md`、`AGENTS.md`、`export_gallery.py --rebuild --check`。

---

## 4. Batch 3 详细设计（T4 / R-46 与 T5 / R-48）

### 4.1 `T4` (`R-46`)：Hover Tooltips 全覆盖（剩余 5 类数据图 + 8 种图语言）

1. **原语能力补齐（`src/charts/component.rs` + `src/charts/sketch.rs`）**：
   - `RawPath` 与 `Polyline`（及按需 `Line`）补齐 `title: Option<String>`、`class: Option<String>`、`style: Option<String>`、`dataset: Vec<(String, String)>`；注意在 `Canvas::write_components_grouped` 中当 `Line` 带有元数据时跳过 `write_bare` 组合并；在 `sketch.rs` 与 `canvas.rs` 同步 `is_tooltip_class` 检查与 `<title>` 写入。
   - **修复 `sketch.rs` 复合 class 判定 Bug**：`sketch.rs:966` 将 `r.class.as_deref() == Some("ct-trigger")` 改为 `.is_some_and(|c| c.split_whitespace().any(|t| t == "ct-trigger"))`，防止同时开启 `animation` 与 `tooltip_show` 时（如 `"bar-anim ct-trigger"`）填充分离填充/描边导致 `+ .ct-tip` 邻接选择器失效。
2. **剩余 5 类核心数据图补齐**：
   - **`CalendarChart`**（`calendar_chart.rs`）：每个有值日期格 `Rect` 挂载 `title` + `class: "ct-trigger"`（`"{date}: {value}"`），紧邻 `grid_c.text_unmeasured` `.ct-tip` 并注入 `TOOLTIP_STYLE`。
   - **`GaugeChart`**（`gauge_chart.rs`）：`multi_ring` 进度弧 `RawPath`/`Circle`、标准表盘指针 `Polygon` 或 `show_pointer=false` 进度弧均挂 `.ct-trigger` + `<title>`（`"{name}: {value}"`）+ 紧邻 `.ct-tip` 与 `TOOLTIP_STYLE`。
   - **`ParallelChart`**（`parallel_chart.rs`）：为每条折线每维非空点添加透明命中 `Circle`（`.ct-trigger` + `<title>`）+ 紧邻 `.ct-tip`（并在折线 `Polyline` 附带系列 `<title>`）。
   - **`RadarChart`**（`radar_chart.rs`）：在每个有效指标顶点绘制透明命中 `Circle`（`.ct-trigger` + `<title>` `"{series} - {indicator}: {value}"`）+ 紧邻 `.ct-tip`。
   - **`ThemeRiverChart`**（`theme_river_chart.rs`）：利用 `SmoothBand` / `Polygon` 已有的 `title`/`class` 在流带挂载汇总提示，并在各时间步节点加透明命中 `Circle`（`"{series} ({time}): {value}"`）+ 紧邻 `.ct-tip`。
   - 同步更新 `common.rs::TooltipConfig`、`docs/json.md` 与 `docs/json-zh.md` 注释，删除「calendar/gauge/parallel/radar/theme river 不支持」过时说明。
3. **8 种图语言节点与带标签边 `<title>`（`diagram_lang.rs` + `schema.rs` + 各引擎）**：
   - `DiagramRenderOptions`（`diagram_lang.rs`）、`MERMAID_FIELDS` 与 `DIAGRAM_SOURCE_FIELDS`（`schema.rs`）增加 `"tooltip_show": Kind::Bool`，透传至 `chart.base.tooltip.show`；Mermaid 数据图适配器 `apply_base_options` 与 PlantUML `gantt.rs` 转发 `dst.tooltip = src.base.tooltip.clone()`。
   - **Shared `diagram/` 引擎（`diagram/draw.rs` + `sequence.rs` + `er`/`class`/`state`/`architecture`/`c4`/`mindmap`/`journey`）**：在 `ctx.base.tooltip.show` 开启且未被 `<a href><title>` 包裹时，`draw_node` 主形状、各专用卡片 `Rect` 以及 `draw_edge_label` 胶囊 `Rect` / 边 `RawPath` / `sequence` 消息 `Line` 写入原生 `<title>`（无需额外漂浮 `.ct-tip` 文本）。
   - **独立图引擎**：`dot/render.rs`（节点与带标签边回退 DOT label `<title>`，不再局限于 `allow_links`）、`d2/render.rs`（复用现有 `draw_styled_d2_shape` <title> 通道回退节点与边标签）、`wavedrom/{signal,bitfield}.rs`（时钟线/边标签与位域单元 `"{name} [{hi}:{lo}]"`）、`svgbob/render.rs`（封闭盒子/多边形关联内部标签 `<title>`）、`mermaid/{packet,kanban,git_graph,quadrant}.rs`（字段/卡片/提交/象限点完整未截断信息 `<title>`）。

---

### 4.2 `T5` (`R-48`)：入场动画 SVG、静态末帧等距与 `prefers-reduced-motion`

1. **配置与向后兼容 Schema（`common.rs` + `base.rs` + `params.rs` + `schema.rs`）**：
   - `ANIMATION_KIND = Kind::AnyOf(&[Kind::Bool, Kind::Object(ANIMATION_FIELDS)])`（镜像 `SKETCH_KIND`）。
   - `"animation": true` 使用 R-48 推荐默认：`duration_ms = 600`、`stagger_ms = 30`、`easing = "ease-out"`；对象同时兼容 R-48 新键名（`duration_ms`、`stagger_ms`、`easing`）与既有 `v2.x` 键名（`duration`、`delay`、`easing`），确保既有测试与快照 100% 兼容。
   - 提供 `AnimationConfig::stagger_delay_ms(step: usize) -> u32 { (step as u32).saturating_mul(self.delay).min(1200) }`，严格落实总错峰 **1200ms 封顶**。
   - **Schema 单测护栏**：`schema.rs::tests::samples()` 必须添加 `(_, "animation") => json!([true, false]),`，否则 `every_key_changes_the_chart` 会在 `AnyOf` 上 panic。
2. **修复 `LineChart` 静态末帧一致性漏洞（`base.rs` + `line_chart.rs` + `path.rs`）**：
   - 经核实 `usvg 0.50` / `simplecss 0.2.2`：`.line-anim-*` 若在静态 CSS 类上设置 `stroke-dasharray: 1; stroke-dashoffset: 1`，会被 `resvg` 按 1px 虚线解析并导致 PNG 与静态 SVG 严重失真。
   - **重构方案**：在 `path.rs` 计算折线/步进/平滑三次 Bézier 路径真实弧长 `L`，去掉 `pathLength="1"` 与静态类上的 `stroke-dasharray`/`stroke-dashoffset`；将 `stroke-dasharray:{L};stroke-dashoffset:{L}` 仅放入 `@keyframes line-draw-{seg}{from{...}to{stroke-dasharray:{L};stroke-dashoffset:0}}` 并使用 `animation:... backwards`，保留原 `<path>` 完整静态样式，实现浏览器渐进绘制与 `resvg` 像素级完全一致。
3. **无障碍护栏与全图表/图语言扩展**：
   - 所有启用动画生成的 `<style>` 统一注入 `@media (prefers-reduced-motion:reduce){*{animation:none!important}}`（`simplecss` 自动忽略 `@media`，不影响 `resvg`）。
   - 既有 12 个已实现动画的图表统一接入 `stagger_delay_ms` 与 `prefers-reduced-motion`（含 `treemap`/`funnel` 补充错峰延迟，`bar_chart` 混合折线传递 `self.animation`）。
   - 将仅使用 `@keyframes ... { from { opacity: 0; ... } }` 的渐入/生长动画扩展至其余 19 类核心数据图（点/盒/地图/词云/统计等按序错峰 `fade-in`/`grow`）及 `DiagramRenderOptions.animation` / 8 种图语言（按 Sugiyama rank 或深度/行序对节点与边施加 `fade` 错峰）；全部图表的基准测试补充「动画开 vs 关经过 `svg_to_png` 光栅化后像素完全一致（`0 diff`）」与 `prefers-reduced-motion` 断言。

---

## 5. 推进状态追踪

| 批次 | 任务 | 状态 | 核心验收门禁 |
|---|---|---|---|
| Batch 1 | `T1` (`R-44`) | 已完成 | `box_style="ridgeline"` + `ridgeline_overlap`（`violin_series`/`box_series`/边界/全主题/tooltip/sketch/text_as_paths/dark_theme） |
| Batch 1 | `T2` (`R-45`) | 已完成 | `layout="icicle"` + `icicle_orient` + `folded`（与 `series_data` 互斥、`min_frame_width`、FNV-1a 调色板、Limits、文档与图库） |
| Batch 2 | `T3` (`R-43`) | 已完成 | `VennChart`（1–3 集合几何、`>3` `out_of_range` 建议、`40 -> 41` 全仓库计数同步、LLM 语料与快照） |
| Batch 3 | `T4` (`R-46`) | 已完成 | 5 类数据图 + 8 图语言 `<title>` 提示、`sketch.rs:966` 修复、Adapters 透传、不破坏 `resvg` 静帧 |
| Batch 3 | `T5` (`R-48`) | 已完成 | `animation: bool \| obj`、1200ms 错峰上限、`LineChart` `@keyframes`-only 修复、`prefers-reduced-motion`、`svg_to_png` 像素全等 |
| 单独落地 | `R-47` | 已完成 | `krilla` + `krilla-svg` 落地（`e113189`），待上游对齐 `usvg 0.50` 后收敛 `krilla_usvg` |
