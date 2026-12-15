#![cfg(feature = "sources")]

use charts_rs::{
    ConvertedDiagram, DiagramLanguage, Error, SourceFormat, convert_and_render_source,
    convert_source, list_source_formats,
};

struct Fixture {
    name: &'static str,
    format: SourceFormat,
    input: &'static str,
    expected_snippets: &'static [&'static str],
}

struct NegativeFixture {
    name: &'static str,
    format: SourceFormat,
    input: &'static str,
    expected_code: Option<&'static str>,
}

fn positive_fixtures() -> Vec<Fixture> {
    vec![
        // ==================== 1. SQL DDL (7 fixtures) ====================
        Fixture {
            name: "sql_pg_ecommerce",
            format: SourceFormat::SqlDdl,
            input: r#"
                -- PostgreSQL e-commerce schema
                CREATE TABLE IF NOT EXISTS public.users (
                    id BIGSERIAL PRIMARY KEY,
                    email VARCHAR(255) NOT NULL UNIQUE,
                    created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW()
                );
                CREATE TABLE public.orders (
                    id BIGSERIAL PRIMARY KEY,
                    user_id BIGINT NOT NULL REFERENCES public.users(id) ON DELETE CASCADE,
                    total NUMERIC(12, 2) NOT NULL,
                    status VARCHAR(32) NOT NULL
                );
            "#,
            expected_snippets: &[
                "erDiagram",
                "public_users",
                "public_orders",
                "PK",
                "FK",
                "||--o{",
            ],
        },
        Fixture {
            name: "sql_mysql_dump",
            format: SourceFormat::SqlDdl,
            input: r#"
                # MySQL schema dump
                DROP TABLE IF EXISTS `products`;
                CREATE TABLE `categories` (
                    `id` INT UNSIGNED NOT NULL AUTO_INCREMENT,
                    `slug` VARCHAR(100) NOT NULL,
                    PRIMARY KEY (`id`),
                    UNIQUE KEY `uq_cat_slug` (`slug`)
                ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
                CREATE TABLE `products` (
                    `id` INT UNSIGNED NOT NULL AUTO_INCREMENT,
                    `category_id` INT UNSIGNED DEFAULT NULL,
                    `price` DECIMAL(10, 2) NOT NULL COMMENT 'unit price in USD',
                    PRIMARY KEY (`id`),
                    KEY `idx_cat` (`category_id`),
                    CONSTRAINT `fk_prod_cat` FOREIGN KEY (`category_id`) REFERENCES `categories` (`id`)
                ) ENGINE=InnoDB;
            "#,
            expected_snippets: &[
                "erDiagram",
                "categories",
                "products",
                "DECIMAL(10,2)",
                "|o--o{",
            ],
        },
        Fixture {
            name: "sql_sqlite_notes",
            format: SourceFormat::SqlDdl,
            input: r#"
                PRAGMA foreign_keys = ON;
                /* SQLite schema */
                CREATE TABLE workspaces (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    name TEXT NOT NULL UNIQUE
                ) STRICT;
                CREATE TABLE documents (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    workspace_id INTEGER NOT NULL,
                    body TEXT,
                    FOREIGN KEY (workspace_id) REFERENCES workspaces(id) ON DELETE CASCADE
                );
            "#,
            expected_snippets: &["erDiagram", "workspaces", "documents", "workspace_id"],
        },
        Fixture {
            name: "sql_alter_table_fk",
            format: SourceFormat::SqlDdl,
            input: r#"
                CREATE TABLE teams (id UUID PRIMARY KEY, name TEXT NOT NULL);
                CREATE TABLE members (id UUID PRIMARY KEY, team_id UUID, badge_no INT UNIQUE);
                ALTER TABLE ONLY members
                    ADD CONSTRAINT fk_members_team FOREIGN KEY (team_id) REFERENCES teams(id);
            "#,
            expected_snippets: &["erDiagram", "teams", "members", "team_id", "FK"],
        },
        Fixture {
            name: "sql_composite_pk_and_one_to_one",
            format: SourceFormat::SqlDdl,
            input: r#"
                CREATE TABLE accounts (id INT PRIMARY KEY, username VARCHAR(64) NOT NULL);
                CREATE TABLE profiles (
                    account_id INT PRIMARY KEY REFERENCES accounts(id),
                    bio TEXT
                );
                CREATE TABLE roles (id INT PRIMARY KEY, name TEXT NOT NULL);
                CREATE TABLE account_roles (
                    account_id INT NOT NULL REFERENCES accounts(id),
                    role_id INT NOT NULL REFERENCES roles(id),
                    PRIMARY KEY (account_id, role_id)
                );
            "#,
            expected_snippets: &["erDiagram", "accounts ||--o| profiles", "account_roles"],
        },
        Fixture {
            name: "sql_self_ref_and_multi_fk",
            format: SourceFormat::SqlDdl,
            input: r#"
                CREATE TABLE employees (
                    id INT PRIMARY KEY,
                    manager_id INT REFERENCES employees(id),
                    name VARCHAR(80) NOT NULL
                );
                CREATE TABLE airports (code CHAR(3) PRIMARY KEY, city VARCHAR(80));
                CREATE TABLE flights (
                    id INT PRIMARY KEY,
                    origin_code CHAR(3) NOT NULL REFERENCES airports(code),
                    dest_code CHAR(3) NOT NULL REFERENCES airports(code)
                );
            "#,
            expected_snippets: &["employees |o--o{ employees", "origin_code", "dest_code"],
        },
        Fixture {
            name: "sql_special_types_and_empty_table",
            format: SourceFormat::SqlDdl,
            input: r#"
                CREATE TABLE "audit-events" (
                    id SERIAL PRIMARY KEY,
                    latency DOUBLE PRECISION NOT NULL,
                    state ENUM('in progress', 'done') NOT NULL,
                    label CHARACTER VARYING(64) DEFAULT 'ok'
                );
                CREATE TABLE marker ();
            "#,
            expected_snippets: &[
                "erDiagram",
                "audit_events",
                "DOUBLE_PRECISION",
                "ENUM('in_progress','done')",
                "marker",
            ],
        },
        // ==================== 2. Markdown Outline (6 fixtures) ====================
        Fixture {
            name: "md_single_h1_architecture",
            format: SourceFormat::MarkdownOutline,
            input: r#"
# Platform Architecture
## Ingestion
- Kafka Consumers
  - Dead-letter Queue
  - Schema Registry
## Storage
- PostgreSQL
- ClickHouse
            "#,
            expected_snippets: &[
                "mindmap",
                "root[\"Platform Architecture\"]",
                "Kafka Consumers",
            ],
        },
        Fixture {
            name: "md_multiple_h1_sections",
            format: SourceFormat::MarkdownOutline,
            input: r#"
# Phase 1: Discovery
- User Interviews
# Phase 2: Delivery
- Sprint Planning
- Production Rollout
            "#,
            expected_snippets: &[
                "mindmap",
                "root[\"Outline\"]",
                "Phase 1: Discovery",
                "Phase 2: Delivery",
            ],
        },
        Fixture {
            name: "md_lists_only_ordered_and_tasks",
            format: SourceFormat::MarkdownOutline,
            input: r#"
1. Setup repository
   - Initialize Cargo workspace
   * Configure CI workflows
2. Implement parser
   1) Lexer
   2) AST builder
- [x] Verify snapshots
            "#,
            expected_snippets: &[
                "mindmap",
                "Setup repository",
                "Lexer",
                "[x] Verify snapshots",
            ],
        },
        Fixture {
            name: "md_frontmatter_and_fenced_code_ignored",
            format: SourceFormat::MarkdownOutline,
            input: r#"---
title: Release Checklist
---
## Build
```bash
# this comment inside code block must be ignored
cargo build --release
```
- Binary artifacts
## Verify
- Run integration tests
            "#,
            expected_snippets: &["mindmap", "root[\"Release Checklist\"]", "Binary artifacts"],
        },
        Fixture {
            name: "md_special_mermaid_tokens",
            format: SourceFormat::MarkdownOutline,
            input: r#"
# Edge Cases & Links
## Parser (v2) [beta]
- Handle "quoted" strings and `inline_code`
- Escape ::: and %% tokens
- See [API Docs](https://example.com/docs)
            "#,
            expected_snippets: &[
                "mindmap",
                "Parser (v2) [beta]",
                "#quot;quoted#quot;",
                "See API Docs",
            ],
        },
        Fixture {
            name: "md_deep_headings_and_unicode",
            format: SourceFormat::MarkdownOutline,
            input: r#"
# 系统架构设计
### 跳级标题
###### 第六级
- 核心链路监控
            "#,
            expected_snippets: &["mindmap", "系统架构设计", "第六级", "核心链路监控"],
        },
        // ==================== 3. JSON (6 fixtures) ====================
        Fixture {
            name: "json_service_config",
            format: SourceFormat::Json,
            input: r#"{
                "service": "checkout-api",
                "port": 8080,
                "tls": {"enabled": true, "cert": "/etc/ssl/cert.pem"},
                "replicas": ["us-east", "eu-west"],
                "deprecated": null
            }"#,
            expected_snippets: &[
                "mindmap",
                "JSON Object",
                "service: checkout-api",
                "tls",
                "replicas [2]",
            ],
        },
        Fixture {
            name: "json_root_array",
            format: SourceFormat::Json,
            input: r#"[
                {"id": 1, "role": "admin"},
                {"id": 2, "role": "viewer"}
            ]"#,
            expected_snippets: &["mindmap", "JSON Array [2]", "[0]", "role: admin"],
        },
        Fixture {
            name: "json_scalar_and_empty",
            format: SourceFormat::Json,
            input: r#"{"emptyObj": {}, "emptyArr": [], "emptyStr": "", "flag": false}"#,
            expected_snippets: &["mindmap", "emptyObj: {}", "emptyArr: []", "flag: false"],
        },
        Fixture {
            name: "json_special_chars_in_values",
            format: SourceFormat::Json,
            input: r#"{
                "expr": "fn(x) -> [a, b]",
                "note": "has \"quotes\" and `ticks` and %% and :::",
                "parens": "))(("
            }"#,
            expected_snippets: &["mindmap", "#quot;quotes#quot;", "&#96;ticks&#96;"],
        },
        Fixture {
            name: "json_deep_depth_cap",
            format: SourceFormat::Json,
            input: r#"{"a":{"b":{"c":{"d":{"e":{"f":{"g":{"h":{"i":{"j":1}}}}}}}}}}"#,
            expected_snippets: &["mindmap", "max depth reached"],
        },
        Fixture {
            name: "json_wide_array_cap",
            format: SourceFormat::Json,
            input: r#"[0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31,32,33,34]"#,
            expected_snippets: &["mindmap", "+3 more items"],
        },
        // ==================== 4. OpenAPI JSON (6 fixtures) ====================
        Fixture {
            name: "openapi_v3_ecommerce",
            format: SourceFormat::OpenApi,
            input: r##"{
                "openapi": "3.0.3",
                "info": {"title": "Shop", "version": "1.0.0"},
                "components": {
                    "schemas": {
                        "Order": {
                            "type": "object",
                            "required": ["id", "items"],
                            "properties": {
                                "id": {"type": "string", "format": "uuid"},
                                "status": {"$ref": "#/components/schemas/OrderStatus"},
                                "items": {"type": "array", "items": {"$ref": "#/components/schemas/OrderItem"}}
                            }
                        },
                        "OrderItem": {
                            "type": "object",
                            "required": ["sku", "qty"],
                            "properties": {
                                "sku": {"type": "string"},
                                "qty": {"type": "integer", "format": "int32"}
                            }
                        },
                        "OrderStatus": {
                            "type": "string",
                            "enum": ["PENDING", "PAID", "SHIPPED"]
                        }
                    }
                }
            }"##,
            expected_snippets: &[
                "classDiagram",
                "class Order",
                "<<enumeration>>",
                "Order \"1\" --> \"*\" OrderItem",
            ],
        },
        Fixture {
            name: "openapi_swagger_v2",
            format: SourceFormat::OpenApi,
            input: r##"{
                "swagger": "2.0",
                "info": {"title": "Legacy", "version": "2.0"},
                "definitions": {
                    "Pet": {
                        "type": "object",
                        "required": ["name"],
                        "properties": {
                            "name": {"type": "string"},
                            "owner": {"$ref": "#/definitions/Owner"}
                        }
                    },
                    "Owner": {
                        "type": "object",
                        "properties": {"phone": {"type": "string"}}
                    }
                }
            }"##,
            expected_snippets: &[
                "classDiagram",
                "class Pet",
                "class Owner",
                "Pet \"1\" --> \"0..1\" Owner",
            ],
        },
        Fixture {
            name: "openapi_v31_allof_oneof_nullable",
            format: SourceFormat::OpenApi,
            input: r##"{
                "openapi": "3.1.0",
                "components": {
                    "schemas": {
                        "BaseEntity": {
                            "type": "object",
                            "required": ["id"],
                            "properties": {"id": {"type": "string"}}
                        },
                        "Customer": {
                            "allOf": [
                                {"$ref": "#/components/schemas/BaseEntity"},
                                {
                                    "type": "object",
                                    "properties": {
                                        "nickname": {"type": ["string", "null"]},
                                        "payment": {"oneOf": [{"$ref": "#/components/schemas/Card"}, {"$ref": "#/components/schemas/Bank"}]}
                                    }
                                }
                            ]
                        },
                        "Card": {"type": "object", "properties": {"last4": {"type": "string"}}},
                        "Bank": {"type": "object", "properties": {"iban": {"type": "string"}}}
                    }
                }
            }"##,
            expected_snippets: &[
                "classDiagram",
                "BaseEntity <|-- Customer",
                "Customer \"1\" ..> \"0..1\" Card",
            ],
        },
        Fixture {
            name: "openapi_additional_properties_and_inline_nested",
            format: SourceFormat::OpenApi,
            input: r##"{
                "openapi": "3.0.1",
                "components": {
                    "schemas": {
                        "Inventory": {
                            "type": "object",
                            "properties": {
                                "buckets": {"type": "object", "additionalProperties": {"$ref": "#/components/schemas/Bucket"}},
                                "meta": {
                                    "type": "object",
                                    "properties": {"region": {"type": "string"}}
                                }
                            }
                        },
                        "Bucket": {"type": "object", "properties": {"count": {"type": "integer"}}}
                    }
                }
            }"##,
            expected_snippets: &["classDiagram", "Map~string, Bucket~", "Inventory_meta"],
        },
        Fixture {
            name: "openapi_dotted_and_hyphenated_names",
            format: SourceFormat::OpenApi,
            input: r##"{
                "openapi": "3.0.0",
                "components": {
                    "schemas": {
                        "v1.Error-Response": {
                            "type": "object",
                            "required": ["code"],
                            "properties": {"code": {"type": "integer"}, "message": {"type": "string"}}
                        }
                    }
                }
            }"##,
            expected_snippets: &["classDiagram", "v1_Error_Response[\"v1.Error-Response\"]"],
        },
        Fixture {
            name: "openapi_primitive_alias_schema",
            format: SourceFormat::OpenApi,
            input: r##"{
                "openapi": "3.0.0",
                "components": {
                    "schemas": {
                        "TenantId": {"type": "string", "format": "uuid"}
                    }
                }
            }"##,
            expected_snippets: &["classDiagram", "class TenantId", "<<type>>"],
        },
        // ==================== 5. JSON Schema (6 fixtures) ====================
        Fixture {
            name: "json_schema_2020_defs",
            format: SourceFormat::JsonSchema,
            input: r##"{
                "$schema": "https://json-schema.org/draft/2020-12/schema",
                "title": "Invoice",
                "type": "object",
                "required": ["invoice_no", "lines"],
                "properties": {
                    "invoice_no": {"type": "string"},
                    "lines": {"type": "array", "items": {"$ref": "#/$defs/LineItem"}}
                },
                "$defs": {
                    "LineItem": {
                        "type": "object",
                        "required": ["amount"],
                        "properties": {
                            "description": {"type": "string"},
                            "amount": {"type": "number"}
                        }
                    }
                }
            }"##,
            expected_snippets: &[
                "classDiagram",
                "class Invoice",
                "+invoice_no*: string",
                "Invoice \"1\" --> \"*\" LineItem",
            ],
        },
        Fixture {
            name: "json_schema_draft7_definitions",
            format: SourceFormat::JsonSchema,
            input: r##"{
                "$schema": "http://json-schema.org/draft-07/schema#",
                "title": "WebhookPayload",
                "type": "object",
                "properties": {
                    "event": {"$ref": "#/definitions/Event"}
                },
                "definitions": {
                    "Event": {
                        "type": "object",
                        "required": ["id"],
                        "properties": {"id": {"type": "string"}, "ts": {"type": "integer"}}
                    }
                }
            }"##,
            expected_snippets: &["classDiagram", "WebhookPayload", "Event"],
        },
        Fixture {
            name: "json_schema_root_array",
            format: SourceFormat::JsonSchema,
            input: r##"{
                "title": "BatchEvents",
                "type": "array",
                "items": {"$ref": "#/$defs/Event"},
                "$defs": {
                    "Event": {"type": "object", "properties": {"kind": {"type": "string"}}}
                }
            }"##,
            expected_snippets: &["classDiagram", "BatchEvents \"1\" --> \"*\" Event"],
        },
        Fixture {
            name: "json_schema_allof_anyof",
            format: SourceFormat::JsonSchema,
            input: r##"{
                "title": "AdminUser",
                "allOf": [
                    {"$ref": "#/$defs/Account"},
                    {"type": "object", "properties": {"permissions": {"type": "array", "items": {"type": "string"}}}}
                ],
                "anyOf": [{"$ref": "#/$defs/AuditTag"}],
                "$defs": {
                    "Account": {"type": "object", "properties": {"email": {"type": "string"}}},
                    "AuditTag": {"type": "object", "properties": {"actor": {"type": "string"}}}
                }
            }"##,
            expected_snippets: &[
                "classDiagram",
                "Account <|-- AdminUser",
                "AdminUser ..> AuditTag",
            ],
        },
        Fixture {
            name: "json_schema_recursive_tree",
            format: SourceFormat::JsonSchema,
            input: r##"{
                "title": "TreeNode",
                "type": "object",
                "required": ["label"],
                "properties": {
                    "label": {"type": "string"},
                    "children": {"type": "array", "items": {"$ref": "#"}}
                }
            }"##,
            expected_snippets: &["classDiagram", "TreeNode \"1\" --> \"*\" TreeNode"],
        },
        Fixture {
            name: "json_schema_defs_only_no_root_props",
            format: SourceFormat::JsonSchema,
            input: r##"{
                "$defs": {
                    "Color": {"type": "string", "enum": ["RED", "GREEN", "BLUE"]},
                    "Point": {"type": "object", "required": ["x", "y"], "properties": {"x": {"type": "number"}, "y": {"type": "number"}}}
                }
            }"##,
            expected_snippets: &[
                "classDiagram",
                "class Color",
                "<<enumeration>>",
                "class Point",
            ],
        },
        // ==================== 6. GraphQL SDL (6 fixtures) ====================
        Fixture {
            name: "graphql_blog_core",
            format: SourceFormat::GraphqlSdl,
            input: r#"
                interface Node {
                    id: ID!
                }
                enum Role {
                    ADMIN
                    EDITOR
                    VIEWER
                }
                type User implements Node {
                    id: ID!
                    name: String!
                    role: Role!
                    posts(limit: Int = 10): [Post!]!
                }
                type Post implements Node {
                    id: ID!
                    title: String!
                    author: User!
                }
                type Query {
                    user(id: ID!): User
                }
            "#,
            expected_snippets: &[
                "classDiagram",
                "<<interface>>",
                "<<enumeration>>",
                "Node <|.. User",
                "+posts(limit: Int): [Post!]!",
            ],
        },
        Fixture {
            name: "graphql_input_union_extend",
            format: SourceFormat::GraphqlSdl,
            input: r#"
                input CreateItemInput {
                    sku: String!
                    qty: Int!
                }
                type Book { title: String! }
                type Video { url: String! }
                union SearchResult = Book | Video
                type Mutation {
                    createItem(input: CreateItemInput!): Book
                }
                extend type Mutation {
                    deleteItem(id: ID!): Boolean!
                }
            "#,
            expected_snippets: &[
                "classDiagram",
                "<<input>>",
                "<<union>>",
                "SearchResult ..> Book",
                "Mutation ..> CreateItemInput",
            ],
        },
        Fixture {
            name: "graphql_block_strings_and_directives",
            format: SourceFormat::GraphqlSdl,
            input: r#"
                directive @auth(requires: String = "USER") on FIELD_DEFINITION | OBJECT
                """A customer account"""
                type Account @auth(requires: "ADMIN") {
                    "Primary identifier"
                    id: ID!
                    legacyCode: String @deprecated(reason: "Use id")
                }
            "#,
            expected_snippets: &["classDiagram", "class Account", "+id: ID!"],
        },
        Fixture {
            name: "graphql_multi_implements_and_legacy_comma",
            format: SourceFormat::GraphqlSdl,
            input: r#"
                interface Node { id: ID! }
                interface Timestamped { createdAt: String! }
                type Invoice implements Node & Timestamped {
                    id: ID!
                    createdAt: String!
                }
                type Receipt implements Node, Timestamped {
                    id: ID!
                    createdAt: String!
                }
            "#,
            expected_snippets: &[
                "Node <|.. Invoice",
                "Timestamped <|.. Invoice",
                "Timestamped <|.. Receipt",
            ],
        },
        Fixture {
            name: "graphql_subscription_nested_lists",
            format: SourceFormat::GraphqlSdl,
            input: r#"
                type MetricPoint { ts: Int!, val: Float! }
                type Subscription {
                    metrics(filter: [String!] = ["cpu"]): [[MetricPoint!]!]!
                }
            "#,
            expected_snippets: &["classDiagram", "Subscription --> \"*\" MetricPoint"],
        },
        Fixture {
            name: "graphql_schema_and_scalar",
            format: SourceFormat::GraphqlSdl,
            input: r#"
                scalar DateTime
                schema { query: RootQuery }
                type RootQuery {
                    serverTime: DateTime!
                }
            "#,
            expected_snippets: &["classDiagram", "class RootQuery", "+serverTime: DateTime!"],
        },
        // ==================== 7. Protobuf (6 fixtures) ====================
        Fixture {
            name: "proto3_service_and_messages",
            format: SourceFormat::Protobuf,
            input: r#"
                syntax = "proto3";
                package billing.v1;
                import "google/protobuf/timestamp.proto";

                enum Currency {
                    CURRENCY_UNSPECIFIED = 0;
                    USD = 1;
                    EUR = 2;
                }

                message Money {
                    Currency currency = 1;
                    int64 units = 2;
                }

                message Invoice {
                    string id = 1;
                    Money total = 2;
                }

                service BillingService {
                    rpc CreateInvoice(Invoice) returns (Invoice);
                }
            "#,
            expected_snippets: &[
                "classDiagram",
                "<<enumeration>>",
                "<<service>>",
                "+CreateInvoice(Invoice): Invoice",
            ],
        },
        Fixture {
            name: "proto3_nested_and_oneof",
            format: SourceFormat::Protobuf,
            input: r#"
                syntax = "proto3";
                message Event {
                    string id = 1;
                    enum Kind {
                        UNKNOWN = 0;
                        CLICK = 1;
                    }
                    message ClickData {
                        string target = 1;
                    }
                    Kind kind = 2;
                    oneof payload {
                        ClickData click = 3;
                        string raw_text = 4;
                    }
                }
            "#,
            expected_snippets: &[
                "classDiagram",
                "Event *-- Event_Kind : nested",
                "Event *-- Event_ClickData : nested",
                "+payload.click: ClickData",
            ],
        },
        Fixture {
            name: "proto3_map_repeated_streaming",
            format: SourceFormat::Protobuf,
            input: r#"
                syntax = "proto3";
                package chat;
                message Attachment { string url = 1; }
                message Message {
                    repeated Attachment attachments = 1;
                    map<string, Attachment> named_attachments = 2;
                }
                service ChatService {
                    rpc StreamChat(stream Message) returns (stream Message);
                }
            "#,
            expected_snippets: &[
                "List~Attachment~",
                "Map~string, Attachment~",
                "+StreamChat(stream Message): stream Message",
            ],
        },
        Fixture {
            name: "proto2_required_optional_extend",
            format: SourceFormat::Protobuf,
            input: r#"
                syntax = "proto2";
                message SearchRequest {
                    required string query = 1;
                    optional int32 page_number = 2 [default = 1];
                    extensions 100 to 199;
                }
                extend SearchRequest {
                    optional string trace_id = 100;
                }
            "#,
            expected_snippets: &["classDiagram", "class SearchRequest", "+trace_id: string"],
        },
        Fixture {
            name: "proto3_comments_reserved_options",
            format: SourceFormat::Protobuf,
            input: r#"
                syntax = "proto3";
                option go_package = "example.com/api;apiv1";
                /* Multi-line
                   comment */
                message User {
                    reserved 2, 15, 9 to 11;
                    reserved "foo", "bar";
                    string id = 1 [deprecated = true]; // inline comment
                    Status status = 3;
                }
                enum Status {
                    option allow_alias = true;
                    UNKNOWN = 0;
                    ACTIVE = 1;
                    ENABLED = 1;
                }
            "#,
            expected_snippets: &["classDiagram", "User --> Status", "ACTIVE"],
        },
        Fixture {
            name: "proto3_rpc_http_options_and_deep_nesting",
            format: SourceFormat::Protobuf,
            input: r#"
                syntax = "proto3";
                message Outer {
                    message Middle {
                        message Inner { string val = 1; }
                        Inner inner = 1;
                    }
                    Middle mid = 1;
                }
                service Gateway {
                    rpc GetOuter(Outer) returns (Outer) {
                        option deprecated = true;
                    }
                }
            "#,
            expected_snippets: &[
                "Outer *-- Outer_Middle : nested",
                "Outer_Middle *-- Outer_Middle_Inner : nested",
            ],
        },
        // ==================== 8. Cargo Metadata (6 fixtures) ====================
        Fixture {
            name: "cargo_single_crate_deps",
            format: SourceFormat::CargoMetadata,
            input: r#"{
                "packages": [
                    {"name": "cli-tool", "version": "0.4.0", "id": "path+file:///cli#0.4.0"},
                    {"name": "serde", "version": "1.0.210", "id": "registry+crates#serde@1.0.210"},
                    {"name": "insta", "version": "1.39.0", "id": "registry+crates#insta@1.39.0"}
                ],
                "workspace_members": ["path+file:///cli#0.4.0"],
                "resolve": {
                    "nodes": [
                        {
                            "id": "path+file:///cli#0.4.0",
                            "deps": [
                                {"name": "serde", "pkg": "registry+crates#serde@1.0.210", "dep_kinds": [{"kind": null}]},
                                {"name": "insta", "pkg": "registry+crates#insta@1.39.0", "dep_kinds": [{"kind": "dev"}]}
                            ]
                        }
                    ]
                }
            }"#,
            expected_snippets: &[
                "digraph cargo_metadata",
                "subgraph cluster_workspace",
                "style=dashed",
            ],
        },
        Fixture {
            name: "cargo_multi_member_workspace",
            format: SourceFormat::CargoMetadata,
            input: r#"{
                "packages": [
                    {"name": "core", "version": "0.1.0", "id": "ws#core@0.1.0"},
                    {"name": "server", "version": "0.1.0", "id": "ws#server@0.1.0"},
                    {"name": "tokio", "version": "1.40.0", "id": "reg#tokio@1.40.0"}
                ],
                "workspace_members": ["ws#core@0.1.0", "ws#server@0.1.0"],
                "resolve": {
                    "nodes": [
                        {"id": "ws#server@0.1.0", "dependencies": ["ws#core@0.1.0", "reg#tokio@1.40.0"]},
                        {"id": "ws#core@0.1.0", "dependencies": ["reg#tokio@1.40.0"]}
                    ]
                }
            }"#,
            expected_snippets: &[
                "digraph cargo_metadata",
                "cluster_workspace",
                "server\\n0.1.0",
            ],
        },
        Fixture {
            name: "cargo_legacy_pkg_id_and_root_fallback",
            format: SourceFormat::CargoMetadata,
            input: r#"{
                "packages": [
                    {"name": "demo", "version": "0.2.0", "id": "demo 0.2.0 (path+file:///demo)"},
                    {"name": "libc", "version": "0.2.155", "id": "libc 0.2.155 (registry+https://github.com/rust-lang/crates.io-index)"}
                ],
                "resolve": {
                    "root": "demo 0.2.0 (path+file:///demo)",
                    "nodes": [
                        {"id": "demo 0.2.0 (path+file:///demo)", "dependencies": ["libc 0.2.155 (registry+https://github.com/rust-lang/crates.io-index)"]}
                    ]
                }
            }"#,
            expected_snippets: &["digraph cargo_metadata", "demo\\n0.2.0", "libc\\n0.2.155"],
        },
        Fixture {
            name: "cargo_no_deps_null_resolve",
            format: SourceFormat::CargoMetadata,
            input: r#"{
                "packages": [
                    {
                        "name": "app",
                        "version": "1.0.0",
                        "id": "app#1.0.0",
                        "dependencies": [{"name": "liba", "kind": null}]
                    },
                    {"name": "liba", "version": "0.3.0", "id": "liba#0.3.0", "dependencies": []}
                ],
                "workspace_members": ["app#1.0.0"],
                "resolve": null
            }"#,
            expected_snippets: &["digraph cargo_metadata", "app\\n1.0.0", "->"],
        },
        Fixture {
            name: "cargo_build_dep_and_diamond",
            format: SourceFormat::CargoMetadata,
            input: r#"{
                "packages": [
                    {"name": "app", "version": "0.1.0", "id": "app#0.1.0"},
                    {"name": "cc", "version": "1.1.0", "id": "cc#1.1.0"},
                    {"name": "a", "version": "0.1.0", "id": "a#0.1.0"},
                    {"name": "b", "version": "0.1.0", "id": "b#0.1.0"},
                    {"name": "shared", "version": "0.5.0", "id": "shared#0.5.0"}
                ],
                "workspace_members": ["app#0.1.0"],
                "resolve": {
                    "nodes": [
                        {"id": "app#0.1.0", "deps": [
                            {"pkg": "a#0.1.0", "dep_kinds": [{"kind": null}]},
                            {"pkg": "b#0.1.0", "dep_kinds": [{"kind": null}]},
                            {"pkg": "cc#1.1.0", "dep_kinds": [{"kind": "build"}]}
                        ]},
                        {"id": "a#0.1.0", "dependencies": ["shared#0.5.0"]},
                        {"id": "b#0.1.0", "dependencies": ["shared#0.5.0"]}
                    ]
                }
            }"#,
            expected_snippets: &["digraph cargo_metadata", "style=dashed"],
        },
        Fixture {
            name: "cargo_duplicate_crate_versions",
            format: SourceFormat::CargoMetadata,
            input: r#"{
                "packages": [
                    {"name": "app", "version": "0.1.0", "id": "app#0.1.0"},
                    {"name": "syn", "version": "1.0.109", "id": "syn#1.0.109"},
                    {"name": "syn", "version": "2.0.70", "id": "syn#2.0.70"}
                ],
                "workspace_members": ["app#0.1.0"],
                "resolve": {
                    "nodes": [
                        {"id": "app#0.1.0", "dependencies": ["syn#1.0.109", "syn#2.0.70"]}
                    ]
                }
            }"#,
            expected_snippets: &["syn\\n1.0.109", "syn\\n2.0.70"],
        },
        // ==================== 9. Go Mod Graph (6 fixtures) ====================
        Fixture {
            name: "gomod_microservice",
            format: SourceFormat::GoModGraph,
            input: r#"
                github.com/acme/gateway github.com/gin-gonic/gin@v1.9.1
                github.com/acme/gateway go.uber.org/zap@v1.27.0
                github.com/gin-gonic/gin@v1.9.1 golang.org/x/net@v0.21.0
                go.uber.org/zap@v1.27.0 go.uber.org/multierr@v1.11.0
            "#,
            expected_snippets: &["digraph go_mod_graph", "github.com/acme/gateway", "@v1.9.1"],
        },
        Fixture {
            name: "gomod_deduplication",
            format: SourceFormat::GoModGraph,
            input: "app dep@v1.0.0\napp dep@v1.0.0\ndep@v1.0.0 leaf@v0.2.0\ndep@v1.0.0 leaf@v0.2.0\n",
            expected_snippets: &["digraph go_mod_graph", "dep\\n@v1.0.0", "leaf\\n@v0.2.0"],
        },
        Fixture {
            name: "gomod_toolchain_and_pseudoversion",
            format: SourceFormat::GoModGraph,
            input: r#"
                example.com/svc go@1.22.4
                go@1.22.4 toolchain@go1.22.4
                example.com/svc github.com/pkg/errors@v0.9.1+incompatible
                example.com/svc golang.org/x/crypto@v0.0.0-20240221141148-abc123def456
            "#,
            expected_snippets: &[
                "digraph go_mod_graph",
                "toolchain\\n@go1.22.4",
                "+incompatible",
            ],
        },
        Fixture {
            name: "gomod_diamond_graph",
            format: SourceFormat::GoModGraph,
            input: r#"
                my/app a@v1.0.0
                my/app b@v2.0.0
                a@v1.0.0 common@v1.2.0
                b@v2.0.0 common@v1.2.0
            "#,
            expected_snippets: &["digraph go_mod_graph", "common\\n@v1.2.0"],
        },
        Fixture {
            name: "gomod_local_replace",
            format: SourceFormat::GoModGraph,
            input: "example.com/root example.com/local_pkg\nexample.com/local_pkg golang.org/x/sync@v0.6.0\n",
            expected_snippets: &["digraph go_mod_graph", "example.com/local_pkg"],
        },
        Fixture {
            name: "gomod_crlf_and_blank_lines",
            format: SourceFormat::GoModGraph,
            input: "\r\nexample.com/cli github.com/spf13/cobra@v1.8.0\r\n\r\ngithub.com/spf13/cobra@v1.8.0 github.com/spf13/pflag@v1.0.5\r\n",
            expected_snippets: &["digraph go_mod_graph", "cobra\\n@v1.8.0"],
        },
        // ==================== 10. Package Lock (6 fixtures) ====================
        Fixture {
            name: "pkglock_v3_basic",
            format: SourceFormat::PackageLock,
            input: r#"{
                "name": "web-app",
                "version": "1.2.0",
                "lockfileVersion": 3,
                "packages": {
                    "": {
                        "name": "web-app",
                        "version": "1.2.0",
                        "dependencies": {"express": "^4.19.0"},
                        "devDependencies": {"vitest": "^1.4.0"}
                    },
                    "node_modules/express": {
                        "version": "4.19.2",
                        "dependencies": {"accepts": "~1.3.8"}
                    },
                    "node_modules/accepts": {"version": "1.3.8"},
                    "node_modules/vitest": {"version": "1.4.0", "dev": true}
                }
            }"#,
            expected_snippets: &["digraph package_lock", "web-app\\n1.2.0", "style=dashed"],
        },
        Fixture {
            name: "pkglock_v2_nested_unhoisted",
            format: SourceFormat::PackageLock,
            input: r#"{
                "name": "portal",
                "version": "0.1.0",
                "lockfileVersion": 2,
                "packages": {
                    "": {"dependencies": {"foo": "^1.0.0", "debug": "^4.0.0"}},
                    "node_modules/debug": {"version": "4.3.4"},
                    "node_modules/foo": {
                        "version": "1.0.0",
                        "dependencies": {"debug": "^2.6.9"}
                    },
                    "node_modules/foo/node_modules/debug": {"version": "2.6.9"}
                }
            }"#,
            expected_snippets: &["digraph package_lock", "debug\\n4.3.4", "debug\\n2.6.9"],
        },
        Fixture {
            name: "pkglock_v3_workspaces_symlink",
            format: SourceFormat::PackageLock,
            input: r#"{
                "name": "monorepo",
                "version": "1.0.0",
                "lockfileVersion": 3,
                "packages": {
                    "": {"workspaces": ["packages/ui"], "dependencies": {"ui": "*"}},
                    "packages/ui": {"name": "ui", "version": "0.1.0", "dependencies": {"clsx": "^2.1.0"}},
                    "node_modules/ui": {"resolved": "packages/ui", "link": true},
                    "node_modules/clsx": {"version": "2.1.0"}
                }
            }"#,
            expected_snippets: &["digraph package_lock", "ui\\n0.1.0", "clsx\\n2.1.0"],
        },
        Fixture {
            name: "pkglock_v1_dependencies_requires",
            format: SourceFormat::PackageLock,
            input: r#"{
                "name": "legacy-svc",
                "version": "2.0.0",
                "lockfileVersion": 1,
                "dependencies": {
                    "axios": {
                        "version": "0.21.4",
                        "requires": {"follow-redirects": "^1.14.0"}
                    },
                    "follow-redirects": {
                        "version": "1.15.6"
                    },
                    "jest": {
                        "version": "29.0.0",
                        "dev": true
                    }
                }
            }"#,
            expected_snippets: &[
                "digraph package_lock",
                "axios\\n0.21.4",
                "follow-redirects\\n1.15.6",
                "style=dashed",
            ],
        },
        Fixture {
            name: "pkglock_scoped_and_optional",
            format: SourceFormat::PackageLock,
            input: r#"{
                "name": "typed-cli",
                "version": "0.5.0",
                "lockfileVersion": 3,
                "packages": {
                    "": {
                        "dependencies": {"@acme/core": "^1.0.0"},
                        "optionalDependencies": {"fsevents": "^2.3.3"}
                    },
                    "node_modules/@acme/core": {
                        "version": "1.0.2",
                        "peerDependencies": {"zod": "^3.22.0"}
                    },
                    "node_modules/fsevents": {"version": "2.3.3"},
                    "node_modules/zod": {"version": "3.22.4"}
                }
            }"#,
            expected_snippets: &[
                "digraph package_lock",
                "@acme/core\\n1.0.2",
                "fsevents\\n2.3.3",
            ],
        },
        Fixture {
            name: "pkglock_v1_nested_and_cycle",
            format: SourceFormat::PackageLock,
            input: r#"{
                "name": "cycle-app",
                "version": "1.0.0",
                "lockfileVersion": 1,
                "dependencies": {
                    "a": {
                        "version": "1.0.0",
                        "requires": {"b": "^1.0.0"},
                        "dependencies": {"sub": {"version": "0.1.0"}}
                    },
                    "b": {
                        "version": "1.0.0",
                        "requires": {"a": "^1.0.0"}
                    }
                }
            }"#,
            expected_snippets: &[
                "digraph package_lock",
                "cycle-app\\n1.0.0",
                "a\\n1.0.0",
                "b\\n1.0.0",
            ],
        },
    ]
}

