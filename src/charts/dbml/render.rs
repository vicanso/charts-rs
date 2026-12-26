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

//! Lowers a parsed [`DbmlDocument`] into [`ParsedErDiagram`] and renders via
//! the shared [`diagram::er`] engine.

use std::collections::{HashMap, HashSet};

use super::super::canvas::Canvas;
use super::super::color::{Color, contrast_ratio, mix_color, parse_css_color};
use super::super::diagram::DiagramRenderContext;
use super::super::diagram::draw::EdgeMarker;
use super::super::diagram::er::{self as diag_er, ErAttr, ErEntity, ErRelation, ParsedErDiagram};
use super::super::diagram::style::{DiagramPalette, StyleProps};
use super::super::error::Result;
use super::super::limits;
use super::super::theme::Theme;
use super::DbmlChart;
use super::parser::{DbmlDocument, DbmlEndpoint, DbmlRefOp, DbmlTable};

fn qualified_name(schema: Option<&str>, name: &str) -> String {
    match schema {
        Some(s) => format!("{s}.{name}"),
        None => name.to_string(),
    }
}

fn normalize_single_line(raw: &str) -> String {
    let collapsed: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    const MAX_LEN: usize = 96;
    if collapsed.chars().count() <= MAX_LEN {
        collapsed
    } else {
        let mut out: String = collapsed.chars().take(MAX_LEN - 1).collect();
        out.push('…');
        out
    }
}

fn format_cols(cols: &[String]) -> String {
    if cols.len() == 1 {
        cols[0].clone()
    } else {
        format!("({})", cols.join(", "))
    }
}

struct TableResolver {
    by_qualified: HashMap<(Option<String>, String), usize>,
    by_schema_alias: HashMap<(Option<String>, String), usize>,
    by_unqualified_name: HashMap<String, Option<usize>>,
    by_alias: HashMap<String, Option<usize>>,
}

impl TableResolver {
    fn from_tables(tables: &[DbmlTable]) -> Self {
        let mut by_qualified = HashMap::new();
        let mut by_schema_alias = HashMap::new();
        let mut by_unqualified_name: HashMap<String, Option<usize>> = HashMap::new();
        let mut by_alias: HashMap<String, Option<usize>> = HashMap::new();

        for (idx, tbl) in tables.iter().enumerate() {
            by_qualified.insert((tbl.schema.clone(), tbl.name.clone()), idx);
            if let Some(ref alias) = tbl.alias {
                by_schema_alias.insert((tbl.schema.clone(), alias.clone()), idx);
                match by_alias.get_mut(alias) {
                    Some(slot) => *slot = None,
                    None => {
                        by_alias.insert(alias.clone(), Some(idx));
                    }
                }
            }
            match by_unqualified_name.get_mut(&tbl.name) {
                Some(slot) => {
                    // Prefer an explicit schema-less table over schema-qualified collisions.
                    if tbl.schema.is_none() {
                        *slot = Some(idx);
                    } else if slot.is_some_and(|existing| tables[existing].schema.is_some()) {
                        *slot = None;
                    }
                }
                None => {
                    by_unqualified_name.insert(tbl.name.clone(), Some(idx));
                }
            }
        }

        Self {
            by_qualified,
            by_schema_alias,
            by_unqualified_name,
            by_alias,
        }
    }

    fn resolve_table(&self, schema: Option<&str>, name: &str) -> Option<usize> {
        let schema_key = schema.map(str::to_string);
        let name_key = name.to_string();
        if let Some(&idx) = self
            .by_qualified
            .get(&(schema_key.clone(), name_key.clone()))
        {
            return Some(idx);
        }
        if let Some(&idx) = self.by_schema_alias.get(&(schema_key, name_key)) {
            return Some(idx);
        }
        if schema.is_none() {
            if let Some(Some(idx)) = self.by_unqualified_name.get(name) {
                return Some(*idx);
            }
            if let Some(Some(idx)) = self.by_alias.get(name) {
                return Some(*idx);
            }
        }
        None
    }
}

