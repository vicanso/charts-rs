#!/usr/bin/env python3
"""Build, verify, and export charts-rs asset/gallery.html with its local assets.

Uses only the Python standard library so it works offline with zero setup.
"""

from __future__ import annotations

import argparse
from collections import defaultdict, deque
import glob
import html
from html.parser import HTMLParser
import os
from pathlib import Path
import re
import shutil
import sys
import tarfile
from urllib.parse import unquote, urlsplit
import zipfile

REPO_ROOT = Path(__file__).resolve().parent.parent
DEFAULT_ASSET_DIR = REPO_ROOT / "asset"

_EXTERNAL_PREFIXES = ("http://", "https://", "//")
_IGNORED_PREFIXES = ("#", "data:", "javascript:")


class _HtmlRefCollector(HTMLParser):
    """Collects non-empty src, href, and data-src attribute values from HTML."""

    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self.refs: list[str] = []

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        for name, value in attrs:
            if value is not None and name.lower() in ("src", "href", "data-src"):
                self.refs.append(value)

    def handle_startendtag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        self.handle_starttag(tag, attrs)


def _format_bytes(size: int) -> str:
    if size >= 1024 * 1024:
        return f"{size / (1024 * 1024):.2f} MB"
    return f"{size / 1024:.1f} KB"


def _parse_svg_dims(path: Path) -> tuple[str, int, int]:
    with path.open("r", encoding="utf-8", errors="replace") as f:
        head = f.read(1200)
    m = re.search(r"<svg\b([^>]*)>", head, re.I | re.S)
    attrs = m.group(1) if m else ""
    w = re.search(r'\bwidth\s*=\s*"([0-9.]+)(?:px)?"', attrs, re.I)
    h = re.search(r'\bheight\s*=\s*"([0-9.]+)(?:px)?"', attrs, re.I)
    if w and h:
        wf, hf = float(w.group(1)), float(h.group(1))
        return f"{w.group(1)}x{h.group(1)}", max(1, round(wf)), max(1, round(hf))
    vb = re.search(
        r'\bviewBox\s*=\s*"[0-9.\-]+\s+[0-9.\-]+\s+([0-9.]+)\s+([0-9.]+)"',
        attrs,
        re.I,
    )
    if vb:
        wf, hf = float(vb.group(1)), float(vb.group(2))
        return f"{vb.group(1)}x{vb.group(2)}", max(1, round(wf)), max(1, round(hf))
    raise ValueError(f"missing dimensions in {path}")


def _is_dark_variant(rel_path: str) -> bool:
    low = rel_path.lower()
    return any(k in low for k in ("dark", "grafana", "chalk"))


def _find_json_rel(asset_dir: Path, svg_rel: str) -> tuple[str, str] | None:
    base = svg_rel[:-4]
    cand1 = base + ".json"
    if (asset_dir / cand1).is_file():
        return cand1, "JSON"
    if base.endswith("_json"):
        cand2 = base[:-5] + ".json"
        if (asset_dir / cand2).is_file():
            return cand2, "JSON"
    return None


_SOURCE_EXTS = (".sql", ".md", ".json", ".graphql", ".proto", ".txt")


def _find_source_rel(asset_dir: Path, svg_rel: str) -> tuple[str, str] | None:
    base = svg_rel[:-4]
    for ext in _SOURCE_EXTS:
        cand = base + ext
        if (asset_dir / cand).is_file():
            return cand, ext[1:].upper()
    return None


def _render_card_html(
    cat_key: str,
    cat_label: str,
    rel: str,
    name: str,
    dims: str,
    iw: int,
    ih: int,
    size_kb: str,
    dark: bool,
    fixture: tuple[str, str] | None,
) -> str:
    dark_cls = " is-dark" if dark else ""
    ek = html.escape(cat_key)
    elabel = html.escape(cat_label)
    erel = html.escape(rel)
    ename = html.escape(name)
    edims = html.escape(dims)
    esize = html.escape(size_kb)
    search_txt = html.escape(f"{cat_key} {cat_label} {name}".lower())
    if fixture:
        fpath, flabel = fixture
        fixture_link = (
            f'<a class="btn-link" href="{html.escape(fpath)}" '
            f'target="_blank" rel="noopener">{html.escape(flabel)}</a>'
        )
    else:
        fixture_link = ""
    return (
        f'<article class="card" data-search="{search_txt}" data-cat="{ek}">'
        f'<button type="button" class="stage{dark_cls}" data-src="{erel}" '
        f'data-title="{elabel} / {ename}" '
        f'data-meta="{edims} · {esize}">'
        f'<img src="{erel}" width="{iw}" height="{ih}" alt="{erel}" loading="lazy" decoding="async">'
        f'</button>'
        f'<div class="card-foot">'
        f'<div class="card-info">'
        f'<div class="card-title" title="{ename}">{ename}</div>'
        f'<div class="card-meta">{edims} · {esize}</div>'
        f'</div>'
        f'<div class="card-actions">'
        f'<a class="btn-link" href="{erel}" target="_blank" rel="noopener">SVG</a>'
        f'{fixture_link}'
        f'</div>'
        f'</div>'
        f'</article>'
    )