fn negative_fixtures() -> Vec<NegativeFixture> {
    vec![
        NegativeFixture {
            name: "sql_empty",
            format: SourceFormat::SqlDdl,
            input: "   \n\t ",
            expected_code: Some("empty_input"),
        },
        NegativeFixture {
            name: "sql_comments_only",
            format: SourceFormat::SqlDdl,
            input: "-- just a comment\n/* block */",
            expected_code: Some("empty_input"),
        },
        NegativeFixture {
            name: "sql_unclosed_paren",
            format: SourceFormat::SqlDdl,
            input: "CREATE TABLE users (id INT PRIMARY KEY;",
            expected_code: Some("syntax_error"),
        },
        NegativeFixture {
            name: "sql_select_only",
            format: SourceFormat::SqlDdl,
            input: "SELECT id, name FROM users WHERE active = 1;",
            expected_code: Some("unsupported_syntax"),
        },
        NegativeFixture {
            name: "md_empty",
            format: SourceFormat::MarkdownOutline,
            input: "",
            expected_code: Some("empty_input"),
        },
        NegativeFixture {
            name: "md_prose_only",
            format: SourceFormat::MarkdownOutline,
            input: "This is just a paragraph with no headings or list items.",
            expected_code: Some("no_outline_items"),
        },
        NegativeFixture {
            name: "json_empty",
            format: SourceFormat::Json,
            input: "  ",
            expected_code: Some("empty_input"),
        },
        NegativeFixture {
            name: "json_invalid",
            format: SourceFormat::Json,
            input: "{ trailing: true, }",
            expected_code: Some("invalid_json"),
        },
        NegativeFixture {
            name: "openapi_empty",
            format: SourceFormat::OpenApi,
            input: "",
            expected_code: Some("empty_input"),
        },
        NegativeFixture {
            name: "openapi_yaml_v3",
            format: SourceFormat::OpenApi,
            input: "openapi: 3.0.3\ninfo:\n  title: Petstore\n  version: 1.0.0\n",
            expected_code: Some("yaml_unsupported"),
        },
        NegativeFixture {
            name: "openapi_yaml_commented_swagger",
            format: SourceFormat::OpenApi,
            input: "# Swagger YAML spec\n---\nswagger: '2.0'\ndefinitions:\n  Pet:\n    type: object\n",
            expected_code: Some("yaml_unsupported"),
        },
        NegativeFixture {
            name: "openapi_missing_schemas",
            format: SourceFormat::OpenApi,
            input: r#"{"openapi":"3.0.0","info":{"title":"Empty","version":"1.0"},"paths":{}}"#,
            expected_code: Some("no_schemas"),
        },
        NegativeFixture {
            name: "json_schema_empty",
            format: SourceFormat::JsonSchema,
            input: "",
            expected_code: Some("empty_input"),
        },
        NegativeFixture {
            name: "json_schema_plain_object",
            format: SourceFormat::JsonSchema,
            input: r#"{"hello": "world"}"#,
            expected_code: Some("invalid_schema"),
        },
        NegativeFixture {
            name: "graphql_empty",
            format: SourceFormat::GraphqlSdl,
            input: "# comment only",
            expected_code: Some("empty_input"),
        },
        NegativeFixture {
            name: "graphql_unclosed_brace",
            format: SourceFormat::GraphqlSdl,
            input: "type User {\n  id: ID!",
            expected_code: Some("syntax_error"),
        },
        NegativeFixture {
            name: "protobuf_empty",
            format: SourceFormat::Protobuf,
            input: "// comment only",
            expected_code: Some("empty_input"),
        },
        NegativeFixture {
            name: "protobuf_unclosed_message",
            format: SourceFormat::Protobuf,
            input: "syntax = \"proto3\";\nmessage Broken {\n  string id = 1;",
            expected_code: Some("syntax_error"),
        },
        NegativeFixture {
            name: "cargo_empty",
            format: SourceFormat::CargoMetadata,
            input: "",
            expected_code: Some("empty_input"),
        },
        NegativeFixture {
            name: "cargo_missing_packages",
            format: SourceFormat::CargoMetadata,
            input: r#"{"workspace_members":[]}"#,
            expected_code: Some("invalid_cargo_metadata"),
        },
        NegativeFixture {
            name: "gomod_empty",
            format: SourceFormat::GoModGraph,
            input: "\n  \n",
            expected_code: Some("empty_input"),
        },
        NegativeFixture {
            name: "gomod_malformed_line",
            format: SourceFormat::GoModGraph,
            input: "github.com/only/one/token\n",
            expected_code: Some("syntax_error"),
        },
        NegativeFixture {
            name: "pkglock_empty",
            format: SourceFormat::PackageLock,
            input: "",
            expected_code: Some("empty_input"),
        },
        NegativeFixture {
            name: "pkglock_missing_maps",
            format: SourceFormat::PackageLock,
            input: r#"{"name":"x","lockfileVersion":3}"#,
            expected_code: Some("invalid_package_lock"),
        },
    ]
}

