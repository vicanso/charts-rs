//! Batch conversion of chart code blocks inside Markdown documents.
//!
//! Recognizes fenced code blocks tagged with `charts-rs`, `chart`, (when
//! the `mermaid` feature is enabled) `mermaid`, (when the `dot` feature is
//! enabled) `dot` / `graphviz`, (when `dbml` is enabled) `dbml`, (when
//! `wavedrom` is enabled) `wavedrom`, (when `svgbob` is enabled) `svgbob` /
//! `bob`, (when `plantuml` is enabled) `plantuml` / `puml`, (when `c4` is
//! enabled) `c4` / `structurizr`, or (when `d2` is enabled) `d2`, validates
//! and renders each block without performing any filesystem IO, and returns
//! the rewritten Markdown, optional SVG image payloads, and per-block
//! diagnostics with 1-based Markdown line numbers.

use serde_json::{Map, Value};

use super::diagram_frontend::DiagramCheckMode;
use super::diagram_lang::DiagramLanguage;
use super::entry::ChartEntry;
use super::error::Error;
use super::schema::{
    RenderLimits, list_chart_types, serialized_json_len, validate_chart_json_with_limits_and_mode,
    validate_chart_json_with_mode,
};

const FNV1A_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV1A_PRIME: u64 = 0x0100_0000_01b3;

/// Controls how recognized chart blocks are replaced in the output Markdown.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub enum MarkdownMode {
    /// Replace each chart block with the rendered SVG markup itself (default).
    #[default]
    Inline,
    /// Replace each chart block with `![alt](<link_prefix><file_name>)`;
    /// the rendered SVGs are returned in [`MarkdownOutput::images`].
    External {
        /// Prefix placed before `file_name` in the generated Markdown link
        /// (for example `"img/"` or `""`).
        link_prefix: String,
        /// File extension used for generated image filenames (for example
        /// `"svg"` or `"png"`).
        extension: String,
    },
}

/// Configuration for [`render_markdown`].
#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct MarkdownOptions {
    /// Options merged under every block (the block's own keys win).
    pub defaults: Map<String, Value>,
    /// Options merged over every block (they win over the block).
    pub overrides: Map<String, Value>,
    /// Output replacement mode (inline SVG or external image links).
    pub mode: MarkdownMode,
    /// Optional raster scale factor folded into [`MarkdownMode::External`]
    /// filename hashes when finite, positive, and distinct from `1.0`.
    pub scale: Option<f32>,
    /// Optional raster quality (`1..=100`) folded into [`MarkdownMode::External`]
    /// filename hashes when non-zero.
    pub quality: Option<u8>,
    /// Optional font fingerprint folded into [`MarkdownMode::External`]
    /// filename hashes (for example when custom fonts are loaded).
    pub font_salt: Option<String>,
    /// Optional resource bounds enforced on each recognized chart or diagram
    /// block via [`validate_chart_json_with_limits`](crate::validate_chart_json_with_limits) and
    /// [`render_chart_from_value_with_limits`](crate::render_chart_from_value_with_limits).
    pub limits: Option<RenderLimits>,
}

/// A unique SVG image produced for [`MarkdownMode::External`].
#[derive(Clone, Debug, PartialEq)]
pub struct MarkdownImage {
    /// Deterministic filename `<chart_type>-<hash>.<extension>`.
    pub file_name: String,
    /// Rendered SVG document.
    pub svg: String,
    /// 1-based line number of the opening code fence for the first block that
    /// produced this image.
    pub line: usize,
}

/// A validation, JSON parsing, or rendering error reported for a chart block.
#[derive(Clone, Debug, PartialEq)]
pub struct MarkdownIssue {
    /// 1-based absolute line number in the source Markdown document.
    pub line: usize,
    /// Human-readable diagnostic message.
    pub message: String,
}

/// Result of calling [`render_markdown`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MarkdownOutput {
    /// Rewritten Markdown document.
    pub markdown: String,
    /// Rendered images collected in [`MarkdownMode::External`], deduplicated by
    /// `file_name`.
    pub images: Vec<MarkdownImage>,
    /// All per-block errors encountered while scanning the document.
    pub issues: Vec<MarkdownIssue>,
    /// Total number of recognized chart blocks scanned (including blocks that
    /// produced errors).
    pub blocks: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BlockKind {
    Diagram(DiagramLanguage),
    Json,
    Other,
}

struct OpenFence<'a> {
    indent: &'a str,
    indent_chars: usize,
    fence_char: u8,
    fence_len: usize,
    kind: BlockKind,
}

