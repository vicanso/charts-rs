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

//! Concise declarative macros for defining single-source [`ObjectSpec`] and
//! [`ObjectMeta`] tables.

/// Declares a pure metadata [`ObjectMeta`] with [`FieldMeta`] entries (used
/// for validation/repair/schema-only sub-objects such as `margin`, `scale`,
/// `envelope`, and `child_charts` extra keys).
macro_rules! define_meta_object {
    (
        $vis:vis static $NAME:ident : ObjectMeta {
            doc_section: $doc_section:expr,
            $(doc_fallback: $doc_fallback:expr,)?
            $(schema_def: $schema_def:expr,)?
            fields: [
                $(
                    $field_name:literal => $shape:expr,
                    default = $default:expr,
                    essential = $essential:expr
                    $(, null = $null_policy:expr)?
                ),* $(,)?
            ]
        }
    ) => {
        $vis static $NAME: $crate::charts::codec::ObjectMeta = $crate::charts::codec::ObjectMeta {
            doc_section: $doc_section,
            doc_fallback: $crate::charts::codec::macros::opt_val!($($doc_fallback)?),
            schema_def: $crate::charts::codec::macros::opt_val!($($schema_def)?),
            fields: &[
                $(
                    $crate::charts::codec::FieldMeta {
                        name: $field_name,
                        shape: $shape,
                        default: $default,
                        essential: $essential,
                        null_policy: $crate::charts::codec::macros::null_policy_or_default!($($null_policy)?),
                    }
                ),*
            ],
        };
    };
}

/// Declares a typed [`ObjectSpec<$Target>`] with a single field list emitting
/// both type-erased [`FieldMeta`] metadata and the indexed applier function.
macro_rules! define_object_spec {
    (
        $vis:vis static $NAME:ident : ObjectSpec<$Target:ty> {
            doc_section: $doc_section:expr,
            $(doc_fallback: $doc_fallback:expr,)?
            $(schema_def: $schema_def:expr,)?
            $(finish: $finish:expr,)?
            fields: [
                $(
                    $field_name:literal => $shape:expr,
                    default = $default:expr,
                    essential = $essential:expr
                    $(, null = $null_policy:expr)?
                    => |$t:pat_param, $v:pat_param, $ctx:pat_param| $body:block
                ),* $(,)?
            ]
        }
    ) => {
        $vis static $NAME: $crate::charts::codec::ObjectSpec<$Target> = {
            fn apply_field<'doc, 'reg>(
                target: &mut $Target,
                idx: usize,
                value: &'doc serde_json::Value,
                ctx: &mut $crate::charts::codec::EvalCtx<'doc, 'reg>,
            ) {
                let _ = (&target, idx, value, &ctx);
                let mut _idx = 0usize;
                $(
                    if idx == _idx {
                        let $t = target;
                        let $v = value;
                        let $ctx = ctx;
                        $body
                        return;
                    }
                    _idx += 1;
                )*
                let _ = _idx;
            }

            $crate::charts::codec::ObjectSpec {
                meta: $crate::charts::codec::ObjectMeta {
                    doc_section: $doc_section,
                    doc_fallback: $crate::charts::codec::macros::opt_val!($($doc_fallback)?),
                    schema_def: $crate::charts::codec::macros::opt_val!($($schema_def)?),
                    fields: &[
                        $(
                            $crate::charts::codec::FieldMeta {
                                name: $field_name,
                                shape: $shape,
                                default: $default,
                                essential: $essential,
                                null_policy: $crate::charts::codec::macros::null_policy_or_default!($($null_policy)?),
                            }
                        ),*
                    ],
                },
                apply: apply_field,
                finish: $crate::charts::codec::macros::opt_val!($($finish)?),
            }
        };
    };
}

macro_rules! opt_val {
    () => {
        None
    };
    ($val:expr) => {
        Some($val)
    };
}

macro_rules! null_policy_or_default {
    () => {
        $crate::charts::codec::NullPolicy::Ignore
    };
    ($val:expr) => {
        $val
    };
}

#[allow(unused_imports)]
pub(crate) use {define_meta_object, define_object_spec, null_policy_or_default, opt_val};
