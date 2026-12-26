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

//! Execution engines for the option codec's three public faces:
//!
//! 1. Single-pass validation & typed decoding (`evaluate_*`)
//! 2. Mechanical input repair (`repair_chart`, `repair_object_value`)
//! 3. Draft 2020-12 JSON Schema generation (`build_json_schema`)

use std::collections::HashMap;
use std::sync::Arc;

use super::scalars::{self, check_collection_nesting, validate_leaf_shape};
use super::shared::{
    BASE_SPEC, BaseDecodeTarget, CHILD_CHART_EXTRA_META, DARK_THEME_OBJECT_SPEC, ENVELOPE_META,
    MARGIN_META, SCALE_OBJ_META, THEME_OBJECT_SPEC, TREE_NODE_META,
    resolve_dark_theme_value_with_lookup, resolve_theme_value_with_lookup,
};
use super::{
    ChartId, DecodeMode, DefaultMeta, EvalCtx, FieldMeta, MAX_COUNT, MAX_INDEX, NullPolicy,
    ObjectMeta, ObjectSpec, PathPart, RegistryLookup, ValueShape, edit_distance, format_path,
    join_path, lookup_field, suggest_from_metas,
};
use crate::charts::color::Color;
use crate::charts::diag::Diag;
use crate::charts::diagram_lang::{DiagramLanguage, repair_diagram_text};
use crate::charts::entry::{CHILD_CHART_TYPES, lookup_chart_entry};
use crate::charts::error::Result;
use crate::charts::error_codes::ErrorCode;
use crate::charts::schema::{AppliedFix, RepairOptions, SchemaLevel};
use crate::charts::theme::Theme;

const MAX_REPAIR_DEPTH: usize = 64;

// ── 1. Validation & Typed Decoding ──────────────────────────────────────────

fn with_extra_metas<'a, T>(
    base: &[&'a ObjectMeta],
    extra: &[&'a ObjectMeta],
    f: impl FnOnce(&[&'a ObjectMeta]) -> T,
) -> T {
    let total = base.len() + extra.len();
    if total <= 4 {
        let mut buf = [&ENVELOPE_META; 4];
        for (dst, &src) in buf.iter_mut().zip(base.iter().chain(extra.iter())) {
            *dst = src;
        }
        f(&buf[..total])
    } else {
        let mut vec = Vec::with_capacity(total);
        vec.extend_from_slice(base);
        vec.extend_from_slice(extra);
        f(&vec)
    }
}

fn push_not_object(ctx: &mut EvalCtx<'_, '_>) {
    if ctx.is_full() {
        return;
    }
    let path_str = ctx.current_path();
    ctx.push_diag(
        Diag::params(
            ErrorCode::InvalidType,
            path_str.clone(),
            format!(
                "{} must be a JSON object",
                if path_str.is_empty() {
                    "the chart options"
                } else {
                    &path_str
                }
            ),
        )
        .with_expected("a JSON object"),
    );
}

fn push_unknown_field(metas: &[&ObjectMeta], key: &str, ctx: &mut EvalCtx<'_, '_>) {
    if ctx.is_full() {
        return;
    }
    let base = ctx.current_path();
    let name = join_path(&base, key);
    let suggestion = suggest_from_metas(metas, key).map(|s| join_path(&base, s));
    let hint = suggestion
        .as_deref()
        .map(|s| format!(", did you mean `{s}`?"))
        .unwrap_or_default();
    ctx.push_diag(Diag::unknown_field(
        name.clone(),
        format!("unknown field `{name}`{hint}"),
        suggestion,
    ));
}

#[inline]
fn shape_delegates_to_setter(shape: ValueShape, val: &serde_json::Value) -> bool {
    match shape {
        ValueShape::Object(_) | ValueShape::ArrayOf(_) | ValueShape::SelfArray => true,
        ValueShape::AnyOf(variants) => {
            val.is_object() && variants.iter().any(|v| matches!(v, ValueShape::Object(_)))
        }
        _ => false,
    }
}

/// Validates and decodes an inner JSON object described by `spec` at `json_depth`.
/// Returns `true` when this object introduced zero new diagnostics.
pub(crate) fn evaluate_object<'doc, T: 'static>(
    spec: &'static ObjectSpec<T>,
    target: &mut T,
    value: &'doc serde_json::Value,
    ctx: &mut EvalCtx<'doc, '_>,
    json_depth: usize,
) -> bool {
    let diag_start = ctx.diags.len();
    if check_collection_nesting(ctx, false, 0, json_depth) == Some(true) {
        return false;
    }
    let Some(obj) = value.as_object() else {
        push_not_object(ctx);
        return false;
    };

    let metas = [&spec.meta];
    for (key, v) in obj {
        if ctx.is_full() {
            break;
        }
        let Some((_, f_idx, field)) = lookup_field(&metas, key) else {
            push_unknown_field(&metas, key, ctx);
            continue;
        };
        if v.is_null() {
            if field.null_policy == NullPolicy::Accept {
                ctx.path.push(PathPart::Key(key.as_str()));
                (spec.apply)(target, f_idx, v, ctx);
                ctx.path.pop();
            }
            continue;
        }
        ctx.path.push(PathPart::Key(key.as_str()));
        let field_diags = ctx.diags.len();
        if shape_delegates_to_setter(field.shape, v)
            || (validate_value(
                v,
                field.shape,
                &metas,
                ctx,
                false,
                0,
                json_depth.saturating_add(1),
            ) && ctx.diags.len() == field_diags)
        {
            (spec.apply)(target, f_idx, v, ctx);
        }
        ctx.path.pop();
    }

    if let Some(finish) = spec.finish
        && !ctx.is_full()
    {
        finish(target, obj, ctx);
    }
    ctx.diags.len() == diag_start
}

/// Validates and decodes an array of homogeneous objects described by `spec`.
pub(crate) fn evaluate_array_of<'doc, T: 'static>(
    spec: &'static ObjectSpec<T>,
    mut new_item: impl FnMut() -> T,
    value: &'doc serde_json::Value,
    ctx: &mut EvalCtx<'doc, '_>,
) -> Option<Vec<T>> {
    let base_json_depth = ctx.path.len();
    if check_collection_nesting(ctx, false, 0, base_json_depth) == Some(true) {
        return None;
    }
    let Some(items) = value.as_array() else {
        ctx.push_expect(ErrorCode::InvalidType, || "an array of objects".to_string());
        return None;
    };
    let mut out = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        if ctx.is_full() {
            break;
        }
        ctx.path.push(PathPart::Index(i));
        let mut elem = new_item();
        let ok = evaluate_object(
            spec,
            &mut elem,
            item,
            ctx,
            base_json_depth.saturating_add(1),
        );
        ctx.path.pop();
        if ok {
            out.push(elem);
        }
    }
    Some(out)
}

/// Node factory callback used by [`evaluate_tree_nodes`].
pub(crate) type TreeNodeBuilder<N> = fn(String, Option<f32>, Option<Color>, Vec<N>) -> Option<N>;

/// Iteratively validates and decodes a forest of `TreeNode` objects (avoiding
/// OS stack overflow on deeply nested inputs while enforcing `max_nesting_depth`).
#[allow(dead_code)]
pub(crate) fn evaluate_tree_nodes<'doc, N>(
    value: &'doc serde_json::Value,
    ctx: &mut EvalCtx<'doc, '_>,
    make_node: TreeNodeBuilder<N>,
) -> Option<Vec<N>> {
    enum TreeStep<'a> {
        EnterNode {
            index: usize,
            val: &'a serde_json::Value,
            tree_depth: usize,
            json_depth: usize,
            parent_slot: usize,
        },
        ExitNode {
            parent_slot: usize,
            my_slot: usize,
            name: String,
            value: Option<f32>,
            color: Option<Color>,
            had_error: bool,
        },
        EnterChildrenArray {
            val: &'a serde_json::Value,
            tree_depth: usize,
            json_depth: usize,
            parent_slot: usize,
        },
        ExitPath,
    }

    let root_json_depth = ctx.path.len();
    if check_collection_nesting(ctx, false, 0, root_json_depth) == Some(true) {
        return None;
    }
    let Some(root_items) = value.as_array() else {
        ctx.push_expect(ErrorCode::InvalidType, || "an array of objects".to_string());
        return None;
    };

    let metas = [&TREE_NODE_META];
    let mut slots: Vec<Vec<N>> = vec![Vec::with_capacity(root_items.len())];
    let mut steps: Vec<TreeStep<'_>> = Vec::with_capacity(root_items.len());
    for (i, item) in root_items.iter().enumerate().rev() {
        steps.push(TreeStep::EnterNode {
            index: i,
            val: item,
            tree_depth: 0,
            json_depth: root_json_depth.saturating_add(1),
            parent_slot: 0,
        });
    }

    while let Some(step) = steps.pop() {
        match step {
            TreeStep::ExitPath => {
                ctx.path.pop();
            }
            TreeStep::ExitNode {
                parent_slot,
                my_slot,
                name,
                value,
                color,
                had_error,
            } => {
                ctx.path.pop();
                let children = std::mem::take(&mut slots[my_slot]);
                if !had_error && let Some(node) = make_node(name, value, color, children) {
                    slots[parent_slot].push(node);
                }
            }
            TreeStep::EnterChildrenArray {
                val,
                tree_depth,
                json_depth,
                parent_slot,
            } => {
                if ctx.is_full() {
                    continue;
                }
                ctx.path.push(PathPart::Key("children"));
                steps.push(TreeStep::ExitPath);
                if check_collection_nesting(ctx, false, tree_depth, json_depth) == Some(true) {
                    continue;
                }
                let Some(items) = val.as_array() else {
                    ctx.push_expect(ErrorCode::InvalidType, || "an array of objects".to_string());
                    continue;
                };
                for (i, item) in items.iter().enumerate().rev() {
                    steps.push(TreeStep::EnterNode {
                        index: i,
                        val: item,
                        tree_depth,
                        json_depth: json_depth.saturating_add(1),
                        parent_slot,
                    });
                }
            }
            TreeStep::EnterNode {
                index,
                val,
                tree_depth,
                json_depth,
                parent_slot,
            } => {
                if ctx.is_full() {
                    continue;
                }
                ctx.path.push(PathPart::Index(index));
                if check_collection_nesting(ctx, false, tree_depth, json_depth) == Some(true) {
                    ctx.path.pop();
                    continue;
                }
                let Some(obj) = val.as_object() else {
                    push_not_object(ctx);
                    ctx.path.pop();
                    continue;
                };

                let my_slot = slots.len();
                slots.push(Vec::new());
                let mut name = String::new();
                let mut num_val: Option<f32> = None;
                let mut color: Option<Color> = None;
                let mut had_error = false;
                let mut children_val: Option<&serde_json::Value> = None;

                for (key, v) in obj {
                    if ctx.is_full() {
                        break;
                    }
                    let Some((_, _, field)) = lookup_field(&metas, key) else {
                        had_error = true;
                        push_unknown_field(&metas, key, ctx);
                        continue;
                    };
                    if v.is_null() {
                        continue;
                    }
                    if matches!(field.shape, ValueShape::SelfArray) {
                        children_val = Some(v);
                        continue;
                    }
                    ctx.path.push(PathPart::Key(key.as_str()));
                    let before = ctx.diags.len();
                    let ok = validate_leaf_shape(v, field.shape, ctx);
                    ctx.path.pop();
                    if ok && ctx.diags.len() == before {
                        match key.as_str() {
                            "name" => {
                                if let Some(s) = scalars::parse_string(v) {
                                    name = s;
                                }
                            }
                            "value" => {
                                num_val = scalars::parse_f32(v);
                            }
                            "color" => {
                                color = scalars::parse_color(v);
                            }
                            _ => {}
                        }
                    } else {
                        had_error = true;
                    }
                }

                // ExitNode runs AFTER children complete (LIFO).
                steps.push(TreeStep::ExitNode {
                    parent_slot,
                    my_slot,
                    name,
                    value: num_val,
                    color,
                    had_error,
                });
                if let Some(ch_val) = children_val
                    && !ctx.is_full()
                {
                    steps.push(TreeStep::EnterChildrenArray {
                        val: ch_val,
                        tree_depth: tree_depth.saturating_add(1),
                        json_depth: json_depth.saturating_add(1),
                        parent_slot: my_slot,
                    });
                }
            }
        }
    }

    Some(slots.swap_remove(0))
}

