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

//! Compact SVG output: the same picture in fewer bytes.
//!
//! [`compact_svg`] rewrites a chart's SVG the way an optimizer such as svgo
//! would, without changing what is drawn:
//!
//! - whitespace between elements (outside `<text>` / `<tspan>`) is dropped;
//! - `line`, `rect` (without corner radius), `polygon` and `polyline` become
//!   paths, path data is written with relative coordinates, `h`/`v`
//!   shorthands and minimal separators, and adjacent paths that share their
//!   attributes are merged (grid lines, axis ticks), unless they carry
//!   `data-*` attributes;
//! - attributes shared by every child of a group move onto the group, and a
//!   font family shared by every text moves onto the root;
//! - default values (`stroke-width="1"`, `x="0"`), leading zeros (`.45`) and
//!   long hex colors (`#fff`) are shortened; attribute-less groups are
//!   removed.
//!
//! `data-*` attributes, classes, `<title>` tooltips and `<style>` blocks are
//! kept as they are. The rewriter understands the markup this crate emits
//! (elements, attributes in double quotes, text, no comments or CDATA); other
//! SVG is passed through where it is not understood.

use std::borrow::Cow;

/// Rewrites `svg` into a compact form that renders the same; see the module
/// documentation for what is changed.
pub fn compact_svg(svg: &str) -> String {
    let Some(mut root) = parse(svg) else {
        return svg.to_string();
    };
    compact_element_tree(&mut root);
    let mut out = String::with_capacity(svg.len());
    serialize(&root, &mut out);
    out
}

/// Runs all structural/attribute/path compaction passes directly on a parsed or
/// directly constructed [`Element`] tree without XML parsing overhead.
pub(crate) fn compact_element_tree(root: &mut Element<'_>) {
    hoist_font_family(root);
    compact_node(root, InheritedState::default());
}

#[derive(Debug, Clone)]
pub(crate) enum Node<'a> {
    Element(Element<'a>),
    /// Raw markup between tags (already escaped; whitespace outside `<text>`/`<tspan>` trimmed), kept verbatim.
    Text(Cow<'a, str>),
}

#[derive(Debug, Clone)]
pub(crate) struct Element<'a> {
    pub(crate) name: Cow<'a, str>,
    pub(crate) attrs: Vec<(Cow<'a, str>, Cow<'a, str>)>,
    pub(crate) children: Vec<Node<'a>>,
}

impl<'a> Element<'a> {
    pub(crate) fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k.as_ref() == name)
            .map(|(_, v)| v.as_ref())
    }
    pub(crate) fn remove_attr(&mut self, name: &str) -> Option<Cow<'a, str>> {
        let pos = self.attrs.iter().position(|(k, _)| k.as_ref() == name)?;
        Some(self.attrs.remove(pos).1)
    }
    pub(crate) fn set_attr(&mut self, name: &'static str, value: Cow<'a, str>) {
        if let Some(slot) = self.attrs.iter_mut().find(|(k, _)| k.as_ref() == name) {
            slot.1 = value;
        } else {
            self.attrs.push((Cow::Borrowed(name), value));
        }
    }
    pub(crate) fn child_elements(&self) -> impl Iterator<Item = &Element<'a>> {
        self.children.iter().filter_map(|c| match c {
            Node::Element(e) => Some(e),
            Node::Text(_) => None,
        })
    }
    pub(crate) fn is_only_elements(&self) -> bool {
        self.children.iter().all(|c| matches!(c, Node::Element(_)))
    }
}

// ---------------------------------------------------------------------------
// Parsing: just enough XML for the markup this crate produces.

pub(crate) fn parse(svg: &str) -> Option<Element<'_>> {
    let mut stack: Vec<Element<'_>> = Vec::with_capacity(16);
    stack.push(Element {
        name: Cow::Borrowed(""),
        attrs: Vec::new(),
        children: Vec::with_capacity(1),
    });
    let bytes = svg.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'<' {
            let end = svg[i..].find('<').map(|p| i + p).unwrap_or(bytes.len());
            let raw = &svg[i..end];
            let preserve_ws = stack
                .last()
                .is_some_and(|el| matches!(el.name.as_ref(), "text" | "tspan"));
            let text = if preserve_ws { raw } else { raw.trim() };
            if !text.is_empty() {
                stack
                    .last_mut()?
                    .children
                    .push(Node::Text(Cow::Borrowed(text)));
            }
            i = end;
            continue;
        }
        if bytes[i..].starts_with(b"</") {
            let end = i + svg[i..].find('>')?;
            let name = svg[i + 2..end].trim();
            let element = stack.pop()?;
            if element.name.as_ref() != name {
                return None;
            }
            stack.last_mut()?.children.push(Node::Element(element));
            i = end + 1;
            continue;
        }
        if bytes[i..].starts_with(b"<?") || bytes[i..].starts_with(b"<!") {
            // Declarations and comments are not part of this crate's output.
            return None;
        }
        // Start tag: name, then attributes up to `>` or `/>`.
        let mut j = i + 1;
        while j < bytes.len()
            && !bytes[j].is_ascii_whitespace()
            && bytes[j] != b'>'
            && bytes[j] != b'/'
        {
            j += 1;
        }
        let name = Cow::Borrowed(&svg[i + 1..j]);
        let mut attrs = Vec::new();
        let self_closing;
        loop {
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j >= bytes.len() {
                return None;
            }
            if bytes[j] == b'>' {
                self_closing = false;
                j += 1;
                break;
            }
            if bytes[j] == b'/' {
                self_closing = true;
                j = j + 1 + svg[j + 1..].find('>')? + 1;
                break;
            }
            let eq = j + svg[j..].find('=')?;
            let key = svg[j..eq].trim();
            let quote = eq + 1 + svg[eq + 1..].find('"')?;
            let close = quote + 1 + svg[quote + 1..].find('"')?;
            attrs.push((Cow::Borrowed(key), Cow::Borrowed(&svg[quote + 1..close])));
            j = close + 1;
        }
        let element = Element {
            name,
            attrs,
            children: Vec::new(),
        };
        if self_closing {
            stack.last_mut()?.children.push(Node::Element(element));
        } else {
            stack.push(element);
        }
        i = j;
    }
    let mut document = stack.pop()?;
    if !stack.is_empty() || document.children.len() != 1 {
        return None;
    }
    match document.children.pop()? {
        Node::Element(root) => Some(root),
        Node::Text(_) => None,
    }
}

