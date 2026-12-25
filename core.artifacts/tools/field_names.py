"""Check each field named on an owner's dot against the compiler's own field list.

A field can be a member instruction, a surviving intact enum with internal
drop glue, or a place behind a lowered Box pointer. Use that pointer to
recover the exact original place. Check the spelling independently from the
scope reason, field by field, then require the actual hover and triangle.
"""
from collections import Counter, defaultdict
import gzip
import html
import json
import math
from pathlib import Path
import re
import sys
from xml.etree import ElementTree as ET

sys.path.insert(0, str(Path(__file__).resolve().parent))
from box_exits import replay, triangles
from drop_census import within, actual
from drop_paths import intact_field


def spelling(printed, label, place, evidence, columns):
    steps = place["projection"]
    assert steps and all(p == "deref" or "field" in p for p in steps)
    fields = [p["field"] for p in steps if isinstance(p, dict)]
    assert printed.startswith(label + ".")
    suffix = [s.removeprefix("r#") for s in printed[len(label) + 1:].split(".")]
    assert len(fields) == len(suffix)
    seen = {}
    for key, labels in evidence:
        if not within(place, key):
            continue
        path = [p for p in key["projection"] if isinstance(p, dict) and "field" in p]
        offset = len(path) - len(labels)
        assert offset >= 0, (key, labels)
        for i, x in enumerate(labels, offset):
            if i >= len(fields) or x is None:
                continue
            assert x.removeprefix("r#") == suffix[i], (printed, label, key, labels)
            seen[i] = "compiler"
    # A lowered address may start at a Box *inside* an outer record.
    # The original projection up to this address still has to agree.
    for key, text in columns:
        if within(key, place) and key != place and key["projection"] and "field" in key["projection"][-1]:
            size = sum(1 for step in key["projection"] if "field" in step)
            assert printed.startswith(text + "."), (printed, text)
            for i in range(size):
                seen.setdefault(i, "verified prefix")
    assert len(seen) == len(fields), (printed, evidence, fields, seen)
    return seen


def printed(claims, lines, name, ty, conditional):
    claim = dict(OldDropped=dict(of=name, noun=ty, conditional=conditional))
    if not any(q["claim"] == claim for q in claims):
        return False
    x = name["text"]
    possible = ([f"If {x} still owns {a} {ty}, that is dropped here." for a in ("a", "an")] if conditional
                else [f"The {ty} that {x} owned is dropped here."])
    return any(phrase in line["text"] for phrase in possible for line in lines)


def tick_shape(tree, dot):
    """On a diverging edge the triangle sits on a tick next to the rail."""
    def xy(node):
        return tuple(float(node.get(v)) for v in ("cx", "cy"))
    tips = []
    for node in tree.iter():
        if (node.get("class") != "tick" or node.get("data-hash") != dot.get("data-hash")
                or not node.get("data-rv-drop")):
            continue
        circle, polygon = node
        assert circle.tag.endswith("circle") and polygon.tag.endswith("polygon")
        if abs(math.dist(xy(circle), xy(dot)) - 14) > .05:
            continue
        style = polygon.get("style")
        assert "--rv-drop-notch" in style
        maybe = "fill: none" in style
        assert node.get("data-rv-drop") == ("maybe" if maybe else "true")
        tips.append("Sometimes" if maybe else "Always")
    shape, = tips
    return shape


def replacement_column(checks, w, t, field):
    """A replacement may introduce a column just in the arm that does the store."""
    dots = [m for m in checks["marks"]["list"] if m["kind"] == "Dot" and m["body"] == t["body"]
            and field in m["on"].get("Column", {}).get("places", [])]
    assert dots
    for m in dots:
        for b, g in m["reason"]["parts"]:
            assert b == t["body"] and g["causes"]
            for r in g["causes"]:
                name = r["data"]["Event"]["what"]["Destruction"]["Old"]["of"]
                c = w["cleanup"][r["fact"]["Cleanup"]]
                assert name["place"] == field == c["place"] and c["replaced"]
                assert any(d["k"] == "DropSite" and d["replace"] and d["place"] == c["whole"]
                           and d["at"] == w["locations"][r["at"]] for d in t["events"])