#[allow(clippy::too_many_arguments)]
trait RootTarget<'doc> {
    fn on_theme(&mut self, theme: Arc<Theme>);
    fn apply_field(
        &mut self,
        meta_idx: usize,
        field_idx: usize,
        v: &'doc serde_json::Value,
        ctx: &mut EvalCtx<'doc, '_>,
    );
    fn on_dark_theme(&mut self, dark_opt: Option<Arc<Theme>>);
    fn finish(
        &mut self,
        obj: &'doc serde_json::Map<String, serde_json::Value>,
        ctx: &mut EvalCtx<'doc, '_>,
    );
}

struct CorePairTarget<'t, T: 'static> {
    base_target: &'t mut BaseDecodeTarget,
    chart: &'t mut T,
    chart_spec: &'static ObjectSpec<T>,
    on_theme_fn: fn(&mut T, &BaseDecodeTarget),
    swap_base_into: fn(&mut T, &mut BaseDecodeTarget),
}

impl<'doc, T: 'static> RootTarget<'doc> for CorePairTarget<'_, T> {
    fn on_theme(&mut self, theme: Arc<Theme>) {
        self.base_target.init_with_theme(theme);
        (self.on_theme_fn)(self.chart, self.base_target);
    }

    fn apply_field(
        &mut self,
        meta_idx: usize,
        field_idx: usize,
        v: &'doc serde_json::Value,
        ctx: &mut EvalCtx<'doc, '_>,
    ) {
        match meta_idx {
            0 => (BASE_SPEC.apply)(self.base_target, field_idx, v, ctx),
            1 => (self.chart_spec.apply)(self.chart, field_idx, v, ctx),
            _ => unreachable!(),
        }
    }

    fn on_dark_theme(&mut self, dark_opt: Option<Arc<Theme>>) {
        self.base_target.base.dark_theme = dark_opt;
    }

    fn finish(
        &mut self,
        obj: &'doc serde_json::Map<String, serde_json::Value>,
        ctx: &mut EvalCtx<'doc, '_>,
    ) {
        if let Some(base_finish) = BASE_SPEC.finish {
            base_finish(self.base_target, obj, ctx);
        }
        (self.swap_base_into)(self.chart, self.base_target);
        if let Some(chart_finish) = self.chart_spec.finish
            && !ctx.is_full()
        {
            chart_finish(self.chart, obj, ctx);
        }
    }
}

struct StandaloneTarget<'t, T: 'static> {
    chart: &'t mut T,
    spec: &'static ObjectSpec<T>,
    on_theme_fn: fn(&mut T, Arc<Theme>),
    on_dark_theme_fn: fn(&mut T, Option<Arc<Theme>>),
}

impl<'doc, T: 'static> RootTarget<'doc> for StandaloneTarget<'_, T> {
    fn on_theme(&mut self, theme: Arc<Theme>) {
        (self.on_theme_fn)(self.chart, theme);
    }

    fn apply_field(
        &mut self,
        _meta_idx: usize,
        field_idx: usize,
        v: &'doc serde_json::Value,
        ctx: &mut EvalCtx<'doc, '_>,
    ) {
        (self.spec.apply)(self.chart, field_idx, v, ctx);
    }

    fn on_dark_theme(&mut self, dark_opt: Option<Arc<Theme>>) {
        (self.on_dark_theme_fn)(self.chart, dark_opt);
    }

    fn finish(
        &mut self,
        obj: &'doc serde_json::Map<String, serde_json::Value>,
        ctx: &mut EvalCtx<'doc, '_>,
    ) {
        if let Some(finish) = self.spec.finish {
            finish(self.chart, obj, ctx);
        }
    }
}