fn ensure_table_entity(
    er: &mut ParsedErDiagram,
    resolver: &TableResolver,
    table_entity_indices: &[usize],
    schema: Option<&str>,
    name: &str,
) -> Result<usize> {
    if let Some(tbl_idx) = resolver.resolve_table(schema, name) {
        return Ok(table_entity_indices[tbl_idx]);
    }
    let full = qualified_name(schema, name);
    let prev_len = er.entities.len();
    let idx = er.ensure_entity(&full, None);
    if er.entities.len() > prev_len {
        limits::charge_nodes_diagram("dbml", None, 1, "DBML stub table")?;
    }
    Ok(idx)
}

fn column_is_explicitly_nullable(
    doc: &DbmlDocument,
    resolver: &TableResolver,
    ep: &DbmlEndpoint,
) -> bool {
    let Some(tbl_idx) = resolver.resolve_table(ep.schema.as_deref(), &ep.table) else {
        return false;
    };
    let table = &doc.tables[tbl_idx];
    ep.columns.iter().any(|col_name| {
        table
            .columns
            .iter()
            .find(|c| c.name == *col_name)
            .is_some_and(|c| c.nullable && !c.not_null && !c.pk)
    })
}

struct ColumnFlags {
    pk: Vec<HashSet<String>>,
    fk: Vec<HashSet<String>>,
    uk: Vec<HashSet<String>>,
}

fn collect_fk_and_index_flags(doc: &DbmlDocument, resolver: &TableResolver) -> ColumnFlags {
    let n = doc.tables.len();
    let mut pk_cols: Vec<HashSet<String>> = vec![HashSet::new(); n];
    let mut fk_cols: Vec<HashSet<String>> = vec![HashSet::new(); n];
    let mut uk_cols: Vec<HashSet<String>> = vec![HashSet::new(); n];

    for (tbl_idx, tbl) in doc.tables.iter().enumerate() {
        for col in &tbl.columns {
            if col.pk {
                pk_cols[tbl_idx].insert(col.name.clone());
            }
            if col.unique {
                uk_cols[tbl_idx].insert(col.name.clone());
            }
            for iref in &col.inline_refs {
                match iref.op {
                    DbmlRefOp::ManyToOne | DbmlRefOp::OneToOne => {
                        fk_cols[tbl_idx].insert(col.name.clone());
                    }
                    DbmlRefOp::OneToMany => {
                        if let Some(target_idx) = resolver
                            .resolve_table(iref.target.schema.as_deref(), &iref.target.table)
                        {
                            for tc in &iref.target.columns {
                                fk_cols[target_idx].insert(tc.clone());
                            }
                        }
                    }
                    DbmlRefOp::ManyToMany => {}
                }
            }
        }
        for idx in &tbl.indexes {
            if idx.pk {
                for c in &idx.columns {
                    pk_cols[tbl_idx].insert(c.clone());
                }
            }
            if idx.unique && idx.columns.len() == 1 {
                uk_cols[tbl_idx].insert(idx.columns[0].clone());
            }
        }
    }

    for r in &doc.refs {
        match r.op {
            DbmlRefOp::ManyToOne => {
                if let Some(tbl_idx) =
                    resolver.resolve_table(r.left.schema.as_deref(), &r.left.table)
                {
                    for c in &r.left.columns {
                        fk_cols[tbl_idx].insert(c.clone());
                    }
                }
            }
            DbmlRefOp::OneToMany => {
                if let Some(tbl_idx) =
                    resolver.resolve_table(r.right.schema.as_deref(), &r.right.table)
                {
                    for c in &r.right.columns {
                        fk_cols[tbl_idx].insert(c.clone());
                    }
                }
            }
            DbmlRefOp::OneToOne => {
                let left_tbl = resolver.resolve_table(r.left.schema.as_deref(), &r.left.table);
                let right_tbl = resolver.resolve_table(r.right.schema.as_deref(), &r.right.table);
                let left_is_pk =
                    left_tbl.is_some_and(|i| r.left.columns.iter().all(|c| pk_cols[i].contains(c)));
                let right_is_pk = right_tbl
                    .is_some_and(|i| r.right.columns.iter().all(|c| pk_cols[i].contains(c)));
                if left_is_pk && !right_is_pk {
                    if let Some(i) = right_tbl {
                        for c in &r.right.columns {
                            fk_cols[i].insert(c.clone());
                        }
                    }
                } else if right_is_pk
                    && !left_is_pk
                    && let Some(i) = left_tbl
                {
                    for c in &r.left.columns {
                        fk_cols[i].insert(c.clone());
                    }
                }
            }
            DbmlRefOp::ManyToMany => {}
        }
    }

    ColumnFlags {
        pk: pk_cols,
        fk: fk_cols,
        uk: uk_cols,
    }
}

