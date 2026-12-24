"""Explain the original branch comparison using rustc's two drop sites.

Keep the independent result in format-pairs.json. Require the mapping of
the binding, both closing braces, loan identity at each drop, and every
changed element. The line after the entire statement still starts at
the final brace. It would be incorrect to swap those rows globally.
"""

from collections import Counter
import sys, gzip, json
from pathlib import Path

oracle, pages, out = map(Path, sys.argv[1:])
sys.path.insert(0, str(oracle))
import invariance

name = "p4_3_if_else_guard_certainty"


def read(which):
    path = name + "_" + which
    doc = json.load(gzip.open(pages / "pages" / (path + ".json.gz")))
    source = (oracle / "generated/pairs" / (path + ".rs")).read_text()
    (raw,) = [r for r in doc["checks"]["rustc"] if r["name"] == "f"]
    b = raw["body"]
    (w,) = [r for r in doc["checks"]["witnesses"] if r["body"] == b]
    (i,) = [j for j, r in enumerate(w["releases"]) if r["cause"]["drop"] is not None]
    release = w["releases"][i]
    holder = release["cause"]["drop"]
    (h,) = raw["vars"][holder]["names"]
    assert h["name"] == "_guard"
    at = w["locations"][release["from"]]
    site = raw["sites"]["bb%d[%d]" % tuple(at)]
    row = site["line"]
    assert source.splitlines()[row - 1].strip().startswith("}")
    events = [ev for ev in raw["events"] if ev["at"] == at]
    assert any(ev["k"] == "DropSite" and ev["drop_live"] for ev in events)
    assert any(
        ev["k"] == "LoanEnd" and ev["loan"] == release["loan"] and not ev["imaginary"]
        for ev in events
    )
    (drops,) = [
        c
        for c in w["cleanup"]
        if c["at"] == release["from"] and c["place"]["local"] == h["place"]["local"]
    ]
    assert drops["frequency"] == "Always"
    marks = doc["checks"]["marks"]
    ends = []
    for mid, j in marks["elements"]:
        for body, m in marks["list"][j]["reason"]["parts"]:
            if body != b:
                continue
            for cause in m["causes"]:
                if cause["fact"] != {"End": i}:
                    continue
                assert not cause["data"]["Event"]["may"]
                assert f"@L{row}:" in mid
                ends.append(mid)
    assert len(ends) == 3
    return source, dict(
        body=b,
        binding=h["source"]["line"],
        local=holder,
        drop=row,
        loan=release["loan"],
        at=at,
        marks=ends,
    )


src, a = read("orig")
dest, b = read("trans")
rewritten, meta = invariance.transform_prop4_if_else(src)
assert rewritten.strip() == dest.strip()
assert meta["line_map"][a["binding"]] == b["binding"]
assert a["drop"] == meta["b_span"][1] + 1 and b["drop"] == meta["a_span"][1] + 1
diff = json.load(open(out / "format-pairs.json"))[name]["branch"]
assert diff["n_only_orig"] == len(diff["only_orig"]) and diff["n_only_trans"] == len(
    diff["only_trans"]
)
assert not {"columns", "n_rows"} & diff.keys()


def element(item):
    return json.dumps(item, ensure_ascii=False)


def changed_by_drop(mark):
    k, left, right, row, other, *data, text = mark
    assert k in ("dot", "arrow", "seg_in")
    assert left[0] in ["value", "_guard"]
    assert other is None
    if row == a["drop"]:
        row = b["drop"]
    else:
        assert row in (None, b["binding"]) and ("L%d" % a["drop"]) in text
        text = text.replace("L%d" % a["drop"], "L%d" % b["drop"])
    return [k, left, right, row, other, *data, text]


assert Counter(element(changed_by_drop(m)) for m in diff["only_orig"]) == Counter(
    map(element, diff["only_trans"])
)
proof = {
    "input": name,
    "first": a,
    "second": b,
    "ordinary map": meta["line_map"],
    "explained": len(diff["only_orig"]),
    "comparison": diff["cause"],
}
(out / "brace-drops.json").write_text(
    json.dumps(proof, sort_keys=True, indent=2) + "\n"
)
print(
    name,
    proof["comparison"],
    proof["explained"],
    "differences follow compiler drop from",
    a["drop"],
    "to",
    b["drop"],
)
