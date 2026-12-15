#!/usr/bin/env python3
"""Offline LLM corpus inventory checker & multi-provider seed generator.

Usage:
  # Validate tests/corpus pairing, metadata, and per-language coverage (offline):
  python3 ./scripts/corpus/collect_llm_samples.py --check

  # Draft new samples via an OpenAI-compatible or Anthropic endpoint (requires API key env):
  OPENAI_API_KEY=... python3 ./scripts/corpus/collect_llm_samples.py generate \
      --language mermaid --count 5 --model gpt-4.1
"""

from __future__ import annotations

import argparse
import json
import os
import sys
import urllib.request
from collections import Counter, defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CORPUS_DIR = ROOT / "tests" / "corpus"

DIAGRAM_EXTS = {
    "mermaid": ".mmd",
    "dot": ".dot",
    "dbml": ".dbml",
    "wavedrom": ".wavedrom",
    "svgbob": ".bob",
    "plantuml": ".puml",
    "c4": ".c4",
    "d2": ".d2",
}

DEFAULT_PROMPTS = {
    "mermaid": "Generate one realistic Mermaid diagram (no prose) for a cloud service workflow.",
    "dot": "Generate one realistic Graphviz DOT digraph or graph (no prose).",
    "dbml": "Generate one realistic DBML database schema with Table, Ref, and Enum (no prose).",
    "wavedrom": "Generate one valid WaveDrom JSON object with `signal` or `reg` (no prose).",
    "svgbob": "Generate one crisp ASCII box-and-arrow architecture diagram (no prose).",
    "plantuml": "Generate one valid @startuml..@enduml PlantUML diagram (no prose).",
    "c4": "Generate one valid Structurizr C4 workspace DSL diagram (no prose).",
    "d2": "Generate one realistic D2 diagram with containers or sql_table (no prose).",
}


def find_sibling_input(expect_path: Path) -> list[Path]:
    stem = expect_path.name[: -len(".expect.json")]
    out = []
    for p in expect_path.parent.iterdir():
        if p == expect_path or not p.is_file():
            continue
        if p.name.startswith(stem + ".") and len(p.name) > len(stem) + 1:
            out.append(p)
    return sorted(out)