fn push_relation(
    er: &mut ParsedErDiagram,
    seen: &mut HashSet<(usize, usize, u8, u8, Option<String>)>,
    rel: ErRelation,
) {
    let marker_code = |m: EdgeMarker| -> u8 {
        match m {
            EdgeMarker::ErOnlyOne => 1,
            EdgeMarker::ErZeroOrOne => 2,
            EdgeMarker::ErOneOrMore => 3,
            EdgeMarker::ErZeroOrMore => 4,
            _ => 0,
        }
    };
    let key = (
        rel.from,
        rel.to,
        marker_code(rel.left_marker),
        marker_code(rel.right_marker),
        rel.label.clone(),
    );
    if seen.insert(key) {
        er.relations.push(rel);
    }
}

#[allow(clippy::too_many_arguments)]
fn build_relation(
    from: usize,
    to: usize,
    from_cols: &[String],
    to_cols: &[String],
    from_nullable: bool,
    to_nullable: bool,
    op: DbmlRefOp,
    rel_name: Option<&str>,
) -> ErRelation {
    let (eff_from, eff_to, left_marker, right_marker, cols_label) = match op {
        DbmlRefOp::OneToMany => (
            from,
            to,
            if to_nullable {
                EdgeMarker::ErZeroOrOne
            } else {
                EdgeMarker::ErOnlyOne
            },
            EdgeMarker::ErZeroOrMore,
            format!("{} -> {}", format_cols(to_cols), format_cols(from_cols)),
        ),
        DbmlRefOp::ManyToOne => (
            to,
            from,
            if from_nullable {
                EdgeMarker::ErZeroOrOne
            } else {
                EdgeMarker::ErOnlyOne
            },
            EdgeMarker::ErZeroOrMore,
            format!("{} -> {}", format_cols(from_cols), format_cols(to_cols)),
        ),
        DbmlRefOp::OneToOne => (
            from,
            to,
            if to_nullable && !from_nullable {
                EdgeMarker::ErZeroOrOne
            } else {
                EdgeMarker::ErOnlyOne
            },
            if from_nullable && !to_nullable {
                EdgeMarker::ErZeroOrOne
            } else {
                EdgeMarker::ErOnlyOne
            },
            format!("{} — {}", format_cols(from_cols), format_cols(to_cols)),
        ),
        DbmlRefOp::ManyToMany => (
            from,
            to,
            EdgeMarker::ErZeroOrMore,
            EdgeMarker::ErZeroOrMore,
            format!("{} <-> {}", format_cols(from_cols), format_cols(to_cols)),
        ),
    };

    let label = match rel_name {
        Some(name) if !name.trim().is_empty() => Some(format!("{name}: {cols_label}")),
        _ => Some(cols_label),
    };

    ErRelation {
        from: eff_from,
        to: eff_to,
        left_marker,
        right_marker,
        dashed: false,
        label,
    }
}

fn header_style_for_color(hc: Color, palette: &DiagramPalette) -> StyleProps {
    let stroke = if contrast_ratio(hc.with_alpha(255), palette.opaque_bg) >= 1.4 {
        hc
    } else {
        mix_color(hc, palette.node_stroke, 0.45)
    };
    let fill = mix_color(
        palette.opaque_bg,
        hc,
        if palette.is_light { 0.11 } else { 0.18 },
    );
    StyleProps {
        fill: Some(fill),
        stroke: Some(stroke),
        ..Default::default()
    }
}

