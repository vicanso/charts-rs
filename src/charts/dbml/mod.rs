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

//! Pure-Rust DBML (Database Markup Language) parser and ER SVG renderer.

mod lower;
mod parser;

use super::base::{ChartBase, DiagramState};
use super::diagram_frontend::impl_diagram_chart;
use super::diagram_lang::DiagramLanguage;

/// A DBML (Database Markup Language) entity-relationship diagram rendered into
/// pure SVG via the shared ER diagram engine.
///
/// Supports `Project`, `Table` (with `as` aliases, `headercolor`, column types,
/// constraints such as `pk` / `primary key` / `not null` / `null` / `unique` /
/// `increment` / `default` / `note` / inline `ref:`, and `indexes` blocks),
/// standalone `Ref` relationships (including composite keys and referential
/// actions), `Enum`, `TableGroup`, and `Note` blocks.
///
/// By default (`width == 0.0` and `height == 0.0`), the SVG canvas auto-sizes
/// cleanly to fit the laid-out ER diagram; setting `width` and/or `height`
/// scales the diagram proportionally via `viewBox`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DbmlChart {
    /// Shared chart options (`margin`, `font_family`, `title`, `sub_title`,
    /// `background_color`, `compact`, `sketch`, `texts`); exposed directly via
    /// `Deref`.
    pub base: ChartBase,
    /// DBML diagram source text.
    pub source: String,
    /// Whether safe hyperlink wrappers are permitted on rendered nodes.
    /// Defaults to `false` for untrusted input safety.
    pub allow_links: bool,
    state: DiagramState,
}

impl_diagram_chart!(
    DbmlChart,
    DiagramLanguage::Dbml,
    "dbml",
    dbml_to_svg,
    dbml_to_svg_with_theme,
    validate = /// Validates a DBML diagram without needing the full SVG string.
    ///
    /// Rejects empty diagrams, unsupported DBML constructs, or malformed syntax
    /// with line-numbered [`Error::Diagram`](crate::Error::Diagram) diagnostics (`language: "dbml"`).
    dbml_validate,
    lower = lower::lower_dbml,
    render = super::diagram::er::render,
);
