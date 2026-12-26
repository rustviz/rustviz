#!/usr/bin/env python3
"""Property A: Every drawn mark on a page has words unless it is a valid `Stretch::Inside`.

Exact property (per 00-task.md A.1, coordinator clarification, design.md §13 rule 1,
and drawing/hide.rs):
  1. Every drawn timeline mark (`line`, `branch_line`, `bracket`, `dot`, `arrow`, `call`,
     `fn`, `closure_frame`, `stop_bar`) must either:
     (a) carry both non-empty `claims` and non-empty `data-tooltip-text` on every SVG
         element carrying its `data-rv-id`, OR
     (b) be a `Stretch::Inside { above, below }` on a `line`, `branch_line`, or `bracket`
         with empty `claims`, no `data-tooltip-text`, `pointer-events="none"`, AND where
         no statement can actually stand in that mark's own body between row `above` and
         row `below` (verified by inserting `let () = __here();` before every row
         `r in (above, below]` and compiling with `rustc`: either `rustc` refuses the
         insertion, or `-Zdump-mir=built` proves `__here()` landed only in a *different*
         body such as a nested closure body, never in the mark's own body).
  2. Any other drawn mark without words, any mismatch between `claims` and SVG tooltip,
     or any `Stretch::Inside` where `rustc` accepts a statement in the same body is a
     FAULT.
  3. Silent `header` marks (`hdr:*`) are reported separately (temporaries, statics, and
     certain captures legitimately have 0 declaration rules).

Usage:
  steve build --cpu 12 --mem 6 -- python3 core.artifacts/silent/prop_a_silent_marks.py \\
      [suite_root] [--out FILE] [--planted] [--jobs 12]
"""
from __future__ import annotations

import argparse
import collections
import copy
import gzip
import hashlib
import json
import multiprocessing
import os
import re
import subprocess
import tempfile
import time
import xml.etree.ElementTree as ET
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

DRAWN_KINDS = {
    "line",
    "branch_line",
    "bracket",
    "dot",
    "arrow",
    "call",
    "fn",
    "closure_frame",
    "stop_bar",
}

DEFAULT_BASE = Path("/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10349-g1/combined-v2")
DEFAULT_CACHE = Path(__file__).resolve().parent / "inside_probe_cache.jsonl"


def rustc_bin(repo_root: Path) -> str:
    tc = repo_root / "rust-toolchain.toml"
    if tc.exists():
        for line in tc.read_text().splitlines():
            if line.strip().startswith("channel"):
                chan = line.split('"')[1]
                base = Path(os.environ.get("RUSTUP_HOME", Path.home() / ".rustup")) / "toolchains"
                hits = sorted(base.glob(chan + "-*"))
                if hits:
                    return str(hits[0] / "bin/rustc")
    return "rustc"


def has_main(src: str) -> bool:
    return re.search(r"^(?:pub\s+)?(?:async\s+)?fn\s+main\b", src, re.M) is not None


def _resolve_source_path(prog: str, sources_map: dict, repo_root: Path) -> Path | None:
    raw = sources_map.get(prog)
    if raw:
        p = Path(raw)
        if not p.exists():
            idx = raw.find("rustviz-plugin/")
            if idx >= 0:
                p = repo_root / raw[idx:]
        if p.exists():
            return p
    rel = prog.replace("__", "/") + ".rs"
    cand = repo_root / "rustviz-plugin/tests" / rel
    if cand.exists():
        return cand
    return None


