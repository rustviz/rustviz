"""Where does each surviving boxed field's normal drop appear on the page?

Use field paths replayed by box_parts.py. Follow the exact compiler place
on its entrance, including a separate field column, a sibling on the
owner's dot and a pair of drops of the same type. Report duplicate-looking
and hidden drops as separate findings.
"""
import gzip
import html
import json
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path
from xml.etree import ElementTree

sys.path.insert(0, str(Path(__file__).resolve().parent))
from box_exits import replay, triangles
from drop_census import within


def compact(data):
    return json.dumps(data, sort_keys=True, separators=(",", ":"))


def visible(claims, text, noun, conditional):
    if not noun:
        return False
    kind = "DroppedIfThere" if conditional else "ItsDropped"
    if not any(q["claim"].get(kind, {}).get("noun") == noun for q in claims):
        return False
    if conditional:
        return any(f"If it still owns {a} {noun}, that is dropped here." in text for a in ("a", "an"))
    return f"The {noun} it owns is dropped here." in text


def visit(page, calls, changes):
    counts, ordinary = Counter(), []
    bodies = {t["body"]: t for t in page["checks"]["rustc"]}
    tables = {t["body"]: t for t in page["checks"]["witnesses"]}
    cells = page["checks"]["marks"]
    marks = {mid: cells["list"][index] for mid, index in cells["elements"]}
    text = {e.get("data-rv-id"): html.unescape(e.get("data-tooltip-text", ""))
            for e in ElementTree.fromstring(page["timeline_panel"]).iter() if e.get("data-rv-kind") == "dot"}
    shapes = triangles(page)
    observed = defaultdict(list)
    for mid in text:
        m = marks[mid]
        for body, group in m["reason"]["parts"]:
            for r in group["causes"]:
                if {"Member", "Cleanup", "FieldEnd"} & r["fact"].keys():
                    table = tables[body]
                    at = table["locations"][r["at"]]
                    observed[body, tuple(at), r.get("jump")].append((mid, r))
    outcomes, multiple, missing, shown = {}, defaultdict(list), [], set()
    for call in calls:
        body, origin, jump = call["body"], tuple(call["origin"]), call["jump"]
        causes = observed[body, origin, jump]
        key = body, origin, jump, call["owner"]["local"]
        for d in call["drops"]:
            ident = key + (d["block"],)
            if ident in outcomes:
                assert d == outcomes[ident][0]
                continue
            chosen = []
            for mid, r in causes:
                fact, event = r["fact"], r["data"]["Event"]
                what = event["what"]
                if "Member" in fact:
                    data = what["Destruction"]["Part"]
                    if data["of"]["place"] != d["field"]:
                        continue
                    chosen.append((1, mid, "member", data["noun"], data["frequency"] == "Conditional", r))
                elif "Leaves" in what:
                    leave = what["Leaves"]
                    if "FieldEnd" in fact:
                        if (leave["part"] or {}).get("place") != d["field"]:
                            continue
                        label, score = "field", 0
                    else:
                        item = tables[body]["cleanup"][fact["Cleanup"]]
                        if item["place"] != d["field"] or d["block"] not in item["blocks"]:
                            continue
                        label, score = "scope", 2
                    fate = leave["then"]
                    if fate == "IfPresent":
                        chosen.append((score, mid, label, leave["noun"], True, r))
                    elif isinstance(fate, dict) and "Dropped" in fate:
                        chosen.append((score, mid, label, fate["Dropped"]["noun"], False, r))
            if not chosen:
                missing.append([ident, d])
                outcomes[ident] = [d, None]
                counts["no direct claim"] += 1
                continue
            _, mid, label, noun, conditional, reason = min(chosen, key=lambda x: x[0])
            event = reason["data"]["Event"]
            ty = re.sub(r"(?:\w+::)+", "", d["ty"])
            assert noun in (ty, ty.split("<")[0]), (mid, noun, ty)
            if conditional:
                fork, = reason["forks"]
                assert not fork["entering"]
                left, right = fork["along"]
                assert left != right
                ways = {}
                for edge in call["gates"]:
                    ways.update(replay(bodies[body], d["nearest"], list(origin), edge, fork))
                empty = [route for (at, via), route in ways.items() if isinstance(at, tuple) and via == right]
                assert empty, (mid, fork, ways)
                if ("full", left) not in ways:
                    # A false edge may select the other match arm for NLL.
                    # Prove both checked outcomes and both ordinary paths.
                    t = bodies[body]
                    block = t["blocks"][fork["at"]]
                    assert [left, 0] not in block["targets"] and [left, 0] in block["checked_targets"]
                    checked = {}
                    for edge in call["gates"]:
                        checked.update(replay(t, d["nearest"], list(origin), edge, fork, "checked_targets"))
                    assert ("full", left) in checked and any(isinstance(at, tuple) and via == right
                                                            for at, via in checked)
                    full = next(path for (at, _), path in ways.items() if at == "full")
                    moved = empty[0]
                    i = next(i for i, (a, b) in enumerate(zip(full, moved)) if a != b)
                    assert i and full[i - 1] == moved[i - 1]
                    successors = t["blocks"][full[i - 1]]["targets"]
                    assert [full[i], 0] in successors and [moved[i], 0] in successors
                    ordinary.append([mid, fork, checked["full", left], full, moved])
                    counts["ordinary switch behind a pattern"] += 1
                counts["opposite successors"] += 1
            assert conditional == (d["frequency"] == "Sometimes"), (mid, conditional, d)
            claims, line = page["claims"][mid], text[mid]
            assert visible(claims, line, noun, conditional), (mid, noun, line)
            assert not visible([], line, noun, conditional)
            assert not visible(claims, line.replace(noun, "?"), noun, conditional)
            assert not visible(claims, line, noun, not conditional)
            assert not visible(claims, line, "?", conditional)
            counts["rejected caption mutations"] += 4
            assert shapes[mid] == marks[mid]["falls"], mid
            if label == "field":
                assert d["field"] in marks[mid]["on"]["Column"]["places"]
            if not event["when"]:
                assert shapes[mid] in (["Always", "Sometimes"] if conditional else ["Always"])
            counts[label] += 1
            multiple[mid, compact(noun), conditional].append(ident)
            shown.add(mid)
            outcomes[ident] = [d, mid, label, reason.get("forks", [])]
    for old, a, new, b in changes:
        assert a and b and old == new
        m = b[0]
        assert m["kind"] == "Dot" and all(m[k] == a[0][k] for k in ("rows", "on", "events", "body"))
        assert m["falls"] == shapes[new]
        if a[1:] == b[1:]:
            counts["retained caption"] += 1
            assert a[0]["falls"] == m["falls"]
            continue
        counts["new caption"] += 1
        if new in shown:
            continue
        scopes = [(body, cause) for body, part in m["reason"]["parts"] for cause in part["causes"]
                  if "Leaves" in cause["data"].get("Event", {}).get("what", {})]
        assert any(q["claim"].get("OutOfScope") for q in b[1])
        assert "goes out of scope." in text[new]
        assert not any("ItsDropped" in q["claim"] or "DroppedIfThere" in q["claim"] for q in b[1])
        assert any(call["body"] == body and call["jump"] == reason.get("jump") and
                   call["origin"] == tables[body]["locations"][reason["at"]] and
                   any(within(p, call["owner"]) or within(call["owner"], p) for p in m["on"]["Column"]["places"])
                   for body, reason in scopes for call in calls), new
        assert m["falls"] == "Never" and "dropped" not in text[new], (new, text[new])
        counts["scope only"] += 1
    merged = [[mid, text[mid], ids] for (mid, noun, cond), ids in multiple.items() if len(ids) > 1]
    return dict(counts=counts, ordinary=ordinary, records=[[k, *v] for k, v in outcomes.items()], merged=merged, missing=missing)


