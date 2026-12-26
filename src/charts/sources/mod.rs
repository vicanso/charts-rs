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

//! Deterministic source-format transpilers (R-24 P0 + R-29 P1).
//!
//! Converts structured software-engineering artifacts (SQL DDL, Markdown
//! outlines, JSON, OpenAPI JSON, JSON Schema, GraphQL SDL, Protobuf,
//! `cargo metadata`, `go mod graph`, and npm `package-lock.json`) into
//! [`DiagramLanguage`] source text (Mermaid or Graphviz DOT). Transpilers
//! never emit SVG directly; `convert_source` and `convert_source_with_limits`
//! work with the `sources` feature alone, whereas `convert_and_render_source`
//! and `convert_and_render_source_with_limits` also require the target diagram
//! language feature (`mermaid` or `dot`, failing with `code: "feature_disabled"`
//! when omitted).

mod cargo_metadata;
mod common;
mod go_mod_graph;
mod graphql_sdl;
mod json_mindmap;
mod json_schema;
mod markdown_outline;
mod openapi;
mod package_lock;
mod protobuf;
mod schema_model;
mod sql_ddl;

use crate::{DiagramLanguage, Result};

/// Supported structured source formats that transpile deterministically to a
/// [`DiagramLanguage`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
#[cfg_attr(docsrs, doc(cfg(feature = "sources")))]
pub enum SourceFormat {
    /// SQL DDL (`CREATE TABLE`, `ALTER TABLE ... FOREIGN KEY`) -> Mermaid `erDiagram`.
    SqlDdl,
    /// Markdown heading & list outline -> Mermaid `mindmap`.
    MarkdownOutline,
    /// Arbitrary JSON value tree -> Mermaid `mindmap`.
    Json,
    /// OpenAPI 3.x / Swagger 2.0 JSON schemas -> Mermaid `classDiagram`.
    OpenApi,
    /// JSON Schema (`$defs` / `definitions` / `properties`) -> Mermaid `classDiagram`.
    JsonSchema,
    /// GraphQL Schema Definition Language (`type`, `interface`, `input`, `enum`, `union`) -> Mermaid `classDiagram`.
    GraphqlSdl,
    /// Protocol Buffers (`proto2` / `proto3`) `.proto` schema -> Mermaid `classDiagram`.
    Protobuf,
    /// `cargo metadata --format-version 1` JSON -> Graphviz DOT `digraph`.
    CargoMetadata,
    /// `go mod graph` dependency edges -> Graphviz DOT `digraph`.
    GoModGraph,
    /// npm `package-lock.json` (v1/v2/v3) dependency tree -> Graphviz DOT `digraph`.
    PackageLock,
}

impl SourceFormat {
    /// Returns the canonical snake_case slug for this source format.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::SqlDdl => "sql_ddl",
            Self::MarkdownOutline => "markdown_outline",
            Self::Json => "json",
            Self::OpenApi => "open_api",
            Self::JsonSchema => "json_schema",
            Self::GraphqlSdl => "graphql_sdl",
            Self::Protobuf => "protobuf",
            Self::CargoMetadata => "cargo_metadata",
            Self::GoModGraph => "go_mod_graph",
            Self::PackageLock => "package_lock",
        }
    }

    /// Parses a source format slug or common alias (case-insensitive).
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "sql_ddl" | "sql-ddl" | "sql" | "ddl" => Some(Self::SqlDdl),
            "markdown_outline" | "markdown-outline" | "markdown" | "md" => {
                Some(Self::MarkdownOutline)
            }
            "json" => Some(Self::Json),
            "open_api" | "open-api" | "openapi" | "swagger" => Some(Self::OpenApi),
            "json_schema" | "json-schema" | "jsonschema" => Some(Self::JsonSchema),
            "graphql_sdl" | "graphql-sdl" | "graphql" | "gql" => Some(Self::GraphqlSdl),
            "protobuf" | "proto" | "proto3" | "proto2" => Some(Self::Protobuf),
            "cargo_metadata" | "cargo-metadata" | "cargo" => Some(Self::CargoMetadata),
            "go_mod_graph" | "go-mod-graph" | "go_mod" | "gomod" => Some(Self::GoModGraph),
            "package_lock" | "package-lock" | "package_lock_json" | "npm_lock" => {
                Some(Self::PackageLock)
            }
            _ => None,
        }
    }

    /// Returns the target [`DiagramLanguage`] emitted by this transpiler.
    pub fn target_language(&self) -> DiagramLanguage {
        match self {
            Self::SqlDdl
            | Self::MarkdownOutline
            | Self::Json
            | Self::OpenApi
            | Self::JsonSchema
            | Self::GraphqlSdl
            | Self::Protobuf => DiagramLanguage::Mermaid,
            Self::CargoMetadata | Self::GoModGraph | Self::PackageLock => DiagramLanguage::Dot,
        }
    }
}

