#!/usr/bin/env python3
"""
shrink.py - Property oracle & automatic delta-shrinking reducer for unseen
Rust programs tested against RustViz + reader_check.py + rustc.

Property checked for every compiling program:
  1. Newest rv-plugin-driver draws a page (no crash/panic/timeout, valid JSON & SVG).
  2. All 49 rules in reader_check.py stay silent (static, geometry, {T}, Copy, 1.3/1.4, 5.x).
  3. Reader prediction agrees with rustc at EVERY eligible gap for read, change, and move.

Shrinking reduces any failing program (removing items, statements, arms, wrappers,
unused vars/params, simplifying expressions) to the smallest program that still
compiles under rustc and still reproduces the exact same fault cause.
Never executes any generated program.
"""

import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
import time
import xml.etree.ElementTree as ET
from collections import Counter, defaultdict
from pathlib import Path
from typing import Dict, List, Optional, Set, Tuple

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))
import reader_check as rc

DEFAULT_DRIVER = "/home/cyrus/.local/share/stevedore/worktrees-20261222/j7307-g1/target/debug/rv-plugin-driver"


def _find_toolchain() -> Path:
    base = Path(os.environ.get("RUSTUP_HOME", Path.home() / ".rustup")) / "toolchains"
    for p in sorted(base.iterdir()):
        if p.name.startswith("nightly-2026-05-01"):
            return p
    raise RuntimeError(f"Pinned nightly-2026-05-01 toolchain not found in {base}")


TOOLCHAIN = _find_toolchain()


def _driver_env(work_dir: Path, driver_path: str) -> dict:
    return dict(
        os.environ,
        RV3_STRICT="1",
        RV3_TOOLTIP_V2="1",
        CARGO_PRIMARY_PACKAGE="1",
        PLUGIN_ARGS=json.dumps({"write_to_cwd": False, "file": None}),
        RUSTC_PLUGIN_ALL_TARGETS="",
        CARGO_CRATE_NAME="user_code",
        CARGO_MANIFEST_DIR=str(work_dir),
        CARGO_PKG_NAME="user-code",
        RUSTUP_TOOLCHAIN="nightly-2026-05-01",
        LD_LIBRARY_PATH=f"{TOOLCHAIN}/lib",
        PATH=f"{Path(driver_path).parent}:{TOOLCHAIN}/bin:" + os.environ.get("PATH", ""),
    )


def plain_rustc_compiles(src: str, td: str, edition: str = "2024") -> Tuple[bool, str]:
    p = os.path.join(td, "plain.rs")
    with open(p, "w", encoding="utf-8") as fp:
        fp.write(src)
    try:
        r = subprocess.run(
            [
                f"{TOOLCHAIN}/bin/rustc", f"--edition={edition}", "--crate-type=lib",
                "--emit=metadata", "--cap-lints=allow", "-o", os.path.join(td, "plain.rmeta"), p,
            ],
            capture_output=True, text=True, timeout=20,
        )
    except subprocess.TimeoutExpired:
        return False, "timeout"
    if r.returncode == 0:
        return True, ""
    err = next((l for l in r.stderr.splitlines() if l.startswith("error")), r.stderr[:160])
    return False, err


