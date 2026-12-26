// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Single-source declarative option codec unifying JSON validation, Repair Mode,
//! Draft 2020-12 JSON Schema generation, and typed `&serde_json::Value`
//! decoding.

#[macro_use]
pub(crate) mod macros;
pub(crate) mod engine;
pub(crate) mod scalars;
pub(crate) mod shared;

use std::sync::Arc;

use super::diag::Diag;
use super::error_codes::ErrorCode;
#[cfg(test)]
use super::map_chart::MapRegion;
use super::theme::{self, Theme};

/// Largest accepted split / tick count.
pub(crate) const MAX_COUNT: u64 = 1000;
/// Largest accepted data index (`start_index`, palette indexes, …).
pub(crate) const MAX_INDEX: u64 = 1_000_000;
/// Maximum number of validation issues returned by `validate_chart_json`.
pub(crate) const MAX_VALIDATION_ISSUES: usize = 50;

/// Stable compile-time identifier for all 41 chart entries in alphabetical
/// slug order (`CHART_TYPES`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
#[allow(dead_code)]
pub(crate) enum ChartId {
    Bar = 0,
    BoxPlot,
    Bullet,
    C4,
    Calendar,
    Candlestick,
    Chord,
    D2,
    Dbml,
    Dot,
    Funnel,
    Gantt,
    Gauge,
    Graph,
    Heatmap,
    Histogram,
    HorizontalBar,
    Line,
    Lines,
    Map,
    Mermaid,
    Multi,
    Parallel,
    Pie,
    PlantUml,
    PolarBar,
    Radar,
    Sankey,
    Scatter,
    Stat,
    Sunburst,
    Svgbob,
    Table,
    ThemeRiver,
    Timeline,
    Tree,
    Treemap,
    Venn,
    Waterfall,
    WaveDrom,
    WordCloud,
}

#[allow(dead_code)]
impl ChartId {
    pub(crate) const ALL: [ChartId; 41] = [
        Self::Bar,
        Self::BoxPlot,
        Self::Bullet,
        Self::C4,
        Self::Calendar,
        Self::Candlestick,
        Self::Chord,
        Self::D2,
        Self::Dbml,
        Self::Dot,
        Self::Funnel,
        Self::Gantt,
        Self::Gauge,
        Self::Graph,
        Self::Heatmap,
        Self::Histogram,
        Self::HorizontalBar,
        Self::Line,
        Self::Lines,
        Self::Map,
        Self::Mermaid,
        Self::Multi,
        Self::Parallel,
        Self::Pie,
        Self::PlantUml,
        Self::PolarBar,
        Self::Radar,
        Self::Sankey,
        Self::Scatter,
        Self::Stat,
        Self::Sunburst,
        Self::Svgbob,
        Self::Table,
        Self::ThemeRiver,
        Self::Timeline,
        Self::Tree,
        Self::Treemap,
        Self::Venn,
        Self::Waterfall,
        Self::WaveDrom,
        Self::WordCloud,
    ];

    pub(crate) const fn slug(self) -> &'static str {
        match self {
            Self::Bar => "bar",
            Self::BoxPlot => "box_plot",
            Self::Bullet => "bullet",
            Self::C4 => "c4",
            Self::Calendar => "calendar",
            Self::Candlestick => "candlestick",
            Self::Chord => "chord",
            Self::D2 => "d2",
            Self::Dbml => "dbml",
            Self::Dot => "dot",
            Self::Funnel => "funnel",
            Self::Gantt => "gantt",
            Self::Gauge => "gauge",
            Self::Graph => "graph",
            Self::Heatmap => "heatmap",
            Self::Histogram => "histogram",
            Self::HorizontalBar => "horizontal_bar",
            Self::Line => "line",
            Self::Lines => "lines",
            Self::Map => "map",
            Self::Mermaid => "mermaid",
            Self::Multi => "multi",
            Self::Parallel => "parallel",
            Self::Pie => "pie",
            Self::PlantUml => "plantuml",
            Self::PolarBar => "polar_bar",
            Self::Radar => "radar",
            Self::Sankey => "sankey",
            Self::Scatter => "scatter",
            Self::Stat => "stat",
            Self::Sunburst => "sunburst",
            Self::Svgbob => "svgbob",
            Self::Table => "table",
            Self::ThemeRiver => "theme_river",
            Self::Timeline => "timeline",
            Self::Tree => "tree",
            Self::Treemap => "treemap",
            Self::Venn => "venn",
            Self::Waterfall => "waterfall",
            Self::WaveDrom => "wavedrom",
            Self::WordCloud => "word_cloud",
        }
    }

    pub(crate) fn from_slug(slug: &str) -> Option<Self> {
        let idx = Self::ALL.binary_search_by_key(&slug, |id| id.slug()).ok()?;
        Some(Self::ALL[idx])
    }
}

