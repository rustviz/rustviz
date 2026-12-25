"""Replay the compiler's move and init records for changed Box scope dots.

Recover a path for each reaching move. Check both successors of the indicated
branch for conditional claims. Read the independent dump, check the proof
against it, then check the final claim and the hover in the SVG.
"""
import copy
import gzip
import json
import sys
from collections import Counter, deque
from pathlib import Path
from xml.etree import ElementTree

sys.path.insert(0, str(Path(__file__).resolve().parent))
from drop_census import within


def replay(t, target, stop, entrance, fork, graph="targets"):
    """Walk non-cleanup edges in the selected graph and keep the last action on this path.

    Track a single move path. An init of an ancestor also fills the move
    path unless the init is shallow. Distinguish an absent value at entry
    or StorageDead from a source-level move. Re-entering a block with the
    same action, branch and entrance leaves all these answers unchanged.
    """
    data = t["move_data"]
    commands = {}
    first = "uninitialized"
    assert any(p == target for _, p in data["paths"]), target
    for point, i, artificial in data["moves"]:
        p = data["paths"][i][1]
        if within(p, target):
            commands[tuple(point)] = "storage" if artificial else tuple(point)
    for point, i, kind in data["inits"]:
        p = data["paths"][i][1]
        if p == target or (kind != "Shallow" and within(p, target)):
            if isinstance(point, int):
                first = "full"
            else:
                commands[tuple(point)] = "full"
    pending = deque([(0, first, None, entrance is None, [0])])
    seen, results = set(), {}
    while pending:
        b, value, via, passed, route = pending.popleft()
        state = (b, value, via, passed)
        if state in seen:
            continue
        seen.add(state)
        block = t["blocks"][b]
        for stmt in range(block["end"][1] + 1):
            if [b, stmt] == stop and passed:
                results.setdefault((value, via), route)
                break
            value = commands.get((b, stmt), value)
            if stmt < block["end"][1] and entrance == [[b, stmt], [b, stmt + 1]]:
                passed = True
        else:
            for succ, _ in block[graph]:
                if t["blocks"][succ]["cleanup"]:
                    continue
                chosen = succ if fork and b == fork["at"] else via
                pending.append((succ, value, chosen, passed or [block["end"], [succ, 0]] == entrance, route + [succ]))
    return results


