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

//! Mermaid `requirementDiagram` parser lowering into [`diagram::class`].

use super::super::canvas::Canvas;
use super::super::diagram::class::{
    self as diag_class, ClassMember, ClassNode, ClassRelation, ParsedClassDiagram,
};
use super::super::diagram::text::split_lines;
use super::super::error::{Error, Result};
use super::super::limits::{charge_edges_diagram, charge_nodes_diagram, check_nesting_diagram};
use super::super::timeline_chart::wrap_text;
use super::MermaidChart;
use super::draw::EdgeMarker;
use super::parse_click_link;
use super::preprocess::{Direction, SourceLine, StyleDirective, try_parse_style_directive};
use super::style::{StyleProps, split_inline_classes, unquote_text};

const REQ_FONT_SIZE: f32 = 12.0;
const REQ_WRAP_WIDTH: f32 = 240.0;
const REQ_WRAP_MAX_LINES: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BlockKind {
    Requirement,
    FunctionalRequirement,
    InterfaceRequirement,
    PerformanceRequirement,
    PhysicalRequirement,
    DesignConstraint,
    Element,
}

impl BlockKind {
    fn from_keyword(kw: &str) -> Option<Self> {
        match kw.to_ascii_lowercase().as_str() {
            "requirement" => Some(Self::Requirement),
            "functionalrequirement" => Some(Self::FunctionalRequirement),
            "interfacerequirement" => Some(Self::InterfaceRequirement),
            "performancerequirement" => Some(Self::PerformanceRequirement),
            "physicalrequirement" => Some(Self::PhysicalRequirement),
            "designconstraint" => Some(Self::DesignConstraint),
            "element" => Some(Self::Element),
            _ => None,
        }
    }

    fn annotation(self) -> &'static str {
        match self {
            Self::Requirement => "«Requirement»",
            Self::FunctionalRequirement => "«Functional Requirement»",
            Self::InterfaceRequirement => "«Interface Requirement»",
            Self::PerformanceRequirement => "«Performance Requirement»",
            Self::PhysicalRequirement => "«Physical Requirement»",
            Self::DesignConstraint => "«Design Constraint»",
            Self::Element => "«Element»",
        }
    }

    fn is_element(self) -> bool {
        matches!(self, Self::Element)
    }
}

struct OpenBlock {
    idx: usize,
    kind: BlockKind,
    open_line: usize,
}

fn ensure_node(cd: &mut ParsedClassDiagram, raw_name: &str, line_no: usize) -> Result<usize> {
    let (head, inline_classes) = split_inline_classes(raw_name.trim());
    let name = unquote_text(head.trim());
    let idx = if let Some(&existing) = cd.node_map.get(&name) {
        existing
    } else {
        charge_nodes_diagram("mermaid", Some(line_no), 1, "Mermaid requirement node")?;
        let idx = cd.nodes.len();
        cd.nodes.push(ClassNode {
            id: name.clone(),
            display_name: Some(name.clone()),
            annotation: None,
            fields: Vec::new(),
            methods: Vec::new(),
            is_note: false,
            note_text: None,
            subgraph: None,
            attach_to: None,
            classes: Vec::new(),
            inline_style: StyleProps::default(),
        });
        cd.node_map.insert(name, idx);
        idx
    };
    for c in inline_classes {
        if !cd.nodes[idx].classes.contains(&c) {
            cd.nodes[idx].classes.push(c);
        }
    }
    Ok(idx)
}

fn find_outside_quotes(s: &str, pat: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let pbytes = pat.as_bytes();
    let mut quote: Option<u8> = None;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if b == b'"' || b == b'\'' {
            quote = Some(b);
            i += 1;
            continue;
        }
        if s.is_char_boundary(i) && bytes[i..].starts_with(pbytes) {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn rfind_outside_quotes(s: &str, ch: u8) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut quote: Option<u8> = None;
    let mut found: Option<usize> = None;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
        } else if b == b'"' || b == b'\'' {
            quote = Some(b);
        } else if b == ch {
            found = Some(i);
        }
        i += 1;
    }
    found
}

struct ParsedRelation<'a> {
    src: &'a str,
    rel: &'a str,
    dst: &'a str,
}

