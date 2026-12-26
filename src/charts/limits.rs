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

//! Crate-internal thread-local resource limits and layout work budget guard
//! (`R-30`, `R-31`).
//!
//! [`LimitsGuard`] installs an active [`RenderLimits`] and cumulative
//! counters (`nodes`, `edges`, `work`) for the lifetime of a `*_with_limits`
//! call on the current thread. Re-entrant calls (for example, [`crate::MultiChart`]
//! children) increment the guard depth and share the same outer limits and
//! counters, clearing cleanly on drop (including early error returns or unwind).

use std::cell::RefCell;

use super::diag::{Diag, DiagResult};
use super::error::{Error, Result};
use super::error_codes::FeatureTag;
use super::schema::RenderLimits;

struct ActiveLimits {
    limits: RenderLimits,
    nodes: usize,
    edges: usize,
    work: u64,
    guard_depth: usize,
    skip_structural_charge: usize,
    tripped_feature: Option<FeatureTag>,
}

thread_local! {
    static ACTIVE_LIMITS: RefCell<Option<ActiveLimits>> = const { RefCell::new(None) };
}

/// Re-entrant RAII scope guard activating `RenderLimits` on the current thread.
pub(crate) struct LimitsGuard {
    _private: (),
}

impl LimitsGuard {
    /// Activates `limits` on the current thread, or increments the nesting
    /// depth of an existing outer guard so cumulative budgets are shared.
    pub(crate) fn enter(limits: &RenderLimits) -> Self {
        ACTIVE_LIMITS.with(|cell| {
            let mut slot = cell.borrow_mut();
            match slot.as_mut() {
                Some(active) => {
                    active.guard_depth += 1;
                }
                None => {
                    *slot = Some(ActiveLimits {
                        limits: limits.clone(),
                        nodes: 0,
                        edges: 0,
                        work: 0,
                        guard_depth: 1,
                        skip_structural_charge: 0,
                        tripped_feature: None,
                    });
                }
            }
        });
        Self { _private: () }
    }
}

impl Drop for LimitsGuard {
    fn drop(&mut self) {
        ACTIVE_LIMITS.with(|cell| {
            let mut slot = cell.borrow_mut();
            if let Some(active) = slot.as_mut() {
                active.guard_depth = active.guard_depth.saturating_sub(1);
                if active.guard_depth == 0 {
                    *slot = None;
                }
            }
        });
    }
}

struct MeasurementRollback {
    saved_nodes: usize,
    saved_edges: usize,
}

impl Drop for MeasurementRollback {
    fn drop(&mut self) {
        ACTIVE_LIMITS.with(|cell| {
            if let Some(active) = cell.borrow_mut().as_mut() {
                active.nodes = self.saved_nodes;
                active.edges = self.saved_edges;
            }
        });
    }
}

/// Runs `f` as a measurement pre-pass: structural limits still apply against
/// current budgets, `work` remains permanently charged, and `nodes`/`edges`
/// counters roll back on completion (or panic) so the subsequent render pass
/// does not double-count the same elements.
pub(crate) fn with_measurement_pass<T>(f: impl FnOnce() -> T) -> T {
    let saved = ACTIVE_LIMITS.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|active| (active.nodes, active.edges))
    });
    let _rollback = saved.map(|(saved_nodes, saved_edges)| MeasurementRollback {
        saved_nodes,
        saved_edges,
    });
    f()
}

struct SkipStructuralGuard;

impl Drop for SkipStructuralGuard {
    fn drop(&mut self) {
        ACTIVE_LIMITS.with(|cell| {
            if let Some(active) = cell.borrow_mut().as_mut() {
                active.skip_structural_charge = active.skip_structural_charge.saturating_sub(1);
            }
        });
    }
}

/// Suppresses `charge_nodes` and `charge_edges` inside `f` while preserving
/// `check_nesting` and `charge_work` (used when an adapter already charged
/// nodes and edges before delegating to a core chart renderer).
#[allow(dead_code)]
pub(crate) fn without_structural_charge<T>(f: impl FnOnce() -> T) -> T {
    let entered = ACTIVE_LIMITS.with(|cell| {
        if let Some(active) = cell.borrow_mut().as_mut() {
            active.skip_structural_charge += 1;
            true
        } else {
            false
        }
    });
    let _guard = entered.then_some(SkipStructuralGuard);
    f()
}