_CATEGORY_LABELS = {
    "c4_chart": "C4",
    "d2_chart": "D2",
    "dbml_chart": "DBML",
    "dot_chart": "Graphviz DOT",
    "plantuml_chart": "PlantUML",
    "svgbob_chart": "svgbob",
    "wavedrom_chart": "WaveDrom",
}


def _pretty_cat(cat_dir: str) -> str:
    return _CATEGORY_LABELS.get(cat_dir) or cat_dir[:-6].replace("_", " ").title()


def build_gallery_html(asset_dir: Path) -> str:
    """Scan asset/*_chart/*.svg and asset/sources/*.svg (plus logo.svg) and render the gallery HTML."""
    groups: dict[str, list[dict[str, object]]] = defaultdict(list)
    svg_paths = sorted(glob.glob(os.path.join(str(asset_dir), "*_chart", "*.svg")))
    if not svg_paths:
        raise FileNotFoundError(f"no *_chart/*.svg files found under {asset_dir}")

    for p in svg_paths:
        rel = os.path.relpath(p, str(asset_dir)).replace(os.sep, "/")
        cat_dir = rel.split("/")[0]
        dims, iw, ih = _parse_svg_dims(Path(p))
        size_kb = os.path.getsize(p) / 1024.0
        groups[cat_dir].append(
            {
                "rel": rel,
                "name": os.path.basename(p),
                "dims": dims,
                "iw": iw,
                "ih": ih,
                "size_kb": f"{size_kb:.1f} KB",
                "dark": _is_dark_variant(rel),
                "fixture": _find_json_rel(asset_dir, rel),
            }
        )

    source_items: list[dict[str, object]] = []
    source_svg_paths = sorted(glob.glob(os.path.join(str(asset_dir), "sources", "*.svg")))
    for p in source_svg_paths:
        rel = os.path.relpath(p, str(asset_dir)).replace(os.sep, "/")
        dims, iw, ih = _parse_svg_dims(Path(p))
        size_kb = os.path.getsize(p) / 1024.0
        source_items.append(
            {
                "rel": rel,
                "name": os.path.basename(p),
                "dims": dims,
                "iw": iw,
                "ih": ih,
                "size_kb": f"{size_kb:.1f} KB",
                "dark": _is_dark_variant(rel),
                "fixture": _find_source_rel(asset_dir, rel),
            }
        )

    cat_keys = sorted(groups.keys())
    chart_svgs = sum(len(groups[k]) for k in cat_keys)
    total_svgs = chart_svgs + len(source_items)
    total_fixtures = sum(1 for k in cat_keys for item in groups[k] if item["fixture"]) + sum(
        1 for item in source_items if item["fixture"]
    )

    logo_path = asset_dir / "logo.svg"
    logo_exists = logo_path.is_file()
    logo_dims, logo_iw, logo_ih = _parse_svg_dims(logo_path) if logo_exists else ("", 0, 0)
    logo_size = logo_path.stat().st_size / 1024.0 if logo_exists else 0.0

    nav_items: list[str] = []
    for k in cat_keys:
        label = html.escape(_pretty_cat(k))
        cnt = len(groups[k])
        ek = html.escape(k)
        nav_items.append(
            f'<a class="nav-item" href="#sec-{ek}" data-cat="{ek}">'
            f'<span>{label}</span><span class="badge">{cnt}</span></a>'
        )
    if source_items:
        nav_items.append(
            f'<a class="nav-item" href="#sec-sources" data-cat="sources">'
            f'<span>Source Formats</span><span class="badge">{len(source_items)}</span></a>'
        )
    if logo_exists:
        nav_items.append(
            '<a class="nav-item" href="#sec-brand_logo" data-cat="brand_logo">'
            '<span>Brand Logo</span><span class="badge">1</span></a>'
        )

    sections_html: list[str] = []
    for k in cat_keys:
        label = _pretty_cat(k)
        ek = html.escape(k)
        items = groups[k]
        cards = [
            _render_card_html(
                cat_key=k,
                cat_label=label,
                rel=str(it["rel"]),
                name=str(it["name"]),
                dims=str(it["dims"]),
                iw=int(it["iw"]),  # type: ignore[arg-type]
                ih=int(it["ih"]),  # type: ignore[arg-type]
                size_kb=str(it["size_kb"]),
                dark=bool(it["dark"]),
                fixture=it["fixture"],  # type: ignore[arg-type]
            )
            for it in items
        ]
        sections_html.append(
            f'<section class="section" id="sec-{ek}" data-cat="{ek}">'
            f'<div class="sec-head"><h2>{html.escape(label)}</h2>'
            f'<span class="sec-meta">asset/{ek} · <span class="sec-count">{len(items)}</span> SVGs</span>'
            f'</div>'
            f'<div class="grid">{"".join(cards)}</div>'
            f'</section>'
        )

    if source_items:
        src_cards = [
            _render_card_html(
                cat_key="sources",
                cat_label="Source Formats",
                rel=str(it["rel"]),
                name=str(it["name"]),
                dims=str(it["dims"]),
                iw=int(it["iw"]),  # type: ignore[arg-type]
                ih=int(it["ih"]),  # type: ignore[arg-type]
                size_kb=str(it["size_kb"]),
                dark=bool(it["dark"]),
                fixture=it["fixture"],  # type: ignore[arg-type]
            )
            for it in source_items
        ]
        sections_html.append(
            f'<section class="section" id="sec-sources" data-cat="sources">'
            f'<div class="sec-head"><h2>Source Formats</h2>'
            f'<span class="sec-meta">asset/sources · <span class="sec-count">{len(source_items)}</span> SVGs</span>'
            f'</div>'
            f'<div class="grid">{"".join(src_cards)}</div>'
            f'</section>'
        )

    if logo_exists:
        elogo_dims = html.escape(logo_dims)
        sections_html.append(
            '<section class="section" id="sec-brand_logo" data-cat="brand_logo">'
            '<div class="sec-head"><h2>Brand Logo</h2>'
            '<span class="sec-meta">asset/logo.svg · <span class="sec-count">1</span> SVG</span>'
            '</div>'
            '<div class="grid">'
            '<article class="card" data-search="brand logo asset/logo.svg" data-cat="brand_logo">'
            '<button type="button" class="stage" data-src="logo.svg" '
            f'data-title="Brand Logo / logo.svg" data-meta="{elogo_dims} · {logo_size:.1f} KB">'
            f'<img src="logo.svg" width="{logo_iw}" height="{logo_ih}" alt="logo.svg" loading="lazy" decoding="async">'
            '</button>'
            '<div class="card-foot">'
            '<div class="card-info">'
            '<div class="card-title">logo.svg</div>'
            f'<div class="card-meta">{elogo_dims} · {logo_size:.1f} KB</div>'
            '</div>'
            '<div class="card-actions"><a class="btn-link" href="logo.svg" target="_blank" rel="noopener">SVG</a></div>'
            '</div>'
            '</article>'
            '</div>'
            '</section>'
        )

    logo_img = '<img class="top-logo" src="logo.svg" alt="charts-rs logo">' if logo_exists else ""
    logo_suffix = " (+1 logo)" if logo_exists else ""
    total_all = total_svgs + (1 if logo_exists else 0)
    nav_str = "".join(nav_items)
    sec_str = "".join(sections_html)
    num_cats = len(cat_keys)
    default_stats = (
        f"{num_cats} chart categories + {len(source_items)} source formats"
        f" · {total_svgs} SVGs{logo_suffix} · {total_fixtures} fixtures"
        if source_items
        else f"{num_cats} categories · {total_svgs} chart SVGs{logo_suffix} · {total_fixtures} JSON fixtures"
    )
    default_stats_html = html.escape(default_stats)
    default_stats_js = default_stats.replace("\\", "\\\\").replace("'", "\\'")

    return f"""<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>charts-rs SVG Gallery ({total_all} SVGs)</title>
  <style>
    :root {{
      --bg: #f8fafc;
      --surface: #ffffff;
      --border: #e2e8f0;
      --text: #0f172a;
      --muted: #64748b;
      --accent: #2563eb;
      --accent-soft: #eff6ff;
      --cols: 2;
    }}
    * {{ box-sizing: border-box; }}
    html {{ scroll-behavior: smooth; }}
    body {{
      margin: 0;
      background: var(--bg);
      color: var(--text);
      font: 14px/1.5 -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
    }}
    .topbar {{
      position: sticky;
      top: 0;
      z-index: 20;
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 12px 16px;
      padding: 10px 20px;
      background: rgba(255, 255, 255, 0.94);
      backdrop-filter: blur(8px);
      border-bottom: 1px solid var(--border);
    }}
    .brand {{
      display: flex;
      align-items: center;
      gap: 10px;
      margin-right: auto;
    }}
    .top-logo {{ width: 28px; height: 28px; object-fit: contain; }}
    .brand h1 {{ margin: 0; font-size: 16px; font-weight: 700; letter-spacing: -0.01em; }}
    .stats {{ font-size: 12px; color: var(--muted); }}
    .search-wrap {{
      position: relative;
      display: flex;
      align-items: center;
    }}
    .search {{
      width: 240px;
      padding: 6px 28px 6px 10px;
      border: 1px solid var(--border);
      border-radius: 7px;
      font-size: 13px;
      background: var(--bg);
      color: var(--text);
      outline: none;
    }}
    .search:focus {{ border-color: var(--accent); background: var(--surface); }}
    .kbd {{
      position: absolute;
      right: 8px;
      font-size: 11px;
      color: var(--muted);
      border: 1px solid var(--border);
      border-radius: 4px;
      padding: 0 4px;
      pointer-events: none;
    }}
    .seg {{
      display: inline-flex;
      border: 1px solid var(--border);
      border-radius: 7px;
      overflow: hidden;
      background: var(--bg);
    }}
    .seg button {{
      border: 0;
      background: transparent;
      color: var(--muted);
      padding: 5px 10px;
      font-size: 12px;
      font-weight: 500;
      cursor: pointer;
    }}
    .seg button + button {{ border-left: 1px solid var(--border); }}
    .seg button.active {{ background: var(--accent); color: #fff; }}
    .layout {{
      display: grid;
      grid-template-columns: 220px minmax(0, 1fr);
      gap: 0;
      align-items: start;
    }}
    .sidebar {{
      position: sticky;
      top: 53px;
      height: calc(100vh - 53px);
      overflow-y: auto;
      padding: 14px 12px 24px;
      background: var(--surface);
      border-right: 1px solid var(--border);
    }}
    .nav-title {{
      font-size: 11px;
      font-weight: 600;
      text-transform: uppercase;
      letter-spacing: 0.05em;
      color: var(--muted);
      padding: 0 8px 8px;
    }}
    .nav-item {{
      display: flex;
      justify-content: space-between;
      align-items: center;
      padding: 5px 8px;
      border-radius: 6px;
      color: var(--text);
      text-decoration: none;
      font-size: 13px;
    }}
    .nav-item:hover {{ background: var(--accent-soft); color: var(--accent); }}
    .nav-item.hidden {{ display: none; }}
    .badge {{
      font-size: 11px;
      color: var(--muted);
      background: var(--bg);
      border: 1px solid var(--border);
      border-radius: 999px;
      padding: 0 6px;
    }}
    .main {{
      padding: 20px 24px 60px;
      min-width: 0;
    }}
    .section {{ margin-bottom: 34px; scroll-margin-top: 68px; }}
    .section.hidden {{ display: none; }}
    .sec-head {{
      display: flex;
      align-items: baseline;
      gap: 10px;
      margin-bottom: 12px;
      padding-bottom: 6px;
      border-bottom: 1px solid var(--border);
    }}
    .sec-head h2 {{ margin: 0; font-size: 17px; font-weight: 700; }}
    .sec-meta {{ font-size: 12px; color: var(--muted); }}
    .grid {{
      display: grid;
      grid-template-columns: repeat(var(--cols), minmax(0, 1fr));
      gap: 16px;
    }}
    .card {{
      display: flex;
      flex-direction: column;
      background: var(--surface);
      border: 1px solid var(--border);
      border-radius: 10px;
      overflow: hidden;
      transition: box-shadow 0.15s ease, border-color 0.15s ease;
    }}
    .card:hover {{ border-color: #cbd5e1; box-shadow: 0 4px 16px rgba(15, 23, 42, 0.06); }}
    .card.hidden {{ display: none; }}
    .stage {{
      appearance: none;
      border: 0;
      width: 100%;
      height: 280px;
      padding: 14px;
      display: flex;
      align-items: center;
      justify-content: center;
      background: #ffffff;
      cursor: zoom-in;
      flex: 0 0 auto;
    }}
    body[data-cols="1"] .stage {{ height: 420px; }}
    body[data-bg="auto"] .stage.is-dark {{ background: #14161a; }}
    body[data-bg="dark"] .stage {{ background: #14161a; }}
    body[data-bg="checker"] .stage {{
      background-color: #f8fafc;
      background-image:
        linear-gradient(45deg, #e2e8f0 25%, transparent 25%),
        linear-gradient(-45deg, #e2e8f0 25%, transparent 25%),
        linear-gradient(45deg, transparent 75%, #e2e8f0 75%),
        linear-gradient(-45deg, transparent 75%, #e2e8f0 75%);
      background-size: 16px 16px;
      background-position: 0 0, 0 8px, 8px -8px, -8px 0;
    }}
    .stage img {{
      display: block;
      max-width: 100%;
      max-height: 100%;
      width: auto;
      height: auto;
      object-fit: contain;
    }}
    .card-foot {{
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 8px;
      padding: 8px 12px;
      border-top: 1px solid var(--border);
      background: var(--bg);
    }}
    .card-info {{ min-width: 0; }}
    .card-title {{
      font-size: 13px;
      font-weight: 600;
      white-space: nowrap;
      overflow: hidden;
      text-overflow: ellipsis;
    }}
    .card-meta {{ font-size: 11px; color: var(--muted); }}
    .card-actions {{ display: flex; gap: 6px; flex-shrink: 0; }}
    .btn-link {{
      display: inline-block;
      padding: 3px 7px;
      font-size: 11px;
      font-weight: 600;
      color: var(--accent);
      background: var(--surface);
      border: 1px solid var(--border);
      border-radius: 5px;
      text-decoration: none;
    }}
    .btn-link:hover {{ background: var(--accent-soft); border-color: var(--accent); }}
    .empty {{
      display: none;
      padding: 40px 20px;
      text-align: center;
      color: var(--muted);
    }}
    .empty.show {{ display: block; }}
    .modal {{
      position: fixed;
      inset: 0;
      z-index: 50;
      display: none;
      flex-direction: column;
      background: rgba(15, 23, 42, 0.85);
      backdrop-filter: blur(4px);
    }}
    .modal.open {{ display: flex; }}
    .modal-bar {{
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 12px;
      padding: 10px 18px;
      color: #f8fafc;
      font-size: 13px;
    }}
    .modal-actions {{ display: flex; gap: 8px; align-items: center; }}
    .modal-btn {{
      border: 1px solid rgba(255,255,255,0.25);
      background: rgba(255,255,255,0.1);
      color: #fff;
      padding: 5px 10px;
      border-radius: 6px;
      cursor: pointer;
      font-size: 12px;
    }}
    .modal-btn:hover {{ background: rgba(255,255,255,0.22); }}
    .modal-body {{
      flex: 1;
      min-height: 0;
      display: flex;
      align-items: center;
      justify-content: center;
      padding: 16px 24px 28px;
    }}
    .modal-frame {{
      max-width: 94vw;
      max-height: 85vh;
      padding: 16px;
      background: #ffffff;
      border-radius: 10px;
      box-shadow: 0 20px 50px rgba(0,0,0,0.45);
      overflow: auto;
    }}
    .modal-frame.is-dark {{ background: #14161a; }}
    .modal-frame img {{ display: block; max-width: 88vw; max-height: 78vh; width: auto; height: auto; }}
    @media (max-width: 900px) {{
      .layout {{ grid-template-columns: 1fr; }}
      .sidebar {{ position: static; height: auto; border-right: 0; border-bottom: 1px solid var(--border); display: flex; flex-wrap: wrap; gap: 6px; }}
      .nav-title {{ width: 100%; }}
      .grid {{ grid-template-columns: 1fr; }}
    }}
  </style>
</head>
<body data-bg="auto" data-cols="2">
  <header class="topbar">
    <div class="brand">
      {logo_img}
      <div>
        <h1>charts-rs SVG Gallery</h1>
        <div class="stats" id="stats">{default_stats_html}</div>
      </div>
    </div>
    <div class="search-wrap">
      <input class="search" id="search" type="search" placeholder="Filter by chart or file..." autocomplete="off">
      <span class="kbd">/</span>
    </div>
    <div class="seg" role="group" aria-label="Columns">
      <button type="button" data-cols="1">1 Col</button>
      <button type="button" data-cols="2" class="active">2 Col</button>
      <button type="button" data-cols="3">3 Col</button>
    </div>
    <div class="seg" role="group" aria-label="Backdrop">
      <button type="button" data-bg="auto" class="active">Auto</button>
      <button type="button" data-bg="light">Light</button>
      <button type="button" data-bg="checker">Checker</button>
      <button type="button" data-bg="dark">Dark</button>
    </div>
  </header>

  <div class="layout">
    <nav class="sidebar" aria-label="Chart Categories">
      <div class="nav-title">Categories</div>
      {nav_str}
    </nav>
    <main class="main">
      {sec_str}
      <div class="empty" id="empty">No matching SVG fixtures.</div>
    </main>
  </div>

  <div class="modal" id="modal" role="dialog" aria-modal="true" aria-label="SVG Preview">
    <div class="modal-bar">
      <div><strong id="modal-title"></strong> <span id="modal-meta" style="opacity:0.75;margin-left:8px;"></span></div>
      <div class="modal-actions">
        <button type="button" class="modal-btn" id="modal-prev">← Prev</button>
        <button type="button" class="modal-btn" id="modal-next">Next →</button>
        <button type="button" class="modal-btn" id="modal-close">Esc / Close</button>
      </div>
    </div>
    <div class="modal-body" id="modal-body">
      <div class="modal-frame" id="modal-frame"><img id="modal-img" alt=""></div>
    </div>
  </div>

  <script>
    const search = document.getElementById("search");
    const stats = document.getElementById("stats");
    const empty = document.getElementById("empty");
    const sections = [...document.querySelectorAll(".section")];
    const cards = [...document.querySelectorAll(".card")];
    const navItems = [...document.querySelectorAll(".nav-item")];

    function applyFilter() {{
      const q = search.value.trim().toLowerCase();
      let visibleCards = 0;
      let visibleSecs = 0;
      for (const sec of sections) {{
        const secCards = [...sec.querySelectorAll(".card")];
        let secVis = 0;
        for (const c of secCards) {{
          const hit = !q || c.dataset.search.includes(q);
          c.classList.toggle("hidden", !hit);
          if (hit) secVis++;
        }}
        sec.classList.toggle("hidden", secVis === 0);
        const badge = sec.querySelector(".sec-count");
        if (badge) badge.textContent = secVis;
        const nav = navItems.find(n => n.dataset.cat === sec.dataset.cat);
        if (nav) {{
          nav.classList.toggle("hidden", secVis === 0);
          const nb = nav.querySelector(".badge");
          if (nb) nb.textContent = secVis;
        }}
        visibleCards += secVis;
        if (secVis > 0) visibleSecs++;
      }}
      empty.classList.toggle("show", visibleCards === 0);
      stats.textContent = q
        ? `${{visibleSecs}} categories · ${{visibleCards}} matching SVGs (of {total_all})`
        : '{default_stats_js}';
    }}

    search.addEventListener("input", applyFilter);
    document.querySelectorAll(".seg button[data-cols]").forEach(btn => {{
      btn.addEventListener("click", () => {{
        document.querySelectorAll(".seg button[data-cols]").forEach(b => b.classList.remove("active"));
        btn.classList.add("active");
        document.documentElement.style.setProperty("--cols", btn.dataset.cols);
        document.body.dataset.cols = btn.dataset.cols;
      }});
    }});
    document.querySelectorAll(".seg button[data-bg]").forEach(btn => {{
      btn.addEventListener("click", () => {{
        document.querySelectorAll(".seg button[data-bg]").forEach(b => b.classList.remove("active"));
        btn.classList.add("active");
        document.body.dataset.bg = btn.dataset.bg;
      }});
    }});

    const modal = document.getElementById("modal");
    const modalImg = document.getElementById("modal-img");
    const modalTitle = document.getElementById("modal-title");
    const modalMeta = document.getElementById("modal-meta");
    const modalFrame = document.getElementById("modal-frame");
    let currentIdx = -1;

    function visibleStages() {{
      return cards.filter(c => !c.classList.contains("hidden")).map(c => c.querySelector(".stage"));
    }}
    function openStage(stage) {{
      const list = visibleStages();
      currentIdx = list.indexOf(stage);
      modalImg.src = stage.dataset.src;
      modalImg.alt = stage.dataset.title;
      modalTitle.textContent = stage.dataset.title;
      modalMeta.textContent = stage.dataset.meta;
      const mode = document.body.dataset.bg;
      modalFrame.classList.toggle("is-dark", mode === "dark" || (mode === "auto" && stage.classList.contains("is-dark")));
      modal.classList.add("open");
    }}
    function stepModal(delta) {{
      const list = visibleStages();
      if (!list.length) return;
      currentIdx = (currentIdx + delta + list.length) % list.length;
      openStage(list[currentIdx]);
    }}
    document.querySelectorAll(".stage").forEach(st => st.addEventListener("click", () => openStage(st)));
    document.getElementById("modal-prev").addEventListener("click", () => stepModal(-1));
    document.getElementById("modal-next").addEventListener("click", () => stepModal(1));
    document.getElementById("modal-close").addEventListener("click", () => modal.classList.remove("open"));
    document.getElementById("modal-body").addEventListener("click", e => {{
      if (e.target.id === "modal-body") modal.classList.remove("open");
    }});
    document.addEventListener("keydown", e => {{
      if (e.key === "/" && document.activeElement !== search && !modal.classList.contains("open")) {{
        e.preventDefault();
        search.focus();
      }} else if (modal.classList.contains("open")) {{
        if (e.key === "Escape") modal.classList.remove("open");
        else if (e.key === "ArrowLeft") stepModal(-1);
        else if (e.key === "ArrowRight") stepModal(1);
      }}
    }});
  </script>
</body>
</html>
"""