fn run_root_object<'doc>(
    owned_metas: &[&ObjectMeta],
    extra_metas: &[&ObjectMeta],
    required: &[&'static str],
    value: &'doc serde_json::Value,
    ctx: &mut EvalCtx<'doc, '_>,
    target: &mut impl RootTarget<'doc>,
) -> bool {
    let saved_theme = ctx.light_theme.take();
    let saved_base = ctx.light_theme_base.take();
    let saved_time = ctx.saw_time_x_values;
    let saved_sym = ctx.explicit_series_symbol;
    ctx.saw_time_x_values = false;
    ctx.explicit_series_symbol = false;

    let diag_start = ctx.diags.len();
    let ok = with_extra_metas(owned_metas, extra_metas, |all_metas| {
        if check_collection_nesting(ctx, false, 0, 0) == Some(true) {
            return false;
        }
        let Some(obj) = value.as_object() else {
            push_not_object(ctx);
            return false;
        };

        // Phase 1: resolve `theme` first regardless of JSON key order so all
        // theme-dependent defaults and `dark_theme` have the light theme ready.
        // In `Collect` mode, defer emitting `theme` diagnostics until Phase 2
        // reaches the `"theme"` key so issues stay in document key order.
        let mut deferred_theme_diags = Vec::new();
        if lookup_field(all_metas, "theme").is_some() {
            if let Some(theme_val) = obj.get("theme") {
                let diag_before_theme = ctx.diags.len();
                ctx.path.push(PathPart::Key("theme"));
                let resolved = resolve_theme_value_with_lookup(theme_val, ctx);
                ctx.path.pop();
                match resolved {
                    Some((theme_arc, inline_base)) => {
                        ctx.light_theme = Some(Arc::clone(&theme_arc));
                        ctx.light_theme_base = inline_base;
                        target.on_theme(theme_arc);
                    }
                    None => {
                        if ctx.mode == DecodeMode::FailFast {
                            return false;
                        }
                        deferred_theme_diags = ctx.diags.drain(diag_before_theme..).collect();
                        let def = ctx.registry.default_theme_name();
                        let fallback = ctx.registry.resolve_theme(&def);
                        ctx.light_theme = Some(Arc::clone(&fallback));
                        ctx.light_theme_base = None;
                        target.on_theme(fallback);
                    }
                }
            } else {
                let def = ctx.registry.default_theme_name();
                let theme_arc = ctx.registry.resolve_theme(&def);
                ctx.light_theme = Some(Arc::clone(&theme_arc));
                target.on_theme(theme_arc);
            }
        }

        // Phase 2: validate and decode all fields in document key order.
        for (key, v) in obj {
            if ctx.is_full() {
                break;
            }
            let Some((m_idx, f_idx, field)) = lookup_field(all_metas, key) else {
                push_unknown_field(all_metas, key, ctx);
                continue;
            };
            if key == "theme" {
                for diag in deferred_theme_diags.drain(..) {
                    ctx.push_diag(diag);
                }
                continue;
            }
            if v.is_null() {
                if m_idx < owned_metas.len() && field.null_policy == NullPolicy::Accept {
                    ctx.path.push(PathPart::Key(key.as_str()));
                    target.apply_field(m_idx, f_idx, v, ctx);
                    ctx.path.pop();
                }
                continue;
            }
            if key == "dark_theme" {
                let light_theme = ctx.light_theme();
                let light_base = ctx.light_theme_base.clone();
                ctx.path.push(PathPart::Key("dark_theme"));
                if let Some(dark_opt) = resolve_dark_theme_value_with_lookup(
                    v,
                    &light_theme,
                    light_base.as_deref(),
                    ctx,
                ) {
                    target.on_dark_theme(dark_opt);
                }
                ctx.path.pop();
                continue;
            }
            ctx.path.push(PathPart::Key(key.as_str()));
            let field_diags = ctx.diags.len();
            let valid = if m_idx < owned_metas.len() && shape_delegates_to_setter(field.shape, v) {
                true
            } else {
                validate_value(v, field.shape, all_metas, ctx, false, 0, 1)
                    && ctx.diags.len() == field_diags
            };
            if valid && m_idx < owned_metas.len() {
                target.apply_field(m_idx, f_idx, v, ctx);
            }
            ctx.path.pop();
        }

        // Phase 3: check required fields and run semantic finalizer.
        if !ctx.is_full() {
            for &req in required {
                if ctx.is_full() {
                    break;
                }
                if obj.get(req).is_none_or(|v| v.is_null()) {
                    ctx.path.push(PathPart::Key(req));
                    let req_path = ctx.current_path();
                    ctx.push_diag(Diag::params(
                        ErrorCode::MissingRequired,
                        req_path.clone(),
                        format!("missing required field `{req_path}`"),
                    ));
                    ctx.path.pop();
                }
            }
        }
        if !ctx.is_full() {
            target.finish(obj, ctx);
        }
        ctx.diags.len() == diag_start
    });

    ctx.light_theme = saved_theme;
    ctx.light_theme_base = saved_base;
    ctx.saw_time_x_values = saved_time;
    ctx.explicit_series_symbol = saved_sym;
    ok
}