/// Returns `true` when a [`LimitsGuard`] is active on the current thread.
#[allow(dead_code)]
pub(crate) fn is_active() -> bool {
    ACTIVE_LIMITS.with(|cell| cell.borrow().is_some())
}

/// Returns the current `(nodes, edges, work)` snapshot if a guard is active,
/// or `None` when no guard is installed.
pub(crate) fn snapshot_counters() -> Option<(usize, usize, u64)> {
    ACTIVE_LIMITS.with(|cell| cell.borrow().as_ref().map(|a| (a.nodes, a.edges, a.work)))
}

struct RestorePostLightGuard {
    post_nodes: usize,
    post_edges: usize,
    post_work: u64,
}

impl Drop for RestorePostLightGuard {
    fn drop(&mut self) {
        ACTIVE_LIMITS.with(|cell| {
            if let Some(active) = cell.borrow_mut().as_mut() {
                active.nodes = self.post_nodes;
                active.edges = self.post_edges;
                active.work = self.post_work;
            }
        });
    }
}

/// Runs `f` (the dark pass of a `dark_theme` render) with `(nodes, edges, work)`
/// rewound to `pre_light`, restoring the post-light counters on exit or unwind
/// so adaptive dual-pass renders charge [`RenderLimits`] strictly `1x` and hit
/// deterministic work-budget early-stops symmetrically.
pub(crate) fn with_mirrored_pass<T>(
    pre_light: Option<(usize, usize, u64)>,
    f: impl FnOnce() -> T,
) -> T {
    let Some((pre_nodes, pre_edges, pre_work)) = pre_light else {
        return f();
    };
    let post = ACTIVE_LIMITS.with(|cell| {
        let mut slot = cell.borrow_mut();
        slot.as_mut().map(|active| {
            let guard = RestorePostLightGuard {
                post_nodes: active.nodes,
                post_edges: active.edges,
                post_work: active.work,
            };
            active.nodes = pre_nodes;
            active.edges = pre_edges;
            active.work = pre_work;
            guard
        })
    });
    let _guard = post;
    f()
}

/// Returns a clone of the active [`RenderLimits`], if any.
#[allow(dead_code)]
pub(crate) fn active_limits() -> Option<RenderLimits> {
    ACTIVE_LIMITS.with(|cell| cell.borrow().as_ref().map(|a| a.limits.clone()))
}

/// Returns the current `(nodes, edges, work)` usage under an active guard, or
/// `(0, 0, 0)` when no guard is active.
pub(crate) fn current_usage() -> (usize, usize, u64) {
    ACTIVE_LIMITS.with(|cell| {
        cell.borrow()
            .as_ref()
            .map_or((0, 0, 0), |a| (a.nodes, a.edges, a.work))
    })
}

/// Returns `limits.max_nodes` when a guard is active, or `legacy` otherwise.
#[allow(dead_code)]
pub(crate) fn effective_max_nodes(legacy: usize) -> usize {
    ACTIVE_LIMITS.with(|cell| {
        cell.borrow()
            .as_ref()
            .map_or(legacy, |a| a.limits.max_nodes)
    })
}

/// Returns `limits.max_edges` when a guard is active, or `legacy` otherwise.
#[allow(dead_code)]
pub(crate) fn effective_max_edges(legacy: usize) -> usize {
    ACTIVE_LIMITS.with(|cell| {
        cell.borrow()
            .as_ref()
            .map_or(legacy, |a| a.limits.max_edges)
    })
}

/// Returns `limits.max_nesting_depth` when a guard is active, or `legacy`
/// otherwise.
#[allow(dead_code)]
pub(crate) fn effective_max_nesting(legacy: usize) -> usize {
    ACTIVE_LIMITS.with(|cell| {
        cell.borrow()
            .as_ref()
            .map_or(legacy, |a| a.limits.max_nesting_depth)
    })
}

