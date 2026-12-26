#!/usr/bin/env python3
"""Property C: One loan is told at most once on any mark (beginning, end, state, until-drop).

One-sentence property:
  On every mark of every rendered page, no loan id is told by more than one
  BorrowMade sentence (under the same `when` condition) — and likewise no loan
  id is duplicated across BorrowEnds, Borrowed, Reserved, or UntilDrop on one
  mark.

Planted fault (`--plant`):
  1. `split_holders`: on every mark with BorrowMade { by: { Holders: [...] } },
     split the single multi-holder BorrowMade sentence back into one BorrowMade
     sentence per holder with the same loan id (the exact fault from 8ff3f2ce8).
  2. `split_single_borrow`: on up to 50 sampled single-holder BorrowMade marks,
     add a second BorrowMade sentence for the same loan id.
"""
from __future__ import annotations

import argparse
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
import copy
import gzip
import json
from pathlib import Path
import random
import sys


LOAN_TAGS = ("BorrowMade", "BorrowEnds", "Borrowed", "Reserved", "UntilDrop")


def check_claims(claims: dict) -> list[dict]:
    findings = []
    for mid, items in claims.items():
        if not isinstance(items, list):
            continue
        seen: dict[tuple[str, str | None, int], list[dict]] = defaultdict(list)
        for s in items:
            if not isinstance(s, dict):
                continue
            c = s.get("claim")
            if not isinstance(c, dict) or len(c) != 1:
                continue
            (tag, body), = c.items()
            if not isinstance(body, dict):
                continue
            when = s.get("when")
            if tag in ("BorrowMade", "Borrowed", "Reserved", "UntilDrop"):
                lid = body.get("loan")
                what = body.get("what")
                subj = what.get("text") if isinstance(what, dict) else str(what)
                if lid is not None:
                    seen[(tag, when, lid, subj)].append(body)
            elif tag == "BorrowEnds":
                of = tuple(x.get("text") if isinstance(x, dict) else str(x) for x in (body.get("of") or []))
                for lid in body.get("loans") or []:
                    seen[(tag, when, lid, of)].append(body)
        for (tag, when, lid, subj), occs in seen.items():
            if len(occs) > 1:
                findings.append({
                    "mark": mid,
                    "tag": tag,
                    "when": when,
                    "loan": lid,
                    "subject": subj,
                    "count": len(occs),
                    "bys": [o.get("by") for o in occs] if tag == "BorrowMade" else None,
                })
    return findings


def _scan_one(path_str: str) -> tuple[str, list[dict], int]:
    p = Path(path_str)
    d = json.loads(gzip.decompress(p.read_bytes()))
    claims = d.get("claims", {})
    holders_count = 0
    for items in claims.values():
        if not isinstance(items, list):
            continue
        for s in items:
            c = s.get("claim") if isinstance(s, dict) else None
            if isinstance(c, dict) and "BorrowMade" in c:
                by = c["BorrowMade"].get("by")
                if isinstance(by, dict) and "Holders" in by:
                    holders_count += 1
    return p.stem.replace(".json", ""), check_claims(claims), holders_count


def run_suite(name: str, suite_dir: Path, jobs: int) -> dict:
    pages_dir = suite_dir / "pages"
    files = sorted(str(p) for p in pages_dir.glob("*.json.gz"))
    by_tag: dict[str, list[dict]] = defaultdict(list)
    holders_marks = 0
    with ProcessPoolExecutor(max_workers=jobs) as ex:
        for prog, fds, hc in ex.map(_scan_one, files, chunksize=32):
            holders_marks += hc
            for f in fds:
                by_tag[f["tag"]].append({"program": prog, **f})
    summary = {
        "pages": len(files),
        "multi_holder_borrow_made_marks": holders_marks,
        "total": [sum(len(v) for v in by_tag.values()),
                  len({it["program"] for v in by_tag.values() for it in v})],
        "by_tag": {
            tag: [len(v), len({it["program"] for it in v})]
            for tag, v in sorted(by_tag.items())
        },
        "samples": {tag: v[:5] for tag, v in sorted(by_tag.items())},
    }
    print(f"\n=== Property C [{name}] ({len(files)} pages, {holders_marks} multi-holder BorrowMade marks) ===")
    print(f"  Duplicate loan sentences total: {summary['total'][0]}/{summary['total'][1]}")
    for tag, (cnt, progs) in summary["by_tag"].items():
        ex = summary["samples"][tag][0]
        print(f"    {tag:16s}: {cnt:4d}/{progs:4d}  ex=({ex['program']}, {ex['mark']}, loan={ex['loan']}, count={ex['count']})")
    return summary


