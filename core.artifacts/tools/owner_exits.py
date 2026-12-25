"""Check Box drops where a branch can move the entire owner.

Start at the normal deallocation and recover the last init or move of
its contents in both rustc graphs. An uninitialized way is different
from a move. The triangle describes only the payload. Unrelated claims
on a combined dot must stay put.
"""
from collections import Counter
import copy
import gzip
import json
from pathlib import Path
import sys
import traceback

sys.path.insert(0, str(Path(__file__).resolve().parent))
from box_exits import replay, triangles
from drop_census import actual


def walk(t, w, c, site, call, fork):
    owner, at = call["owner"], call["origin"]
    value = c["contents"]
    p = value["place"]
    assert p == dict(owner, projection=owner["projection"] + ["deref"])
    assert site["place"] == owner and at == site["at"] == w["locations"][c["at"]]
    assert call["block"] in c["blocks"] and site["replace"] == c["replaced"]
    assert c["frequency"] == "Sometimes" and c["destructor"]
    assert owner in site["absent"] and owner in site["initialized"] and p in site["absent"]
    (entry, cert), = value["inputs"]
    assert entry == c["inputs"][0][0] and cert["absent"] and not cert["partial"]
    if "Along" in entry:
        edge = [w["locations"][n] for n in w["edges"][entry["Along"]]]
        assert c["jump"] is not None
    else:
        edge = None
        assert entry == {"Before": c["at"]}
    routes = {}
    for graph in ("targets", "checked_targets"):
        paths = replay(t, p, at, edge, fork, graph)
        assert paths
        routes[graph] = paths
    ordinary, checked = routes.values()
    states = {s for s, _ in checked}
    assert states == {s for s, _ in ordinary}
    moves = sorted(s for s in states if isinstance(s, tuple))
    full = "full" in states
    assert (p in site["initialized"]) == cert["present"] == full
    assert full == bool(call["payload_drops"])
    assert value["frequency"] == ("Sometimes" if full else "Never")
    assert value["outcome"]["Ok"]["Whole"] == ("Conditional" if full else None)
    rows, operands = set(), []
    for move in moves:
        data = t["move_data"]
        operand, = [data["paths"][i][1] for point, i, fake in data["moves"]
                    if not fake and point == list(move) and data["paths"][i][1] in (p, owner)]
        rows.add(t["sites"]["bb{}[{}]".format(*move)]["line"])
        operands.append([move, operand])
    assert any(k == p for _, k in operands)
    if full:
        assert fork and not fork["entering"] and not fork["failure_only"]
        assert any(e["at"] == at and e["glue"] and not e["cleanup"] and actual(t, e) == p
                   and [e["runtime"][0], p] in call["payload_drops"] for e in t["runtime"])
        left, right = fork["along"]
        assert left != right and ("full", left) in checked
        assert any(s != "full" and via == right for s, via in checked)
        # Also keep a pair of opposite *ordinary* paths, including
        # for a match whose chosen checked edge is imaginary.
        yes = next(route for (s, _), route in ordinary.items() if s == "full")
        no = next(route for (s, _), route in ordinary.items() if s != "full")
        i = next(i for i, (a, b) in enumerate(zip(yes, no)) if a != b)
        assert i and yes[i - 1] == no[i - 1]
        targets = t["blocks"][yes[i - 1]]["targets"]
        assert [yes[i], 0] in targets and [no[i], 0] in targets
        pair = [yes[i - 1], yes[i], no[i]]
    else:
        pair = None
        assert not fork and states == set(moves) and any(k == owner for _, k in operands)
        assert sorted(tuple(move) for move, _ in value["moves"]) == moves
    return dict(origin=at, owner=owner, place=p, replacement=site["replace"], gate=edge, full=full,
                operations=operands, rows=sorted(rows), fork=fork, ordinary_split=pair,
                routes={g: [[s, via, path] for (s, via), path in r.items()] for g, r in routes.items()})