def replay_field(t, w, c, field, fork, condition, counts):
    paths = [p for _, p in t["move_data"]["paths"] if within(p, field)]
    target = max(paths, key=lambda p: len(p["projection"]))
    at = w["locations"][c["at"]]
    traces = []
    for way, _ in c["inputs"]:
        if "Along" in way:
            entrance = [w["locations"][z] for z in w["edges"][way["Along"]]]
        else:
            assert way == {"Before": c["at"]}
            entrance = None
        checked = replay(t, target, at, entrance, fork, "checked_targets")
        actual = replay(t, target, at, entrance, fork)
        assert checked and all(state == "full" or isinstance(state, tuple) for state, _ in checked)
        assert any(state == "full" for state, _ in checked), (field, target, checked)
        assert condition == any(state != "full" for state, _ in checked), (field, target, checked, condition)
        if condition:
            left, right = fork["along"]
            assert left != right and ("full", left) in checked, (field, fork, checked)
            assert any(state != "full" and via == right for state, via in checked), (field, fork, checked)
        if {state == "full" for state, _ in actual} != {state == "full" for state, _ in checked}:
            assert fork and fork["kind"] == "OrPattern", (target, checked, actual)
            counts["difference on ordinary edges"] += 1
        counts["exact move path" if target == field else "enclosing move path"] += 1
        traces.append(dict(target=target, entrance=entrance, checked=[[s, v, p] for (s, v), p in checked.items()],
                           ordinary=[[s, v, p] for (s, v), p in actual.items()]))
    assert traces
    return traces