#[test]
fn discovery_and_metadata_api_contract() {
    let infos = list_source_formats();
    assert_eq!(10, infos.len());

    let expected = [
        (SourceFormat::SqlDdl, "sql_ddl", DiagramLanguage::Mermaid),
        (
            SourceFormat::MarkdownOutline,
            "markdown_outline",
            DiagramLanguage::Mermaid,
        ),
        (SourceFormat::Json, "json", DiagramLanguage::Mermaid),
        (SourceFormat::OpenApi, "open_api", DiagramLanguage::Mermaid),
        (
            SourceFormat::JsonSchema,
            "json_schema",
            DiagramLanguage::Mermaid,
        ),
        (
            SourceFormat::GraphqlSdl,
            "graphql_sdl",
            DiagramLanguage::Mermaid,
        ),
        (SourceFormat::Protobuf, "protobuf", DiagramLanguage::Mermaid),
        (
            SourceFormat::CargoMetadata,
            "cargo_metadata",
            DiagramLanguage::Dot,
        ),
        (
            SourceFormat::GoModGraph,
            "go_mod_graph",
            DiagramLanguage::Dot,
        ),
        (
            SourceFormat::PackageLock,
            "package_lock",
            DiagramLanguage::Dot,
        ),
    ];

    for (i, (fmt, slug, lang)) in expected.iter().enumerate() {
        assert_eq!(*fmt, infos[i].format);
        assert_eq!(*slug, infos[i].slug);
        assert_eq!(*slug, fmt.as_str());
        assert_eq!(*lang, infos[i].target_language);
        assert_eq!(*lang, fmt.target_language());
        assert!(!infos[i].description.is_empty());
        assert!(!infos[i].minimal_example.is_empty());

        assert_eq!(Some(*fmt), SourceFormat::parse(slug));
        assert_eq!(Some(*fmt), SourceFormat::parse(&slug.to_ascii_uppercase()));

        let json = serde_json::to_value(fmt).unwrap();
        assert_eq!(serde_json::Value::String((*slug).to_string()), json);
        let parsed: SourceFormat = serde_json::from_value(json).unwrap();
        assert_eq!(*fmt, parsed);

        let converted = convert_source(*fmt, infos[i].minimal_example)
            .unwrap_or_else(|e| panic!("minimal example for {slug} failed: {e}"));
        assert_eq!(*lang, converted.language);
        assert!(!converted.source.trim_start().starts_with("<svg"));
    }

    assert_eq!(Some(SourceFormat::OpenApi), SourceFormat::parse("openapi"));
    assert_eq!(Some(SourceFormat::SqlDdl), SourceFormat::parse("sql"));
    assert_eq!(
        Some(SourceFormat::MarkdownOutline),
        SourceFormat::parse("md")
    );
    assert_eq!(
        Some(SourceFormat::GraphqlSdl),
        SourceFormat::parse("graphql")
    );
    assert_eq!(Some(SourceFormat::Protobuf), SourceFormat::parse("proto"));
    assert_eq!(None, SourceFormat::parse("unknown_format"));
}