/// Maps a `RenderLimits` / `RasterOptions` / `PdfOptions` limit name to its
/// compile-time [`FeatureTag`].
pub(crate) fn limit_name_to_tag(limit: &str) -> Option<FeatureTag> {
    match limit {
        "max_json_bytes" => Some(FeatureTag::LimitMaxJsonBytes),
        "max_canvas_side" => Some(FeatureTag::LimitMaxCanvasSide),
        "max_data_points" => Some(FeatureTag::LimitMaxDataPoints),
        "max_nodes" => Some(FeatureTag::LimitMaxNodes),
        "max_edges" => Some(FeatureTag::LimitMaxEdges),
        "max_nesting_depth" => Some(FeatureTag::LimitMaxNestingDepth),
        "max_layout_work" => Some(FeatureTag::LimitMaxLayoutWork),
        "max_svg_bytes" => Some(FeatureTag::LimitMaxSvgBytes),
        "max_pixels" => Some(FeatureTag::LimitMaxPixels),
        "max_page_size" => Some(FeatureTag::LimitMaxPageSize),
        "max_diagram_source"
        | "max_mermaid_source"
        | "max_dot_source"
        | "max_wavedrom_source"
        | "max_svgbob_source"
        | "max_c4_source"
        | "max_dbml_source"
        | "max_plantuml_source"
        | "max_d2_source" => Some(FeatureTag::LimitMaxSourceBytes),
        _ => None,
    }
}

/// Takes and clears the [`FeatureTag`] recorded by the most recent limit failure
/// inside the active [`LimitsGuard`], if any.
pub(crate) fn take_tripped_feature() -> Option<FeatureTag> {
    ACTIVE_LIMITS.with(|cell| {
        cell.borrow_mut()
            .as_mut()
            .and_then(|active| active.tripped_feature.take())
    })
}

/// Structural and constructive work accountant shared between
/// `validate_chart_json_with_limits` (`MultiChart`-cumulative) and runtime `canvas()`.
#[allow(dead_code)]
pub(crate) enum LimitAccountant<'a> {
    Validation {
        limits: &'a RenderLimits,
        usage: (usize, usize, u64),
        issues: &'a mut Vec<Diag>,
        max_issues: usize,
        child_index: Option<usize>,
        reported_nesting: bool,
    },
    Runtime,
}