def _resolve_local_ref(raw_ref: str, base_dir: Path, root_dir: Path) -> str | None:
    """Validate a single reference string and return its POSIX path relative to root_dir."""
    ref = raw_ref.strip()
    if not ref:
        return None
    low = ref.lower()
    if low.startswith(_IGNORED_PREFIXES):
        return None
    if low.startswith(_EXTERNAL_PREFIXES):
        raise ValueError(f"external URL dependency is not allowed: {raw_ref}")

    parsed = urlsplit(ref)
    if parsed.scheme or parsed.netloc:
        raise ValueError(f"external URL dependency is not allowed: {raw_ref}")

    rel_path = unquote(parsed.path)
    if not rel_path:
        return None
    if Path(rel_path).is_absolute():
        raise ValueError(f"absolute file reference is not allowed: {raw_ref}")

    target = (base_dir / rel_path).resolve()
    try:
        rel_from_root = target.relative_to(root_dir)
    except ValueError as exc:
        raise ValueError(f"reference escapes asset root ({root_dir}): {raw_ref}") from exc

    if not target.is_file():
        raise FileNotFoundError(f"missing referenced file: {rel_from_root.as_posix()}")

    return rel_from_root.as_posix()


def collect_dependencies(gallery_path: Path, asset_dir: Path) -> list[str]:
    """Parse gallery.html (and nested SVG hrefs) and validate all referenced local files."""
    if not gallery_path.is_file():
        raise FileNotFoundError(f"gallery HTML not found: {gallery_path}")

    root_dir = asset_dir.resolve()
    html_text = gallery_path.read_text(encoding="utf-8")

    parser = _HtmlRefCollector()
    parser.feed(html_text)
    parser.close()

    deps: set[str] = set()
    svg_queue: deque[str] = deque()

    def _record(rel_posix: str | None) -> None:
        if rel_posix is None or rel_posix == gallery_path.name:
            return
        if rel_posix not in deps:
            deps.add(rel_posix)
            if rel_posix.lower().endswith(".svg"):
                svg_queue.append(rel_posix)

    html_base = gallery_path.resolve().parent
    for raw_ref in parser.refs:
        _record(_resolve_local_ref(raw_ref, html_base, root_dir))

    svg_href_re = re.compile(r"""(?:xlink:)?href\s*=\s*(?:"([^"]*)"|'([^']*)')""", re.I)
    while svg_queue:
        svg_rel = svg_queue.popleft()
        svg_path = root_dir / svg_rel
        svg_text = svg_path.read_text(encoding="utf-8", errors="replace")
        svg_base = svg_path.parent
        for double_q, single_q in svg_href_re.findall(svg_text):
            raw_svg_ref = double_q if double_q else single_q
            _record(_resolve_local_ref(raw_svg_ref, svg_base, root_dir))

    return sorted(deps)


