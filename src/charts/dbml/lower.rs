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

//! Pure-data lowering from a parsed DBML document into [`ParsedErDiagram`].

use std::collections::{HashMap, HashSet};

use super::super::color::parse_css_color;
use super::super::diagram::draw::EdgeMarker;
use super::super::diagram::er::{ErAttr, ErCardTint, ErEntity, ErRelation, ParsedErDiagram};
use super::super::diagram::style::StyleProps;
use super::super::error::Result;
use super::super::limits;
use super::parser::{DbmlDocument, DbmlEndpoint, DbmlRefOp, DbmlTable, parse_dbml};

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
        let key = (schema_key, name.to_string());
        if let Some(&idx) = self.by_qualified.get(&key) {
            return Some(idx);
        }
        if let Some(&idx) = self.by_schema_alias.get(&key) {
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
            #[allow(unreachable_patterns)]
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

#[derive(Default)]
struct RelMeta<'a> {
    name: Option<&'a str>,
    color: Option<&'a str>,
    delete: Option<&'a str>,
    update: Option<&'a str>,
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
    meta: RelMeta<'_>,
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
            if to_nullable {
                EdgeMarker::ErZeroOrOne
            } else {
                EdgeMarker::ErOnlyOne
            },
            if from_nullable {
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

    let label = match meta.name {
        Some(name) if !name.trim().is_empty() => Some(format!("{name}: {cols_label}")),
        _ => Some(cols_label),
    };
    let mut actions = Vec::new();
    if let Some(d) = meta.delete.map(str::trim).filter(|s| !s.is_empty()) {
        actions.push(format!("delete: {}", normalize_single_line(d)));
    }
    if let Some(u) = meta.update.map(str::trim).filter(|s| !s.is_empty()) {
        actions.push(format!("update: {}", normalize_single_line(u)));
    }
    let explicit_tooltip = (!actions.is_empty()).then(|| {
        let base = label.as_deref().unwrap_or("");
        if base.is_empty() {
            format!("[{}]", actions.join(", "))
        } else {
            format!("{base} [{}]", actions.join(", "))
        }
    });

    ErRelation {
        from: eff_from,
        to: eff_to,
        left_marker,
        right_marker,
        dashed: false,
        label,
        stroke: meta.color.and_then(parse_css_color),
        explicit_tooltip,
    }
}

/// Parses and lowers DBML source into a theme-independent [`ParsedErDiagram`],
/// enforcing structural limits identically for validation and rendering.
pub(crate) fn lower_dbml(source: &str) -> Result<ParsedErDiagram> {
    let doc = parse_dbml(source)?;
    let mut er = ParsedErDiagram::new();
    er.title = doc.project.as_ref().and_then(|p| p.name.clone());
    er.literal_text = true;

    let resolver = TableResolver::from_tables(&doc.tables);
    let flags = collect_fk_and_index_flags(&doc, &resolver);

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
            if col.increment {
                badges.push("AI");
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

        let card_tint = tbl
            .header_color
            .as_deref()
            .and_then(parse_css_color)
            .map(ErCardTint::HeaderColor)
            .unwrap_or_default();

        let title_label = display_name.as_deref().unwrap_or(&full);
        let explicit_tooltip = tbl
            .note
            .as_deref()
            .map(normalize_single_line)
            .filter(|n| !n.is_empty())
            .map(|n| format!("{title_label}: {n}"));

        let ent_idx = er.entities.len();
        er.entity_map.insert(full.clone(), ent_idx);
        er.entities.push(ErEntity {
            id: full,
            display_name,
            attrs,
            classes: Vec::new(),
            group_tints: Vec::new(),
            card_tint,
            inline_style: StyleProps::default(),
            explicit_tooltip,
        });
        table_entity_indices.push(ent_idx);
    }

    // Record TableGroup tint metadata and charge any undeclared stub tables unconditionally.
    for (g_idx, tg) in doc.table_groups.iter().enumerate() {
        er.group_tints
            .push(tg.color.as_deref().and_then(parse_css_color));
        for tref in &tg.tables {
            let ent_idx = ensure_table_entity(
                &mut er,
                &resolver,
                &table_entity_indices,
                tref.schema.as_deref(),
                &tref.name,
            )?;
            if !er.entities[ent_idx].group_tints.contains(&g_idx) {
                er.entities[ent_idx].group_tints.push(g_idx);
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
            group_tints: Vec::new(),
            card_tint: ErCardTint::EnumCard,
            inline_style: StyleProps::default(),
            explicit_tooltip: None,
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
            group_tints: Vec::new(),
            card_tint: ErCardTint::StickyNote,
            inline_style: StyleProps::default(),
            explicit_tooltip: None,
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
                let to_nullable = column_is_explicitly_nullable(&doc, &resolver, &iref.target);
                let from_cols = vec![col.name.clone()];
                let rel = build_relation(
                    from_ent,
                    to_ent,
                    &from_cols,
                    &iref.target.columns,
                    from_nullable,
                    to_nullable,
                    iref.op,
                    RelMeta {
                        delete: iref.delete.as_deref(),
                        update: iref.update.as_deref(),
                        ..Default::default()
                    },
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
        let from_nullable = column_is_explicitly_nullable(&doc, &resolver, &r.left);
        let to_nullable = column_is_explicitly_nullable(&doc, &resolver, &r.right);
        let rel = build_relation(
            from_ent,
            to_ent,
            &r.left.columns,
            &r.right.columns,
            from_nullable,
            to_nullable,
            r.op,
            RelMeta {
                name: r.name.as_deref(),
                color: r.color.as_deref(),
                delete: r.delete.as_deref(),
                update: r.update.as_deref(),
            },
        );
        push_relation(&mut er, &mut seen_rels, rel);
    }

    Ok(er)
}
