"""Check the raw rustc move data added to --checks against the earlier export.

Run on pairs of archives made with pages.py --checks. Index coordinates
are the compiler's MovePathIndex, MoveOutIndex and InitIndex. An operand
is not necessarily a move path. In particular a binding to part of an
array can transfer several disjoint paths at the same MIR location.
"""
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import json
import os
import sys

sys.path.insert(0, str(Path(__file__).parent))
from joined_lines import load, key
from drop_census import within


def elements(operand, paths):
    """Return the path of every array element in this fixed subslice."""
    q = operand["projection"]
    if not (q and isinstance(q[-1], dict) and "subslice" in q[-1]):
        return [operand]
    s = q[-1]["subslice"]
    assert not s["from_end"], s
    indices = {}
    for _, p in paths:
        steps = p["projection"]
        if p["local"] != operand["local"] or not steps or steps[:-1] != q[:-1]:
            continue
        c = steps[-1]
        if isinstance(c, dict) and "constant_index" in c:
            i = c["constant_index"]
            assert not i["from_end"] and i["offset"] < i["min_length"], i
            assert i["offset"] not in indices, indices
            indices[i["offset"]] = p
    return [indices[i] for i in range(s["from"], s["to"])]


def verify(data, events, count):
    paths = data["paths"]
    count["bodies"] += 1
    count["paths"] += len(paths)
    for parent, p in paths:
        if parent is None:
            assert not p["projection"]
        else:
            assert paths[parent][1] != p and within(paths[parent][1], p)
    mentioned = Counter()
    by_place = defaultdict(list)
    for i, (at, j, dead) in enumerate(data["moves"]):
        count["storage dead" if dead else "move outs"] += 1
        by_place[tuple(at), key(paths[j][1])].append(i)
    for at, j, kind in data["inits"]:
        count["init " + kind] += 1
        assert 0 <= j < len(paths)
        if isinstance(at, int):
            assert paths[j][1] == dict(local=at, projection=[])
        else:
            assert len(at) == 2
    canonical = defaultdict(list)
    for n, i, ty in data.get("canonical", []):
        e = events[n]
        at, j, dead = data["moves"][i]
        assert not dead and e["k"] == "Move" and e["at"] == at
        assert paths[j][1] == e["place"] and ty != e["type"], (e, ty)
        assert i not in e["move_out"]
        canonical[n].append(i)
        count["same path distinct type"] += 1
    for n, e in enumerate(events):
        if "move_out" not in e:
            continue
        at = tuple(e["at"])
        p = e["place"]
        ids = by_place.get((at, key(p)), [])
        assert e["move_out"] == [i for i in ids if i not in canonical[n]], e
        assert sorted(e["move_out"] + canonical[n]) == ids, e
        mentioned.update(ids)
        count["exact operand indices"] += len(e["move_out"])
        if e["k"] == "Move" and not e["move_out"]:
            count["nonexact operands"] += 1
            steps = p["projection"]
            if steps and isinstance(steps[-1], dict) and "subslice" in steps[-1]:
                count["subslice operands"] += 1
                members = elements(p, paths)
                for part in members:
                    assert by_place.get((at, key(part))), (e, part)
                    mentioned.update(by_place[at, key(part)])
                count["subslice elements"] += len(members)

    # Check multiplicities as well as the total. An extra association
    # must never balance a move that has no operand.
    expected = Counter(i for i, (_, _, dead) in enumerate(data["moves"]) if not dead)
    assert expected == mentioned, (expected - mentioned, mentioned - expected)
    count["individually paired"] += sum(mentioned.values())


def compare(job):
    a, b = job
    old, after = load(a), load(b)
    counts = Counter(pages=1)
    for body in after["checks"]["rustc"]:
        try:
            verify(body.pop("move_data"), body["events"], counts)
        except Exception as exc:
            return counts, [a.name, body.get("name"), repr(exc)[:480]]
    if old != after:
        return counts, [a.name, "change outside move_data", [k for k in old if old[k] != after.get(k)]]
    return counts, None


def main(a, b, out):
    cases = sorted((a / "pages").glob("*.json.gz"))
    assert len(cases) == len(json.loads((a / "sources.json").read_text()))
    assert [p.name for p in cases] == sorted(p.name for p in (b / "pages").glob("*.json.gz"))
    counts = Counter()
    errors = []
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for c, problem in pool.map(compare, ((f, b / "pages" / f.name) for f in cases), chunksize=8):
            counts.update(c)
            if problem:
                errors.append(problem)
    out.write_text(json.dumps(dict(counts=counts, errors=errors), indent=2) + "\n")
    print(counts, "issues", len(errors))
    assert not errors


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
