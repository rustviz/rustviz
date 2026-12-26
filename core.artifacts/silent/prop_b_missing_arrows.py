#!/usr/bin/env python3
"""Property B: Every move, copy, or borrow of a named place (and value-producing call
before `?` or `Index::index` copy) that rustc's MIR has, and that isn't on the hide list,
has a dot and an arrow (or call sign for borrow-only calls) to where it goes.

Judged independently from:
  - `checks.rustc` (rustc's unmodified MIR events, blocks, loans, sites, vars)
  - `timeline_panel` SVG + `claims` + `checks.marks` (what is actually drawn)
  - `checks.witnesses.locations` (ONLY to map MIR `[bb, stmt]` to point index for matching
    drawn marks at the exact MIR site — never consulting plugin `routes` or `temporaries`
    to decide whether an arrow SHOULD exist!)

Causes counted:
  Part 1 — Named-place Move / Copy / Borrow operands in MIR (excluding Check, Unwind,
           guard_ref, skip, hidden bodies, and MIR pure reads into Operator/SwitchInt/
           Discriminant/Assert/ArithmeticCheck):
    - `vec_macro_projected_store`: operand moves/copies/borrows into a projected temporary
      store (e.g. `*_box = MaybeUninit::new([...])` inside `vec![...]`)
    - `repeat_array`: operand feeds `Rvalue::Repeat` (`[x; N]`, `[&s; 3]`)
    - `multi_binding_temp_ref`: borrow of named place into a temporary ref destructured into
      >=2 bindings (e.g. `let [first, .., last] = &mut names;`, `let Foo(a, b) = &x;`)
    - `single_binding_temp_ref`: borrow of named place into a temporary ref with 1 reader
      (e.g. `dbg!(&x)`, `match &x { ... }`, `let n = *&x`)
    - `ref_to_raw_or_deref_write`: borrow of named place consumed by `RawPtr`/`Cast`
      (`std::ptr::eq(a, &b)`) or written through (`*(&mut x) = ...`)
    - `pattern_deeper_component`: move/copy into aggregate temp then extracted deeper by
      pattern (e.g. `if let Some(Some(n)) = Some(e)`)
    - `destructured_temp_value`: move/copy into multi-reader temp value (`let (m, w) = match ... { Some(pr) => pr }`)
    - `temp_aggregate_no_column`: move/copy into anonymous temp aggregate with no named
      destination column (`match (a, b)`, `let _ = (x, y)`, `&[n, 2]`)
    - `indirect_write_target`: move/copy/borrow into indexed/indirect write target (`v[0] = x`, `v[0] = &u`)
    - `macro_internal_read_borrow`: shared borrow inside `assert_eq!`/`assert_ne!` (hide list `expansions.reads`)
    - `other_missing_arrow` / `missing_dot`: any other unexplained case!

  Part 2 — Value transfers through desugared/overloaded steps:
    - `call_before_try`: non-desugared call producing a non-unit value fed into `Try::branch` (`?`)
      whose `Continue` value reaches a named binding/call/return, with no arrow from the call
    - `index_copy_element`: `Index::index` on a named place returning `&T` whose dereference `*tmp`
      is copied to a named destination/call/return, with no copy arrow from the named place

Usage:
  python3 core.artifacts/silent/prop_b_missing_arrows.py <dir_or_suite_root> [--out FILE] [--planted] [--jobs 12]
"""
from __future__ import annotations

import argparse
import collections
import copy
import gzip
import json
import multiprocessing
import os
import time
import xml.etree.ElementTree as ET
from pathlib import Path

DEFAULT_BASE = Path("/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10349-g1/combined-v2")

PURE_READ_OPS = {"Operator", "SwitchInt", "Discriminant", "Assert", "ArithmeticCheck"}