pub(crate) fn serialize(element: &Element<'_>, out: &mut String) {
    out.push('<');
    out.push_str(element.name.as_ref());
    for (k, v) in element.attrs.iter() {
        out.push(' ');
        out.push_str(k.as_ref());
        out.push_str("=\"");
        out.push_str(v.as_ref());
        out.push('"');
    }
    if element.children.is_empty() {
        out.push_str("/>");
        return;
    }
    out.push('>');
    for child in element.children.iter() {
        match child {
            Node::Element(e) => serialize(e, out),
            Node::Text(t) => out.push_str(t.as_ref()),
        }
    }
    out.push_str("</");
    out.push_str(element.name.as_ref());
    out.push('>');
}

// ---------------------------------------------------------------------------
// Rewrites.

const INHERITABLE: &[&str] = &[
    "fill",
    "fill-opacity",
    "stroke",
    "stroke-opacity",
    "stroke-width",
    "stroke-dasharray",
    "font-family",
    "font-size",
    "font-weight",
    "text-anchor",
    "dominant-baseline",
];

#[derive(Clone, Copy, Default)]
struct InheritedState {
    stroke_width: bool,
    text_anchor: bool,
    dominant_baseline: bool,
    url_fill: bool,
    url_stroke: bool,
}

fn uses_url_paint(own: Option<&str>, inherited: bool) -> bool {
    match own {
        Some(v) => v.contains("url(#"),
        None => inherited,
    }
}

fn compact_node(element: &mut Element<'_>, inherited: InheritedState) {
    // Children first (bottom-up), so groups see already-compacted shapes.
    let child_state = InheritedState {
        stroke_width: inherited.stroke_width || element.attr("stroke-width").is_some(),
        text_anchor: inherited.text_anchor || element.attr("text-anchor").is_some(),
        dominant_baseline: inherited.dominant_baseline
            || element.attr("dominant-baseline").is_some(),
        url_fill: uses_url_paint(element.attr("fill"), inherited.url_fill),
        url_stroke: uses_url_paint(element.attr("stroke"), inherited.url_stroke),
    };
    for child in element.children.iter_mut() {
        if let Node::Element(e) = child {
            compact_node(e, child_state);
        }
    }
    collapse_groups(element);
    shape_to_path(element);
    hoist_to_group(element);
    // Re-evaluate after `hoist_to_group`, which can hoist `fill`/`stroke="url(#...)"` onto `<g>`.
    let merge_url_fill = uses_url_paint(element.attr("fill"), inherited.url_fill);
    let merge_url_stroke = uses_url_paint(element.attr("stroke"), inherited.url_stroke);
    merge_paths(element, merge_url_fill, merge_url_stroke);
    tidy_attrs(element, inherited);
}

fn is_collapsible_empty_group(e: &Element<'_>) -> bool {
    e.name.as_ref() == "g"
        && e.attrs.is_empty()
        && !e
            .children
            .iter()
            .any(|c| matches!(c, Node::Element(ce) if ce.name.as_ref() == "title"))
}

/// Splices the children of attribute-less `<g>` children into `element`,
/// preserving any group carrying a `<title>` tooltip child.
fn collapse_groups(element: &mut Element<'_>) {
    if !element
        .children
        .iter()
        .any(|c| matches!(c, Node::Element(e) if is_collapsible_empty_group(e)))
    {
        return;
    }
    let mut children = Vec::with_capacity(element.children.len());
    for child in element.children.drain(..) {
        match child {
            Node::Element(e) if is_collapsible_empty_group(&e) => {
                children.extend(e.children);
            }
            other => children.push(other),
        }
    }
    element.children = children;
}

/// Turns simple shapes into paths (which then take relative coordinates
/// and can be merged) and compacts every path's data.
fn shape_to_path(element: &mut Element<'_>) {
    let compacted = match element.name.as_ref() {
        "line" => {
            let attrs = &mut element.attrs;
            let (x1, y1, x2, y2) = (
                take_number(attrs, "x1"),
                take_number(attrs, "y1"),
                take_number(attrs, "x2"),
                take_number(attrs, "y2"),
            );
            Some(write_path(&[Seg::M(x1, y1), Seg::L(x2, y2)]))
        }
        "rect" if element_has_no_radius(&element.attrs) => {
            let attrs = &mut element.attrs;
            let (x, y, w, h) = (
                take_number(attrs, "x"),
                take_number(attrs, "y"),
                take_number(attrs, "width"),
                take_number(attrs, "height"),
            );
            attrs.retain(|(k, _)| k.as_ref() != "rx" && k.as_ref() != "ry");
            Some(write_path(&[
                Seg::M(x, y),
                Seg::L(x + w, y),
                Seg::L(x + w, y + h),
                Seg::L(x, y + h),
                Seg::Z,
            ]))
        }
        "polygon" | "polyline" => {
            let is_polygon = element.name.as_ref() == "polygon";
            let points = element
                .attrs
                .iter()
                .position(|(k, _)| k.as_ref() == "points")
                .map(|p| element.attrs.remove(p).1)
                .unwrap_or_default();
            let mut segs = Vec::with_capacity(points.len() / 8 + usize::from(is_polygon));
            let mut scanner = TokenScanner::new(points.as_ref());
            let mut pending: Option<Dec> = None;
            let mut first = true;
            while let Some(s) = scanner.next_number_str() {
                if let Some(val) = Dec::parse(s) {
                    if let Some(x) = pending.take() {
                        segs.push(if first {
                            first = false;
                            Seg::M(x, val)
                        } else {
                            Seg::L(x, val)
                        });
                    } else {
                        pending = Some(val);
                    }
                }
            }
            if is_polygon {
                segs.push(Seg::Z);
            }
            Some(write_path(&segs))
        }
        "path" => {
            if let Some(pos) = element.attrs.iter().position(|(k, _)| k.as_ref() == "d")
                && let Some(segs) = parse_path(element.attrs[pos].1.as_ref())
            {
                let d_str = write_path(&segs);
                if pos == 0 {
                    element.attrs[0].1 = Cow::Owned(d_str);
                } else {
                    element.attrs.remove(pos);
                    element
                        .attrs
                        .insert(0, (Cow::Borrowed("d"), Cow::Owned(d_str)));
                }
            }
            return;
        }
        _ => None,
    };
    if let Some(d_str) = compacted {
        element.name = Cow::Borrowed("path");
        // `d` first, like the rest of the crate's paths.
        element
            .attrs
            .insert(0, (Cow::Borrowed("d"), Cow::Owned(d_str)));
    }
}

fn element_has_no_radius(attrs: &[(Cow<'_, str>, Cow<'_, str>)]) -> bool {
    !attrs
        .iter()
        .any(|(k, v)| (k.as_ref() == "rx" || k.as_ref() == "ry") && v.as_ref() != "0")
}

