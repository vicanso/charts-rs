#![cfg(feature = "dbml")]
mod common;

use charts_rs::{
    Chart, Color, DbmlChart, DiagramLanguage, DiagramRenderOptions, Error, RenderLimits,
    SketchConfig, THEME_DARK, THEME_GRAFANA, THEME_SHADCN, dbml_to_svg, dbml_to_svg_with_theme,
    dbml_validate, diagram_to_svg, diagram_to_svg_with_theme, list_diagram_languages, list_themes,
    render_diagram, render_diagram_with_limits, validate_diagram,
};

fn assert_valid_svg(svg: &str) {
    assert!(svg.starts_with("<svg"), "expected <svg root: {svg}");
    assert!(svg.ends_with("</svg>"), "expected </svg> end: {svg}");
    assert!(!svg.contains("NaN"), "SVG contains NaN: {svg}");
    assert!(!svg.contains("inf"), "SVG contains inf: {svg}");
    assert!(
        !svg.contains("<foreignObject"),
        "pure SVG must not emit foreignObject"
    );
}

#[test]
fn dbml_all_ten_builtin_themes() {
    let src = r#"
Project store {
  database_type: 'PostgreSQL'
}

Enum status {
  draft
  published
}

Table authors [headercolor: #3498DB] {
  id int [pk, increment]
  name varchar(100) [not null]
}

Table posts {
  id int [pk, increment]
  author_id int [not null, ref: > authors.id]
  state status [not null, default: 'draft']
}
"#;
    let themes = list_themes();
    assert_eq!(themes.len(), 10, "expected 10 built-in themes: {themes:?}");
    let light_svg = dbml_to_svg_with_theme(src, "light").unwrap();
    let dark_svg = dbml_to_svg_with_theme(src, THEME_DARK).unwrap();
    assert_ne!(light_svg, dark_svg, "light and dark themes must differ");

    for theme in themes {
        let svg = dbml_to_svg_with_theme(src, theme).unwrap();
        assert_valid_svg(&svg);
        assert!(svg.contains("authors"), "{theme}: missing authors");
        assert!(svg.contains("posts"), "{theme}: missing posts");
        assert!(svg.contains("author_id"), "{theme}: missing author_id");
    }

    let bad = dbml_to_svg_with_theme(src, "nonexistent_theme").unwrap_err();
    assert_eq!(bad.code(), "params");
}

#[test]
fn dbml_snapshots_and_deterministic_svg() {
    let ecommerce = DbmlChart::from_json(include_str!("../asset/dbml_chart/ecommerce.json"))
        .unwrap()
        .svg()
        .unwrap();
    assert_valid_svg(&ecommerce);
    common::assert_snapshot!("dbml_chart/ecommerce.svg", ecommerce);

    let saas = DbmlChart::from_json(include_str!("../asset/dbml_chart/saas_rbac.json"))
        .unwrap()
        .svg()
        .unwrap();
    assert_valid_svg(&saas);
    common::assert_snapshot!("dbml_chart/saas_rbac.svg", saas);

    // Determinism check: repeated renders produce identical SVG bytes.
    let again = DbmlChart::from_json(include_str!("../asset/dbml_chart/ecommerce.json"))
        .unwrap()
        .svg()
        .unwrap();
    assert_eq!(ecommerce, again);
}

#[test]
fn dbml_builder_json_sketch_compact_and_chart_trait() {
    let src = r#"
Table users {
  id int [pk, increment]
  email varchar(255) [unique, not null]
}
Table sessions {
  id uuid [pk]
  user_id int [not null, ref: > users.id]
}
"#;
    let default_chart = DbmlChart::new(src);
    assert!(!default_chart.allow_links, "allow_links must default false");
    assert_eq!(default_chart.width, 0.0);
    assert_eq!(default_chart.height, 0.0);
    assert_valid_svg(&default_chart.svg().unwrap());

    // Chart trait object
    let boxed: Box<dyn Chart> = Box::new(default_chart.clone());
    assert_valid_svg(&boxed.svg().unwrap());

    // from_json with explicit title, sizing, background, sketch, compact
    let json = serde_json::json!({
        "source": src,
        "theme": THEME_SHADCN,
        "width": 640,
        "height": 420,
        "title_text": "Session Model",
        "sub_title_text": "Auth tables",
        "background_color": "#0f172a",
        "font_family": "sans-serif",
        "compact": true,
        "sketch": true,
        "allow_links": false,
        "margin": { "left": 12, "top": 12, "right": 12, "bottom": 12 }
    })
    .to_string();
    let parsed = DbmlChart::from_json(&json).unwrap();
    assert!(!parsed.allow_links);
    assert!(parsed.compact);
    assert!(parsed.sketch.is_some());
    let svg_sketch_a = parsed.svg().unwrap();
    let svg_sketch_b = parsed.svg().unwrap();
    assert_valid_svg(&svg_sketch_a);
    assert_eq!(
        svg_sketch_a, svg_sketch_b,
        "sketch mode must be deterministic"
    );
    assert!(svg_sketch_a.contains("Session Model"));
    assert!(svg_sketch_a.contains("Auth tables"));
    assert!(svg_sketch_a.to_ascii_lowercase().contains("#0f172a"));
    assert!(svg_sketch_a.contains("viewBox="));

    // Chart::from_json via trait
    let trait_from_json: DbmlChart = Chart::from_json(&json).unwrap();
    assert_eq!(trait_from_json.svg().unwrap(), svg_sketch_a);
}

#[test]
fn dbml_diagram_lang_api_validation_options_and_mismatches() {
    let langs = list_diagram_languages();
    let dbml_info = langs
        .iter()
        .find(|l| l.language == DiagramLanguage::Dbml)
        .expect("Dbml must be listed in list_diagram_languages()");
    assert_eq!(dbml_info.slug, "dbml");
    assert!(dbml_info.markdown_fences.contains(&"dbml"));
    assert!(dbml_info.file_extensions.contains(&".dbml"));
    assert!(validate_diagram(DiagramLanguage::Dbml, dbml_info.minimal_example).valid);
    assert_valid_svg(&diagram_to_svg(DiagramLanguage::Dbml, dbml_info.minimal_example).unwrap());

    let src = r#"
Table orgs [headercolor: #3498DB] {
  id int [pk]
  name varchar(100) [not null]
}
Table members {
  id int [pk]
  org_id int [not null, ref: > orgs.id]
}
"#;
    let val = validate_diagram(DiagramLanguage::Dbml, src);
    assert!(val.valid, "{:?}", val.issues);
    assert!(val.issues.is_empty());

    let mut opts = DiagramRenderOptions::default();
    opts.theme = Some(THEME_GRAFANA.to_string());
    opts.width = Some(520.0);
    opts.height = Some(360.0);
    opts.background_color = Some(Color::from("#1e293b"));
    opts.font_family = Some("sans-serif".to_string());
    opts.compact = true;
    opts.sketch = Some(SketchConfig::default());
    let svg = render_diagram(DiagramLanguage::Dbml, src, &opts).unwrap();
    assert_valid_svg(&svg);
    assert!(svg.to_ascii_lowercase().contains("#1e293b"));

    let themed = diagram_to_svg_with_theme(DiagramLanguage::Dbml, src, THEME_DARK).unwrap();
    assert_valid_svg(&themed);

    // Resource limits enforced cleanly
    let mut limits = RenderLimits::default();
    limits.max_diagram_source = 10;
    let err = render_diagram_with_limits(
        DiagramLanguage::Dbml,
        src,
        &DiagramRenderOptions::default(),
        &limits,
    )
    .unwrap_err();
    assert_eq!(err.code(), "limit_exceeded");

    // Cross-language mismatches never auto-switch
    let mismatches = [
        ("erDiagram\n  A ||--o{ B : has", "mermaid"),
        ("flowchart LR\n  A --> B", "mermaid"),
        ("digraph G {\n  A -> B;\n}", "dot"),
        ("@startuml\nAlice -> Bob\n@enduml", "plantuml"),
        ("workspace {\n  model {}\n}", "c4"),
    ];
    for (bad_src, expected_lang) in mismatches {
        let v = validate_diagram(DiagramLanguage::Dbml, bad_src);
        assert!(!v.valid, "should reject mismatch: {bad_src}");
        assert_eq!(v.issues[0].code, "language_mismatch", "src={bad_src}");
        let sugg = v.issues[0].suggestion.as_deref().unwrap_or("");
        assert!(
            sugg.contains(expected_lang),
            "suggestion `{sugg}` missing `{expected_lang}`"
        );
    }
}

