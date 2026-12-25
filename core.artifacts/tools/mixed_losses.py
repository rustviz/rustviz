"""Verify new definite field statements against all checked MIR predecessors.

Usage: mixed_losses.py BEFORE AFTER REPORT
BEFORE and AFTER come from pages.py --checks on identical programs. Match
intervals even when a change in wording splits a hover or unites two.
"""
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip
import json
import os
import sys

sys.path.insert(0, str(Path(__file__).parent))
from joined_lines import key, load
from reader_paths import gate
from move_records import elements, within


def records(page):
    data = page["checks"]["marks"]
    ids = defaultdict(list)
    for name, i in data["elements"]:
        ids[i].append(name)
    moves = defaultdict(list)
    rest = Counter()
    for i, m in enumerate(data["list"]):
        if m.get("state") is None:
            rest[key(m)] += 1
            continue
        for body, part in m["reason"]["parts"]:
            for c in part["causes"]:
                state = c["data"]["State"]
                moved = state.get("Here", {}).get("Moved") if isinstance(state, dict) else None
                shape = key((m["kind"], m["on"], m["state"], body, {
                    k: v for k, v in c.items() if k not in ("data", "forks")
                }))
                if moved:
                    moves[shape].append((ids[i], body, c, moved))
                else:
                    rest[key((shape, c))] += 1
    return moves, rest


def evidence(b):
    before = defaultdict(set)
    for block in b["blocks"]:
        if not block["checked"] or block["cleanup"]:
            continue
        bb, k = block["end"]
        for i in range(k):
            before[bb, i + 1].add((bb, i))
        for target in block["checked_targets"]:
            before[tuple(target)].add((bb, k))
    events = defaultdict(list)
    data = b["move_data"]
    indices = defaultdict(list)
    for i, (at, path, dead) in enumerate(data["moves"]):
        if not dead:
            indices[tuple(at), key(data["paths"][path][1])].append(i)
    canonical = defaultdict(list)
    for n, i, _ in data.get("canonical", []):
        canonical[n].append(i)
    for n, e in enumerate(b["events"]):
        if not e.get("place"):
            continue
        at = tuple(e["at"])
        if e["k"] != "Move":
            events[at].append(e)
            continue
        assert indices[at, key(e["place"])] == sorted(e["move_out"] + canonical[n])
        for part in elements(e["place"], data["paths"]):
            ids = indices[at, key(part)]
            if part != e["place"]:
                assert ids
            events[at].append(dict(e, place=part, move_out=ids))
    return before, events


def causes(facts, cut, part):
    before, events = facts
    point, prev = cut
    todo = list(prev if prev is not None else before[point])
    visited = set()
    ends = []
    if not todo:
        ends.append(("start", point))
    while todo:
        at = todo.pop()
        if at in visited:
            continue
        visited.add(at)
        here = [e for e in events[at] if within(e["place"], part)]
        # A definition at the same point follows the transfer of its inputs.
        write = next((e for e in here if e["k"] in (
            "Assignment", "Parameter", "CallResult", "ScopeEnd"
        )), None)
        if write:
            ends.append((write["k"], at))
            continue
        moves = [e for e in here if e["k"] == "Move" and e.get("move_out")]
        if moves:
            for e in moves:
                ends.append(("move", at, e["place"], e["move_out"]))
        elif not before[at]:
            ends.append(("start", at))
        else:
            todo.extend(before[at])
    return sorted(ends, key=key)