/// Scans `markdown` for fenced chart code blocks (`mermaid` when `mermaid` is
/// enabled, `dot` / `graphviz` when `dot` is enabled, `dbml` when `dbml` is
/// enabled, `wavedrom` when `wavedrom` is enabled, `svgbob` / `bob` when
/// `svgbob` is enabled, `plantuml` / `puml` when `plantuml` is enabled, `c4` /
/// `structurizr` when `c4` is enabled, `d2` when `d2` is enabled, plus
/// `charts-rs` / `chart` JSON blocks) and rewrites them according to `options`.
///
/// Rendering never aborts on a failing block: failing blocks keep their
/// original fenced source preceded by HTML diagnostic comments and record
/// [`MarkdownIssue`] entries with 1-based document line numbers.
pub fn render_markdown(markdown: &str, options: &MarkdownOptions) -> MarkdownOutput {
    let _doc_guard = if options.limits.is_none() && !super::limits::is_active() {
        super::env::active_default_limits()
            .map(|lim| super::limits::LimitsGuard::enter_independent(&lim))
    } else {
        None
    };
    let lines: Vec<&str> = markdown.split_inclusive('\n').collect();
    let mut output = MarkdownOutput {
        markdown: String::with_capacity(markdown.len()),
        ..Default::default()
    };

    let mut idx = 0;
    while idx < lines.len() {
        let open_line = lines[idx];
        let Some(open) = parse_opening_fence(open_line) else {
            output.markdown.push_str(open_line);
            idx += 1;
            continue;
        };

        let close_idx = ((idx + 1)..lines.len())
            .find(|&j| is_closing_fence(lines[j], open.fence_char, open.fence_len));

        let Some(close_idx) = close_idx else {
            if open.kind == BlockKind::Other {
                for line in &lines[idx..] {
                    output.markdown.push_str(line);
                }
            } else {
                let open_line_no = idx + 1;
                let eol = line_eol(open_line);
                let fence: String =
                    std::iter::repeat_n(open.fence_char as char, open.fence_len).collect();
                let issue = MarkdownIssue {
                    line: open_line_no,
                    message: format!("unclosed code fence (opened with `{fence}`)"),
                };
                output.blocks += 1;
                emit_issue_comment(&mut output.markdown, open.indent, &issue, eol);
                for line in &lines[idx..] {
                    output.markdown.push_str(line);
                }
                output.issues.push(issue);
            }
            break;
        };

        if open.kind == BlockKind::Other {
            for line in &lines[idx..=close_idx] {
                output.markdown.push_str(line);
            }
            idx = close_idx + 1;
            continue;
        }

        let open_line_no = idx + 1;
        let eol = line_eol(open_line);
        output.blocks += 1;

        let source = collect_source(&lines[idx + 1..close_idx], open.indent_chars);
        let block_res = super::limits::with_transactional_result(|| {
            render_block(open.kind, &source, open_line_no, options)
        });
        match block_res {
            Ok((chart_type, canonical_opts, svg)) => match &options.mode {
                MarkdownMode::Inline => {
                    for svg_line in svg.lines() {
                        if !svg_line.trim().is_empty() {
                            output.markdown.push_str(open.indent);
                            output.markdown.push_str(svg_line);
                            output.markdown.push_str(eol);
                        }
                    }
                    if let Some(next_line) = lines.get(close_idx + 1)
                        && !next_line.trim().is_empty()
                    {
                        output.markdown.push_str(eol);
                    }
                }
                MarkdownMode::External {
                    link_prefix,
                    extension,
                } => {
                    let hash = fnv1a64(
                        &chart_type,
                        &canonical_opts,
                        options.scale,
                        options.quality,
                        options.font_salt.as_deref(),
                    );
                    let file_name = format!("{chart_type}-{hash:016x}.{extension}");
                    let alt = match open.kind {
                        BlockKind::Diagram(lang) => format!("{} diagram", lang.as_str()),
                        BlockKind::Json | BlockKind::Other => "chart".to_string(),
                    };
                    output.markdown.push_str(open.indent);
                    output
                        .markdown
                        .push_str(&format!("![{alt}]({link_prefix}{file_name})"));
                    output.markdown.push_str(eol);

                    if !output.images.iter().any(|img| img.file_name == file_name) {
                        output.images.push(MarkdownImage {
                            file_name,
                            svg,
                            line: open_line_no,
                        });
                    }
                }
            },
            Err(issues) => {
                for issue in &issues {
                    emit_issue_comment(&mut output.markdown, open.indent, issue, eol);
                }
                for line in &lines[idx..=close_idx] {
                    output.markdown.push_str(line);
                }
                output.issues.extend(issues);
            }
        }

        idx = close_idx + 1;
    }

    output
}