#[test]
fn dbml_full_subset_constructs_and_edge_cases() {
    let src = r#"
// Leading single-line comment
/* Multi-line
   comment */
Project "Analytics Core" {
  database_type: 'PostgreSQL'
  Note: '''
    Multi-line project note
    describing analytics warehouse.
  '''
}

Enum "public"."event_kind" {
  click [note: 'User click event']
  "page view"
  'purchase'
}

Table "public"."accounts" as acct [headercolor: #0EA5E9, note: 'Accounts'] {
  "id" bigint [pk, increment]
  "note" text [null]
  "indexes" jsonb [default: '{}']
  "amount" decimal(10, 2) [not null, default: -1.5]
  "created_at" timestamp with time zone [default: `now()`]
  "parent_id" bigint [null, ref: > acct.id]
  "tags" varchar(64)[]
}

Table profiles {
  account_id bigint [pk, ref: - public.accounts.id]
  primary_tag_id bigint [unique, ref: > tags.id]
  bio text
}

Table items {
  id bigint [pk]
  other_id bigint
  kind public.event_kind [not null]
  Note {
    '''
      Table-level note block
    '''
  }
  indexes {
    (`lower(bio)`) [name: 'idx_lower', unique]
    (id, other_id) [pk]
  }
}

Table tags {
  id bigint [pk]
  slug varchar(64) [unique]
}

Ref: acct.id <> tags.id
Ref fk_items_acct: items.(id, other_id) > public.accounts.(id, parent_id) [delete: set null, update: cascade]

Ref grouped_ref {
  items.other_id < profiles.account_id [delete: restrict, update: no action]
}

TableGroup "Core" [color: #8B5CF6] {
  public.accounts
  profiles
}

Note sticky_note {
  '''
    Line one of sticky note
    Line two of sticky note
  '''
}
"#;
    dbml_validate(src).unwrap();
    let svg = dbml_to_svg(src).unwrap();
    assert_valid_svg(&svg);
    for expected in [
        "Analytics Core",
        "public.accounts (acct)",
        "decimal(10, 2)",
        "timestamp with time zone",
        "varchar(64)[]",
        "PK, FK",
        "FK, UK",
        "click",
        "page view",
        "sticky_note",
        "#0EA5E9",
    ] {
        assert!(svg.contains(expected), "missing `{expected}` in SVG");
    }

    // Isolated tables with 0 relationships render cleanly.
    let isolated = "Table standalone_a { id int [pk] }\nTable standalone_b { code varchar(10) }";
    assert_valid_svg(&dbml_to_svg(isolated).unwrap());

    // Minimal one-line Ref without explicit Table blocks auto-creates entity stubs.
    let ref_only = "Ref: orders.customer_id > customers.id";
    let ref_svg = dbml_to_svg(ref_only).unwrap();
    assert_valid_svg(&ref_svg);
    assert!(ref_svg.contains("orders") && ref_svg.contains("customers"));

    // Allman brace style (brace on next line) + trailing commas inside [...]
    let allman = r#"
Table users
{
  id int [
    pk,
    increment,
  ]
  name varchar(80) [not null,]
}
"#;
    assert_valid_svg(&dbml_to_svg(allman).unwrap());
}