/// Output produced by [`convert_source`]: target diagram language and source text.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[non_exhaustive]
#[cfg_attr(docsrs, doc(cfg(feature = "sources")))]
pub struct ConvertedDiagram {
    /// Target diagram language of [`Self::source`].
    pub language: DiagramLanguage,
    /// Validated diagram source text in [`Self::language`] (never SVG).
    pub source: String,
}

/// Machine-readable metadata describing one supported [`SourceFormat`].
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[non_exhaustive]
#[cfg_attr(docsrs, doc(cfg(feature = "sources")))]
pub struct SourceFormatInfo {
    /// Enum variant identifying the source format.
    pub format: SourceFormat,
    /// Canonical snake_case slug matching [`SourceFormat::as_str`].
    pub slug: &'static str,
    /// Target diagram language emitted when transpiling this format.
    pub target_language: DiagramLanguage,
    /// Concise human/LLM-facing description of accepted input and output.
    pub description: &'static str,
    /// Minimal valid input accepted by [`convert_source`].
    pub minimal_example: &'static str,
}

/// Lists all supported [`SourceFormat`]s with descriptions, target languages,
/// and minimal valid examples.
#[cfg_attr(docsrs, doc(cfg(feature = "sources")))]
pub fn list_source_formats() -> Vec<SourceFormatInfo> {
    vec![
        SourceFormatInfo {
            format: SourceFormat::SqlDdl,
            slug: SourceFormat::SqlDdl.as_str(),
            target_language: SourceFormat::SqlDdl.target_language(),
            description: "SQL DDL (PostgreSQL/MySQL/SQLite CREATE TABLE, columns, PK/UK/FK constraints, ALTER TABLE FOREIGN KEY) -> Mermaid erDiagram",
            minimal_example: "CREATE TABLE users (id INT PRIMARY KEY, email VARCHAR(255) NOT NULL UNIQUE);\nCREATE TABLE orders (id INT PRIMARY KEY, user_id INT NOT NULL REFERENCES users(id));",
        },
        SourceFormatInfo {
            format: SourceFormat::MarkdownOutline,
            slug: SourceFormat::MarkdownOutline.as_str(),
            target_language: SourceFormat::MarkdownOutline.target_language(),
            description: "Markdown headings (#..######) and nested list items (-, *, 1.) -> Mermaid mindmap",
            minimal_example: "# Architecture\n## Frontend\n- Web\n## Backend\n- API",
        },
        SourceFormatInfo {
            format: SourceFormat::Json,
            slug: SourceFormat::Json.as_str(),
            target_language: SourceFormat::Json.target_language(),
            description: "Any valid JSON value rendered as a depth/node-capped hierarchy -> Mermaid mindmap",
            minimal_example: r#"{"service": "billing", "ports": [8080, 8443], "tls": true}"#,
        },
        SourceFormatInfo {
            format: SourceFormat::OpenApi,
            slug: SourceFormat::OpenApi.as_str(),
            target_language: SourceFormat::OpenApi.target_language(),
            description: "OpenAPI 3.x (components.schemas) or Swagger 2.0 (definitions) JSON -> Mermaid classDiagram (YAML is rejected with yaml_unsupported)",
            minimal_example: r##"{"openapi":"3.0.3","components":{"schemas":{"User":{"type":"object","required":["id"],"properties":{"id":{"type":"string"},"address":{"$ref":"#/components/schemas/Address"}}},"Address":{"type":"object","properties":{"city":{"type":"string"}}}}}}"##,
        },
        SourceFormatInfo {
            format: SourceFormat::JsonSchema,
            slug: SourceFormat::JsonSchema.as_str(),
            target_language: SourceFormat::JsonSchema.target_language(),
            description: "JSON Schema root object plus $defs / definitions, required markers, and $ref edges -> Mermaid classDiagram",
            minimal_example: r##"{"title":"Order","type":"object","required":["id"],"properties":{"id":{"type":"string"},"customer":{"$ref":"#/$defs/Customer"}},"$defs":{"Customer":{"type":"object","properties":{"name":{"type":"string"}}}}}"##,
        },
        SourceFormatInfo {
            format: SourceFormat::GraphqlSdl,
            slug: SourceFormat::GraphqlSdl.as_str(),
            target_language: SourceFormat::GraphqlSdl.target_language(),
            description: "GraphQL SDL (type, interface, input, enum, union, fields/args, implements, and references) -> Mermaid classDiagram",
            minimal_example: "interface Node { id: ID! }\ntype User implements Node { id: ID!, name: String! }\ntype Query { user(id: ID!): User }",
        },
        SourceFormatInfo {
            format: SourceFormat::Protobuf,
            slug: SourceFormat::Protobuf.as_str(),
            target_language: SourceFormat::Protobuf.target_language(),
            description: "Protobuf (proto2/proto3 message, nested message/enum, oneof, map<K,V>, repeated, service/rpc) -> Mermaid classDiagram",
            minimal_example: "syntax = \"proto3\";\nmessage User { string id = 1; Role role = 2; enum Role { USER = 0; ADMIN = 1; } }\nservice UserService { rpc GetUser(User) returns (User); }",
        },
        SourceFormatInfo {
            format: SourceFormat::CargoMetadata,
            slug: SourceFormat::CargoMetadata.as_str(),
            target_language: SourceFormat::CargoMetadata.target_language(),
            description: "Cargo metadata JSON (`cargo metadata --format-version 1`) highlighting workspace crates -> Graphviz DOT digraph",
            minimal_example: r#"{"packages":[{"name":"app","version":"0.1.0","id":"app#0.1.0"},{"name":"serde","version":"1.0.0","id":"serde#1.0.0"}],"workspace_members":["app#0.1.0"],"resolve":{"nodes":[{"id":"app#0.1.0","dependencies":["serde#1.0.0"]}]}}"#,
        },
        SourceFormatInfo {
            format: SourceFormat::GoModGraph,
            slug: SourceFormat::GoModGraph.as_str(),
            target_language: SourceFormat::GoModGraph.target_language(),
            description: "Go module dependency lines (`go mod graph`: `<module[@ver]> <dep@ver>`) -> deduplicated Graphviz DOT digraph",
            minimal_example: "example.com/app github.com/gin-gonic/gin@v1.9.1\ngithub.com/gin-gonic/gin@v1.9.1 golang.org/x/net@v0.21.0",
        },
        SourceFormatInfo {
            format: SourceFormat::PackageLock,
            slug: SourceFormat::PackageLock.as_str(),
            target_language: SourceFormat::PackageLock.target_language(),
            description: "npm package-lock.json (v1 dependencies and v2/v3 packages tree) -> Graphviz DOT digraph",
            minimal_example: r#"{"name":"web","version":"1.0.0","lockfileVersion":3,"packages":{"":{"name":"web","version":"1.0.0","dependencies":{"chalk":"^5.3.0"}},"node_modules/chalk":{"version":"5.3.0"}}}"#,
        },
    ]
}

