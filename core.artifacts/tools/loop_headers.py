"""Vary only the line breaks in the head of a loop.

Compare the actual compiler causes for each dot. A dot can stand for
more than one cleanup on mutually exclusive paths. Preserve both the
cleanup IDs and the triangle drawn for the whole group.
"""

from collections import Counter
from pathlib import Path
import gzip
import json
import os
import sys
from concurrent.futures import ProcessPoolExecutor


def sources():
    for mode, pattern in enumerate(["Ok(s)", "Err(s)", "Ok(ref s)", "Err(ref s)"]):
        for gate, test in enumerate(["", " && !s.is_empty()", " && flag"]):
            for number, body in enumerate([
                "let _ = s.len();",
                "if flag { break; }\n        let _ = s.len();",
                "if flag { continue; }\n        let _ = s.len();",
                "let _ = s.len();\n        if flag { return; }",
            ]):
                for form, (eq, block, cond) in enumerate([
                    (" ", " ", " "),
                    ("\n        ", "\n    ", " "),
                    (" ", "\n    ", "\n        "),
                    ("\n        ", " ", "\n        "),
                ]):
                    name = f"header_{mode}_{gate}_{number}_{form}"
                    text = (
                        "fn f(mut next: impl FnMut() -> Result<String, String>, flag: bool) {\n"
                        f"    while let {pattern} ={eq}next(){test.replace(' &&', cond + '&&')}{block}{{\n"
                        f"        {body}\n    }}\n}}\n"
                    )
                    yield name, text


def read(page):
    values = []
    for mark in page["checks"]["marks"]["list"]:
        if mark["kind"] != "Dot":
            continue
        for body, evidence in mark["reason"]["parts"]:
            for reason in evidence["causes"]:
                event = reason["data"].get("Event")
                if not event:
                    continue
                shape = (mark["on"], body, reason["fact"], reason.get("jump"),
                         reason.get("way"), event.get("may"), event.get("when"), mark["falls"])
                values.append(json.dumps(shape, sort_keys=True))
    return Counter(values)


def result_drops(page):
    # In these fixtures the only Result is the condition temporary.
    # Both variants contain one String, only the matched one can move.
    # Ask the compiler's move paths at the actual Drop instruction.
    checks = page["checks"]
    raw, = checks["rustc"]
    graph, = checks["witnesses"]
    local, = {entry["place"]["local"] for entry in raw["runtime"]
              if entry["type"].startswith("std::result::Result<")}
    root = {"local": local, "projection": []}
    sites = {tuple(e["at"]): e for e in raw["events"]
             if e["k"] == "DropSite" and e["place"] == root}
    outcomes = {}
    for i, cleanup in enumerate(graph["cleanup"]):
        if cleanup["place"] != root:
            continue
        point = graph["locations"][cleanup["at"]]
        site = sites[tuple(point)]
        assert site["tracked"] and root in site["initialized"]
        absent = site["absent"]
        if absent:
            payload, = absent
            assert payload["local"] == local and payload["projection"][-1] == {"field": 0}
            assert any(e["k"] == "Move" and e["place"] == payload and e["move_out"]
                       for e in raw["events"])
            need = "Sometimes" if payload in site["initialized"] else "Never"
        else:
            need = "Always"
        assert cleanup["frequency"] == need, (site, need, cleanup)
        outcomes[i] = need
    seen = set()
    triangles = Counter()
    for mark in checks["marks"]["list"]:
        if mark["kind"] != "Dot":
            continue
        ids = {c["fact"]["Cleanup"] for _, proof in mark["reason"]["parts"]
               for c in proof["causes"] if "Cleanup" in c["fact"]}
        drops = ids.intersection(outcomes)
        if not drops:
            continue
        seen.update(drops)
        kinds = {outcomes[i] for i in drops}
        shape = next(iter(kinds)) if len(kinds) == 1 else "Sometimes"
        assert shape == mark["falls"], (drops, kinds, mark)
        triangles[shape] += 1
    assert outcomes and seen == outcomes.keys()
    return Counter(outcomes.values()), triangles


def compare(folder):
    diffs = {}
    cases = {}
    paths, triangles = Counter(), Counter()
    for name, code in sources():
        with gzip.open(folder / "pages" / (name + ".json.gz")) as raw:
            page = json.load(raw)
        current = read(page)
        events, marks = result_drops(page)
        paths.update(events)
        triangles.update(marks)
        key = name[:-2]
        reference = cases.setdefault(key, current)
        if current != reference:
            diffs[name] = [list((reference-current).elements()), list((current-reference).elements())]
    (folder / "headers.json").write_text(json.dumps(diffs, indent=2) + "\n")
    (folder / "drops.json").write_text(json.dumps(dict(events=paths, dots=triangles), indent=2) + "\n")
    print(paths, triangles)
    print(folder.name, len(cases), "groups", len(diffs), "differences")
    if diffs:
        raise SystemExit(1)


def pair(job):
    before, after = job
    a, b = [json.load(gzip.open(f)) for f in (before, after)]
    def causes(page):
        return Counter(
            json.dumps((mark["on"], body, c["at"], c["fact"], c.get("way"),
                        c.get("jump"), c.get("piece")), sort_keys=True)
            for mark in page["checks"]["marks"]["list"] if mark["kind"] == "Dot"
            for body, part in mark["reason"]["parts"]
            for c in part["causes"]
        )
    old, new = causes(a), causes(b)
    flags = []
    if a["claims"] != b["claims"]:
        flags.append("claims")
    if a["timeline_panel"] != b["timeline_panel"]:
        flags.append("drawing")
    if a["checks"]["rustc"] != b["checks"]["rustc"]:
        flags.append("compiler")
    return dict(name=before.name[:-8], old=old.total(), new=new.total(),
                removed=list((old-new).elements()), added=list((new-old).elements()), flags=flags)


def across(before, after, target):
    names = sorted(p.name for p in (before / "pages").glob("*.json.gz"))
    assert names and names == sorted(p.name for p in (after / "pages").glob("*.json.gz"))
    for d in (before, after):
        assert len(names) == len(json.loads((d / "sources.json").read_text()))
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        data = list(pool.map(pair, ((before/"pages"/k, after/"pages"/k) for k in names), chunksize=6))
    out = dict(pages=len(names), before=sum(row["old"] for row in data),
               after=sum(row["new"] for row in data),
               changes=Counter(f for row in data for f in row["flags"]),
               missing=sum(len(row["removed"]) for row in data),
               extra=sum(len(row["added"]) for row in data))
    print(target, out)
    target.write_text(json.dumps(dict(summary=out, pages=data), indent=1) + "\n")
    if out["missing"] or out["extra"] or out["changes"]["compiler"]:
        raise SystemExit(1)


if __name__ == "__main__":
    if sys.argv[1] == "across":
        across(*map(Path, sys.argv[2:]))
    elif sys.argv[1] == "make":
        where = Path(sys.argv[2])
        where.mkdir(parents=True, exist_ok=True)
        for name, code in sources():
            (where / (name + ".rs")).write_text(code)
    else:
        compare(Path(sys.argv[1]))