#[test]
fn dbml_negative_out_of_subset_and_malformed_fixtures() {
    struct NegCase {
        name: &'static str,
        src: &'static str,
        expected_line: Option<usize>,
        expected_code: &'static str,
    }

    let cases = [
        NegCase {
            name: "empty_string",
            src: "   \n\t ",
            expected_line: None,
            expected_code: "syntax_error",
        },
        NegCase {
            name: "comments_only",
            src: "// just a comment\n/* another */\n",
            expected_line: None,
            expected_code: "syntax_error",
        },
        NegCase {
            name: "project_only_no_entities",
            src: "Project empty_proj {\n  database_type: 'PostgreSQL'\n}",
            expected_line: None,
            expected_code: "syntax_error",
        },
        NegCase {
            name: "sql_ddl_create_table",
            src: "CREATE TABLE users (\n  id INT PRIMARY KEY\n);",
            expected_line: Some(1),
            expected_code: "unsupported_syntax",
        },
        NegCase {
            name: "sql_select",
            src: "SELECT * FROM users;",
            expected_line: Some(1),
            expected_code: "unsupported_syntax",
        },
        NegCase {
            name: "mermaid_er_mismatch",
            src: "erDiagram\n  USER ||--o{ ORDER : places",
            expected_line: Some(1),
            expected_code: "language_mismatch",
        },
        NegCase {
            name: "dot_mismatch",
            src: "digraph G {\n  A -> B;\n}",
            expected_line: Some(1),
            expected_code: "language_mismatch",
        },
        NegCase {
            name: "plantuml_mismatch",
            src: "@startuml\nAlice -> Bob\n@enduml",
            expected_line: Some(1),
            expected_code: "language_mismatch",
        },
        NegCase {
            name: "table_partial_unsupported",
            src: "TablePartial base_cols {\n  id int [pk]\n}\nTable users {\n  ~base_cols\n}",
            expected_line: Some(1),
            expected_code: "unsupported_syntax",
        },
        NegCase {
            name: "tilde_partial_inside_table",
            src: "Table users {\n  id int [pk]\n  ~timestamps\n}",
            expected_line: Some(3),
            expected_code: "unsupported_syntax",
        },
        NegCase {
            name: "records_unsupported",
            src: "Table users { id int [pk] }\nRecords users(id) {\n  1\n}",
            expected_line: Some(2),
            expected_code: "unsupported_syntax",
        },
        NegCase {
            name: "checks_block_unsupported",
            src: "Table users {\n  age int\n  checks {\n    `age >= 0`\n  }\n}",
            expected_line: Some(3),
            expected_code: "unsupported_syntax",
        },
        NegCase {
            name: "unknown_top_level_keyword",
            src: "Table users { id int [pk] }\nView active_users {\n  id int\n}",
            expected_line: Some(2),
            expected_code: "syntax_error",
        },
        NegCase {
            name: "hash_comment_rejected",
            src: "# shell comment\nTable users { id int [pk] }",
            expected_line: Some(1),
            expected_code: "syntax_error",
        },
        NegCase {
            name: "stray_closing_brace",
            src: "Table users { id int [pk] }\n}",
            expected_line: Some(2),
            expected_code: "syntax_error",
        },
        NegCase {
            name: "unclosed_table_brace",
            src: "Table users {\n  id int [pk]\n",
            expected_line: Some(1),
            expected_code: "syntax_error",
        },
        NegCase {
            name: "unclosed_block_comment",
            src: "Table users { id int [pk] }\n/* oops\nnever closed",
            expected_line: Some(2),
            expected_code: "syntax_error",
        },
        NegCase {
            name: "unclosed_string_literal",
            src: "Table users {\n  name varchar [note: 'unterminated]\n}",
            expected_line: Some(2),
            expected_code: "syntax_error",
        },
        NegCase {
            name: "unclosed_column_brackets",
            src: "Table users {\n  id int [pk\n}",
            expected_line: Some(2),
            expected_code: "syntax_error",
        },
        NegCase {
            name: "missing_column_type",
            src: "Table users {\n  id\n}",
            expected_line: Some(2),
            expected_code: "syntax_error",
        },
        NegCase {
            name: "unbracketed_sql_primary_key",
            src: "Table users {\n  id int PRIMARY KEY\n}",
            expected_line: Some(2),
            expected_code: "syntax_error",
        },
        NegCase {
            name: "unbracketed_pk",
            src: "Table users {\n  id int pk\n}",
            expected_line: Some(2),
            expected_code: "syntax_error",
        },
        NegCase {
            name: "unknown_column_setting",
            src: "Table users {\n  id int [autoincrement_magic]\n}",
            expected_line: Some(2),
            expected_code: "unsupported_syntax",
        },
        NegCase {
            name: "invalid_headercolor",
            src: "Table users [headercolor: not_a_color] {\n  id int [pk]\n}",
            expected_line: Some(1),
            expected_code: "syntax_error",
        },
        NegCase {
            name: "ref_invalid_arrow_operator",
            src: "Table a { id int [pk] }\nTable b { a_id int }\nRef: b.a_id -> a.id",
            expected_line: Some(3),
            expected_code: "syntax_error",
        },
        NegCase {
            name: "ref_missing_column",
            src: "Table a { id int }\nTable b { id int }\nRef: a > b",
            expected_line: Some(3),
            expected_code: "syntax_error",
        },
        NegCase {
            name: "ref_missing_colon",
            src: "Table a { id int }\nTable b { id int }\nRef a.id > b.id",
            expected_line: Some(3),
            expected_code: "syntax_error",
        },
        NegCase {
            name: "ref_composite_arity_mismatch",
            src: "Table a { x int\n y int }\nTable b { z int }\nRef: a.(x, y) > b.(z)",
            expected_line: Some(4),
            expected_code: "syntax_error",
        },
        NegCase {
            name: "duplicate_table",
            src: "Table users { id int }\nTable users { name text }",
            expected_line: Some(2),
            expected_code: "syntax_error",
        },
        NegCase {
            name: "duplicate_column",
            src: "Table users {\n  id int\n  id bigint\n}",
            expected_line: Some(3),
            expected_code: "syntax_error",
        },
        NegCase {
            name: "singular_index_typo",
            src: "Table users {\n  email varchar\n  index {\n    email\n  }\n}",
            expected_line: Some(3),
            expected_code: "syntax_error",
        },
        NegCase {
            name: "standalone_ref_inside_table",
            src: "Table users {\n  id int [pk]\n  Ref: a.id > users.id\n}",
            expected_line: Some(3),
            expected_code: "syntax_error",
        },
        NegCase {
            name: "invalid_referential_action",
            src: "Ref: a.id > b.id [delete: obliterate]",
            expected_line: Some(1),
            expected_code: "syntax_error",
        },
    ];

    for case in &cases {
        let err = dbml_validate(case.src).expect_err(&format!("{} must fail", case.name));
        match &err {
            Error::Diagram {
                language,
                line,
                code,
                message,
                suggestion,
            } => {
                assert_eq!(*language, "dbml", "{}: wrong language", case.name);
                assert_eq!(
                    *line, case.expected_line,
                    "{}: wrong line ({err})",
                    case.name
                );
                assert_eq!(
                    *code, case.expected_code,
                    "{}: wrong code ({err})",
                    case.name
                );
                assert!(!message.is_empty(), "{}: empty message", case.name);
                assert!(
                    suggestion.as_ref().is_some_and(|s| !s.is_empty()),
                    "{}: missing suggestion ({err})",
                    case.name
                );
            }
            other => panic!("{}: expected Error::Diagram, got {other:?}", case.name),
        }
        // Also ensure render() fails identically.
        assert!(
            dbml_to_svg(case.src).is_err(),
            "{}: svg() must fail",
            case.name
        );
    }
}