def render_page(src: str, td: str, driver: str = DEFAULT_DRIVER, edition: str = "2024", timeout: int = 25) -> dict:
    """Invoke newest rv-plugin-driver into private temp dir td. Never writes to j7307-g1."""
    d = Path(td) / "rv"
    (d / "src").mkdir(parents=True, exist_ok=True)
    (d / "src" / "lib.rs").write_text(src, encoding="utf-8")
    cmd = [
        driver, f"{TOOLCHAIN}/bin/rustc", "--crate-name", "user_code", f"--edition={edition}",
        "src/lib.rs", "--crate-type", "lib", "--emit=metadata",
        "-o", str(d / "lib.rmeta"), "--sysroot", str(TOOLCHAIN), "--cap-lints", "allow",
    ]
    t0 = time.time()
    try:
        r = subprocess.run(cmd, cwd=d, env=_driver_env(d, driver), capture_output=True, text=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        return {"status": "timeout", "elapsed": time.time() - t0, "stderr": "timeout"}
    dt = time.time() - t0

    if "internal error" in r.stderr or "panicked at" in r.stderr:
        line = next((l for l in r.stderr.splitlines() if "panicked at" in l or "internal error" in l), r.stderr[:160])
        return {"status": "panic", "elapsed": dt, "stderr": line[:200], "full_stderr": r.stderr[:1000]}

    if r.returncode != 0:
        return {"status": "compile_err", "elapsed": dt, "stderr": r.stderr[:400]}

    try:
        obj = json.loads(r.stdout)
        tp = obj.get("timeline_panel", "")
        cp = obj.get("code_panel", "")
        if not tp or not cp:
            return {"status": "invalid_svg", "elapsed": dt, "stderr": "missing timeline_panel or code_panel"}
        ET.fromstring(tp)
        ET.fromstring(cp)
    except Exception as e:
        return {"status": "invalid_svg", "elapsed": dt, "stderr": f"JSON/SVG parse error: {e}"}

    return {"status": "ok", "elapsed": dt, "timeline_panel": tp, "code_panel": cp}


# ---------------------------------------------------------------------------
# Fast exhaustive gap prediction (batches safe allow probes, checks EVERY gap!)
# ---------------------------------------------------------------------------

def _run_rustc_lib_json(code: str, edition: str, td: str, tag: str) -> Tuple[int, List[tuple]]:
    p = os.path.join(td, f"{tag}.rs")
    with open(p, "w", encoding="utf-8") as fp:
        fp.write(code)
    cmd = [
        f"{TOOLCHAIN}/bin/rustc", f"--edition={edition}", "--crate-type=lib",
        "--emit=metadata", "--error-format=json", "--cap-lints=allow",
        "-o", os.path.join(td, f"{tag}.rmeta"), p,
    ]
    try:
        r = subprocess.run(cmd, capture_output=True, text=True, timeout=20)
    except subprocess.TimeoutExpired:
        return -1, []
    errs = []
    for raw in r.stderr.splitlines():
        try:
            obj = json.loads(raw)
        except Exception:
            continue
        if obj.get("level") != "error":
            continue
        code_s = (obj.get("code") or {}).get("code", "")
        msg = obj.get("message", "")
        spans = []
        for sp in obj.get("spans", []):
            if sp.get("file_name") == p:
                spans.append((sp.get("line_start"), sp.get("is_primary", False), sp.get("label") or ""))
        errs.append((code_s, msg, spans))
    return r.returncode, errs


def extract_all_gap_probes(pg: rc.Page, src_lines: List[str]) -> List[tuple]:
    closure_ranges = [(m.line, m.line_end) for m in pg.marks if m.kind == "closure_frame" and m.line and m.line_end]
    line_kinds = rc.classify_lines(src_lines, closure_ranges)
    label_counts = Counter((m.body, rc.strip_sub(m.label)) for m in pg.marks if m.kind == "header")
    segs_by_var_end: Dict[Tuple[str, int], List[rc.Mark]] = defaultdict(list)
    active_at: Dict[Tuple[str, int], int] = defaultdict(int)
    for m in pg.marks:
        if m.kind in ("line", "branch_line") and not m.pointer_none and m.line is not None and m.line_end is not None:
            if not m.sentences or any(s.wid == "6.1" for s in m.sentences):
                continue
            segs_by_var_end[(m.var, m.line_end)].append(m)
            for l in range(m.line, m.line_end):
                active_at[(m.var, l)] += 1

    probes = []
    for (var, ln), segs in segs_by_var_end.items():
        if len(segs) != 1 or active_at[(var, ln - 1)] != 1:
            continue
        seg = segs[0]
        lbl = seg.label
        if not re.match(r"^[a-z_][a-zA-Z0-9_]*$", lbl) or lbl in ("self", "_"):
            continue
        if label_counts[(seg.body, rc.strip_sub(lbl))] != 1:
            continue
        if not rc.looks_like_stmt_gap(src_lines, ln):
            continue
        hdr = pg.headers_by_var.get(var)
        if not hdr or len(seg.sentences) != 1:
            continue
        hwids = {s.wid for s in hdr.sentences}
        is_not_copy = "23.1" in hwids
        is_not_mut = "16.1" in hwids
        closure_no_move = any(s.wid == "16.4" and s.fields.get("r") == "the closure" for s in hdr.sentences)
        is_ref_hdr = ("16.3" in hwids) or ("23.3" in hwids) or any(
            s.wid == "16.4" and s.fields.get("r") != "the closure" for s in hdr.sentences
        )
        wid = seg.sentences[0].wid
        pk = line_kinds.get(ln, "straight")

        if wid in ("1.1", "1.2", "1.4"):
            bucket = "alive"
            preds = [("read", True), ("change", not is_not_mut)]
            if is_not_copy and not is_ref_hdr:
                preds.append(("move", not closure_no_move))
        elif wid in ("2.1", "2.2"):
            bucket = "uninit"
            preds = [("read", False), ("change", False)]
            if is_not_copy and not is_ref_hdr:
                preds.append(("move", False))
        elif wid in ("3.1", "3.2", "3.3", "3.4", "4.1", "4.2"):
            bucket = "moved"
            preds = [("read", False), ("change", False)]
            if is_not_copy and not is_ref_hdr:
                preds.append(("move", False))
        elif wid in ("5.1", "5.3", "5.5", "5.7"):
            bucket = "lent_mut"
            preds = [("read", False), ("change", False)]
            if is_not_copy and not is_ref_hdr:
                preds.append(("move", False))
        elif wid in ("5.2", "5.4", "5.6", "5.8"):
            bucket = "lent_imm"
            preds = [("read", True), ("change", False)]
            if is_not_copy and not is_ref_hdr:
                preds.append(("move", False))
        else:
            continue

        for op, expect_allow in preds:
            probes.append((pk, bucket, ln, var, lbl, seg.rv_id, seg.tooltip, hdr.tooltip, is_ref_hdr, op, expect_allow))
    return probes


def check_all_gaps_rustc(
    prog: str,
    pg: rc.Page,
    src_lines: List[str],
    td: str,
    edition: str = "2024",
    only_op: Optional[str] = None,
    only_ref_not_mut: bool = False,
) -> Tuple[dict, List[dict]]:
    """Verify reader prediction against rustc at EVERY eligible gap for read, change, and move."""
    probes = extract_all_gap_probes(pg, src_lines)
    if only_op:
        probes = [p for p in probes if p[9] == only_op]
    if only_ref_not_mut:
        probes = [p for p in probes if p[8] and p[9] == "change" and p[10]]
    stats = {"tested": Counter(), "disagree": Counter(), "ref_disagree": Counter(), "skipped": 0, "capture_altering": 0}
    if not probes:
        return stats, []
    findings: List[dict] = []

    # 1. Whole-file baseline for all candidate lines at once
    cand_lns = sorted({p[2] for p in probes})
    mod_all = []
    for i, txt in enumerate(src_lines, 1):
        if i in cand_lns:
            mod_all.append("let _ = ();")
        mod_all.append(txt)
    rc_all, _ = _run_rustc_lib_json("\n".join(mod_all), edition, td, "gball")
    base_ok: Dict[int, bool] = {ln: True for ln in cand_lns} if rc_all == 0 else {}

    def is_base_ok(ln: int) -> bool:
        if ln not in base_ok:
            m = src_lines[:ln - 1] + ["let _ = ();"] + src_lines[ln - 1:]
            r0, _ = _run_rustc_lib_json("\n".join(m), edition, td, f"gb_{ln}")
            base_ok[ln] = (r0 == 0)
        return base_ok[ln]

    valid_probes = []
    for p in probes:
        if is_base_ok(p[2]):
            valid_probes.append(p)
        else:
            stats["skipped"] += 1

    # 2a. Fast sound batching for ALL expect_allow==True `read` probes (temporary `&x` dies at `;`)
    batched_ids: Set[int] = set()
    read_allow = [(i, p) for i, p in enumerate(valid_probes) if p[10] and p[9] == "read"]
    if read_allow:
        by_ln: Dict[int, List[str]] = defaultdict(list)
        for _, p in read_allow:
            by_ln[p[2]].append(f"let _ = core::hint::black_box(&{p[4]});")
        mod_r = []
        for idx_l, txt in enumerate(src_lines, 1):
            if idx_l in by_ln:
                mod_r.append(" ".join(by_ln[idx_l]))
            mod_r.append(txt)
        rc_r, _ = _run_rustc_lib_json("\n".join(mod_r), edition, td, "gread_batch")
        if rc_r == 0:
            for i, p in read_allow:
                batched_ids.add(i)
                stats["tested"][(p[0], p[9], p[1])] += 1

    # 2b. Fast sound batching for non-ref, non-closure expect_allow==True `change` probes (`&mut x` dies at `;`)
    chg_ok_vln: Set[Tuple[str, int]] = set()
    chg_allow = [
        (i, p) for i, p in enumerate(valid_probes)
        if p[10] and p[9] == "change" and not p[8] and p[0] != "closure"
    ]
    if chg_allow:
        by_ln2: Dict[int, List[str]] = defaultdict(list)
        for _, p in chg_allow:
            by_ln2[p[2]].append(f"let _ = core::hint::black_box(&mut {p[4]});")
        mod_c = []
        for idx_l, txt in enumerate(src_lines, 1):
            if idx_l in by_ln2:
                mod_c.append(" ".join(by_ln2[idx_l]))
            mod_c.append(txt)
        rc_c, _ = _run_rustc_lib_json("\n".join(mod_c), edition, td, "gchg_batch")
        if rc_c == 0:
            for i, p in chg_allow:
                batched_ids.add(i)
                chg_ok_vln.add((p[4], p[2]))
                stats["tested"][(p[0], p[9], p[1])] += 1

    # 2c. Sound batching for expect_allow==True `move` probes where `&mut lbl` ALREADY succeeded at `ln`!
    # Since `&mut lbl` succeeded at `ln`, `lbl` cannot be uninit, moved, or borrowed (no E0381/E0382/E0505).
    # `if false { core::mem::drop(lbl); loop {} }` still catches E0507 without affecting downstream lines.
    mv_allow = [
        (i, p) for i, p in enumerate(valid_probes)
        if i not in batched_ids and p[10] and p[9] == "move" and (p[4], p[2]) in chg_ok_vln
    ]
    if mv_allow:
        by_ln3: Dict[int, List[str]] = defaultdict(list)
        for _, p in mv_allow:
            by_ln3[p[2]].append(f"if false {{ core::mem::drop({p[4]}); loop {{}} }}")
        mod_m = []
        for idx_l, txt in enumerate(src_lines, 1):
            if idx_l in by_ln3:
                mod_m.append(" ".join(by_ln3[idx_l]))
            mod_m.append(txt)
        rc_m, _ = _run_rustc_lib_json("\n".join(mod_m), edition, td, "gmv_batch")
        if rc_m == 0:
            for i, p in mv_allow:
                batched_ids.add(i)
                stats["tested"][(p[0], p[9], p[1])] += 1

    # 2d. Sound per-round batching for expect_allow==False read/change probes (at most 1 probe per (var, line) per round;
    # any probe whose line did NOT receive a primary borrowck error falls back to individual compile!)
    disallow_rc = [
        (i, p) for i, p in enumerate(valid_probes)
        if i not in batched_ids and (not p[10]) and p[9] in ("read", "change")
    ]
    if disallow_rc:
        # Pack into rounds with distinct variable names AND distinct lines per round
        rounds: List[List[Tuple[int, tuple]]] = []
        rem = list(disallow_rc)
        while rem:
            rd, used_v, used_l, nxt = [], set(), set(), []
            for item in rem:
                _, p = item
                if p[4] not in used_v and p[2] not in used_l:
                    rd.append(item)
                    used_v.add(p[4])
                    used_l.add(p[2])
                else:
                    nxt.append(item)
            rounds.append(rd)
            rem = nxt
        for r_idx, rd in enumerate(rounds):
            if len(rd) < 2:
                continue
            by_ln_d = {
                p[2]: (f"let _ = core::hint::black_box(&{p[4]});" if p[9] == "read" else f"let _ = core::hint::black_box(&mut {p[4]});")
                for _, p in rd
            }
            # Track shifted line numbers as we insert 1 line before each target line
            mod_d = []
            shifted_ln: Dict[int, int] = {}
            cur_out = 0
            for idx_l, txt in enumerate(src_lines, 1):
                if idx_l in by_ln_d:
                    cur_out += 1
                    shifted_ln[idx_l] = cur_out
                    mod_d.append(by_ln_d[idx_l])
                cur_out += 1
                mod_d.append(txt)
            rc_d, errs_d = _run_rustc_lib_json("\n".join(mod_d), edition, td, f"gdis_{r_idx}")
            if rc_d > 0:
                bck_lines = {
                    l for c, _, sp in errs_d if c in rc.BORROWCK_CODES
                    for l, ip, _ in sp if ip and l is not None
                }
                for i, p in rd:
                    if shifted_ln[p[2]] in bck_lines:
                        batched_ids.add(i)
                        stats["tested"][(p[0], p[9], p[1])] += 1

    # 2e. Sound per-round batching for `is_ref_hdr and op == "change" and expect_allow == True`
    # (distinct variable & line per round; confirms E0596 or rc==0 in batches, falls back if ambiguous)
    ref_chg = [
        (i, p) for i, p in enumerate(valid_probes)
        if i not in batched_ids and p[8] and p[9] == "change" and p[10]
    ]
    if ref_chg:
        rounds_r: List[List[Tuple[int, tuple]]] = []
        rem = list(ref_chg)
        while rem:
            rd, used_v, used_l, nxt = [], set(), set(), []
            for item in rem:
                _, p = item
                if p[4] not in used_v and p[2] not in used_l:
                    rd.append(item)
                    used_v.add(p[4])
                    used_l.add(p[2])
                else:
                    nxt.append(item)
            rounds_r.append(rd)
            rem = nxt
        for r_idx, rd in enumerate(rounds_r):
            if len(rd) < 2:
                continue
            by_ln_r = {p[2]: f"let _ = core::hint::black_box(&mut {p[4]});" for _, p in rd}
            mod_r2, shifted_r, cur_out = [], {}, 0
            for idx_l, txt in enumerate(src_lines, 1):
                if idx_l in by_ln_r:
                    cur_out += 1
                    shifted_r[idx_l] = cur_out
                    mod_r2.append(by_ln_r[idx_l])
                cur_out += 1
                mod_r2.append(txt)
            rc_r2, errs_r2 = _run_rustc_lib_json("\n".join(mod_r2), edition, td, f"gref_{r_idx}")
            if rc_r2 == 0:
                for i, p in rd:
                    batched_ids.add(i)
                    stats["tested"][(p[0], p[9], p[1])] += 1
            elif rc_r2 > 0:
                errs_by_sl: Dict[int, List[Tuple[str, str]]] = defaultdict(list)
                for c, m, sp in errs_r2:
                    for l, ip, _ in sp:
                        if ip and l is not None:
                            errs_by_sl[l].append((c, m))
                for i, p in rd:
                    sl = shifted_r[p[2]]
                    es = errs_by_sl.get(sl, [])
                    if es and all(c == "E0596" for c, _ in es):
                        pk, bucket, ln, var, lbl, rv_id, seg_tt, hdr_tt, is_ref_hdr, op, expect_allow = p
                        batched_ids.add(i)
                        stat_key = (pk, op, bucket)
                        stats["tested"][stat_key] += 1
                        stats["ref_disagree"][stat_key] += 1
                        why = (
                            f"[{pk}] Header omits '{lbl} isn't mut, so you can't change it.' on reference '{lbl}' ('{hdr_tt}'), "
                            f"so a reader predicts '&mut {lbl}' is allowed before L{ln}, but rustc rejects it ({es[0][0]}: {es[0][1]})."
                        )
                        findings.append(rc.finding(prog, ln, rv_id, seg_tt, "predict_rustc_ref_not_mut", why))

    # 2f. Sound per-round batching for remaining `move` probes on non-holder owned vars (1.1/3.x/5.x, distinct var & line).
    # Plain non-holder owned vars cannot hold borrows of other vars, so dropping distinct vars in one compile
    # cannot affect each other's borrowck status; any line with an unexpected/ambiguous result falls back individually!
    mv_rem = [
        (i, p) for i, p in enumerate(valid_probes)
        if i not in batched_ids and p[9] == "move" and (not p[8]) and ("that borrows" not in p[6])
    ]
    if mv_rem:
        rounds_m: List[List[Tuple[int, tuple]]] = []
        rem = list(mv_rem)
        while rem:
            rd, used_v, used_l, nxt = [], set(), set(), []
            for item in rem:
                _, p = item
                if p[4] not in used_v and p[2] not in used_l:
                    rd.append(item)
                    used_v.add(p[4])
                    used_l.add(p[2])
                else:
                    nxt.append(item)
            rounds_m.append(rd)
            rem = nxt
        for r_idx, rd in enumerate(rounds_m):
            if len(rd) < 2:
                continue
            by_ln_m = {p[2]: f"core::mem::drop({p[4]});" for _, p in rd}
            mod_m2, shifted_m, cur_out = [], {}, 0
            for idx_l, txt in enumerate(src_lines, 1):
                if idx_l in by_ln_m:
                    cur_out += 1
                    shifted_m[idx_l] = cur_out
                    mod_m2.append(by_ln_m[idx_l])
                cur_out += 1
                mod_m2.append(txt)
            rc_m2, errs_m2 = _run_rustc_lib_json("\n".join(mod_m2), edition, td, f"gmv2_{r_idx}")
            if rc_m2 < 0:
                continue
            bck_lines = {
                l for c, _, sp in errs_m2 if c in rc.BORROWCK_CODES
                for l, ip, _ in sp if ip and l is not None
            }
            any_err_lines = {
                l for _, _, sp in errs_m2
                for l, ip, _ in sp if ip and l is not None
            }
            for i, p in rd:
                sl = shifted_m[p[2]]
                expect_allow = p[10]
                if expect_allow and (sl not in any_err_lines):
                    batched_ids.add(i)
                    stats["tested"][(p[0], p[9], p[1])] += 1
                elif (not expect_allow) and (sl in bck_lines):
                    batched_ids.add(i)
                    stats["tested"][(p[0], p[9], p[1])] += 1

    indiv_probes = [p for i, p in enumerate(valid_probes) if i not in batched_ids]

    for idx, (pk, bucket, ln, var, lbl, rv_id, seg_tt, hdr_tt, is_ref_hdr, op, expect_allow) in enumerate(indiv_probes):
        if op == "read":
            stmt = f"let _ = core::hint::black_box(&{lbl});"
        elif op == "change":
            stmt = f"let _ = core::hint::black_box(&mut {lbl});"
        else:
            stmt = f"core::mem::drop({lbl});"
        mod = src_lines[:ln - 1] + [stmt] + src_lines[ln - 1:]
        rc1, errs = _run_rustc_lib_json("\n".join(mod), edition, td, f"gp_{idx}")
        if rc1 < 0:
            stats["skipped"] += 1
            continue

        probe_errs = []
        has_loop_reentry = False
        for c, m, spans in errs:
            lr = any("previous iteration of loop" in lab for _, _, lab in spans)
            if c == "E0382" and lr and any(l == ln for l, _, _ in spans):
                has_loop_reentry = True
            if any(l == ln and ip for l, ip, _ in spans):
                probe_errs.append((c, m, lr))

        if op == "move" and has_loop_reentry and not any(
            c in rc.BORROWCK_CODES and not (c == "E0382" and lr) for c, _, lr in probe_errs
        ):
            stats["skipped"] += 1
            continue

        bck_errs = [(c, m) for c, m, _ in probe_errs if c in rc.BORROWCK_CODES]
        other_errs = [(c, m) for c, m, _ in probe_errs if c not in rc.BORROWCK_CODES]
        if other_errs and not bck_errs:
            stats["skipped"] += 1
            continue

        if op == "move" and not bck_errs and not expect_allow and any(c == "E0382" for c, _, _ in errs):
            mod2 = src_lines[:ln - 1] + [f"if false {{ core::mem::drop({lbl}); loop {{}} }}"] + src_lines[ln - 1:]
            rc2, errs2 = _run_rustc_lib_json("\n".join(mod2), edition, td, f"gp2_{idx}")
            if rc2 >= 0:
                bck_errs = [(c, m) for c, m, sp in errs2 if c in rc.BORROWCK_CODES and any(l == ln and ip for l, ip, _ in sp)]

        # Inside a closure/async block, if `rustc` rejected the file with a capture-related borrowck error
        # whose primary span is outside `ln`, rustc confirmed the restriction.
        if not bck_errs and not expect_allow and rc1 != 0 and ("by the closure" in seg_tt or "through the closure" in hdr_tt or pk == "closure"):
            cap_errs = [
                (c, m) for c, m, sp in errs
                if c in (rc.BORROWCK_CODES | {"E0373", "E0525"})
                and (any(l == ln for l, _, _ in sp) or f"`{lbl}`" in m)
            ]
            if cap_errs:
                bck_errs = cap_errs

        # Inside a closure or async block, a change (`&mut x`) or move (`drop(x)`) on an outer captured variable
        # that compiles cleanly alters how the closure/async block captures `x` (RFC 2229 capture inference) and is
        # therefore not a valid probe of the original capture's permission. Count it apart (`capture_altering`).
        if not bck_errs and not expect_allow and op in ("change", "move"):
            if "by the closure" in seg_tt or "through the closure" in hdr_tt:
                stats["capture_altering"] += 1
                continue

        stat_key = (pk, op, bucket)
        stats["tested"][stat_key] += 1
        actual_allow = (len(bck_errs) == 0)
        if actual_allow != expect_allow:
            if is_ref_hdr and op == "change" and expect_allow and not actual_allow and all(c == "E0596" for c, _ in bck_errs):
                rule = "predict_rustc_ref_not_mut"
                stats["ref_disagree"][stat_key] += 1
                why = (
                    f"[{pk}] Header omits '{lbl} isn't mut, so you can't change it.' on reference '{lbl}' ('{hdr_tt}'), "
                    f"so a reader predicts '&mut {lbl}' is allowed before L{ln}, but rustc rejects it ({bck_errs[0][0]}: {bck_errs[0][1]})."
                )
            else:
                rule = "predict_rustc_disagree"
                stats["disagree"][stat_key] += 1
                if expect_allow and not actual_allow:
                    why = (
                        f"[{pk}] From '{seg_tt}' (header: '{hdr_tt}'), a reader predicts '{op}' of '{lbl}' is allowed before L{ln}, "
                        f"but rustc rejects it ({bck_errs[0][0]}: {bck_errs[0][1]})."
                    )
                else:
                    why = (
                        f"[{pk}] From '{seg_tt}' (header: '{hdr_tt}'), a reader predicts '{op}' of '{lbl}' is forbidden before L{ln}, "
                        f"but rustc accepts it."
                    )
            findings.append(rc.finding(prog, ln, rv_id, seg_tt, rule, why))

    return stats, findings


# ---------------------------------------------------------------------------
# Cause classification (groups failures cleanly by root cause)
# ---------------------------------------------------------------------------

def cause_key(f: dict) -> str:
    rule = f["rule"]
    why = f.get("why", "")
    sent = f.get("sentence", "")

    if rule.startswith("render_"):
        if rule == "render_panic":
            m = re.search(r"panicked at ([^:]+:\d+)", why)
            return f"render_panic:{m.group(1)}" if m else f"render_panic:{why[:60]}"
        return rule

    if rule == "predict_rustc_disagree":
        mpk = re.match(r"\[(\w+)\]", why)
        pk = mpk.group(1) if mpk else "?"
        mop = re.search(r"predicts '(\w+)' of", why)
        op = mop.group(1) if mop else "?"
        mc = re.search(r"\((E\d+):", why)
        code = mc.group(1) if mc else "ACCEPTED"
        return f"predict_rustc_disagree:{pk}:{op}:{code}"

    if rule == "predict_rustc_ref_not_mut":
        return "predict_rustc_ref_not_mut"

    if rule == "source_compiler_method_name":
        m = re.search(r"function '([^']+)'", why)
        return f"source_compiler_method_name:{m.group(1)}" if m else rule

    if rule == "agree_line_style":
        if "owns a" in sent or "owns an" in sent:
            return "agree_line_style:1.1_owns_dashed"
        if "that borrows" in sent:
            return "agree_line_style:1.4_holder_dashed"
        if "reference to" in sent:
            return "agree_line_style:1.3_ref_dashed"
        if "holds a" in sent or "holds an" in sent:
            return "agree_line_style:1.2_holds_dashed"
        return "agree_line_style:other"

    if rule == "agree_drop_triangle":
        if "no triangle" in why or "drop_shape=none" in why or "no drop triangle" in why:
            if "old value" in sent:
                return "agree_drop_triangle:missing_on_overwrite_15.5_15.6"
            if "If it does" in sent:
                return "agree_drop_triangle:missing_on_maybe_scope_15.2"
            return "agree_drop_triangle:missing_on_drop"
        if "filled" in why:
            return "agree_drop_triangle:filled_on_conditional"
        if "hollow" in why:
            return "agree_drop_triangle:hollow_on_certain"
        return "agree_drop_triangle:other"

    if rule == "type_unreadable_name":
        if "/home/" in sent or "/tmp/" in sent:
            return "type_unreadable_name:abs_path_in_closure"
        return "type_unreadable_name:raw_closure_span"

    if rule == "story_until_no_end":
        if "may be borrowed" in sent:
            return "story_until_no_end:may_borrow"
        if "borrowed mutably" in sent:
            return "story_until_no_end:mut_borrow"
        return "story_until_no_end:imm_borrow"

    if rule == "hover_duplicate_sentence":
        if "ends here" in why:
            return "hover_duplicate_sentence:borrow_end"
        if "borrows" in why or "reborrows" in why:
            return "hover_duplicate_sentence:borrow_made"
        return "hover_duplicate_sentence:other"

    if rule == "type_rustc_mismatch":
        if "&mut" in why:
            return "type_rustc_mismatch:capture_ref_shown_owned"
        return "type_rustc_mismatch:other"

    if rule in ("ref_target_rustc_mismatch", "borrow_holder_rustc_mismatch"):
        if "does not mention" in why or "does not name" in why:
            return f"{rule}:wrong_holder_or_swap"
        return f"{rule}:borrow_not_live"

    return rule


# ---------------------------------------------------------------------------
# Full property evaluation for one generated program
# ---------------------------------------------------------------------------

def check_program_property(
    prog_id: str,
    src: str,
    driver: str = DEFAULT_DRIVER,
    edition: str = "2024",
    run_types: bool = True,
    run_borrows: bool = True,
    run_gaps: bool = True,
    only_op: Optional[str] = None,
    only_ref_not_mut: bool = False,
) -> dict:
    """Evaluate all Round 3 properties on one Rust source string."""
    with tempfile.TemporaryDirectory() as td:
        rr = render_page(src, td, driver=driver, edition=edition)
        if rr["status"] == "compile_err":
            # Confirm whether plain rustc compiles it (if yes, renderer failed!)
            ok_plain, plain_err = plain_rustc_compiles(src, td, edition=edition)
            if not ok_plain:
                return {"compiled": False, "compile_err": plain_err, "findings": [], "wordings": [], "pairs": [], "gap_stats": None}
            fnd = rc.finding(prog_id, None, "render", "", "render_failed", f"plain rustc compiles, but rv-plugin-driver exited non-zero: {rr['stderr']}")
            return {"compiled": True, "findings": [fnd], "wordings": [], "pairs": [], "gap_stats": None}

        if rr["status"] in ("panic", "timeout", "invalid_svg"):
            ok_plain, _ = plain_rustc_compiles(src, td, edition=edition)
            if not ok_plain and rr["status"] != "panic":
                return {"compiled": False, "compile_err": rr["stderr"], "findings": [], "wordings": [], "pairs": [], "gap_stats": None}
            rule = f"render_{rr['status']}"
            fnd = rc.finding(prog_id, None, "render", "", rule, f"rv-plugin-driver {rr['status']}: {rr['stderr']}")
            return {"compiled": True, "findings": [fnd], "wordings": [], "pairs": [], "gap_stats": None}

        svg = rr["timeline_panel"]
        src_lines = src.splitlines()
        pg = rc.parse_page(prog_id, svg)
        pg.source_lines = src_lines

        # Collect 77-wording counts and neighbouring-sentence pairs (column transitions + same-dot adjacent pairs)
        wids = [s.wid for m in pg.marks for s in m.sentences]
        pairs: List[Tuple[str, str]] = []
        # 1. Adjacent sentences on the same mark
        for m in pg.marks:
            if len(m.sentences) >= 2:
                for i in range(len(m.sentences) - 1):
                    pairs.append((m.sentences[i].wid, m.sentences[i + 1].wid))
        # 2. Adjacent vertical state-segment transitions on each variable column
        by_var_segs: Dict[str, List[rc.Mark]] = defaultdict(list)
        for m in pg.marks:
            if m.kind in ("line", "branch_line") and not m.pointer_none and m.line is not None and m.sentences:
                by_var_segs[m.var].append(m)
        for segs in by_var_segs.values():
            segs.sort(key=lambda s: (s.line or 0, s.line_end or 0))
            for i in range(len(segs) - 1):
                if segs[i].line_end == segs[i + 1].line:
                    pairs.append((segs[i].sentences[0].wid, segs[i + 1].sentences[0].wid))

        findings = rc.check_page(pg)

        # Write temp .json + .rs for verify_types_and_copy_prog / verify_borrows_prog
        if run_types or run_borrows:
            jpath = os.path.join(td, f"{prog_id}.json")
            rspath = os.path.join(td, f"{prog_id}.rs")
            with open(jpath, "w", encoding="utf-8") as fp:
                json.dump({"timeline_panel": svg}, fp)
            with open(rspath, "w", encoding="utf-8") as fp:
                fp.write(src)
            if run_types:
                _, _, tf = rc.verify_types_and_copy_prog((jpath, rspath))
                findings.extend(tf)
            if run_borrows:
                _, _, bf = rc.verify_borrows_prog((jpath, rspath))
                findings.extend(bf)

        gap_stats = None
        if run_gaps:
            gap_stats, gf = check_all_gaps_rustc(
                prog_id, pg, src_lines, td, edition=edition,
                only_op=only_op, only_ref_not_mut=only_ref_not_mut,
            )
            findings.extend(gf)

        return {
            "compiled": True,
            "findings": findings,
            "wordings": wids,
            "pairs": pairs,
            "gap_stats": gap_stats,
        }


# ---------------------------------------------------------------------------
# Automatic Delta-Shrinking Reducer
# ---------------------------------------------------------------------------

def _split_top_level_items(src: str) -> List[Tuple[int, int]]:
    """Return (start_line_idx, end_line_idx_excl) spans of top-level items."""
    lines = src.splitlines()
    items = []
    i = 0
    n = len(lines)
    while i < n:
        if not lines[i].strip():
            i += 1
            continue
        start = i
        depth = 0
        saw_brace = False
        while i < n:
            code = rc.strip_comments_and_strings(lines[i])
            for ch in code:
                if ch == "{":
                    depth += 1
                    saw_brace = True
                elif ch == "}":
                    depth = max(0, depth - 1)
            i += 1
            if (saw_brace and depth == 0) or (not saw_brace and code.rstrip().endswith(";")):
                break
        items.append((start, i))
    return items


def _find_balanced_blocks(lines: List[str]) -> List[Tuple[int, int]]:
    """Return (start_idx, end_idx_excl) for indented multi-line `{ ... }` blocks inside functions."""
    blocks = []
    n = len(lines)
    for i in range(n):
        s = lines[i]
        if not s.startswith((" ", "\t")):
            continue
        code = rc.strip_comments_and_strings(s)
        if "{" not in code or code.count("{") <= code.count("}"):
            continue
        depth = 0
        for j in range(i, n):
            c2 = rc.strip_comments_and_strings(lines[j])
            depth += c2.count("{") - c2.count("}")
            if depth <= 0:
                if j > i:
                    blocks.append((i, j + 1))
                break
    return blocks


def shrink_program(
    src: str,
    target_cause: str,
    driver: str = DEFAULT_DRIVER,
    edition: str = "2024",
    max_evals: int = 160,
) -> Tuple[str, Optional[dict], int]:
    """Shrink `src` to the smallest compiling program that still triggers `target_cause`."""
    rule_prefix = target_cause.split(":")[0]
    need_types = rule_prefix in ("type_rustc_mismatch", "copy_rustc_mismatch")
    need_borrows = rule_prefix in ("ref_target_rustc_mismatch", "borrow_holder_rustc_mismatch")
    need_gaps = rule_prefix in ("predict_rustc_disagree", "predict_rustc_ref_not_mut")
    only_op = target_cause.split(":")[2] if rule_prefix == "predict_rustc_disagree" and len(target_cause.split(":")) >= 3 else None
    only_ref_nm = (rule_prefix == "predict_rustc_ref_not_mut")

    evals = 0
    best_src = src.strip() + "\n"
    best_finding: Optional[dict] = None
    seen: Set[str] = set()

    def test_cand(cand: str) -> Optional[dict]:
        nonlocal evals
        norm = "\n".join(l.rstrip() for l in cand.splitlines() if l.strip()) + "\n"
        if norm in seen or len(norm.splitlines()) < 3 or evals >= max_evals:
            return None
        seen.add(norm)
        evals += 1
        res = check_program_property(
            "shrink", norm, driver=driver, edition=edition,
            run_types=need_types, run_borrows=need_borrows, run_gaps=need_gaps,
            only_op=only_op, only_ref_not_mut=only_ref_nm,
        )
        if not res["compiled"]:
            return None
        for f in res["findings"]:
            if cause_key(f) == target_cause:
                return f
        return None

    best_finding = test_cand(best_src)
    if best_finding is None:
        return best_src, None, evals

    # Fixpoint loop of structural + ddmin + expression simplifications
    for _round in range(6):
        improved = False

        # Pass 1: Remove whole top-level items (unused structs, enums, helpers)
        lines = best_src.splitlines()
        items = _split_top_level_items(best_src)
        if len(items) > 1:
            for a, b in reversed(items):
                cand = "\n".join(lines[:a] + lines[b:])
                f = test_cand(cand)
                if f is not None:
                    best_src = "\n".join(l.rstrip() for l in cand.splitlines() if l.strip()) + "\n"
                    best_finding = f
                    lines = best_src.splitlines()
                    improved = True
                    break
            if improved:
                continue

        # Pass 2: Delete or unwrap balanced inner blocks (if/else/loop/match/closure/block)
        lines = best_src.splitlines()
        blocks = _find_balanced_blocks(lines)
        for a, b in blocks:
            # 2a: Try deleting the whole block
            cand_del = "\n".join(lines[:a] + lines[b:])
            f = test_cand(cand_del)
            if f is not None:
                best_src = "\n".join(l.rstrip() for l in cand_del.splitlines() if l.strip()) + "\n"
                best_finding = f
                improved = True
                break
            # 2b: Try unwrapping block (keep inner lines only, dropping header & closing brace)
            if b - a >= 3:
                inner = [l[4:] if l.startswith("        ") else l for l in lines[a + 1 : b - 1]]
                cand_unw = "\n".join(lines[:a] + inner + lines[b:])
                f = test_cand(cand_unw)
                if f is not None:
                    best_src = "\n".join(l.rstrip() for l in cand_unw.splitlines() if l.strip()) + "\n"
                    best_finding = f
                    improved = True
                    break
        if improved:
            continue

        # Pass 3: ddmin over lines (chunks of size 4, 2, 1)
        lines = best_src.splitlines()
        for chunk in (4, 2, 1):
            i = 0
            while i < len(lines) and evals < max_evals:
                cand = "\n".join(lines[:i] + lines[i + chunk:])
                f = test_cand(cand)
                if f is not None:
                    best_src = "\n".join(l.rstrip() for l in cand.splitlines() if l.strip()) + "\n"
                    best_finding = f
                    lines = best_src.splitlines()
                    improved = True
                else:
                    i += chunk
        if improved:
            continue

        # Pass 4: Simplify syntax, types, params, and literals
        simplifications = [
            (r"^pub fn ", "fn "),
            (r"fn run\(flag: bool\)", "fn run()"),
            (r"fn run\(mut arg: String, flag: bool\)", "fn run(mut arg: String)"),
            (r'String::from\("[^"]*"\)', "String::new()"),
            (r"vec!\[[^\]]+,[^\]]+\]", "vec![1]"),
            (r"\blet mut ([a-zA-Z0-9_]+)", r"let \1"),
        ]
        for pat, rep in simplifications:
            cand = re.sub(pat, rep, best_src, count=1, flags=re.M)
            if cand != best_src:
                f = test_cand(cand)
                if f is not None:
                    best_src = "\n".join(l.rstrip() for l in cand.splitlines() if l.strip()) + "\n"
                    best_finding = f
                    improved = True
                    break

        if not improved or evals >= max_evals:
            break

    return best_src, best_finding, evals


def main() -> None:
    ap = argparse.ArgumentParser(description="Shrink a failing Rust program while preserving its RustViz fault cause.")
    ap.add_argument("input_rs", help="Path to failing .rs file")
    ap.add_argument("--cause", default=None, help="Target cause_key (default: first finding on input_rs)")
    ap.add_argument("--driver", default=DEFAULT_DRIVER, help="Path to rv-plugin-driver")
    ap.add_argument("--max-evals", type=int, default=160)
    ap.add_argument("-o", "--output", default=None, help="Write shrunk .rs to file (default stdout)")
    args = ap.parse_args()

    src = Path(args.input_rs).read_text(encoding="utf-8")
    target = args.cause
    if not target:
        res = check_program_property("init", src, driver=args.driver)
        if not res["findings"]:
            sys.stderr.write("No failure found on input program.\n")
            sys.exit(1)
        target = cause_key(res["findings"][0])
        sys.stderr.write(f"Detected target cause: {target}\n")

    shrunk, fnd, n_evals = shrink_program(src, target, driver=args.driver, max_evals=args.max_evals)
    sys.stderr.write(
        f"Shrank {len(src.splitlines())} -> {len(shrunk.splitlines())} lines in {n_evals} evals; "
        f"cause={target}; finding={fnd['why'] if fnd else 'NONE'}\n"
    )
    if args.output:
        Path(args.output).write_text(shrunk, encoding="utf-8")
    else:
        sys.stdout.write(shrunk)


if __name__ == "__main__":
    main()
