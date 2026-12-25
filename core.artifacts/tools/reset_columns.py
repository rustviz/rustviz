"""Verify transferred statements, removed field columns and unchanged mark identities."""
from collections import Counter
import gzip
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from drop_census import actual, within
from box_replacements import traces


def canonical(mark, bodies):
    if isinstance(mark, list):
        return [canonical(x, bodies) for x in mark]
    if not isinstance(mark, dict):
        return mark
    if list(mark) == ["Cleanup"]:
        return {"Cleanup": bodies[mark["Cleanup"]]}
    return {k: canonical(x, bodies) for k, x in mark.items() if k != "hash"}


def key(x):
    return json.dumps(x, ensure_ascii=False, sort_keys=True)


def causes(m):
    return [r for b, g in m["reason"]["parts"] for r in g["causes"]]


def run(before, root):
    counts, errors, rows = Counter(), [], {}
    for k, changes in map(json.loads, gzip.open(root / "mark-pairs.jsonl.gz")):
        def page(folder):
            return json.load(gzip.open(folder / "pages" / (k + ".json.gz")))
        def fields(q):
            return {w["body"]: w["cleanup"] for w in q["checks"]["witnesses"]}
        old, new = page(before), page(root)
        tables = {w["body"]: w for w in new["checks"]["witnesses"]}
        raw = {w["body"]: w for w in new["checks"]["rustc"]}
        l, r = fields(old), fields(new)
        removed = [b for x, b, y, a in changes if not a and b[0]["kind"] == "Dot"]
        old_columns = [(b[0]["body"], b[0]["on"]["Column"]["places"]) for b in removed]
        code = Counter()
        for x, b, y, a in changes:
            try:
                if not (a and b):
                    m, claims, h = a or b
                    body = m["body"]
                    kind = m["kind"]
                    if isinstance(kind, dict) and "CodeWord" in kind:
                        # A field label in a struct literal can lose a
                        # colour when its replacement-only column goes.
                        if a:
                            assert m["on"] is None and body is None
                        else:
                            col = m["on"]["Column"]
                            assert col["body"] == body and (body, col["places"]) in old_columns
                        assert not m["reason"]["parts"]
                        code[key(dict(m, on=None, body=None))] += 1 if a else -1
                        counts["added token" if a else "removed token"] += 1
                        continue
                    if isinstance(kind, dict) and list(kind) == ["Line"]:
                        kind = "Line"
                    assert not a and kind in ("Header", "Line", "Dot")
                    col = m["on"]["Column"]
                    assert (body, col["places"]) in old_columns
                    counts["removed " + kind] += 1
                    if kind != "Dot":
                        continue
                    claim, = claims
                    original = claim["claim"]["OldDropped"]
                    part = original["of"]["place"]
                    assert part in col["places"] and original["of"]["text"] == col["label"]
                    c, = causes(m)
                    t, w = raw[body], tables[body]
                    candidates = [(mid, after) for _, _, mid, after in changes if after and after[0]["body"] == body
                                  and after[0]["kind"] == "Dot" and claim in after[1]]
                    (mid, (dot, labels, texts)), = [z for z in candidates if c in causes(z[1][0])]
                    assert c["data"]["Event"]["what"]["Destruction"]["Old"]["of"]["place"] == part
                    cleanup = w["cleanup"][c["fact"]["Cleanup"]]
                    at = w["locations"][c["at"]]
                    site, = [e for e in t["events"] if e["k"] == "DropSite" and e["at"] == at and e["replace"]]
                    parent = site["place"]
                    assert cleanup["place"] == part and cleanup["whole"] == parent and cleanup["replaced"]
                    assert parent != part and within(parent, part)
                    if parent not in dot["on"]["Column"]["places"]:
                        assert any(within(q, parent) and parent["projection"][len(q["projection"]):] == ["deref"]
                                   for q in dot["on"]["Column"]["places"])
                        assert any(z["data"]["Event"]["what"].get("Store", {}).get("Into", {}).get("what", {}).get("place") == parent
                                   for z in causes(dot))
                    assert any(actual(t, z) == part and z["glue"] and z["at"] == at and not z["cleanup"]
                               and z["runtime"][0] in cleanup["blocks"] for z in t["runtime"])
                    assert any(w["locations"][z["at"]] == site["normal"] and
                               "Store" in z["data"].get("Event", {}).get("what", {}) for z in causes(dot))
                    assert any(e["k"] == "Assignment" and e["at"] == site["normal"] and e["place"] == parent
                               for e in t["events"])
                    assert texts[0][1].find(h[0][1]) >= 0
                    index = labels.index(claim)
                    assert index < len(labels) - 1
                    assert json.loads(texts[0][2])["items"][index]["text"] == h[0][1]
                    assert all("OldDropped" in item["claim"] for item in labels[:index])
                    possible = original["conditional"]
                    path = traces(t, part, at, c.get("forks", [None])[0], {False, True} if possible else {True})
                    counts["conditional" if possible else "always"] += 1
                    rows.setdefault(k, []).append([x, mid, claim, at, site["normal"], path])
                elif a[1:] == b[1:]:
                    body = a[0]["body"]
                    assert canonical(b[0], l.get(body, [])) == canonical(a[0], r.get(body, []))
                    counts["column or cleanup index only"] += 1
                else:
                    assert a[0]["kind"] == b[0]["kind"] == "Dot"
                    assert a[0]["rows"] == b[0]["rows"]
                    kept = lambda marks: [label for label in marks[1] if "OldDropped" not in label["claim"]]
                    assert kept(a) == kept(b)
                    counts["updated drop claim"] += 1
            except Exception:
                import traceback
                errors.append([k, x, y, traceback.format_exc().splitlines()[-3:]])
        if any(code.values()):
            errors.append([k, "token mismatch", dict(code)])
    (root / "reset-columns.json").write_text(json.dumps(dict(counts=counts, errors=errors, records=rows),
                                                        indent=1, ensure_ascii=False) + "\n")
    print(root.name, counts, len(errors), "errors", str(errors[:1])[:290])
    assert not errors


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