#[test]
fn dbml_llm_corpus_fifty_five_fixtures_pass_rate() {
    let fixtures: [(&str, &str); 55] = [
        (
            "01_blog_basic",
            r#"
Table users {
  id integer [primary key]
  username varchar
  role varchar
  created_at timestamp
}
Table posts {
  id integer [primary key]
  title varchar
  body text [note: 'Content of the post']
  user_id integer [ref: > users.id]
  status varchar
  created_at timestamp
}
Table follows {
  following_user_id integer [ref: > users.id]
  followed_user_id integer [ref: > users.id]
  created_at timestamp
}
"#,
        ),
        (
            "02_ecommerce_orders",
            r#"
Project ecommerce { database_type: 'PostgreSQL' }
Enum order_status { pending; paid; fulfilled; refunded }
Table customers { id bigint [pk, increment]; email varchar(255) [unique, not null] }
Table orders { id bigint [pk, increment]; customer_id bigint [not null, ref: > customers.id]; status order_status [default: 'pending']; total decimal(10, 2) }
Table order_items { id bigint [pk]; order_id bigint [ref: > orders.id]; sku varchar(64); qty int }
"#,
        ),
        (
            "03_saas_multi_tenant",
            r#"
Table tenants { id uuid [pk]; name varchar(120) [not null] }
Table workspaces { id uuid [pk]; tenant_id uuid [not null, ref: > tenants.id]; slug varchar(80) }
Table memberships {
  workspace_id uuid [pk, ref: > workspaces.id]
  user_id uuid [pk, ref: > users.id]
  role varchar(32) [not null, default: 'member']
}
Table users { id uuid [pk]; email varchar(255) [unique, not null] }
"#,
        ),
        (
            "04_stripe_billing",
            r#"
Enum sub_status { trialing; active; past_due; canceled }
Table accounts { id varchar(32) [pk]; name varchar(150) }
Table plans { id varchar(32) [pk]; amount_cents int [not null]; interval varchar(16) }
Table subscriptions {
  id varchar(32) [pk]
  account_id varchar(32) [not null, ref: > accounts.id]
  plan_id varchar(32) [not null, ref: > plans.id]
  status sub_status [not null]
}
Table invoices {
  id varchar(32) [pk]
  subscription_id varchar(32) [ref: > subscriptions.id]
  amount_due int
  paid bool [default: false]
}
"#,
        ),
        (
            "05_rbac_iam",
            r#"
Table auth.users { id int [pk, increment]; email varchar(255) [unique] }
Table auth.roles { id int [pk, increment]; name varchar(64) [unique] }
Table auth.permissions { id int [pk, increment]; code varchar(128) [unique] }
Table auth.user_roles {
  user_id int [pk, ref: > auth.users.id]
  role_id int [pk, ref: > auth.roles.id]
}
Table auth.role_permissions {
  role_id int [pk, ref: > auth.roles.id]
  permission_id int [pk, ref: > auth.permissions.id]
}
"#,
        ),
        (
            "06_healthcare_ehr",
            r#"
Table patients { id uuid [pk]; mrn varchar(32) [unique, not null]; dob date }
Table providers { id uuid [pk]; npi varchar(20) [unique]; specialty varchar(80) }
Table appointments {
  id uuid [pk]
  patient_id uuid [not null, ref: > patients.id]
  provider_id uuid [not null, ref: > providers.id]
  scheduled_at timestamptz [not null]
}
Table clinical_notes {
  id uuid [pk]
  appointment_id uuid [unique, ref: - appointments.id]
  summary text
}
"#,
        ),
        (
            "07_fintech_ledger",
            r#"
Enum entry_side { debit; credit }
Table ledger_accounts { id bigint [pk, increment]; code varchar(32) [unique]; currency char(3) [not null] }
Table journal_entries { id bigint [pk, increment]; reference varchar(64); posted_at timestamp [default: `now()`] }
Table ledger_lines {
  id bigint [pk, increment]
  entry_id bigint [not null, ref: > journal_entries.id]
  account_id bigint [not null, ref: > ledger_accounts.id]
  side entry_side [not null]
  amount numeric(18, 4) [not null]
}
"#,
        ),
        (
            "08_university_lms",
            r#"
Table departments { id int [pk]; code varchar(12) [unique] }
Table instructors { id int [pk]; dept_id int [ref: > departments.id]; name varchar(100) }
Table courses { id int [pk]; dept_id int [ref: > departments.id]; instructor_id int [ref: > instructors.id]; title varchar(150) }
Table students { id int [pk]; email varchar(200) [unique] }
Table enrollments {
  course_id int [pk, ref: > courses.id]
  student_id int [pk, ref: > students.id]
  grade varchar(4)
}
"#,
        ),
        (
            "09_social_network",
            r#"
Table users { id bigint [pk]; handle varchar(50) [unique] }
Table posts { id bigint [pk]; author_id bigint [ref: > users.id]; content text }
Table comments {
  id bigint [pk]
  post_id bigint [ref: > posts.id]
  author_id bigint [ref: > users.id]
  parent_comment_id bigint [null, ref: > comments.id]
}
Table likes { user_id bigint [pk, ref: > users.id]; post_id bigint [pk, ref: > posts.id] }
"#,
        ),
        (
            "10_chat_messaging",
            r#"
Table users { id uuid [pk]; display_name varchar(80) }
Table channels { id uuid [pk]; name varchar(80); is_private boolean [default: false] }
Table channel_members { channel_id uuid [pk, ref: > channels.id]; user_id uuid [pk, ref: > users.id] }
Table messages {
  id uuid [pk]
  channel_id uuid [ref: > channels.id]
  sender_id uuid [ref: > users.id]
  body text [not null]
  sent_at timestamp [default: `now()`]
}
"#,
        ),
        (
            "11_rideshare_dispatch",
            r#"
Enum ride_status { requested; matched; in_progress; completed; cancelled }
Table riders { id bigint [pk]; rating decimal(3, 2) }
Table drivers { id bigint [pk]; license_no varchar(40) [unique] }
Table vehicles { id bigint [pk]; driver_id bigint [ref: > drivers.id]; plate varchar(20) [unique] }
Table trips {
  id bigint [pk]
  rider_id bigint [ref: > riders.id]
  driver_id bigint [null, ref: > drivers.id]
  status ride_status [not null]
  fare decimal(8, 2)
}
"#,
        ),
        (
            "12_warehouse_logistics",
            r#"
Table warehouses { id int [pk]; region varchar(40) }
Table skus { id int [pk]; code varchar(64) [unique] }
Table inventory {
  warehouse_id int [pk, ref: > warehouses.id]
  sku_id int [pk, ref: > skus.id]
  qty int [not null, default: 0]
}
Table shipments { id bigint [pk]; origin_id int [ref: > warehouses.id]; destination_id int [ref: > warehouses.id] }
"#,
        ),
        (
            "13_hotel_booking",
            r#"
Table hotels { id int [pk]; name varchar(140); city varchar(80) }
Table rooms { id int [pk]; hotel_id int [ref: > hotels.id]; room_number varchar(16); nightly_rate decimal(9, 2) }
Table guests { id int [pk]; email varchar(255) [unique] }
Table reservations {
  id int [pk]
  room_id int [ref: > rooms.id]
  guest_id int [ref: > guests.id]
  check_in date [not null]
  check_out date [not null]
}
"#,
        ),
        (
            "14_airline_flights",
            r#"
Table airports { code char(3) [pk]; city varchar(80) }
Table flights {
  id bigint [pk]
  flight_no varchar(12) [not null]
  origin char(3) [ref: > airports.code]
  dest char(3) [ref: > airports.code]
}
Table tickets { id bigint [pk]; flight_id bigint [ref: > flights.id]; passenger_name varchar(120); seat varchar(6) }
"#,
        ),
        (
            "15_music_streaming",
            r#"
Table artists { id bigint [pk]; name varchar(150) [not null] }
Table albums { id bigint [pk]; artist_id bigint [ref: > artists.id]; title varchar(200); released_year int }
Table tracks { id bigint [pk]; album_id bigint [ref: > albums.id]; title varchar(200); duration_sec int }
Table playlists { id bigint [pk]; title varchar(150) }
Table playlist_tracks {
  playlist_id bigint [pk, ref: > playlists.id]
  track_id bigint [pk, ref: > tracks.id]
  position int [not null]
}
"#,
        ),
        (
            "16_feature_flags",
            r#"
Table environments { id int [pk]; key varchar(32) [unique] }
Table flags { id int [pk]; key varchar(100) [unique]; default_enabled bool [default: false] }
Table flag_rules {
  id int [pk]
  flag_id int [ref: > flags.id]
  env_id int [ref: > environments.id]
  rollout_pct int [default: 0]
  indexes { (flag_id, env_id) [unique] }
}
"#,
        ),
        (
            "17_support_ticketing",
            r#"
Enum priority { low; normal; high; urgent }
Table orgs { id int [pk]; name varchar(100) }
Table agents { id int [pk]; email varchar(200) [unique] }
Table tickets {
  id bigint [pk]
  org_id int [ref: > orgs.id]
  assignee_id int [null, ref: > agents.id]
  priority priority [default: 'normal']
  subject varchar(255)
}
Table ticket_events { id bigint [pk]; ticket_id bigint [ref: > tickets.id]; payload jsonb }
"#,
        ),
        (
            "18_crm_pipeline",
            r#"
Table companies { id bigint [pk]; domain varchar(150) [unique] }
Table contacts { id bigint [pk]; company_id bigint [ref: > companies.id]; email varchar(255) }
Table deals {
  id bigint [pk]
  company_id bigint [ref: > companies.id]
  owner_contact_id bigint [ref: > contacts.id]
  stage varchar(40)
  amount decimal(12, 2)
}
"#,
        ),
        (
            "19_iot_telemetry",
            r#"
Table devices { id uuid [pk]; serial varchar(64) [unique]; firmware varchar(32) }
Table sensors { id uuid [pk]; device_id uuid [ref: > devices.id]; metric varchar(40) }
Table telemetry_points {
  sensor_id uuid [ref: > sensors.id]
  ts timestamp [not null]
  value double precision [not null]
  indexes { (sensor_id, ts) [pk] }
}
Table alerts { id uuid [pk]; device_id uuid [ref: > devices.id]; severity varchar(16) }
"#,
        ),
        (
            "20_food_delivery",
            r#"
Table restaurants { id int [pk]; name varchar(120) }
Table menu_items { id int [pk]; restaurant_id int [ref: > restaurants.id]; name varchar(120); price decimal(8, 2) }
Table couriers { id int [pk]; phone varchar(24) [unique] }
Table deliveries {
  id bigint [pk]
  restaurant_id int [ref: > restaurants.id]
  courier_id int [null, ref: > couriers.id]
  status varchar(30)
}
"#,
        ),
        (
            "21_real_estate_leases",
            r#"
Table properties { id int [pk]; address varchar(255) }
Table units { id int [pk]; property_id int [ref: > properties.id]; unit_no varchar(20) }
Table tenants { id int [pk]; full_name varchar(120) }
Table leases {
  id int [pk]
  unit_id int [ref: > units.id]
  tenant_id int [ref: > tenants.id]
  monthly_rent decimal(10, 2)
}
"#,
        ),
        (
            "22_library_catalog",
            r#"
Table books { isbn varchar(20) [pk]; title varchar(255) }
Table copies { id int [pk]; isbn varchar(20) [ref: > books.isbn]; shelf varchar(20) }
Table members { id int [pk]; card_no varchar(32) [unique] }
Table loans {
  id int [pk]
  copy_id int [ref: > copies.id]
  member_id int [ref: > members.id]
  due_at date [not null]
}
"#,
        ),
        (
            "23_job_board_ats",
            r#"
Table employers { id int [pk]; name varchar(150) }
Table jobs { id int [pk]; employer_id int [ref: > employers.id]; title varchar(150); remote bool }
Table candidates { id int [pk]; email varchar(255) [unique] }
Table applications {
  id int [pk]
  job_id int [ref: > jobs.id]
  candidate_id int [ref: > candidates.id]
  stage varchar(32)
}
"#,
        ),
        (
            "24_analytics_events",
            r#"
Table projects { id uuid [pk]; write_key varchar(64) [unique] }
Table anonymous_users { id varchar(64) [pk]; project_id uuid [ref: > projects.id] }
Table events {
  id uuid [pk]
  project_id uuid [ref: > projects.id]
  user_id varchar(64) [ref: > anonymous_users.id]
  name varchar(120)
  props jsonb
}
"#,
        ),
        (
            "25_crypto_exchange",
            r#"
Table assets { symbol varchar(16) [pk]; decimals int [not null] }
Table wallets { id uuid [pk]; asset_symbol varchar(16) [ref: > assets.symbol]; balance numeric(30, 10) }
Table order_books { id varchar(32) [pk]; base_asset varchar(16) [ref: > assets.symbol]; quote_asset varchar(16) [ref: > assets.symbol] }
Table trade_orders { id uuid [pk]; book_id varchar(32) [ref: > order_books.id]; wallet_id uuid [ref: > wallets.id]; side varchar(4) }
"#,
        ),
        (
            "26_insurance_claims",
            r#"
Table policyholders { id bigint [pk]; ssn_hash varchar(64) [unique] }
Table policies { id bigint [pk]; holder_id bigint [ref: > policyholders.id]; coverage decimal(12, 2) }
Table claims { id bigint [pk]; policy_id bigint [ref: > policies.id]; status varchar(32); amount decimal(12, 2) }
Table claim_payouts { id bigint [pk]; claim_id bigint [ref: > claims.id]; paid_at timestamp }
"#,
        ),
        (
            "27_bug_tracker",
            r#"
Table repositories { id int [pk]; slug varchar(150) [unique] }
Table milestones { id int [pk]; repo_id int [ref: > repositories.id]; title varchar(120) }
Table issues {
  id bigint [pk]
  repo_id int [ref: > repositories.id]
  milestone_id int [null, ref: > milestones.id]
  title varchar(255)
}
Table labels { id int [pk]; repo_id int [ref: > repositories.id]; color char(7) }
Table issue_labels { issue_id bigint [pk, ref: > issues.id]; label_id int [pk, ref: > labels.id] }
"#,
        ),
        (
            "28_cms_localization",
            r#"
Table locales { code varchar(10) [pk]; name varchar(64) }
Table content_items { id uuid [pk]; slug varchar(150) [unique] }
Table translations {
  item_id uuid [pk, ref: > content_items.id]
  locale_code varchar(10) [pk, ref: > locales.code]
  body text [not null]
}
"#,
        ),
        (
            "29_podcast_platform",
            r#"
Table shows { id int [pk]; rss_url varchar(500) [unique] }
Table episodes { id int [pk]; show_id int [ref: > shows.id]; audio_url varchar(500); duration_ms int }
Table listeners { id int [pk]; email varchar(255) [unique] }
Table listens { episode_id int [ref: > episodes.id]; listener_id int [ref: > listeners.id]; progress_ms int }
"#,
        ),
        (
            "30_calendar_scheduling",
            r#"
Table calendars { id uuid [pk]; timezone varchar(64) [not null] }
Table events { id uuid [pk]; calendar_id uuid [ref: > calendars.id]; starts_at timestamptz; ends_at timestamptz }
Table attendees { id uuid [pk]; event_id uuid [ref: > events.id]; email varchar(255); rsvp varchar(16) }
"#,
        ),
        (
            "31_audit_compliance",
            r#"
Table actors { id uuid [pk]; kind varchar(32) }
Table audit_logs {
  id bigint [pk, increment]
  actor_id uuid [ref: > actors.id]
  action varchar(80) [not null]
  target_type varchar(64)
  target_id varchar(64)
  recorded_at timestamp with time zone [default: `now()`]
}
"#,
        ),
        (
            "32_supply_chain_bom",
            r#"
Table parts { id int [pk]; part_no varchar(64) [unique]; weight_g float }
Table bom_edges {
  parent_part_id int [pk, ref: > parts.id]
  child_part_id int [pk, ref: > parts.id]
  quantity decimal(10, 3) [not null]
}
"#,
        ),
        (
            "33_pharmacy_rx",
            r#"
Table drugs { ndc varchar(20) [pk]; generic_name varchar(150) }
Table prescribers { id int [pk]; dea_no varchar(20) [unique] }
Table prescriptions {
  id bigint [pk]
  drug_ndc varchar(20) [ref: > drugs.ndc]
  prescriber_id int [ref: > prescribers.id]
  refills_left int [default: 0]
}
"#,
        ),
        (
            "34_gaming_guilds",
            r#"
Table players { id bigint [pk]; gamer_tag varchar(40) [unique]; xp bigint [default: 0] }
Table guilds { id bigint [pk]; name varchar(60) [unique]; leader_id bigint [ref: - players.id] }
Table guild_members { guild_id bigint [pk, ref: > guilds.id]; player_id bigint [pk, ref: > players.id] }
"#,
        ),
        (
            "35_fitness_workouts",
            r#"
Table athletes { id int [pk]; name varchar(100) }
Table exercises { id int [pk]; muscle_group varchar(40) }
Table workouts { id bigint [pk]; athlete_id int [ref: > athletes.id]; performed_on date }
Table workout_sets {
  id bigint [pk]
  workout_id bigint [ref: > workouts.id]
  exercise_id int [ref: > exercises.id]
  reps int
  weight_kg decimal(6, 2)
}
"#,
        ),
        (
            "36_restaurant_pos",
            r#"
Table dining_tables { id int [pk]; code varchar(12) [unique]; seats int }
Table servers { id int [pk]; name varchar(80) }
Table checks { id bigint [pk]; table_id int [ref: > dining_tables.id]; server_id int [ref: > servers.id]; closed bool }
Table check_items { id bigint [pk]; check_id bigint [ref: > checks.id]; item_name varchar(120); cents int }
"#,
        ),
        (
            "37_parking_garage",
            r#"
Table lots { id int [pk]; name varchar(80) }
Table spots { id int [pk]; lot_id int [ref: > lots.id]; level int; ev_charger bool }
Table parking_sessions { id bigint [pk]; spot_id int [ref: > spots.id]; plate varchar(16); entered_at timestamp }
"#,
        ),
        (
            "38_pet_adoption",
            r#"
Table shelters { id int [pk]; city varchar(80) }
Table pets { id int [pk]; shelter_id int [ref: > shelters.id]; species varchar(30); adopted bool [default: false] }
Table adopters { id int [pk]; email varchar(200) [unique] }
Table adoptions { id int [pk]; pet_id int [unique, ref: - pets.id]; adopter_id int [ref: > adopters.id] }
"#,
        ),
        (
            "39_crowdfunding",
            r#"
Table creators { id int [pk]; name varchar(120) }
Table campaigns { id int [pk]; creator_id int [ref: > creators.id]; goal_cents bigint }
Table rewards { id int [pk]; campaign_id int [ref: > campaigns.id]; min_cents int }
Table pledges { id bigint [pk]; campaign_id int [ref: > campaigns.id]; reward_id int [null, ref: > rewards.id]; amount_cents int }
"#,
        ),
        (
            "40_auction_platform",
            r#"
Table sellers { id int [pk]; rating float }
Table auctions { id bigint [pk]; seller_id int [ref: > sellers.id]; ends_at timestamptz }
Table bidders { id int [pk]; handle varchar(60) [unique] }
Table bids { id bigint [pk]; auction_id bigint [ref: > auctions.id]; bidder_id int [ref: > bidders.id]; amount decimal(12, 2) }
"#,
        ),
        (
            "41_api_gateway_rate_limits",
            r#"
Table consumers { id uuid [pk]; tier varchar(32) }
Table api_keys { id uuid [pk]; consumer_id uuid [ref: > consumers.id]; prefix varchar(12) [unique] }
Table rate_policies { id uuid [pk]; requests_per_min int }
Table route_bindings { key_id uuid [ref: > api_keys.id]; policy_id uuid [ref: > rate_policies.id]; path_pattern varchar(200) }
"#,
        ),
        (
            "42_webhook_delivery",
            r#"
Table endpoints { id uuid [pk]; url varchar(500) [not null]; secret_hash varchar(128) }
Table event_types { name varchar(80) [pk] }
Table subscriptions { endpoint_id uuid [pk, ref: > endpoints.id]; event_type varchar(80) [pk, ref: > event_types.name] }
Table delivery_attempts { id bigint [pk]; endpoint_id uuid [ref: > endpoints.id]; http_status int; attempted_at timestamp }
"#,
        ),
        (
            "43_vector_rag_kb",
            r#"
Table collections { id uuid [pk]; name varchar(100) [unique] }
Table documents { id uuid [pk]; collection_id uuid [ref: > collections.id]; source_uri text }
Table chunks {
  id uuid [pk]
  document_id uuid [ref: > documents.id]
  chunk_index int [not null]
  embedding vector(1536)
  content text
}
"#,
        ),
        (
            "44_prompt_eval_registry",
            r#"
Table prompt_templates { id uuid [pk]; slug varchar(100) [unique] }
Table prompt_versions { id uuid [pk]; template_id uuid [ref: > prompt_templates.id]; semver varchar(24); body text }
Table eval_runs { id uuid [pk]; version_id uuid [ref: > prompt_versions.id]; pass_rate decimal(5, 4) }
"#,
        ),
        (
            "45_ml_model_registry",
            r#"
Table experiments { id int [pk]; name varchar(120) [unique] }
Table runs { id uuid [pk]; experiment_id int [ref: > experiments.id]; params jsonb; metrics jsonb }
Table model_artifacts { id uuid [pk]; run_id uuid [ref: > runs.id]; uri text; stage varchar(24) }
"#,
        ),
        (
            "46_feature_store",
            r#"
Table entities { name varchar(80) [pk]; join_key varchar(80) }
Table feature_views { id int [pk]; entity_name varchar(80) [ref: > entities.name]; ttl_sec int }
Table feature_fields { id int [pk]; view_id int [ref: > feature_views.id]; name varchar(80); dtype varchar(32) }
"#,
        ),
        (
            "47_star_schema_dw",
            r#"
Table dim_date { date_key int [pk]; full_date date; quarter int; year int }
Table dim_store { store_key int [pk]; region varchar(50) }
Table dim_product { product_key int [pk]; category varchar(50) }
Table fact_sales {
  sale_id bigint [pk]
  date_key int [ref: > dim_date.date_key]
  store_key int [ref: > dim_store.store_key]
  product_key int [ref: > dim_product.product_key]
  revenue decimal(14, 2)
}
"#,
        ),
        (
            "48_org_chart_self_ref",
            r#"
Table employees {
  id int [pk, increment]
  name varchar(120) [not null]
  manager_id int [null, ref: > employees.id]
  department varchar(80)
}
"#,
        ),
        (
            "49_cicd_pipelines",
            r#"
Table repos { id int [pk]; full_name varchar(200) [unique] }
Table pipelines { id bigint [pk]; repo_id int [ref: > repos.id]; commit_sha char(40) }
Table jobs { id bigint [pk]; pipeline_id bigint [ref: > pipelines.id]; name varchar(100); status varchar(20) }
Table artifacts { id bigint [pk]; job_id bigint [ref: > jobs.id]; path text; size_bytes bigint }
"#,
        ),
        (
            "50_k8s_cmdb",
            r#"
Table clusters { id uuid [pk]; name varchar(80) [unique]; region varchar(40) }
Table namespaces { id uuid [pk]; cluster_id uuid [ref: > clusters.id]; name varchar(63) }
Table workloads { id uuid [pk]; namespace_id uuid [ref: > namespaces.id]; kind varchar(32); replicas int }
Table services { id uuid [pk]; namespace_id uuid [ref: > namespaces.id]; cluster_ip varchar(45) }
Ref: services.id <> workloads.id
"#,
        ),
        (
            "51_double_quoted_and_backticks",
            r#"
Table "Order Header" as OH [headercolor: #E11D48] {
  `order_id` bigint [pk, increment]
  "customer ref" bigint [not null]
  `total amount` decimal(12, 2) [default: 0]
}
Table "Customer Profile" as CP {
  `id` bigint [pk]
  "full name" varchar(120)
}
Ref: OH."customer ref" > CP.`id`
"#,
        ),
        (
            "52_multi_word_mysql_types",
            r#"
Table legacy_metrics {
  id int unsigned [pk, increment]
  counter bigint unsigned [not null, default: 0]
  ratio double precision [not null]
  label character varying(120)
  ts timestamp without time zone [default: `CURRENT_TIMESTAMP`]
}
"#,
        ),
        (
            "53_standalone_ref_blocks_and_groups",
            r#"
Table a { id int [pk] }
Table b { id int [pk]; a_id int }
Table c { id int [pk]; b_id int }

Ref r1 {
  b.a_id > a.id [delete: cascade]
}
Ref r2: c.b_id > b.id [update: no action]

TableGroup grp1 [color: #14B8A6] {
  a
  b
}
TableGroup grp2 {
  c
  Note: 'Leaf group'
}
"#,
        ),
        (
            "54_inline_enum_type_and_arrays",
            r#"
Table tasks {
  id uuid [pk]
  priority enum('low', 'med', 'high') [not null, default: 'med']
  tags text[]
  scores int[]
}
"#,
        ),
        (
            "55_composite_pk_and_fk_indexes",
            r#"
Table parent {
  tenant_id int [pk]
  id int [pk]
  indexes {
    (tenant_id, id) [pk]
  }
}
Table child {
  tenant_id int [pk]
  id int [pk]
  parent_id int [not null]
  indexes {
    (tenant_id, id) [pk]
    (tenant_id, parent_id) [name: 'idx_child_parent']
  }
}
Ref: child.(tenant_id, parent_id) > parent.(tenant_id, id) [delete: cascade]
"#,
        ),
    ];

    let mut passed = 0usize;
    let mut failures = Vec::new();
    for (name, src) in fixtures {
        match dbml_to_svg(src) {
            Ok(svg) => {
                assert_valid_svg(&svg);
                passed += 1;
            }
            Err(err) => {
                failures.push(format!("{name}: {err}"));
            }
        }
    }
    let pass_rate = (passed as f64) / (fixtures.len() as f64);
    assert!(
        pass_rate >= 0.95 && failures.is_empty(),
        "expected >=95% pass rate across {} fixtures (got {passed}/{}); failures: {failures:#?}",
        fixtures.len(),
        fixtures.len()
    );
}