fn try_parse_relation(trimmed: &str) -> Option<ParsedRelation<'_>> {
    // Forward: `<src> - <rel> -> <dst>`
    if let Some(arrow_pos) = find_outside_quotes(trimmed, "->") {
        let before_arrow = trimmed[..arrow_pos].trim_end();
        let after_arrow = trimmed[arrow_pos + 2..].trim();
        if let Some(dash_pos) = rfind_outside_quotes(before_arrow, b'-') {
            let src = before_arrow[..dash_pos].trim();
            let rel = before_arrow[dash_pos + 1..].trim();
            if !src.is_empty() && !rel.is_empty() && !after_arrow.is_empty() {
                return Some(ParsedRelation {
                    src,
                    rel,
                    dst: after_arrow,
                });
            }
        }
    }
    // Reverse: `<dst> <- <rel> - <src>`
    if let Some(arrow_pos) = find_outside_quotes(trimmed, "<-") {
        let dst = trimmed[..arrow_pos].trim();
        let after_arrow = trimmed[arrow_pos + 2..].trim_start();
        if let Some(dash_pos) = find_outside_quotes(after_arrow, "-") {
            let rel = after_arrow[..dash_pos].trim();
            let src = after_arrow[dash_pos + 1..].trim();
            if !dst.is_empty() && !rel.is_empty() && !src.is_empty() {
                return Some(ParsedRelation { src, rel, dst });
            }
        }
    }
    None
}

fn normalize_risk(raw: &str, line_no: usize) -> Result<&'static str> {
    match raw.to_ascii_lowercase().as_str() {
        "low" => Ok("Low"),
        "medium" => Ok("Medium"),
        "high" => Ok("High"),
        _ => Err(Error::Mermaid {
            line: Some(line_no),
            message: format!("unknown requirement risk `{raw}` (expected Low, Medium, or High)"),
        }),
    }
}

fn normalize_verify_method(raw: &str, line_no: usize) -> Result<&'static str> {
    match raw.to_ascii_lowercase().as_str() {
        "analysis" => Ok("Analysis"),
        "inspection" => Ok("Inspection"),
        "test" => Ok("Test"),
        "demonstration" => Ok("Demonstration"),
        _ => Err(Error::Mermaid {
            line: Some(line_no),
            message: format!(
                "unknown requirement verifymethod `{raw}` (expected Analysis, Inspection, Test, or Demonstration)"
            ),
        }),
    }
}

fn normalize_relation(raw: &str, line_no: usize) -> Result<&'static str> {
    match raw.to_ascii_lowercase().as_str() {
        "contains" => Ok("contains"),
        "copies" => Ok("copies"),
        "derives" => Ok("derives"),
        "satisfies" => Ok("satisfies"),
        "verifies" => Ok("verifies"),
        "refines" => Ok("refines"),
        "traces" => Ok("traces"),
        _ => Err(Error::Mermaid {
            line: Some(line_no),
            message: format!(
                "unknown requirement relationship `{raw}` (expected contains, copies, derives, satisfies, verifies, refines, or traces)"
            ),
        }),
    }
}

fn push_field(node: &mut ClassNode, line: String) {
    node.fields.push(ClassMember {
        text: line,
        is_method: false,
        is_abstract: false,
        is_static: false,
    });
}

fn parse_block_header(trimmed: &str, line_no: usize) -> Result<Option<(BlockKind, &str)>> {
    let Some(no_brace) = trimmed.strip_suffix('{') else {
        return Ok(None);
    };
    let head = no_brace.trim();
    let Some(ws) = head.find(char::is_whitespace) else {
        return Ok(None);
    };
    let kw = &head[..ws];
    let Some(kind) = BlockKind::from_keyword(kw) else {
        return Ok(None);
    };
    let name = head[ws..].trim();
    if name.is_empty() {
        return Err(Error::Mermaid {
            line: Some(line_no),
            message: format!("expected name after `{kw}`"),
        });
    }
    Ok(Some((kind, name)))
}