def _detect_archive_kind(output: Path) -> tuple[str | None, str]:
    name = output.name
    low = name.lower()
    if low.endswith(".tar.gz"):
        return "tar.gz", name[:-7] or "gallery"
    if low.endswith(".tgz"):
        return "tar.gz", name[:-4] or "gallery"
    if low.endswith(".zip"):
        return "zip", name[:-4] or "gallery"
    return None, name


def _validate_output_path(output: Path, asset_dir: Path) -> None:
    out_resolved = output.resolve()
    asset_resolved = asset_dir.resolve()
    forbidden = {
        asset_resolved,
        REPO_ROOT.resolve(),
        Path.home().resolve(),
        Path("/"),
    }
    if out_resolved in forbidden:
        raise ValueError(f"refusing unsafe output path: {output}")
    try:
        asset_resolved.relative_to(out_resolved)
    except ValueError:
        pass
    else:
        raise ValueError(f"refusing output path that contains asset directory: {output}")


def export_gallery(
    gallery_path: Path,
    asset_dir: Path,
    rel_files: list[str],
    output: Path,
    force: bool = False,
    flat_archive: bool = False,
) -> None:
    """Export gallery.html and its referenced assets to a directory or archive."""
    _validate_output_path(output, asset_dir)

    archive_kind, archive_stem = _detect_archive_kind(output)
    raw_bytes = gallery_path.stat().st_size + sum((asset_dir / r).stat().st_size for r in rel_files)
    file_count = 1 + len(rel_files)

    if archive_kind is not None:
        if output.exists():
            if output.is_dir():
                raise ValueError(f"output path is an existing directory, not an archive: {output}")
            if not force:
                raise FileExistsError(f"output archive already exists (pass --force to overwrite): {output}")
        output.parent.mkdir(parents=True, exist_ok=True)
        prefix = "" if flat_archive else f"{archive_stem}/"

        if archive_kind == "zip":
            with zipfile.ZipFile(output, "w", compression=zipfile.ZIP_DEFLATED) as zf:
                zf.write(gallery_path, f"{prefix}gallery.html")
                for rel in rel_files:
                    zf.write(asset_dir / rel, f"{prefix}{rel}")
        else:
            with tarfile.open(output, "w:gz") as tf:
                tf.add(gallery_path, arcname=f"{prefix}gallery.html", recursive=False)
                for rel in rel_files:
                    tf.add(asset_dir / rel, arcname=f"{prefix}{rel}", recursive=False)

        archive_bytes = output.stat().st_size
        print(
            f"Exported {archive_kind}: {output} "
            f"({file_count} files: 1 HTML + {len(rel_files)} assets, "
            f"{_format_bytes(archive_bytes)} archive / {_format_bytes(raw_bytes)} raw)"
        )
        return

    if output.exists():
        if output.is_file() or output.is_symlink():
            if not force:
                raise FileExistsError(f"output path is an existing file (pass --force to overwrite): {output}")
            output.unlink()
        elif output.is_dir():
            if any(output.iterdir()):
                if not force:
                    raise FileExistsError(
                        f"output directory is not empty (pass --force to overwrite): {output}"
                    )
                shutil.rmtree(output)

    output.mkdir(parents=True, exist_ok=True)
    shutil.copy2(gallery_path, output / "gallery.html")
    for rel in rel_files:
        dest = output / rel
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(asset_dir / rel, dest)

    print(
        f"Exported directory: {output} "
        f"({file_count} files: 1 HTML + {len(rel_files)} assets, {_format_bytes(raw_bytes)})"
    )