#[cfg(feature = "image-encoder")]
#[test]
fn dbml_raster_png_export_smoke() {
    let svg = DbmlChart::from_json(include_str!("../asset/dbml_chart/ecommerce.json"))
        .unwrap()
        .svg()
        .unwrap();
    let png = charts_rs::svg_to_png(&svg).expect("resvg PNG rasterization must succeed");
    assert!(
        png.starts_with(&[137, 80, 78, 71]),
        "expected PNG magic bytes"
    );
}

#[test]
fn dbml_validate_and_render_limits_parity_with_stub_tables() {
    use charts_rs::validate_diagram_with_limits;

    // `Table a` (1) + `TableGroup grp` (1) + undeclared stub `c` (1) + undeclared stub `b` (1) = 4 nodes.
    let src = "Table a {\n  id int [pk]\n}\nRef: b.a_id > a.id\nTableGroup grp {\n  c\n}\n";

    let mut exact = RenderLimits::default();
    exact.max_nodes = 4;
    let ok_val = validate_diagram_with_limits(DiagramLanguage::Dbml, src, &exact);
    assert!(ok_val.valid, "{:?}", ok_val.issues);
    assert!(
        render_diagram_with_limits(
            DiagramLanguage::Dbml,
            src,
            &DiagramRenderOptions::default(),
            &exact
        )
        .is_ok()
    );

    for max_nodes in [3, 2] {
        let mut tighter = RenderLimits::default();
        tighter.max_nodes = max_nodes;
        let bad_val = validate_diagram_with_limits(DiagramLanguage::Dbml, src, &tighter);
        assert!(
            !bad_val.valid,
            "max_nodes={max_nodes}: validation should reject stub tables"
        );
        assert!(
            bad_val
                .issues
                .iter()
                .any(|i| i.code == "limit_exceeded" && i.feature == Some("limit.max_nodes")),
            "max_nodes={max_nodes}: unexpected issues {:?}",
            bad_val.issues
        );
        let err = render_diagram_with_limits(
            DiagramLanguage::Dbml,
            src,
            &DiagramRenderOptions::default(),
            &tighter,
        )
        .unwrap_err();
        assert_eq!(err.code(), "limit_exceeded", "max_nodes={max_nodes}: {err}");
    }
}