def _is_named_place(b: dict, place: dict | None) -> bool:
    if not place:
        return False
    loc = place["local"]
    if loc == 0 or loc >= len(b["vars"]):
        return False
    v = b["vars"][loc]
    if v.get("guard_ref") or v.get("skip") or v.get("resume"):
        return False
    # Closure capture field on local 1
    if loc == 1 and v.get("captures") and place.get("projection"):
        return True
    # Static item deref
    if v.get("static") and place.get("projection") == ["deref"]:
        return True
    if not v.get("names"):
        return False
    vsrc = v.get("source") or {}
    if vsrc.get("lowering") or vsrc.get("macros"):
        return False
    intro = v.get("introducer")
    if intro and (intro.get("lowering") or intro.get("macros")):
        return False
    for n in v["names"]:
        nsrc = n.get("source") or {}
        if not nsrc.get("macros") and not nsrc.get("lowering"):
            return True
    return False


def _trace_local_pure_read(b: dict, start_loc: int, evs_by_local: dict, assign_at: dict, seen: set[int]) -> bool:
    """Pure MIR check: is temp `start_loc` ONLY read by Operator/SwitchInt/Assert/Discriminant?"""
    if start_loc == 0 or start_loc >= len(b["vars"]) or start_loc in seen:
        return False
    v = b["vars"][start_loc]
    if v.get("user") and not (v.get("source", {}).get("lowering") or v.get("source", {}).get("macros")):
        return False
    seen.add(start_loc)
    uses = [e for e in evs_by_local.get(start_loc, []) if e["k"] in ("Move", "Copy", "Borrow")]
    if not uses:
        return False
    for u in uses:
        op = u.get("op", "")
        if op in PURE_READ_OPS:
            continue
        if op in ("Use", "Cast", "CopyForDeref"):
            asn = assign_at.get(tuple(u["at"]))
            if asn and _trace_local_pure_read(b, asn["place"]["local"], evs_by_local, assign_at, seen):
                continue
        return False
    return True


def _build_drawn_index(page: dict) -> tuple[dict, set[tuple], dict]:
    """Read actually drawn SVG elements (timeline_panel) and join to checks.marks + locations."""
    checks = page.get("checks") or {}
    marks = checks.get("marks") or {}
    mlist = marks.get("list") or []
    id_to_mark = {mid: mlist[idx] for mid, idx in marks.get("elements") or []}
    loc_maps = {w["body"]: w.get("locations", []) for w in checks.get("witnesses") or []}

    # Collect drawn SVG ids from timeline_panel (so deleted SVG elements are detected!)
    svg_ids = set()
    svg_text = page.get("timeline_panel") or ""
    if svg_text:
        for el in ET.fromstring(svg_text).iter():
            rid = el.get("data-rv-id")
            if rid:
                svg_ids.add(rid)

    drawn_by_loc = collections.defaultdict(set)      # (body, (bb, stmt)) -> set of MarkKind
    drawn_dot_by_col = collections.defaultdict(set)  # (body, (bb, stmt)) -> set of source locals having a Dot
    drawn_arrow_lines = set()                         # (body, from_local, line) for copy/call arrows
    drawn_call_arrows = set()                         # (body, (bb, stmt)) for call result arrows

    for mid in svg_ids:
        mk = id_to_mark.get(mid)
        if not mk:
            continue
        k = mk["kind"]
        if isinstance(k, dict) or k not in ("Arrow", "Call", "Dot", "Function"):
            continue
        on = mk.get("on")
        on_locals = set()
        if isinstance(on, dict) and "Column" in on:
            on_locals = {pl["local"] for pl in on["Column"].get("places", [])}
        for bid, part in mk.get("reason", {}).get("parts", []):
            locs = loc_maps.get(bid, [])
            for c in part.get("causes", []):
                fact = c.get("fact")
                if isinstance(fact, dict) and "Access" in fact:
                    a2 = fact["Access"]["at"]
                    if a2 < len(locs):
                        drawn_by_loc[(bid, tuple(locs[a2]))].add(k)
                        if k == "Dot":
                            drawn_dot_by_col[(bid, tuple(locs[a2]))].update(on_locals)
                        if k == "Arrow":
                            drawn_call_arrows.add((bid, tuple(locs[a2])))
        if k == "Arrow":
            rows = mk.get("rows")
            if isinstance(on, dict) and "Column" in on and rows:
                col = on["Column"]
                for pl in col.get("places", []):
                    drawn_arrow_lines.add((col.get("body"), pl["local"], rows[0]))

    return drawn_by_loc, drawn_dot_by_col, drawn_call_arrows, drawn_arrow_lines