/// Evaluates a standard [`ChartBase`]-embedding chart (`[&BASE_SPEC, &chart_spec]`)
/// with optional `extra_metas` (`[&ENVELOPE_META]` or `[&CHILD_CHART_EXTRA_META, &ENVELOPE_META]`).
#[allow(clippy::too_many_arguments, dead_code)]
pub(crate) fn evaluate_chart_with_base<'doc, T: 'static>(
    base_target: &mut BaseDecodeTarget,
    chart: &mut T,
    chart_spec: &'static ObjectSpec<T>,
    on_theme: fn(&mut T, &BaseDecodeTarget),
    swap_base_into: fn(&mut T, &mut BaseDecodeTarget),
    value: &'doc serde_json::Value,
    ctx: &mut EvalCtx<'doc, '_>,
    required: &[&'static str],
    extra_metas: &[&'static ObjectMeta],
) -> bool {
    let owned_metas = [&BASE_SPEC.meta, &chart_spec.meta];
    let mut target = CorePairTarget {
        base_target,
        chart,
        chart_spec,
        on_theme_fn: on_theme,
        swap_base_into,
    };
    run_root_object(&owned_metas, extra_metas, required, value, ctx, &mut target)
}

/// Evaluates a standalone chart (`TableChart`, `MultiChart`, `MermaidChart`, or
/// other diagram charts) that does not embed [`ChartBase`].
#[allow(clippy::too_many_arguments, dead_code)]
pub(crate) fn evaluate_object_only<'doc, T: 'static>(
    chart: &mut T,
    spec: &'static ObjectSpec<T>,
    on_theme: fn(&mut T, Arc<Theme>),
    on_dark_theme: fn(&mut T, Option<Arc<Theme>>),
    value: &'doc serde_json::Value,
    ctx: &mut EvalCtx<'doc, '_>,
    required: &[&'static str],
    extra_metas: &[&'static ObjectMeta],
) -> bool {
    let owned_metas = [&spec.meta];
    let mut target = StandaloneTarget {
        chart,
        spec,
        on_theme_fn: on_theme,
        on_dark_theme_fn: on_dark_theme,
    };
    run_root_object(&owned_metas, extra_metas, required, value, ctx, &mut target)
}

/// Validates a pure metadata object against `metas` (used for legacy/pure-meta
/// sub-objects and testing).
#[allow(dead_code)]
pub(crate) fn validate_meta_only<'doc>(
    value: &'doc serde_json::Value,
    metas: &[&ObjectMeta],
    ctx: &mut EvalCtx<'doc, '_>,
) {
    with_extra_metas(metas, &[&ENVELOPE_META], |all_metas| {
        validate_object_meta(value, all_metas, ctx, false, 0, 0);
    });
}

fn validate_object_meta<'doc>(
    value: &'doc serde_json::Value,
    metas: &[&ObjectMeta],
    ctx: &mut EvalCtx<'doc, '_>,
    probe: bool,
    tree_depth: usize,
    json_depth: usize,
) -> bool {
    if ctx.is_full() || check_collection_nesting(ctx, probe, tree_depth, json_depth) == Some(true) {
        return false;
    }
    let Some(obj) = value.as_object() else {
        if !probe {
            push_not_object(ctx);
        }
        return false;
    };
    let mut all_ok = true;
    for (key, v) in obj {
        if ctx.is_full() {
            break;
        }
        let Some((_, _, field)) = lookup_field(metas, key) else {
            if probe {
                return false;
            }
            push_unknown_field(metas, key, ctx);
            all_ok = false;
            continue;
        };
        if v.is_null() {
            continue;
        }
        ctx.path.push(PathPart::Key(key.as_str()));
        let child_tree = if matches!(field.shape, ValueShape::SelfArray) {
            tree_depth.saturating_add(1)
        } else {
            tree_depth
        };
        let ok = validate_value(
            v,
            field.shape,
            metas,
            ctx,
            probe,
            child_tree,
            json_depth.saturating_add(1),
        );
        ctx.path.pop();
        if !ok {
            if probe {
                return false;
            }
            all_ok = false;
        }
    }
    all_ok
}

fn validate_array_meta<'doc>(
    value: &'doc serde_json::Value,
    metas: &[&ObjectMeta],
    ctx: &mut EvalCtx<'doc, '_>,
    probe: bool,
    tree_depth: usize,
    json_depth: usize,
) -> bool {
    if ctx.is_full() || check_collection_nesting(ctx, probe, tree_depth, json_depth) == Some(true) {
        return false;
    }
    let Some(items) = value.as_array() else {
        if !probe {
            ctx.push_expect(ErrorCode::InvalidType, || "an array of objects".to_string());
        }
        return false;
    };
    let mut all_ok = true;
    for (i, item) in items.iter().enumerate() {
        if ctx.is_full() {
            break;
        }
        ctx.path.push(PathPart::Index(i));
        let ok = validate_object_meta(
            item,
            metas,
            ctx,
            probe,
            tree_depth,
            json_depth.saturating_add(1),
        );
        ctx.path.pop();
        if !ok {
            if probe {
                return false;
            }
            all_ok = false;
        }
    }
    all_ok
}

pub(crate) fn validate_value<'doc>(
    v: &'doc serde_json::Value,
    shape: ValueShape,
    enclosing_metas: &[&ObjectMeta],
    ctx: &mut EvalCtx<'doc, '_>,
    probe: bool,
    tree_depth: usize,
    json_depth: usize,
) -> bool {
    if ctx.is_full() || check_collection_nesting(ctx, probe, tree_depth, json_depth) == Some(true) {
        return false;
    }
    match shape {
        ValueShape::Margin => {
            if v.is_number() {
                true
            } else if v.is_object() {
                validate_object_meta(
                    v,
                    &[&MARGIN_META],
                    ctx,
                    probe,
                    tree_depth,
                    json_depth.saturating_add(1),
                )
            } else {
                if !probe {
                    ctx.push_expect(ErrorCode::InvalidType, || {
                        "a number or {left, top, right, bottom}".to_string()
                    });
                }
                false
            }
        }
        ValueShape::Scale => match v {
            serde_json::Value::String(s)
                if scalars::SCALE_STRING_VALUES
                    .iter()
                    .any(|x| x.eq_ignore_ascii_case(s)) =>
            {
                true
            }
            serde_json::Value::String(_) => {
                if !probe {
                    ctx.push_expect(ErrorCode::InvalidEnum, || {
                        "\"linear\", \"log\", \"log2\", \"log10\" or {type, base}".to_string()
                    });
                }
                false
            }
            serde_json::Value::Object(_) => validate_object_meta(
                v,
                &[&SCALE_OBJ_META],
                ctx,
                probe,
                tree_depth,
                json_depth.saturating_add(1),
            ),
            _ => {
                if !probe {
                    ctx.push_expect(ErrorCode::InvalidType, || {
                        "\"linear\", \"log\", \"log2\", \"log10\" or {type, base}".to_string()
                    });
                }
                false
            }
        },
        ValueShape::Theme => match v {
            serde_json::Value::String(s) => {
                if probe {
                    ctx.registry.has_theme(s)
                } else {
                    let before = ctx.diags.len();
                    scalars::validate_theme_name_str(s, ctx);
                    ctx.diags.len() == before
                }
            }
            serde_json::Value::Object(_) => validate_object_meta(
                v,
                &[&THEME_OBJECT_SPEC.meta],
                ctx,
                probe,
                tree_depth,
                json_depth.saturating_add(1),
            ),
            _ => {
                if !probe {
                    ctx.push_expect(ErrorCode::InvalidType, || {
                        "a theme name string or inline theme object".to_string()
                    });
                }
                false
            }
        },
        ValueShape::DarkTheme => match v {
            serde_json::Value::Null => true,
            serde_json::Value::String(s) => {
                if probe {
                    ctx.registry.has_theme(s)
                } else {
                    let before = ctx.diags.len();
                    scalars::validate_theme_name_str(s, ctx);
                    ctx.diags.len() == before
                }
            }
            serde_json::Value::Object(_) => validate_object_meta(
                v,
                &[&DARK_THEME_OBJECT_SPEC.meta],
                ctx,
                probe,
                tree_depth,
                json_depth.saturating_add(1),
            ),
            _ => {
                if !probe {
                    ctx.push_expect(ErrorCode::InvalidType, || {
                        "a theme name string or inline dark_theme color object".to_string()
                    });
                }
                false
            }
        },
        ValueShape::Items(item_shape) => match v.as_array() {
            Some(items) => {
                let mut all_ok = true;
                for (i, item) in items.iter().enumerate() {
                    if ctx.is_full() {
                        break;
                    }
                    ctx.path.push(PathPart::Index(i));
                    let ok = validate_value(
                        item,
                        *item_shape,
                        enclosing_metas,
                        ctx,
                        probe,
                        tree_depth,
                        json_depth.saturating_add(1),
                    );
                    ctx.path.pop();
                    if !ok {
                        if probe {
                            return false;
                        }
                        all_ok = false;
                    }
                }
                all_ok
            }
            None => {
                if !probe {
                    ctx.push_expect(ErrorCode::InvalidType, || "an array".to_string());
                }
                false
            }
        },
        ValueShape::Tuple(shapes) => match v.as_array() {
            Some(items) if items.len() == shapes.len() => {
                let mut all_ok = true;
                for (i, (item, item_shape)) in items.iter().zip(shapes.iter()).enumerate() {
                    if ctx.is_full() {
                        break;
                    }
                    ctx.path.push(PathPart::Index(i));
                    let ok = validate_value(
                        item,
                        *item_shape,
                        enclosing_metas,
                        ctx,
                        probe,
                        tree_depth,
                        json_depth.saturating_add(1),
                    );
                    ctx.path.pop();
                    if !ok {
                        if probe {
                            return false;
                        }
                        all_ok = false;
                    }
                }
                all_ok
            }
            _ => {
                if !probe {
                    ctx.push_expect(ErrorCode::InvalidType, || {
                        format!("an array of {} items", shapes.len())
                    });
                }
                false
            }
        },
        ValueShape::AnyOf(variants) => {
            let mut probe_ctx = EvalCtx {
                mode: DecodeMode::FailFast,
                limit: 1,
                registry: ctx.registry,
                diags: Vec::new(),
                path: Vec::new(),
                light_theme: ctx.light_theme.clone(),
                light_theme_base: ctx.light_theme_base.clone(),
                saw_time_x_values: false,
                explicit_series_symbol: false,
            };
            let matched = variants.iter().any(|&k| {
                probe_ctx.diags.clear();
                probe_ctx.path.clear();
                validate_value(
                    v,
                    k,
                    enclosing_metas,
                    &mut probe_ctx,
                    true,
                    tree_depth,
                    json_depth,
                )
            });
            if matched {
                return true;
            }
            if probe {
                return false;
            }
            let preferred = if v.is_object() {
                variants.iter().find(|k| matches!(k, ValueShape::Object(_)))
            } else if v.is_array() {
                variants.iter().find(|k| {
                    matches!(
                        k,
                        ValueShape::Tuple(_)
                            | ValueShape::Items(_)
                            | ValueShape::NumberArray
                            | ValueShape::StringArray
                            | ValueShape::ColorArray
                            | ValueShape::XValues
                    )
                })
            } else if v.is_string() {
                variants.iter().find(|k| {
                    matches!(
                        k,
                        ValueShape::Enum(_) | ValueShape::Date | ValueShape::Color
                    )
                })
            } else {
                None
            };
            if let Some(branch) = preferred {
                validate_value(
                    v,
                    *branch,
                    enclosing_metas,
                    ctx,
                    false,
                    tree_depth,
                    json_depth,
                )
            } else {
                ctx.push_expect(ErrorCode::InvalidType, || {
                    let mut out = String::new();
                    for (i, k) in variants.iter().enumerate() {
                        if i > 0 {
                            out.push_str(" or ");
                        }
                        out.push_str(match k {
                            ValueShape::String => "a string",
                            ValueShape::Number => "a number",
                            ValueShape::Bool => "true/false",
                            ValueShape::Null => "null",
                            ValueShape::NumberArray => "an array of numbers",
                            ValueShape::Tuple(_) => "a tuple array",
                            ValueShape::Items(_) => "an array",
                            ValueShape::Object(_) => "an object",
                            ValueShape::Enum(_) => "an allowed name",
                            _ => "a valid value",
                        });
                    }
                    out
                });
                false
            }
        }
        ValueShape::Object(meta) => validate_object_meta(
            v,
            &[meta],
            ctx,
            probe,
            tree_depth,
            json_depth.saturating_add(1),
        ),
        ValueShape::ArrayOf(meta) => validate_array_meta(
            v,
            &[meta],
            ctx,
            probe,
            tree_depth,
            json_depth.saturating_add(1),
        ),
        ValueShape::SelfArray => validate_array_meta(
            v,
            enclosing_metas,
            ctx,
            probe,
            tree_depth,
            json_depth.saturating_add(1),
        ),
        leaf => {
            if probe {
                let mut probe_ctx = EvalCtx {
                    mode: DecodeMode::FailFast,
                    limit: 1,
                    registry: ctx.registry,
                    diags: Vec::new(),
                    path: Vec::new(),
                    light_theme: ctx.light_theme.clone(),
                    light_theme_base: ctx.light_theme_base.clone(),
                    saw_time_x_values: false,
                    explicit_series_symbol: false,
                };
                validate_leaf_shape(v, leaf, &mut probe_ctx)
            } else {
                validate_leaf_shape(v, leaf, ctx)
            }
        }
    }
}

// ── 2. Repair Mode ──────────────────────────────────────────────────────────

fn unique_typo_target<'a>(metas: &[&'a ObjectMeta], key: &str) -> Option<&'a str> {
    let mut seen: Vec<&'a str> = Vec::new();
    let mut match_candidate: Option<&'a str> = None;
    for meta in metas {
        for field in meta.fields {
            if seen.contains(&field.name) {
                continue;
            }
            seen.push(field.name);
            let dist = edit_distance(field.name, key);
            if (1..=2).contains(&dist) {
                if match_candidate.is_some() {
                    return None;
                }
                match_candidate = Some(field.name);
            }
        }
    }
    match_candidate
}