fn take_number(attrs: &mut Vec<(Cow<'_, str>, Cow<'_, str>)>, name: &str) -> Dec {
    attrs
        .iter()
        .position(|(k, _)| k.as_ref() == name)
        .map(|p| attrs.remove(p).1)
        .and_then(|v| Dec::parse(v.as_ref()))
        .unwrap_or_default()
}

/// Moves attributes shared by every child element onto the group.
fn hoist_to_group(element: &mut Element<'_>) {
    if element.name.as_ref() != "g" || element.children.len() < 2 || !element.is_only_elements() {
        return;
    }
    for &attr in INHERITABLE {
        let mut shared: Option<&str> = None;
        let mut all = true;
        for child in element.child_elements() {
            match child.attr(attr) {
                Some(v) if shared.is_none_or(|s| s == v) => shared = Some(v),
                _ => {
                    all = false;
                    break;
                }
            }
        }
        if all && shared.is_some() {
            let mut hoisted = None;
            for child in element.children.iter_mut() {
                if let Node::Element(e) = child {
                    let removed = e.remove_attr(attr);
                    if hoisted.is_none() {
                        hoisted = removed;
                    }
                }
            }
            if let Some(value) = hoisted {
                element.set_attr(attr, value);
            }
        }
    }
}

/// Puts a font family shared by every `<text>` on the root element, and strips
/// redundant `font-family` attributes from descendants.
fn hoist_font_family(root: &mut Element<'_>) {
    #[derive(Clone, Copy)]
    enum SharedFont<'a> {
        Unseen,
        Same(&'a str),
        Mixed,
    }

    fn scan<'a>(e: &'a Element<'a>, inherited: Option<&'a str>, state: &mut SharedFont<'a>) {
        let eff = e.attr("font-family").or(inherited);
        if e.name.as_ref() == "text" {
            match (*state, eff) {
                (SharedFont::Unseen, Some(fam)) => *state = SharedFont::Same(fam),
                (SharedFont::Same(prev), Some(fam)) if prev == fam => {}
                _ => {
                    *state = SharedFont::Mixed;
                    return;
                }
            }
        }
        for child in e.child_elements() {
            scan(child, eff, state);
            if matches!(*state, SharedFont::Mixed) {
                return;
            }
        }
    }

    fn strip_all(e: &mut Element<'_>, is_root: bool) {
        if !is_root {
            e.remove_attr("font-family");
        }
        for child in e.children.iter_mut() {
            if let Node::Element(c) = child {
                strip_all(c, false);
            }
        }
    }

    fn strip_redundant(e: &mut Element<'_>, inherited: Option<&str>, is_root: bool) {
        let own = e.attr("font-family").map(str::to_owned);
        let eff = if !is_root && let (Some(inh), Some(cur)) = (inherited, own.as_deref()) {
            if inh == cur {
                e.remove_attr("font-family");
            }
            Some(cur)
        } else {
            own.as_deref().or(inherited)
        };
        let next_inh = eff.map(str::to_owned);
        for child in e.children.iter_mut() {
            if let Node::Element(c) = child {
                strip_redundant(c, next_inh.as_deref(), false);
            }
        }
    }

    let mut state = SharedFont::Unseen;
    scan(root, None, &mut state);
    if let SharedFont::Same(family) = state {
        let family = family.to_string();
        strip_all(root, true);
        root.set_attr("font-family", Cow::Owned(family));
    } else if root.attr("font-family").is_some() {
        strip_redundant(root, None, true);
    }
}

fn is_mergeable_path(
    el: &Element<'_>,
    inherited_url_fill: bool,
    inherited_url_stroke: bool,
) -> bool {
    el.name.as_ref() == "path"
        && el.children.is_empty()
        && !el.attrs.iter().any(|(k, _)| k.starts_with("data-"))
        && el.attr("pathLength").is_none()
        && !uses_url_paint(el.attr("fill"), inherited_url_fill)
        && !uses_url_paint(el.attr("stroke"), inherited_url_stroke)
}

/// Merges runs of adjacent childless `<path>` siblings that share every
/// attribute but `d`. Paths with `data-*`, `pathLength`, or `url(#...)`
/// gradient paint (own or inherited) are never merged.
fn merge_paths(element: &mut Element<'_>, inherited_url_fill: bool, inherited_url_stroke: bool) {
    if element.children.len() < 2 {
        return;
    }
    let mut out_len = 0usize;
    let mut i = 0usize;
    while i < element.children.len() {
        let merged_into_prev = if out_len > 0 {
            let (head, tail) = element.children.split_at_mut(i);
            if let (Node::Element(prev), Node::Element(cur)) = (&mut head[out_len - 1], &tail[0])
                && is_mergeable_path(prev, inherited_url_fill, inherited_url_stroke)
                && is_mergeable_path(cur, inherited_url_fill, inherited_url_stroke)
                && same_attrs_but_d(&cur.attrs, &prev.attrs)
                && let Some(d_cur) = cur.attr("d")
                && let Some((_, d_prev)) = prev.attrs.iter_mut().find(|(k, _)| k.as_ref() == "d")
            {
                d_prev.to_mut().push_str(d_cur);
                true
            } else {
                false
            }
        } else {
            false
        };
        if !merged_into_prev {
            if out_len != i {
                element.children.swap(out_len, i);
            }
            out_len += 1;
        }
        i += 1;
    }
    element.children.truncate(out_len);
}

fn same_attrs_but_d(
    a: &[(Cow<'_, str>, Cow<'_, str>)],
    b: &[(Cow<'_, str>, Cow<'_, str>)],
) -> bool {
    a.iter()
        .filter(|(k, _)| k.as_ref() != "d")
        .eq(b.iter().filter(|(k, _)| k.as_ref() != "d"))
}