def check_page_data(prog: str, page: dict) -> list[dict]:
    checks = page.get("checks") or {}
    rustc = checks.get("rustc") or []
    if not rustc:
        return []

    drawn_by_loc, drawn_dot_by_col, drawn_call_arrows, drawn_arrow_lines = _build_drawn_index(page)
    findings = []

    for b in rustc:
        if b.get("hidden_owner") is not None:
            continue
        bid = b["body"]
        blocks = b["blocks"]
        vars_ = b["vars"]
        sites = b["sites"]
        loans_by_id = {l["loan"]: l for l in b.get("loans", [])}
        vec_lines = {
            sites.get(f"bb{vs['at'][0]}[{vs['at'][1]}]", {}).get("line")
            for vs in b.get("vec_storage", [])
        }

        assign_at = {}
        call_at = {}
        evs_by_local = collections.defaultdict(list)
        evs_at = collections.defaultdict(list)
        for ev in b["events"]:
            at = tuple(ev["at"])
            evs_at[at].append(ev)
            if ev["k"] == "Assignment":
                assign_at[at] = ev
            elif ev["k"] == "CallResult":
                call_at[at] = ev
            if ev["k"] in ("Move", "Copy", "Borrow", "Reservation") and ev.get("place"):
                evs_by_local[ev["place"]["local"]].append(ev)

        # ---- Part 1: Named-place Move / Copy / Borrow operands ----
        for ev in b["events"]:
            ek = ev["k"]
            if ek not in ("Move", "Copy", "Borrow", "Reservation"):
                continue
            at = tuple(ev["at"])
            bb = at[0]
            if bb >= len(blocks):
                continue
            blk = blocks[bb]
            if blk.get("cleanup") or not blk.get("real"):
                continue
            pl = ev.get("place")
            if not _is_named_place(b, pl):
                continue

            op = ev.get("op", "")
            # Exclude compiler checks & pure reads directly from MIR
            if op in PURE_READ_OPS:
                continue
            # Exclude Return place move (`_0 = ...; return`)
            if pl["local"] == 0:
                continue
            # Exclude RefForGuard borrows (`Hide::Check`)
            if ek in ("Borrow", "Reservation"):
                store = ev.get("store") or (loans_by_id[ev["loan"]]["store"] if ev.get("loan") in loans_by_id else None)
                if store and store["local"] < len(vars_) and vars_[store["local"]].get("guard_ref"):
                    continue

            # Exclude forwarded coroutine/async parameter unpacking (`_param = move/copy _1.field`)
            # where the parameter arrives from Caller onto `_param`'s dot directly.
            asn = assign_at.get(at)
            if (
                pl["local"] == 1
                and len(vars_) > 1
                and vars_[1].get("frame") is not None
                and asn
                and not asn["place"]["projection"]
                and vars_[asn["place"]["local"]].get("user")
            ):
                continue

            # Exclude pure Copy into a temp that is ONLY read by Operator/SwitchInt/Assert/Discriminant
            if ek == "Copy" and op in ("Use", "Cast", "CopyForDeref") and asn:
                dloc = asn["place"]["local"]
                if not asn["place"]["projection"] and _trace_local_pure_read(b, dloc, evs_by_local, assign_at, set()):
                    continue

            kinds = drawn_by_loc.get((bid, at), set())
            has_arrow = bool(kinds & {"Arrow", "Call"})
            has_dot = pl["local"] in drawn_dot_by_col.get((bid, at), set())
            if has_arrow and has_dot:
                continue

            sk = f"bb{at[0]}[{at[1]}]"
            site = sites.get(sk, {})
            line = site.get("line") or 0
            macros = [m[1] for m in site.get("macros", [])]
            lower = site.get("lowering", [])

            # Classify cause purely from MIR!
            cause = _classify_operand_cause(
                ek, op, at, pl, ev, asn, b, blocks, vars_, sites, loans_by_id,
                evs_by_local, assign_at, call_at, vec_lines, macros, lower, has_dot, has_arrow,
            )
            nm = vars_[pl["local"]]["names"][0]["name"] if vars_[pl["local"]].get("names") else f"_{pl['local']}"
            findings.append({
                "program": prog,
                "body": b["name"],
                "loc": sk,
                "line": line,
                "op_kind": ek,
                "var": nm,
                "has_dot": has_dot,
                "has_arrow": has_arrow,
                "cause": cause,
            })

        # ---- Part 2a: Non-desugared Call before `?` (`Try::branch`) ----
        for bi, blk in enumerate(blocks):
            if blk.get("cleanup") or not blk.get("real") or blk.get("diverges"):
                continue
            callee = blk.get("callee")
            if not callee or blk.get("lang"):
                continue
            at = tuple(blk["end"])
            cr = call_at.get(at)
            if not cr or cr.get("unit"):
                continue
            sk = f"bb{at[0]}[{at[1]}]"
            site = sites.get(sk, {})
            if site.get("macros") or site.get("lowering"):
                continue
            targets = blk.get("targets") or []
            if not targets:
                continue
            nxt_bb = targets[0][0]
            if nxt_bb >= len(blocks):
                continue
            if blocks[nxt_bb].get("lang") != "TryBranch":
                continue
            # Check that the call result temp feeds Try::branch and has NO result arrow
            if (bid, at) in drawn_call_arrows:
                continue
            # Check if the Try::branch result's Continue payload is non-unit and actually stored
            # (i.e. not `foo()?;` discarding a unit Continue payload)
            res_loc = cr["place"]["local"]
            try_end = tuple(blocks[nxt_bb]["end"])
            try_cr = call_at.get(try_end)
            if not try_cr:
                continue
            cf_ty = try_cr.get("type", "")
            # ControlFlow<R, ()> -> unit continue value, no value arrow expected
            if cf_ty.endswith(", ()>"):
                continue
            findings.append({
                "program": prog,
                "body": b["name"],
                "loc": sk,
                "line": site.get("line") or 0,
                "op_kind": "CallResult",
                "var": callee.split("::")[-1],
                "has_dot": "Dot" in drawn_by_loc.get((bid, at), set()),
                "has_arrow": False,
                "cause": "call_before_try",
            })

        # ---- Part 2b: Copy of element out of `Index::index` (`v[i]`) ----
        for bi, blk in enumerate(blocks):
            if blk.get("cleanup") or not blk.get("real") or blk.get("diverges"):
                continue
            callee = blk.get("callee") or ""
            if callee != "std::ops::Index::index" and callee != "core::ops::Index::index":
                continue
            at = tuple(blk["end"])
            cr = call_at.get(at)
            if not cr:
                continue
            ref_loc = cr["place"]["local"]
            # Find which named local was borrowed as arg 0 of Index::index
            index_line = sites.get(f"bb{at[0]}[{at[1]}]", {}).get("line") or 0
            # Look for `Copy(*ref_loc)` in successor block(s)
            copy_evs = [
                e for e in evs_by_local.get(ref_loc, [])
                if e["k"] == "Copy" and e["place"]["projection"] == ["deref"]
            ]
            if not copy_evs:
                continue
            # Exclude pure reads (`v[i] + 1`, `v[i] == 0`, etc.)
            for cev in copy_evs:
                cat = tuple(cev["at"])
                cop = cev.get("op", "")
                if cop in PURE_READ_OPS:
                    continue
                casn = assign_at.get(cat)
                if cop in ("Use", "Cast", "CopyForDeref") and casn:
                    dloc = casn["place"]["local"]
                    if not casn["place"]["projection"] and _trace_local_pure_read(b, dloc, evs_by_local, assign_at, set()):
                        continue
                # Find the named container borrowed for this Index::index call (on the same line/block)
                # Trace arg 0 (`Move`/`Copy` of `&Container` at `at`; ordinal 1 because func is ordinal 0)
                arg0 = next((e for e in evs_at[at] if e["k"] in ("Move", "Copy") and e.get("ordinal") == 1), None)
                container_loc = None
                if arg0:
                    tmp_ref = arg0["place"]["local"]
                    # Follow back through Borrow/Use to find named container
                    cur = tmp_ref
                    for _ in range(5):
                        src_b = next(
                            (l for l in b.get("loans", []) if l["store"]["local"] == cur),
                            None,
                        )
                        if src_b:
                            if _is_named_place(b, src_b["place"]):
                                container_loc = src_b["place"]["local"]
                                break
                            cur = src_b["place"]["local"]
                            continue
                        src_a = next(
                            (e for e in b["events"] if e["k"] == "Assignment" and e["place"]["local"] == cur and not e["place"]["projection"]),
                            None,
                        )
                        if src_a:
                            inp = next((e for e in evs_at[tuple(src_a["at"])] if e["k"] in ("Move", "Copy", "Borrow")), None)
                            if inp:
                                if _is_named_place(b, inp["place"]):
                                    container_loc = inp["place"]["local"]
                                    break
                                cur = inp["place"]["local"]
                                continue
                        break
                if container_loc is None:
                    continue
                # Check if there is a Copy arrow from container_loc at index_line (or at `cat`)
                ckinds = drawn_by_loc.get((bid, cat), set())
                has_copy_arrow = ("Arrow" in ckinds) or ((bid, container_loc, index_line) in drawn_arrow_lines)
                if not has_copy_arrow:
                    nm = vars_[container_loc]["names"][0]["name"] if vars_[container_loc].get("names") else f"_{container_loc}"
                    findings.append({
                        "program": prog,
                        "body": b["name"],
                        "loc": f"bb{cat[0]}[{cat[1]}]",
                        "line": index_line,
                        "op_kind": "IndexCopy",
                        "var": nm,
                        "has_dot": True,
                        "has_arrow": False,
                        "cause": "index_copy_element",
                    })

    return findings