struct RepairEnv<'a> {
    opts: &'a RepairOptions,
    registry: &'a dyn RegistryLookup,
}

fn repair_object_value<'a>(
    chart_type: Option<&str>,
    value: &mut serde_json::Value,
    metas: &[&'a ObjectMeta],
    path: &mut Vec<PathPart<'a>>,
    fixes: &mut Vec<AppliedFix>,
    env: &RepairEnv<'_>,
    depth: usize,
) {
    let opts = env.opts;
    if fixes.len() >= opts.max_fixes || depth > MAX_REPAIR_DEPTH {
        return;
    }
    let Some(old_map) = value.as_object() else {
        return;
    };

    let mut target_counts: HashMap<&'a str, usize> = HashMap::new();
    let mut proposals: Vec<Option<&'a str>> = Vec::with_capacity(old_map.len());
    for key in old_map.keys() {
        if lookup_field(metas, key).is_some() {
            proposals.push(None);
            continue;
        }
        let target = unique_typo_target(metas, key).filter(|t| !old_map.contains_key(*t));
        if let Some(t) = target {
            *target_counts.entry(t).or_insert(0) += 1;
        }
        proposals.push(target);
    }

    let base_path = format_path(path);
    let mut owned_entries: Vec<(String, serde_json::Value)> = Vec::with_capacity(old_map.len());
    for ((orig_key, orig_val), proposal) in old_map.iter().zip(proposals) {
        let mut key_out = orig_key.clone();
        let mut val_out = orig_val.clone();
        if let Some(target) = proposal
            && target_counts.get(target).copied() == Some(1)
            && fixes.len() < opts.max_fixes
        {
            let full_from = join_path(&base_path, orig_key);
            fixes.push(AppliedFix::json(
                "rename_field",
                full_from.clone(),
                orig_key.clone(),
                target.to_string(),
                format!("renamed unknown field `{full_from}` to `{target}`"),
            ));
            key_out = target.to_string();
        }
        if !val_out.is_null()
            && fixes.len() < opts.max_fixes
            && let Some((_, _, field)) = lookup_field(metas, &key_out)
        {
            path.push(PathPart::Key(field.name));
            if matches!(field.shape, ValueShape::SelfArray) {
                repair_array_of_value(None, &mut val_out, metas, path, fixes, env, depth + 1);
            } else {
                repair_value(&mut val_out, field.shape, path, fixes, env, depth + 1);
            }
            path.pop();
        }
        owned_entries.push((key_out, val_out));
    }

    if opts.repair_diagram_source
        && fixes.len() < opts.max_fixes
        && let Some(ct) = chart_type
        && let Some(lang) = DiagramLanguage::from_chart_type(ct)
    {
        for (k, v) in &mut owned_entries {
            if k == "source"
                && let serde_json::Value::String(src) = v
                && fixes.len() < opts.max_fixes
            {
                let src_path = join_path(&base_path, "source");
                let repaired_src =
                    repair_diagram_text(lang, src, opts.max_fixes, fixes, Some(&src_path));
                if repaired_src != *src {
                    *v = serde_json::Value::String(repaired_src);
                }
            }
        }
    }

    let mut new_map = serde_json::Map::with_capacity(owned_entries.len());
    for (k, v) in owned_entries {
        new_map.insert(k, v);
    }
    *value = serde_json::Value::Object(new_map);
}

fn repair_array_of_value<'a>(
    chart_type: Option<&str>,
    value: &mut serde_json::Value,
    metas: &[&'a ObjectMeta],
    path: &mut Vec<PathPart<'a>>,
    fixes: &mut Vec<AppliedFix>,
    env: &RepairEnv<'_>,
    depth: usize,
) {
    let opts = env.opts;
    if fixes.len() >= opts.max_fixes || depth > MAX_REPAIR_DEPTH {
        return;
    }
    let Some(items) = value.as_array_mut() else {
        return;
    };
    for (i, item) in items.iter_mut().enumerate() {
        if fixes.len() >= opts.max_fixes {
            break;
        }
        path.push(PathPart::Index(i));
        repair_object_value(chart_type, item, metas, path, fixes, env, depth + 1);
        path.pop();
    }
}