def evidence(t, w, call, site, case, fork):
    value = case["contents"]
    place = value["place"]
    assert case["destructor"] and case["frequency"] == "Always" and not case["replaced"]
    assert case["place"] == call["owner"] and call["block"] in case["blocks"]
    assert call["origin"] == w["locations"][case["at"]] == site["at"]
    assert within(case["place"], place) and place != case["place"]
    assert set(place["projection"][len(case["place"]["projection"]):]) == {"deref"}
    assert place in site["absent"] and not site["replace"]
    inputs, = value["inputs"]
    entrance, says = inputs
    assert entrance == case["inputs"][0][0] and says["absent"] and not says["partial"]
    if "Along" in entrance:
        edge = [w["locations"][n] for n in w["edges"][entrance["Along"]]]
        assert case["jump"] is not None
    else:
        assert entrance == {"Before": case["at"]}
        edge = None
    paths = replay(t, place, site["at"], edge, fork)
    assert paths and all(state not in ("uninitialized", "storage") for state, _ in paths), paths
    moves = sorted({at for at, _ in paths if at != "full"})
    assert moves
    rows = []
    for point in moves:
        assert any(p == list(point) and t["move_data"]["paths"][i][1] == place and not dummy
                   for p, i, dummy in t["move_data"]["moves"]), point
        rows.append(t["sites"]["bb{}[{}]".format(*point)]["line"])
    present = any(at == "full" for at, _ in paths)
    alternate = None
    assert present == says["present"]
    if present:
        assert place in site["initialized"] and value["frequency"] == "Sometimes"
        assert any(within(place, p) for _, p in call["payload_drops"])
        assert fork and not fork["entering"]
        left, right = fork["along"]
        assert left != right
        # Demand both answers on ordinary paths, even when the checker
        # used a pattern's imaginary edge to identify the source fork.
        assert any((pt, right) in paths for pt in moves), (fork, paths)
        if ("full", left) not in paths:
            block = t["blocks"][fork["at"]]
            assert [left, 0] not in block["targets"] and [left, 0] in block["checked_targets"]
            checked = replay(t, place, site["at"], edge, fork, "checked_targets")
            assert ("full", left) in checked and any((pt, right) in checked for pt in moves)
            # Find the actual switch for a pair of ordinary paths.
            full = next(route for (at, _), route in paths.items() if at == "full")
            empty = next(route for (at, via), route in paths.items() if via == right and at != "full")
            i = next(i for i, (a, b) in enumerate(zip(full, empty)) if a != b)
            assert i and full[i - 1] == empty[i - 1]
            successors = t["blocks"][full[i - 1]]["targets"]
            assert [full[i], 0] in successors and [empty[i], 0] in successors
            alternate = dict(checked=checked["full", left], at=full[i - 1], along=[full[i], empty[i]])
    else:
        assert value["frequency"] == "Never" and not fork
        assert sorted({tuple(pt) for pt, _ in value["moves"]}) == moves, (moves, value["moves"])
    return dict(place=place, gate=edge, route=[[at, via, path] for (at, via), path in paths.items()],
                ordinary_switch=alternate, present=present, rows=sorted(set(rows)), origin=site["at"], block=call["block"], fork=fork)


def triangles(page):
    answer = {}
    for e in ElementTree.fromstring(page["timeline_panel"]).iter():
        if e.get("data-rv-kind") != "dot":
            continue
        ids = e.get("data-rv-id")
        marks = [child for child in e.iter() if child.tag.split("}")[-1] == "polygon"
                 and "--rv-drop-notch" in child.get("style", "")]
        assert len(marks) <= 1
        answer[ids] = ("Never" if not marks else
                       "Sometimes" if "fill: none" in marks[0].get("style") else "Always")
    return answer


def check(key, page, calls, change):
    old, before, name, after = change
    m, claims, hover = after
    assert page["triangles"][name] == m["falls"]
    assert m["kind"] == "Dot" and before[0]["kind"] == "Dot"
    assert all(m[k] == before[0][k] for k in ("on", "rows", "body", "to", "state"))
    places = m["on"]["Column"]["places"]
    claim = claims[-1]["claim"]
    assert "PartMoved" in claim or "DroppedIfThere" in claim
    assert any("ItsDropped" in c["claim"] for c in before[1])
    assert hover and all(x[0] == "dot" for x in hover)
    text = hover[0][1]
    records = []
    for body, part in m["reason"]["parts"]:
        t, = [t for t in page["checks"]["rustc"] if t["body"] == body]
        w, = [w for w in page["checks"]["witnesses"] if w["body"] == body]
        for reason in part["causes"]:
            leave = reason["data"].get("Event", {}).get("what", {}).get("Leaves")
            if not leave or not leave["part"] or not ({"FieldEnd", "Cleanup"} & reason["fact"].keys()):
                continue
            place = leave["part"]["place"]
            if not place["projection"] or place["projection"][-1] != "deref":
                continue
            idx = reason["fact"].get("Cleanup")
            c, = [r for i, r in enumerate(w["cleanup"]) if (idx is None or i == idx) and
                  r["at"] == reason["at"] and r.get("contents", {}).get("place") == place and r["place"] in places]
            call, = [s for s in calls if s["body"] == body and s["owner"] == c["place"] and
                     s["block"] in c["blocks"] and s["origin"] == w["locations"][reason["at"]]]
            site, = [s for s in t["events"] if s["k"] == "DropSite" and s["at"] == call["origin"]]
            fork, = reason.get("forks", [None])
            data = evidence(t, w, call, site, c, fork)
            if data["present"]:
                assert leave["then"] == "IfPresent"
                assert claim == {"DroppedIfThere": {"noun": leave["noun"]}}
                assert "if it still owns" in text.lower()
                # Early-exit annotations have no independent triangle.
                assert m["falls"] == ("Never" if reason["data"]["Event"]["when"] else "Sometimes")
            else:
                assert m["falls"] == "Never" and "no_drop" in m["events"]
                rows = sorted({page["checks"]["rows"][str(i)] for i in data["rows"]})
                assert claim["PartMoved"]["what"] == leave["part"]
                assert claim["PartMoved"]["lines"] == rows == leave["then"]["Moved"]["lines"]
                assert leave["part"]["text"].casefold() + " moved on l" in text.casefold()
                assert "so it owns nothing to drop" in text.lower()
            records.append(data)
    assert records, change[2]
    return [key, name, m["falls"], text, records]