#[test]
fn positive_fixtures_transpile_deterministically_across_all_10_formats() {
    let fixtures = positive_fixtures();
    assert!(
        fixtures.len() >= 50,
        "expected >= 50 fixtures, got {}",
        fixtures.len()
    );

    for fx in &fixtures {
        let first: ConvertedDiagram = convert_source(fx.format, fx.input).unwrap_or_else(|e| {
            panic!("fixture `{}` ({}) failed: {e}", fx.name, fx.format.as_str())
        });
        let second = convert_source(fx.format, fx.input).unwrap();
        assert_eq!(first, second, "fixture `{}` was non-deterministic", fx.name);
        assert_eq!(fx.format.target_language(), first.language);
        assert!(
            !first.source.trim_start().starts_with("<svg"),
            "fixture `{}` emitted SVG directly instead of DiagramLanguage text",
            fx.name
        );

        for snippet in fx.expected_snippets {
            assert!(
                first.source.contains(snippet),
                "fixture `{}` output missing expected snippet `{snippet}`:\n{}",
                fx.name,
                first.source
            );
        }
    }
}

#[test]
fn negative_fixtures_return_structured_diagram_errors_with_code_and_suggestion() {
    let negatives = negative_fixtures();
    for fx in &negatives {
        let err = convert_source(fx.format, fx.input).unwrap_err();
        match &err {
            Error::Diagram {
                language,
                code,
                message,
                suggestion,
                ..
            } => {
                assert_eq!(fx.format.as_str(), *language, "fixture `{}`", fx.name);
                assert!(!code.is_empty(), "fixture `{}` missing code", fx.name);
                assert!(!message.is_empty(), "fixture `{}` missing message", fx.name);
                let sug = suggestion
                    .as_deref()
                    .unwrap_or_else(|| panic!("fixture `{}` missing suggestion", fx.name));
                assert!(!sug.is_empty(), "fixture `{}` empty suggestion", fx.name);
                if let Some(expected_code) = fx.expected_code {
                    assert_eq!(expected_code, *code, "fixture `{}` error: {err}", fx.name);
                }
                if *code == "yaml_unsupported" {
                    assert!(
                        sug.contains("JSON"),
                        "yaml_unsupported suggestion should mention JSON: {sug}"
                    );
                }
            }
            other => panic!(
                "fixture `{}` returned non-Diagram error variant: {other:?}",
                fx.name
            ),
        }
    }
}