fn parse_requirement_diagram(lines: &[SourceLine]) -> Result<ParsedClassDiagram> {
    let mut cd = ParsedClassDiagram::new();
    let mut open_block: Option<OpenBlock> = None;
    let mut in_acc_descr_block = false;

    for sl in lines {
        let trimmed = sl.text.trim();
        if trimmed.is_empty() {
            continue;
        }
        if in_acc_descr_block {
            if trimmed.contains('}') {
                in_acc_descr_block = false;
            }
            continue;
        }
        if trimmed.starts_with("accTitle") {
            continue;
        }
        if trimmed.starts_with("accDescr") {
            if trimmed.contains('{') && !trimmed.contains('}') {
                in_acc_descr_block = true;
            }
            continue;
        }

        if let Some(ref blk) = open_block {
            if trimmed == "}" {
                open_block = None;
                continue;
            }
            let Some((raw_k, raw_v)) = trimmed.split_once(':') else {
                return Err(Error::Mermaid {
                    line: Some(sl.line_no),
                    message: format!(
                        "invalid requirement block entry `{trimmed}` (expected `key: value`)"
                    ),
                });
            };
            let key = raw_k.trim().to_ascii_lowercase();
            let val = unquote_text(raw_v.trim());
            let node = &mut cd.nodes[blk.idx];
            if blk.kind.is_element() {
                match key.as_str() {
                    "type" => push_field(node, format!("Type: {val}")),
                    "docref" => push_field(node, format!("Doc Ref: {val}")),
                    _ => {
                        return Err(Error::Mermaid {
                            line: Some(sl.line_no),
                            message: format!(
                                "unknown element property `{}` (expected type or docref)",
                                raw_k.trim()
                            ),
                        });
                    }
                }
            } else {
                match key.as_str() {
                    "id" => push_field(node, format!("ID: {val}")),
                    "text" => {
                        let pieces = split_lines(&val);
                        for (i, piece) in pieces.into_iter().enumerate() {
                            if i == 0 {
                                push_field(node, format!("Text: {piece}"));
                            } else if !piece.is_empty() {
                                push_field(node, piece);
                            }
                        }
                    }
                    "risk" => {
                        let norm = normalize_risk(&val, sl.line_no)?;
                        push_field(node, format!("Risk: {norm}"));
                    }
                    "verifymethod" => {
                        let norm = normalize_verify_method(&val, sl.line_no)?;
                        push_field(node, format!("Verify Method: {norm}"));
                    }
                    _ => {
                        return Err(Error::Mermaid {
                            line: Some(sl.line_no),
                            message: format!(
                                "unknown requirement property `{}` (expected id, text, risk, or verifymethod)",
                                raw_k.trim()
                            ),
                        });
                    }
                }
            }
            continue;
        }

        if let Some(rest) = trimmed
            .strip_prefix("click ")
            .or_else(|| trimmed.strip_prefix("link "))
        {
            if let Some((id, link)) = parse_click_link(rest) {
                cd.links.insert(id, link);
            }
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("direction")
            && rest.starts_with(char::is_whitespace)
        {
            if let Some(dir) = Direction::from_token(rest.trim()) {
                cd.direction = dir;
            }
            continue;
        }

        match try_parse_style_directive(trimmed, sl.line_no)? {
            Some(StyleDirective::ClassDef(name, props)) => {
                cd.class_defs.insert(name, props);
                continue;
            }
            Some(StyleDirective::ClassAssign { ids, classes }) => {
                for id in ids {
                    let idx = ensure_node(&mut cd, &id, sl.line_no)?;
                    for c in &classes {
                        if !cd.nodes[idx].classes.contains(c) {
                            cd.nodes[idx].classes.push(c.clone());
                        }
                    }
                }
                continue;
            }
            Some(StyleDirective::NodeStyle { ids, props }) => {
                for id in ids {
                    let idx = ensure_node(&mut cd, &id, sl.line_no)?;
                    cd.nodes[idx].inline_style.merge_from(&props);
                }
                continue;
            }
            None => {}
        }

        if let Some((kind, raw_name)) = parse_block_header(trimmed, sl.line_no)? {
            check_nesting_diagram("mermaid", Some(sl.line_no), 1, "Mermaid requirement block")?;
            let idx = ensure_node(&mut cd, raw_name, sl.line_no)?;
            cd.nodes[idx].annotation = Some(kind.annotation().to_string());
            open_block = Some(OpenBlock {
                idx,
                kind,
                open_line: sl.line_no,
            });
            continue;
        }

        if let Some(rel) = try_parse_relation(trimmed) {
            let rel_name = normalize_relation(rel.rel, sl.line_no)?;
            let src_idx = ensure_node(&mut cd, rel.src, sl.line_no)?;
            let dst_idx = ensure_node(&mut cd, rel.dst, sl.line_no)?;
            charge_edges_diagram(
                "mermaid",
                Some(sl.line_no),
                1,
                "Mermaid requirement relation",
            )?;
            let is_contains = rel_name == "contains";
            cd.relations.push(ClassRelation {
                from: src_idx,
                to: dst_idx,
                start_marker: if is_contains {
                    EdgeMarker::Lollipop
                } else {
                    EdgeMarker::None
                },
                end_marker: if is_contains {
                    EdgeMarker::None
                } else {
                    EdgeMarker::OpenArrow
                },
                dashed: !is_contains,
                card_left: None,
                card_right: None,
                label: Some(format!("«{rel_name}»")),
            });
            continue;
        }

        return Err(Error::Mermaid {
            line: Some(sl.line_no),
            message: format!("unrecognized statement `{trimmed}` in requirementDiagram"),
        });
    }

    if let Some(blk) = open_block {
        return Err(Error::Mermaid {
            line: Some(blk.open_line),
            message: "unclosed requirementDiagram block (missing `}`)".to_string(),
        });
    }

    Ok(cd)
}

fn wrap_requirement_fields(cd: &mut ParsedClassDiagram, font_family: &str) {
    for node in &mut cd.nodes {
        if node.fields.is_empty() {
            continue;
        }
        let mut wrapped = Vec::with_capacity(node.fields.len());
        for member in node.fields.drain(..) {
            for line in wrap_text(
                font_family,
                REQ_FONT_SIZE,
                &member.text,
                REQ_WRAP_WIDTH,
                REQ_WRAP_MAX_LINES,
            ) {
                if !line.is_empty() {
                    wrapped.push(ClassMember {
                        text: line,
                        is_method: false,
                        is_abstract: false,
                        is_static: false,
                    });
                }
            }
        }
        node.fields = wrapped;
    }
}

pub(crate) fn render(
    chart: &MermaidChart,
    theme_name: &str,
    fm_title: Option<&str>,
    lines: &[SourceLine],
) -> Result<(Canvas, f32, f32)> {
    let mut cd = parse_requirement_diagram(lines)?;
    if cd.nodes.is_empty() {
        return Err(Error::Mermaid {
            line: lines.first().map(|l| l.line_no),
            message: "requirementDiagram has no requirements or elements".to_string(),
        });
    }
    cd.title = fm_title.map(str::to_string);
    let (theme, palette) = chart.resolve_theme_and_palette(theme_name);
    let font_family = chart.resolved_font_family(&theme);
    wrap_requirement_fields(&mut cd, &font_family);
    let ctx = chart.diagram_context(&theme, &palette, &font_family);
    diag_class::render(&ctx, &mut cd)
}

#[cfg(test)]
mod tests {
    use super::super::preprocess::preprocess;
    use super::*;

    #[test]
    fn renders_requirements_elements_and_bidirectional_relations() {
        let src = r#"
requirementDiagram
    requirement test_req {
        id: 1
        text: the test text should wrap cleanly when long enough to span rows.
        risk: high
        verifymethod: test
    }
    functionalRequirement func_req {
        id: 1.1
        text: validate input
        risk: medium
        verifymethod: inspection
    }
    element test_entity {
        type: simulation
        docref: DOC-01
    }
    test_entity - satisfies -> test_req
    func_req <- derives - test_req
"#;
        let prep = preprocess(src).unwrap();
        let chart = MermaidChart::new(src);
        let (canvas, w, h) = render(&chart, "light", prep.title.as_deref(), &prep.lines).unwrap();
        let svg = canvas.svg().unwrap();
        assert!(svg.starts_with("<svg") && w > 100.0 && h > 100.0);
        assert!(svg.contains("«Requirement»"));
        assert!(svg.contains("«Functional Requirement»"));
        assert!(svg.contains("«Element»"));
        assert!(svg.contains("test_req"));
        assert!(svg.contains("test_entity"));
        assert!(svg.contains("«satisfies»"));
        assert!(svg.contains("«derives»"));
    }

    #[test]
    fn supports_quoted_names_with_hyphens_and_all_requirement_kinds() {
        let src = r#"
requirementDiagram
    interfaceRequirement "API - V1" {
        id: 2.1
        text: REST endpoint
        risk: low
        verifymethod: analysis
    }
    performanceRequirement "Latency - P99" {
        id: 2.2
        text: under 10ms
        risk: high
        verifymethod: demonstration
    }
    "API - V1" - traces -> "Latency - P99"
"#;
        let prep = preprocess(src).unwrap();
        let chart = MermaidChart::new(src);
        let (canvas, _, _) = render(&chart, "light", prep.title.as_deref(), &prep.lines).unwrap();
        let svg = canvas.svg().unwrap();
        assert!(svg.contains("API - V1"));
        assert!(svg.contains("Latency - P99"));
        assert!(svg.contains("«traces»"));
    }

    #[test]
    fn rejects_empty_or_unclosed_requirement_diagram_with_mermaid_error() {
        let empty = preprocess("requirementDiagram").unwrap();
        let chart = MermaidChart::new("requirementDiagram");
        let err = render(&chart, "light", None, &empty.lines)
            .map(|_| ())
            .unwrap_err();
        assert_eq!("mermaid", err.code());

        let unclosed = preprocess("requirementDiagram\n  requirement R1 {\n    id: 1").unwrap();
        let err2 = parse_requirement_diagram(&unclosed.lines)
            .unwrap_err()
            .to_string();
        assert!(err2.contains("line 2"), "{err2}");
    }
}