/// Drops defaults, shortens colors and numbers.
fn tidy_attrs(element: &mut Element<'_>, inherited: InheritedState) {
    let is_rect = element.name.as_ref() == "rect";
    element.attrs.retain(|(k, v)| {
        let k = k.as_ref();
        let v = v.as_ref();
        !matches!((k, v), ("fill-opacity", "1") | ("stroke-opacity", "1"))
            && !(is_rect && (k == "x" || k == "y") && v == "0")
            && !(k == "stroke-width" && v == "1" && !inherited.stroke_width)
            && !(k == "text-anchor" && v == "start" && !inherited.text_anchor)
            && !(k == "dominant-baseline" && v == "auto" && !inherited.dominant_baseline)
    });
    let mut dec_buf = [0_u8; 40];
    for (k, v) in element.attrs.iter_mut() {
        if let Some(short) = short_hex(v.as_ref()) {
            *v = Cow::Owned(short);
        } else if k.as_ref() != "d"
            && k.as_ref() != "points"
            && !k.starts_with("data-")
            && let Some(n) = Dec::parse(v.as_ref())
        {
            if n.scale <= 32 {
                let (formatted, _) = n.format_into(&mut dec_buf);
                if formatted != v.as_ref() {
                    *v = Cow::Owned(formatted.to_owned());
                }
            } else {
                let formatted = n.to_string();
                if formatted != v.as_ref() {
                    *v = Cow::Owned(formatted);
                }
            }
        }
    }
    if is_rect
        && let (Some(rx), Some(ry)) = (element.attr("rx"), element.attr("ry"))
        && rx == ry
    {
        element.remove_attr("ry");
    }
}

fn short_hex(value: &str) -> Option<String> {
    let hex = value.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let b = hex.as_bytes();
    if b[0] == b[1] && b[2] == b[3] && b[4] == b[5] {
        let mut s = String::with_capacity(4);
        s.push('#');
        s.push(b[0] as char);
        s.push(b[2] as char);
        s.push(b[4] as char);
        Some(s)
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Fixed-point decimals: coordinates are re-expressed relative to each other
// without any rounding, so the geometry is exactly the original.

/// A decimal number as `mantissa / 10^scale`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Dec {
    mantissa: i64,
    scale: u32,
}

impl Dec {
    #[inline]
    fn new(mut mantissa: i64, mut scale: u32) -> Dec {
        if mantissa == 0 {
            return Dec {
                mantissa: 0,
                scale: 0,
            };
        }
        while scale > 0 && mantissa % 10 == 0 {
            mantissa /= 10;
            scale -= 1;
        }
        Dec { mantissa, scale }
    }

    fn parse(text: &str) -> Option<Dec> {
        let text = text.trim();
        let bytes = text.as_bytes();
        if bytes.is_empty() {
            return None;
        }
        let (negative, digits) = match bytes[0] {
            b'-' => (true, &bytes[1..]),
            b'+' => (false, &bytes[1..]),
            _ => (false, bytes),
        };
        if digits.is_empty() {
            return None;
        }
        let mut mantissa: i64 = 0;
        let mut saw_dot = false;
        let mut has_digit = false;
        let mut scale: u32 = 0;
        for &b in digits {
            if b.is_ascii_digit() {
                has_digit = true;
                if saw_dot {
                    scale = scale.checked_add(1)?;
                }
                mantissa = mantissa.checked_mul(10)?.checked_add(i64::from(b - b'0'))?;
            } else if b == b'.' && !saw_dot {
                saw_dot = true;
            } else {
                return None;
            }
        }
        if !has_digit {
            return None;
        }
        Some(Dec::new(if negative { -mantissa } else { mantissa }, scale))
    }

    #[inline]
    fn rescale(self, scale: u32) -> Dec {
        if self.scale == scale {
            return self;
        }
        Dec {
            mantissa: self.mantissa * 10_i64.pow(scale - self.scale),
            scale,
        }
    }

    #[inline]
    fn is_zero(self) -> bool {
        self.mantissa == 0
    }

    /// Formats canonical normalized value (`self.scale <= 32`) into the tail
    /// of `buf` and returns `(slice, has_dot)`.
    fn format_into<'a>(&self, buf: &'a mut [u8; 40]) -> (&'a str, bool) {
        let d = Dec::new(self.mantissa, self.scale);
        let mut pos = buf.len();
        let neg = d.mantissa < 0;
        let mut mag = d.mantissa.unsigned_abs();

        if d.scale == 0 {
            if mag == 0 {
                pos -= 1;
                buf[pos] = b'0';
            } else {
                while mag > 0 {
                    pos -= 1;
                    buf[pos] = b'0' + (mag % 10) as u8;
                    mag /= 10;
                }
                if neg {
                    pos -= 1;
                    buf[pos] = b'-';
                }
            }
            let s = std::str::from_utf8(&buf[pos..]).unwrap_or("");
            return (s, false);
        }

        for _ in 0..d.scale {
            pos -= 1;
            buf[pos] = b'0' + (mag % 10) as u8;
            mag /= 10;
        }
        pos -= 1;
        buf[pos] = b'.';
        while mag > 0 {
            pos -= 1;
            buf[pos] = b'0' + (mag % 10) as u8;
            mag /= 10;
        }
        if neg {
            pos -= 1;
            buf[pos] = b'-';
        }
        let s = std::str::from_utf8(&buf[pos..]).unwrap_or("");
        (s, true)
    }

    /// Exact byte length when formatted.
    #[inline]
    fn formatted_len(&self) -> usize {
        let d = Dec::new(self.mantissa, self.scale);
        if d.mantissa == 0 {
            return 1;
        }
        let neg = usize::from(d.mantissa < 0);
        let digits = digit_count(d.mantissa.unsigned_abs());
        if d.scale == 0 {
            neg + digits
        } else {
            neg + 1 + digits.max(d.scale as usize)
        }
    }
}

#[inline]
fn digit_count(mut mag: u64) -> usize {
    if mag < 10 {
        return 1;
    }
    if mag < 100 {
        return 2;
    }
    if mag < 1_000 {
        return 3;
    }
    if mag < 10_000 {
        return 4;
    }
    if mag < 100_000 {
        return 5;
    }
    if mag < 1_000_000 {
        return 6;
    }
    let mut digits = 6;
    mag /= 1_000_000;
    while mag > 0 {
        digits += 1;
        mag /= 10;
    }
    digits
}

impl std::ops::Add for Dec {
    type Output = Dec;
    #[inline]
    fn add(self, other: Dec) -> Dec {
        if self.scale == other.scale {
            return Dec::new(self.mantissa + other.mantissa, self.scale);
        }
        let scale = self.scale.max(other.scale);
        Dec::new(
            self.rescale(scale).mantissa + other.rescale(scale).mantissa,
            scale,
        )
    }
}

impl std::ops::Sub for Dec {
    type Output = Dec;
    #[inline]
    fn sub(self, other: Dec) -> Dec {
        if self.scale == other.scale {
            return Dec::new(self.mantissa - other.mantissa, self.scale);
        }
        let scale = self.scale.max(other.scale);
        Dec::new(
            self.rescale(scale).mantissa - other.rescale(scale).mantissa,
            scale,
        )
    }
}

