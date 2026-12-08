//! Geometry checks shared by the bar chart tests.
#![allow(dead_code)]

/// Compares `$actual` with the snapshot file `asset/$path`.
///
/// Run the suite with `UPDATE_SNAPSHOTS=1` to rewrite the snapshots from the
/// current output instead of comparing, then review `git diff asset/`.
#[allow(unused_macros)]
macro_rules! assert_snapshot {
    ($path:literal, $actual:expr $(,)?) => {{
        let actual: &str = &$actual;
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/asset/", $path);
        if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
            std::fs::write(file, actual).expect("write snapshot");
        } else {
            pretty_assertions::assert_eq!(
                include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/asset/", $path)),
                actual
            );
        }
    }};
}
#[allow(unused_imports)]
pub(crate) use assert_snapshot;

/// Writes a generated file under `asset/` only when `UPDATE_SNAPSHOTS=1` is
/// set, so a plain test run never dirties the checked-in preview images.
pub fn save_asset(path: &str, data: &[u8]) {
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
        let file = format!("{}/asset/{}", env!("CARGO_MANIFEST_DIR"), path);
        std::fs::write(file, data).expect("write asset");
    }
}

/// Looks up attribute `name` inside a single tag slice `&tag[..end]`.
pub fn attr_str<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("{name}=\"");
    let rest = if let Some(after) = tag.strip_prefix(&key) {
        after
    } else {
        let spaced = format!(" {key}");
        let pos = tag.find(&spaced)?;
        &tag[pos + spaced.len()..]
    };
    Some(&rest[..rest.find('"')?])
}

/// Looks up `name` on the element starting at `tag_start` (byte offset of `<...`),
/// or on its nearest enclosing `<g>` / `<svg>` ancestor if hoisted.
pub fn inherited_attr<'a>(svg: &'a str, tag_start: usize, name: &str) -> Option<&'a str> {
    let tag_end = tag_start + svg[tag_start..].find('>')?;
    if let Some(v) = attr_str(&svg[tag_start..tag_end], name) {
        return Some(v);
    }
    let mut g_skip = 0usize;
    let mut svg_skip = 0usize;
    let mut pos = tag_start;
    while let Some(lt) = svg[..pos].rfind('<') {
        pos = lt;
        let rest = &svg[lt..];
        let Some(rel_end) = rest.find('>') else {
            continue;
        };
        let tag = &rest[..rel_end];
        if tag.starts_with("</g") {
            g_skip += 1;
        } else if (tag.starts_with("<g ") || tag == "<g") && !tag.ends_with('/') {
            if g_skip > 0 {
                g_skip -= 1;
            } else if svg_skip == 0
                && let Some(v) = attr_str(tag, name)
            {
                return Some(v);
            }
        } else if tag.starts_with("</svg") {
            svg_skip += 1;
        } else if tag.starts_with("<svg") && !tag.ends_with('/') {
            if svg_skip > 0 {
                svg_skip -= 1;
            } else if let Some(v) = attr_str(tag, name) {
                return Some(v);
            }
        }
    }
    None
}

/// Extracts trimmed inner text content of every `<text>...</text>` element.
pub fn text_contents(svg: &str) -> Vec<&str> {
    svg.split("<text")
        .skip(1)
        .filter_map(|part| {
            let start = part.find('>')? + 1;
            let end = start + part[start..].find("</text>")?;
            let text = part[start..end].trim();
            (!text.is_empty()).then_some(text)
        })
        .collect()
}

fn opt_attr(tag: &str, name: &str) -> Option<f32> {
    attr_str(tag, name)?.parse().ok()
}