#[test]
fn dbml_columns_do_not_charge_max_edges_only_refs_do() {
    use charts_rs::validate_diagram_with_limits;

    let mut ten_col_src = String::from("Table wide {\n  id int [pk]\n");
    for i in 1..10 {
        ten_col_src.push_str(&format!("  col_{i} varchar(64)\n"));
    }
    ten_col_src.push_str("}\n");

    let mut limits = RenderLimits::default();
    limits.max_edges = 2;

    let val = validate_diagram_with_limits(DiagramLanguage::Dbml, &ten_col_src, &limits);
    assert!(val.valid, "0-ref 10-col table rejected: {:?}", val.issues);
    let svg = render_diagram_with_limits(
        DiagramLanguage::Dbml,
        &ten_col_src,
        &DiagramRenderOptions::default(),
        &limits,
    )
    .expect("0-ref 10-col table should pass max_edges=2");
    assert_valid_svg(&svg);

    let three_refs = "\
Table a {
  id int [pk]
}
Table b {
  id int [pk]
  a1 int [ref: > a.id]
  a2 int
  a3 int
}
Ref: b.a2 > a.id
Ref: b.a3 > a.id
";
    let over_val = validate_diagram_with_limits(DiagramLanguage::Dbml, three_refs, &limits);
    assert!(!over_val.valid);
    assert!(
        over_val
            .issues
            .iter()
            .any(|i| i.code == "limit_exceeded" && i.feature == Some("limit.max_edges")),
        "expected limit.max_edges, got: {:?}",
        over_val.issues
    );
    let err = render_diagram_with_limits(
        DiagramLanguage::Dbml,
        three_refs,
        &DiagramRenderOptions::default(),
        &limits,
    )
    .unwrap_err();
    assert_eq!(err.code(), "limit_exceeded");
}