#[cold]
fn fmt_large_scale(mantissa: i64, scale: u32, f: &mut std::fmt::Formatter) -> std::fmt::Result {
    if mantissa < 0 {
        f.write_str("-")?;
    }
    let mut buf = [0_u8; 20];
    let mut pos = buf.len();
    let mut mag = mantissa.unsigned_abs();
    while mag > 0 {
        pos -= 1;
        buf[pos] = b'0' + (mag % 10) as u8;
        mag /= 10;
    }
    let digits = std::str::from_utf8(&buf[pos..]).unwrap_or("");
    let scale = scale as usize;
    if digits.len() <= scale {
        f.write_str(".")?;
        for _ in 0..(scale - digits.len()) {
            f.write_str("0")?;
        }
        f.write_str(digits)
    } else {
        let (int, frac) = digits.split_at(digits.len() - scale);
        f.write_str(int)?;
        f.write_str(".")?;
        f.write_str(frac)
    }
}

impl std::fmt::Display for Dec {
    /// Shortest form: no trailing zeros, no leading zero (`.5`, `-.5`, `12`).
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let d = Dec::new(self.mantissa, self.scale);
        if d.scale <= 32 {
            let mut buf = [0_u8; 40];
            let (s, _) = d.format_into(&mut buf);
            f.write_str(s)
        } else {
            fmt_large_scale(d.mantissa, d.scale, f)
        }
    }
}

// ---------------------------------------------------------------------------
// Path data.

#[derive(Debug, Clone, Copy, PartialEq)]
enum Seg {
    M(Dec, Dec),
    L(Dec, Dec),
    C(Dec, Dec, Dec, Dec, Dec, Dec),
    Q(Dec, Dec, Dec, Dec),
    /// rx, ry, rotation, large arc, sweep, x, y
    A(Dec, Dec, Dec, Dec, Dec, Dec, Dec),
    Z,
}

struct TokenScanner<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> TokenScanner<'a> {
    #[inline]
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    #[inline]
    fn skip_separators(&mut self) {
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b.is_ascii_digit() || b == b'.' || b == b'-' || b == b'+' || b.is_ascii_alphabetic()
            {
                break;
            }
            self.pos += 1;
        }
    }

    #[inline]
    fn next_number_str(&mut self) -> Option<&'a str> {
        let len = self.bytes.len();
        while self.pos < len {
            let b = self.bytes[self.pos];
            if b.is_ascii_digit() || b == b'.' || b == b'-' || b == b'+' {
                let start = self.pos;
                let mut has_dot = b == b'.';
                self.pos += 1;
                while self.pos < len {
                    let nb = self.bytes[self.pos];
                    if nb.is_ascii_digit() {
                        self.pos += 1;
                    } else if nb == b'.' && !has_dot {
                        has_dot = true;
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                return Some(&self.src[start..self.pos]);
            }
            self.pos += 1;
        }
        None
    }

    #[inline]
    fn next_dec(&mut self) -> Option<Dec> {
        self.skip_separators();
        let len = self.bytes.len();
        if self.pos >= len {
            return None;
        }
        let mut i = self.pos;
        let negative = match self.bytes[i] {
            b'-' => {
                i += 1;
                true
            }
            b'+' => {
                i += 1;
                false
            }
            b if b.is_ascii_digit() || b == b'.' => false,
            _ => return None,
        };
        let mut mantissa: i64 = 0;
        let mut saw_dot = false;
        let mut has_digit = false;
        let mut scale: u32 = 0;
        while i < len {
            let b = self.bytes[i];
            if b.is_ascii_digit() {
                has_digit = true;
                if saw_dot {
                    scale = scale.checked_add(1)?;
                }
                mantissa = mantissa.checked_mul(10)?.checked_add(i64::from(b - b'0'))?;
                i += 1;
            } else if b == b'.' && !saw_dot {
                saw_dot = true;
                i += 1;
            } else {
                break;
            }
        }
        self.pos = i;
        if !has_digit {
            return None;
        }
        Some(Dec::new(if negative { -mantissa } else { mantissa }, scale))
    }
}

/// Parses path data (absolute or relative commands, implicit repeats) into
/// absolute segments; `None` when a command is not understood.
fn parse_path(d: &str) -> Option<Vec<Seg>> {
    let mut scanner = TokenScanner::new(d);
    let mut segs = Vec::with_capacity(d.len() / 16);
    let mut cmd = 'M';
    let (mut cx, mut cy) = (Dec::default(), Dec::default());
    let (mut sx, mut sy) = (cx, cy);
    // Reflection points for the smooth variants.
    let mut last_c2: Option<(Dec, Dec)> = None;
    let mut last_q1: Option<(Dec, Dec)> = None;
    let mut first = true;
    loop {
        scanner.skip_separators();
        if scanner.pos >= scanner.bytes.len() {
            break;
        }
        let b = scanner.bytes[scanner.pos];
        if b.is_ascii_alphabetic() {
            scanner.pos += 1;
            cmd = b as char;
            if cmd == 'Z' || cmd == 'z' {
                segs.push(Seg::Z);
                cx = sx;
                cy = sy;
                last_c2 = None;
                last_q1 = None;
                continue;
            }
        } else if first {
            return None;
        } else if cmd == 'M' {
            cmd = 'L';
        } else if cmd == 'm' {
            cmd = 'l';
        }
        first = false;
        let relative = cmd.is_ascii_lowercase();
        let abs = |v: Dec, base: Dec| if relative { base + v } else { v };
        match cmd.to_ascii_uppercase() {
            'M' => {
                let (x, y) = (scanner.next_dec()?, scanner.next_dec()?);
                let (x, y) = (abs(x, cx), abs(y, cy));
                segs.push(Seg::M(x, y));
                cx = x;
                cy = y;
                sx = x;
                sy = y;
                last_c2 = None;
                last_q1 = None;
            }
            'L' | 'H' | 'V' => {
                let (x, y) = match cmd.to_ascii_uppercase() {
                    'H' => (abs(scanner.next_dec()?, cx), cy),
                    'V' => (cx, abs(scanner.next_dec()?, cy)),
                    _ => {
                        let (x, y) = (scanner.next_dec()?, scanner.next_dec()?);
                        (abs(x, cx), abs(y, cy))
                    }
                };
                segs.push(Seg::L(x, y));
                cx = x;
                cy = y;
                last_c2 = None;
                last_q1 = None;
            }
            'C' | 'S' => {
                let (x1, y1) = if cmd.eq_ignore_ascii_case(&'C') {
                    let (x1, y1) = (scanner.next_dec()?, scanner.next_dec()?);
                    (abs(x1, cx), abs(y1, cy))
                } else {
                    match last_c2 {
                        Some((px, py)) => (cx + (cx - px), cy + (cy - py)),
                        None => (cx, cy),
                    }
                };
                let (x2, y2) = (scanner.next_dec()?, scanner.next_dec()?);
                let (x2, y2) = (abs(x2, cx), abs(y2, cy));
                let (x, y) = (scanner.next_dec()?, scanner.next_dec()?);
                let (x, y) = (abs(x, cx), abs(y, cy));
                segs.push(Seg::C(x1, y1, x2, y2, x, y));
                cx = x;
                cy = y;
                last_c2 = Some((x2, y2));
                last_q1 = None;
            }
            'Q' | 'T' => {
                let (x1, y1) = if cmd.eq_ignore_ascii_case(&'Q') {
                    let (x1, y1) = (scanner.next_dec()?, scanner.next_dec()?);
                    (abs(x1, cx), abs(y1, cy))
                } else {
                    match last_q1 {
                        Some((px, py)) => (cx + (cx - px), cy + (cy - py)),
                        None => (cx, cy),
                    }
                };
                let (x, y) = (scanner.next_dec()?, scanner.next_dec()?);
                let (x, y) = (abs(x, cx), abs(y, cy));
                segs.push(Seg::Q(x1, y1, x, y));
                cx = x;
                cy = y;
                last_q1 = Some((x1, y1));
                last_c2 = None;
            }
            'A' => {
                let (rx, ry, rot, laf, sf) = (
                    scanner.next_dec()?,
                    scanner.next_dec()?,
                    scanner.next_dec()?,
                    scanner.next_dec()?,
                    scanner.next_dec()?,
                );
                let (x, y) = (scanner.next_dec()?, scanner.next_dec()?);
                let (x, y) = (abs(x, cx), abs(y, cy));
                segs.push(Seg::A(rx, ry, rot, laf, sf, x, y));
                cx = x;
                cy = y;
                last_c2 = None;
                last_q1 = None;
            }
            _ => return None,
        }
    }
    Some(segs)
}

