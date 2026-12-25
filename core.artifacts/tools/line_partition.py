"""Check regrouping with multiple loan witnesses and disconnected paths.

joined_hovers checks simple concatenation. Here each interval is a unit.
Rebuild every new caption and hit path from the corresponding old records.
Require positive evidence before accepting a split or a new alternative.
"""

from collections import defaultdict, Counter, deque
from concurrent.futures import ProcessPoolExecutor
from dataclasses import dataclass
from pathlib import Path
from xml.etree.ElementTree import fromstring
import json, os, sys

sys.path.insert(0, str(Path(__file__).parent))
from joined_hovers import ink, key, load, at
from line_continuity import graph, follow


@dataclass
class Stroke:
    mid: str
    intervals: list
    claim: list
    path: list
    gap: object


def records(page):
    m = page["checks"]["marks"]
    ids = dict(m["elements"])
    tables = page["checks"]["witnesses"]
    witnesses = {w["body"]: w for w in tables}
    paths = graph(tables)
    strokes = {}
    other = Counter()
    visible = Counter()
    for el in fromstring(page["timeline_panel"]).iter():
        mid = el.get("data-rv-id")
        if not mid or mid not in ids:
            continue
        item = m["list"][ids[mid]]
        kind = el.get("data-rv-kind")
        if kind not in ("line", "branch_line"):
            other[key((mid, el.attrib))] += 1
            continue
        assert mid not in strokes
        parts = list(ink(el))
        assert parts, mid
        visible.update(parts)
        [(body, reason)] = item["reason"]["parts"]
        causes = reason["causes"]
        _, err = follow(paths, body, kind == "branch_line", causes)
        start, end = item["rows"]
        attr = {
            k: v
            for k, v in el.attrib.items()
            if k
            not in ("data-rv-id", "data-rv-line", "data-rv-line-end", "data-rv-site")
        }
        base = {k: v for k, v in item.items() if k not in ("reason", "rows")}
        identity = key((body, base, attr))
        seq = []
        for c in causes:
            a, b = c["interval"]
            assert start == a and a < b, (mid, c["interval"], start)
            start = b
            at(witnesses[body], c)
            seq.append((identity, key(c)))
        assert start == end
        targets = [
            child.get("points").split()
            for child in el
            if "transparent" in child.get("style", "")
        ]
        claims = page["claims"].get(mid, [])
        assert len(claims) == len(targets) == int(bool(el.get("data-tooltip-text"))), (
            mid,
            claims,
        )
        strokes[mid] = Stroke(mid, seq, claims, targets[0] if targets else [], err)
    for mid, num in ids.items():
        if mid not in strokes:
            other[key((mid, m["list"][num], page["claims"].get(mid)))] += 1
    return strokes, other, visible


def prepend(seq, q):
    if not seq or seq[-1] != q:
        seq.append(q)


def chain(parts):
    points = []
    for s in parts:
        assert not points or s.path[0] == points[-1], s.mid
        points.extend(s.path[1:] if points else s.path)
    return points


def statements(parts):
    """Form the ordered union of whole claims, including all loan numbers."""
    original = []
    chosen = None
    for p in parts:
        for sentence in p.claim:
            meta = {k: v for k, v in sentence.items() if k not in ("claim", "also")}
            if chosen is None:
                chosen = meta
            assert meta == chosen
            for claim in [sentence["claim"], *sentence.get("also", [])]:
                if claim not in original:
                    original.append(claim)
    if not original:
        return []
    if len(original) > 1:
        # These additional witnesses must differ solely in which loan
        # proves a particular state. Compare all names and projections.
        def subject(claim):
            [tag] = claim
            field = {"IsBorrowing": "loans", "Borrowed": "loan", "Reserved": "loan"}[
                tag
            ]
            assert field in claim[tag], claim
            return (tag, {k: v for k, v in claim[tag].items() if k != field})

        assert all(subject(o) == subject(original[0]) for o in original)
    result = dict(chosen, claim=original[0])
    if len(original) > 1:
        result["also"] = original[1:]
    return [result]