fn lower_to_er(
    doc: &DbmlDocument,
    theme: &Theme,
    palette: &DiagramPalette,
) -> Result<ParsedErDiagram> {
    let mut er = ParsedErDiagram::new();
    er.title = doc.project.as_ref().and_then(|p| p.name.clone());

    let resolver = TableResolver::from_tables(&doc.tables);
    let flags = collect_fk_and_index_flags(doc, &resolver);

    let mut table_entity_indices = Vec::with_capacity(doc.tables.len());
    for (tbl_idx, tbl) in doc.tables.iter().enumerate() {
        let full = qualified_name(tbl.schema.as_deref(), &tbl.name);
        let display_name = tbl
            .alias
            .as_ref()
            .filter(|a| *a != &tbl.name)
            .map(|a| format!("{full} ({a})"));

        let mut attrs = Vec::with_capacity(tbl.columns.len());
        for col in &tbl.columns {
            let mut badges = Vec::new();
            let is_pk = flags.pk[tbl_idx].contains(&col.name);
            let is_fk = flags.fk[tbl_idx].contains(&col.name);
            let is_uk = flags.uk[tbl_idx].contains(&col.name);
            if is_pk {
                badges.push("PK");
            }
            if is_fk {
                badges.push("FK");
            }
            if is_uk {
                badges.push("UK");
            }
            if col.not_null && !is_pk {
                badges.push("NN");
            }
            let keys = (!badges.is_empty()).then(|| badges.join(", "));

            let comment = match (&col.note, &col.default) {
                (Some(n), Some(d)) => Some(normalize_single_line(&format!("{n} (default: {d})"))),
                (Some(n), None) => Some(normalize_single_line(n)),
                (None, Some(d)) => Some(normalize_single_line(&format!("default: {d}"))),
                (None, None) => None,
            };

            attrs.push(ErAttr {
                attr_type: col.col_type.clone(),
                name: col.name.clone(),
                keys,
                comment,
            });
        }

        let inline_style = tbl
            .header_color
            .as_deref()
            .and_then(parse_css_color)
            .map(|hc| header_style_for_color(hc, palette))
            .unwrap_or_default();

        let ent_idx = er.entities.len();
        er.entity_map.insert(full.clone(), ent_idx);
        er.entities.push(ErEntity {
            id: full,
            display_name,
            attrs,
            classes: Vec::new(),
            inline_style,
        });
        table_entity_indices.push(ent_idx);
    }

    // Apply TableGroup class definitions and assignments.
    let accent_series: Vec<Color> = theme
        .series
        .colors
        .iter()
        .copied()
        .filter(|c| !c.is_transparent() && !c.is_zero())
        .collect();
    for (g_idx, tg) in doc.table_groups.iter().enumerate() {
        let explicit_color = tg.color.as_deref().and_then(parse_css_color);
        let group_color = explicit_color.or_else(|| {
            (!accent_series.is_empty()).then(|| accent_series[g_idx % accent_series.len()])
        });
        if let Some(c) = group_color {
            let cls = format!("dbml_tg_{g_idx}");
            let stroke = mix_color(
                palette.node_stroke,
                c,
                if explicit_color.is_some() { 0.85 } else { 0.50 },
            );
            let fill = mix_color(
                palette.opaque_bg,
                c,
                if palette.is_light { 0.06 } else { 0.11 },
            );
            er.class_defs.insert(
                cls.clone(),
                StyleProps {
                    fill: Some(fill),
                    stroke: Some(stroke),
                    ..Default::default()
                },
            );
            for tref in &tg.tables {
                let ent_idx = ensure_table_entity(
                    &mut er,
                    &resolver,
                    &table_entity_indices,
                    tref.schema.as_deref(),
                    &tref.name,
                )?;
                if !er.entities[ent_idx].classes.contains(&cls) {
                    er.entities[ent_idx].classes.push(cls.clone());
                }
            }
        }
    }

    // Render declared Enums as dashed «enum» cards so enum values and notes are visible.
    for en in &doc.enums {
        let full = qualified_name(en.schema.as_deref(), &en.name);
        let ent_id = format!("__dbml_enum_{full}");
        let idx = er.entities.len();
        er.entity_map.insert(ent_id.clone(), idx);
        let attrs = en
            .values
            .iter()
            .map(|v| ErAttr {
                attr_type: "enum".to_string(),
                name: v.name.clone(),
                keys: None,
                comment: v.note.as_deref().map(normalize_single_line),
            })
            .collect();
        er.entities.push(ErEntity {
            id: ent_id,
            display_name: Some(format!("«enum» {full}")),
            attrs,
            classes: Vec::new(),
            inline_style: StyleProps {
                fill: Some(mix_color(
                    palette.opaque_bg,
                    palette.header_fill,
                    if palette.is_light { 0.35 } else { 0.30 },
                )),
                stroke: Some(mix_color(palette.node_stroke, palette.muted_text, 0.35)),
                stroke_dasharray: Some("4,2".to_string()),
                ..Default::default()
            },
        });
    }

    // Render top-level sticky Note blocks as note-tinted cards.
    for (n_idx, note) in doc.notes.iter().enumerate() {
        let ent_id = format!("__dbml_note_{n_idx}");
        let idx = er.entities.len();
        er.entity_map.insert(ent_id.clone(), idx);
        let display_name = match &note.name {
            Some(name) => Some(format!("Note: {name}")),
            None => Some("Note".to_string()),
        };
        let attrs = note
            .content
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .take(8)
            .map(|line| ErAttr {
                attr_type: String::new(),
                name: normalize_single_line(line),
                keys: None,
                comment: None,
            })
            .collect();
        er.entities.push(ErEntity {
            id: ent_id,
            display_name,
            attrs,
            classes: Vec::new(),
            inline_style: StyleProps {
                fill: Some(palette.note_fill),
                stroke: Some(palette.note_stroke),
                color: Some(palette.note_text_color),
                ..Default::default()
            },
        });
    }

    // Lower inline column refs and top-level Ref declarations (deduplicating identical edges).
    let mut seen_rels = HashSet::new();

    for (tbl_idx, tbl) in doc.tables.iter().enumerate() {
        let from_ent = table_entity_indices[tbl_idx];
        for col in &tbl.columns {
            let from_nullable = col.nullable && !col.not_null && !col.pk;
            for iref in &col.inline_refs {
                let to_ent = ensure_table_entity(
                    &mut er,
                    &resolver,
                    &table_entity_indices,
                    iref.target.schema.as_deref(),
                    &iref.target.table,
                )?;
                let to_nullable = column_is_explicitly_nullable(doc, &resolver, &iref.target);
                let from_cols = vec![col.name.clone()];
                let rel = build_relation(
                    from_ent,
                    to_ent,
                    &from_cols,
                    &iref.target.columns,
                    from_nullable,
                    to_nullable,
                    iref.op,
                    None,
                );
                push_relation(&mut er, &mut seen_rels, rel);
            }
        }
    }

    for r in &doc.refs {
        let from_ent = ensure_table_entity(
            &mut er,
            &resolver,
            &table_entity_indices,
            r.left.schema.as_deref(),
            &r.left.table,
        )?;
        let to_ent = ensure_table_entity(
            &mut er,
            &resolver,
            &table_entity_indices,
            r.right.schema.as_deref(),
            &r.right.table,
        )?;
        let from_nullable = column_is_explicitly_nullable(doc, &resolver, &r.left);
        let to_nullable = column_is_explicitly_nullable(doc, &resolver, &r.right);
        let rel = build_relation(
            from_ent,
            to_ent,
            &r.left.columns,
            &r.right.columns,
            from_nullable,
            to_nullable,
            r.op,
            r.name.as_deref(),
        );
        push_relation(&mut er, &mut seen_rels, rel);
    }

    Ok(er)
}

pub(crate) fn render(
    chart: &DbmlChart,
    doc: &DbmlDocument,
    theme: &Theme,
) -> Result<(Canvas, f32, f32)> {
    let bg_override = chart
        .has_custom_background()
        .then_some(chart.base.background_color);
    let palette = DiagramPalette::from_theme(theme, bg_override);
    let font_family = chart.resolved_font_family(theme);

    let mut effective_base = chart.base.clone();
    if let Some(bg) = bg_override
        && !bg.is_transparent()
        && palette.is_light != theme.is_light
    {
        if effective_base.title.font.color == theme.title.font.color {
            effective_base.title.font.color = palette.fg;
        }
        if effective_base.sub_title.font.color == theme.sub_title.font.color {
            effective_base.sub_title.font.color = palette.fg;
        }
    }

    let er = lower_to_er(doc, theme, &palette)?;
    let ctx = DiagramRenderContext {
        base: &effective_base,
        theme,
        palette: &palette,
        font_family: &font_family,
        allow_links: chart.allow_links,
    };
    diag_er::render(&ctx, &er)
}