#[allow(dead_code)]
impl LimitAccountant<'_> {
    fn format_field(&self, field: &'static str) -> String {
        match self {
            Self::Validation {
                child_index: Some(i),
                ..
            } => format!("child_charts[{i}].{field}"),
            _ => field.to_string(),
        }
    }

    pub(crate) fn max_nesting_depth(&self) -> usize {
        match self {
            Self::Validation { limits, .. } => limits.max_nesting_depth,
            Self::Runtime => effective_max_nesting(usize::MAX),
        }
    }

    pub(crate) fn exceeded_nodes(&self, extra: usize) -> bool {
        match self {
            Self::Validation { limits, usage, .. } => {
                usage.0.saturating_add(extra) > limits.max_nodes
            }
            Self::Runtime => ACTIVE_LIMITS.with(|cell| {
                cell.borrow().as_ref().is_some_and(|active| {
                    active.skip_structural_charge == 0
                        && active.nodes.saturating_add(extra) > active.limits.max_nodes
                })
            }),
        }
    }

    pub(crate) fn charge_nodes(&mut self, field: &'static str, count: usize) -> DiagResult<()> {
        let path = self.format_field(field);
        match self {
            Self::Validation {
                limits,
                usage,
                issues,
                max_issues,
                ..
            } => {
                usage.0 = usage.0.saturating_add(count);
                if usage.0 > limits.max_nodes && issues.len() < *max_issues {
                    issues.push(Diag::envelope_limit(
                        path,
                        FeatureTag::LimitMaxNodes,
                        format!(
                            "node count ({}) exceeds max_nodes ({})",
                            usage.0, limits.max_nodes
                        ),
                        format!("<= {}", limits.max_nodes),
                    ));
                }
                Ok(())
            }
            Self::Runtime => charge_nodes(count).map_err(|err| {
                Box::new(Diag::from_public_error(None, err, take_tripped_feature()).with_path(path))
            }),
        }
    }

    pub(crate) fn charge_edges(&mut self, field: &'static str, count: usize) -> DiagResult<()> {
        let path = self.format_field(field);
        match self {
            Self::Validation {
                limits,
                usage,
                issues,
                max_issues,
                ..
            } => {
                usage.1 = usage.1.saturating_add(count);
                if usage.1 > limits.max_edges && issues.len() < *max_issues {
                    issues.push(Diag::envelope_limit(
                        path,
                        FeatureTag::LimitMaxEdges,
                        format!(
                            "edge count ({}) exceeds max_edges ({})",
                            usage.1, limits.max_edges
                        ),
                        format!("<= {}", limits.max_edges),
                    ));
                }
                Ok(())
            }
            Self::Runtime => charge_edges(count).map_err(|err| {
                Box::new(Diag::from_public_error(None, err, take_tripped_feature()).with_path(path))
            }),
        }
    }

    pub(crate) fn check_nesting(&mut self, field: &'static str, depth: usize) -> DiagResult<()> {
        let path = self.format_field(field);
        match self {
            Self::Validation {
                limits,
                issues,
                max_issues,
                reported_nesting,
                ..
            } => {
                if !*reported_nesting
                    && depth > limits.max_nesting_depth
                    && issues.len() < *max_issues
                {
                    *reported_nesting = true;
                    issues.push(Diag::envelope_limit(
                        path,
                        FeatureTag::LimitMaxNestingDepth,
                        format!(
                            "nesting depth ({depth}) exceeds max_nesting_depth ({})",
                            limits.max_nesting_depth
                        ),
                        format!("<= {}", limits.max_nesting_depth),
                    ));
                }
                Ok(())
            }
            Self::Runtime => check_nesting(depth).map_err(|err| {
                Box::new(Diag::from_public_error(None, err, take_tripped_feature()).with_path(path))
            }),
        }
    }

    pub(crate) fn charge_constructive_work(
        &mut self,
        field: &'static str,
        context: &'static str,
        units: u64,
    ) -> DiagResult<()> {
        let path = self.format_field(field);
        match self {
            Self::Validation {
                limits,
                usage,
                issues,
                max_issues,
                ..
            } => {
                usage.2 = usage.2.saturating_add(units);
                if usage.2 > limits.max_layout_work && issues.len() < *max_issues {
                    issues.push(Diag::envelope_limit(
                        path,
                        FeatureTag::LimitMaxLayoutWork,
                        format!(
                            "{context} work ({}) exceeds max_layout_work ({})",
                            usage.2, limits.max_layout_work
                        ),
                        format!("<= {}", limits.max_layout_work),
                    ));
                }
                Ok(())
            }
            Self::Runtime => charge_constructive_work(units, context).map_err(|err| {
                Box::new(Diag::from_public_error(None, err, take_tripped_feature()).with_path(path))
            }),
        }
    }
}

/// Charges `count` nodes against `max_nodes` if a guard is active and
/// structural charging is not suppressed.
pub(crate) fn charge_nodes(count: usize) -> Result<()> {
    ACTIVE_LIMITS.with(|cell| {
        let mut slot = cell.borrow_mut();
        let Some(active) = slot.as_mut() else {
            return Ok(());
        };
        if active.skip_structural_charge > 0 {
            return Ok(());
        }
        let next = active.nodes.saturating_add(count);
        let max = active.limits.max_nodes;
        if next > max {
            active.tripped_feature = Some(FeatureTag::LimitMaxNodes);
            return Err(Error::LimitExceeded {
                limit: "max_nodes",
                message: format!("node count ({next}) exceeds max_nodes ({max})"),
            });
        }
        active.nodes = next;
        Ok(())
    })
}

/// Charges `count` edges against `max_edges` if a guard is active and
/// structural charging is not suppressed.
pub(crate) fn charge_edges(count: usize) -> Result<()> {
    ACTIVE_LIMITS.with(|cell| {
        let mut slot = cell.borrow_mut();
        let Some(active) = slot.as_mut() else {
            return Ok(());
        };
        if active.skip_structural_charge > 0 {
            return Ok(());
        }
        let next = active.edges.saturating_add(count);
        let max = active.limits.max_edges;
        if next > max {
            active.tripped_feature = Some(FeatureTag::LimitMaxEdges);
            return Err(Error::LimitExceeded {
                limit: "max_edges",
                message: format!("edge count ({next}) exceeds max_edges ({max})"),
            });
        }
        active.edges = next;
        Ok(())
    })
}