def probe_insertion(rustc: str, src: str, row: int) -> tuple[bool, bool, list[str], str | None]:
    """Insert `let () = __here();` before 1-based line `row` and compile with rustc.

    Returns (accepted, unreachable, bodies_with_here, first_error_msg).
    If accepted, dumps `-Zdump-mir=built` to identify every MIR body containing `__here()`.
    """
    lines = src.splitlines()
    if row < 1 or row > len(lines) + 1:
        return False, False, [], "row out of range"
    mut_lines = list(lines)
    mut_lines.insert(row - 1, "let () = __here();")
    mut_lines.append("#[allow(dead_code)] fn __here() {}")
    code = "\n".join(mut_lines) + "\n"
    is_lib = not has_main(src)

    with tempfile.TemporaryDirectory(prefix="pa_probe_") as tmp:
        tmp_p = Path(tmp)
        rs = tmp_p / "probe.rs"
        rs.write_text(code)
        mir_dir = tmp_p / "mir"
        cmd = [
            rustc,
            "--edition=2024",
            "--crate-name", "pa_probe",
            *(["--crate-type=lib"] if is_lib else []),
            "--emit=metadata",
            "--error-format=json",
            "-Zdump-mir=built",
            f"-Zdump-mir-dir={mir_dir}",
            "-o", str(tmp_p / "probe.rmeta"),
            str(rs),
        ]
        r = subprocess.run(cmd, capture_output=True, text=True, timeout=30)
        unreachable = False
        first_err = None
        for ln in r.stderr.splitlines():
            if not ln.startswith("{"):
                continue
            try:
                m = json.loads(ln)
            except json.JSONDecodeError:
                continue
            c = (m.get("code") or {}).get("code")
            if c == "unreachable_code":
                unreachable = True
            if m.get("level") == "error" and first_err is None:
                first_err = m.get("message")
        if r.returncode != 0:
            return False, False, [], first_err
        bodies = []
        if mir_dir.is_dir():
            for mf in mir_dir.glob("*.mir"):
                txt = mf.read_text(errors="replace")
                if "= __here() -> [" in txt:
                    mm = re.match(r"// MIR for `(.+?)` after built", txt)
                    if mm:
                        bodies.append(mm.group(1))
        return True, unreachable, sorted(set(bodies)), None


def _resolve_mir_body(mir_name: str, body_names: set[str]) -> str:
    if mir_name in body_names:
        return mir_name
    m = re.fullmatch(r"<impl at [^>]+>(::.+)", mir_name)
    if m:
        matches = [n for n in body_names if n.endswith(m.group(1))]
        if len(matches) == 1:
            return matches[0]
    # Also match suffix if crate prefix differs (e.g. `pa_probe::foo` -> `foo`)
    if mir_name.startswith("pa_probe::"):
        stripped = mir_name[len("pa_probe::"):]
        if stripped in body_names:
            return stripped
    # Generic impl path fallback: match by last two segments if unique
    parts = mir_name.split("::")
    if len(parts) >= 2:
        suf = "::" + "::".join(parts[-2:])
        matches = [n for n in body_names if n.endswith(suf)]
        if len(matches) == 1:
            return matches[0]
    return mir_name


def _classify_silent_header(mk: dict, rustc_bodies: dict) -> str:
    on = mk.get("on") or {}
    col = on.get("Column") if isinstance(on, dict) else None
    if not col:
        return "header:no_column"
    label = col.get("label", "")
    if label.startswith("the temporary "):
        return "header:temporary"
    body_id = mk.get("body")
    places = col.get("places") or []
    b = rustc_bodies.get(body_id)
    if b and places:
        loc = places[0]["local"]
        proj = places[0]["projection"]
        if loc < len(b["vars"]):
            v = b["vars"][loc]
            if v.get("static"):
                return "header:static"
            if proj:
                if "{closure" in v.get("ty", "") or "{async" in v.get("ty", ""):
                    return "header:closure_capture"
                return "header:projected_field"
            return "header:local_no_rule"
    return "header:other"