/// Bitmask over [`ChartId`] indicating membership in `SchemaLevel::Essential`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EssentialMask(pub(crate) u64);

#[allow(dead_code)]
impl EssentialMask {
    pub(crate) const NONE: Self = Self(0);

    pub(crate) const fn bit(id: ChartId) -> Self {
        Self(1u64 << (id as u8))
    }

    pub(crate) const fn only(ids: &[ChartId]) -> Self {
        let mut mask = 0u64;
        let mut i = 0;
        while i < ids.len() {
            mask |= 1u64 << (ids[i] as u8);
            i += 1;
        }
        Self(mask)
    }

    pub(crate) const fn except(ids: &[ChartId]) -> Self {
        let all = (1u64 << 41) - 1;
        Self(all & !Self::only(ids).0)
    }

    pub(crate) const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Charts whose `essential_paths` sets `common = true` (`theme`, `width`,
    /// `height`, `title_text`, `sub_title_text`). Excludes `calendar`, `multi`,
    /// and the 8 diagram languages.
    pub(crate) const COMMON_CORE: Self = Self::except(&[
        ChartId::Calendar,
        ChartId::Multi,
        ChartId::C4,
        ChartId::D2,
        ChartId::Dbml,
        ChartId::Dot,
        ChartId::Mermaid,
        ChartId::PlantUml,
        ChartId::Svgbob,
        ChartId::WaveDrom,
    ]);

    /// All 7 `DIAGRAM_SOURCE_FIELDS` diagram languages.
    pub(crate) const DIAGRAM_SOURCE_ALL: Self = Self::only(&[
        ChartId::C4,
        ChartId::D2,
        ChartId::Dbml,
        ChartId::Dot,
        ChartId::PlantUml,
        ChartId::Svgbob,
        ChartId::WaveDrom,
    ]);

    #[inline]
    pub(crate) const fn has(self, id: ChartId) -> bool {
        (self.0 & (1u64 << (id as u8))) != 0
    }
}

/// Structured default value of a JSON option, compiled directly into [`FieldMeta`].
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)]
pub(crate) enum DefaultMeta {
    /// Blank default column in the reference table.
    None,
    /// `theme` in the reference table (`Default: from the theme.`).
    Theme,
    /// `auto` in the reference table (`Default: sized to the content.`).
    Auto,
    /// JSON boolean default.
    Bool(bool),
    /// JSON integer default (preserved as integer in JSON Schema).
    Int(i64),
    /// JSON float default.
    Float(f64),
    /// String default (string literal `"..."` or unquoted hex color/keyword).
    Str(&'static str),
    /// Arbitrary JSON literal (`"[1, 3, 5]"`, `"null"`, etc.).
    Json(&'static str),
}

/// How an explicit JSON `null` value for a known field is handled after validation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum NullPolicy {
    /// `null` means unset; skip the field setter.
    Ignore,
    /// `null` is meaningful (e.g. `"series_symbol": null` -> `Symbol::None`); invoke setter.
    Accept,
}

/// Validation, repair, and schema shape of a JSON option value.
#[derive(Clone, Copy)]
#[allow(dead_code)]
pub(crate) enum ValueShape {
    Number,
    Size,
    NonNegative,
    Uint,
    Count,
    Index,
    IntRange(u64, u64),
    NumberRange(f64, f64),
    Bool,
    Null,
    String,
    Theme,
    DarkTheme,
    ThemeName,
    Date,
    Color,
    Enum(&'static [&'static str]),
    Margin,
    Scale,
    GeoJson,
    Array,
    ChildCharts,
    Items(&'static ValueShape),
    Tuple(&'static [ValueShape]),
    AnyOf(&'static [ValueShape]),
    NumberArray,
    StringArray,
    ColorArray,
    Object(&'static ObjectMeta),
    ArrayOf(&'static ObjectMeta),
    MarkValue,
    XValue,
    XValues,
    SelfArray,
    ScalarMap,
}

/// Non-generic metadata for one field of an object.
#[derive(Clone, Copy)]
pub(crate) struct FieldMeta {
    pub(crate) name: &'static str,
    pub(crate) shape: ValueShape,
    pub(crate) default: DefaultMeta,
    pub(crate) essential: EssentialMask,
    pub(crate) null_policy: NullPolicy,
}

/// Non-generic descriptor of a JSON object shared across validation, repair,
/// and JSON Schema emission.
pub(crate) struct ObjectMeta {
    pub(crate) doc_section: &'static str,
    pub(crate) doc_fallback: Option<(&'static str, &'static str)>,
    pub(crate) schema_def: Option<&'static str>,
    pub(crate) fields: &'static [FieldMeta],
}

/// Typed setter function invoked for one field in [`ObjectSpec`].
pub(crate) type ApplyFn<T> =
    for<'doc, 'reg> fn(&mut T, usize, &'doc serde_json::Value, &mut EvalCtx<'doc, 'reg>);

/// Optional Phase 3 semantic finalizer invoked at the end of [`ObjectSpec`] evaluation.
pub(crate) type FinishFn<T> = for<'doc, 'reg> fn(
    &mut T,
    &'doc serde_json::Map<String, serde_json::Value>,
    &mut EvalCtx<'doc, 'reg>,
);

/// Typed codec descriptor combining [`ObjectMeta`] with an indexed field setter
/// and optional Phase 3 semantic finalizer.
pub(crate) struct ObjectSpec<T: 'static> {
    pub(crate) meta: ObjectMeta,
    pub(crate) apply: ApplyFn<T>,
    pub(crate) finish: Option<FinishFn<T>>,
}

/// Whether evaluation stops at the first error (`FailFast`) or collects all
/// diagnostics (`Collect`) up to `MAX_VALIDATION_ISSUES`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum DecodeMode {
    FailFast,
    Collect,
}

/// Registry lookup seam allowing parallel unit tests to inject scoped themes
/// and GeoJSON maps without touching global registries.
pub(crate) trait RegistryLookup {
    fn has_theme(&self, name: &str) -> bool;
    fn theme_names(&self) -> Vec<String>;
    fn default_theme_name(&self) -> String;
    fn resolve_theme(&self, name: &str) -> Arc<Theme>;
    fn has_geo_json(&self, name: &str) -> bool;
    fn geo_json_names(&self) -> Vec<String>;
    #[allow(dead_code)]
    fn resolve_geo_json_value(
        &self,
        value: &serde_json::Value,
        name_property: &str,
    ) -> Vec<super::map_chart::MapRegion>;
}

/// Default process-global registry adapter.
pub(crate) struct GlobalRegistryLookup;

impl RegistryLookup for GlobalRegistryLookup {
    fn has_theme(&self, name: &str) -> bool {
        name.is_empty()
            || theme::list_themes().contains(&name)
            || theme::list_theme_name().iter().any(|t| t == name)
    }

    fn theme_names(&self) -> Vec<String> {
        theme::list_theme_name()
    }

    fn default_theme_name(&self) -> String {
        theme::get_default_theme_name()
    }

    fn resolve_theme(&self, name: &str) -> Arc<Theme> {
        let resolved = if name.is_empty() {
            theme::get_default_theme_name()
        } else {
            name.to_string()
        };
        theme::get_theme(&resolved)
    }

    fn has_geo_json(&self, name: &str) -> bool {
        super::map_chart::has_geo_json(name)
    }

    fn geo_json_names(&self) -> Vec<String> {
        super::map_chart::list_geo_json()
    }

    fn resolve_geo_json_value(
        &self,
        value: &serde_json::Value,
        name_property: &str,
    ) -> Vec<super::map_chart::MapRegion> {
        super::map_chart::resolve_geo_json(value, name_property)
    }
}

/// Scoped in-memory registry for parallel unit tests (no global state mutation).
#[cfg(test)]
pub(crate) struct ScopedTestRegistry {
    pub(crate) themes: std::collections::HashMap<String, Arc<Theme>>,
    pub(crate) default_theme: String,
    pub(crate) geo_maps: std::collections::HashMap<String, serde_json::Value>,
}

#[cfg(test)]
impl ScopedTestRegistry {
    pub(crate) fn new() -> Self {
        let mut themes = std::collections::HashMap::new();
        for &name in theme::list_themes() {
            themes.insert(name.to_string(), theme::get_theme(name));
        }
        Self {
            themes,
            default_theme: theme::THEME_LIGHT.to_string(),
            geo_maps: std::collections::HashMap::new(),
        }
    }
}

#[cfg(test)]
impl RegistryLookup for ScopedTestRegistry {
    fn has_theme(&self, name: &str) -> bool {
        name.is_empty() || self.themes.contains_key(name)
    }

    fn theme_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.themes.keys().cloned().collect();
        names.sort_unstable();
        names
    }

    fn default_theme_name(&self) -> String {
        self.default_theme.clone()
    }

    fn resolve_theme(&self, name: &str) -> Arc<Theme> {
        let key = if name.is_empty() {
            self.default_theme.as_str()
        } else {
            name
        };
        self.themes
            .get(key)
            .map(Arc::clone)
            .unwrap_or_else(|| theme::get_theme(key))
    }

    fn has_geo_json(&self, name: &str) -> bool {
        self.geo_maps.contains_key(name)
    }

    fn geo_json_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.geo_maps.keys().cloned().collect();
        names.sort_unstable();
        names
    }

    fn resolve_geo_json_value(
        &self,
        value: &serde_json::Value,
        name_property: &str,
    ) -> Vec<MapRegion> {
        if let Some(name) = value.as_str() {
            return self
                .geo_maps
                .get(name)
                .map(|doc| super::map_chart::regions_from_value(doc, name_property))
                .unwrap_or_default();
        }
        super::map_chart::regions_from_value(value, name_property)
    }
}

#[derive(Clone, Copy)]
pub(crate) enum PathPart<'a> {
    Key(&'a str),
    Index(usize),
}

pub(crate) fn format_path(parts: &[PathPart<'_>]) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for part in parts {
        match *part {
            PathPart::Key(key) => {
                if !out.is_empty() {
                    out.push('.');
                }
                out.push_str(key);
            }
            PathPart::Index(index) => {
                let _ = write!(out, "[{index}]");
            }
        }
    }
    out
}

pub(crate) fn join_path(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.to_string()
    } else {
        format!("{path}.{key}")
    }
}

/// Shared execution context carried across object/array/scalar validation and
/// typed decoding.
pub(crate) struct EvalCtx<'doc, 'reg> {
    pub(crate) mode: DecodeMode,
    pub(crate) limit: usize,
    pub(crate) registry: &'reg dyn RegistryLookup,
    pub(crate) diags: Vec<Diag>,
    pub(crate) path: Vec<PathPart<'doc>>,
    pub(crate) light_theme: Option<Arc<Theme>>,
    pub(crate) light_theme_base: Option<String>,
    pub(crate) saw_time_x_values: bool,
    pub(crate) explicit_series_symbol: bool,
}

#[allow(dead_code)]
impl<'doc, 'reg> EvalCtx<'doc, 'reg> {
    pub(crate) fn new(mode: DecodeMode, registry: &'reg dyn RegistryLookup) -> Self {
        Self {
            mode,
            limit: if mode == DecodeMode::FailFast {
                1
            } else {
                MAX_VALIDATION_ISSUES
            },
            registry,
            diags: Vec::new(),
            path: Vec::new(),
            light_theme: None,
            light_theme_base: None,
            saw_time_x_values: false,
            explicit_series_symbol: false,
        }
    }