def compare(job):
    name, p, q = job
    a, b = load(p), load(q)
    for k in ("height", "code_panel"):
        assert a[k] == b[k], (k, name)
    for k in a["checks"].keys() | b["checks"].keys():
        if k != "marks":
            assert a["checks"][k] == b["checks"][k], (k, name)
    old, first, ink1 = records(a)
    new, last, ink2 = records(b)
    assert first == last and ink1 == ink2, (name, "other marks or segments")
    origins = defaultdict(deque)
    for s in old.values():
        for e in s.intervals:
            origins[e].append(s.mid)
    incoming = defaultdict(list)
    outgoing = defaultdict(list)
    stats = Counter(
        pages=1, before=len(old), after=len(new), visible=sum(ink1.values())
    )
    for s in new.values():
        assert s.gap is None, (name, s.mid, s.gap)
        for e in s.intervals:
            assert origins[e], (name, s.mid, "interval not on original")
            oid = origins[e].popleft()
            prepend(incoming[s.mid], oid)
            prepend(outgoing[oid], s.mid)
            stats["intervals"] += 1
    assert not any(origins.values()), (name, "lost interval")
    targets = {}
    joins = []
    splits = []
    for oid, s in old.items():
        ids = outgoing[oid]
        if len(ids) == 1:
            assert s.gap is None, (name, oid, "remains disconnected")
            continue
        parts = [new[mid] for mid in ids]
        assert s.gap is not None and all(incoming[mid] == [oid] for mid in ids), (
            name,
            oid,
            ids,
        )
        assert s.intervals == [e for p in parts for e in p.intervals]
        assert s.path == chain(parts) and all(p.claim == s.claim for p in parts)
        splits.append((name, oid, ids, s.gap))
        stats["split"] += 1
        for p in parts:
            if p.path:
                targets[p.mid] = [(oid, p.path)]
    for mid, s in new.items():
        ids = incoming[mid]
        if len(ids) == 1 and len(outgoing[ids[0]]) > 1:
            continue
        parts = [old[i] for i in ids]
        assert [e for p in parts for e in p.intervals] == s.intervals, (
            name,
            mid,
            "interval order",
        )
        assert s.path == chain(parts), (name, mid, "vertices")
        want = statements(parts)
        assert s.claim == want, (name, mid, want, s.claim)
        if len(ids) == 1:
            continue
        if any("also" in w for w in want):
            stats["multiple witnesses"] += 1
            # Run the comparison again with a missing second witness.
            assert [
                dict((k, v) for k, v in w.items() if k != "also") for w in s.claim
            ] != want
            stats["rejected omitted loan"] += 1
        joins.append((name, mid, ids, want if any("also" in w for w in want) else None))
        stats["combined"] += 1
        stats["consumed"] += len(parts)
        if s.path:
            targets[mid] = [(p.mid, p.path) for p in parts]
    return name, stats, joins, splits, targets


if __name__ == "__main__":
    before, after, out = map(Path, sys.argv[1:])
    out.mkdir(exist_ok=True, parents=True)
    files = lambda r: {p.name: p for p in (r / "pages").glob("*.json.gz")}
    old, new = files(before), files(after)
    assert old and old.keys() == new.keys()
    tasks = [(n[:-8], old[n], new[n]) for n in sorted(new)]
    summary, programs = Counter(), Counter()
    data = dict(joins=[], splits=[], targets={})
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for name, stats, joins, splits, visits in pool.map(compare, tasks, chunksize=5):
            summary.update(stats)
            programs.update(stats.keys())
            data["joins"].extend(joins)
            data["splits"].extend(splits)
            if visits:
                data["targets"][name] = visits
    print(after.name, summary)
    (out / "partition.json").write_text(
        json.dumps(
            dict(counts=summary, programs=programs, **data),
            indent=1,
            ensure_ascii=False,
        )
        + "\n"
    )