fn repair_value<'a>(
    value: &mut serde_json::Value,
    shape: ValueShape,
    path: &mut Vec<PathPart<'a>>,
    fixes: &mut Vec<AppliedFix>,
    env: &RepairEnv<'_>,
    depth: usize,
) {
    let opts = env.opts;
    let registry = env.registry;
    if fixes.len() >= opts.max_fixes || depth > MAX_REPAIR_DEPTH || value.is_null() {
        return;
    }
    match shape {
        ValueShape::Number => {
            if let Some(s) = value.as_str()
                && let Some(num) = scalars::parse_strict_number(s)
            {
                let new_val = serde_json::Value::Number(num);
                if scalars::push_json_fix(
                    fixes,
                    opts.max_fixes,
                    "number_from_string",
                    path,
                    value,
                    &new_val,
                    format!("converted numeric string `{}` to number", format_path(path)),
                ) {
                    *value = new_val;
                }
            }
        }
        ValueShape::Size => {
            if let Some(s) = value.as_str()
                && let Some(num) = scalars::parse_strict_number(s)
                && num.as_f64().is_some_and(|x| x.is_finite() && x > 0.0)
            {
                let new_val = serde_json::Value::Number(num);
                if scalars::push_json_fix(
                    fixes,
                    opts.max_fixes,
                    "number_from_string",
                    path,
                    value,
                    &new_val,
                    format!(
                        "converted positive numeric string `{}` to number",
                        format_path(path)
                    ),
                ) {
                    *value = new_val;
                }
            }
        }
        ValueShape::NonNegative => {
            if let Some(s) = value.as_str()
                && let Some(num) = scalars::parse_strict_number(s)
                && num.as_f64().is_some_and(|x| x.is_finite() && x >= 0.0)
            {
                let new_val = serde_json::Value::Number(num);
                if scalars::push_json_fix(
                    fixes,
                    opts.max_fixes,
                    "number_from_string",
                    path,
                    value,
                    &new_val,
                    format!(
                        "converted non-negative numeric string `{}` to number",
                        format_path(path)
                    ),
                ) {
                    *value = new_val;
                }
            }
        }
        ValueShape::Uint => {
            if let Some(s) = value.as_str()
                && let Some(n) = scalars::parse_strict_uint(s)
            {
                let new_val = serde_json::Value::Number(serde_json::Number::from(n));
                if scalars::push_json_fix(
                    fixes,
                    opts.max_fixes,
                    "number_from_string",
                    path,
                    value,
                    &new_val,
                    format!(
                        "converted integer string `{}` to integer",
                        format_path(path)
                    ),
                ) {
                    *value = new_val;
                }
            }
        }
        ValueShape::Count => {
            if let Some(s) = value.as_str()
                && let Some(n) = scalars::parse_strict_uint(s).filter(|&n| n <= MAX_COUNT)
            {
                let new_val = serde_json::Value::Number(serde_json::Number::from(n));
                if scalars::push_json_fix(
                    fixes,
                    opts.max_fixes,
                    "number_from_string",
                    path,
                    value,
                    &new_val,
                    format!(
                        "converted integer string `{}` to integer",
                        format_path(path)
                    ),
                ) {
                    *value = new_val;
                }
            }
        }
        ValueShape::Index => {
            if let Some(s) = value.as_str()
                && let Some(n) = scalars::parse_strict_uint(s).filter(|&n| n <= MAX_INDEX)
            {
                let new_val = serde_json::Value::Number(serde_json::Number::from(n));
                if scalars::push_json_fix(
                    fixes,
                    opts.max_fixes,
                    "number_from_string",
                    path,
                    value,
                    &new_val,
                    format!("converted index string `{}` to integer", format_path(path)),
                ) {
                    *value = new_val;
                }
            }
        }
        ValueShape::IntRange(min, max) => {
            if let Some(s) = value.as_str()
                && let Some(n) = scalars::parse_strict_uint(s).filter(|n| (min..=max).contains(n))
            {
                let new_val = serde_json::Value::Number(serde_json::Number::from(n));
                if scalars::push_json_fix(
                    fixes,
                    opts.max_fixes,
                    "number_from_string",
                    path,
                    value,
                    &new_val,
                    format!(
                        "converted integer string `{}` to integer",
                        format_path(path)
                    ),
                ) {
                    *value = new_val;
                }
            }
        }
        ValueShape::NumberRange(min, max) => {
            if let Some(s) = value.as_str()
                && let Some(num) = scalars::parse_strict_number(s)
                && num
                    .as_f64()
                    .is_some_and(|x| x.is_finite() && (min..=max).contains(&x))
            {
                let new_val = serde_json::Value::Number(num);
                if scalars::push_json_fix(
                    fixes,
                    opts.max_fixes,
                    "number_from_string",
                    path,
                    value,
                    &new_val,
                    format!("converted numeric string `{}` to number", format_path(path)),
                ) {
                    *value = new_val;
                }
            }
        }
        ValueShape::Bool => {
            if let Some(s) = value.as_str() {
                let t = s.trim();
                let parsed = if t.eq_ignore_ascii_case("true") {
                    Some(true)
                } else if t.eq_ignore_ascii_case("false") {
                    Some(false)
                } else {
                    None
                };
                if let Some(b) = parsed {
                    let new_val = serde_json::Value::Bool(b);
                    if scalars::push_json_fix(
                        fixes,
                        opts.max_fixes,
                        "bool_from_string",
                        path,
                        value,
                        &new_val,
                        format!(
                            "converted boolean string `{}` to boolean",
                            format_path(path)
                        ),
                    ) {
                        *value = new_val;
                    }
                }
            }
        }
        ValueShape::ThemeName => {
            if let Some(s) = value.as_str()
                && let Some(canon) = scalars::repair_theme_name(s, registry)
            {
                let new_val = serde_json::Value::String(canon.clone());
                if scalars::push_json_fix(
                    fixes,
                    opts.max_fixes,
                    "normalize_enum_case",
                    path,
                    value,
                    &new_val,
                    format!("normalized theme name `{}` to `{canon}`", format_path(path)),
                ) {
                    *value = new_val;
                }
            }
        }
        ValueShape::Theme => match value {
            serde_json::Value::String(s) => {
                if let Some(canon) = scalars::repair_theme_name(s, registry) {
                    let new_val = serde_json::Value::String(canon.clone());
                    if scalars::push_json_fix(
                        fixes,
                        opts.max_fixes,
                        "normalize_enum_case",
                        path,
                        value,
                        &new_val,
                        format!("normalized theme name `{}` to `{canon}`", format_path(path)),
                    ) {
                        *value = new_val;
                    }
                }
            }
            serde_json::Value::Object(_) => {
                repair_object_value(
                    None,
                    value,
                    &[&THEME_OBJECT_SPEC.meta],
                    path,
                    fixes,
                    env,
                    depth + 1,
                );
            }
            _ => {}
        },
        ValueShape::DarkTheme => match value {
            serde_json::Value::String(s) => {
                if let Some(canon) = scalars::repair_theme_name(s, registry) {
                    let new_val = serde_json::Value::String(canon.clone());
                    if scalars::push_json_fix(
                        fixes,
                        opts.max_fixes,
                        "normalize_enum_case",
                        path,
                        value,
                        &new_val,
                        format!("normalized theme name `{}` to `{canon}`", format_path(path)),
                    ) {
                        *value = new_val;
                    }
                }
            }
            serde_json::Value::Object(_) => {
                repair_object_value(
                    None,
                    value,
                    &[&DARK_THEME_OBJECT_SPEC.meta],
                    path,
                    fixes,
                    env,
                    depth + 1,
                );
            }
            _ => {}
        },
        ValueShape::Color => {
            if let Some(s) = value.as_str()
                && let Some(fixed) = scalars::repair_bare_hex_color(s)
            {
                let new_val = serde_json::Value::String(fixed);
                if scalars::push_json_fix(
                    fixes,
                    opts.max_fixes,
                    "prepend_color_hash",
                    path,
                    value,
                    &new_val,
                    format!("prepended `#` to hex color `{}`", format_path(path)),
                ) {
                    *value = new_val;
                }
            }
        }
        ValueShape::ColorArray => {
            if let Some(items) = value.as_array_mut() {
                for (i, item) in items.iter_mut().enumerate() {
                    if fixes.len() >= opts.max_fixes {
                        break;
                    }
                    path.push(PathPart::Index(i));
                    repair_value(item, ValueShape::Color, path, fixes, env, depth + 1);
                    path.pop();
                }
            }
        }
        ValueShape::NumberArray => {
            if let Some(items) = value.as_array_mut() {
                for (i, item) in items.iter_mut().enumerate() {
                    if fixes.len() >= opts.max_fixes {
                        break;
                    }
                    path.push(PathPart::Index(i));
                    repair_value(item, ValueShape::Number, path, fixes, env, depth + 1);
                    path.pop();
                }
            }
        }
        ValueShape::Enum(values) => {
            if let Some(s) = value.as_str()
                && let Some(canon) = scalars::canonical_enum_match(values, s)
            {
                let new_val = serde_json::Value::String(canon.to_string());
                if scalars::push_json_fix(
                    fixes,
                    opts.max_fixes,
                    "normalize_enum_case",
                    path,
                    value,
                    &new_val,
                    format!("normalized enum `{}` to `{canon}`", format_path(path)),
                ) {
                    *value = new_val;
                }
            }
        }
        ValueShape::Margin => {
            if value.is_string() {
                repair_value(value, ValueShape::Number, path, fixes, env, depth + 1);
            } else if value.is_object() {
                repair_object_value(None, value, &[&MARGIN_META], path, fixes, env, depth + 1);
            }
        }
        ValueShape::Scale => {
            if value.is_string() {
                repair_value(
                    value,
                    ValueShape::Enum(scalars::SCALE_STRING_VALUES),
                    path,
                    fixes,
                    env,
                    depth + 1,
                );
            } else if value.is_object() {
                repair_object_value(None, value, &[&SCALE_OBJ_META], path, fixes, env, depth + 1);
            }
        }
        ValueShape::XValue => {
            if !scalars::validate_x_value(value) {
                repair_value(value, ValueShape::Number, path, fixes, env, depth + 1);
            }
        }
        ValueShape::XValues => {
            if let Some(items) = value.as_array_mut() {
                for (i, item) in items.iter_mut().enumerate() {
                    if fixes.len() >= opts.max_fixes {
                        break;
                    }
                    path.push(PathPart::Index(i));
                    repair_value(item, ValueShape::XValue, path, fixes, env, depth + 1);
                    path.pop();
                }
            }
        }
        ValueShape::MarkValue => {
            if let Some(s) = value.as_str() {
                if let Some(canon) = scalars::canonical_enum_match(scalars::MARK_VALUE_ENUMS, s) {
                    let new_val = serde_json::Value::String(canon.to_string());
                    if scalars::push_json_fix(
                        fixes,
                        opts.max_fixes,
                        "normalize_enum_case",
                        path,
                        value,
                        &new_val,
                        format!("normalized mark value `{}` to `{canon}`", format_path(path)),
                    ) {
                        *value = new_val;
                    }
                } else if !scalars::MARK_VALUE_ENUMS
                    .iter()
                    .any(|k| k.eq_ignore_ascii_case(s))
                {
                    repair_value(value, ValueShape::Number, path, fixes, env, depth + 1);
                }
            }
        }
        ValueShape::Items(item_shape) => {
            if let Some(items) = value.as_array_mut() {
                for (i, item) in items.iter_mut().enumerate() {
                    if fixes.len() >= opts.max_fixes {
                        break;
                    }
                    path.push(PathPart::Index(i));
                    repair_value(item, *item_shape, path, fixes, env, depth + 1);
                    path.pop();
                }
            }
        }
        ValueShape::Tuple(shapes) => {
            if let Some(items) = value.as_array_mut()
                && items.len() == shapes.len()
            {
                for (i, (item, item_shape)) in items.iter_mut().zip(shapes.iter()).enumerate() {
                    if fixes.len() >= opts.max_fixes {
                        break;
                    }
                    path.push(PathPart::Index(i));
                    repair_value(item, *item_shape, path, fixes, env, depth + 1);
                    path.pop();
                }
            }
        }
        ValueShape::AnyOf(variants) => {
            if value.is_string() && variants.iter().any(|k| matches!(k, ValueShape::String)) {
                return;
            }
            if value.is_string()
                && let Some(&enum_shape @ ValueShape::Enum(_)) =
                    variants.iter().find(|k| matches!(k, ValueShape::Enum(_)))
            {
                let before_len = fixes.len();
                repair_value(value, enum_shape, path, fixes, env, depth + 1);
                if fixes.len() > before_len {
                    return;
                }
            }
            let mut probe_ctx = EvalCtx::new(DecodeMode::FailFast, registry);
            let already_valid = variants.iter().any(|&k| {
                probe_ctx.diags.clear();
                probe_ctx.path.clear();
                validate_value(value, k, &[], &mut probe_ctx, true, 0, depth)
            });
            if already_valid {
                return;
            }
            let branch = if value.is_object() {
                variants.iter().find(|k| matches!(k, ValueShape::Object(_)))
            } else if value.is_array() {
                variants.iter().find(|k| {
                    matches!(
                        k,
                        ValueShape::Tuple(_)
                            | ValueShape::Items(_)
                            | ValueShape::NumberArray
                            | ValueShape::StringArray
                            | ValueShape::ColorArray
                            | ValueShape::XValues
                    )
                })
            } else if value.is_string() {
                variants.iter().find(|k| {
                    matches!(
                        k,
                        ValueShape::Bool
                            | ValueShape::Number
                            | ValueShape::Size
                            | ValueShape::NonNegative
                            | ValueShape::Uint
                            | ValueShape::Count
                            | ValueShape::Index
                            | ValueShape::IntRange(_, _)
                            | ValueShape::NumberRange(_, _)
                            | ValueShape::Color
                    )
                })
            } else {
                None
            };
            if let Some(&target_shape) = branch {
                repair_value(value, target_shape, path, fixes, env, depth + 1);
            }
        }
        ValueShape::Object(meta) => {
            repair_object_value(None, value, &[meta], path, fixes, env, depth + 1);
        }
        ValueShape::ArrayOf(meta) => {
            repair_array_of_value(None, value, &[meta], path, fixes, env, depth + 1);
        }
        ValueShape::Null
        | ValueShape::String
        | ValueShape::Date
        | ValueShape::GeoJson
        | ValueShape::Array
        | ValueShape::ChildCharts
        | ValueShape::StringArray
        | ValueShape::SelfArray
        | ValueShape::ScalarMap => {}
    }
}

