"""Can any definition reach a scope-end claim that changed?

Identify occurrences on each old and new page by MIR instruction. Starting
at that instruction, look backward through rustc's checked graph to the
previous end of storage. Use no initialization bits from the page.
"""

from pathlib import Path
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
import gzip, json, os, sys

before, after = map(Path, sys.argv[1:3])
paths = json.load(open(before / "sources.json"))
assert paths == json.load(open(after / "sources.json"))


def claims(root, k):
    data = json.load(gzip.open(root / "pages" / (k + ".json.gz")))
    d = data["checks"]
    locs = {q["body"]: q["locations"] for q in d["witnesses"]}
    marks = d["marks"]
    result = defaultdict(set)
    for mid, i in marks["elements"]:
        mid = mid.replace(chr(57344), "")
        if not any("OutOfScope" in x["claim"] for x in data["claims"].get(mid, [])):
            continue
        for b, part in marks["list"][i]["reason"]["parts"]:
            for q in part["causes"]:
                z = q["data"].get("Event", {}).get("what", {})
                if "Leaves" not in z:
                    continue
                name = z["Leaves"]["what"]
                f = q["fact"]
                node = f["Access"]["at"] if "Access" in f else f["Scope"][0]
                result[b, tuple(locs[b][node]), name["place"]["local"], name["text"]].add(mid)
    return result, d


def check(k, key, mids, d):
    b, at, s, name = key
    v = next(x for x in d["rustc"] if x["body"] == b)
    prior = defaultdict(list)
    # Retain the full successors result too. TerminatorKind::edges
    # in rustc_middle represents Drop with target and unwind only.
    # The extra async cancellation path is in successors instead.
    normal = {tuple(e["at"]): e["normal"] for e in v["events"] if e["k"] == "DropSite"}
    cleanup = {bb["end"][0] for bb in v["blocks"] if bb["cleanup"]}
    extra = set()
    for blk in v["blocks"]:
        if not blk["checked"]:
            continue
        for to in blk["checked_targets"]:
            p = tuple(blk["end"])
            prior[tuple(to)].append(p)
            if p in normal and to != normal[p] and to[0] not in cleanup:
                extra.add((p, tuple(to)))
    acts = defaultdict(set)
    for e in v["events"]:
        if e.get("place", {}).get("local") == s:
            acts[tuple(e["at"])].add(e["k"])
    assert "ScopeEnd" in acts[at]

    def search(omit):
        seen = set()
        found = {}
        todo = [at]
        while todo:
            p = todo.pop()
            if p in seen:
                continue
            seen.add(p)
            if p != at and "ScopeEnd" in acts[p]:
                continue
            definitions = acts[p] & {"Assignment", "CallResult", "Parameter", "YieldResult"}
            if definitions:
                found[p] = sorted(definitions)
                continue
            if p[1]:
                todo.append((p[0], p[1] - 1))
            else:
                todo.extend(x for x in prior[p] if (x, p) not in omit)
        return seen, found

    seen, found = search(set())
    _, defined = search(extra)
    evidence = []
    if found:
        for p, q in sorted(extra):
            if q not in seen:
                continue
            runtime = [
                z
                for z in v["runtime_graph"]
                if z["at"] and tuple(z["at"]) == p and not z["cleanup"]
            ]
            ends = {z["bb"]: z["cleanup"] for z in v["runtime_graph"]}
            evidence.append(
                dict(
                    site=p,
                    cancel=q,
                    normal=normal[p],
                    runtime=runtime,
                    normal_targets=[[t for t in z["targets"] if not ends[t]] for z in runtime],
                )
            )
    all_defs = [
        p for p in acts if acts[p] & {"Assignment", "CallResult", "Parameter", "YieldResult"}
    ]
    var = v["vars"][s]
    pos = var["source"]["line"]
    return dict(
        file=k,
        body=b,
        at=at,
        slot=s,
        name=name,
        marks=sorted(mids),
        seen=len(seen),
        definitions=sorted(all_defs),
        reachable=sorted(found.items()),
        dataflow=sorted(defined.items()),
        cancellation=evidence,
        row=pos,
        statement=Path(paths[k]).read_text().splitlines()[pos - 1].strip(),
        user=var["user"],
    )


def one(k):
    a, da = claims(before, k)
    b, db = claims(after, k)
    return (
        len(a),
        len(b),
        [check(k, x, a[x], da) for x in sorted(a.keys() - b.keys())],
        [check(k, x, b[x], db) for x in sorted(b.keys() - a.keys())],
    )


if __name__ == "__main__":
    report = dict(before=0, after=0, lost=[], new=[])
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for a, b, l, n in pool.map(one, sorted(paths), chunksize=12):
            report["before"] += a
            report["after"] += b
            report["lost"] += l
            report["new"] += n
    print(before.name, report["before"], after.name, report["after"], "events")
    for g in ("lost", "new"):
        xs = report[g]
        print(
            g,
            len(xs),
            "in",
            len({x["file"] for x in xs}),
            Counter((bool(x["reachable"]), bool(x["definitions"]), x["user"]) for x in xs),
        )
    print("Reached on dataflow edges", sum(bool(r["dataflow"]) for r in report["lost"]))
    (after / "scope-changes.json.gz").write_bytes(
        gzip.compress(
            json.dumps(report, ensure_ascii=False, separators=(",", ":")).encode(), mtime=0
        )
    )