#[test]
fn dbml_one_to_one_both_nullable_renders_zero_or_one_on_both_ends() {
    let dual_nullable = "\
Table a {
  id int [pk]
  b_id int [null]
}
Table b {
  id int [pk]
  a_id int [null]
}
Ref: a.b_id - b.a_id
";
    let svg_nullable = render_diagram_with_limits(
        DiagramLanguage::Dbml,
        dual_nullable,
        &DiagramRenderOptions::default(),
        &RenderLimits::default(),
    )
    .expect("dual-nullable 1:1 should render");
    assert_valid_svg(&svg_nullable);
    assert_eq!(
        svg_nullable.matches("<circle ").count(),
        2,
        "dual-nullable 1:1 must render ErZeroOrOne circles on both ends:\n{svg_nullable}"
    );
    assert_eq!(
        svg_nullable.matches("stroke-width=\"1.6\"").count(),
        2,
        "dual-nullable 1:1 must render an ErZeroOrOne bar on both ends:\n{svg_nullable}"
    );

    let both_required = "\
Table a {
  id int [pk]
  b_id int [not null]
}
Table b {
  id int [pk]
  a_id int [not null]
}
Ref: a.b_id - b.a_id
";
    let svg_required = render_diagram_with_limits(
        DiagramLanguage::Dbml,
        both_required,
        &DiagramRenderOptions::default(),
        &RenderLimits::default(),
    )
    .expect("non-nullable 1:1 should render");
    assert_valid_svg(&svg_required);
    assert_eq!(
        svg_required.matches("<circle ").count(),
        0,
        "non-nullable 1:1 must render ErOnlyOne without circles"
    );
}

#[test]
fn dbml_lowers_increment_table_note_ref_color_and_referential_actions() {
    let src = "\
Table items {
  id bigint [pk, increment]
  parent_id bigint [null]
  Note: 'Catalog items\\nprimary registry'
}
Ref fk_item_parent: items.parent_id > items.id [color: \"#ef4444\", delete: cascade, update: no action]
";
    let svg = render_diagram_with_limits(
        DiagramLanguage::Dbml,
        src,
        &DiagramRenderOptions::default(),
        &RenderLimits::default(),
    )
    .expect("metadata DBML should render");
    assert_valid_svg(&svg);
    assert!(
        svg.contains(">PK, AI</text>"),
        "expected PK, AI badge in SVG:\n{svg}"
    );
    assert!(
        svg.contains("<title>items: Catalog items primary registry</title>"),
        "expected normalized table note tooltip in SVG:\n{svg}"
    );
    assert!(
        svg.to_ascii_lowercase().contains("stroke=\"#ef4444\""),
        "expected Ref color #EF4444 stroke in SVG:\n{svg}"
    );
    assert!(
        svg.contains(
            "<title>fk_item_parent: parent_id -&gt; id [delete: cascade, update: no action]</title>"
        ),
        "expected Ref delete/update tooltip in SVG:\n{svg}"
    );
}