def damage(change):
    """Keep the comparison pair, change one piece of the candidate."""
    variant = copy.deepcopy(change)
    variant[3][0]["falls"] = "Always"
    yield "filled triangle", variant
    variant = copy.deepcopy(change)
    claim = variant[3][1][-1]["claim"]
    if "PartMoved" in claim:
        claim["PartMoved"]["lines"][0] += 1
        yield "wrong move row", variant
        variant = copy.deepcopy(change)
        variant[3][1][-1]["claim"]["PartMoved"]["what"]["place"]["projection"].pop()
        yield "owner as moved operand", variant
    else:
        variant[3][1][-1]["claim"] = {"ItsDropped": {"noun": "Box"}}
        yield "certain drop", variant
        variant = copy.deepcopy(change)
        for _, part in variant[3][0]["reason"]["parts"]:
            for reason in part["causes"]:
                for fork in reason.get("forks", []):
                    fork["along"][1] = fork["along"][0]
        yield "same successor", variant


def main(root):
    groups = json.load(gzip.open(root / "box-calls.json.gz"))
    seen = []
    issues = []
    counts = Counter()
    caught = Counter()
    for key, changes in map(json.loads, gzip.open(root / "mark-pairs.jsonl.gz")):
        page = json.load(gzip.open(root / "pages" / (key + ".json.gz")))
        page["triangles"] = triangles(page)
        for change in changes:
            try:
                result = check(key, page, groups[key], change)
            except Exception as exc:
                import traceback
                issues.append([key, change[2], traceback.format_exc().splitlines()[-3:], str(exc)[:480]])
            else:
                for label, wrong in damage(change):
                    try:
                        check(key, page, groups[key], wrong)
                    except AssertionError:
                        caught[label] += 1
                    else:
                        issues.append([key, change[2], "missed damage", label])
                seen.append(result)
                counts["conditional" if result[-1][0]["present"] else "moved"] += 1
                counts["triangle " + result[2]] += 1
                counts["entrances"] += len(result[-1])
                for record in result[-1]:
                    if record["present"]:
                        counts["checker-only edge" if record["ordinary_switch"] else "ordinary edges"] += 1
    summary = dict(verified=len(seen), programs=len({r[0] for r in seen}), counts=counts, caught=caught, errors=issues)
    (root / "box-exits.json").write_text(json.dumps(summary, ensure_ascii=False, indent=1) + "\n")
    with gzip.GzipFile(root / "box-exits.json.gz", "wb", mtime=0) as dest:
        dest.write(json.dumps(seen, ensure_ascii=False, separators=(",", ":")).encode())
    print(root.name, len(seen), counts, len(issues), "errors")
    for item in issues[:3]:
        print(item[0], str(item[2])[:270])
    return bool(issues)


if __name__ == "__main__":
    sys.exit(max(main(Path(d)) for d in sys.argv[1:]))