def main(root):
    data = json.load(gzip.open(root / "box-parts.json.gz"))
    changes = dict(map(json.loads, gzip.open(root / "mark-pairs.jsonl.gz")))
    stats = Counter()
    checked, issues, merged, missing = {}, [], [], []
    for k in sorted(set(changes) | data.keys()):
        page = json.load(gzip.open(root / "pages" / (k + ".json.gz")))
        try:
            result = visit(page, data.get(k, []), changes.get(k, []))
        except Exception as exc:
            import traceback
            issues.append([k, traceback.format_exc().splitlines()[-4:], str(exc)[:230]])
        else:
            checked[k] = result
            stats.update(result["counts"])
            merged.extend([k, *r] for r in result["merged"])
            missing.extend([k, *r] for r in result["missing"])
    report = dict(programs=len(checked), counts=stats, merged=merged, missing=missing, errors=issues)
    (root / "box-part-marks.json").write_text(json.dumps(report, ensure_ascii=False, indent=1) + "\n")
    with gzip.GzipFile(root / "box-part-marks.json.gz", "wb", mtime=0) as dest:
        dest.write(json.dumps(checked, ensure_ascii=False, separators=(",", ":")).encode())
    print(root.name, stats, len(merged), "merged", len(missing), "missing", len(issues), "errors")
    for key, trace, issue in issues[:4]:
        print(key, trace[0:2], issue)
    return bool(issues or missing)


if __name__ == "__main__":
    sys.exit(max(main(Path(d)) for d in sys.argv[1:]))
