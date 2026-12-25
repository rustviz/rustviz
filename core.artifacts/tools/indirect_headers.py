"""Check the exact identity of a reference and of the field behind it.

Join the byte range, an E0507 probe, the raw replacement, and a formerly
empty header. Two writes with the same spelling still need distinct
identities. Reject any changed mark without this evidence.
"""
import copy
import gzip
import html
import json
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from drop_census import underline


def check(h, test, raw, source, record, rows):
    left_id, before, right_id, after = record
    assert left_id == right_id and left_id.startswith("hdr:")
    assert not before[1] and before[2] == [["header", None, None]]
    m, claims, hover = after
    assert m["kind"] == before[0]["kind"] == "Header"
    assert {k: v for k, v in m.items() if k != "reason"} == {
        k: v for k, v in before[0].items() if k != "reason"}
    assert m["on"] == before[0]["on"] and m["body"] == h["body"]
    assert h["primary"] == h["place"] and m["on"]["Column"]["places"] == [h["place"]]
    assert m["on"]["Column"]["hash"] == h["column_hash"]
    holder = dict(local=h["place"]["local"], projection=[])
    v = raw["vars"][holder["local"]]
    assert v["ref"] and not v["immutable_ref"] and not v["user"]
    assert h["place"]["projection"][0] == "deref"
    drop, = [e for e in raw["events"] if e["k"] == "DropSite" and e["place"] == h["place"]
             and e["at"] == h["at"] and e["replace"] and e["normal"]]
    lo, hi = h["piece"]
    assignment = source[lo:hi].decode()
    assert assignment == h["assignment"] and assignment.startswith(h["left"])
    assert test["left"] == h["left"]
    assert test["agreed"] and len(test["errors"]) == 1 and test["errors"][0][0] == "E0507"
    a, b = test["span"]
    assert b - a == len(test["left"].encode()) and any(a <= x < y <= b for x, y, _ in test["errors"][0][2])
    (body, reason), = m["reason"]["parts"]
    assert body == raw["body"] == m["body"]
    cause, = reason["causes"]
    start, end = cause["piece"]
    assert start == lo and source[start:end].decode() == h["left"]
    origin = cause["data"]["Rule"]["Declaration"]
    assert claims == [{"claim": {"Declared": origin}}]
    through = origin["what"]
    target = origin["rule"]["BehindReference"]["target"]
    assert through["place"] == holder and target["place"] == drop["place"]
    assert target["text"] == test["name"] == h["name"]
    # A tuple or field suffix is part of the destination. Stop at
    # the receiver that supplied the address.
    left = h["left"]
    root = left[1:] if left.startswith("*") else re.sub(r"(?:\.[\w]+)+$", "", left)
    assert root and root != left and root == through["text"], (left, root, through)
    term = target["text"]
    if term.startswith("what "):
        term = "What " + term[5:]
    expected = term + " can’t be moved out through " + root + "."
    (kind, label, details), = hover
    assert kind == "header" and html.unescape(label) == expected, (expected, hover)
    piece = underline(source, rows, [start, end])
    assert piece and json.loads(details) == dict(pieces=[piece], items=[dict(text=expected, pieces=[1])])
    return [left_id, start, end, h["place"], holder, h["at"], expected]


def damaged(record):
    # Change the receiver or target in both the typed cause and the
    # claim, so simple agreement between the two cannot catch the error.
    for swap_target in (False, True):
        bad = copy.deepcopy(record)
        m, claims, _ = bad[3]
        rule = m["reason"]["parts"][0][1]["causes"][0]["data"]["Rule"]["Declaration"]
        name = rule["rule"]["BehindReference"]["target"] if swap_target else rule["what"]
        name["place"]["local"] += 1
        claims[0]["claim"]["Declared"] = rule
        yield bad
    bad = copy.deepcopy(record)
    bad[3][0]["reason"]["parts"][0][1]["causes"][0]["piece"][0] += 1
    yield bad
    bad = copy.deepcopy(record)
    bad[3][2][0][1] = ""
    yield bad
    bad = copy.deepcopy(record)
    bad[3][2][0][2] = "{}"
    yield bad


def main(root, index, tests):
    expected = json.load(open(index / "replacements.json"))["records"]
    probes = json.load(open(tests))
    sources = json.load(open(root / "sources.json"))
    targets = {(k, h["body"], json.dumps(h["place"], sort_keys=True)): h
               for k, rs in expected.items() for h in rs if not h["shared"] and k in sources}
    checked = []
    errors = []
    rejected = 0
    for k, changes in map(json.loads, gzip.open(root / "mark-pairs.jsonl.gz")):
        page = json.load(gzip.open(root / "pages" / (k + ".json.gz")))
        for item in changes:
            try:
                m = item[3][0]
                h = targets.pop((k, m["body"], json.dumps(m["on"]["Column"]["places"][0], sort_keys=True)))
                test, = [z for z in probes if z["program"] == k and z["mark"] == h["dot"]]
                t, = [t for t in page["checks"]["rustc"] if t["body"] == m["body"]]
                src, rows = Path(sources[k]).read_bytes(), page["checks"]["rows"]
                rec = check(h, test, t, src, item, rows)
                for changed in damaged(item):
                    try:
                        check(h, test, t, src, changed, rows)
                    except AssertionError:
                        rejected += 1
                    else:
                        raise AssertionError("altered header accepted")
            except Exception as exc:
                import traceback
                errors.append([k, item[0], traceback.format_exc().splitlines()[-3:], str(exc)[:180]])
            else:
                checked.append([k, *rec])
    out = dict(verified=len(checked), programs=len({i[0] for i in checked}), rejected=rejected, records=checked,
               errors=errors, missing=[list(k) for k in targets])
    (root / "indirect-headers.json").write_text(json.dumps(out, indent=1, ensure_ascii=False) + "\n")
    print(root.name, len(checked), "checked", len(errors), "errors", len(targets), "missing")
    for e in errors[:3]:
        print(e[0], str(e[2])[:270])
    return bool(errors or targets)


if __name__ == "__main__":
    sys.exit(main(*map(Path, sys.argv[1:])))