def run_planted(suite_dir: Path, seed: int) -> bool:
    pages_dir = suite_dir / "pages"
    files = sorted(pages_dir.glob("*.json.gz"))
    rng = random.Random(seed)
    split_holders_cases = []
    single_borrow_cases = []
    for f in files:
        d = json.loads(gzip.decompress(f.read_bytes()))
        claims = d.get("claims", {})
        for mid, items in claims.items():
            if not isinstance(items, list):
                continue
            for idx, s in enumerate(items):
                c = s.get("claim") if isinstance(s, dict) else None
                if not (isinstance(c, dict) and "BorrowMade" in c):
                    continue
                bm = c["BorrowMade"]
                if bm.get("loan") is None:
                    continue
                by = bm.get("by")
                if isinstance(by, dict) and "Holders" in by and len(by["Holders"]) >= 2:
                    split_holders_cases.append((f.stem, mid, idx, copy.deepcopy(items)))
                elif isinstance(by, dict) and "Holder" in by:
                    single_borrow_cases.append((f.stem, mid, idx, copy.deepcopy(items)))

    rng.shuffle(single_borrow_cases)
    single_borrow_cases = single_borrow_cases[:50]

    # Fault 1: split every multi-holder BorrowMade back into one sentence per holder
    caught_1 = 0
    for prog, mid, idx, items in split_holders_cases:
        orig = items[idx]
        bm = orig["claim"]["BorrowMade"]
        holders = bm["by"]["Holders"]
        replacement = []
        for h in holders:
            s2 = copy.deepcopy(orig)
            s2["claim"]["BorrowMade"]["by"] = {"Holder": h}
            replacement.append(s2)
        mutated = items[:idx] + replacement + items[idx + 1:]
        fds = check_claims({mid: mutated})
        if any(x["tag"] == "BorrowMade" and x["loan"] == bm["loan"] for x in fds):
            caught_1 += 1

    # Fault 2: duplicate a single-holder BorrowMade with a second holder on the same loan
    caught_2 = 0
    for prog, mid, idx, items in single_borrow_cases:
        orig = items[idx]
        bm = orig["claim"]["BorrowMade"]
        s2 = copy.deepcopy(orig)
        s2["claim"]["BorrowMade"]["by"] = {"Holder": {"text": "other_holder", "place": None}}
        mutated = items[:idx + 1] + [s2] + items[idx + 1:]
        fds = check_claims({mid: mutated})
        if any(x["tag"] == "BorrowMade" and x["loan"] == bm["loan"] for x in fds):
            caught_2 += 1

    total = len(split_holders_cases) + len(single_borrow_cases)
    caught = caught_1 + caught_2
    print(f"\n=== Property C Planted Faults (seed={seed}) ===")
    print(f"  split_holders       : {caught_1}/{len(split_holders_cases)}")
    print(f"  split_single_borrow : {caught_2}/{len(single_borrow_cases)}")
    print(f"  TOTAL               : {caught}/{total}")
    return caught == total and len(split_holders_cases) > 0


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--suite", action="append", nargs=2, metavar=("NAME", "DIR"), required=True)
    ap.add_argument("--jobs", type=int, default=12)
    ap.add_argument("--out", type=Path)
    ap.add_argument("--plant", type=Path, help="Suite dir on which to run planted-fault verification")
    ap.add_argument("--seed", type=int, default=42)
    args = ap.parse_args()

    out = {}
    ok = True
    for name, d in args.suite:
        res = run_suite(name, Path(d), args.jobs)
        out[name] = res
        if res["total"][0] != 0:
            ok = False
    if args.out:
        args.out.write_text(json.dumps(out, indent=2) + "\n")
    if args.plant:
        if not run_planted(args.plant, args.seed):
            ok = False
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