def check(page, changes):
    checks = page["checks"]
    tables = {t["body"]: t for t in checks["witnesses"]}
    compiler = {t["body"]: t for t in checks["rustc"]}
    columns = defaultdict(list)
    for m in checks["marks"]["list"]:
        if m["kind"] == "Header":
            col = m["on"]["Column"]
            for p in col["places"]:
                columns[m["body"]].append((p, col["label"]))
    shapes = triangles(page)
    tree = ET.fromstring(page["timeline_panel"])
    svg = {e.get("data-rv-id"): e for e in tree.iter()
           if e.get("data-rv-kind") == "dot"}
    counts, shown = Counter(), []
    for old, before, mid, after in changes:
        assert before and after, (old, mid)
        m, claims, hover = after
        assert m["kind"] == before[0]["kind"] == "Dot"
        assert all(m[k] == before[0][k] for k in ("on", "rows", "body", "state"))
        assert m["falls"] == shapes[mid]
        if before[1:] == after[1:]:
            assert before[0]["falls"] == m["falls"]
            counts["unchanged wording"] += 1
            continue
        lines = json.loads(svg[mid].get("data-rv-details"))["items"]
        flat = html.unescape(svg[mid].get("data-tooltip-text"))
        col = m["on"]["Column"]
        noted = 0
        dropped = set()
        ordered = []
        shape = "Sometimes"
        jumps = []
        for b, group in m["reason"]["parts"]:
            t, w = compiler[b], tables[b]
            for r in group["causes"]:
                if "Member" not in r["fact"]:
                    continue
                event = r["data"]["Event"]
                part = event["what"]["Destruction"]["Part"]
                if not part.get("named"):
                    continue
                assert r["fact"] not in group.get("omitted", [])
                i = r["fact"]["Member"]
                c = w["cleanup"][i]
                assert c["member"] and c["in_parts"] and not c["replaced"]
                assert c["at"] == r["at"] and c["jump"] == r.get("jump")
                at = w["locations"][c["at"]]
                field = c["place"]
                if "intact" in c:
                    assert intact_field(w, t, i)
                    field = c["intact"]["place"]
                    counts["intact"] += 1
                name, ty = part["of"], part["noun"]
                assert name["place"] == field and c["owner"][0] in col["places"]
                if any(q == field for q, _ in columns[b]):
                    replacement_column(checks, w, t, field)
                    counts["replacement-only column"] += 1
                site, = [e for e in t["events"] if e["k"] == "DropSite" and e["at"] == at and not e["replace"]]
                assert site["place"] == c["whole"] and within(c["whole"], field)
                raw = [x for x in t["runtime"] if x["at"] == at and not x["cleanup"] and x["glue"]
                       and x["runtime"][0] in c["blocks"]]
                assert raw and all(actual(t, x) == c["place"] for x in raw), (mid, field, c, raw)
                labels = [(actual(t, e), e["fields"]) for e in raw]
                proof = spelling(name["text"], col["label"], field, labels, columns[b])
                if "intact" not in c:
                    assert all(re.sub(r"(?:\w+::)+", "", e["type"]) == ty for e in raw), (mid, ty, raw)
                condition = part["frequency"] == "Conditional"
                assert condition == bool((c["frequency"] == "Sometimes" and "intact" not in c) or event["may"])
                if condition:
                    assert r.get("forks"), (mid, r)
                    counts["conditional"] += 1
                else:
                    shape = "Always"
                traces = replay_field(t, w, c, field, r.get("forks", [None])[0], condition, counts)
                jumps.append(c["jump"])
                assert printed(claims, lines, name, ty, condition), (mid, part, claims, lines)
                assert name["text"] in flat and ty in flat and "dropped" in flat
                assert not printed([], lines, name, ty, condition)
                assert not printed(claims, [], name, ty, condition)
                assert not printed(claims, lines, dict(name, place={}), ty, condition)
                assert not printed(claims, lines, name, ty, not condition)
                assert not printed(claims, lines, name, "?", condition)
                counts["rejected alterations"] += 5
                noted += 1
                dropped.add(name["text"])
                ordered.append(([v["field"] for v in field["projection"] if "field" in v], name["text"]))
                shown.append([mid, b, i, at, c["jump"], c["blocks"], part, proof, r.get("forks", []), traces])
        assert noted, (mid, claims)
        assert any("OutOfScope" in q["claim"] for q in claims), (mid, claims)
        start = next(i for i, line in enumerate(lines) if col["label"] + " goes out of scope." in line["text"])
        if start:
            # A same-line acquisition still precedes the scope end.
            assert "acquire" in m["events"] and lines[:start] == json.loads(before[2][0][2])["items"][:start]
            counts["earlier acquisition"] += 1
        assert ordered == sorted(ordered)
        names = lines[start + 1:start + 1 + len(ordered)]
        for (_, x), line in zip(ordered, names, strict=True):
            assert x + " " in line["text"] and line["pieces"] == lines[start]["pieces"]
        if shapes[mid] == "Never":
            assert all(z is not None for z in jumps)
            assert all(line.get("heading") == "When ? returns early" for line in lines)
            assert shape == tick_shape(tree, svg[mid])
            counts["exit tick"] += 1
        else:
            assert shape == shapes[mid]
        counts["named occurrences"] += noted
        counts["distinct fields on dots"] += len(dropped)
        counts["several fields" if len(dropped) > 1 else "one field"] += 1
    return dict(counts=counts, records=shown)


def main(root):
    verified, errors, totals = {}, [], Counter()
    for key, changes in map(json.loads, gzip.open(root / "mark-pairs.jsonl.gz")):
        page = json.load(gzip.open(root / "pages" / (key + ".json.gz")))
        try:
            result = check(page, changes)
        except Exception as ex:
            import traceback
            errors.append([key, traceback.format_exc().splitlines()[-4:], str(ex)[:400]])
        else:
            totals.update(result["counts"])
            verified[key] = result
    (root / "field-names.json").write_text(json.dumps(dict(programs=len(verified), counts=totals, errors=errors),
                                                      indent=1, ensure_ascii=False) + "\n")
    with gzip.GzipFile(root / "field-names.json.gz", "wb", mtime=0) as out:
        out.write(json.dumps(verified, ensure_ascii=False).encode())
    print(root.name, len(verified), totals, len(errors), "errors")
    for e in errors[:3]:
        print(e[0], str(e[1])[:210], e[2][:180])
    return bool(errors)


if __name__ == "__main__":
    sys.exit(max(main(Path(x)) for x in sys.argv[1:]))