def extract_page_marks(prog: str, page: dict) -> tuple[list[dict], list[dict], list[dict]]:
    """Fast pass over one page (no rustc invocation yet).

    Returns:
      - immediate_faults: non-Inside silent drawn marks, claim/SVG mismatches, interactive Inside marks
      - inside_marks: list of Stretch::Inside marks needing statement-gap verification
      - silent_headers: silent header marks (reported separately)
    """
    claims = page.get("claims") or {}
    checks = page.get("checks") or {}
    marks_data = checks.get("marks") or {}
    mlist = marks_data.get("list") or []
    id_to_mark = {mid: mlist[idx] for mid, idx in marks_data.get("elements") or []}
    rustc_bodies = {b["body"]: b for b in checks.get("rustc") or []}
    body_id_to_name = {b["body"]: b["name"] for b in checks.get("rustc") or []}

    svg_text = page.get("timeline_panel") or ""
    if not svg_text:
        return [], [], []

    root = ET.fromstring(svg_text)
    groups: dict[str, list[ET.Element]] = collections.defaultdict(list)
    for node in root.iter():
        rid = node.get("data-rv-id")
        if rid is not None:
            groups[rid].append(node)

    immediate_faults = []
    inside_marks = []
    silent_headers = []

    for mid, nodes in groups.items():
        kind = nodes[0].get("data-rv-kind") or ""
        if kind == "code_line":
            continue
        cl = claims.get(mid)
        has_claim = bool(cl)
        tooltips = [n.get("data-tooltip-text") for n in nodes]
        has_all_tt = all(bool(t) for t in tooltips)
        has_any_tt = any(bool(t) for t in tooltips)
        mk = id_to_mark.get(mid)

        if kind == "header":
            if not has_claim or not has_all_tt:
                cause = _classify_silent_header(mk, rustc_bodies) if mk else "header:missing_mark"
                if has_claim != has_any_tt:
                    cause = "header:claim_svg_mismatch"
                silent_headers.append({"program": prog, "mark": mid, "cause": cause})
            continue

        if kind not in DRAWN_KINDS:
            continue

        # Check if this mark carries Stretch::Inside
        inside_ranges = []
        if mk:
            for bid, part in mk.get("reason", {}).get("parts", []):
                for c in part.get("causes", []):
                    st = c.get("data", {}).get("State")
                    if isinstance(st, dict) and "Inside" in st:
                        ins = st["Inside"]
                        inside_ranges.append((bid, body_id_to_name.get(bid, f"b{bid}"), ins["above"], ins["below"]))

        if inside_ranges:
            # Stretch::Inside is only allowed on line / branch_line / bracket and must have empty claim + no tooltip
            if kind not in ("line", "branch_line", "bracket"):
                immediate_faults.append({
                    "program": prog, "mark": mid, "kind": kind,
                    "cause": f"inside_on_wrong_kind:{kind}", "rows": mk.get("rows") if mk else None,
                })
                continue
            if has_claim or has_any_tt:
                immediate_faults.append({
                    "program": prog, "mark": mid, "kind": kind,
                    "cause": f"inside_has_words:{kind}", "rows": mk.get("rows") if mk else None,
                })
                continue
            inside_marks.append({
                "program": prog,
                "mark": mid,
                "kind": kind,
                "rows": mk.get("rows") if mk else None,
                "state": mk.get("state", {}).get("shows") if (mk and mk.get("state")) else None,
                "ranges": inside_ranges,
                "all_bodies": sorted(body_id_to_name.values()),
            })
            continue

        # Not Stretch::Inside: MUST have both claim and tooltip!
        if has_claim and has_all_tt:
            continue
        if has_claim and not has_all_tt:
            cause = f"mismatch:claim_without_tooltip:{kind}"
        elif not has_claim and has_any_tt:
            cause = f"mismatch:tooltip_without_claim:{kind}"
        else:
            cause = f"silent_non_inside:{kind}"
        immediate_faults.append({
            "program": prog, "mark": mid, "kind": kind,
            "cause": cause, "rows": mk.get("rows") if mk else None,
        })

    return immediate_faults, inside_marks, silent_headers


def _worker_extract(path: Path):
    prog = path.name[:-8]
    page = json.load(gzip.open(path, "rt"))
    return prog, *extract_page_marks(prog, page)