#[cfg(all(feature = "mermaid", feature = "dot"))]
#[test]
fn end_to_end_transpile_and_render_to_valid_svg() {
    use charts_rs::{dot_to_svg, dot_to_svg_with_theme, mermaid_to_svg, mermaid_to_svg_with_theme};

    fn assert_valid_svg(name: &str, src: &str, svg: &str) {
        assert!(
            svg.starts_with("<svg") && svg.ends_with("</svg>"),
            "fixture `{name}` did not produce valid SVG:\nsrc:\n{src}\nsvg:\n{svg}"
        );
        assert!(!svg.contains("NaN"), "fixture `{name}` SVG contains NaN");
        assert!(
            !svg.contains("=\"inf")
                && !svg.contains("=\"-inf")
                && !svg.contains(" inf ")
                && !svg.contains(" -inf")
                && !svg.contains(",inf")
                && !svg.contains("Infinity"),
            "fixture `{name}` SVG contains non-finite coordinate: {svg}"
        );
    }

    // Verify all 10 minimal examples render cleanly end-to-end.
    for info in list_source_formats() {
        let converted = convert_source(info.format, info.minimal_example).unwrap();
        let svg = match converted.language {
            DiagramLanguage::Mermaid => mermaid_to_svg(&converted.source).unwrap(),
            DiagramLanguage::Dot => dot_to_svg(&converted.source).unwrap(),
            other => panic!("unexpected target language {other:?}"),
        };
        assert_valid_svg(info.slug, &converted.source, &svg);
    }

    // Verify all 50+ fixtures render cleanly end-to-end.
    let fixtures = positive_fixtures();
    let mut rendered = 0usize;
    for fx in &fixtures {
        let converted = convert_source(fx.format, fx.input).unwrap();
        let svg = match converted.language {
            DiagramLanguage::Mermaid => mermaid_to_svg(&converted.source).unwrap_or_else(|e| {
                panic!(
                    "mermaid_to_svg failed for `{}`: {e}\n{}",
                    fx.name, converted.source
                )
            }),
            DiagramLanguage::Dot => dot_to_svg(&converted.source).unwrap_or_else(|e| {
                panic!(
                    "dot_to_svg failed for `{}`: {e}\n{}",
                    fx.name, converted.source
                )
            }),
            other => panic!("unexpected target language {other:?}"),
        };
        assert_valid_svg(fx.name, &converted.source, &svg);
        rendered += 1;
    }
    assert_eq!(fixtures.len(), rendered);

    // Smoke-test themed rendering across Mermaid (er, mindmap, class) and DOT.
    for fmt in [
        SourceFormat::SqlDdl,
        SourceFormat::MarkdownOutline,
        SourceFormat::OpenApi,
        SourceFormat::CargoMetadata,
    ] {
        let info = list_source_formats()
            .into_iter()
            .find(|i| i.format == fmt)
            .unwrap();
        let converted = convert_source(fmt, info.minimal_example).unwrap();
        let svg = match converted.language {
            DiagramLanguage::Mermaid => {
                mermaid_to_svg_with_theme(&converted.source, "dark").unwrap()
            }
            DiagramLanguage::Dot => dot_to_svg_with_theme(&converted.source, "dark").unwrap(),
            _ => unreachable!(),
        };
        assert_valid_svg(info.slug, &converted.source, &svg);
    }
}