fn strip_eol(line: &str) -> &str {
    line.strip_suffix("\r\n")
        .or_else(|| line.strip_suffix('\n'))
        .unwrap_or(line)
}

fn line_eol(line: &str) -> &'static str {
    if line.ends_with("\r\n") { "\r\n" } else { "\n" }
}

fn parse_opening_fence(line: &str) -> Option<OpenFence<'_>> {
    let no_eol = strip_eol(line);
    let indent_len = no_eol
        .bytes()
        .take_while(|&b| b == b' ' || b == b'\t')
        .count();
    let indent = &no_eol[..indent_len];
    let rest = &no_eol[indent_len..];
    let fence_char = rest.as_bytes().first().copied()?;
    if fence_char != b'`' && fence_char != b'~' {
        return None;
    }
    let fence_len = rest.bytes().take_while(|&b| b == fence_char).count();
    if fence_len < 3 {
        return None;
    }
    let info = rest[fence_len..].trim();
    if fence_char == b'`' && info.contains('`') {
        return None;
    }
    let lang = info
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let kind = if let Some(dl) = DiagramLanguage::from_markdown_fence(lang.as_str()) {
        BlockKind::Diagram(dl)
    } else if matches!(lang.as_str(), "charts-rs" | "chart") {
        BlockKind::Json
    } else {
        BlockKind::Other
    };
    Some(OpenFence {
        indent,
        indent_chars: indent.chars().count(),
        fence_char,
        fence_len,
        kind,
    })
}

fn is_closing_fence(line: &str, fence_char: u8, fence_len: usize) -> bool {
    let no_eol = strip_eol(line);
    let trimmed = no_eol.trim_start();
    let count = trimmed.bytes().take_while(|&b| b == fence_char).count();
    count >= fence_len.max(3) && trimmed[count..].trim().is_empty()
}

fn collect_source(lines: &[&str], indent_chars: usize) -> String {
    let mut source = String::new();
    for (idx, line) in lines.iter().enumerate() {
        if idx > 0 {
            source.push('\n');
        }
        source.push_str(strip_indent(line, indent_chars));
    }
    source
}

fn strip_indent(line: &str, max_chars: usize) -> &str {
    let no_eol = strip_eol(line);
    let mut byte_idx = 0;
    for (count, ch) in no_eol.chars().enumerate() {
        if count >= max_chars || !ch.is_whitespace() {
            break;
        }
        byte_idx += ch.len_utf8();
    }
    &no_eol[byte_idx..]
}

fn emit_issue_comment(out: &mut String, indent: &str, issue: &MarkdownIssue, eol: &str) {
    let mut msg = issue.message.replace(['\r', '\n'], " ");
    while msg.contains("--") {
        msg = msg.replace("--", "- -");
    }
    out.push_str(indent);
    out.push_str(&format!("<!-- charts-rs: line {}: {} -->", issue.line, msg));
    out.push_str(eol);
}

fn markdown_issue_from_render_error(
    chart_type: &str,
    open_line_no: usize,
    err: Error,
) -> MarkdownIssue {
    let is_top_diagram = DiagramLanguage::from_chart_type(chart_type).is_some();
    match err {
        Error::Diagram { line, message, .. } if is_top_diagram => MarkdownIssue {
            line: line.map_or(open_line_no, |n| open_line_no + n),
            message: format!("source: {message}"),
        },
        #[cfg(feature = "mermaid")]
        Error::Mermaid { line, message } if is_top_diagram => MarkdownIssue {
            line: line.map_or(open_line_no, |n| open_line_no + n),
            message: format!("source: {message}"),
        },
        #[cfg(feature = "dot")]
        Error::Dot { line, message } if is_top_diagram => MarkdownIssue {
            line: line.map_or(open_line_no, |n| open_line_no + n),
            message: format!("source: {message}"),
        },
        Error::Diagram { line, message, .. } => MarkdownIssue {
            line: line.map_or(open_line_no, |n| open_line_no + n),
            message,
        },
        #[cfg(feature = "mermaid")]
        Error::Mermaid { line, message } => MarkdownIssue {
            line: line.map_or(open_line_no, |n| open_line_no + n),
            message,
        },
        #[cfg(feature = "dot")]
        Error::Dot { line, message } => MarkdownIssue {
            line: line.map_or(open_line_no, |n| open_line_no + n),
            message,
        },
        other => MarkdownIssue {
            line: open_line_no,
            message: other.to_string(),
        },
    }
}