/// Repairs a parsed chart options document using static [`ObjectMeta`] tables.
#[allow(dead_code)]
pub(crate) fn repair_chart(
    chart_type: &str,
    metas: &[&ObjectMeta],
    options: &serde_json::Value,
    repair_options: &RepairOptions,
    registry: &dyn RegistryLookup,
    child_metas_for: fn(&str) -> Result<&'static [&'static ObjectMeta]>,
) -> (serde_json::Value, Vec<AppliedFix>) {
    let mut repaired = options.clone();
    let mut fixes = Vec::new();
    let env = RepairEnv {
        opts: repair_options,
        registry,
    };
    with_extra_metas(metas, &[&ENVELOPE_META], |all_metas| {
        let mut path = Vec::new();
        repair_object_value(
            Some(chart_type),
            &mut repaired,
            all_metas,
            &mut path,
            &mut fixes,
            &env,
            0,
        );
    });

    if chart_type == "multi"
        && fixes.len() < repair_options.max_fixes
        && let Some(children) = repaired
            .get_mut("child_charts")
            .and_then(|v| v.as_array_mut())
    {
        for (i, child) in children.iter_mut().enumerate() {
            if fixes.len() >= repair_options.max_fixes {
                break;
            }
            if !child.is_object() {
                continue;
            }
            let mut resolved_type = "bar".to_string();
            if let Some(obj) = child.as_object_mut()
                && let Some(type_val) = obj.get_mut("type")
                && let Some(raw_type) = type_val.as_str().map(str::to_string)
                && !raw_type.is_empty()
            {
                if CHILD_CHART_TYPES.contains(&raw_type.as_str()) {
                    resolved_type = raw_type;
                } else if let Some(canon) =
                    scalars::canonical_enum_match(CHILD_CHART_TYPES, &raw_type)
                {
                    if fixes.len() < repair_options.max_fixes {
                        let type_path = [
                            PathPart::Key("child_charts"),
                            PathPart::Index(i),
                            PathPart::Key("type"),
                        ];
                        let new_val = serde_json::Value::String(canon.to_string());
                        if scalars::push_json_fix(
                            &mut fixes,
                            repair_options.max_fixes,
                            "normalize_enum_case",
                            &type_path,
                            type_val,
                            &new_val,
                            format!("normalized enum `{}` to `{canon}`", format_path(&type_path)),
                        ) {
                            *type_val = new_val;
                        }
                    }
                    resolved_type = canon.to_string();
                } else {
                    continue;
                }
            }

            if let Ok(child_metas) = child_metas_for(&resolved_type) {
                with_extra_metas(
                    child_metas,
                    &[&CHILD_CHART_EXTRA_META, &ENVELOPE_META],
                    |all_child_metas| {
                        let mut child_path =
                            vec![PathPart::Key("child_charts"), PathPart::Index(i)];
                        repair_object_value(
                            Some(&resolved_type),
                            child,
                            all_child_metas,
                            &mut child_path,
                            &mut fixes,
                            &env,
                            1,
                        );
                    },
                );
            }
        }
    }
    let _ = lookup_chart_entry;
    (repaired, fixes)
}

// ── 3. Draft 2020-12 JSON Schema Builder ────────────────────────────────────

#[derive(Clone, Copy)]
enum Filter {
    All,
    Essential,
}

fn has_descendant_essential(shape: ValueShape, chart_id: ChartId) -> bool {
    match shape {
        ValueShape::Object(meta) | ValueShape::ArrayOf(meta) => meta
            .fields
            .iter()
            .any(|f| f.essential.has(chart_id) || has_descendant_essential(f.shape, chart_id)),
        _ => false,
    }
}

fn keep_field(field: &FieldMeta, chart_id: ChartId, filter: Filter) -> Option<Filter> {
    match filter {
        Filter::All => Some(Filter::All),
        Filter::Essential => {
            if field.essential.has(chart_id) {
                Some(Filter::All)
            } else if has_descendant_essential(field.shape, chart_id) {
                Some(Filter::Essential)
            } else {
                None
            }
        }
    }
}

struct SchemaBuilder {
    chart_id: ChartId,
    chart_type: &'static str,
    level: SchemaLevel,
    uses_tree_node: bool,
}