def check(page, calls, shapes, change):
    old, before, mid, after = change
    m, claims, hover = after
    assert m["kind"] == "Dot" and before[0]["falls"] == "Sometimes"
    assert shapes[mid] == m["falls"]
    assert all(m[key] == before[0][key] for key in ("body", "on", "rows", "state", "to"))
    assert hover and hover[0][0] == "dot"
    text = hover[0][1]
    data = page["checks"]
    body = m["body"]
    t, = [r for r in data["rustc"] if r["body"] == body]
    w, = [r for r in data["witnesses"] if r["body"] == body]
    causes = [r for b, g in m["reason"]["parts"] if b == body for r in g["causes"]]
    leaves = [r for r in causes if "Cleanup" in r["fact"] and
              "Leaves" in r["data"].get("Event", {}).get("what", {})]
    stores = [w["locations"][r["at"]] for r in causes if "Store" in r["data"].get("Event", {}).get("what", {})]
    fork = None
    if leaves:
        reason, = leaves
        leave = reason["data"]["Event"]["what"]["Leaves"]
        fork, = reason.get("forks", [None])
        c = w["cleanup"][reason["fact"]["Cleanup"]]
        assert not c["replaced"] and leave["part"]["place"] == c["contents"]["place"]
        assert leave["what"]["place"] == c["place"] and leave["noun"] == "String"
    else:
        c, = [c for c in w["cleanup"] if c["replaced"] and c["place"] in m["on"]["Column"]["places"]
              and any(e["k"] == "DropSite" and e["normal"] in stores and e["at"] == w["locations"][c["at"]]
                      for e in t["events"])]
    call, = [s for s in calls if s["body"] == body and s["owner"] == c["place"] and s["block"] in c["blocks"]]
    site, = [e for e in t["events"] if e["k"] == "DropSite" and e["at"] == call["origin"]]
    info = walk(t, w, c, site, call, fork)
    def other(claims):
        return [x["claim"] for x in claims if not {"PartMoved", "DroppedIfThere", "OldDropped"} & x["claim"].keys()]
    assert other(before[1]) == other(claims)
    assert all("OldDropped" not in x["claim"] for x in claims)
    if info["full"]:
        assert leave["then"] == "IfPresent" and shapes[mid] == "Sometimes"
        assert claims[-1]["claim"] == {"DroppedIfThere": {"noun": leave["noun"]}}
        assert "If it still owns a String, that is dropped here." in text
    else:
        assert shapes[mid] == "Never" and "dropped" not in text
        if not site["replace"]:
            rows = sorted({data["rows"][str(row)] for row in info["rows"]})
            assert "no_drop" in m["events"] and leave["then"]["Moved"]["lines"] == rows
            assert claims[-1]["claim"] == {"PartMoved": {"lines": rows, "what": leave["part"]}}
            sentence = " moved on " + " or ".join("L" + str(n) for n in rows) + ", so it owns nothing to drop."
            assert leave["part"]["text"].casefold() + sentence.casefold() in text.casefold()
        else:
            assert len(other(claims)) == len(claims) and "drop" not in m["events"]
    return dict(dot=mid, text=text, **info)


def damage(change):
    for label in ("triangle", "hover", "claim", "fork"):
        variant = copy.deepcopy(change)
        m, claims, hover = variant[3]
        if label == "triangle":
            m["falls"] = "Always"
        elif label == "hover":
            hover[0][1] = "dropped"
        elif label == "claim":
            claims[-1]["claim"] = {"ItsDropped": {"noun": "Box"}}
        else:
            forks = [f for _, g in m["reason"]["parts"] for r in g["causes"]
                     if "Cleanup" in r["fact"] for f in r.get("forks", [])]
            if not forks:
                continue
            for fork in forks:
                fork["along"][1] = fork["along"][0]
        yield label, variant


def main(root):
    calls = json.load(gzip.open(root / "box-calls.json.gz"))
    results, issues, caught = [], [], Counter()
    for key, changes in map(json.loads, gzip.open(root / "mark-pairs.jsonl.gz")):
        page = json.load(gzip.open(root / "pages" / (key + ".json.gz")))
        shapes = triangles(page)
        for change in changes:
            try:
                record = check(page, calls[key], shapes, change)
                for label, variant in damage(change):
                    try:
                        check(page, calls[key], shapes, variant)
                    except AssertionError:
                        caught[label] += 1
                    else:
                        raise AssertionError("missed " + label)
                results.append(dict(program=key, **record))
            except Exception:
                issues.append([key, change[2], traceback.format_exc().splitlines()[-4:]])
    out = dict(programs=len({r["program"] for r in results}), dots=len(results), caught=caught,
               errors=issues, results=results)
    (root / "owner-exits.json").write_text(json.dumps(out, indent=1, ensure_ascii=False) + "\n")
    print(root.name, len(results), "dots", caught, len(issues), "errors", issues[:1])
    return bool(issues)


if __name__ == "__main__":
    sys.exit(max(main(Path(x)) for x in sys.argv[1:]))