/// Deterministically transpiles structured `input` from `format` into target
/// diagram language source text (never directly into SVG).
#[cfg_attr(docsrs, doc(cfg(feature = "sources")))]
pub fn convert_source(format: SourceFormat, input: &str) -> Result<ConvertedDiagram> {
    if !crate::charts::limits::is_active()
        && let Some(lim) = crate::charts::env::active_default_limits()
    {
        return convert_source_with_limits(format, input, &lim);
    }
    let source = match format {
        SourceFormat::SqlDdl => sql_ddl::transpile(input)?,
        SourceFormat::MarkdownOutline => markdown_outline::transpile(input)?,
        SourceFormat::Json => json_mindmap::transpile(input)?,
        SourceFormat::OpenApi => openapi::transpile(input)?,
        SourceFormat::JsonSchema => json_schema::transpile(input)?,
        SourceFormat::GraphqlSdl => graphql_sdl::transpile(input)?,
        SourceFormat::Protobuf => protobuf::transpile(input)?,
        SourceFormat::CargoMetadata => cargo_metadata::transpile(input)?,
        SourceFormat::GoModGraph => go_mod_graph::transpile(input)?,
        SourceFormat::PackageLock => package_lock::transpile(input)?,
    };
    Ok(ConvertedDiagram {
        language: format.target_language(),
        source,
    })
}