/// Validates `depth <= max_nesting_depth` when a guard is active.
pub(crate) fn check_nesting(depth: usize) -> Result<()> {
    ACTIVE_LIMITS.with(|cell| {
        let mut slot = cell.borrow_mut();
        let Some(active) = slot.as_mut() else {
            return Ok(());
        };
        let max = active.limits.max_nesting_depth;
        if depth > max {
            active.tripped_feature = Some(FeatureTag::LimitMaxNestingDepth);
            return Err(Error::LimitExceeded {
                limit: "max_nesting_depth",
                message: format!("nesting depth ({depth}) exceeds max_nesting_depth ({max})"),
            });
        }
        Ok(())
    })
}

/// Charges `count` diagram/source nodes against `max_nodes` if a guard is
/// active, returning a structured [`Error::Diagram`] with `code: "limit_exceeded"`.
#[allow(dead_code)]
pub(crate) fn charge_nodes_diagram(
    language: &'static str,
    line: Option<usize>,
    count: usize,
    label: &str,
) -> Result<()> {
    ACTIVE_LIMITS.with(|cell| {
        let mut slot = cell.borrow_mut();
        let Some(active) = slot.as_mut() else {
            return Ok(());
        };
        if active.skip_structural_charge > 0 {
            return Ok(());
        }
        let next = active.nodes.saturating_add(count);
        let max = active.limits.max_nodes;
        if next > max {
            active.tripped_feature = Some(FeatureTag::LimitMaxNodes);
            return Err(Error::Diagram {
                language,
                line,
                code: "limit_exceeded",
                message: format!("{label} count ({next}) exceeds max_nodes ({max})"),
                suggestion: Some(format!(
                    "reduce {label} count to <= {max} or increase `RenderLimits::max_nodes`"
                )),
            });
        }
        active.nodes = next;
        Ok(())
    })
}

/// Charges `count` diagram/source edges against `max_edges` if a guard is
/// active, returning a structured [`Error::Diagram`] with `code: "limit_exceeded"`.
#[allow(dead_code)]
pub(crate) fn charge_edges_diagram(
    language: &'static str,
    line: Option<usize>,
    count: usize,
    label: &str,
) -> Result<()> {
    ACTIVE_LIMITS.with(|cell| {
        let mut slot = cell.borrow_mut();
        let Some(active) = slot.as_mut() else {
            return Ok(());
        };
        if active.skip_structural_charge > 0 {
            return Ok(());
        }
        let next = active.edges.saturating_add(count);
        let max = active.limits.max_edges;
        if next > max {
            active.tripped_feature = Some(FeatureTag::LimitMaxEdges);
            return Err(Error::Diagram {
                language,
                line,
                code: "limit_exceeded",
                message: format!("{label} count ({next}) exceeds max_edges ({max})"),
                suggestion: Some(format!(
                    "reduce {label} count to <= {max} or increase `RenderLimits::max_edges`"
                )),
            });
        }
        active.edges = next;
        Ok(())
    })
}

/// Checks `depth <= max_nesting_depth` if a guard is active, returning a
/// structured [`Error::Diagram`] with `code: "limit_exceeded"`.
#[allow(dead_code)]
pub(crate) fn check_nesting_diagram(
    language: &'static str,
    line: Option<usize>,
    depth: usize,
    label: &str,
) -> Result<()> {
    ACTIVE_LIMITS.with(|cell| {
        let mut slot = cell.borrow_mut();
        let Some(active) = slot.as_mut() else {
            return Ok(());
        };
        let max = active.limits.max_nesting_depth;
        if depth > max {
            active.tripped_feature = Some(FeatureTag::LimitMaxNestingDepth);
            return Err(Error::Diagram {
                language,
                line,
                code: "limit_exceeded",
                message: format!("{label} depth ({depth}) exceeds max_nesting_depth ({max})"),
                suggestion: Some(format!(
                    "flatten {label} hierarchy to <= {max} or increase `RenderLimits::max_nesting_depth`"
                )),
            });
        }
        Ok(())
    })
}