def check(job):
    a, b = job
    name = a.name[:-8]
    p, q = load(a), load(b)
    counts = Counter(pages=1)
    details = []
    errors = []
    def issue(why, *extra):
        errors.append([name, why, *extra])
        counts["error " + why] += 1

    for k in ("rustc", "witnesses"):
        if p["checks"][k] != q["checks"][k]:
            issue("different " + k)
    if p["code_panel"] != q["code_panel"]:
        issue("different code panel")
    if p["timeline_panel"] == q["timeline_panel"]:
        if p["checks"]["marks"] != q["checks"]["marks"] or p["claims"] != q["claims"]:
            issue("change without visible change")
        return counts, details, errors

    counts["visible changes"] += 1
    old, left = records(p)
    new, right = records(q)
    if left != right:
        issue("other changes", list((left-right).items())[:2], list((right-left).items())[:2])
    raws = {b["body"]: b for b in q["checks"]["rustc"]}
    graphs = {w["body"]: w for w in q["checks"]["witnesses"]}
    cache = {}
    for shape in sorted(set(old) | set(new)):
        if len(old[shape]) != len(new[shape]):
            issue("different line positions", shape, len(old[shape]), len(new[shape]))
            continue
        for x, y in zip(old[shape], new[shape]):
            if x[2] == y[2]:
                continue
            ids, body, c, moved = y
            raw = raws[body]
            if body not in cache:
                cache[body] = evidence(raw)
            target = gate(graphs[body], c)
            proof = []
            counts["changed intervals"] += 1
            groups = [moved, *moved.get("also", [])]
            if moved["may"] or moved["whole"] is None:
                issue("unexpected change", x, y)
            previous = x[3]
            if previous["may"]:
                counts["newly definite"] += 1
            else:
                counts["separated causes"] += 1
                if (len(groups) < 2 or previous["whole"] != moved["whole"]
                        or Counter(map(key, previous["what"])) !=
                        Counter(key(v) for g in groups for v in g["what"])
                        or sorted({r for g in groups for r in g["lines"]}) != previous["lines"]):
                    issue("changed certain fields", ids, x, y)
            claims = [dict(what=g["what"], lines=g["lines"], may=moved["may"],
                           whole=moved["whole"], until_new=moved["until_new"]) for g in groups]
            for i in ids:
                if [v["claim"].get("MovedOut") for v in q["claims"][i]] != claims:
                    issue("different printed claim", i, q["claims"][i], claims)
            if len(groups) != len({tuple(g["lines"]) for g in groups}):
                issue("duplicate row group", ids, y)
            for group in groups:
                counts["groups"] += 1
                for member in group["what"]:
                    place = member["place"]
                    slots = elements(place, raw["move_data"]["paths"])
                    if slots != [place]:
                        counts["subslice elements"] += len(slots)
                    paths = []
                    for slot in slots:
                        evidence_for_slot = causes(cache[body], target, slot)
                        if not evidence_for_slot:
                            issue("missing element", ids, member, slot)
                        paths.extend(evidence_for_slot)
                    proof.append((member["text"], paths))
                    if not paths or any(e[0] != "move" for e in paths):
                        issue("alternative without a move", ids, member, paths)
                        continue
                    counts["certain parts"] += 1
                    counts["moves"] += len(paths)
                    counts["through parent"] += sum(e[2] not in slots for e in paths)
                    rows = set()
                    for _, (bb, i), owner, _ in paths:
                        tail = place["projection"][len(owner["projection"]):]
                        if any(isinstance(p, dict) and "downcast" in p for p in tail):
                            issue("variant may be absent", ids, member, paths)
                        rows.add(raw["sites"][f"bb{bb}[{i}]"]["line"])
                    if sorted(rows) != group["lines"]:
                        issue("different compiler rows", ids, member, group["lines"], sorted(rows))
                    if not rows.issubset(previous["lines"]):
                        issue("added line", ids, x, y)
            details.append(dict(program=name, old=x, new=y, proof=proof))
    if not details:
        issue("no move change")
    return counts, details, errors


def main(a, b, dest):
    cases = sorted((a / "pages").glob("*.json.gz"))
    assert len(cases) == len(json.loads((a / "sources.json").read_text()))
    assert [f.name for f in cases] == sorted(f.name for f in (b / "pages").glob("*.json.gz"))
    counts, errors, records = Counter(), [], []
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for c, rows, bad in pool.map(check, ((f, b / "pages" / f.name) for f in cases), chunksize=4):
            counts.update(c)
            errors.extend(bad)
            records.extend(rows)
    out = dict(counts=counts, errors=errors, details=records)
    dest.write_bytes(gzip.compress(json.dumps(out).encode(), mtime=0))
    print(counts)
    assert not errors


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