fn render_block(
    kind: BlockKind,
    source: &str,
    open_line_no: usize,
    options: &MarkdownOptions,
) -> Result<(String, Value, String), Vec<MarkdownIssue>> {
    let mut opts = options.defaults.clone();
    let chart_type = match kind {
        BlockKind::Diagram(dl) => {
            opts.insert("source".to_string(), Value::String(source.to_string()));
            dl.as_str().to_string()
        }
        BlockKind::Json => {
            let parsed: Value = serde_json::from_str(source).map_err(|e| {
                vec![MarkdownIssue {
                    line: open_line_no + e.line(),
                    message: format!("invalid JSON: {e}"),
                }]
            })?;
            let Value::Object(doc) = parsed else {
                return Err(vec![MarkdownIssue {
                    line: open_line_no + 1,
                    message: "expected a JSON object".to_string(),
                }]);
            };
            let Some(doc_type) = doc.get("type").and_then(Value::as_str).map(str::to_string) else {
                return Err(vec![MarkdownIssue {
                    line: open_line_no,
                    message: format!(
                        "missing \"type\" (one of: {})",
                        list_chart_types().join(", ")
                    ),
                }]);
            };
            for (k, v) in doc {
                opts.insert(k, v);
            }
            doc_type
        }
        BlockKind::Other => unreachable!(),
    };

    for (k, v) in &options.overrides {
        opts.insert(k.clone(), v.clone());
    }

    let value = Value::Object(opts);
    // Enter a per-block independent ledger frame when `options.limits` is
    // provided; when `None`, inherit any active outer frame or `ChartEnv` default.
    let _block_guard = options
        .limits
        .as_ref()
        .map(super::limits::LimitsGuard::enter_independent);
    let inherited_limits = if options.limits.is_none() {
        super::limits::active_limits()
            .or_else(|| super::env::active_default_limits().map(|a| (*a).clone()))
    } else {
        None
    };
    let effective_limits = options.limits.as_ref().or(inherited_limits.as_ref());

    let issues = match effective_limits {
        Some(limits) => validate_chart_json_with_limits_and_mode(
            &chart_type,
            &value,
            limits,
            DiagramCheckMode::PreflightOnly,
        ),
        None => validate_chart_json_with_mode(
            &chart_type,
            &value,
            None,
            DiagramCheckMode::PreflightOnly,
        ),
    }
    .map_err(|err| {
        vec![MarkdownIssue {
            line: open_line_no,
            message: err.to_string(),
        }]
    })?;

    if !issues.is_empty() {
        return Err(issues
            .into_iter()
            .map(|issue| MarkdownIssue {
                line: issue.line.map_or(open_line_no, |n| open_line_no + n),
                message: if issue.path.is_empty() {
                    issue.message
                } else {
                    format!("{}: {}", issue.path, issue.message)
                },
            })
            .collect());
    }

    if let Some(limits) = effective_limits {
        let json_len = serialized_json_len(&value);
        if json_len > limits.max_json_bytes {
            return Err(vec![MarkdownIssue {
                line: open_line_no,
                message: format!(
                    "JSON payload ({json_len} bytes) exceeds max_json_bytes ({})",
                    limits.max_json_bytes
                ),
            }]);
        }
    }

    let svg = ChartEntry::from_value_checked(&chart_type, &value, true)
        .and_then(|entry| entry.svg())
        .and_then(|svg| {
            if effective_limits.is_some() {
                super::limits::check_svg_bytes(&svg)?;
            }
            Ok(svg)
        })
        .map_err(|err| {
            vec![markdown_issue_from_render_error(
                &chart_type,
                open_line_no,
                err,
            )]
        })?;

    Ok((chart_type, value, svg))
}

fn normalized_scale(scale: Option<f32>) -> Option<f32> {
    scale.filter(|&s| s.is_finite() && s > 0.0 && (s - 1.0).abs() > f32::EPSILON)
}