    #[inline]
    pub(crate) fn is_full(&self) -> bool {
        self.diags.len() >= self.limit
    }

    #[inline]
    pub(crate) fn push_diag(&mut self, diag: Diag) {
        if self.diags.len() < self.limit {
            self.diags.push(diag);
        }
    }

    #[inline]
    pub(crate) fn push_expect(&mut self, code: ErrorCode, what: impl FnOnce() -> String) {
        if self.is_full() {
            return;
        }
        let path_str = format_path(&self.path);
        let what_str = what();
        self.diags.push(
            Diag::params(
                code,
                path_str.clone(),
                format!("field `{path_str}` must be {what_str}"),
            )
            .with_expected(what_str),
        );
    }

    #[inline]
    pub(crate) fn current_path(&self) -> String {
        format_path(&self.path)
    }

    #[inline]
    pub(crate) fn light_theme(&self) -> Arc<Theme> {
        self.light_theme
            .clone()
            .unwrap_or_else(|| self.registry.resolve_theme(""))
    }

    pub(crate) fn take_first_error(self) -> super::error::Result<()> {
        match self.diags.into_iter().next() {
            Some(d) => Err(d.into_error()),
            None => Ok(()),
        }
    }
}

/// Computes Levenshtein edit distance between `a` and `b`.
pub(crate) fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        cur[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur[j + 1] = (prev[j + 1] + 1).min(cur[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

pub(crate) fn lookup_field(
    metas: &[&ObjectMeta],
    key: &str,
) -> Option<(usize, usize, &'static FieldMeta)> {
    for (m_idx, meta) in metas.iter().enumerate() {
        for (f_idx, field) in meta.fields.iter().enumerate() {
            if field.name == key {
                return Some((m_idx, f_idx, field));
            }
        }
    }
    None
}

pub(crate) fn suggest_from_metas(metas: &[&ObjectMeta], key: &str) -> Option<&'static str> {
    let limit = (key.len() / 3).clamp(1, 3);
    metas
        .iter()
        .flat_map(|m| m.fields.iter())
        .map(|f| (edit_distance(f.name, key), f.name))
        .filter(|(d, _)| *d <= limit)
        .min_by_key(|(d, _)| *d)
        .map(|(_, name)| name)
}

#[allow(unused_imports)]
pub(crate) use engine::{
    build_json_schema, evaluate_array_of, evaluate_chart_with_base, evaluate_object,
    evaluate_object_only, evaluate_tree_nodes, repair_chart, validate_meta_only,
};
#[allow(unused_imports)]
pub(crate) use macros::{define_meta_object, define_object_spec};
#[allow(unused_imports)]
pub(crate) use shared::BaseDecodeTarget;

/// Trait implemented by all 31 [`ChartBase`](crate::charts::base::ChartBase)-embedding
/// chart types to share a single zero-duplication decode & collect entry path.
#[allow(dead_code)]
pub(crate) trait CoreChartCodec: Default + Sized + 'static {
    const SPEC: &'static ObjectSpec<Self>;
    fn base_and_y_axis_mut(
        &mut self,
    ) -> (
        &mut crate::charts::base::ChartBase,
        &mut Vec<crate::charts::common::YAxisConfig>,
    );
    fn on_theme_init(&mut self, _base: &BaseDecodeTarget) {}
}

fn swap_core_base<T: CoreChartCodec>(chart: &mut T, target: &mut BaseDecodeTarget) {
    let (base, y_axis) = chart.base_and_y_axis_mut();
    std::mem::swap(base, &mut target.base);
    std::mem::swap(y_axis, &mut target.y_axis_configs);
}

#[allow(dead_code)]
pub(crate) fn decode_core<T: CoreChartCodec>(
    value: &serde_json::Value,
    extra_metas: &[&'static ObjectMeta],
) -> super::error::Result<T> {
    let mut base_target = BaseDecodeTarget::default();
    let mut chart = T::default();
    let registry = GlobalRegistryLookup;
    let mut ctx = EvalCtx::new(DecodeMode::FailFast, &registry);
    evaluate_chart_with_base(
        &mut base_target,
        &mut chart,
        T::SPEC,
        T::on_theme_init,
        swap_core_base::<T>,
        value,
        &mut ctx,
        &[],
        extra_metas,
    );
    ctx.take_first_error()?;
    Ok(chart)
}

#[allow(dead_code)]
pub(crate) fn collect_core<'doc, T: CoreChartCodec>(
    value: &'doc serde_json::Value,
    ctx: &mut EvalCtx<'doc, '_>,
    extra_metas: &[&'static ObjectMeta],
) -> (Option<T>, bool) {
    let mut base_target = BaseDecodeTarget::default();
    let mut chart = T::default();
    let ok = evaluate_chart_with_base(
        &mut base_target,
        &mut chart,
        T::SPEC,
        T::on_theme_init,
        swap_core_base::<T>,
        value,
        ctx,
        &[],
        extra_metas,
    );
    // Return chart even on minor non-structural errors if needed, or Option<T>.
    // For limit accounting & structural inspection, partially decoded charts are valid to inspect.
    (value.is_object().then_some(chart), ok)
}

#[allow(dead_code)]
pub(crate) fn decode_core_chart<T: Default + 'static>(
    chart_spec: &'static ObjectSpec<T>,
    on_theme: fn(&mut T, &BaseDecodeTarget),
    swap_base_into: fn(&mut T, &mut BaseDecodeTarget),
    value: &serde_json::Value,
    extra_metas: &[&'static ObjectMeta],
) -> super::error::Result<T> {
    let mut base_target = BaseDecodeTarget::default();
    let mut chart = T::default();
    let registry = GlobalRegistryLookup;
    let mut ctx = EvalCtx::new(DecodeMode::FailFast, &registry);
    evaluate_chart_with_base(
        &mut base_target,
        &mut chart,
        chart_spec,
        on_theme,
        swap_base_into,
        value,
        &mut ctx,
        &[],
        extra_metas,
    );
    ctx.take_first_error()?;
    Ok(chart)
}

#[allow(dead_code)]
pub(crate) fn decode_standalone_chart<T: Default + 'static>(
    spec: &'static ObjectSpec<T>,
    on_theme: fn(&mut T, Arc<Theme>),
    on_dark_theme: fn(&mut T, Option<Arc<Theme>>),
    value: &serde_json::Value,
    required: &[&'static str],
    extra_metas: &[&'static ObjectMeta],
) -> super::error::Result<T> {
    let mut chart = T::default();
    let registry = GlobalRegistryLookup;
    let mut ctx = EvalCtx::new(DecodeMode::FailFast, &registry);
    evaluate_object_only(
        &mut chart,
        spec,
        on_theme,
        on_dark_theme,
        value,
        &mut ctx,
        required,
        extra_metas,
    );
    ctx.take_first_error()?;
    Ok(chart)
}

#[allow(dead_code)]
pub(crate) fn swap_noop(_: &mut (), _: &mut BaseDecodeTarget) {}
