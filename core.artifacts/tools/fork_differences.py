"""Explain the difference between two drawings at arm-forks.

Supply OUT and pairs of page directories. Count a change only where the
pin of a particular release moved to its actual fork. Also retain collateral
differences such as the frequency of an event sharing one of the rows.
Run event_coverage.py separately for the raw evidence on each such pin.
"""

from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import os, sys, gzip, json


def load(root, name):
    return json.loads(
        gzip.decompress((root / "pages" / (name + ".json.gz")).read_bytes())
    )


def pins(w):
    points = {}
    for col, pins, visits, roles in w["paths"]:
        for row, nodes in visits:
            for n, jump, inputs, exits, marks in nodes:
                for m in marks:
                    reason = pins[m]
                    k = (col, m, jump)
                    assert k not in points
                    points[k] = (n, row, roles[m] if roles else None, reason)
    return points


def label(s):
    return s.split(":")[-2]


def plain(claims):
    return [{k: v for k, v in c.items() if k != "may"} for c in claims]


def changes_of_content(a, b):
    # A mark can acquire another role, become a separate dot or move
    # onto a new row. Compare actual assertions as a multiset by
    # their endpoints, keeping 'may' separate from their content.
    def claims(d, strip):
        v = Counter()
        for mid, items in d.items():
            for item in items:
                assertion = item["claim"]
                field = (
                    next(iter(assertion)) if isinstance(assertion, dict) else assertion
                )
                data = {k: v for k, v in item.items() if k != "may"} if strip else item
                v[
                    mid.split("@L")[0],
                    label(mid),
                    field,
                    json.dumps(data, sort_keys=True),
                ] += 1
        return v

    out = {}
    for strip in [False, True]:
        old, new = claims(a, strip), claims(b, strip)
        for sign, c in (("removed", old - new), ("added", new - old)):
            group = Counter()
            for (who, kind, field, claim), count in c.items():
                group[" ".join([kind, field])] += count
            out[sign + (" excluding certainty" if strip else "")] = group
    return out


def compare(job):
    name, old, new = job
    a, b = load(old, name), load(new, name)
    axes = [
        k for k in ("timeline_panel", "claims", "height", "code_panel") if a[k] != b[k]
    ]
    x, y = a["checks"], b["checks"]
    errors = []
    effects = []
    forks = []
    delta = []
    if x["rustc"] != y["rustc"]:
        errors.append("compiler")
    for v, w in zip(x["witnesses"], y["witnesses"], strict=True):
        assert v["body"] == w["body"]
        for k in v:
            if v[k] != w[k]:
                (
                    errors
                    if k
                    in {
                        "active",
                        "edges",
                        "locations",
                        "releases",
                        "operations",
                        "cleanup",
                        "cuts",
                        "decisions",
                    }
                    else effects
                ).append(k)
        if v["paths"] == w["paths"]:
            continue
        left = pins(v)
        right = pins(w)
        if left.keys() != right.keys():
            errors.append("events")
        for key in left.keys() & right.keys():
            n, row, role, reason = right[key]
            was, previous, prior, old_reason = left[key]
            if (role, reason) != (prior, old_reason):
                errors.append("pin")
            if n == was:
                if row != previous:
                    delta.append([w["body"], key, role, previous, row])
                continue
            if role != "gives" or "End" not in reason["fact"] or reason["way"] is None:
                errors.append("moved unrelated pin")
                continue
            i = reason["fact"]["End"]
            rel = w["releases"][i]
            e = reason["way"]
            if n != rel["from"] or e != rel["edge"] or n != w["edges"][e][0]:
                errors.append("moved to wrong fork")
            forks.append([w["body"], i, e, key, previous, row])
    if not forks and axes:
        errors.append("no departure")
    marks = {}
    for mid in (a["claims"] | b["claims"]) if "claims" in axes else []:
        before = a["claims"].get(mid, [])
        after = b["claims"].get(mid, [])
        if before == after:
            continue
        kind = label(mid)
        if plain(before) == plain(after):
            shift = sum(c.get("may", False) for c in after) - sum(
                c.get("may", False) for c in before
            )
            kind += (
                " to may" if shift > 0 else " to certain" if shift < 0 else " switches"
            )
        elif not before:
            kind += " appears"
        elif not after:
            kind += " disappears"
        else:
            kind += " wording"
        marks[mid] = kind
    return old.name + "/" + name, dict(
        axes=axes,
        errors=errors,
        effects=sorted(set(effects)),
        departures=sorted(forks, key=str),
        rows=sorted(delta, key=str),
        marks=marks,
        content=(
            changes_of_content(a["claims"], b["claims"]) if "claims" in axes else {}
        ),
    )


def main():
    out, *groups = map(Path, sys.argv[1:])
    jobs = []
    for a, b in zip(groups[::2], groups[1::2], strict=True):
        x, y = [json.loads((d / "sources.json").read_bytes()) for d in (a, b)]
        assert x == y
        jobs.extend((p, a, b) for p in x)
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        details = dict(pool.map(compare, jobs, chunksize=3))
    assert len(jobs) == len(details)
    count = lambda key: Counter(c for r in details.values() for c in r[key])
    report = dict(
        pages=len(details),
        changed=sum(bool(r["axes"]) for r in details.values()),
        axes=count("axes"),
        errors=count("errors"),
        effects=count("effects"),
        pins=sum(len(r["departures"]) for r in details.values()),
        programs=sum(bool(r["departures"]) for r in details.values()),
        marks=Counter(t for r in details.values() for t in r["marks"].values()),
        other_rows=sum(len(r["rows"]) for r in details.values()),
    )
    report["content"] = {}
    for r in details.values():
        for sign, group in r["content"].items():
            report["content"].setdefault(sign, Counter()).update(group)
    out.mkdir(exist_ok=True, parents=True)
    (out / "fork-differences.json").write_text(
        json.dumps(report, sort_keys=True, indent=2) + "\n"
    )
    (out / "fork-differences.json.gz").write_bytes(
        gzip.compress(json.dumps(details, sort_keys=True).encode(), mtime=0)
    )
    print(report)
    if report["errors"]:
        sys.exit(1)


if __name__ == "__main__":
    main()