fn check_source_input_bytes(
    format: SourceFormat,
    input: &str,
    limits: &crate::RenderLimits,
) -> Result<()> {
    let is_json_format = matches!(
        format,
        SourceFormat::Json
            | SourceFormat::OpenApi
            | SourceFormat::JsonSchema
            | SourceFormat::CargoMetadata
            | SourceFormat::PackageLock
    );
    if is_json_format {
        if input.len() > limits.max_json_bytes {
            return Err(common::diagram_err_tagged(
                format,
                None,
                crate::charts::error_codes::ErrorCode::LimitExceeded,
                crate::charts::error_codes::FeatureTag::LimitMaxJsonBytes,
                format!(
                    "{} input ({} bytes) exceeds max_json_bytes ({})",
                    format.as_str(),
                    input.len(),
                    limits.max_json_bytes
                ),
                format!(
                    "reduce input size to <= {} bytes or increase `RenderLimits::max_json_bytes`",
                    limits.max_json_bytes
                ),
            ));
        }
    } else if input.len() > limits.max_diagram_source {
        return Err(common::diagram_err_tagged(
            format,
            None,
            crate::charts::error_codes::ErrorCode::LimitExceeded,
            crate::charts::error_codes::FeatureTag::LimitMaxSourceBytes,
            format!(
                "{} source ({} bytes) exceeds max_diagram_source ({})",
                format.as_str(),
                input.len(),
                limits.max_diagram_source
            ),
            format!(
                "reduce input size to <= {} bytes or increase `RenderLimits::max_diagram_source`",
                limits.max_diagram_source
            ),
        ));
    }
    Ok(())
}

/// Deterministically transpiles structured `input` from `format` into target
/// diagram language source text while enforcing [`RenderLimits`](crate::RenderLimits).
#[cfg_attr(docsrs, doc(cfg(feature = "sources")))]
pub fn convert_source_with_limits(
    format: SourceFormat,
    input: &str,
    limits: &crate::RenderLimits,
) -> Result<ConvertedDiagram> {
    check_source_input_bytes(format, input, limits)?;
    let _guard = crate::charts::limits::LimitsGuard::enter_independent(limits);
    convert_source(format, input)
}

/// Deterministically transpiles structured `input` from `format` into target
/// diagram source text via [`convert_source`], then renders it into a pure SVG
/// string via [`crate::render_diagram`].
///
/// Returns both the [`ConvertedDiagram`] (language + generated diagram source)
/// and the rendered SVG string. Fails cleanly with `code: "feature_disabled"`
/// when the target diagram language feature (`mermaid` or `dot`) is disabled.
#[cfg_attr(docsrs, doc(cfg(feature = "sources")))]
pub fn convert_and_render_source(
    format: SourceFormat,
    input: &str,
    options: &crate::DiagramRenderOptions,
) -> Result<(ConvertedDiagram, String)> {
    if !crate::charts::limits::is_active()
        && let Some(lim) = crate::charts::env::active_default_limits()
    {
        return convert_and_render_source_with_limits(format, input, options, &lim);
    }
    let converted = convert_source(format, input)?;
    let svg = crate::render_diagram(converted.language, &converted.source, options)?;
    Ok((converted, svg))
}

/// Like [`convert_and_render_source`], enforcing [`RenderLimits`](crate::RenderLimits)
/// across both transpilation and diagram rendering without double-counting
/// nodes or edges across the two stages.
#[cfg_attr(docsrs, doc(cfg(feature = "sources")))]
pub fn convert_and_render_source_with_limits(
    format: SourceFormat,
    input: &str,
    options: &crate::DiagramRenderOptions,
    limits: &crate::RenderLimits,
) -> Result<(ConvertedDiagram, String)> {
    check_source_input_bytes(format, input, limits)?;
    let _guard = crate::charts::limits::LimitsGuard::enter_independent(limits);
    let converted = crate::charts::limits::with_measurement_pass(|| convert_source(format, input))?;
    let svg = crate::charts::diagram_lang::render_diagram_inner(
        converted.language,
        &converted.source,
        options,
        Some(limits),
        false,
    )?;
    Ok((converted, svg))
}