def _classify_operand_cause(
    ek, op, at, pl, ev, asn, b, blocks, vars_, sites, loans_by_id,
    evs_by_local, assign_at, call_at, vec_lines, macros, lower, has_dot, has_arrow,
) -> str:
    sk = f"bb{at[0]}[{at[1]}]"
    line = sites.get(sk, {}).get("line") or 0

    if not has_dot and has_arrow:
        return f"arrow_without_dot:{ek}"

    # Macro-internal read borrows (`assert_eq!`, `assert_ne!`)
    if ek in ("Borrow", "Reservation") and macros and macros[-1] in ("assert_eq", "assert_ne", "debug_assert_eq", "debug_assert_ne"):
        return "macro_internal_read_borrow"

    # Await / desugared synthetic
    if lower:
        return f"desugared:{lower[0]}"

    # Repeat array `[x; N]` / `[&s; 3]`
    if op == "Repeat":
        return "repeat_array"

    # Trace forward one or two hops from `asn` to see why the route stopped
    if asn:
        dloc = asn["place"]["local"]
        dproj = asn["place"]["projection"]

        # Direct store into a projected temp (`*_box = ...` or `(*index_mut) = ...`)
        if dproj:
            if line in vec_lines:
                return "vec_macro_projected_store"
            if dproj[0] == "deref":
                return "indirect_write_target"

        # Follow single-hop temporary assignments (`_tmp = move x; *_box = ...` or `_tmp = &s; arr = [_tmp; 3]`)
        cur = dloc
        for _ in range(4):
            cur_uses = [e for e in evs_by_local.get(cur, []) if e["k"] in ("Move", "Copy", "Borrow", "Reservation") and tuple(e["at"]) != at]
            if not cur_uses:
                break
            if len(cur_uses) == 1:
                u = cur_uses[0]
                uop = u.get("op", "")
                uasn = assign_at.get(tuple(u["at"]))
                if uop == "Repeat":
                    return "repeat_array"
                if uasn and uasn["place"]["projection"]:
                    if line in vec_lines:
                        return "vec_macro_projected_store"
                    if uasn["place"]["projection"][0] == "deref":
                        return "indirect_write_target"
                if uasn and uasn["place"]["local"] != cur and not uasn["place"]["projection"]:
                    # Check if uasn is Aggregate inside vec_lines
                    if line in vec_lines and uasn.get("op") in ("Aggregate", "Use"):
                        # Check if next hop goes into projected Box store
                        cur = uasn["place"]["local"]
                        continue
                    cur = uasn["place"]["local"]
                    continue
            break

        if line in vec_lines:
            return "vec_macro_projected_store"

        # Borrow into a temporary reference: classify by how that temp ref is used!
        if ek in ("Borrow", "Reservation"):
            reuses = [e for e in evs_by_local.get(dloc, []) if e["k"] in ("Borrow", "Reservation", "Move", "Copy") and tuple(e["at"]) != at]
            if len(reuses) >= 2:
                return "multi_binding_temp_ref"
            if len(reuses) == 0:
                # Check if `*dloc` is assigned to (`*(&mut x) = ...`) or taken as RawPtr (`std::ptr::eq(a, &b)`)
                raw_or_write = any(
                    (e["k"] == "Assignment" and (
                        (e["place"]["local"] == dloc and e["place"]["projection"]) or
                        (e.get("input") and e["input"]["local"] == dloc)
                    ))
                    for e in b["events"]
                )
                return "ref_to_raw_or_deref_write" if raw_or_write else "zero_use_temp_ref"
            # len(reuses) == 1
            r0 = reuses[0]
            if r0["k"] in ("Borrow", "Reservation"):
                # e.g., `v[0] = &u` (reborrowed into indirect write) or `match &self.state`
                return "single_ref_reborrowed_or_indirect"
            return "single_binding_temp_ref"

        # Move / Copy into temporary aggregate or value
        # Check how the aggregate temp `cur` is used
        cur_uses = [e for e in evs_by_local.get(cur, []) if e["k"] in ("Move", "Copy", "Borrow", "Reservation") and tuple(e["at"]) != at]
        if len(cur_uses) >= 2:
            # Destructured temp value (e.g. `let (m, w) = match ... { Some(pr) => pr }`)
            return "destructured_temp_value"
        if len(cur_uses) == 1:
            u = cur_uses[0]
            if u["place"]["projection"] and any(isinstance(p, dict) and ("downcast" in p or "field" in p) for p in u["place"]["projection"]):
                return "pattern_deeper_component"
            if u["k"] in ("Borrow", "Reservation"):
                # e.g. `&[n, 2]` passed to a call
                return "borrowed_temp_aggregate"
        if not cur_uses:
            # Discarded temporary (`let _ = (x, y)`, `match (a, b)`)
            return "temp_aggregate_no_column"

    return f"other:{ek}:{op}"