def _build_parser() -> argparse.ArgumentParser:
    epilog = (
        "Examples:\n"
        "  ./scripts/export_gallery.py dist/gallery           Export gallery.html + referenced assets to a folder\n"
        "  ./scripts/export_gallery.py dist/gallery.zip       Export to a standalone .zip archive\n"
        "  ./scripts/export_gallery.py dist/gallery.tar.gz    Export to a standalone .tar.gz archive\n"
        "  ./scripts/export_gallery.py --check                Verify asset/gallery.html has zero missing or external refs\n"
        "  ./scripts/export_gallery.py --rebuild --check      Regenerate asset/gallery.html and verify references\n"
    )
    parser = argparse.ArgumentParser(
        description="Extract asset/gallery.html together with its referenced SVG/JSON assets.",
        epilog=epilog,
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    parser.add_argument(
        "output",
        nargs="?",
        type=Path,
        help="Destination directory, .zip archive, or .tar.gz / .tgz archive.",
    )
    parser.add_argument(
        "--rebuild",
        action="store_true",
        help="Regenerate <asset-dir>/gallery.html before checking or exporting.",
    )
    parser.add_argument(
        "--check",
        action="store_true",
        help="Verify <asset-dir>/gallery.html and check all referenced local assets exist.",
    )
    parser.add_argument(
        "-f",
        "--force",
        action="store_true",
        help="Overwrite an existing non-empty output directory or archive file.",
    )
    parser.add_argument(
        "--flat-archive",
        action="store_true",
        help="Omit the top-level folder wrapper inside .zip / .tar.gz archives.",
    )
    parser.add_argument(
        "--asset-dir",
        type=Path,
        default=DEFAULT_ASSET_DIR,
        help=f"Source asset directory containing gallery.html (default: {DEFAULT_ASSET_DIR}).",
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = _build_parser()
    args = parser.parse_args(argv)

    if args.output is None and not args.rebuild and not args.check:
        parser.print_help()
        return 1

    asset_dir: Path = args.asset_dir
    if not asset_dir.is_dir():
        print(f"error: asset directory not found: {asset_dir}", file=sys.stderr)
        return 1

    gallery_path = asset_dir / "gallery.html"
    try:
        if args.rebuild:
            rendered = build_gallery_html(asset_dir)
            gallery_path.write_text(rendered, encoding="utf-8")
            print(f"Rebuilt {gallery_path} ({_format_bytes(gallery_path.stat().st_size)})")
        elif args.output is not None and not gallery_path.is_file():
            rendered = build_gallery_html(asset_dir)
            gallery_path.write_text(rendered, encoding="utf-8")
            print(f"Generated missing {gallery_path} ({_format_bytes(gallery_path.stat().st_size)})")

        rel_files = collect_dependencies(gallery_path, asset_dir)
        svg_count = sum(1 for r in rel_files if r.lower().endswith(".svg"))
        json_count = sum(1 for r in rel_files if r.lower().endswith(".json"))
        other_count = len(rel_files) - svg_count - json_count
        if args.check:
            extra = f" + {other_count} other" if other_count else ""
            raw_bytes = gallery_path.stat().st_size + sum(
                (asset_dir / r).stat().st_size for r in rel_files
            )
            print(
                f"Verified {gallery_path}: {len(rel_files)} local refs "
                f"({svg_count} SVGs, {json_count} JSONs{extra}), 0 external URLs, "
                f"0 missing ({_format_bytes(raw_bytes)} total)"
            )

        if args.output is not None:
            export_gallery(
                gallery_path=gallery_path,
                asset_dir=asset_dir,
                rel_files=rel_files,
                output=args.output,
                force=args.force,
                flat_archive=args.flat_archive,
            )
    except Exception as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1

    return 0


if __name__ == "__main__":
    sys.exit(main())