fn fnv1a64(
    chart_type: &str,
    options: &Value,
    scale: Option<f32>,
    quality: Option<u8>,
    font_salt: Option<&str>,
) -> u64 {
    let serialized = serde_json::to_string(options).unwrap_or_default();
    let mut hash = FNV1A_OFFSET_BASIS;
    let mut update = |bytes: &[u8]| {
        for &b in bytes {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(FNV1A_PRIME);
        }
    };
    update(env!("CARGO_PKG_VERSION").as_bytes());
    update(&[0]);
    update(chart_type.as_bytes());
    update(&[0]);
    update(serialized.as_bytes());
    if let Some(s) = normalized_scale(scale) {
        update(b"\0scale:");
        update(&s.to_bits().to_le_bytes());
    }
    if let Some(q) = quality.filter(|&q| q > 0) {
        update(b"\0quality:");
        update(&[q]);
    }
    if let Some(salt) = font_salt.filter(|s| !s.is_empty()) {
        update(b"\0font:");
        update(salt.as_bytes());
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "mermaid")]
    #[test]
    fn inline_mermaid_backtick_and_tilde_preserve_surrounding_text() {
        let md = "# Title\n\nBefore line.\n\n```mermaid\nflowchart LR\n  A --> B\n```\n\nMiddle line.\n\n~~~mermaid\npie\n  \"A\": 1\n  \"B\": 2\n~~~\n\nAfter line.\n";
        let out = render_markdown(md, &MarkdownOptions::default());
        assert!(out.issues.is_empty(), "issues: {:?}", out.issues);
        assert_eq!(out.blocks, 2);
        assert!(out.images.is_empty());
        assert!(out.markdown.starts_with("# Title\n\nBefore line.\n\n<svg"));
        assert!(out.markdown.contains("\nMiddle line.\n\n<svg"));
        assert!(out.markdown.ends_with("\n\nAfter line.\n"));
        assert_eq!(out.markdown.matches("<svg").count(), 2);
        assert!(!out.markdown.contains("```mermaid"));
        assert!(!out.markdown.contains("~~~mermaid"));
    }

    #[test]
    fn inline_charts_rs_and_chart_json_blocks_render() {
        let md = "```charts-rs\n{\"type\":\"bar\",\"series_list\":[{\"name\":\"A\",\"data\":[10,20]}],\"x_axis_data\":[\"X\",\"Y\"]}\n```\n\n```chart\n{\"type\":\"bar\",\"series_list\":[{\"name\":\"B\",\"data\":[30,40]}],\"x_axis_data\":[\"X\",\"Y\"]}\n```\n";
        let out = render_markdown(md, &MarkdownOptions::default());
        assert!(out.issues.is_empty(), "issues: {:?}", out.issues);
        assert_eq!(out.blocks, 2);
        assert_eq!(out.markdown.matches("<svg").count(), 2);
    }

    #[test]
    fn other_fences_and_nested_outer_fences_stay_untouched() {
        let md = "```rust\nfn main() {}\n```\n\n````markdown\n```mermaid\nflowchart LR\n  A --> B\n```\n````\n";
        let out = render_markdown(md, &MarkdownOptions::default());
        assert!(out.issues.is_empty());
        assert_eq!(out.blocks, 0);
        assert_eq!(out.markdown, md);
    }

    #[test]
    fn indented_block_prefixes_every_output_line() {
        let md = "- Item:\n\n   ```charts-rs\n   {\"type\":\"bar\",\"series_list\":[{\"name\":\"A\",\"data\":[1,2]}],\"x_axis_data\":[\"X\",\"Y\"]}\n   ```\n";
        let out = render_markdown(md, &MarkdownOptions::default());
        assert!(out.issues.is_empty(), "issues: {:?}", out.issues);
        assert_eq!(out.blocks, 1);
        let svg_lines: Vec<&str> = out.markdown.lines().skip(2).collect();
        assert!(!svg_lines.is_empty());
        for line in svg_lines {
            assert!(
                line.starts_with("   "),
                "expected 3-space indent on line: {line:?}"
            );
        }
    }

    #[test]
    fn external_mode_deduplicates_hashes_and_varies_with_overrides() {
        let block = "```chart\n{\"type\":\"bar\",\"series_list\":[{\"name\":\"A\",\"data\":[1,2]}],\"x_axis_data\":[\"X\",\"Y\"]}\n```\n";
        let md = format!("{block}\n{block}");
        let opts = MarkdownOptions {
            mode: MarkdownMode::External {
                link_prefix: "assets/".to_string(),
                extension: "svg".to_string(),
            },
            ..Default::default()
        };

        let out1 = render_markdown(&md, &opts);
        let out2 = render_markdown(&md, &opts);
        assert!(out1.issues.is_empty(), "issues: {:?}", out1.issues);
        assert_eq!(out1.blocks, 2);
        assert_eq!(out1.images.len(), 1);
        assert_eq!(out1.images[0].file_name, out2.images[0].file_name);

        let expected_prefix = format!("![chart](assets/{})", out1.images[0].file_name);
        assert_eq!(out1.markdown.matches(&expected_prefix).count(), 2);
        assert!(out1.images[0].file_name.starts_with("bar-"));
        assert!(out1.images[0].file_name.ends_with(".svg"));
        let hex = out1.images[0]
            .file_name
            .strip_prefix("bar-")
            .and_then(|s| s.strip_suffix(".svg"))
            .unwrap();
        assert_eq!(hex.len(), 16);
        assert!(hex.bytes().all(|b| b.is_ascii_hexdigit()));

        let mut dark_opts = opts.clone();
        dark_opts
            .overrides
            .insert("theme".to_string(), Value::String("dark".to_string()));
        let dark_out = render_markdown(&md, &dark_opts);
        assert_ne!(dark_out.images[0].file_name, out1.images[0].file_name);

        // Default scale (1.0), quality (0), and empty font salt preserve the baseline hash.
        let mut scale_1_opts = opts.clone();
        scale_1_opts.scale = Some(1.0);
        scale_1_opts.quality = Some(0);
        scale_1_opts.font_salt = Some(String::new());
        let scale_1_out = render_markdown(&md, &scale_1_opts);
        assert_eq!(scale_1_out.images[0].file_name, out1.images[0].file_name);

        let mut quality_opts = opts.clone();
        quality_opts.quality = Some(80);
        let quality_out = render_markdown(&md, &quality_opts);
        assert_ne!(quality_out.images[0].file_name, out1.images[0].file_name);

        let mut scale_2_opts = opts.clone();
        scale_2_opts.scale = Some(2.0);
        let scale_2_out = render_markdown(&md, &scale_2_opts);
        assert_ne!(scale_2_out.images[0].file_name, out1.images[0].file_name);

        let mut font_salt_opts = opts.clone();
        font_salt_opts.font_salt = Some("custom-font-hash".to_string());
        let font_salt_out = render_markdown(&md, &font_salt_opts);
        assert_ne!(font_salt_out.images[0].file_name, out1.images[0].file_name);
        assert_ne!(
            font_salt_out.images[0].file_name,
            scale_2_out.images[0].file_name
        );

        let mut font_family_opts = opts.clone();
        font_family_opts.overrides.insert(
            "font_family".to_string(),
            Value::String("Inter".to_string()),
        );
        let font_family_out = render_markdown(&md, &font_family_opts);
        assert_ne!(
            font_family_out.images[0].file_name,
            out1.images[0].file_name
        );
    }

    #[cfg(feature = "mermaid")]
    #[test]
    fn mermaid_syntax_error_reports_absolute_line_and_keeps_fence() {
        let md = "Intro\n\n```mermaid\nzenuml\n  A->B: hi\n```\n";
        let out = render_markdown(md, &MarkdownOptions::default());
        assert_eq!(out.blocks, 1);
        assert_eq!(out.issues.len(), 1);
        assert_eq!(out.issues[0].line, 4);
        assert!(out.markdown.contains("<!-- charts-rs: line 4:"));
        assert!(out.markdown.contains("```mermaid\nzenuml\n  A->B: hi\n```"));
    }

    #[test]
    fn json_errors_report_absolute_lines_and_keep_fence() {
        let missing_type = "A\nB\n```charts-rs\n{\"series_list\":[]}\n```\n";
        let out_missing = render_markdown(missing_type, &MarkdownOptions::default());
        assert_eq!(out_missing.issues.len(), 1);
        assert_eq!(out_missing.issues[0].line, 3);
        assert!(out_missing.markdown.contains("<!-- charts-rs: line 3:"));
        assert!(
            out_missing
                .markdown
                .contains("```charts-rs\n{\"series_list\":[]}\n```")
        );

        let bad_syntax = "Intro\n```chart\n{\n  \"type\": bad\n}\n```\n";
        let out_syntax = render_markdown(bad_syntax, &MarkdownOptions::default());
        assert_eq!(out_syntax.issues.len(), 1);
        assert_eq!(out_syntax.issues[0].line, 4);
        assert!(out_syntax.markdown.contains("<!-- charts-rs: line 4:"));
    }

    #[test]
    fn unclosed_recognized_fence_reports_issue_and_keeps_text() {
        let md = "Head\n```charts-rs\n{\"type\":\"bar\"}\n";
        let out = render_markdown(md, &MarkdownOptions::default());
        assert_eq!(out.blocks, 1);
        assert_eq!(out.issues.len(), 1);
        assert!(out.issues[0].message.contains("unclosed"));
        assert!(out.markdown.contains("```charts-rs\n{\"type\":\"bar\"}\n"));
    }

    #[test]
    fn crlf_is_preserved_on_untouched_lines() {
        let md = "# Heading\r\n\r\n```chart\r\n{\"type\":\"bar\",\"series_list\":[{\"name\":\"A\",\"data\":[1,2]}],\"x_axis_data\":[\"X\",\"Y\"]}\r\n```\r\n\r\nTail\r\n";
        let out = render_markdown(md, &MarkdownOptions::default());
        assert!(out.issues.is_empty(), "issues: {:?}", out.issues);
        assert!(out.markdown.starts_with("# Heading\r\n\r\n"));
        assert!(out.markdown.ends_with("\r\n\r\nTail\r\n"));
    }

    #[cfg(feature = "dot")]
    #[test]
    fn inline_dot_and_graphviz_fences_render_and_report_errors() {
        let md =
            "```dot\ndigraph G {\n  A -> B\n}\n```\n\n~~~graphviz\ngraph N {\n  X -- Y\n}\n~~~\n";
        let out = render_markdown(md, &MarkdownOptions::default());
        assert!(out.issues.is_empty(), "issues: {:?}", out.issues);
        assert_eq!(out.blocks, 2);
        assert_eq!(out.markdown.matches("<svg").count(), 2);

        let bad = "Intro\n\n```dot\ndigraph {\n  A -- B\n}\n```\n";
        let out_bad = render_markdown(bad, &MarkdownOptions::default());
        assert_eq!(out_bad.blocks, 1);
        assert_eq!(out_bad.issues.len(), 1);
        assert_eq!(out_bad.issues[0].line, 5);
        assert!(out_bad.markdown.contains("<!-- charts-rs: line 5:"));
    }

    #[cfg(feature = "wavedrom")]
    #[test]
    fn inline_wavedrom_fences_render_and_report_errors() {
        let md = "Intro\n\n```wavedrom\n{\n  \"signal\": [{ \"name\": \"clk\", \"wave\": \"p..\" }]\n}\n```\n";
        let out = render_markdown(md, &MarkdownOptions::default());
        assert!(out.issues.is_empty(), "issues: {:?}", out.issues);
        assert_eq!(out.blocks, 1);
        assert_eq!(out.markdown.matches("<svg").count(), 1);

        let bad = "Intro\n\n```wavedrom\n{\n  \"signal\": [{ \"wave\": \"0?1\" }]\n}\n```\n";
        let out_bad = render_markdown(bad, &MarkdownOptions::default());
        assert_eq!(out_bad.blocks, 1);
        assert_eq!(out_bad.issues.len(), 1);
        assert_eq!(out_bad.issues[0].line, 5);
        assert!(out_bad.markdown.contains("<!-- charts-rs: line 5:"));
    }

    #[cfg(feature = "svgbob")]
    #[test]
    fn inline_svgbob_and_bob_fences_render_and_report_errors() {
        let md = "```svgbob\n+---+   +---+\n| A |-->| B |\n+---+   +---+\n```\n\n~~~bob\n+---+\n| C |\n+---+\n~~~\n";
        let out = render_markdown(md, &MarkdownOptions::default());
        assert!(out.issues.is_empty(), "issues: {:?}", out.issues);
        assert_eq!(out.blocks, 2);
        assert_eq!(out.markdown.matches("<svg").count(), 2);

        let bad = "Intro\n\n```bob\nflowchart LR\n  A --> B\n```\n";
        let out_bad = render_markdown(bad, &MarkdownOptions::default());
        assert_eq!(out_bad.blocks, 1);
        assert_eq!(out_bad.issues.len(), 1);
        assert_eq!(out_bad.issues[0].line, 4);
        assert!(out_bad.markdown.contains("<!-- charts-rs: line 4:"));
    }

    #[cfg(feature = "c4")]
    #[test]
    fn inline_c4_and_structurizr_fences_render_and_report_errors() {
        let md = "```c4\nC4Context\n  Person(u, \"User\")\n  System(s, \"API\")\n  Rel(u, s, \"Uses\")\n```\n\n~~~structurizr\nworkspace {\n  model {\n    u = person \"User\"\n    s = softwareSystem \"App\"\n    u -> s \"Uses\"\n  }\n}\n~~~\n";
        let out = render_markdown(md, &MarkdownOptions::default());
        assert!(out.issues.is_empty(), "issues: {:?}", out.issues);
        assert_eq!(out.blocks, 2);
        assert_eq!(out.markdown.matches("<svg").count(), 2);

        let bad = "Intro\n\n```c4\n@startuml\n!include /etc/passwd\n@enduml\n```\n";
        let out_bad = render_markdown(bad, &MarkdownOptions::default());
        assert_eq!(out_bad.blocks, 1);
        assert_eq!(out_bad.issues.len(), 1);
        assert_eq!(out_bad.issues[0].line, 5);
        assert!(out_bad.markdown.contains("<!-- charts-rs: line 5:"));
    }

    #[cfg(feature = "dbml")]
    #[test]
    fn inline_dbml_fences_render_and_report_errors() {
        let md = "```dbml\nTable users {\n  id int [pk]\n}\n```\n";
        let out = render_markdown(md, &MarkdownOptions::default());
        assert!(out.issues.is_empty(), "issues: {:?}", out.issues);
        assert_eq!(out.blocks, 1);
        assert_eq!(out.markdown.matches("<svg").count(), 1);

        let bad = "Intro\n\n```dbml\nTable {\n}\n```\n";
        let out_bad = render_markdown(bad, &MarkdownOptions::default());
        assert_eq!(out_bad.blocks, 1);
        assert_eq!(out_bad.issues.len(), 1);
        assert!(out_bad.markdown.contains("<!-- charts-rs: line"));
    }

    #[cfg(feature = "plantuml")]
    #[test]
    fn inline_plantuml_and_puml_fences_render_and_report_errors() {
        let md = "```plantuml\n@startuml\nAlice -> Bob : Hi\n@enduml\n```\n\n~~~puml\n@startmindmap\n* Root\n** Leaf\n@endmindmap\n~~~\n";
        let out = render_markdown(md, &MarkdownOptions::default());
        assert!(out.issues.is_empty(), "issues: {:?}", out.issues);
        assert_eq!(out.blocks, 2);
        assert_eq!(out.markdown.matches("<svg").count(), 2);

        let bad = "Intro\n\n```puml\n@startuml\n!include /etc/passwd\n@enduml\n```\n";
        let out_bad = render_markdown(bad, &MarkdownOptions::default());
        assert_eq!(out_bad.blocks, 1);
        assert_eq!(out_bad.issues.len(), 1);
        assert_eq!(out_bad.issues[0].line, 5);
        assert!(out_bad.markdown.contains("<!-- charts-rs: line 5:"));
    }

    #[cfg(feature = "d2")]
    #[test]
    fn inline_d2_fences_render_and_report_errors() {
        let md = "```d2\na -> b: hello\n```\n";
        let out = render_markdown(md, &MarkdownOptions::default());
        assert!(out.issues.is_empty(), "issues: {:?}", out.issues);
        assert_eq!(out.blocks, 1);
        assert_eq!(out.markdown.matches("<svg").count(), 1);

        let bad = "Intro\n\n```d2\n...@secret.d2\na -> b\n```\n";
        let out_bad = render_markdown(bad, &MarkdownOptions::default());
        assert_eq!(out_bad.blocks, 1);
        assert_eq!(out_bad.issues.len(), 1);
        assert_eq!(out_bad.issues[0].line, 4);
        assert!(out_bad.markdown.contains("<!-- charts-rs: line 4:"));
    }

    #[test]
    fn markdown_options_limits_rejects_oversized_blocks_and_preserves_valid_ones() {
        let md = "```chart\n{\"type\":\"bar\",\"width\":240,\"series_list\":[{\"name\":\"A\",\"data\":[10,20]}],\"x_axis_data\":[\"X\",\"Y\"]}\n```\n\n```charts-rs\n{\"type\":\"bar\",\"width\":500,\"series_list\":[{\"name\":\"B\",\"data\":[30,40]}],\"x_axis_data\":[\"X\",\"Y\"]}\n```\n";
        let opts = MarkdownOptions {
            limits: Some(RenderLimits {
                max_canvas_side: 300.0,
                ..Default::default()
            }),
            ..Default::default()
        };

        let out = render_markdown(md, &opts);
        assert_eq!(out.blocks, 2);
        assert_eq!(out.issues.len(), 1, "{:?}", out.issues);
        assert_eq!(out.issues[0].line, 5);
        assert!(
            out.issues[0].message.contains("max_canvas_side"),
            "{}",
            out.issues[0].message
        );
        assert!(out.markdown.contains("<svg"), "{}", out.markdown);
        assert!(
            out.markdown.contains("<!-- charts-rs: line 5:"),
            "{}",
            out.markdown
        );
    }

    #[cfg(feature = "mermaid")]
    #[test]
    fn mermaid_block_renders_in_single_pass_under_outer_limits_guard() {
        let md = "```mermaid\nflowchart LR\n  A --> B --> C\n```\n";
        let limits = RenderLimits {
            max_nodes: 3,
            ..Default::default()
        };
        let _guard = super::super::limits::LimitsGuard::enter(&limits);
        let out = render_markdown(md, &MarkdownOptions::default());
        assert!(out.issues.is_empty(), "issues: {:?}", out.issues);
        assert_eq!(out.blocks, 1);
        assert!(out.markdown.contains("<svg"), "{}", out.markdown);
        assert_eq!(super::super::limits::current_usage().0, 3);
    }
}
