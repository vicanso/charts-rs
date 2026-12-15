# `charts-rs` LLM Corpus Collection & Regression Guide (`R-36`)

`tests/corpus/` holds paired real-world LLM-style inputs (`<id>.<ext>`) and machine-checked expectations (`<id>.expect.json`) run in CI via `cargo test --test corpus`.

## Directory Layout

- `tests/corpus/{mermaid,dot,dbml,wavedrom,svgbob,plantuml,c4,d2}/<id>.<ext>` + `<id>.expect.json`: 50 samples per diagram language (positive in-subset renders, unsupported/invalid rejection diagnostics with stable `code` + `feature` tags, and repair-linked inputs).
- `tests/corpus/chart_json/<chart_type>/<id>.json` + `<id>.expect.json`: positive, negative, and deterministic repair coverage across all 32 core chart types.
- `tests/corpus/sources/<format>/<id>.<ext>` + `<id>.expect.json`: positive and negative samples across all 10 `SourceFormat` transpilers.

## Expectation Format (`<id>.expect.json`)

```json
{
  "expect": "ok",
  "model": "claude-sonnet-4-5",
  "prompt_category": "checkout_sequence",
  "requires_features": ["c4"]
}
```

Rejection + deterministic repair example:

```json
{
  "expect": "error",
  "code": "syntax_error",
  "feature": "mermaid.zenuml",
  "model": "gpt-4.1",
  "prompt_category": "fenced_mermaid_output",
  "repair": {
    "expect": "ok",
    "fix_codes": ["strip_markdown_fence"]
  }
}
```

- `feature` and `requires_features` and `repair` are optional.
- Every new deterministic repair rule added in `R-37` must have at least one paired `error` + `repair` sample here.

## Workflow

1. Validate pairing and offline metadata integrity:
   ```bash
   python3 ./scripts/corpus/collect_llm_samples.py --check
   ```
2. Run the Rust regression suite across CI feature combinations:
   ```bash
   cargo test --all-features --test corpus
   cargo test --no-default-features --test corpus
   cargo test --features mermaid --test corpus
   ```
3. Draft additional seed samples offline (never run in CI; requires API key env vars):
   ```bash
   OPENAI_API_KEY=... python3 ./scripts/corpus/collect_llm_samples.py generate \
     --language mermaid --count 5 --model gpt-4.1
   ```
4. When hosted telemetry (`charts-rs-web`) surfaces frequent `(code, feature)` buckets, construct synthetic/minimized reproductions by hand and commit them under `tests/corpus/` rather than persisting raw user requests.