def run_planted_faults(pages_dir: Path, trials_per_kind: int = 25) -> dict:
    """Plant synthetic missing arrows/dots on real pages and verify 100% detection."""
    files = sorted(pages_dir.glob("*.json.gz"))
    fault_kinds = [
        "drop_move_arrow",
        "drop_copy_arrow",
        "drop_borrow_arrow",
        "drop_borrow_call_sign",
        "drop_dot_keep_arrow",
        "drop_call_before_try_arrow",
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
        base_f = check_page_data(prog, page)
        base_keys = {(f["body"], f["loc"], f["op_kind"]) for f in base_f}

        marks = page["checks"]["marks"]
        mlist = marks["list"]
        id_to_mark = {mid: mlist[idx] for mid, idx in marks["elements"]}
        loc_maps = {w["body"]: w.get("locations", []) for w in page["checks"]["witnesses"]}
        rustc_by_body = {b["body"]: b for b in page["checks"]["rustc"]}

        root = ET.fromstring(svg)
        # Find candidate SVG marks that correspond to named MIR Move/Copy/Borrow
        cands = collections.defaultdict(list)
        for el in root.iter():
            rid = el.get("data-rv-id")
            if not rid or rid not in id_to_mark:
                continue
            mk = id_to_mark[rid]
            k = mk["kind"]
            if k not in ("Arrow", "Call", "Dot"):
                continue
            for bid, part in mk.get("reason", {}).get("parts", []):
                b = rustc_by_body.get(bid)
                if not b or b.get("hidden_owner") is not None:
                    continue
                locs = loc_maps.get(bid, [])
                for c in part.get("causes", []):
                    fact = c.get("fact")
                    if not (isinstance(fact, dict) and "Access" in fact):
                        continue
                    a2 = fact["Access"]["at"]
                    if a2 >= len(locs):
                        continue
                    mir_at = tuple(locs[a2])
                    sk = f"bb{mir_at[0]}[{mir_at[1]}]"
                    # Check MIR event at mir_at
                    for ev in b["events"]:
                        if tuple(ev["at"]) != mir_at:
                            continue
                        if ev["k"] in ("Move", "Copy", "Borrow") and _is_named_place(b, ev.get("place")):
                            if ev["place"]["local"] == 1 and len(b["vars"]) > 1 and b["vars"][1].get("frame") is not None:
                                continue
                            if (b["name"], sk, ev["k"]) in base_keys:
                                continue
                            if k == "Arrow" and ev["k"] == "Move":
                                cands["drop_move_arrow"].append((bid, mir_at, k, b["name"], sk))
                            elif k == "Arrow" and ev["k"] == "Copy":
                                cands["drop_copy_arrow"].append((bid, mir_at, k, b["name"], sk))
                            elif k == "Arrow" and ev["k"] == "Borrow":
                                cands["drop_borrow_arrow"].append((bid, mir_at, k, b["name"], sk))
                            elif k == "Call" and ev["k"] == "Borrow":
                                cands["drop_borrow_call_sign"].append((bid, mir_at, k, b["name"], sk))
                            elif k == "Dot" and ev["k"] in ("Move", "Borrow"):
                                on = mk.get("on")
                                if isinstance(on, dict) and "Column" in on and any(p["local"] == ev["place"]["local"] for p in on["Column"].get("places", [])):
                                    cands["drop_dot_keep_arrow"].append((bid, mir_at, k, b["name"], sk))
                        elif k == "Arrow" and ev["k"] == "CallResult" and not ev.get("unit"):
                            bb = mir_at[0]
                            blk = b["blocks"][bb]
                            sk_site = b["sites"].get(sk, {})
                            targets = blk.get("targets") or []
                            if (
                                not blk.get("lang")
                                and not sk_site.get("macros")
                                and not sk_site.get("lowering")
                                and targets
                                and targets[0][0] < len(b["blocks"])
                                and b["blocks"][targets[0][0]].get("lang") == "TryBranch"
                            ):
                                try_end = tuple(b["blocks"][targets[0][0]]["end"])
                                try_cr = next((e for e in b["events"] if e["k"] == "CallResult" and tuple(e["at"]) == try_end), None)
                                if try_cr and not try_cr.get("type", "").endswith(", ()>"):
                                    if (b["name"], sk, "CallResult") not in base_keys:
                                        cands["drop_call_before_try_arrow"].append((bid, mir_at, k, b["name"], sk))

        for fk in fault_kinds:
            if tried[fk] >= trials_per_kind or not cands[fk]:
                continue
            target_bid, target_at, target_kind, bname, sk = cands[fk][0]
            # Remove all SVG elements of `target_kind` representing `(target_bid, target_at)`
            drop_rids = set()
            for rid, idx in marks["elements"]:
                mk = mlist[idx]
                if mk["kind"] != target_kind:
                    continue
                for mbid, part in mk.get("reason", {}).get("parts", []):
                    if mbid != target_bid:
                        continue
                    locs = loc_maps.get(mbid, [])
                    for c in part.get("causes", []):
                        a1 = c.get("at")
                        fact = c.get("fact")
                        a2 = fact["Access"]["at"] if isinstance(fact, dict) and "Access" in fact else None
                        if (a1 is not None and a1 < len(locs) and tuple(locs[a1]) == target_at) or (
                            a2 is not None and a2 < len(locs) and tuple(locs[a2]) == target_at
                        ):
                            drop_rids.add(rid)
            if not drop_rids:
                continue
            mut = copy.deepcopy(page)
            mut_root = ET.fromstring(mut["timeline_panel"])
            parent_map = {child: parent for parent in mut_root.iter() for child in parent}
            for el in list(mut_root.iter()):
                if el.get("data-rv-id") in drop_rids and el in parent_map:
                    parent_map[el].remove(el)
            mut["timeline_panel"] = ET.tostring(mut_root, encoding="unicode")
            after_f = check_page_data(prog, mut)
            tried[fk] += 1
            if any((f["body"], f["loc"]) == (bname, sk) and (f["body"], f["loc"], f["op_kind"]) not in base_keys for f in after_f):
                caught[fk] += 1

    return {
        "total_tried": sum(tried.values()),
        "total_caught": sum(caught.values()),
        "by_kind": {k: [caught[k], tried[k]] for k in fault_kinds},
    }


def _worker(path: Path):
    prog = path.name[:-8]
    page = json.load(gzip.open(path, "rt"))
    return check_page_data(prog, page)


def evaluate_suite(suite_dir: Path, jobs: int) -> dict:
    pages_dir = suite_dir / "pages" if (suite_dir / "pages").is_dir() else suite_dir
    files = sorted(pages_dir.glob("*.json.gz"))
    all_f = []
    ctx = multiprocessing.get_context("fork")
    with ctx.Pool(jobs) as pool:
        for fnds in pool.imap_unordered(_worker, files, chunksize=32):
            all_f.extend(fnds)

    by_cause = collections.Counter()
    progs_by_cause = collections.defaultdict(set)
    samples = {}
    for f in all_f:
        by_cause[f["cause"]] += 1
        progs_by_cause[f["cause"]].add(f["program"])
        samples.setdefault(f["cause"], (f["program"], f["body"], f["loc"], f"L{f['line']}", f["var"], f["op_kind"]))

    return {
        "pages": len(files),
        "total": [len(all_f), len({f["program"] for f in all_f})],
        "by_cause": {k: [by_cause[k], len(progs_by_cause[k])] for k, _ in by_cause.most_common()},
        "samples": samples,
        "findings": all_f,
    }


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("target", nargs="?", type=Path, default=DEFAULT_BASE)
    ap.add_argument("--out", type=Path, default=None)
    ap.add_argument("--jsonl", type=Path, default=None)
    ap.add_argument("--planted", action="store_true")
    ap.add_argument("--jobs", type=int, default=int(os.environ.get("STEVEDORE_THREADS", min(12, os.cpu_count() or 8))))
    args = ap.parse_args()

    t0 = time.time()
    if (args.target / "main").is_dir() and (args.target / "rare").is_dir():
        suites = [(s, args.target / s) for s in ("main", "rare", "combinations") if (args.target / s).is_dir()]
    else:
        suites = [(args.target.name, args.target)]

    summary = {}
    all_findings = []
    for sname, sdir in suites:
        res = evaluate_suite(sdir, args.jobs)
        all_findings.extend(res.pop("findings"))
        summary[sname] = res
        fc, pc = res["total"]
        print(f"\n=== Property B [{sname}] ({res['pages']} pages) ===")
        print(f"  Missing arrows/dots total: {fc}/{pc} (findings/programs)")
        for cause, (c, p) in res["by_cause"].items():
            print(f"    {c:6d}/{p:4d}  {cause:36s}  ex={res['samples'][cause]}")

    if args.planted:
        first_dir = suites[0][1]
        pdir = first_dir / "pages" if (first_dir / "pages").is_dir() else first_dir
        pf = run_planted_faults(pdir)
        summary["planted_faults"] = pf
        print(f"\n=== Property B Planted Faults: {pf['total_caught']}/{pf['total_tried']} caught ===")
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
            for item in all_findings:
                fh.write(json.dumps(item, separators=(",", ":")) + "\n")


if __name__ == "__main__":
    main()
