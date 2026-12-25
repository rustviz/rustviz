"""Check the complete mark delta against the independently verified replacements.

Input is the folder containing mark-pairs.jsonl.gz and replacements.json.
Each differing mark must have a local reason. Any change to a pre-existing
event, source interval, condition, or other line is an error, apart from
naming the newly known destination of a former anonymous transfer.
"""
import gzip
import json
import sys
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from mark_pairs import canonical, kind
from replacements import causes, event, contains


def updated(old, new, proofs):
    """Compare the column's own identity before checking new addresses."""
    if old == new:
        return
    a, b = old["Column"], new["Column"]
    assert (a["body"], a["label"]) == (b["body"], b["label"])
    assert a["places"] == b["places"][:len(a["places"])]
    for place in b["places"][len(a["places"]):]:
        assert any(p["body"] == b["body"] and p["place"] == place and p["shared"]
                   and p["column_hash"] == b["hash"] and p["primary"] == b["places"][0]
                   for p in proofs), (b, place)


def counts_of(items):
    return Counter(canonical(x) for x in items)


def new_target(a, b, proofs):
    """The noun, source, point, occurrence and all other fields must stay."""
    change = False
    if isinstance(a, dict) and isinstance(b, dict):
        if "New" in a and "Place" in b:
            change = any(h["place"] == b["Place"]["place"] and h["name"] == b["Place"]["text"]
                         and (a["New"]["noun"] or "value") == h["noun"] for h in proofs)
        elif a.keys() == b.keys():
            diff = [k for k in a if a[k] != b[k]]
            if len(diff) == 1:
                change = new_target(a[diff[0]], b[diff[0]], proofs)
    return change


def same_or_extended(before, after, proofs):
    added = counts_of(after) - counts_of(before)
    for raw in (counts_of(before) - counts_of(after)).elements():
        match = next((x for x in added.elements() if new_target(json.loads(raw), json.loads(x), proofs)), None)
        assert match is not None, raw
        added[match] -= 1
    return list(map(json.loads, added.elements()))


def verify(left_id, before, right_id, after, proofs, arrows):
    assert after
    mark, claims, labels = after
    body = mark["body"]
    group = [p for p in proofs if p["body"] == body]
    hits = [p for p in group if p["dot"] == right_id]
    if not before:
        if kind(mark) == "Header":
            assert any(not p["shared"] and p["place"] == mark["on"]["Column"]["places"][0]
                       and p["name"] == mark["on"]["Column"]["label"] for p in group)
            return "expression header"
        if kind(mark) == "Arrow":
            assert any(right_id in p["arrows"] for p in group)
            return "proved arrow"
        if kind(mark) == "Function":
            assert any(m["body"] == body and m["reason"] == mark["reason"] and
                       m["to"] == mark["to"] and m["on"] == mark["on"] for m in arrows)
            return "sign of proved arrow"
        assert kind(mark) == "Dot" and hits and all(not p["shared"] for p in hits)
        return "expression dot"
    old, prior_claims, prior_labels = before
    for key in ("kind", "body", "rows", "state"):
        assert old[key] == mark[key], key
    for key in ("on", "to"):
        updated(old[key], mark[key], proofs)
    if not hits:
        assert left_id == right_id and old["events"] == mark["events"] and old["falls"] == mark["falls"]
        if old["reason"] == mark["reason"]:
            assert (prior_claims, prior_labels) == (claims, labels)
            return "same meaning, column metadata"
    else:
        assert set(old["events"]) | {"acquire", "drop"} == set(mark["events"])
        assert mark["falls"] == "Always"
    assert kind(mark) == "Dot" and group
    assert all(b == body and p.keys() == {"causes"} for m in (old, mark) for b, p in m["reason"]["parts"])
    more = same_or_extended(causes(old, body), causes(mark, body), group)
    added = same_or_extended(prior_claims or [], claims or [], group)
    if not hits:
        assert not more
        if added:
            # Two formerly identical anonymous receipts can now have
            # distinct destinations. All original causes must already
            # have matched one-to-one, including their arms and bytes.
            writes = [c for c in causes(mark, body) if "Give" in event(c).get("Transfer", {})]
            transfers = [event(c)["Transfer"]["Give"] for c in writes]
            assert all(any(new_target(prior, a, group) for prior in prior_claims) for a in added)
            assert len(claims) == len(transfers)
            assert counts_of(a["claim"]["Moves"] for a in claims) == counts_of(
                dict(what=t["from"]["value"], to=t["to"]["value"]) for t in transfers)
            assert len(set(tuple(c["piece"]) for c in writes)) == len(claims)
            pieces = json.loads(labels[0][2])
            assert len({tuple(p["pieces"]) for p in pieces["items"]}) == len(claims)
            return "same transfers, distinct named targets"
        return "same transfer, named target"
    for c in more:
        what = event(c)
        if "Destruction" in what:
            assert any(c["fact"] == {"Cleanup": p["cleanup"]} and c["piece"] == p["piece"] for p in hits)
        elif "Store" in what:
            assert any(what["Store"] in p["receipt"] for p in hits)
        else:
            assert "Transfer" in what and any(c in causes(arrow, body) for arrow in arrows)
    for claim in added:
        assert any(contains(claim, p["place"]) for p in hits), claim
    return "existing dot with replacement"


def run(path):
    summary = json.loads((path / "mark-pairs.json").read_text())
    rec = json.loads((path / "replacements.json").read_text())
    assert not rec["counts"].get("error")
    counts, errors = Counter(), []
    for raw in gzip.open(path / "mark-pairs.jsonl.gz"):
        key, diffs = json.loads(raw)
        proofs = rec["records"].get(key, [])
        arrows = [b[0] for _, a, _, b in diffs if not a and b and kind(b[0]) == "Arrow"]
        for diff in diffs:
            try:
                counts[verify(*diff, proofs, arrows)] += 1
            except (AssertionError, KeyError, IndexError, ValueError, TypeError) as ex:
                import traceback
                errors.append([key, diff[0], diff[2], traceback.extract_tb(ex.__traceback__)[-1].lineno, str(ex)])
    assert counts.total() + len(errors) == sum(summary.get(k, [0])[0] for k in ("paired", "added", "removed"))
    result = dict(counts=counts, errors=errors)
    (path / "replacement-marks.json").write_text(json.dumps(result, indent=1, ensure_ascii=False) + "\n")
    print(path.name, counts, "unexplained", len(errors))
    assert not errors


if __name__ == "__main__":
    run(Path(sys.argv[1]))
