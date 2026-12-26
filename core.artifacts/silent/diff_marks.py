#!/usr/bin/env python3
"""Compare rendered pages between two rounds and sample changed marks to read."""

from __future__ import annotations

import argparse
import gzip
import json
import random
from collections import Counter
from multiprocessing import get_context
from pathlib import Path

BASE_DIR = None
NEW_DIR = None
SOURCES = None


def extract_marks(path: Path) -> dict[str, str]:
    """Return {mark_id: caption_text} for every drawn mark in timeline_panel."""
    if not path.exists():
        return {}
    with gzip.open(path, "rt", encoding="utf-8") as f:
        doc = json.load(f)
    # Use checks.marks for exact drawn marks + claims/SVG texts
    marks = {}
    # Extract data-rv-id -> title / text from timeline_panel via xml
    from xml.etree import ElementTree

    root = ElementTree.fromstring(doc["timeline_panel"])
    for el in root.iter():
        mid = el.attrib.get("data-rv-id")
        if not mid:
            continue
        if mid.startswith("code:") or mid.startswith("hdr:"):
            continue
        title = el.attrib.get("data-tooltip-text", "")
        if not title:
            for ch in el:
                if ch.tag.endswith("title") and ch.text:
                    title = ch.text
                    break
        marks[mid] = title
    return marks


def diff_one(tag: str):
    b_marks = extract_marks(BASE_DIR / "pages" / f"{tag}.json.gz")
    n_marks = extract_marks(NEW_DIR / "pages" / f"{tag}.json.gz")
    if b_marks == n_marks:
        return tag, []
    diffs = []
    all_keys = sorted(set(b_marks) | set(n_marks))
    for k in all_keys:
        bv = b_marks.get(k)
        nv = n_marks.get(k)
        if bv == nv:
            continue
        if bv is None:
            kind = "added"
        elif nv is None:
            kind = "removed"
        else:
            kind = "changed"
        diffs.append((kind, tag, k, bv, nv))
    return tag, diffs


def main() -> None:
    global BASE_DIR, NEW_DIR, SOURCES
    ap = argparse.ArgumentParser()
    ap.add_argument("--base", type=Path, required=True)
    ap.add_argument("--new", type=Path, required=True)
    ap.add_argument("--n", type=int, default=35)
    ap.add_argument("--seed", type=int, default=20261225)
    ap.add_argument("--jobs", type=int, default=12)
    ap.add_argument("--out", type=Path, default=None)
    args = ap.parse_args()

    BASE_DIR = args.base
    NEW_DIR = args.new
    SOURCES = json.loads((args.new / "sources.json").read_text())
    tags = sorted(SOURCES)

    with get_context("fork").Pool(args.jobs) as pool:
        results = pool.map(diff_one, tags, chunksize=32)

    counts = Counter()
    progs_changed = set()
    by_mark_kind = Counter()
    all_diffs = []
    for tag, diffs in results:
        if diffs:
            progs_changed.add(tag)
        for d in diffs:
            kind, t, mid, bv, nv = d
            counts[kind] += 1
            mtype = mid.split(":")[1] if ":" in mid else "other"
            by_mark_kind[(kind, mtype)] += 1
            all_diffs.append(d)

    print(f"Programs changed: {len(progs_changed)} / {len(tags)}")
    print(f"Total mark diffs: {len(all_diffs)} (added={counts['added']}, removed={counts['removed']}, changed={counts['changed']})")
    for (k, mt), c in sorted(by_mark_kind.items(), key=lambda x: -x[1]):
        print(f"  {k:8} {mt:15}: {c}")

    rng = random.Random(args.seed)
    sample = all_diffs if len(all_diffs) <= args.n else rng.sample(all_diffs, args.n)
    print(f"\n=== Random sample ({len(sample)} of {len(all_diffs)}, seed={args.seed}) ===")
    lines_out = []
    for idx, (kind, tag, mid, bv, nv) in enumerate(sample, 1):
        src_path = Path(SOURCES[tag])
        src_lines = src_path.read_text().splitlines() if src_path.exists() else []
        # Guess line number from @L...
        lno = None
        if "@L" in mid:
            part = mid.split("@L", 1)[1].split(":", 1)[0].split("-", 1)[0]
            if part.isdigit():
                lno = int(part)
        ctx = ""
        if lno and src_lines:
            lo = max(1, lno - 1)
            hi = min(len(src_lines), lno + 1)
            ctx = " | ".join(f"L{i}: {src_lines[i-1].strip()}" for i in range(lo, hi + 1))
        entry = f"[{idx:2}] ({kind}) {tag} :: {mid}\n     code: {ctx}\n     old : {bv!r}\n     new : {nv!r}"
        print(entry)
        lines_out.append(entry)

    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(
            f"Programs changed: {len(progs_changed)} / {len(tags)}\n"
            f"Total mark diffs: {len(all_diffs)} (added={counts['added']}, removed={counts['removed']}, changed={counts['changed']})\n"
            + "\n".join(lines_out) + "\n"
        )


if __name__ == "__main__":
    main()