/// Writes segments as relative commands with `h`/`v` shorthands, implicit
/// repeats and the fewest separators.
fn write_path(segs: &[Seg]) -> String {
    let mut out = String::with_capacity(segs.len() * 12);
    let mut writer = PathWriter::default();
    let (mut cx, mut cy) = (Dec::default(), Dec::default());
    let (mut sx, mut sy) = (cx, cy);
    for (index, seg) in segs.iter().enumerate() {
        match *seg {
            Seg::M(x, y) => {
                // Absolute moves are unambiguous after a merge and are usually
                // as short as relative ones; only the first move has no origin.
                let (dx, dy) = (x - cx, y - cy);
                if index == 0
                    || x.formatted_len() + y.formatted_len()
                        <= dx.formatted_len() + dy.formatted_len()
                {
                    writer.command(&mut out, 'M');
                    writer.numbers(&mut out, &[x, y]);
                } else {
                    writer.command(&mut out, 'm');
                    writer.numbers(&mut out, &[dx, dy]);
                }
                cx = x;
                cy = y;
                sx = x;
                sy = y;
            }
            Seg::L(x, y) => {
                // Relative unless the absolute form is shorter (e.g. `H0`).
                let (dx, dy) = (x - cx, y - cy);
                let (rel_cmd, abs_cmd, rel_pair, abs_pair, count) = if dy.is_zero() {
                    ('h', 'H', [dx, Dec::default()], [x, Dec::default()], 1)
                } else if dx.is_zero() {
                    ('v', 'V', [dy, Dec::default()], [y, Dec::default()], 1)
                } else {
                    ('l', 'L', [dx, dy], [x, y], 2)
                };
                // A repeated command letter costs nothing, so count it.
                let abs_cost = abs_pair[..count]
                    .iter()
                    .map(Dec::formatted_len)
                    .sum::<usize>()
                    + usize::from(writer.last_command != Some(abs_cmd));
                let rel_cost = rel_pair[..count]
                    .iter()
                    .map(Dec::formatted_len)
                    .sum::<usize>()
                    + usize::from(writer.last_command != Some(rel_cmd));
                if abs_cost < rel_cost {
                    writer.command(&mut out, abs_cmd);
                    writer.numbers(&mut out, &abs_pair[..count]);
                } else {
                    writer.command(&mut out, rel_cmd);
                    writer.numbers(&mut out, &rel_pair[..count]);
                }
                cx = x;
                cy = y;
            }
            Seg::C(x1, y1, x2, y2, x, y) => {
                writer.command(&mut out, 'c');
                writer.numbers(
                    &mut out,
                    &[x1 - cx, y1 - cy, x2 - cx, y2 - cy, x - cx, y - cy],
                );
                cx = x;
                cy = y;
            }
            Seg::Q(x1, y1, x, y) => {
                writer.command(&mut out, 'q');
                writer.numbers(&mut out, &[x1 - cx, y1 - cy, x - cx, y - cy]);
                cx = x;
                cy = y;
            }
            Seg::A(rx, ry, rot, laf, sf, x, y) => {
                writer.command(&mut out, 'a');
                writer.numbers(&mut out, &[rx, ry, rot, laf, sf, x - cx, y - cy]);
                cx = x;
                cy = y;
            }
            Seg::Z => {
                writer.command(&mut out, 'z');
                cx = sx;
                cy = sy;
            }
        }
    }
    out
}

#[derive(Default)]
struct PathWriter {
    last_command: Option<char>,
    /// The previous token was a number (so a separator may be needed).
    after_number: bool,
    /// The previous number contained a decimal point.
    last_had_dot: bool,
}

impl PathWriter {
    fn command(&mut self, out: &mut String, cmd: char) {
        // Repeated commands are implicit, except a move (whose repeat would
        // mean lineto) and `z`.
        if self.last_command == Some(cmd) && !matches!(cmd, 'M' | 'm' | 'z') {
            return;
        }
        out.push(cmd);
        self.last_command = Some(cmd);
        self.after_number = false;
    }

    fn numbers(&mut self, out: &mut String, values: &[Dec]) {
        let mut buf = [0_u8; 40];
        for v in values {
            if v.scale <= 32 {
                let (text, has_dot) = v.format_into(&mut buf);
                self.push_formatted(out, text, has_dot);
            } else {
                let text = v.to_string();
                let has_dot = text.contains('.');
                self.push_formatted(out, &text, has_dot);
            }
        }
    }