impl SchemaBuilder {
    fn object_properties(
        &mut self,
        metas: &[&ObjectMeta],
        doc_parent: &str,
        filter: Filter,
    ) -> serde_json::Map<String, serde_json::Value> {
        let reference = crate::charts::schema_doc::reference();
        let mut properties = serde_json::Map::new();
        for meta in metas {
            let eff_parent = if doc_parent.is_empty() {
                meta.doc_section
            } else {
                doc_parent
            };
            for field in meta.fields {
                let Some(inner_filter) = keep_field(field, self.chart_id, filter) else {
                    continue;
                };
                let mut prop = self.shape_schema(field.shape, inner_filter);
                let row = reference
                    .row(self.chart_type, eff_parent, field.name)
                    .or_else(|| {
                        meta.doc_fallback
                            .and_then(|(c, p)| reference.row(c, p, field.name))
                    });
                if let Some(obj) = prop.as_object_mut()
                    && let Some(row) = row
                {
                    let mut description = crate::charts::schema_doc::plain(row.description);
                    match field.default {
                        DefaultMeta::None => {}
                        DefaultMeta::Theme => {
                            description.push_str(" Default: from the theme.");
                        }
                        DefaultMeta::Auto => {
                            description.push_str(" Default: sized to the content.");
                        }
                        DefaultMeta::Bool(b) => {
                            obj.insert("default".to_string(), serde_json::Value::Bool(b));
                        }
                        DefaultMeta::Int(i) => {
                            obj.insert("default".to_string(), serde_json::json!(i));
                        }
                        DefaultMeta::Float(f) => {
                            obj.insert("default".to_string(), serde_json::json!(f));
                        }
                        DefaultMeta::Str(s) => {
                            obj.insert(
                                "default".to_string(),
                                serde_json::Value::String(s.to_string()),
                            );
                        }
                        DefaultMeta::Json(raw) => {
                            if let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) {
                                obj.insert("default".to_string(), val);
                            }
                        }
                    }
                    obj.insert(
                        "description".to_string(),
                        serde_json::Value::String(description),
                    );
                }
                properties.insert(field.name.to_string(), prop);
            }
        }
        properties
    }

    fn object_schema(&mut self, meta: &ObjectMeta, filter: Filter) -> serde_json::Value {
        let props = self.object_properties(&[meta], meta.doc_section, filter);
        serde_json::json!({
            "type": "object",
            "properties": props,
            "additionalProperties": matches!(filter, Filter::Essential),
        })
    }

    fn child_charts_schema(&self) -> serde_json::Value {
        let reference = crate::charts::schema_doc::reference();
        let describe = |key: &str| {
            reference
                .row("multi", "child_charts", key)
                .map(|row| crate::charts::schema_doc::plain(row.description))
                .unwrap_or_default()
        };
        let mut props = serde_json::Map::new();
        props.insert(
            "type".to_string(),
            serde_json::json!({
                "type": "string",
                "enum": CHILD_CHART_TYPES,
                "default": "bar",
                "description": describe("type"),
            }),
        );
        if self.level == SchemaLevel::Full {
            props.insert(
                "x".to_string(),
                serde_json::json!({"type": "number", "description": describe("x")}),
            );
            props.insert(
                "y".to_string(),
                serde_json::json!({"type": "number", "description": describe("y")}),
            );
        }
        props.insert(
            "col_span".to_string(),
            serde_json::json!({
                "type": "integer",
                "minimum": 0,
                "maximum": MAX_COUNT,
                "default": 1,
                "description": describe("col_span"),
            }),
        );
        props.insert(
            "row_span".to_string(),
            serde_json::json!({
                "type": "integer",
                "minimum": 0,
                "maximum": MAX_COUNT,
                "default": 1,
                "description": describe("row_span"),
            }),
        );
        serde_json::json!({
            "type": "array",
            "items": {
                "type": "object",
                "description": "Options of a child chart of `type` (defaults to `bar`). Fetch that child type's schema with chart_json_schema_with(type, SchemaLevel::Essential) (or Full).",
                "properties": props,
                "additionalProperties": true
            }
        })
    }

    fn shape_schema(&mut self, shape: ValueShape, filter: Filter) -> serde_json::Value {
        let color = || serde_json::json!({"type": "string", "pattern": scalars::COLOR_PATTERN});
        match shape {
            ValueShape::Number => serde_json::json!({"type": "number"}),
            ValueShape::Size => serde_json::json!({"type": "number", "exclusiveMinimum": 0}),
            ValueShape::NonNegative => serde_json::json!({"type": "number", "minimum": 0}),
            ValueShape::Uint => serde_json::json!({"type": "integer", "minimum": 0}),
            ValueShape::Count => {
                serde_json::json!({"type": "integer", "minimum": 0, "maximum": MAX_COUNT})
            }
            ValueShape::Index => {
                serde_json::json!({"type": "integer", "minimum": 0, "maximum": super::MAX_INDEX})
            }
            ValueShape::IntRange(min, max) => {
                serde_json::json!({"type": "integer", "minimum": min, "maximum": max})
            }
            ValueShape::NumberRange(min, max) => {
                serde_json::json!({"type": "number", "minimum": min, "maximum": max})
            }
            ValueShape::Bool => serde_json::json!({"type": "boolean"}),
            ValueShape::Null => serde_json::json!({"type": "null"}),
            ValueShape::String => serde_json::json!({"type": "string"}),
            ValueShape::ThemeName => serde_json::json!({
                "type": "string",
                "enum": crate::charts::theme::list_themes(),
            }),
            ValueShape::Theme => {
                let object_schema = if self.level == SchemaLevel::Essential {
                    serde_json::json!({
                        "type": "object",
                        "additionalProperties": true,
                    })
                } else {
                    self.object_schema(&THEME_OBJECT_SPEC.meta, Filter::All)
                };
                serde_json::json!({
                    "oneOf": [
                        {
                            "type": "string",
                            "enum": crate::charts::theme::list_themes(),
                        },
                        object_schema,
                    ]
                })
            }
            ValueShape::DarkTheme => {
                let object_schema = if self.level == SchemaLevel::Essential {
                    serde_json::json!({
                        "type": "object",
                        "additionalProperties": true,
                    })
                } else {
                    self.object_schema(&DARK_THEME_OBJECT_SPEC.meta, Filter::All)
                };
                serde_json::json!({
                    "oneOf": [
                        {
                            "type": "string",
                            "enum": crate::charts::theme::list_themes(),
                        },
                        object_schema,
                    ]
                })
            }
            ValueShape::Date => serde_json::json!({
                "type": "string",
                "format": "date",
                "pattern": r"^\d{4}-\d{1,2}-\d{1,2}$"
            }),
            ValueShape::Color => color(),
            ValueShape::Enum(values) => serde_json::json!({"type": "string", "enum": values}),
            ValueShape::Margin => scalars::margin_schema(),
            ValueShape::Scale => scalars::scale_schema(),
            ValueShape::GeoJson => serde_json::json!({
                "oneOf": [{"type": "object"}, {"type": "string"}]
            }),
            ValueShape::Array => serde_json::json!({"type": "array"}),
            ValueShape::ChildCharts => self.child_charts_schema(),
            ValueShape::Items(item) => serde_json::json!({
                "type": "array",
                "items": self.shape_schema(*item, filter),
            }),
            ValueShape::Tuple(items) => {
                let prefix: Vec<_> = items
                    .iter()
                    .map(|k| self.shape_schema(*k, filter))
                    .collect();
                serde_json::json!({
                    "type": "array",
                    "prefixItems": prefix,
                    "minItems": items.len(),
                    "maxItems": items.len(),
                    "items": false,
                })
            }
            ValueShape::AnyOf(variants) => {
                let schemas: Vec<_> = variants
                    .iter()
                    .map(|k| self.shape_schema(*k, filter))
                    .collect();
                serde_json::json!({"anyOf": schemas})
            }
            ValueShape::NumberArray => serde_json::json!({
                "type": "array",
                "items": {"type": ["number", "null"]}
            }),
            ValueShape::StringArray => serde_json::json!({
                "type": "array",
                "items": {"type": "string"}
            }),
            ValueShape::ColorArray => serde_json::json!({
                "type": "array",
                "items": {"anyOf": [color(), {"type": "null"}]}
            }),
            ValueShape::MarkValue => serde_json::json!({
                "oneOf": [
                    {"type": "number"},
                    {"type": "string", "enum": ["average", "min", "max"]}
                ]
            }),
            ValueShape::XValue => serde_json::json!({
                "type": ["number", "string"],
                "description": "Numeric x value or date / date-time string (e.g. \"2024-01-05\")."
            }),
            ValueShape::XValues => serde_json::json!({
                "type": "array",
                "items": {"type": ["number", "string", "null"]}
            }),
            ValueShape::Object(meta) => self.object_schema(meta, filter),
            ValueShape::ArrayOf(meta) => {
                if let Some(def_name) = meta.schema_def {
                    self.uses_tree_node = true;
                    serde_json::json!({
                        "type": "array",
                        "items": {"$ref": format!("#/$defs/{def_name}")}
                    })
                } else {
                    let items = self.object_schema(meta, filter);
                    serde_json::json!({"type": "array", "items": items})
                }
            }
            ValueShape::SelfArray => {
                self.uses_tree_node = true;
                serde_json::json!({"type": "array", "items": {"$ref": "#/$defs/tree_node"}})
            }
            ValueShape::ScalarMap => serde_json::json!({
                "type": "object",
                "additionalProperties": {"type": ["string", "number", "boolean"]}
            }),
        }
    }
}

/// Builds a Draft 2020-12 JSON Schema for `chart_id` from its static [`ObjectMeta`] list.
#[allow(clippy::too_many_arguments, dead_code)]
pub(crate) fn build_json_schema(
    chart_id: ChartId,
    title: &'static str,
    fallback_description: &'static str,
    metas: &[&ObjectMeta],
    required: &[&'static str],
    example: Option<serde_json::Value>,
    level: SchemaLevel,
) -> serde_json::Value {
    let chart_type = chart_id.slug();
    let reference = crate::charts::schema_doc::reference();
    let mut builder = SchemaBuilder {
        chart_id,
        chart_type,
        level,
        uses_tree_node: false,
    };
    let filter = match level {
        SchemaLevel::Full => Filter::All,
        SchemaLevel::Essential => Filter::Essential,
    };
    let properties = builder.object_properties(metas, "", filter);

    let mut description = reference
        .intro(chart_type)
        .map(crate::charts::schema_doc::plain)
        .unwrap_or_else(|| fallback_description.to_string());
    if level == SchemaLevel::Essential {
        description.push_str(
            " Only the essential keys are listed; every other key of the full schema is accepted as well.",
        );
    }

    let mut root = serde_json::Map::new();
    root.insert(
        "$schema".to_string(),
        "https://json-schema.org/draft/2020-12/schema".into(),
    );
    root.insert("title".to_string(), title.into());
    root.insert("description".to_string(), description.into());
    root.insert("type".to_string(), "object".into());
    root.insert(
        "properties".to_string(),
        serde_json::Value::Object(properties),
    );
    if !required.is_empty() {
        root.insert("required".to_string(), serde_json::json!(required));
    }
    root.insert(
        "additionalProperties".to_string(),
        serde_json::Value::Bool(level == SchemaLevel::Essential),
    );
    if let Some(ex) = example {
        root.insert("examples".to_string(), serde_json::json!([ex]));
    }
    if builder.uses_tree_node {
        let tree_props =
            builder.object_properties(&[&TREE_NODE_META], TREE_NODE_META.doc_section, Filter::All);
        root.insert(
            "$defs".to_string(),
            serde_json::json!({
                "tree_node": {
                    "type": "object",
                    "description": "Recursive hierarchical tree node.",
                    "properties": tree_props,
                    "additionalProperties": false
                }
            }),
        );
    }
    serde_json::Value::Object(root)
}