def check_corpus() -> int:
    if not CORPUS_DIR.is_dir():
        print(f"ERROR: missing corpus directory: {CORPUS_DIR}", file=sys.stderr)
        return 1

    expect_files = sorted(CORPUS_DIR.rglob("*.expect.json"))
    if not expect_files:
        print(f"ERROR: no *.expect.json files found under {CORPUS_DIR}", file=sys.stderr)
        return 1

    counts: dict[str, Counter[str]] = defaultdict(Counter)
    models: Counter[str] = Counter()
    chart_types: set[str] = set()
    source_formats: set[str] = set()
    fix_codes: Counter[str] = Counter()
    errors: list[str] = []

    for exp_path in expect_files:
        rel = exp_path.relative_to(CORPUS_DIR)
        group = rel.parts[0]
        siblings = find_sibling_input(exp_path)
        if len(siblings) != 1:
            errors.append(f"{rel}: expected 1 sibling input, found {len(siblings)}: {siblings}")
            continue

        try:
            data = json.loads(exp_path.read_text(encoding="utf-8"))
        except Exception as exc:  # noqa: BLE001
            errors.append(f"{rel}: invalid JSON: {exc}")
            continue

        expect = data.get("expect")
        if expect not in {"ok", "error"}:
            errors.append(f"{rel}: invalid `expect`: {expect!r}")
        for required_key in ("model", "prompt_category"):
            val = data.get(required_key)
            if not isinstance(val, str) or not val.strip():
                errors.append(f"{rel}: missing or empty `{required_key}`")
        if expect == "error" and (
            not isinstance(data.get("code"), str) or not data["code"].strip()
        ):
            errors.append(f"{rel}: expect='error' must specify `code`")

        counts[group]["total"] += 1
        counts[group][str(expect)] += 1
        if isinstance(data.get("model"), str):
            models[data["model"]] += 1

        repair = data.get("repair")
        if isinstance(repair, dict):
            counts[group]["repair"] += 1
            for fc in repair.get("fix_codes", []):
                fix_codes[str(fc)] += 1

        if group == "chart_json" and len(rel.parts) >= 3:
            chart_types.add(rel.parts[1])
        elif group == "sources" and len(rel.parts) >= 3:
            source_formats.add(rel.parts[1])

    for lang in DIAGRAM_EXTS:
        if counts[lang]["total"] < 50:
            errors.append(f"diagram language `{lang}` has {counts[lang]['total']} < 50 samples")
    if len(chart_types) < 32 or counts["chart_json"]["total"] < 64:
        errors.append(
            f"chart_json coverage too low: {len(chart_types)} chart types, "
            f"{counts['chart_json']['total']} samples"
        )
    if len(source_formats) < 10 or counts["sources"]["total"] < 20:
        errors.append(
            f"sources coverage too low: {len(source_formats)} formats, "
            f"{counts['sources']['total']} samples"
        )

    print("Corpus Summary:")
    for group in sorted(counts):
        c = counts[group]
        print(
            f"  {group:<12} total={c['total']:>3} ok={c['ok']:>3} "
            f"error={c['error']:>2} repair={c['repair']:>2}"
        )
    print(f"Models: {dict(sorted(models.items()))}")
    print(f"Repair fix_codes: {dict(sorted(fix_codes.items()))}")
    print(f"Core chart types covered: {len(chart_types)}/32; Source formats: {len(source_formats)}/10")

    if errors:
        print("\nErrors:", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        return 1
    return 0


def call_openai_compatible(base_url: str, api_key: str, model: str, prompt: str) -> str:
    payload = json.dumps(
        {
            "model": model,
            "messages": [{"role": "user", "content": prompt}],
            "temperature": 0.4,
        }
    ).encode("utf-8")
    req = urllib.request.Request(
        f"{base_url.rstrip('/')}/chat/completions",
        data=payload,
        headers={
            "Content-Type": "application/json",
            "Authorization": f"Bearer {api_key}",
        },
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=60) as resp:
        body = json.loads(resp.read().decode("utf-8"))
    return body["choices"][0]["message"]["content"]


def call_anthropic(api_key: str, model: str, prompt: str) -> str:
    payload = json.dumps(
        {
            "model": model,
            "max_tokens": 1024,
            "messages": [{"role": "user", "content": prompt}],
        }
    ).encode("utf-8")
    req = urllib.request.Request(
        "https://api.anthropic.com/v1/messages",
        data=payload,
        headers={
            "Content-Type": "application/json",
            "x-api-key": api_key,
            "anthropic-version": "2023-06-01",
        },
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=60) as resp:
        body = json.loads(resp.read().decode("utf-8"))
    return body["content"][0]["text"]


def generate_samples(args: argparse.Namespace) -> int:
    lang = args.language
    if lang not in DIAGRAM_EXTS:
        print(f"Unsupported language `{lang}`; choose from {sorted(DIAGRAM_EXTS)}", file=sys.stderr)
        return 1

    ext = DIAGRAM_EXTS[lang]
    out_dir = Path(args.out_dir) if args.out_dir else (CORPUS_DIR / lang)
    out_dir.mkdir(parents=True, exist_ok=True)
    prompt = args.prompt or DEFAULT_PROMPTS[lang]

    for idx in range(args.count):
        if args.provider == "anthropic":
            api_key = os.environ.get("ANTHROPIC_API_KEY", "")
            if not api_key:
                print("ERROR: ANTHROPIC_API_KEY is required", file=sys.stderr)
                return 1
            text = call_anthropic(api_key, args.model, prompt)
        else:
            api_key = os.environ.get("OPENAI_API_KEY", "")
            if not api_key:
                print("ERROR: OPENAI_API_KEY is required", file=sys.stderr)
                return 1
            text = call_openai_compatible(args.base_url, api_key, args.model, prompt)

        sample_id = f"{args.prefix}_{idx + 1:02d}"
        src_path = out_dir / f"{sample_id}{ext}"
        exp_path = out_dir / f"{sample_id}.expect.json"
        src_path.write_text(text.rstrip() + "\n", encoding="utf-8")
        exp_path.write_text(
            json.dumps(
                {
                    "expect": "ok",
                    "model": args.model,
                    "prompt_category": args.prompt_category,
                },
                indent=2,
            )
            + "\n",
            encoding="utf-8",
        )
        print(f"Wrote {src_path.relative_to(ROOT)} + {exp_path.relative_to(ROOT)}")

    print("Next: run `cargo test --all-features --test corpus` and review new samples.")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Validate tests/corpus offline")
    sub = parser.add_subparsers(dest="cmd")

    gen = sub.add_parser("generate", help="Draft new corpus samples from an LLM API")
    gen.add_argument("--provider", choices=["openai", "anthropic"], default="openai")
    gen.add_argument("--base-url", default="https://api.openai.com/v1")
    gen.add_argument("--model", required=True)
    gen.add_argument("--language", required=True, choices=sorted(DIAGRAM_EXTS))
    gen.add_argument("--count", type=int, default=1)
    gen.add_argument("--prefix", default="llm_draft")
    gen.add_argument("--prompt-category", default="generated_draft")
    gen.add_argument("--prompt", default=None)
    gen.add_argument("--out-dir", default=None)

    args = parser.parse_args()
    if args.check:
        return check_corpus()
    if args.cmd == "generate":
        return generate_samples(args)
    parser.print_help()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