def load_cache(cache_path: Path) -> dict[tuple[str, int], tuple[bool, bool, list[str], str | None]]:
    cache = {}
    if cache_path.is_file():
        for line in cache_path.read_text().splitlines():
            if not line.strip():
                continue
            rec = json.loads(line)
            cache[(rec[0], rec[1])] = (rec[2], rec[3], rec[4], rec[5])
    return cache


def evaluate_suite(
    suite_dir: Path,
    repo_root: Path,
    rustc: str,
    cache: dict,
    cache_path: Path,
    jobs: int,
) -> dict:
    pages_dir = suite_dir / "pages" if (suite_dir / "pages").is_dir() else suite_dir
    meta_dir = suite_dir if (suite_dir / "pages").is_dir() else suite_dir.parent
    sources_map = json.loads((meta_dir / "sources.json").read_text()) if (meta_dir / "sources.json").exists() else {}
    files = sorted(pages_dir.glob("*.json.gz"))

    immediate_faults = []
    inside_marks = []
    silent_headers = []

    ctx = multiprocessing.get_context("fork")
    with ctx.Pool(jobs) as pool:
        for prog, imm, ins, hdrs in pool.imap_unordered(_worker_extract, files, chunksize=32):
            immediate_faults.extend(imm)
            inside_marks.extend(ins)
            silent_headers.extend(hdrs)

    # Collect unique (prog, row) pairs from all Stretch::Inside marks
    src_cache: dict[str, tuple[str, str]] = {}  # prog -> (sha256, text)
    needed_probes: dict[tuple[str, int], tuple[str, str]] = {}  # (sha, row) -> (prog, text)
    for im in inside_marks:
        prog = im["program"]
        if prog not in src_cache:
            sp = _resolve_source_path(prog, sources_map, repo_root)
            if sp is not None:
                txt = sp.read_text(errors="replace")
                sha = hashlib.sha256(txt.encode()).hexdigest()[:24]
                src_cache[prog] = (sha, txt)
            else:
                src_cache[prog] = ("", "")
        sha, txt = src_cache[prog]
        if not sha:
            continue
        for _, _, a, b in im["ranges"]:
            for r in range(a + 1, b + 1):
                if (sha, r) not in cache and (sha, r) not in needed_probes:
                    needed_probes[(sha, r)] = (prog, txt)

    if needed_probes:
        print(f"  [{suite_dir.name}] Probing {len(needed_probes)} unique (file, row) pairs with rustc ({jobs} workers)...", flush=True)
        items = [(sha, row, txt) for (sha, row), (_, txt) in needed_probes.items()]

        def _run_probe(item):
            sha, row, txt = item
            return sha, row, probe_insertion(rustc, txt, row)

        cache_path.parent.mkdir(parents=True, exist_ok=True)
        with cache_path.open("a") as cf, ThreadPoolExecutor(max_workers=jobs) as ex:
            done = 0
            for sha, row, res in ex.map(_run_probe, items):
                cache[(sha, row)] = res
                cf.write(json.dumps([sha, row, *res], separators=(",", ":")) + "\n")
                done += 1
                if done % 1000 == 0 or done == len(items):
                    cf.flush()
                    print(f"    probed {done}/{len(items)}", flush=True)

    # Judge every Stretch::Inside mark against the rustc probe results!
    inside_verdicts = collections.Counter()
    inside_progs = collections.defaultdict(set)
    inside_faults = []

    for im in inside_marks:
        prog = im["program"]
        sha, _ = src_cache.get(prog, ("", ""))
        body_set = set(im["all_bodies"])
        mark_status = "valid_refused"
        fault_detail = None

        for bid, bname, a, b in im["ranges"]:
            if not sha:
                mark_status = "no_source"
                continue
            for r in range(a + 1, b + 1):
                accepted, unreachable, seen_bodies, err = cache.get((sha, r), (False, False, [], "missing"))
                if not accepted:
                    continue
                resolved = [_resolve_mir_body(s, body_set) for s in seen_bodies]
                if bname in resolved:
                    mark_status = "fault_same_body_unreachable" if unreachable else "fault_same_body"
                    fault_detail = {"row": r, "body": bname, "mir_bodies": resolved, "unreachable": unreachable}
                    break
                elif not resolved:
                    # Inserted text fell inside a multi-line string literal or comment; __here() never compiled as a call
                    continue
                elif all(s in body_set or s.startswith(bname + "::") or "::{synthetic#" in s or "::{closure#" in s for s in resolved):
                    if mark_status == "valid_refused":
                        mark_status = "valid_another_body"
                else:
                    mark_status = "fault_unclassified_body"
                    fault_detail = {"row": r, "body": bname, "mir_bodies": resolved, "raw_mir": seen_bodies}
                    break
            if mark_status.startswith("fault_"):
                break

        inside_verdicts[mark_status] += 1
        inside_progs[mark_status].add(prog)
        if mark_status.startswith("fault_"):
            inside_faults.append({
                "program": prog,
                "mark": im["mark"],
                "kind": im["kind"],
                "cause": f"{mark_status}:{im['kind']}",
                "rows": im["rows"],
                "state": im["state"],
                "detail": fault_detail,
            })

    all_faults = immediate_faults + inside_faults
    by_cause = collections.Counter()
    progs_by_cause = collections.defaultdict(set)
    samples = {}
    for f in all_faults:
        by_cause[f["cause"]] += 1
        progs_by_cause[f["cause"]].add(f["program"])
        samples.setdefault(f["cause"], f)

    hdr_by_cause = collections.Counter()
    hdr_progs = collections.defaultdict(set)
    for h in silent_headers:
        hdr_by_cause[h["cause"]] += 1
        hdr_progs[h["cause"]].add(h["program"])

    return {
        "pages": len(files),
        "faults_total": [len(all_faults), len({f["program"] for f in all_faults})],
        "by_cause": {k: [by_cause[k], len(progs_by_cause[k])] for k, _ in by_cause.most_common()},
        "samples": samples,
        "inside_total": [len(inside_marks), len({m["program"] for m in inside_marks})],
        "inside_verdicts": {k: [inside_verdicts[k], len(inside_progs[k])] for k, _ in inside_verdicts.most_common()},
        "header_silent_total": [len(silent_headers), len({h["program"] for h in silent_headers})],
        "header_by_cause": {k: [hdr_by_cause[k], len(hdr_progs[k])] for k, _ in hdr_by_cause.most_common()},
        "faults": all_faults,
    }