#[cfg(all(feature = "mermaid", feature = "dot"))]
#[test]
fn convert_and_render_source_renders_all_formats_with_options() {
    use charts_rs::{Color, DiagramRenderOptions, THEME_DARK};

    let mut opts = DiagramRenderOptions::default();
    opts.theme = Some(THEME_DARK.to_string());
    opts.compact = true;
    opts.background_color = Some(Color::from("#0b1120"));

    for info in list_source_formats() {
        let (converted, svg) = convert_and_render_source(info.format, info.minimal_example, &opts)
            .unwrap_or_else(|e| panic!("convert_and_render_source failed for {}: {e}", info.slug));
        assert_eq!(converted.language, info.target_language);
        assert!(!converted.source.trim().is_empty());
        assert!(svg.starts_with("<svg"), "{}: {svg}", info.slug);
        assert!(svg.ends_with("</svg>"), "{}: {svg}", info.slug);
        assert!(!svg.contains("NaN"), "{}: NaN in SVG", info.slug);
        assert!(
            !svg.contains("=\"inf")
                && !svg.contains("=\"-inf")
                && !svg.contains(" inf ")
                && !svg.contains(" -inf")
                && !svg.contains(",inf")
                && !svg.contains("Infinity"),
            "{}: non-finite coordinate in SVG: {svg}",
            info.slug
        );
        assert!(
            svg.to_ascii_lowercase().contains("#0b1120"),
            "{}: custom bg missing",
            info.slug
        );
    }
}