fn attr(tag: &str, name: &str) -> f32 {
    opt_attr(tag, name).unwrap()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PathStep {
    MoveTo(f32, f32),
    LineTo(f32, f32),
    QuadTo(f32, f32, f32, f32),
    ArcTo {
        rx: f32,
        ry: f32,
        large: bool,
        sweep: bool,
        x: f32,
        y: f32,
    },
    Close(f32, f32),
}

/// Parses an SVG `d` attribute into absolute, 0.1px-rounded [`PathStep`]s.
pub fn parse_path_steps(d: &str) -> Vec<PathStep> {
    let b = d.as_bytes();
    let mut i = 0;
    let mut cmd = b'M';
    let (mut cx, mut cy) = (0.0_f32, 0.0_f32);
    let (mut sx, mut sy) = (0.0_f32, 0.0_f32);
    let mut steps = Vec::new();
    let round_t = |v: f32| (v * 10.0).round() / 10.0;
    let next_num = |i: &mut usize| -> Option<f32> {
        while *i < b.len() && (b[*i] == b' ' || b[*i] == b',') {
            *i += 1;
        }
        if *i >= b.len() || b[*i].is_ascii_alphabetic() {
            return None;
        }
        let start = *i;
        if b[*i] == b'-' || b[*i] == b'+' {
            *i += 1;
        }
        let mut saw_dot = false;
        while *i < b.len() {
            if b[*i].is_ascii_digit() {
                *i += 1;
            } else if b[*i] == b'.' && !saw_dot {
                saw_dot = true;
                *i += 1;
            } else {
                break;
            }
        }
        d[start..*i].parse().ok()
    };
    while i < b.len() {
        while i < b.len() && (b[i] == b' ' || b[i] == b',') {
            i += 1;
        }
        if i >= b.len() {
            break;
        }
        if b[i].is_ascii_alphabetic() {
            cmd = b[i];
            i += 1;
            if cmd == b'z' || cmd == b'Z' {
                cx = sx;
                cy = sy;
                steps.push(PathStep::Close(cx, cy));
            }
            continue;
        }
        match cmd {
            b'M' => {
                let (Some(x), Some(y)) = (next_num(&mut i), next_num(&mut i)) else {
                    break;
                };
                cx = round_t(x);
                cy = round_t(y);
                sx = cx;
                sy = cy;
                steps.push(PathStep::MoveTo(cx, cy));
                cmd = b'L';
            }
            b'm' => {
                let (Some(dx), Some(dy)) = (next_num(&mut i), next_num(&mut i)) else {
                    break;
                };
                cx = round_t(cx + dx);
                cy = round_t(cy + dy);
                sx = cx;
                sy = cy;
                steps.push(PathStep::MoveTo(cx, cy));
                cmd = b'l';
            }
            b'L' => {
                let (Some(x), Some(y)) = (next_num(&mut i), next_num(&mut i)) else {
                    break;
                };
                cx = round_t(x);
                cy = round_t(y);
                steps.push(PathStep::LineTo(cx, cy));
            }
            b'l' => {
                let (Some(dx), Some(dy)) = (next_num(&mut i), next_num(&mut i)) else {
                    break;
                };
                cx = round_t(cx + dx);
                cy = round_t(cy + dy);
                steps.push(PathStep::LineTo(cx, cy));
            }
            b'H' => {
                let Some(x) = next_num(&mut i) else { break };
                cx = round_t(x);
                steps.push(PathStep::LineTo(cx, cy));
            }
            b'h' => {
                let Some(dx) = next_num(&mut i) else { break };
                cx = round_t(cx + dx);
                steps.push(PathStep::LineTo(cx, cy));
            }
            b'V' => {
                let Some(y) = next_num(&mut i) else { break };
                cy = round_t(y);
                steps.push(PathStep::LineTo(cx, cy));
            }
            b'v' => {
                let Some(dy) = next_num(&mut i) else { break };
                cy = round_t(cy + dy);
                steps.push(PathStep::LineTo(cx, cy));
            }
            b'Q' | b'q' => {
                let (Some(a), Some(b0), Some(c), Some(d0)) = (
                    next_num(&mut i),
                    next_num(&mut i),
                    next_num(&mut i),
                    next_num(&mut i),
                ) else {
                    break;
                };
                let (qx, qy, nx, ny) = if cmd == b'Q' {
                    (round_t(a), round_t(b0), round_t(c), round_t(d0))
                } else {
                    (
                        round_t(cx + a),
                        round_t(cy + b0),
                        round_t(cx + c),
                        round_t(cy + d0),
                    )
                };
                cx = nx;
                cy = ny;
                steps.push(PathStep::QuadTo(qx, qy, cx, cy));
            }
            b'A' | b'a' => {
                let (Some(rx), Some(ry), Some(_rot), Some(large), Some(sweep), Some(x), Some(y)) = (
                    next_num(&mut i),
                    next_num(&mut i),
                    next_num(&mut i),
                    next_num(&mut i),
                    next_num(&mut i),
                    next_num(&mut i),
                    next_num(&mut i),
                ) else {
                    break;
                };
                let (nx, ny) = if cmd == b'A' {
                    (round_t(x), round_t(y))
                } else {
                    (round_t(cx + x), round_t(cy + y))
                };
                cx = nx;
                cy = ny;
                steps.push(PathStep::ArcTo {
                    rx: round_t(rx),
                    ry: round_t(ry),
                    large: large != 0.0,
                    sweep: sweep != 0.0,
                    x: cx,
                    y: cy,
                });
            }
            _ => break,
        }
    }
    steps
}

/// Decodes straight SVG path commands (`M/m/L/l/H/h/V/v/Z/z`) into line segments.
pub fn push_path_segments(d: &str, out: &mut Vec<(f32, f32, f32, f32)>) {
    let b = d.as_bytes();
    let mut i = 0;
    let mut cmd = b'M';
    let (mut cx, mut cy) = (0.0_f32, 0.0_f32);
    let (mut sx, mut sy) = (0.0_f32, 0.0_f32);
    let round_t = |v: f32| (v * 10.0).round() / 10.0;
    let next_num = |i: &mut usize| -> Option<f32> {
        while *i < b.len() && (b[*i] == b' ' || b[*i] == b',') {
            *i += 1;
        }
        if *i >= b.len() || b[*i].is_ascii_alphabetic() {
            return None;
        }
        let start = *i;
        if b[*i] == b'-' || b[*i] == b'+' {
            *i += 1;
        }
        let mut saw_dot = false;
        while *i < b.len() {
            if b[*i].is_ascii_digit() {
                *i += 1;
            } else if b[*i] == b'.' && !saw_dot {
                saw_dot = true;
                *i += 1;
            } else {
                break;
            }
        }
        d[start..*i].parse().ok()
    };
    while i < b.len() {
        while i < b.len() && (b[i] == b' ' || b[i] == b',') {
            i += 1;
        }
        if i >= b.len() {
            break;
        }
        if b[i].is_ascii_alphabetic() {
            cmd = b[i];
            i += 1;
            if cmd == b'z' || cmd == b'Z' {
                out.push((cx, cy, sx, sy));
                cx = sx;
                cy = sy;
            }
            continue;
        }
        match cmd {
            b'M' => {
                let (Some(x), Some(y)) = (next_num(&mut i), next_num(&mut i)) else {
                    break;
                };
                cx = round_t(x);
                cy = round_t(y);
                sx = cx;
                sy = cy;
                cmd = b'L';
            }
            b'm' => {
                let (Some(dx), Some(dy)) = (next_num(&mut i), next_num(&mut i)) else {
                    break;
                };
                cx = round_t(cx + dx);
                cy = round_t(cy + dy);
                sx = cx;
                sy = cy;
                cmd = b'l';
            }
            b'L' => {
                let (Some(x), Some(y)) = (next_num(&mut i), next_num(&mut i)) else {
                    break;
                };
                let (nx, ny) = (round_t(x), round_t(y));
                out.push((cx, cy, nx, ny));
                cx = nx;
                cy = ny;
            }
            b'l' => {
                let (Some(dx), Some(dy)) = (next_num(&mut i), next_num(&mut i)) else {
                    break;
                };
                let (nx, ny) = (round_t(cx + dx), round_t(cy + dy));
                out.push((cx, cy, nx, ny));
                cx = nx;
                cy = ny;
            }
            b'H' => {
                let Some(x) = next_num(&mut i) else { break };
                let nx = round_t(x);
                out.push((cx, cy, nx, cy));
                cx = nx;
            }
            b'h' => {
                let Some(dx) = next_num(&mut i) else { break };
                let nx = round_t(cx + dx);
                out.push((cx, cy, nx, cy));
                cx = nx;
            }
            b'V' => {
                let Some(y) = next_num(&mut i) else { break };
                let ny = round_t(y);
                out.push((cx, cy, cx, ny));
                cy = ny;
            }
            b'v' => {
                let Some(dy) = next_num(&mut i) else { break };
                let ny = round_t(cy + dy);
                out.push((cx, cy, cx, ny));
                cy = ny;
            }
            _ => break,
        }
    }
}

/// Decodes point runs of single-subpath straight `<path d="...">` elements
/// (ignoring grid/axis multi-subpath `<path>` and curved/arc paths).
pub fn single_path_points(svg: &str) -> Vec<Vec<(f32, f32)>> {
    let mut paths = Vec::new();
    for p in svg.split("<path ").skip(1) {
        let Some(end) = p.find('>') else { continue };
        let attrs = &p[..end];
        let Some(ds) = attrs.find("d=\"").map(|i| i + 3) else {
            continue;
        };
        let Some(de) = attrs[ds..].find('"') else {
            continue;
        };
        let d = &attrs[ds..ds + de];
        if d.contains(['c', 'C', 'a', 'A', 'q', 'Q'])
            || d.get(1..).is_some_and(|rest| rest.contains(['M', 'm']))
        {
            continue;
        }
        let mut segs = Vec::new();
        push_path_segments(d, &mut segs);
        let mut pts = Vec::with_capacity(segs.len() + 1);
        if let Some(first) = segs.first() {
            pts.push((first.0, first.1));
            for s in segs {
                pts.push((s.2, s.3));
            }
        } else if let Some(rest) = d.strip_prefix('M') {
            let mut nums = rest.split([' ', ',']).filter(|s| !s.is_empty());
            if let (Some(Ok(x)), Some(Ok(y))) = (
                nums.next().map(str::parse::<f32>),
                nums.next().map(str::parse::<f32>),
            ) {
                pts.push(((x * 10.0).round() / 10.0, (y * 10.0).round() / 10.0));
            }
        }
        if !pts.is_empty() {
            paths.push(pts);
        }
    }
    paths
}

/// `(x1, y1, x2, y2)` of every `<line>` and line segment inside `<path>` elements.
pub fn lines(svg: &str) -> Vec<(f32, f32, f32, f32)> {
    let mut out: Vec<(f32, f32, f32, f32)> = svg
        .split("<line")
        .skip(1)
        .filter_map(|t| {
            let tag = &t[..t.find('>')?];
            Some((
                opt_attr(tag, "x1")?,
                opt_attr(tag, "y1")?,
                opt_attr(tag, "x2")?,
                opt_attr(tag, "y2")?,
            ))
        })
        .collect();
    for p in svg.split("<path").skip(1) {
        let Some(end) = p.find('>') else { continue };
        let attrs = &p[..end];
        let Some(ds) = attrs.find(" d=\"").map(|i| i + 4) else {
            continue;
        };
        let Some(de) = attrs[ds..].find('"') else {
            continue;
        };
        push_path_segments(&attrs[ds..ds + de], &mut out);
    }
    out
}

/// `(x, y, width, height)` of every `<rect>` after the background.
fn bar_rects(svg: &str) -> Vec<(f32, f32, f32, f32)> {
    svg.split("<rect")
        .skip(2)
        .map(|t| {
            let tag = &t[..t.find('>').unwrap()];
            (
                opt_attr(tag, "x").unwrap_or(0.0),
                opt_attr(tag, "y").unwrap_or(0.0),
                attr(tag, "width"),
                attr(tag, "height"),
            )
        })
        .collect()
}

// Coordinates are written with one decimal.
const EPSILON: f32 = 0.15;

/// Asserts that every bar of a vertical bar chart has a positive size and lies
/// inside its own category band. The plot's horizontal extent comes from the
/// grid lines; bars are written series by series, `categories` per series.
pub fn assert_bars_in_x_bands(svg: &str, categories: usize) {
    let grid: Vec<_> = lines(svg)
        .into_iter()
        .filter(|l| l.1 == l.3 && l.2 - l.0 > 50.0)
        .collect();
    let left = grid.iter().map(|l| l.0).fold(f32::MAX, f32::min);
    let right = grid.iter().map(|l| l.2).fold(f32::MIN, f32::max);
    let unit = (right - left) / categories as f32;
    for (k, (x, _, width, _)) in bar_rects(svg).into_iter().enumerate() {
        let i = k % categories;
        let band = (left + unit * i as f32, left + unit * (i + 1) as f32);
        assert!(width > 0.0, "bar {k}: width {width}");
        assert!(
            x >= band.0 - EPSILON && x + width <= band.1 + EPSILON,
            "bar {k} spans {x}..{} outside its band {}..{}",
            x + width,
            band.0,
            band.1
        );
    }
}

/// Asserts that every bar of a horizontal bar chart has a positive size and
/// lies inside its own category band. The plot's vertical extent comes from
/// the axis and grid lines; the first category is drawn at the bottom.
pub fn assert_bars_in_y_bands(svg: &str, categories: usize) {
    let grid: Vec<_> = lines(svg)
        .into_iter()
        .filter(|l| l.0 == l.2 && (l.3 - l.1).abs() > 50.0)
        .collect();
    let top = grid.iter().map(|l| l.1.min(l.3)).fold(f32::MAX, f32::min);
    let bottom = grid.iter().map(|l| l.1.max(l.3)).fold(f32::MIN, f32::max);
    let unit = (bottom - top) / categories as f32;
    for (k, (_, y, _, height)) in bar_rects(svg).into_iter().enumerate() {
        let row = categories - 1 - k % categories;
        let band = (top + unit * row as f32, top + unit * (row + 1) as f32);
        assert!(height > 0.0, "bar {k}: height {height}");
        assert!(
            y >= band.0 - EPSILON && y + height <= band.1 + EPSILON,
            "bar {k} spans {y}..{} outside its band {}..{}",
            y + height,
            band.0,
            band.1
        );
    }
}

/// Chart JSON with `categories` categories and `series` series of made-up values.
pub fn dense_json(width: u32, height: u32, categories: usize, series: usize) -> String {
    let series_list: Vec<String> = (0..series)
        .map(|s| {
            let data: Vec<String> = (0..categories)
                .map(|i| ((i * 7 + s * 3) % 20 + 5).to_string())
                .collect();
            format!(r#"{{"name":"s{s}","data":[{}]}}"#, data.join(","))
        })
        .collect();
    let x_axis_data: Vec<String> = (0..categories).map(|i| format!("\"{i}\"")).collect();
    format!(
        r#"{{"width":{width},"height":{height},"series_list":[{}],"x_axis_data":[{}]}}"#,
        series_list.join(","),
        x_axis_data.join(",")
    )
}
