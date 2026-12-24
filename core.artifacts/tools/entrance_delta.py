"""Which states became visible, changed or vanished at a branch entrance?

Expand the drawn segments in both snapshots at the same written rows.
Match within a column and body, without choosing a main or side lane.
Keep the exact marks for comparison with the compiler on individual ways.
"""

import os, json, sys, gzip
from pathlib import Path
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor


def strokes(page):
    marks = page["checks"]["marks"]
    rows = defaultdict(list)
    for key, i in marks["elements"]:
        m = marks["list"][i]
        if "Line" not in m["kind"]:
            continue
        lo, hi = m["rows"]
        for b, entry in m["reason"]["parts"]:
            for e in entry["causes"]:
                slot, at = e["fact"]["Line"]
                state = e["data"]["State"]
                tag = state if isinstance(state, str) else next(iter(state))
                if tag == "Here":
                    tag = next(iter(state["Here"]))
                for r in range(lo + 1, hi + 1):
                    rows[b, slot, r].append([tag, key, at, state])
    return rows


def compare(job):
    name, prev, current = job
    x, y = [
        strokes(json.load(gzip.open(d / "pages" / (name + ".json.gz"))))
        for d in (prev, current)
    ]
    out = []
    for key in sorted(x.keys() | y.keys()):
        left, right = x[key], y[key]
        if left == right:
            continue

        def active(v):
            return [item for item in v if item[0] not in ("Inside", "Elsewhere")]

        a, b = active(left), active(right)
        if not a and not b:
            kind = "only silent or waiting"
        elif not a:
            kind = "newly visible"
        elif not b:
            kind = "lost all active strokes"
        else:

            def states(v):
                return Counter(json.dumps(entry[3], sort_keys=True) for entry in v)

            c, d = states(a), states(b)
            if c == d:
                kind = "same state"
            elif c.keys() == d.keys():
                kind = "same states with different multiplicity"
            elif not c.keys() - d.keys():
                kind = "additional alternative"
            elif not d.keys() - c.keys():
                kind = "lost alternative"
            else:
                kind = "different state"
        out.append([kind, *key, left, right])
    return current.name + "__" + name, out


if __name__ == "__main__":
    out = Path(sys.argv[1])
    path = out / "entrance-changes.json.gz"
    changed = json.load(gzip.open(path))
    folders = {
        b.name: (a, b)
        for a, b in zip(
            map(Path, sys.argv[2::2]), map(Path, sys.argv[3::2]), strict=True
        )
    }
    jobs = []
    for key in changed:
        folder, name = key.split("__", 1)
        jobs.append((name, *folders[folder]))
    totals, programs, tags = Counter(), Counter(), Counter()
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        changes = dict(pool.map(compare, jobs, chunksize=4))
    for key, items in changes.items():
        totals.update(row[0] for row in items)
        programs.update({row[0] for row in items})
        for kind, b, s, r, left, right in items:
            if kind == "newly visible":
                tags.update(k for k, *_ in right if k not in ("Inside", "Elsewhere"))
    result = dict(rows={k: [x, programs[k]] for k, x in totals.items()}, gained=tags)
    (out / "entrance-delta.json").write_text(
        json.dumps(result, indent=2, sort_keys=True) + "\n"
    )
    (out / "entrance-delta.json.gz").write_bytes(
        gzip.compress(json.dumps(changes).encode(), mtime=0)
    )
    print(result)