#[cfg(not(all(feature = "mermaid", feature = "dot")))]
#[test]
fn convert_and_render_source_respects_disabled_target_language() {
    use charts_rs::DiagramRenderOptions;

    #[cfg(not(feature = "mermaid"))]
    {
        let info = list_source_formats()
            .into_iter()
            .find(|i| i.format == SourceFormat::SqlDdl)
            .unwrap();
        let err = convert_and_render_source(
            SourceFormat::SqlDdl,
            info.minimal_example,
            &DiagramRenderOptions::default(),
        )
        .unwrap_err();
        assert_eq!(err.code(), "feature_disabled");
    }

    #[cfg(not(feature = "dot"))]
    {
        let info = list_source_formats()
            .into_iter()
            .find(|i| i.format == SourceFormat::GoModGraph)
            .unwrap();
        let err = convert_and_render_source(
            SourceFormat::GoModGraph,
            info.minimal_example,
            &DiagramRenderOptions::default(),
        )
        .unwrap_err();
        assert_eq!(err.code(), "feature_disabled");
    }
}

#[test]
fn convert_source_with_limits_enforces_nodes_edges_nesting_and_no_double_count() {
    #[cfg(any(feature = "dot", feature = "mermaid"))]
    use charts_rs::{DiagramRenderOptions, convert_and_render_source_with_limits};
    use charts_rs::{RenderLimits, convert_source_with_limits};

    // Helper: assert exact compliant input succeeds while +1 triggers `limit_exceeded`.
    fn assert_node_boundary(
        format: SourceFormat,
        ok_input: &str,
        over_input: &str,
        max_nodes: usize,
    ) {
        let mut limits = RenderLimits::default();
        limits.max_nodes = max_nodes;
        assert!(
            convert_source_with_limits(format, ok_input, &limits).is_ok(),
            "{}: ok_input should pass max_nodes={max_nodes}",
            format.as_str()
        );
        let err = convert_source_with_limits(format, over_input, &limits).unwrap_err();
        assert_eq!(err.code(), "limit_exceeded", "{}: {err}", format.as_str());
    }

    // 1. sql_ddl: 2 tables vs 3 tables; 1 FK vs 2 FKs; deep parentheses
    assert_node_boundary(
        SourceFormat::SqlDdl,
        "CREATE TABLE a (id INT PRIMARY KEY);\nCREATE TABLE b (id INT PRIMARY KEY);",
        "CREATE TABLE a (id INT PRIMARY KEY);\nCREATE TABLE b (id INT PRIMARY KEY);\nCREATE TABLE c (id INT PRIMARY KEY);",
        2,
    );
    let mut edge_limits = RenderLimits::default();
    edge_limits.max_edges = 1;
    let sql_1_fk = "CREATE TABLE u (id INT PRIMARY KEY);\nCREATE TABLE a (id INT PRIMARY KEY, uid INT REFERENCES u(id));";
    let sql_2_fk = "CREATE TABLE u (id INT PRIMARY KEY);\nCREATE TABLE a (id INT PRIMARY KEY, uid INT REFERENCES u(id));\nCREATE TABLE b (id INT PRIMARY KEY, uid INT REFERENCES u(id));";
    assert!(convert_source_with_limits(SourceFormat::SqlDdl, sql_1_fk, &edge_limits).is_ok());
    assert_eq!(
        convert_source_with_limits(SourceFormat::SqlDdl, sql_2_fk, &edge_limits)
            .unwrap_err()
            .code(),
        "limit_exceeded"
    );

    // 2. open_api & json_schema
    let oa_2 = r#"{"openapi":"3.0.3","components":{"schemas":{"A":{"type":"object"},"B":{"type":"object"}}}}"#;
    let oa_3 = r#"{"openapi":"3.0.3","components":{"schemas":{"A":{"type":"object"},"B":{"type":"object"},"C":{"type":"object"}}}}"#;
    assert_node_boundary(SourceFormat::OpenApi, oa_2, oa_3, 2);

    let js_2 = r##"{"title":"Root","type":"object","properties":{"id":{"type":"string"}},"$defs":{"A":{"type":"object"}}}"##;
    let js_3 = r##"{"title":"Root","type":"object","properties":{"id":{"type":"string"}},"$defs":{"A":{"type":"object"},"B":{"type":"object"}}}"##;
    assert_node_boundary(SourceFormat::JsonSchema, js_2, js_3, 2);

    // 3. graphql_sdl & protobuf
    assert_node_boundary(
        SourceFormat::GraphqlSdl,
        "type A { id: ID! }\ntype B { id: ID! }",
        "type A { id: ID! }\ntype B { id: ID! }\ntype C { id: ID! }",
        2,
    );
    assert_node_boundary(
        SourceFormat::Protobuf,
        "syntax = \"proto3\";\nmessage A { string id = 1; }\nmessage B { string id = 1; }",
        "syntax = \"proto3\";\nmessage A { string id = 1; }\nmessage B { string id = 1; }\nmessage C { string id = 1; }",
        2,
    );

    let mut proto_nest = RenderLimits::default();
    proto_nest.max_nesting_depth = 2;
    let ok_proto = "syntax = \"proto3\"; message A { message B { string x = 1; } }";
    let deep_proto = "syntax = \"proto3\"; message A { message B { message C { string x = 1; } } }";
    assert!(convert_source_with_limits(SourceFormat::Protobuf, ok_proto, &proto_nest).is_ok());
    assert_eq!(
        convert_source_with_limits(SourceFormat::Protobuf, deep_proto, &proto_nest)
            .unwrap_err()
            .code(),
        "limit_exceeded"
    );

    // 4. cargo_metadata, go_mod_graph, package_lock
    let cargo_2 = r#"{"packages":[{"name":"a","version":"0.1.0","id":"a#0.1.0"},{"name":"b","version":"0.1.0","id":"b#0.1.0"}]}"#;
    let cargo_3 = r#"{"packages":[{"name":"a","version":"0.1.0","id":"a#0.1.0"},{"name":"b","version":"0.1.0","id":"b#0.1.0"},{"name":"c","version":"0.1.0","id":"c#0.1.0"}]}"#;
    assert_node_boundary(SourceFormat::CargoMetadata, cargo_2, cargo_3, 2);

    assert_node_boundary(
        SourceFormat::GoModGraph,
        "example.com/a example.com/b@v1.0.0",
        "example.com/a example.com/b@v1.0.0\nexample.com/a example.com/c@v1.0.0",
        2,
    );

    let npm_2 = r#"{"name":"app","version":"1.0.0","lockfileVersion":3,"packages":{"":{"name":"app","version":"1.0.0"},"node_modules/a":{"version":"1.0.0"}}}"#;
    let npm_3 = r#"{"name":"app","version":"1.0.0","lockfileVersion":3,"packages":{"":{"name":"app","version":"1.0.0"},"node_modules/a":{"version":"1.0.0"},"node_modules/b":{"version":"1.0.0"}}}"#;
    assert_node_boundary(SourceFormat::PackageLock, npm_2, npm_3, 2);

    // 5. markdown_outline & json
    assert_node_boundary(
        SourceFormat::MarkdownOutline,
        "# Root\n- A",
        "# Root\n- A\n- B",
        2,
    );
    let mut md_nest = RenderLimits::default();
    md_nest.max_nesting_depth = 2;
    assert!(
        convert_source_with_limits(SourceFormat::MarkdownOutline, "# R\n- L1\n  - L2", &md_nest)
            .is_ok()
    );
    assert_eq!(
        convert_source_with_limits(
            SourceFormat::MarkdownOutline,
            "# R\n- L1\n  - L2\n    - L3",
            &md_nest,
        )
        .unwrap_err()
        .code(),
        "limit_exceeded"
    );

    assert_node_boundary(SourceFormat::Json, "[1, 2]", "[1, 2, 3]", 3);
    let mut json_nest = RenderLimits::default();
    json_nest.max_nesting_depth = 2;
    assert!(convert_source_with_limits(SourceFormat::Json, r#"{"a":[1]}"#, &json_nest).is_ok());
    assert_eq!(
        convert_source_with_limits(SourceFormat::Json, r#"{"a":{"b":{"c":1}}}"#, &json_nest)
            .unwrap_err()
            .code(),
        "limit_exceeded"
    );

    // 6. Two-stage convert_and_render_source_with_limits does not double-count exact max_nodes.
    #[cfg(feature = "dot")]
    {
        let mut two_stage_limits = RenderLimits::default();
        two_stage_limits.max_nodes = 2;
        let (_conv, svg) = convert_and_render_source_with_limits(
            SourceFormat::CargoMetadata,
            cargo_2,
            &DiagramRenderOptions::default(),
            &two_stage_limits,
        )
        .unwrap();
        assert!(svg.starts_with("<svg"));
    }
    #[cfg(feature = "mermaid")]
    {
        let mut two_stage_limits = RenderLimits::default();
        two_stage_limits.max_nodes = 2;
        let (_conv, svg) = convert_and_render_source_with_limits(
            SourceFormat::SqlDdl,
            "CREATE TABLE a (id INT PRIMARY KEY);\nCREATE TABLE b (id INT PRIMARY KEY);",
            &DiagramRenderOptions::default(),
            &two_stage_limits,
        )
        .unwrap();
        assert!(svg.starts_with("<svg"));
    }
}

#[cfg(all(feature = "mermaid", feature = "dot"))]
#[test]
fn all_asset_source_fixtures_transpile_and_render() {
    use charts_rs::{DiagramRenderOptions, RenderLimits, convert_and_render_source_with_limits};

    const CASES: &[(SourceFormat, &str, &str)] = &[
        (
            SourceFormat::SqlDdl,
            "asset/sources/sql_ddl.sql",
            "asset/sources/sql_ddl.svg",
        ),
        (
            SourceFormat::MarkdownOutline,
            "asset/sources/markdown_outline.md",
            "asset/sources/markdown_outline.svg",
        ),
        (
            SourceFormat::Json,
            "asset/sources/json_hierarchy.json",
            "asset/sources/json_hierarchy.svg",
        ),
        (
            SourceFormat::OpenApi,
            "asset/sources/open_api.json",
            "asset/sources/open_api.svg",
        ),
        (
            SourceFormat::JsonSchema,
            "asset/sources/json_schema.json",
            "asset/sources/json_schema.svg",
        ),
        (
            SourceFormat::GraphqlSdl,
            "asset/sources/graphql_sdl.graphql",
            "asset/sources/graphql_sdl.svg",
        ),
        (
            SourceFormat::Protobuf,
            "asset/sources/protobuf.proto",
            "asset/sources/protobuf.svg",
        ),
        (
            SourceFormat::CargoMetadata,
            "asset/sources/cargo_metadata.json",
            "asset/sources/cargo_metadata.svg",
        ),
        (
            SourceFormat::GoModGraph,
            "asset/sources/go_mod_graph.txt",
            "asset/sources/go_mod_graph.svg",
        ),
        (
            SourceFormat::PackageLock,
            "asset/sources/package_lock.json",
            "asset/sources/package_lock.svg",
        ),
    ];

    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let opts = DiagramRenderOptions::default();
    let limits = RenderLimits::default();
    for &(fmt, rel_in, rel_svg) in CASES {
        let input = std::fs::read_to_string(root.join(rel_in))
            .unwrap_or_else(|e| panic!("failed to read {rel_in}: {e}"));
        let (_converted, svg) = convert_and_render_source_with_limits(fmt, &input, &opts, &limits)
            .unwrap_or_else(|e| panic!("failed to convert/render {rel_in}: {e}"));
        assert!(svg.starts_with("<svg"), "{rel_in} did not render SVG");

        let on_disk = std::fs::read_to_string(root.join(rel_svg))
            .unwrap_or_else(|e| panic!("failed to read {rel_svg}: {e}"));
        assert!(
            on_disk.starts_with("<svg"),
            "{rel_svg} on disk does not start with <svg"
        );
        assert_eq!(
            svg, on_disk,
            "{rel_svg} drifted from current renderer output"
        );
    }
}

#[test]
fn package_lock_link_only_or_non_object_entries_return_no_packages() {
    use charts_rs::Error;

    for raw in [
        r#"{"lockfileVersion": 3, "packages": {"node_modules/a": {"link": true}}}"#,
        r#"{"lockfileVersion": 1, "dependencies": {"a": "not-an-object"}}"#,
    ] {
        let err = charts_rs::convert_source(SourceFormat::PackageLock, raw).unwrap_err();
        match err {
            Error::Diagram { language, code, .. } => {
                assert_eq!(language, "package_lock");
                assert_eq!(code, "no_packages");
            }
            other => panic!("expected Error::Diagram, got {other:?}"),
        }
    }
}