/// Consumes `units` of deterministic layout work from the active
/// `max_layout_work` budget. Returns `true` when no guard is active or when
/// the budget has not been exhausted; returns `false` on exhaustion.
#[allow(dead_code)]
pub(crate) fn charge_work(units: u64) -> bool {
    ACTIVE_LIMITS.with(|cell| {
        let mut slot = cell.borrow_mut();
        let Some(active) = slot.as_mut() else {
            return true;
        };
        let max = active.limits.max_layout_work;
        let next = active.work.saturating_add(units);
        if next > max {
            active.work = max;
            false
        } else {
            active.work = next;
            true
        }
    })
}

/// Charges constructive computation work against `max_layout_work`, failing
/// immediately with [`Error::LimitExceeded`] when the budget is exceeded.
#[allow(dead_code)]
pub(crate) fn charge_constructive_work(units: u64, context: &str) -> Result<()> {
    ACTIVE_LIMITS.with(|cell| {
        let mut slot = cell.borrow_mut();
        let Some(active) = slot.as_mut() else {
            return Ok(());
        };
        let max = active.limits.max_layout_work;
        let next = active.work.saturating_add(units);
        if next > max {
            active.work = max;
            active.tripped_feature = Some(FeatureTag::LimitMaxLayoutWork);
            return Err(Error::LimitExceeded {
                limit: "max_layout_work",
                message: format!("{context} work ({next}) exceeds max_layout_work ({max})"),
            });
        }
        active.work = next;
        Ok(())
    })
}

/// Charges constructive computation work for a diagram language, failing with
/// [`Error::Diagram`] (`code: "limit_exceeded"`) when the budget is exceeded.
#[allow(dead_code)]
pub(crate) fn charge_constructive_work_diagram(
    language: &'static str,
    line: Option<usize>,
    units: u64,
    context: &str,
) -> Result<()> {
    ACTIVE_LIMITS.with(|cell| {
        let mut slot = cell.borrow_mut();
        let Some(active) = slot.as_mut() else {
            return Ok(());
        };
        let max = active.limits.max_layout_work;
        let next = active.work.saturating_add(units);
        if next > max {
            active.work = max;
            active.tripped_feature = Some(FeatureTag::LimitMaxLayoutWork);
            return Err(Error::Diagram {
                language,
                line,
                code: "limit_exceeded",
                message: format!("{context} work ({next}) exceeds max_layout_work ({max})"),
                suggestion: Some(format!(
                    "simplify the diagram or increase `RenderLimits::max_layout_work` (currently {max})"
                )),
            });
        }
        active.work = next;
        Ok(())
    })
}

/// Checks `svg.len() <= max_svg_bytes` when a guard is active.
pub(crate) fn check_svg_bytes(svg: &str) -> Result<()> {
    ACTIVE_LIMITS.with(|cell| {
        let mut slot = cell.borrow_mut();
        let Some(active) = slot.as_mut() else {
            return Ok(());
        };
        let max = active.limits.max_svg_bytes;
        if svg.len() > max {
            active.tripped_feature = Some(FeatureTag::LimitMaxSvgBytes);
            return Err(Error::LimitExceeded {
                limit: "max_svg_bytes",
                message: format!(
                    "rendered SVG ({} bytes) exceeds max_svg_bytes ({max})",
                    svg.len()
                ),
            });
        }
        Ok(())
    })
}

/// Checks `svg.len() <= max_svg_bytes` for diagram entry points when a guard
/// is active.
pub(crate) fn check_svg_bytes_diagram(language: &'static str, svg: &str) -> Result<()> {
    ACTIVE_LIMITS.with(|cell| {
        let mut slot = cell.borrow_mut();
        let Some(active) = slot.as_mut() else {
            return Ok(());
        };
        let max = active.limits.max_svg_bytes;
        if svg.len() > max {
            active.tripped_feature = Some(FeatureTag::LimitMaxSvgBytes);
            return Err(Error::Diagram {
                language,
                line: None,
                code: "limit_exceeded",
                message: format!(
                    "rendered SVG ({} bytes) exceeds max_svg_bytes ({max})",
                    svg.len()
                ),
                suggestion: Some(format!(
                    "simplify the diagram or increase `RenderLimits::max_svg_bytes` (currently {max})"
                )),
            });
        }
        Ok(())
    })
}

/// Clears any stale tripped feature tag when no longer needed.
#[allow(dead_code)]
pub(crate) fn clear_tripped_feature() {
    let _ = take_tripped_feature();
}