    #[inline]
    fn push_formatted(&mut self, out: &mut String, text: &str, has_dot: bool) {
        if self.after_number {
            let first = text.as_bytes().first().copied();
            let starts_signed = first == Some(b'-');
            let starts_dot = first == Some(b'.') && self.last_had_dot;
            if !starts_signed && !starts_dot {
                out.push(' ');
            }
        }
        out.push_str(text);
        self.after_number = true;
        self.last_had_dot = has_dot;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimals_are_exact() {
        let a = Dec::parse("199.8").unwrap();
        let b = Dec::parse("65").unwrap();
        assert_eq!("134.8", (a - b).to_string());
        assert_eq!("264.8", (a + b).to_string());
        assert_eq!(".45", Dec::parse("0.45").unwrap().to_string());
        assert_eq!("-.5", Dec::parse("-0.50").unwrap().to_string());
        assert_eq!("12", Dec::parse("12.0").unwrap().to_string());
        assert_eq!("0", Dec::parse("0.0").unwrap().to_string());
        assert!(Dec::parse("1e3").is_none());
        assert!(Dec::parse("#fff").is_none());
    }

    #[test]
    fn path_data() {
        let segs =
            parse_path("M77.8,199.8 C97.7 194.2, 137.1 179.3, 157.4 177.2 L157.4 365 L77.8 365 Z")
                .unwrap();
        assert_eq!(
            "M77.8 199.8c19.9-5.6 59.3-20.5 79.6-22.6V365H77.8z",
            write_path(&segs)
        );
        // Implicit repeats and the `.5.5` separator rule.
        let segs = parse_path("M0 0 L1.5 0.5 L3 1 L3 1.5").unwrap();
        assert_eq!("M0 0l1.5.5L3 1v.5", write_path(&segs));
        // Relative input is understood, arcs keep their flags.
        let segs = parse_path("m10 10 h5 v5 a2 2 0 0 1 4 0").unwrap();
        assert_eq!("M10 10h5v5a2 2 0 0 1 4 0", write_path(&segs));
        // A merged second subpath starts with an absolute move.
        let segs = parse_path("M38 87 L550 87 M38 133.3 L550 133.3").unwrap();
        assert_eq!("M38 87h512M38 133.3h512", write_path(&segs));
    }

    #[test]
    fn shapes_and_groups() {
        let svg = concat!(
            "<svg width=\"10\" height=\"10\" xmlns=\"http://www.w3.org/2000/svg\">\n",
            "<rect x=\"0\" y=\"0\" width=\"10\" height=\"10\" fill=\"#FFFFFF\"/>\n",
            "<g stroke=\"#E0E6F2\" stroke-width=\"1\">\n<line x1=\"1\" y1=\"2\" x2=\"9\" y2=\"2\"/>\n",
            "<line x1=\"1\" y1=\"4\" x2=\"9\" y2=\"4\"/>\n</g>\n",
            "<g>\n<text font-size=\"14\" x=\"2\" y=\"3\" font-family=\"Roboto\" fill=\"#464646\">\nA\n</text>\n",
            "<text font-size=\"14\" x=\"2\" y=\"6\" font-family=\"Roboto\" fill=\"#464646\">\nB &amp; C\n</text>\n</g>\n",
            "<polygon points=\"1,1 3,1 3,3\" fill=\"#5470C6\" fill-opacity=\"0.45\" data-series=\"x\"/>\n",
            "<circle cx=\"5\" cy=\"5\" r=\"2\" stroke-width=\"1\" stroke=\"#000000\" fill-opacity=\"1\" fill=\"#123456\"/>\n",
            "</svg>"
        );
        let out = compact_svg(svg);
        assert_eq!(
            concat!(
                "<svg width=\"10\" height=\"10\" xmlns=\"http://www.w3.org/2000/svg\" font-family=\"Roboto\">",
                "<path d=\"M0 0h10v10H0z\" fill=\"#FFF\"/>",
                "<g stroke=\"#E0E6F2\"><path d=\"M1 2h8M1 4h8\"/></g>",
                "<g fill=\"#464646\" font-size=\"14\"><text x=\"2\" y=\"3\">\nA\n</text><text x=\"2\" y=\"6\">\nB &amp; C\n</text></g>",
                "<path d=\"M1 1h2v2z\" fill=\"#5470C6\" fill-opacity=\".45\" data-series=\"x\"/>",
                "<circle cx=\"5\" cy=\"5\" r=\"2\" stroke=\"#000\" fill=\"#123456\"/>",
                "</svg>"
            ),
            out
        );
    }

    #[test]
    fn paths_with_data_are_not_merged() {
        let svg = |data: &str| {
            format!(
                concat!(
                    "<svg width=\"10\" height=\"10\" xmlns=\"http://www.w3.org/2000/svg\">\n",
                    "<polygon points=\"1,1 3,1 3,3\" fill=\"#5470C6\"{0}/>\n",
                    "<polygon points=\"5,1 7,1 7,3\" fill=\"#5470C6\"{0}/>\n",
                    "</svg>"
                ),
                data
            )
        };
        // Two shapes that differ in nothing but their outline become one...
        assert_eq!(1, compact_svg(&svg("")).matches("<path").count());
        // ...unless each stands for a piece of data.
        let out = compact_svg(&svg(" data-series=\"x\""));
        assert_eq!(2, out.matches("<path").count());
        assert_eq!(2, out.matches("data-series=\"x\"").count());
    }

    #[test]
    fn keeps_what_it_does_not_understand() {
        assert_eq!("<!-- x --><svg/>", compact_svg("<!-- x --><svg/>"));
        assert_eq!("not svg", compact_svg("not svg"));
    }

    #[test]
    fn dec_parse_format_and_scanner_edge_cases() {
        for (input, expected) in [
            ("0", "0"),
            ("-0.00", "0"),
            ("+12.300", "12.3"),
            (" .05 ", ".05"),
            ("-.05", "-.05"),
            ("5.", "5"),
            (
                "0.0000000000000000000000000000000001",
                ".0000000000000000000000000000000001",
            ),
            (
                "-0.00000000000000000000000000000000012",
                "-.00000000000000000000000000000000012",
            ),
            ("9223372036854775807", "9223372036854775807"),
            ("-9223372036854775807", "-9223372036854775807"),
        ] {
            let d = Dec::parse(input).expect(input);
            let s = d.to_string();
            assert_eq!(expected, s, "input: {input}");
            assert_eq!(s.len(), d.formatted_len(), "len mismatch for {input}");
        }
        for bad in [
            "",
            "-",
            "+",
            ".",
            "-.",
            "+.",
            "1.2.3",
            "9223372036854775808",
        ] {
            assert!(Dec::parse(bad).is_none(), "expected None for {bad:?}");
        }
        // Compact SVG path separator edge cases (`1-2`, `.5.5`, `-.5`, implicit repeat).
        let segs = parse_path("M1-2 L.5.5 L-.5 0").unwrap();
        assert_eq!("M1-2L.5.5-.5 0", write_path(&segs));
        let segs2 = parse_path("M10 20 l-10.5.5 L0 0").unwrap();
        assert_eq!("M10 20l-10.5.5L0 0", write_path(&segs2));
        assert!(parse_path("M0 0 L1e3 5").is_none());
        assert!(parse_path("10 20").is_none());
    }

    #[test]
    fn preserves_text_and_tspan_whitespace() {
        let rich = concat!(
            "<svg width=\"120\" height=\"40\" xmlns=\"http://www.w3.org/2000/svg\">\n",
            "  <g>\n",
            "    <text x=\"4\" y=\"16\" font-family=\"Roboto\">Hello <tspan font-weight=\"bold\">world</tspan> now</text>\n",
            "    <text x=\"4\" y=\"32\" font-family=\"Roboto\"><tspan font-weight=\"bold\">Hello</tspan> <tspan font-style=\"italic\">world</tspan></text>\n",
            "    <text x=\"4\" y=\"40\" font-family=\"Roboto\"><tspan> A </tspan></text>\n",
            "  </g>\n",
            "</svg>"
        );
        let out = compact_svg(rich);
        assert_eq!(
            concat!(
                "<svg width=\"120\" height=\"40\" xmlns=\"http://www.w3.org/2000/svg\" font-family=\"Roboto\">",
                "<text x=\"4\" y=\"16\">Hello <tspan font-weight=\"bold\">world</tspan> now</text>",
                "<text x=\"4\" y=\"32\"><tspan font-weight=\"bold\">Hello</tspan> <tspan font-style=\"italic\">world</tspan></text>",
                "<text x=\"4\" y=\"40\"><tspan> A </tspan></text>",
                "</svg>"
            ),
            out
        );
    }

    #[test]
    fn does_not_merge_gradient_or_path_length_paths_and_strips_zero_rect_radius() {
        // Direct gradient-filled rects stay distinct <path> elements.
        let direct_grad = concat!(
            "<svg width=\"100\" height=\"40\" xmlns=\"http://www.w3.org/2000/svg\">",
            "<defs><linearGradient id=\"g1\"><stop offset=\"0\" stop-color=\"#f00\"/><stop offset=\"1\" stop-color=\"#00f\"/></linearGradient></defs>",
            "<rect x=\"0\" y=\"0\" width=\"10\" height=\"10\" fill=\"url(#g1)\"/>",
            "<rect x=\"20\" y=\"0\" width=\"10\" height=\"10\" fill=\"url(#g1)\"/>",
            "</svg>"
        );
        assert_eq!(2, compact_svg(direct_grad).matches("<path").count());

        // Grouped / nested inherited gradient-filled rects stay distinct <path> elements.
        let grouped_grad = concat!(
            "<svg width=\"100\" height=\"40\" xmlns=\"http://www.w3.org/2000/svg\">",
            "<defs><linearGradient id=\"g1\"><stop offset=\"0\" stop-color=\"#f00\"/><stop offset=\"1\" stop-color=\"#00f\"/></linearGradient></defs>",
            "<g fill=\"url(#g1)\"><g>",
            "<rect x=\"0\" y=\"0\" width=\"10\" height=\"10\"/>",
            "<rect x=\"20\" y=\"0\" width=\"10\" height=\"10\"/>",
            "</g></g>",
            "</svg>"
        );
        assert_eq!(2, compact_svg(grouped_grad).matches("<path").count());

        // Gradient hoisted onto <g> by hoist_to_group also blocks merge_paths.
        let hoisted_grad = concat!(
            "<svg width=\"100\" height=\"40\" xmlns=\"http://www.w3.org/2000/svg\">",
            "<defs><linearGradient id=\"g1\"><stop offset=\"0\" stop-color=\"#f00\"/><stop offset=\"1\" stop-color=\"#00f\"/></linearGradient></defs>",
            "<g>",
            "<rect x=\"0\" y=\"0\" width=\"10\" height=\"10\" fill=\"url(#g1)\"/>",
            "<rect x=\"20\" y=\"0\" width=\"10\" height=\"10\" fill=\"url(#g1)\"/>",
            "</g>",
            "</svg>"
        );
        assert_eq!(2, compact_svg(hoisted_grad).matches("<path").count());

        // Gradient strokes (own or inherited) and pathLength paths stay distinct.
        let grad_stroke = concat!(
            "<svg width=\"100\" height=\"40\" xmlns=\"http://www.w3.org/2000/svg\">",
            "<defs><linearGradient id=\"g1\"><stop offset=\"0\" stop-color=\"#f00\"/><stop offset=\"1\" stop-color=\"#00f\"/></linearGradient></defs>",
            "<g stroke=\"url(#g1)\"><path d=\"M0 0L10 0\" fill=\"none\"/><path d=\"M0 5L10 5\" fill=\"none\"/></g>",
            "</svg>"
        );
        assert_eq!(2, compact_svg(grad_stroke).matches("<path").count());

        let path_len = concat!(
            "<svg width=\"100\" height=\"40\" xmlns=\"http://www.w3.org/2000/svg\">",
            "<path d=\"M0 0L10 0\" stroke=\"#000\" pathLength=\"100\"/>",
            "<path d=\"M0 5L10 5\" stroke=\"#000\" pathLength=\"100\"/>",
            "</svg>"
        );
        assert_eq!(2, compact_svg(path_len).matches("<path").count());

        // <rect rx="0"> / <rect ry="0"> strips rx/ry when converting to <path>.
        let zero_radius = concat!(
            "<svg width=\"40\" height=\"40\" xmlns=\"http://www.w3.org/2000/svg\">",
            "<rect width=\"10\" height=\"10\" rx=\"0\"/>",
            "<rect x=\"1\" y=\"2\" width=\"10\" height=\"10\" rx=\"0\" ry=\"0\"/>",
            "</svg>"
        );
        let out = compact_svg(zero_radius);
        assert!(!out.contains("rx="), "unexpected rx in {out}");
        assert!(!out.contains("ry="), "unexpected ry in {out}");
        assert_eq!(
            "<svg width=\"40\" height=\"40\" xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M0 0h10v10H0zM1 2h10v10H1z\"/></svg>",
            out
        );
    }
}