#[test]
fn dbml_dark_headercolor_and_themes_maintain_header_contrast() {
    fn parse_hex(hex: &str) -> (f64, f64, f64) {
        let s = hex.trim_start_matches('#');
        let (r, g, b) = if s.len() == 3 {
            let expand = |i: usize| u8::from_str_radix(&s[i..=i], 16).unwrap() * 17;
            (expand(0), expand(1), expand(2))
        } else {
            let byte = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).unwrap();
            (byte(0), byte(2), byte(4))
        };
        let ch = |v: u8| {
            let c = f64::from(v) / 255.0;
            if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        (ch(r), ch(g), ch(b))
    }

    fn contrast(a: &str, b: &str) -> f64 {
        let lum = |h: &str| {
            let (r, g, bl) = parse_hex(h);
            0.2126 * r + 0.7152 * g + 0.0722 * bl
        };
        let l1 = lum(a);
        let l2 = lum(b);
        let (hi, lo) = if l1 > l2 { (l1, l2) } else { (l2, l1) };
        (hi + 0.05) / (lo + 0.05)
    }

    let src = "\
Table sec_audit [headercolor: #111827] {
  id int [pk]
  actor varchar(64) [not null]
}
";
    for theme_name in ["light", "dark", "grafana", "chalk"] {
        let mut opts = DiagramRenderOptions::default();
        opts.theme = Some(theme_name.to_string());
        let svg =
            render_diagram_with_limits(DiagramLanguage::Dbml, src, &opts, &RenderLimits::default())
                .expect("headercolor table should render");
        assert_valid_svg(&svg);

        // Locate `<g fill="#HEX">...sec_audit</text>` emitted by draw_card_header_band + title text.
        let marker = ">sec_audit</text>";
        let title_end = svg.find(marker).expect("header title missing");
        let before = &svg[..title_end];
        let hdr_start = before
            .rfind("<g fill=\"")
            .expect("header band <g fill= missing");
        let hdr_fill_start = hdr_start + "<g fill=\"".len();
        let hdr_fill_end = before[hdr_fill_start..].find('"').unwrap() + hdr_fill_start;
        let hdr_fill = &before[hdr_fill_start..hdr_fill_end];

        let text_tag_start = before.rfind("<text ").expect("header <text missing");
        let fill_idx = before[text_tag_start..].find("fill=\"").unwrap() + text_tag_start + 6;
        let fill_end = before[fill_idx..].find('"').unwrap() + fill_idx;
        let txt_fill = &before[fill_idx..fill_end];

        let ratio = contrast(hdr_fill, txt_fill);
        assert!(
            ratio >= 3.5,
            "theme={theme_name}: header contrast {ratio:.2} < 3.5 (header={hdr_fill}, text={txt_fill})"
        );
    }
}

#[test]
fn dbml_literal_text_preserves_html_and_escaped_newlines_on_single_rows() {
    let src = r#"Table raw_tbl {
  id int [pk]
  html_col varchar(64) [default: '<p>hi</p>']
  esc_col varchar(64) [default: 'a\\nb']
  tag_col "vec<int>" [note: 'x<b>y</b>z']
}
"#;
    let svg = render_diagram_with_limits(
        DiagramLanguage::Dbml,
        src,
        &DiagramRenderOptions::default(),
        &RenderLimits::default(),
    )
    .expect("literal text DBML should render");
    assert_valid_svg(&svg);
    assert!(
        svg.contains("default: '&lt;p&gt;hi&lt;/p&gt;'"),
        "expected literal <p>hi</p> in SVG:\n{svg}"
    );
    assert!(
        svg.contains("default: 'a\\nb'"),
        "expected literal a\\nb on a single line in SVG:\n{svg}"
    );
    assert!(
        svg.contains(">vec&lt;int&gt;</text>"),
        "expected literal vec<int> in SVG:\n{svg}"
    );
    assert!(
        svg.contains("x&lt;b&gt;y&lt;/b&gt;z"),
        "expected literal x<b>y</b>z without HTML stripping in SVG:\n{svg}"
    );
    // Card height for 4 single-line rows must remain header(30) + 4 * row(24) = 126px.
    assert!(
        svg.contains("height=\"126\" rx=\"5\""),
        "expected single-row card height 126px without newline overflow:\n{svg}"
    );
    assert!(
        !svg.contains("<tspan"),
        "expected single-line <text> without tspan splits"
    );
}

#[test]
fn dbml_multiple_tb_self_loops_clear_adjacent_same_rank_table_and_viewbox() {
    fn attr(tag: &str, name: &str) -> Option<f32> {
        let pat = format!("{name}=\"");
        let start = tag.find(&pat)? + pat.len();
        let end = tag[start..].find('"')? + start;
        tag[start..end].parse::<f32>().ok()
    }

    let src = "\
Table root {
  id int [pk]
}
Table alpha {
  id int [pk]
  root_id int [ref: > root.id]
  parent_category_id int [null, ref: > alpha.id]
  fallback_category_id int [null, ref: > alpha.id]
  primary_root_category_id int [null, ref: > alpha.id]
}
Table beta {
  id int [pk]
  root_id int [ref: > root.id]
}
";
    let svg = render_diagram_with_limits(
        DiagramLanguage::Dbml,
        src,
        &DiagramRenderOptions::default(),
        &RenderLimits::default(),
    )
    .expect("multi-self-loop DBML should render");
    assert_valid_svg(&svg);

    let vb_start = svg.find("viewBox=\"").unwrap() + 9;
    let vb_end = svg[vb_start..].find('"').unwrap() + vb_start;
    let vb: Vec<f32> = svg[vb_start..vb_end]
        .split_whitespace()
        .map(|n| n.parse::<f32>().unwrap())
        .collect();
    let (vb_w, vb_h) = (vb[2], vb[3]);

    let mut cards = Vec::new();
    let mut pills = Vec::new();
    let mut pos = 0usize;
    while let Some(rel) = svg[pos..].find("<rect ") {
        let start = pos + rel;
        let end = svg[start..].find("/>").unwrap() + start + 2;
        let tag = &svg[start..end];
        pos = end;
        if let (Some(x), Some(y), Some(w), Some(h)) = (
            attr(tag, "x"),
            attr(tag, "y"),
            attr(tag, "width"),
            attr(tag, "height"),
        ) {
            if tag.contains("rx=\"5\"") && tag.contains("fill=\"none\"") {
                cards.push((x, y, w, h));
            } else if tag.contains("rx=\"9\"") {
                pills.push((x, y, w, h));
            }
        }
    }
    assert_eq!(cards.len(), 3, "expected 3 entity cards, got {cards:?}");
    assert_eq!(
        pills.len(),
        5,
        "expected 5 relation label pills, got {pills:?}"
    );

    let overlaps = |a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)| -> bool {
        a.0 < b.0 + b.2 && a.0 + a.2 > b.0 && a.1 < b.1 + b.3 && a.1 + a.3 > b.1
    };

    for (i, c1) in cards.iter().enumerate() {
        assert!(
            c1.0 >= 0.0 && c1.0 + c1.2 <= vb_w && c1.1 >= 0.0 && c1.1 + c1.3 <= vb_h,
            "card {c1:?} outside viewBox {vb_w}x{vb_h}"
        );
        for c2 in &cards[i + 1..] {
            assert!(!overlaps(*c1, *c2), "cards overlap: {c1:?} vs {c2:?}");
        }
    }

    for &pill in &pills {
        assert!(
            pill.0 >= 0.0 && pill.0 + pill.2 <= vb_w && pill.1 >= 0.0 && pill.1 + pill.3 <= vb_h,
            "pill {pill:?} clipped outside viewBox {vb_w}x{vb_h}"
        );
        for &card in &cards {
            assert!(
                !overlaps(pill, card),
                "pill {pill:?} overlaps entity card {card:?}"
            );
        }
    }
}
