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

//! Grid normalization, CJK double-width column alignment, and text-vs-geometry
//! disambiguation for svgbob ASCII/Unicode diagrams.

use super::super::error::{Error, Result};
use super::super::limits;

const MAX_SOURCE_BYTES: usize = 256 * 1024;
const MAX_ROWS: usize = 400;
const MAX_COLS: usize = 400;
const MAX_CELLS: usize = 80_000;
const TAB_WIDTH: usize = 4;

/// Stroke thickness and pattern for a box-drawing arm.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ArmStyle {
    #[default]
    None,
    Light,
    Heavy,
    Double,
    Dashed,
    HeavyDashed,
}

impl ArmStyle {
    pub(crate) fn is_some(self) -> bool {
        !matches!(self, Self::None)
    }
}

/// Four-way directional arms of a box-drawing or junction cell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct BoxArms {
    pub(crate) n: ArmStyle,
    pub(crate) e: ArmStyle,
    pub(crate) s: ArmStyle,
    pub(crate) w: ArmStyle,
    pub(crate) ne: bool,
    pub(crate) se: bool,
    pub(crate) sw: bool,
    pub(crate) nw: bool,
    pub(crate) rounded: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ArrowDir {
    Right,
    Left,
    Up,
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ArrowStyle {
    Filled,
    Open,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MarkerKind {
    HollowCircle,
    SolidCircle,
    SmallBullet,
    HollowDiamond,
    SolidDiamond,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SideArcKind {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CornerKind {
    TopLeft,
    TopRight,
    BotLeft,
    BotRight,
}

/// Semantic role of one cell after text/geometry disambiguation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CellRole {
    Empty,
    Text,
    Box(BoxArms),
    RoundCorner(CornerKind),
    BottomLine,
    DoubleHoriz,
    DashedHoriz,
    DashedVert,
    DiagSlash,
    DiagBackslash,
    DiagCross,
    Arrow(ArrowDir, ArrowStyle),
    Marker(MarkerKind),
    Bridge,
    SideArc(SideArcKind),
}

impl CellRole {
    pub(crate) fn is_structural(self) -> bool {
        !matches!(self, Self::Empty | Self::Text)
    }

    pub(crate) fn has_west(self) -> bool {
        match self {
            Self::Box(a) => a.w.is_some(),
            Self::RoundCorner(CornerKind::TopRight | CornerKind::BotRight)
            | Self::DoubleHoriz
            | Self::DashedHoriz
            | Self::Bridge
            | Self::Arrow(_, _)
            | Self::Marker(_) => true,
            _ => false,
        }
    }

    pub(crate) fn has_east(self) -> bool {
        match self {
            Self::Box(a) => a.e.is_some(),
            Self::RoundCorner(CornerKind::TopLeft | CornerKind::BotLeft)
            | Self::DoubleHoriz
            | Self::DashedHoriz
            | Self::Bridge
            | Self::Arrow(_, _)
            | Self::Marker(_) => true,
            _ => false,
        }
    }

    pub(crate) fn has_north(self) -> bool {
        match self {
            Self::Box(a) => a.n.is_some(),
            Self::RoundCorner(CornerKind::BotLeft | CornerKind::BotRight)
            | Self::DashedVert
            | Self::SideArc(_)
            | Self::Arrow(_, _)
            | Self::Marker(_) => true,
            _ => false,
        }
    }

    pub(crate) fn has_south(self) -> bool {
        match self {
            Self::Box(a) => a.s.is_some(),
            Self::RoundCorner(CornerKind::TopLeft | CornerKind::TopRight)
            | Self::DashedVert
            | Self::SideArc(_)
            | Self::Arrow(_, _)
            | Self::Marker(_) => true,
            _ => false,
        }
    }

    /// Returns whether this cell provides an incoming horizontal arm toward `dir`.
    pub(crate) fn connects_east_to_right(self) -> bool {
        match self {
            Self::Box(a) => a.e.is_some(),
            Self::RoundCorner(CornerKind::TopLeft | CornerKind::BotLeft)
            | Self::DoubleHoriz
            | Self::DashedHoriz
            | Self::Bridge
            | Self::Marker(_) => true,
            _ => false,
        }
    }

    pub(crate) fn connects_west_to_left(self) -> bool {
        match self {
            Self::Box(a) => a.w.is_some(),
            Self::RoundCorner(CornerKind::TopRight | CornerKind::BotRight)
            | Self::DoubleHoriz
            | Self::DashedHoriz
            | Self::Bridge
            | Self::Marker(_) => true,
            _ => false,
        }
    }

    pub(crate) fn connects_south_to_below(self) -> bool {
        match self {
            Self::Box(a) => a.s.is_some(),
            Self::RoundCorner(CornerKind::TopLeft | CornerKind::TopRight)
            | Self::DashedVert
            | Self::SideArc(_)
            | Self::Marker(_) => true,
            _ => false,
        }
    }

    pub(crate) fn connects_north_to_above(self) -> bool {
        match self {
            Self::Box(a) => a.n.is_some(),
            Self::RoundCorner(CornerKind::BotLeft | CornerKind::BotRight)
            | Self::DashedVert
            | Self::SideArc(_)
            | Self::Marker(_) => true,
            _ => false,
        }
    }
}

/// One cell in the terminal-column-aligned 2D diagram grid.
#[derive(Clone, Debug, Default)]
pub(crate) struct GridCell {
    pub(crate) ch: Option<char>,
    pub(crate) combining: Option<String>,
    pub(crate) width: u8,
    pub(crate) is_continuation: bool,
    pub(crate) role: Option<CellRole>,
}

impl GridCell {
    pub(crate) fn role(&self) -> CellRole {
        self.role.unwrap_or(CellRole::Empty)
    }

    fn is_word_like(&self) -> bool {
        match self.ch {
            Some(ch) => is_word_char(ch),
            None => false,
        }
    }
}

/// Terminal-column-aligned 2D grid of characters and classified cell roles.
#[derive(Clone, Debug)]
pub(crate) struct DiagramGrid {
    pub(crate) rows: usize,
    pub(crate) cols: usize,
    pub(crate) cells: Vec<GridCell>,
}

impl DiagramGrid {
    pub(crate) fn get(&self, r: isize, c: isize) -> Option<&GridCell> {
        if r < 0 || c < 0 {
            return None;
        }
        let r = r as usize;
        let c = c as usize;
        if r >= self.rows || c >= self.cols {
            return None;
        }
        Some(&self.cells[r * self.cols + c])
    }

    pub(crate) fn cell(&self, r: usize, c: usize) -> &GridCell {
        &self.cells[r * self.cols + c]
    }

    fn cell_mut(&mut self, r: usize, c: usize) -> &mut GridCell {
        &mut self.cells[r * self.cols + c]
    }

    pub(crate) fn ch_at(&self, r: isize, c: isize) -> Option<char> {
        self.get(r, c).and_then(|cell| cell.ch)
    }

    pub(crate) fn role_at(&self, r: isize, c: isize) -> CellRole {
        self.get(r, c).map_or(CellRole::Empty, GridCell::role)
    }

    fn is_word_at(&self, r: isize, c: isize) -> bool {
        let Some(cell) = self.get(r, c) else {
            return false;
        };
        if cell.is_continuation {
            // Check lead cell to the left for wide CJK word chars.
            return self.get(r, c - 1).is_some_and(GridCell::is_word_like);
        }
        cell.is_word_like()
    }
}

/// Validates svgbob input and builds a classified terminal-column grid.
pub(crate) fn parse_and_classify(source: &str) -> Result<DiagramGrid> {
    let grid = parse_raw_grid(source)?;
    classify_grid(grid)
}

/// Lightweight syntax/bounds validation without extracting SVG geometry.
pub(crate) fn validate_source(source: &str) -> Result<()> {
    let _ = parse_raw_grid(source)?;
    Ok(())
}

fn diagram_err(
    line: Option<usize>,
    code: &'static str,
    message: impl Into<String>,
    suggestion: impl Into<String>,
) -> Error {
    Error::Diagram {
        language: "svgbob",
        line,
        code,
        message: message.into(),
        suggestion: Some(suggestion.into()),
    }
}

fn tagged_err(
    line: Option<usize>,
    code: super::super::error_codes::ErrorCode,
    feature: super::super::error_codes::FeatureTag,
    message: impl Into<String>,
    suggestion: impl Into<String>,
) -> Error {
    let sug: String = suggestion.into();
    super::super::diag::Diag::diagram("svgbob", code, line, message)
        .with_feature(feature)
        .with_suggestion(sug)
        .into_tagged_error()
}

fn parse_raw_grid(source: &str) -> Result<DiagramGrid> {
    let trimmed = source.strip_prefix('\u{FEFF}').unwrap_or(source);
    if trimmed.trim().is_empty() {
        return Err(diagram_err(
            None,
            "empty_input",
            "svgbob source is empty",
            "Provide an ASCII or Unicode box/line diagram, e.g. \"+---+\\n| A |\\n+---+\".",
        ));
    }

    let max_bytes = limits::active_limits()
        .map(|lim| {
            lim.effective_diagram_source_limit(crate::DiagramLanguage::Svgbob)
                .0
        })
        .unwrap_or(MAX_SOURCE_BYTES);
    if trimmed.len() > max_bytes {
        let (code, feature) = if limits::is_active() {
            (
                super::super::error_codes::ErrorCode::LimitExceeded,
                super::super::error_codes::FeatureTag::LimitMaxSourceBytes,
            )
        } else {
            (
                super::super::error_codes::ErrorCode::GridTooLarge,
                super::super::error_codes::FeatureTag::SvgbobGridTooLarge,
            )
        };
        return Err(tagged_err(
            None,
            code,
            feature,
            format!(
                "svgbob source ({} bytes) exceeds maximum allowed size ({max_bytes} bytes)",
                trimmed.len()
            ),
            "Split large diagrams into smaller panels or raise `RenderLimits::max_diagram_source`.",
        ));
    }

    // Validate control characters and count lines (handling CRLF / CR / LF).
    let mut line_no = 1usize;
    let chars: Vec<char> = trimmed.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '\r' {
            line_no += 1;
            if chars.get(i + 1) == Some(&'\n') {
                i += 1;
            }
        } else if ch == '\n' {
            line_no += 1;
        } else if ch != '\t'
            && (ch < ' ' || ch == '\x7F' || ('\u{0080}'..='\u{009F}').contains(&ch))
        {
            return Err(diagram_err(
                Some(line_no),
                "invalid_character",
                format!("unsupported control character U+{:04X}", ch as u32),
                "Remove binary bytes or ANSI escape/control sequences from the diagram.",
            ));
        }
        i += 1;
    }

    let normalized = trimmed.replace("\r\n", "\n").replace('\r', "\n");
    let raw_lines: Vec<&str> = normalized.split('\n').collect();

    // Trim completely empty leading and trailing rows so whitespace padding
    // does not inflate the SVG canvas.
    let first_non_empty = raw_lines.iter().position(|l| !l.trim().is_empty());
    let last_non_empty = raw_lines.iter().rposition(|l| !l.trim().is_empty());
    let (Some(start_row), Some(end_row)) = (first_non_empty, last_non_empty) else {
        return Err(diagram_err(
            None,
            "empty_input",
            "svgbob source contains only whitespace",
            "Provide an ASCII or Unicode box/line diagram, e.g. \"+---+\\n| A |\\n+---+\".",
        ));
    };

    let active_lines = &raw_lines[start_row..=end_row];
    if active_lines.len() > MAX_ROWS {
        return Err(tagged_err(
            Some(start_row + MAX_ROWS + 1),
            super::super::error_codes::ErrorCode::GridTooLarge,
            super::super::error_codes::FeatureTag::SvgbobGridTooLarge,
            format!(
                "diagram height ({} rows) exceeds maximum supported rows ({MAX_ROWS})",
                active_lines.len()
            ),
            "Keep diagram height within 400 rows or split into multiple diagrams.",
        ));
    }

    check_unambiguous_language_mismatch(active_lines, start_row + 1)?;

    // Expand each line into display-width cells, tracking the exact source line
    // number (1-based) for accurate diagnostics.
    let mut row_cells: Vec<Vec<GridCell>> = Vec::with_capacity(active_lines.len());
    let mut max_cols = 0usize;
    let mut has_visible_glyph = false;

    for (idx, &line) in active_lines.iter().enumerate() {
        let abs_line = start_row + idx + 1;
        let mut cells_in_row: Vec<GridCell> = Vec::new();
        let mut col = 0usize;
        let mut last_visible_col = 0usize;

        for ch in line.chars() {
            if ch == '\t' {
                let advance = TAB_WIDTH - (col % TAB_WIDTH);
                if col + advance > MAX_COLS {
                    return Err(tagged_err(
                        Some(abs_line),
                        super::super::error_codes::ErrorCode::GridTooLarge,
                        super::super::error_codes::FeatureTag::SvgbobGridTooLarge,
                        format!(
                            "line exceeds maximum supported width of {MAX_COLS} terminal columns"
                        ),
                        "Keep lines within 400 display columns.",
                    ));
                }
                for _ in 0..advance {
                    cells_in_row.push(GridCell::default());
                }
                col += advance;
                continue;
            }

            let w = char_display_width(ch);
            if w == 0 {
                if let Some(prev) = cells_in_row.iter_mut().rev().find(|c| c.ch.is_some()) {
                    prev.combining.get_or_insert_with(String::new).push(ch);
                }
                continue;
            }

            if col + (w as usize) > MAX_COLS {
                return Err(tagged_err(
                    Some(abs_line),
                    super::super::error_codes::ErrorCode::GridTooLarge,
                    super::super::error_codes::FeatureTag::SvgbobGridTooLarge,
                    format!(
                        "line width ({} columns) exceeds maximum supported width ({MAX_COLS})",
                        col + (w as usize)
                    ),
                    "Keep lines within 400 display columns.",
                ));
            }

            if ch == ' ' || ch == '\u{00A0}' {
                cells_in_row.push(GridCell::default());
                col += 1;
            } else if ch == '\u{3000}' {
                // Ideographic full-width space occupies 2 columns cleanly.
                cells_in_row.push(GridCell::default());
                cells_in_row.push(GridCell {
                    is_continuation: true,
                    ..Default::default()
                });
                col += 2;
            } else {
                has_visible_glyph = true;
                cells_in_row.push(GridCell {
                    ch: Some(ch),
                    combining: None,
                    width: w,
                    is_continuation: false,
                    role: None,
                });
                if w == 2 {
                    cells_in_row.push(GridCell {
                        ch: None,
                        combining: None,
                        width: 0,
                        is_continuation: true,
                        role: None,
                    });
                }
                col += w as usize;
                last_visible_col = col;
            }
        }

        cells_in_row.truncate(last_visible_col);
        max_cols = max_cols.max(cells_in_row.len());
        row_cells.push(cells_in_row);
    }

    if !has_visible_glyph || max_cols == 0 {
        return Err(diagram_err(
            None,
            "unrenderable_grid",
            "svgbob source contains no visible base characters",
            "Provide visible ASCII or Unicode diagram characters.",
        ));
    }

    // Dedent common leading space columns across all non-empty rows.
    let min_indent = row_cells
        .iter()
        .filter(|row| !row.is_empty())
        .map(|row| {
            row.iter()
                .take_while(|c| c.ch.is_none() && !c.is_continuation)
                .count()
        })
        .min()
        .unwrap_or(0);

    let effective_cols = max_cols.saturating_sub(min_indent);
    let rows = row_cells.len();
    if let Some(lim) = limits::active_limits() {
        let max_cells = lim.max_nodes.saturating_mul(40);
        if rows * effective_cols > max_cells {
            return Err(tagged_err(
                Some(start_row + rows),
                super::super::error_codes::ErrorCode::LimitExceeded,
                super::super::error_codes::FeatureTag::LimitMaxNodes,
                format!(
                    "svgbob grid ({effective_cols}x{rows} = {} cells) exceeds max_nodes cell limit ({max_cells})",
                    rows * effective_cols
                ),
                format!(
                    "Reduce total diagram dimensions so rows * columns <= {max_cells} or increase `RenderLimits::max_nodes`."
                ),
            ));
        }
    }
    if rows * effective_cols > MAX_CELLS {
        return Err(tagged_err(
            Some(start_row + rows),
            super::super::error_codes::ErrorCode::GridTooLarge,
            super::super::error_codes::FeatureTag::SvgbobGridTooLarge,
            format!(
                "diagram grid ({effective_cols}x{rows} = {} cells) exceeds limit ({MAX_CELLS})",
                rows * effective_cols
            ),
            "Reduce total diagram dimensions so rows * columns <= 80,000.",
        ));
    }

    let mut cells = Vec::with_capacity(rows * effective_cols);
    for row in row_cells {
        let slice = if row.len() > min_indent {
            &row[min_indent..]
        } else {
            &[]
        };
        cells.extend(slice.iter().cloned());
        if slice.len() < effective_cols {
            cells.resize_with(
                cells.len() + (effective_cols - slice.len()),
                GridCell::default,
            );
        }
    }

    Ok(DiagramGrid {
        rows,
        cols: effective_cols,
        cells,
    })
}

fn check_unambiguous_language_mismatch(lines: &[&str], first_line_no: usize) -> Result<()> {
    let first = lines.first().copied().unwrap_or("").trim();
    let has_box_glyphs = lines.iter().any(|l| {
        l.chars().any(|c| {
            matches!(
                c,
                '─' | '│'
                    | '┌'
                    | '┐'
                    | '└'
                    | '┘'
                    | '╭'
                    | '╮'
                    | '╰'
                    | '╯'
                    | '╔'
                    | '╗'
                    | '╚'
                    | '╝'
            )
        }) || l.contains("+-")
            || l.contains("-+")
            || l.contains("| ")
            || l.contains(" |")
    });
    if has_box_glyphs {
        return Ok(());
    }

    if first.starts_with("@startuml")
        || first.starts_with("@startmindmap")
        || first.starts_with("@startwbs")
        || first.starts_with("@startgantt")
    {
        return Err(diagram_err(
            Some(first_line_no),
            "language_mismatch",
            "input looks like PlantUML (`@startuml`), not an svgbob ASCII diagram",
            "Render this input with `DiagramLanguage::PlantUml` or provide an ASCII/Unicode diagram.",
        ));
    }

    let lower = first.to_ascii_lowercase();
    if (lower.starts_with("digraph ") || lower.starts_with("strict digraph "))
        && lines.iter().any(|l| l.contains('{'))
        && lines.iter().any(|l| l.contains('}'))
    {
        return Err(diagram_err(
            Some(first_line_no),
            "language_mismatch",
            "input looks like Graphviz DOT (`digraph { ... }`), not an svgbob ASCII diagram",
            "Render this input with `DotChart` / `dot_to_svg` or provide an ASCII/Unicode diagram.",
        ));
    }

    let is_mermaid_header = matches!(
        first.split_whitespace().next(),
        Some("sequenceDiagram" | "classDiagram" | "erDiagram" | "stateDiagram-v2" | "stateDiagram")
    ) || ((first.starts_with("flowchart ") || first.starts_with("graph "))
        && matches!(
            first.split_whitespace().nth(1),
            Some("TB" | "TD" | "LR" | "RL" | "BT")
        ));
    if is_mermaid_header && !lines.iter().any(|l| l.contains('|') || l.contains('+')) {
        return Err(diagram_err(
            Some(first_line_no),
            "language_mismatch",
            "input looks like Mermaid diagram syntax, not an svgbob ASCII diagram",
            "Render this input with `MermaidChart` / `mermaid_to_svg` or provide an ASCII/Unicode diagram.",
        ));
    }

    Ok(())
}

/// Returns terminal display width (0, 1, or 2) for Unicode characters.
/// Box Drawing (`U+2500..=U+257F`), Geometric Shapes (`U+25A0..=U+25FF`), and
/// Arrows (`U+2190..=U+21FF`) are explicitly single-column (`1`).
pub(crate) fn char_display_width(ch: char) -> u8 {
    let cp = ch as u32;
    if ch.is_ascii() {
        return 1;
    }
    if matches!(
        cp,
        0x0300..=0x036F
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x206F
            | 0x20D0..=0x20FF
            | 0xFE00..=0xFE0F
            | 0xFE20..=0xFE2F
            | 0xFEFF
            | 0xE0100..=0xE01EF
    ) {
        return 0;
    }

    if is_wide_codepoint(cp) { 2 } else { 1 }
}

pub(crate) fn is_wide_codepoint(cp: u32) -> bool {
    matches!(
        cp,
        0x1100..=0x115F
            | 0x2329..=0x232A
            | 0x2E80..=0x303E
            | 0x3041..=0x33FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xA000..=0xA4CF
            | 0xA960..=0xA97F
            | 0xAC00..=0xD7AF
            | 0xF900..=0xFAFF
            | 0xFE10..=0xFE19
            | 0xFE30..=0xFE6F
            | 0xFF01..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x1B000..=0x1B0FF
            | 0x1F300..=0x1F64F
            | 0x1F680..=0x1F6FF
            | 0x1F900..=0x1FAFF
            | 0x20000..=0x3FFFF
    )
}

fn is_word_char(ch: char) -> bool {
    // Exclude ASCII drawing letters 'o', 'v', 'V', 'x', 'X' ONLY when
    // checking whether an isolated char is a marker/arrow — inside words,
    // alphanumeric characters (including o/v/x and CJK) are word characters.
    ch.is_alphanumeric()
}

fn is_code_punct_or_word(ch: char) -> bool {
    ch.is_alphanumeric() || matches!(ch, '_' | '%' | '$' | '@')
}

/// Maps all Unicode Box Drawing (`U+2500..=U+257F`) characters to directional arms.
pub(crate) fn unicode_box_role(ch: char) -> Option<CellRole> {
    use ArmStyle::{
        Dashed as D, Double as B, Heavy as H, HeavyDashed as HD, Light as L, None as N,
    };
    let arms = |n, e, s, w| {
        CellRole::Box(BoxArms {
            n,
            e,
            s,
            w,
            ..Default::default()
        })
    };
    let role = match ch {
        '─' => arms(N, L, N, L),
        '━' => arms(N, H, N, H),
        '│' => arms(L, N, L, N),
        '┃' => arms(H, N, H, N),
        '┄' | '┈' => return Some(CellRole::DashedHoriz),
        '┅' | '┉' => arms(N, HD, N, HD),
        '┆' | '┊' => return Some(CellRole::DashedVert),
        '┇' | '┋' => arms(HD, N, HD, N),
        '┌' => arms(N, L, L, N),
        '┍' => arms(N, H, L, N),
        '┎' => arms(N, L, H, N),
        '┏' => arms(N, H, H, N),
        '┐' => arms(N, N, L, L),
        '┑' => arms(N, N, L, H),
        '┒' => arms(N, N, H, L),
        '┓' => arms(N, N, H, H),
        '└' => arms(L, L, N, N),
        '┕' => arms(L, H, N, N),
        '┖' => arms(H, L, N, N),
        '┗' => arms(H, H, N, N),
        '┘' => arms(L, N, N, L),
        '┙' => arms(L, N, N, H),
        '┚' => arms(H, N, N, L),
        '┛' => arms(H, N, N, H),
        '├' => arms(L, L, L, N),
        '┝' => arms(L, H, L, N),
        '┞' => arms(H, L, L, N),
        '┟' => arms(L, L, H, N),
        '┠' => arms(H, L, H, N),
        '┡' => arms(H, H, L, N),
        '┢' => arms(L, H, H, N),
        '┣' => arms(H, H, H, N),
        '┤' => arms(L, N, L, L),
        '┥' => arms(L, N, L, H),
        '┦' => arms(H, N, L, L),
        '┧' => arms(L, N, H, L),
        '┨' => arms(H, N, H, L),
        '┩' => arms(H, N, L, H),
        '┪' => arms(L, N, H, H),
        '┫' => arms(H, N, H, H),
        '┬' => arms(N, L, L, L),
        '┭' => arms(N, L, L, H),
        '┮' => arms(N, H, L, L),
        '┯' => arms(N, H, L, H),
        '┰' => arms(N, L, H, L),
        '┱' => arms(N, L, H, H),
        '┲' => arms(N, H, H, L),
        '┳' => arms(N, H, H, H),
        '┴' => arms(L, L, N, L),
        '┵' => arms(L, L, N, H),
        '┶' => arms(L, H, N, L),
        '┷' => arms(L, H, N, H),
        '┸' => arms(H, L, N, L),
        '┹' => arms(H, L, N, H),
        '┺' => arms(H, H, N, L),
        '┻' => arms(H, H, N, H),
        '┼' => arms(L, L, L, L),
        '┽' => arms(L, L, L, H),
        '┾' => arms(L, H, L, L),
        '┿' => arms(L, H, L, H),
        '╀' => arms(H, L, L, L),
        '╁' => arms(L, L, H, L),
        '╂' => arms(H, L, H, L),
        '╃' => arms(H, L, L, H),
        '╄' => arms(H, H, L, L),
        '╅' => arms(L, L, H, H),
        '╆' => arms(L, H, H, L),
        '╇' => arms(H, H, L, H),
        '╈' => arms(L, H, H, H),
        '╉' => arms(H, L, H, H),
        '╊' => arms(H, H, H, L),
        '╋' => arms(H, H, H, H),
        '═' => return Some(CellRole::DoubleHoriz),
        '║' => arms(B, N, B, N),
        '╒' => arms(N, B, L, N),
        '╓' => arms(N, L, B, N),
        '╔' => arms(N, B, B, N),
        '╕' => arms(N, N, L, B),
        '╖' => arms(N, N, B, L),
        '╗' => arms(N, N, B, B),
        '╘' => arms(L, B, N, N),
        '╙' => arms(B, L, N, N),
        '╚' => arms(B, B, N, N),
        '╛' => arms(L, N, N, B),
        '╜' => arms(B, N, N, L),
        '╝' => arms(B, N, N, B),
        '╞' => arms(L, B, L, N),
        '╟' => arms(B, L, B, N),
        '╠' => arms(B, B, B, N),
        '╡' => arms(L, N, L, B),
        '╢' => arms(B, N, B, L),
        '╣' => arms(B, N, B, B),
        '╤' => arms(N, B, L, B),
        '╥' => arms(N, L, B, L),
        '╦' => arms(N, B, B, B),
        '╧' => arms(L, B, N, B),
        '╨' => arms(B, L, N, L),
        '╩' => arms(B, B, N, B),
        '╪' => arms(L, B, L, B),
        '╫' => arms(B, L, B, L),
        '╬' => arms(B, B, B, B),
        '╭' => return Some(CellRole::RoundCorner(CornerKind::TopLeft)),
        '╮' => return Some(CellRole::RoundCorner(CornerKind::TopRight)),
        '╯' => return Some(CellRole::RoundCorner(CornerKind::BotRight)),
        '╰' => return Some(CellRole::RoundCorner(CornerKind::BotLeft)),
        '╱' => return Some(CellRole::DiagSlash),
        '╲' => return Some(CellRole::DiagBackslash),
        '╳' => return Some(CellRole::DiagCross),
        '╴' => arms(N, N, N, L),
        '╵' => arms(L, N, N, N),
        '╶' => arms(N, L, N, N),
        '╷' => arms(N, N, L, N),
        '╸' => arms(N, N, N, H),
        '╹' => arms(H, N, N, N),
        '╺' => arms(N, H, N, N),
        '╻' => arms(N, N, H, N),
        '╼' => arms(N, H, N, L),
        '╽' => arms(L, N, H, N),
        '╾' => arms(N, L, N, H),
        '╿' => arms(H, N, L, N),
        // Non-box-drawing structural symbols.
        '►' | '▶' | '→' => CellRole::Arrow(ArrowDir::Right, ArrowStyle::Filled),
        '▷' => CellRole::Arrow(ArrowDir::Right, ArrowStyle::Open),
        '◄' | '◀' | '←' => CellRole::Arrow(ArrowDir::Left, ArrowStyle::Filled),
        '◁' => CellRole::Arrow(ArrowDir::Left, ArrowStyle::Open),
        '▲' | '↑' => CellRole::Arrow(ArrowDir::Up, ArrowStyle::Filled),
        '△' => CellRole::Arrow(ArrowDir::Up, ArrowStyle::Open),
        '▼' | '↓' => CellRole::Arrow(ArrowDir::Down, ArrowStyle::Filled),
        '▽' => CellRole::Arrow(ArrowDir::Down, ArrowStyle::Open),
        '○' | '◦' => CellRole::Marker(MarkerKind::HollowCircle),
        '●' => CellRole::Marker(MarkerKind::SolidCircle),
        '◆' => CellRole::Marker(MarkerKind::SolidDiamond),
        '◇' => CellRole::Marker(MarkerKind::HollowDiamond),
        _ => return None,
    };
    let _ = D;
    Some(role)
}

fn classify_grid(mut grid: DiagramGrid) -> Result<DiagramGrid> {
    let rows = grid.rows;
    let cols = grid.cols;
    limits::charge_constructive_work_diagram(
        "svgbob",
        None,
        (rows as u64).saturating_mul(cols as u64).saturating_mul(12),
        "svgbob grid classification",
    )?;

    // Pass 1: Empty cells and unambiguous Unicode box/arrow/marker glyphs.
    for r in 0..rows {
        for c in 0..cols {
            let role = match grid.cell(r, c).ch {
                None => CellRole::Empty,
                Some(ch) => {
                    if let Some(u) = unicode_box_role(ch) {
                        u
                    } else {
                        CellRole::Text
                    }
                }
            };
            grid.cell_mut(r, c).role = Some(role);
        }
    }

    // Pass 2: Classify ASCII vertical pipes `|`, horizontal `-`, `=`, `_`,
    // diagonal `/` and `\`, and rounded `.` / `'` corners.
    classify_vertical_pipes(&mut grid);
    classify_horizontal_dashes(&mut grid);
    classify_horizontal_equals(&mut grid);
    classify_bottom_underscores(&mut grid);
    classify_diagonals(&mut grid);
    classify_dots_and_quotes(&mut grid);
    classify_dashed_patterns(&mut grid);

    // Pass 3: Propagate junctions (`+`), arrows (`>`, `<`, `^`, `v`),
    // vertical dotted (`:`), circle/bullet markers (`o`, `*`), diagonal cross (`X`),
    // bridges (`-)-` / `-(-`), and rounded side walls (`(` / `)`).
    for _ in 0..3 {
        classify_junctions_and_connectors(&mut grid);
    }

    // Pass 4: Revert any orphan 1-cell `.` / `'` / `-` that failed to attach.
    cleanup_orphan_marks(&mut grid);

    Ok(grid)
}

fn is_potential_horiz_anchor(ch: Option<char>, role: CellRole) -> bool {
    if role.is_structural() {
        return true;
    }
    matches!(
        ch,
        Some('+' | '|' | '-' | '=' | '>' | '<' | '.' | '\'' | 'o' | '*' | '(' | ')')
    )
}

fn is_potential_vert_anchor(ch: Option<char>, role: CellRole) -> bool {
    if role.is_structural() {
        return true;
    }
    matches!(
        ch,
        Some('+' | '|' | '-' | '.' | '\'' | '^' | 'v' | 'V' | ':' | 'o' | '*' | '/' | '\\')
    )
}

fn classify_vertical_pipes(grid: &mut DiagramGrid) {
    for r in 0..grid.rows {
        for c in 0..grid.cols {
            if grid.ch_at(r as isize, c as isize) != Some('|') {
                continue;
            }
            let ri = r as isize;
            let ci = c as isize;
            // Treat `||` without any vertical structural continuation as logical OR text.
            let is_double_pipe =
                grid.ch_at(ri, ci - 1) == Some('|') || grid.ch_at(ri, ci + 1) == Some('|');
            if is_double_pipe {
                let has_vert =
                    is_potential_vert_anchor(grid.ch_at(ri - 1, ci), grid.role_at(ri - 1, ci))
                        || is_potential_vert_anchor(
                            grid.ch_at(ri + 1, ci),
                            grid.role_at(ri + 1, ci),
                        );
                if !has_vert {
                    continue;
                }
            }
            grid.cell_mut(r, c).role = Some(CellRole::Box(BoxArms {
                n: ArmStyle::Light,
                s: ArmStyle::Light,
                ..Default::default()
            }));
        }
    }
}

fn classify_horizontal_dashes(grid: &mut DiagramGrid) {
    let rows = grid.rows;
    let cols = grid.cols;
    for r in 0..rows {
        let mut c = 0usize;
        while c < cols {
            if grid.ch_at(r as isize, c as isize) != Some('-') {
                c += 1;
                continue;
            }
            let c0 = c;
            while c < cols && grid.ch_at(r as isize, c as isize) == Some('-') {
                c += 1;
            }
            let c1 = c;
            let len = c1 - c0;
            let ri = r as isize;
            let left_ch = grid.ch_at(ri, c0 as isize - 1);
            let right_ch = grid.ch_at(ri, c1 as isize);
            let left_word = grid.is_word_at(ri, c0 as isize - 1);
            let right_word = grid.is_word_at(ri, c1 as isize);

            let is_structural = match len {
                1 => {
                    if left_word && right_word {
                        // `my-service`, `x86-64`, `v1-beta`
                        false
                    } else if left_word || right_word {
                        // Structural only if the opposite side connects directly to an arrow/box/line
                        let left_anchor = matches!(
                            left_ch,
                            Some('+' | '|' | '<' | '>' | '─' | '│' | '├' | '┤' | '┼' | '.' | '\'')
                        ) || grid
                            .role_at(ri, c0 as isize - 1)
                            .connects_east_to_right();
                        let right_anchor = matches!(
                            right_ch,
                            Some('+' | '|' | '<' | '>' | '─' | '│' | '├' | '┤' | '┼' | '.' | '\'')
                        ) || grid
                            .role_at(ri, c1 as isize)
                            .connects_west_to_left();
                        (!left_word && left_anchor) || (!right_word && right_anchor)
                    } else {
                        // Touching structural anchors on at least one side, e.g., `+-+`, `->`, `<-`, `|-|`
                        let left_anchor =
                            is_potential_horiz_anchor(left_ch, grid.role_at(ri, c0 as isize - 1));
                        let right_anchor =
                            is_potential_horiz_anchor(right_ch, grid.role_at(ri, c1 as isize));
                        left_anchor || right_anchor
                    }
                }
                2 => {
                    // `--check` CLI flag or `i--` decrement
                    let cli_flag = matches!(left_ch, None | Some(' ')) && right_word;
                    let postfix_dec =
                        left_word && matches!(right_ch, None | Some(' ' | ';' | ')' | ','));
                    let double_word = left_word && right_word;
                    !(cli_flag || postfix_dec || double_word)
                        || matches!(left_ch, Some('<' | '+' | '|'))
                        || matches!(right_ch, Some('>' | '+' | '|'))
                }
                _ => true,
            };

            if is_structural {
                for cc in c0..c1 {
                    grid.cell_mut(r, cc).role = Some(CellRole::Box(BoxArms {
                        e: ArmStyle::Light,
                        w: ArmStyle::Light,
                        ..Default::default()
                    }));
                }
            }
        }
    }
}

fn classify_horizontal_equals(grid: &mut DiagramGrid) {
    let rows = grid.rows;
    let cols = grid.cols;
    for r in 0..rows {
        let mut c = 0usize;
        while c < cols {
            if grid.ch_at(r as isize, c as isize) != Some('=') {
                c += 1;
                continue;
            }
            let c0 = c;
            while c < cols && grid.ch_at(r as isize, c as isize) == Some('=') {
                c += 1;
            }
            let c1 = c;
            let len = c1 - c0;
            let ri = r as isize;
            let left_ch = grid.ch_at(ri, c0 as isize - 1);
            let right_ch = grid.ch_at(ri, c1 as isize);

            let is_structural = match len {
                1 => {
                    matches!(left_ch, Some('+' | '|' | '║' | '╠' | '╣' | '╞' | '╡'))
                        || matches!(right_ch, Some('+' | '|' | '║' | '╠' | '╣' | '╞' | '╡'))
                }
                2 => {
                    matches!(left_ch, Some('<' | '+' | '|' | '║' | '╠' | '╞'))
                        || matches!(right_ch, Some('>' | '+' | '|' | '║' | '╣' | '╡'))
                }
                _ => true,
            };

            if is_structural {
                for cc in c0..c1 {
                    grid.cell_mut(r, cc).role = Some(CellRole::DoubleHoriz);
                }
            }
        }
    }
}

fn classify_bottom_underscores(grid: &mut DiagramGrid) {
    let rows = grid.rows;
    let cols = grid.cols;
    for r in 0..rows {
        let mut c = 0usize;
        while c < cols {
            if grid.ch_at(r as isize, c as isize) != Some('_') {
                c += 1;
                continue;
            }
            let c0 = c;
            while c < cols && grid.ch_at(r as isize, c as isize) == Some('_') {
                c += 1;
            }
            let c1 = c;
            let len = c1 - c0;
            let ri = r as isize;
            let left_word = grid.is_word_at(ri, c0 as isize - 1);
            let right_word = grid.is_word_at(ri, c1 as isize);
            if left_word || right_word {
                continue;
            }
            let left_ch = grid.ch_at(ri, c0 as isize - 1);
            let right_ch = grid.ch_at(ri, c1 as isize);
            let touches_struct = matches!(left_ch, Some('|' | '/' | '\\' | '+' | '│'))
                || matches!(right_ch, Some('|' | '/' | '\\' | '+' | '│'))
                || grid.ch_at(ri + 1, c0 as isize - 1) == Some('/')
                || grid.ch_at(ri + 1, c1 as isize) == Some('\\');

            if len >= 2 || touches_struct {
                for cc in c0..c1 {
                    grid.cell_mut(r, cc).role = Some(CellRole::BottomLine);
                }
            }
        }
    }
}

fn classify_diagonals(grid: &mut DiagramGrid) {
    let rows = grid.rows;
    let cols = grid.cols;
    for r in 0..rows {
        for c in 0..cols {
            let Some(ch) = grid.ch_at(r as isize, c as isize) else {
                continue;
            };
            if ch != '/' && ch != '\\' {
                continue;
            }
            let ri = r as isize;
            let ci = c as isize;
            let left_ch = grid.ch_at(ri, ci - 1);
            let right_ch = grid.ch_at(ri, ci + 1);
            let left_word = grid.is_word_at(ri, ci - 1);
            let right_word = grid.is_word_at(ri, ci + 1);

            // Protect HTTP/2, src/main.rs, a/b, https://, C:\foo, etc.
            if left_word && right_word {
                continue;
            }
            // Protect URL `://` or `// comment`.
            if ch == '/' && (left_ch == Some(':') || (left_ch == Some('/') && right_word)) {
                continue;
            }
            // If adjacent directly to a word/colon on one side (e.g. `https://`, `/api`, `foo/`),
            // only keep as structural diagonal if it has a diagonal continuation on row r-1 or r+1.
            let has_diag_cont = if ch == '/' {
                matches!(
                    grid.ch_at(ri - 1, ci + 1),
                    Some('/' | '\\' | '|' | '+' | '.' | '_')
                ) || matches!(
                    grid.ch_at(ri + 1, ci - 1),
                    Some('/' | '\\' | '|' | '+' | '\'' | '_')
                ) || matches!(left_ch, Some('\\' | '_' | '-' | '─'))
                    || matches!(right_ch, Some('\\' | '_' | '-' | '─'))
            } else {
                matches!(
                    grid.ch_at(ri - 1, ci - 1),
                    Some('\\' | '/' | '|' | '+' | '.' | '_')
                ) || matches!(
                    grid.ch_at(ri + 1, ci + 1),
                    Some('\\' | '/' | '|' | '+' | '\'' | '_')
                ) || matches!(left_ch, Some('/' | '_' | '-' | '─'))
                    || matches!(right_ch, Some('/' | '_' | '-' | '─'))
            };

            if left_word || right_word || left_ch == Some(':') {
                if !has_diag_cont {
                    continue;
                }
                // Extra safeguard: in `https://` or `foo//bar`, `/` next to `/` on same row
                // without a 2-row diagonal chain should stay text.
                if ch == '/' && (left_ch == Some('/') || right_ch == Some('/')) {
                    let diag_chain = grid.ch_at(ri - 1, ci + 1) == Some('/')
                        || grid.ch_at(ri + 1, ci - 1) == Some('/');
                    if !diag_chain {
                        continue;
                    }
                }
            } else {
                // Spaces or punctuation on both sides: guard against inline prose `read / write`
                // or trailing path `POST /` (word within 2 cells on left/right with no diagonal/vertical neighbor).
                let word_near_left = left_ch.is_none() && grid.is_word_at(ri, ci - 2);
                let word_near_right = right_ch.is_none() && grid.is_word_at(ri, ci + 2);
                let vert_or_diag_neighbor = matches!(
                    grid.ch_at(ri - 1, ci),
                    Some('|' | '+' | '/' | '\\' | '│' | '├' | '┤')
                ) || matches!(
                    grid.ch_at(ri + 1, ci),
                    Some('|' | '+' | '/' | '\\' | '│' | '├' | '┤')
                ) || has_diag_cont;
                if (word_near_left && word_near_right && !vert_or_diag_neighbor)
                    || (word_near_left && !vert_or_diag_neighbor && right_ch.is_none())
                {
                    continue;
                }
            }

            grid.cell_mut(r, c).role = Some(if ch == '/' {
                CellRole::DiagSlash
            } else {
                CellRole::DiagBackslash
            });
        }
    }
}

fn classify_dots_and_quotes(grid: &mut DiagramGrid) {
    let rows = grid.rows;
    let cols = grid.cols;

    let is_horiz_partner = |r: isize, c: isize, grid: &DiagramGrid| -> bool {
        grid.role_at(r, c).has_east()
            || grid.role_at(r, c).has_west()
            || matches!(grid.ch_at(r, c), Some('-' | '─' | '=' | '═' | '.'))
    };
    let is_top_vert_partner = |r: isize, c: isize, grid: &DiagramGrid| -> bool {
        grid.role_at(r, c).has_south()
            || matches!(
                grid.ch_at(r, c),
                Some('|' | '│' | '┃' | '║' | ':' | '\'' | '.' | '(' | ')')
            )
    };
    let is_bot_vert_partner = |r: isize, c: isize, grid: &DiagramGrid| -> bool {
        grid.role_at(r, c).has_north()
            || matches!(
                grid.ch_at(r, c),
                Some('|' | '│' | '┃' | '║' | ':' | '.' | '\'' | '(' | ')')
            )
    };

    for r in 0..rows {
        for c in 0..cols {
            let ri = r as isize;
            let ci = c as isize;
            match grid.ch_at(ri, ci) {
                Some('.') => {
                    let right_h = is_horiz_partner(ri, ci + 1, grid);
                    let left_h = is_horiz_partner(ri, ci - 1, grid);
                    let below_v = is_top_vert_partner(ri + 1, ci, grid)
                        || grid.role_at(ri + 1, ci - 1) == CellRole::DiagSlash
                        || grid.role_at(ri + 1, ci + 1) == CellRole::DiagBackslash;
                    if right_h && below_v && !grid.is_word_at(ri, ci - 1) {
                        grid.cell_mut(r, c).role = Some(CellRole::RoundCorner(CornerKind::TopLeft));
                    } else if left_h && below_v && !grid.is_word_at(ri, ci + 1) {
                        grid.cell_mut(r, c).role =
                            Some(CellRole::RoundCorner(CornerKind::TopRight));
                    }
                }
                Some('\'') => {
                    let right_h = is_horiz_partner(ri, ci + 1, grid);
                    let left_h = is_horiz_partner(ri, ci - 1, grid);
                    let above_v = is_bot_vert_partner(ri - 1, ci, grid)
                        || grid.role_at(ri - 1, ci - 1) == CellRole::DiagBackslash
                        || grid.role_at(ri - 1, ci + 1) == CellRole::DiagSlash;
                    if right_h && above_v && !grid.is_word_at(ri, ci - 1) {
                        grid.cell_mut(r, c).role = Some(CellRole::RoundCorner(CornerKind::BotLeft));
                    } else if left_h && above_v && !grid.is_word_at(ri, ci + 1) {
                        grid.cell_mut(r, c).role =
                            Some(CellRole::RoundCorner(CornerKind::BotRight));
                    }
                }
                _ => {}
            }
        }
    }
}

fn classify_dashed_patterns(grid: &mut DiagramGrid) {
    let rows = grid.rows;
    let cols = grid.cols;

    // 1. Horizontal contiguous `...` dotted lines (when not prose ellipsis/version).
    for r in 0..rows {
        let mut c = 0usize;
        while c < cols {
            if grid.ch_at(r as isize, c as isize) != Some('.')
                || grid.role_at(r as isize, c as isize).is_structural()
            {
                c += 1;
                continue;
            }
            let c0 = c;
            while c < cols
                && grid.ch_at(r as isize, c as isize) == Some('.')
                && !grid.role_at(r as isize, c as isize).is_structural()
            {
                c += 1;
            }
            let c1 = c;
            let len = c1 - c0;
            if len < 2 {
                continue;
            }
            let ri = r as isize;
            let left_word = grid.is_word_at(ri, c0 as isize - 1);
            let right_word = grid.is_word_at(ri, c1 as isize);
            if left_word && right_word {
                continue;
            }
            let left_struct = matches!(
                grid.ch_at(ri, c0 as isize - 1),
                Some('+' | '|' | '<' | 'o' | '*' | '│' | '├' | '┤')
            ) || grid.role_at(ri, c0 as isize - 1).connects_east_to_right();
            let right_struct = matches!(
                grid.ch_at(ri, c1 as isize),
                Some('+' | '|' | '>' | 'o' | '*' | '│' | '├' | '┤')
            ) || grid.role_at(ri, c1 as isize).connects_west_to_left();

            // `Loading...` has left_word and no right_struct -> keep as text ellipsis.
            if left_word && !right_struct {
                continue;
            }
            if left_struct || right_struct || (len >= 4 && !left_word && !right_word) {
                for cc in c0..c1 {
                    grid.cell_mut(r, cc).role = Some(CellRole::DashedHoriz);
                }
            }
        }
    }

    // 2. Spaced `- - -` or `. . .` dashed patterns (minimum 2 marks separated by single spaces).
    for r in 0..rows {
        for mark in ['-', '.'] {
            let mut c = 0usize;
            while c < cols {
                let ri = r as isize;
                if grid.ch_at(ri, c as isize) != Some(mark)
                    || matches!(grid.role_at(ri, c as isize), CellRole::RoundCorner(_))
                {
                    c += 1;
                    continue;
                }
                // Follow alternating `mark, space, mark, ...`
                let mut marks = vec![c];
                let mut cur = c;
                while cur + 2 < cols
                    && grid.ch_at(ri, cur as isize + 1).is_none()
                    && grid.ch_at(ri, cur as isize + 2) == Some(mark)
                    && !matches!(grid.role_at(ri, cur as isize + 2), CellRole::RoundCorner(_))
                {
                    cur += 2;
                    marks.push(cur);
                }
                if marks.len() >= 2 {
                    let first = marks[0] as isize;
                    let last = *marks.last().unwrap_or(&0) as isize;
                    let left_word = grid.is_word_at(ri, first - 1);
                    let right_word = grid.is_word_at(ri, last + 1);
                    // Also guard against prose `"a - b - c"`: notice here `marks` only steps
                    // across empty spaces, so `"a - b - c"` has len=1 and is never matched!
                    // Check if flanked directly by word chars like `x. .y`:
                    if !(left_word || right_word) {
                        for &mc in &marks {
                            grid.cell_mut(r, mc).role = Some(CellRole::DashedHoriz);
                        }
                        for w in marks.windows(2) {
                            grid.cell_mut(r, w[0] + 1).role = Some(CellRole::DashedHoriz);
                        }
                    }
                    c = cur + 1;
                } else {
                    c += 1;
                }
            }
        }
    }
}

fn classify_junctions_and_connectors(grid: &mut DiagramGrid) {
    let rows = grid.rows;
    let cols = grid.cols;
    let mut updates: Vec<(usize, usize, CellRole)> = Vec::new();

    for r in 0..rows {
        for c in 0..cols {
            let ri = r as isize;
            let ci = c as isize;
            let Some(ch) = grid.ch_at(ri, ci) else {
                continue;
            };
            match ch {
                '+' => {
                    let n = if grid.role_at(ri - 1, ci).connects_south_to_below() {
                        ArmStyle::Light
                    } else {
                        ArmStyle::None
                    };
                    let s = if grid.role_at(ri + 1, ci).connects_north_to_above() {
                        ArmStyle::Light
                    } else {
                        ArmStyle::None
                    };
                    let w = if grid.role_at(ri, ci - 1).connects_east_to_right() {
                        ArmStyle::Light
                    } else {
                        ArmStyle::None
                    };
                    let e = if grid.role_at(ri, ci + 1).connects_west_to_left() {
                        ArmStyle::Light
                    } else {
                        ArmStyle::None
                    };
                    let ne = grid.role_at(ri - 1, ci + 1) == CellRole::DiagSlash;
                    let se = grid.role_at(ri + 1, ci + 1) == CellRole::DiagBackslash;
                    let sw = grid.role_at(ri + 1, ci - 1) == CellRole::DiagSlash;
                    let nw = grid.role_at(ri - 1, ci - 1) == CellRole::DiagBackslash;

                    let also_vert = matches!(grid.ch_at(ri - 1, ci), Some('^' | '▲' | '|'))
                        || matches!(grid.ch_at(ri + 1, ci), Some('v' | '▼' | '|'));
                    let also_horiz = matches!(grid.ch_at(ri, ci - 1), Some('<' | '◄' | '-'))
                        || matches!(grid.ch_at(ri, ci + 1), Some('>' | '►' | '-'));

                    if n.is_some()
                        || s.is_some()
                        || e.is_some()
                        || w.is_some()
                        || ne
                        || se
                        || sw
                        || nw
                        || also_vert
                        || also_horiz
                    {
                        updates.push((
                            r,
                            c,
                            CellRole::Box(BoxArms {
                                n,
                                e,
                                s,
                                w,
                                ne,
                                se,
                                sw,
                                nw,
                                rounded: false,
                            }),
                        ));
                    }
                }
                '>' => {
                    let left_r = grid.role_at(ri, ci - 1);
                    let right_r = grid.role_at(ri, ci + 1);
                    let spaced_dashed = left_r == CellRole::Empty
                        && grid.role_at(ri, ci - 2) == CellRole::DashedHoriz;
                    let incoming = left_r.connects_east_to_right()
                        || spaced_dashed
                        || matches!(left_r, CellRole::DiagSlash | CellRole::DiagBackslash)
                        || matches!(left_r, CellRole::Arrow(ArrowDir::Right, _))
                        || (matches!(right_r, CellRole::Box(a) if a.n.is_some() || a.s.is_some())
                            && matches!(grid.ch_at(ri, ci - 1), Some('-' | '─' | '=' | '═' | '.')));
                    if incoming {
                        if spaced_dashed && ci >= 1 {
                            updates.push((r, c - 1, CellRole::DashedHoriz));
                        }
                        updates.push((r, c, CellRole::Arrow(ArrowDir::Right, ArrowStyle::Filled)));
                    }
                }
                '<' => {
                    let right_r = grid.role_at(ri, ci + 1);
                    let left_r = grid.role_at(ri, ci - 1);
                    let spaced_dashed = right_r == CellRole::Empty
                        && grid.role_at(ri, ci + 2) == CellRole::DashedHoriz;
                    let incoming = right_r.connects_west_to_left()
                        || spaced_dashed
                        || matches!(right_r, CellRole::DiagSlash | CellRole::DiagBackslash)
                        || matches!(right_r, CellRole::Arrow(ArrowDir::Left, _))
                        || (matches!(left_r, CellRole::Box(a) if a.n.is_some() || a.s.is_some())
                            && matches!(grid.ch_at(ri, ci + 1), Some('-' | '─' | '=' | '═' | '.')));
                    if incoming {
                        if spaced_dashed {
                            updates.push((r, c + 1, CellRole::DashedHoriz));
                        }
                        updates.push((r, c, CellRole::Arrow(ArrowDir::Left, ArrowStyle::Filled)));
                    }
                }
                '^' => {
                    if !grid.is_word_at(ri, ci - 1) && !grid.is_word_at(ri, ci + 1) {
                        let below = grid.role_at(ri + 1, ci);
                        let above = grid.role_at(ri - 1, ci);
                        let diag_below = grid.role_at(ri + 1, ci - 1) == CellRole::DiagSlash
                            || grid.role_at(ri + 1, ci + 1) == CellRole::DiagBackslash;
                        let points_up_to_wall = grid.ch_at(ri, ci - 1).is_none()
                            && grid.ch_at(ri, ci + 1).is_none()
                            && (matches!(above, CellRole::Box(a) if a.w.is_some() || a.e.is_some())
                                || matches!(above, CellRole::DoubleHoriz | CellRole::BottomLine));
                        if below.connects_north_to_above() || diag_below || points_up_to_wall {
                            updates.push((r, c, CellRole::Arrow(ArrowDir::Up, ArrowStyle::Filled)));
                        }
                    }
                }
                'v' | 'V' => {
                    // Never hijack `'v'` inside words like `server` or `v1.0` or `(v)`.
                    let left_clear = !grid.is_word_at(ri, ci - 1)
                        && !matches!(grid.ch_at(ri, ci - 1), Some('(' | '[' | '"'));
                    let right_clear = !grid.is_word_at(ri, ci + 1)
                        && !matches!(grid.ch_at(ri, ci + 1), Some(')' | ']' | '"' | '.'));
                    if left_clear && right_clear {
                        let above = grid.role_at(ri - 1, ci);
                        let diag_above = grid.role_at(ri - 1, ci - 1) == CellRole::DiagBackslash
                            || grid.role_at(ri - 1, ci + 1) == CellRole::DiagSlash;
                        if above.connects_south_to_below() || diag_above {
                            updates.push((
                                r,
                                c,
                                CellRole::Arrow(ArrowDir::Down, ArrowStyle::Filled),
                            ));
                        }
                    }
                }
                ':' => {
                    let left_clear = !is_code_punct_or_word(grid.ch_at(ri, ci - 1).unwrap_or(' '))
                        && grid.ch_at(ri, ci - 1) != Some(':');
                    let right_clear = !is_code_punct_or_word(grid.ch_at(ri, ci + 1).unwrap_or(' '))
                        && grid.ch_at(ri, ci + 1) != Some(':');
                    if left_clear && right_clear {
                        let above_v = grid.role_at(ri - 1, ci).connects_south_to_below()
                            || grid.ch_at(ri - 1, ci) == Some(':');
                        let below_v = grid.role_at(ri + 1, ci).connects_north_to_above()
                            || grid.ch_at(ri + 1, ci) == Some(':');
                        if above_v || below_v {
                            updates.push((r, c, CellRole::DashedVert));
                        }
                    }
                }
                'o' => {
                    if !grid.is_word_at(ri, ci - 1) && !grid.is_word_at(ri, ci + 1) {
                        let connected = grid.role_at(ri, ci - 1).connects_east_to_right()
                            || grid.role_at(ri, ci + 1).connects_west_to_left()
                            || grid.role_at(ri - 1, ci).connects_south_to_below()
                            || grid.role_at(ri + 1, ci).connects_north_to_above()
                            || grid.role_at(ri - 1, ci + 1) == CellRole::DiagSlash
                            || grid.role_at(ri + 1, ci - 1) == CellRole::DiagSlash
                            || grid.role_at(ri - 1, ci - 1) == CellRole::DiagBackslash
                            || grid.role_at(ri + 1, ci + 1) == CellRole::DiagBackslash;
                        if connected {
                            updates.push((r, c, CellRole::Marker(MarkerKind::HollowCircle)));
                        }
                    }
                }
                '*' | '•' => {
                    if !grid.is_word_at(ri, ci - 1) && !grid.is_word_at(ri, ci + 1) {
                        let connected = grid.role_at(ri, ci - 1).connects_east_to_right()
                            || grid.role_at(ri, ci + 1).connects_west_to_left()
                            || grid.role_at(ri - 1, ci).connects_south_to_below()
                            || grid.role_at(ri + 1, ci).connects_north_to_above()
                            || grid.role_at(ri - 1, ci + 1) == CellRole::DiagSlash
                            || grid.role_at(ri + 1, ci - 1) == CellRole::DiagSlash
                            || grid.role_at(ri - 1, ci - 1) == CellRole::DiagBackslash
                            || grid.role_at(ri + 1, ci + 1) == CellRole::DiagBackslash;
                        if connected {
                            let kind = if ch == '•' {
                                MarkerKind::SmallBullet
                            } else {
                                MarkerKind::SolidCircle
                            };
                            updates.push((r, c, CellRole::Marker(kind)));
                        }
                    }
                }
                'X' | 'x' => {
                    if !grid.is_word_at(ri, ci - 1) && !grid.is_word_at(ri, ci + 1) {
                        let diag_neighbors = (grid.role_at(ri - 1, ci - 1)
                            == CellRole::DiagBackslash
                            || grid.role_at(ri + 1, ci + 1) == CellRole::DiagBackslash)
                            && (grid.role_at(ri - 1, ci + 1) == CellRole::DiagSlash
                                || grid.role_at(ri + 1, ci - 1) == CellRole::DiagSlash);
                        if diag_neighbors {
                            updates.push((r, c, CellRole::DiagCross));
                        }
                    }
                }
                '(' | ')' => {
                    let horiz_bridge = grid.role_at(ri, ci - 1).connects_east_to_right()
                        && grid.role_at(ri, ci + 1).connects_west_to_left()
                        && (grid.role_at(ri - 1, ci).connects_south_to_below()
                            || grid.role_at(ri + 1, ci).connects_north_to_above());
                    if horiz_bridge {
                        updates.push((r, c, CellRole::Bridge));
                    } else if ch == '(' {
                        let top_arc = matches!(
                            grid.role_at(ri - 1, ci),
                            CellRole::RoundCorner(CornerKind::TopLeft)
                                | CellRole::SideArc(SideArcKind::Left)
                        ) || grid.role_at(ri - 1, ci + 1) == CellRole::DiagSlash;
                        let bot_arc = matches!(
                            grid.role_at(ri + 1, ci),
                            CellRole::RoundCorner(CornerKind::BotLeft)
                                | CellRole::SideArc(SideArcKind::Left)
                        ) || grid.role_at(ri + 1, ci + 1) == CellRole::DiagBackslash;
                        if top_arc && bot_arc {
                            updates.push((r, c, CellRole::SideArc(SideArcKind::Left)));
                        }
                    } else {
                        let top_arc = matches!(
                            grid.role_at(ri - 1, ci),
                            CellRole::RoundCorner(CornerKind::TopRight)
                                | CellRole::SideArc(SideArcKind::Right)
                        ) || grid.role_at(ri - 1, ci - 1) == CellRole::DiagBackslash;
                        let bot_arc = matches!(
                            grid.role_at(ri + 1, ci),
                            CellRole::RoundCorner(CornerKind::BotRight)
                                | CellRole::SideArc(SideArcKind::Right)
                        ) || grid.role_at(ri + 1, ci - 1) == CellRole::DiagSlash;
                        if top_arc && bot_arc {
                            updates.push((r, c, CellRole::SideArc(SideArcKind::Right)));
                        }
                    }
                }
                _ => {}
            }
        }
    }

    for (r, c, role) in updates {
        grid.cell_mut(r, c).role = Some(role);
    }

    // Re-attach single `-` or `.` adjacent to newly promoted `+`, `o`, `*`, `>`, `<`.
    for r in 0..rows {
        for c in 0..cols {
            let ri = r as isize;
            let ci = c as isize;
            if grid.ch_at(ri, ci) == Some('-') && grid.role_at(ri, ci) == CellRole::Text {
                let lw = grid.is_word_at(ri, ci - 1);
                let rw = grid.is_word_at(ri, ci + 1);
                if !(lw && rw) {
                    let la = !lw && grid.role_at(ri, ci - 1).connects_east_to_right();
                    let ra = !rw && grid.role_at(ri, ci + 1).connects_west_to_left();
                    let arrow_right = !lw && matches!(grid.ch_at(ri, ci + 1), Some('>'));
                    let arrow_left = !rw && matches!(grid.ch_at(ri, ci - 1), Some('<'));
                    if la || ra || arrow_right || arrow_left {
                        grid.cell_mut(r, c).role = Some(CellRole::Box(BoxArms {
                            e: ArmStyle::Light,
                            w: ArmStyle::Light,
                            ..Default::default()
                        }));
                    }
                }
            }
        }
    }
}

fn cleanup_orphan_marks(grid: &mut DiagramGrid) {
    let rows = grid.rows;
    let cols = grid.cols;
    for r in 0..rows {
        for c in 0..cols {
            let ri = r as isize;
            let ci = c as isize;
            if let CellRole::RoundCorner(corner) = grid.role_at(ri, ci) {
                let valid = match corner {
                    CornerKind::TopLeft => {
                        grid.role_at(ri, ci + 1).has_west()
                            && (grid.role_at(ri + 1, ci).has_north()
                                || grid.role_at(ri + 1, ci - 1) == CellRole::DiagSlash)
                    }
                    CornerKind::TopRight => {
                        grid.role_at(ri, ci - 1).has_east()
                            && (grid.role_at(ri + 1, ci).has_north()
                                || grid.role_at(ri + 1, ci + 1) == CellRole::DiagBackslash)
                    }
                    CornerKind::BotLeft => {
                        grid.role_at(ri, ci + 1).has_west()
                            && (grid.role_at(ri - 1, ci).has_south()
                                || grid.role_at(ri - 1, ci - 1) == CellRole::DiagBackslash)
                    }
                    CornerKind::BotRight => {
                        grid.role_at(ri, ci - 1).has_east()
                            && (grid.role_at(ri - 1, ci).has_south()
                                || grid.role_at(ri - 1, ci + 1) == CellRole::DiagSlash)
                    }
                };
                if !valid && matches!(grid.ch_at(ri, ci), Some('.' | '\'')) {
                    grid.cell_mut(r, c).role = Some(CellRole::Text);
                }
            }
        }
    }
}
