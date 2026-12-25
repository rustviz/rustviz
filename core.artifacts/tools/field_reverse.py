"""Match each change in the reverse drop census to an exact field or method.

Keep the original failures. The original reader understands only Cleanup
and Member. FieldEnd is a separate occurrence on the sibling's own column.
"""
import sys
import json
import gzip
from pathlib import Path
from collections import Counter
from xml.etree import ElementTree


def read(root, name):
    return json.load(gzip.open(root / (name + ".json.gz")))


def proof(y, q, verified):
    b, bb, op, line, target, _, label, controls = y[:8]
    w, = [z for z in q["checks"]["witnesses"] if z["body"] == b]
    t, = [z for z in q["checks"]["rustc"] if z["body"] == b]
    marks = q["checks"]["marks"]
    results = []
    if op == "Box":
        block, = [x for x in t["runtime_graph"] if not x["cleanup"] and x["bb"] == bb]
        assert block["box"] and block["op"] == "box"
        assert any(w["cleanup"][i]["destructor"] and w["cleanup"][i]["place"] == target
                   and bb in w["cleanup"][i]["blocks"] for i, *_ in controls)
        return [["allocation", block["at"]]]
    raw, = [e for e in t["runtime"] if not e["cleanup"] and e["runtime"][0] == bb]
    for mid, body, idx, at, jump, blocks, part, *_ in verified["records"]:
        if b == body and bb in blocks:
            assert target == part["of"]["place"] and at == raw["at"]
            results.append(["named member", mid, idx, jump])
    if results:
        return results
    for mid, i in marks["elements"]:
        m = marks["list"][i]
        if m["body"] != b or m["kind"] != "Dot" or target not in m["on"]["Column"]["places"]:
            continue
        for body, group in m["reason"]["parts"]:
            for r in group["causes"]:
                if body != b or "FieldEnd" not in r["fact"] or w["locations"][r["at"]] != raw["at"]:
                    continue
                value = r["data"]["Event"]["what"]["Leaves"]
                assert value["part"]["place"] == target
                cases = [w["cleanup"][j] for j, _, _, _, _, jump in controls
                         if r.get("jump") == jump and w["cleanup"][j]["place"] == target]
                assert cases and all(bb in c["blocks"] and c["at"] == r["at"] for c in cases)
                if value["then"] == "None":
                    # A move of the payload can leave the enum with
                    # no remaining drop, even in an open ladder.
                    for c in cases:
                        assert c["frequency"] == "Never" and c["moves"]
                        for point, row in c["moves"]:
                            slots = [t["move_data"]["paths"][i][1] for pt, i, dummy in t["move_data"]["moves"]
                                     if pt == point and not dummy]
                            assert slots and any(p["local"] == target["local"] and p != target
                                                 and p["projection"][:len(target["projection"])] == target["projection"]
                                                 for p in slots)
                    assert not any("DroppedIfThere" in item["claim"] or "ItsDropped" in item["claim"]
                                   for item in q["claims"][mid])
                    results.append(["no payload", mid, r["fact"], cases[0]["moves"]])
                    continue
                conditional = value["then"] == "IfPresent"
                assert conditional == all(c["frequency"] == "Sometimes" for c in cases)
                claim = {"DroppedIfThere" if conditional else "ItsDropped": {"noun": value["noun"]}}
                assert any(e["claim"] == claim for e in q["claims"][mid])
                svg, = [e for e in ElementTree.fromstring(q["timeline_panel"]).iter() if e.get("data-rv-id") == mid]
                assert "dropped here" in svg.get("data-tooltip-text") and value["noun"] in svg.get("data-tooltip-text")
                if conditional:
                    assert r.get("forks")
                results.append(["field end", mid, r["fact"], r.get("jump")])
    return results


def compare(a, b):
    old, new = (read(root, "drop-census-records") for root in (a, b))
    fields = read(b, "field-names")
    assert old.keys() == new.keys()
    count, records, errors = Counter(), {}, []
    for k in old:
        page = None
        for x, y in zip(old[k], new[k], strict=True):
            assert x[:6] == y[:6]
            count["compared"] += 1
            if x[6] == y[6]:
                continue
            if page is None:
                page = read(b / "pages", k)
            try:
                answer = proof(y, page, fields[k])
                assert answer
            except Exception:
                import traceback
                errors.append([k, y[:7], traceback.format_exc().splitlines()[-3:]])
                continue
            records.setdefault(k, []).append(dict(before=x, after=y, proof=answer))
            count["changed"] += 1
            count[" / ".join([x[6], y[6], answer[0][0]])] += 1
    result = dict(programs=len(records), counts=count, errors=errors, records=records)
    (b / "field-reverse.json").write_text(json.dumps(result, indent=1, ensure_ascii=False) + "\n")
    print(b.name, count, len(errors), "errors", errors[:1])
    return bool(errors)


if __name__ == "__main__":
    sys.exit(compare(*map(Path, sys.argv[1:])))