def run_planted_faults(
    pages_dir: Path,
    sources_map: dict,
    repo_root: Path,
    rustc: str,
    cache: dict,
    trials_per_kind: int = 25,
) -> dict:
    """Plant 10 kinds of synthetic faults (including Stretch::Inside on a real statement gap)."""
    files = sorted(pages_dir.glob("*.json.gz"))
    fault_kinds = [
        "clear_line",
        "clear_branch_line",
        "clear_bracket",
        "clear_dot",
        "clear_arrow",
        "clear_call",
        "clear_fn",
        "strip_svg_tooltip_keep_claim",
        "clear_claim_keep_svg_tooltip",
        "plant_inside_on_real_gap",
    ]
    tried = collections.Counter()
    caught = collections.Counter()

    for fpath in files:
        if all(tried[k] >= trials_per_kind for k in fault_kinds):
            break
        prog = fpath.name[:-8]
        page = json.load(gzip.open(fpath, "rt"))
        svg = page.get("timeline_panel") or ""
        if not svg:
            continue
        claims = page.get("claims") or {}
        root = ET.fromstring(svg)
        by_kind = collections.defaultdict(list)
        for el in root.iter():
            rid = el.get("data-rv-id")
            k = el.get("data-rv-kind")
            if rid and k in DRAWN_KINDS and claims.get(rid) and el.get("data-tooltip-text"):
                by_kind[k].append(rid)

        base_imm, _, _ = extract_page_marks(prog, page)
        base_marks = {f["mark"] for f in base_imm}

        for fk in fault_kinds:
            if tried[fk] >= trials_per_kind:
                continue
            if fk == "plant_inside_on_real_gap":
                # Find a Stretch::Here line with rows [a, b] where b > a and rustc accepts insertion in same body
                sp = _resolve_source_path(prog, sources_map, repo_root)
                if sp is None:
                    continue
                marks = page["checks"]["marks"]
                mlist = marks["list"]
                id_to_idx = dict(marks["elements"])
                body_names = {b["body"]: b["name"] for b in page["checks"]["rustc"]}
                cand = None
                for rid in by_kind["line"]:
                    idx = id_to_idx.get(rid)
                    if idx is None:
                        continue
                    mk = mlist[idx]
                    rows = mk.get("rows") or []
                    parts = mk.get("reason", {}).get("parts", [])
                    if len(rows) == 2 and rows[1] > rows[0] and len(parts) == 1 and parts[0][1].get("causes"):
                        bid = parts[0][0]
                        bname = body_names.get(bid)
                        st = parts[0][1]["causes"][0].get("data", {}).get("State")
                        if isinstance(st, dict) and "Here" in st and bname:
                            cand = (rid, idx, bid, bname, rows[0], rows[1])
                            break
                if not cand:
                    continue
                rid, idx, bid, bname, a, b = cand
                txt = sp.read_text(errors="replace")
                sha = hashlib.sha256(txt.encode()).hexdigest()[:24]
                # Ensure the gap really accepts a statement in `bname`
                ok_row = None
                for r in range(a + 1, b + 1):
                    res = cache.get((sha, r))
                    if res is None:
                        res = probe_insertion(rustc, txt, r)
                        cache[(sha, r)] = res
                    if res[0] and bname in [_resolve_mir_body(s, set(body_names.values())) for s in res[2]]:
                        ok_row = r
                        break
                if ok_row is None:
                    continue
                # Plant Stretch::Inside on this real gap!
                mut = copy.deepcopy(page)
                mut["claims"][rid] = []
                mut["checks"]["marks"]["list"][idx]["reason"]["parts"][0][1]["causes"] = [
                    {"data": {"State": {"Inside": {"above": a, "below": b}}}, "fact": {"Line": [0, {"Before": 0}]}}
                ]
                mr = ET.fromstring(mut["timeline_panel"])
                for el in mr.iter():
                    if el.get("data-rv-id") == rid:
                        el.attrib.pop("data-tooltip-text", None)
                        el.set("pointer-events", "none")
                mut["timeline_panel"] = ET.tostring(mr, encoding="unicode")
                imm, ins, _ = extract_page_marks(prog, mut)
                # Verify our verifier flags `rid` as fault_same_body!
                detected = any(f["mark"] == rid for f in imm)
                if not detected:
                    for im in ins:
                        if im["mark"] != rid:
                            continue
                        for _, ibname, ia, ib in im["ranges"]:
                            for r in range(ia + 1, ib + 1):
                                res = cache.get((sha, r))
                                if res and res[0] and ibname in [_resolve_mir_body(s, set(body_names.values())) for s in res[2]]:
                                    detected = True
                tried[fk] += 1
                if detected:
                    caught[fk] += 1
                continue

            target_kind = {
                "clear_line": "line",
                "clear_branch_line": "branch_line",
                "clear_bracket": "bracket",
                "clear_dot": "dot",
                "clear_arrow": "arrow",
                "clear_call": "call",
                "clear_fn": "fn",
                "strip_svg_tooltip_keep_claim": "dot",
                "clear_claim_keep_svg_tooltip": "line",
            }[fk]
            cands = [m for m in by_kind[target_kind] if m not in base_marks]
            if not cands:
                continue
            mid = cands[0]
            mut = copy.deepcopy(page)
            mr = ET.fromstring(mut["timeline_panel"])
            if fk.startswith("clear_") and fk != "clear_claim_keep_svg_tooltip":
                mut["claims"][mid] = []
                for el in mr.iter():
                    if el.get("data-rv-id") == mid:
                        el.attrib.pop("data-tooltip-text", None)
                        el.set("pointer-events", "none")
                mut["timeline_panel"] = ET.tostring(mr, encoding="unicode")
            elif fk == "strip_svg_tooltip_keep_claim":
                for el in mr.iter():
                    if el.get("data-rv-id") == mid:
                        el.attrib.pop("data-tooltip-text", None)
                mut["timeline_panel"] = ET.tostring(mr, encoding="unicode")
            elif fk == "clear_claim_keep_svg_tooltip":
                mut["claims"][mid] = []
            after_imm, _, _ = extract_page_marks(prog, mut)
            tried[fk] += 1
            if any(f["mark"] == mid for f in after_imm):
                caught[fk] += 1

    return {
        "total_tried": sum(tried.values()),
        "total_caught": sum(caught.values()),
        "by_kind": {k: [caught[k], tried[k]] for k in fault_kinds},
    }


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("target", nargs="?", type=Path, default=DEFAULT_BASE)
    ap.add_argument("--out", type=Path, default=None)
    ap.add_argument("--jsonl", type=Path, default=None)
    ap.add_argument("--cache", type=Path, default=DEFAULT_CACHE)
    ap.add_argument("--planted", action="store_true")
    ap.add_argument("--jobs", type=int, default=int(os.environ.get("STEVEDORE_THREADS", min(12, os.cpu_count() or 8))))
    args = ap.parse_args()

    repo_root = Path(__file__).resolve().parents[2]
    rustc = rustc_bin(repo_root)
    cache = load_cache(args.cache)
    t0 = time.time()

    if (args.target / "main").is_dir() and (args.target / "rare").is_dir():
        suites = [(s, args.target / s) for s in ("main", "rare", "combinations") if (args.target / s).is_dir()]
    else:
        suites = [(args.target.name, args.target)]

    summary = {}
    all_faults = []
    for sname, sdir in suites:
        res = evaluate_suite(sdir, repo_root, rustc, cache, args.cache, args.jobs)
        all_faults.extend(res.pop("faults"))
        summary[sname] = res
        fc, pc = res["faults_total"]
        ic, ipc = res["inside_total"]
        hfc, hpc = res["header_silent_total"]
        print(f"\n=== Property A [{sname}] ({res['pages']} pages) ===")
        print(f"  Stretch::Inside total: {ic}/{ipc}  verdicts={res['inside_verdicts']}")
        print(f"  REAL FAULTS (illegal silent marks): {fc}/{pc}")
        for cause, (c, p) in res["by_cause"].items():
            print(f"    {c:6d}/{p:4d}  {cause:44s}  ex={res['samples'][cause]}")
        print(f"  Silent headers (separate): {hfc}/{hpc}  {res['header_by_cause']}")

    if args.planted:
        first_dir = suites[0][1]
        pdir = first_dir / "pages" if (first_dir / "pages").is_dir() else first_dir
        mdir = first_dir if (first_dir / "pages").is_dir() else first_dir.parent
        smap = json.loads((mdir / "sources.json").read_text()) if (mdir / "sources.json").exists() else {}
        pf = run_planted_faults(pdir, smap, repo_root, rustc, cache)
        summary["planted_faults"] = pf
        print(f"\n=== Property A Planted Faults: {pf['total_caught']}/{pf['total_tried']} caught ===")
        for k, (c, t) in pf["by_kind"].items():
            print(f"    {c:3d}/{t:3d}  {k}")
        assert pf["total_caught"] == pf["total_tried"], f"Missed planted faults: {pf}"

    print(f"\nDone in {time.time() - t0:.1f}s")
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(json.dumps(summary, indent=2) + "\n")
    if args.jsonl:
        args.jsonl.parent.mkdir(parents=True, exist_ok=True)
        with args.jsonl.open("w") as fh:
            for item in all_faults:
                fh.write(json.dumps(item, separators=(",", ":")) + "\n")


if __name__ == "__main__":
    main()
