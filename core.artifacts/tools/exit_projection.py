"""Check the result of every competing pair of original scope ends.

A byte range is insufficient to identify a set of incoming paths. The
same closing brace may have a dot on each of two distinct strands. Keep
the old event key and the independent drop flag during the comparison.
"""

from pathlib import Path
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
import os, sys, json, gzip


def index(path):
    p = json.load(gzip.open(path))["checks"]
    marks = p["marks"]
    identities = {i: name for name, i in marks["elements"]}
    w = {b["body"]: b for b in p["witnesses"]}
    groups = defaultdict(dict)
    for i, m in enumerate(marks["list"]):
        if m["kind"] != "Dot":
            continue
        for b, part in m["reason"]["parts"]:
            for r in part["causes"]:
                c = r["fact"].get("Cleanup")
                event = r["data"].get("Event", {})
                leave = event.get("what", {}).get("Leaves")
                if c == None or not leave:
                    continue
                point = r["at"]
                jump = r.get("jump")
                raw = w[b]["cleanup"][c]
                assert (
                    raw["at"] == point and raw["jump"] == jump and not raw["replaced"]
                )
                slot = leave["what"]["place"]["local"]
                hi = w[b]["places"][jump if jump != None else point][0][1]
                key = b, slot, hi, jump, event["when"]
                value = leave["then"]
                groups[key][c] = dict(
                    dot=i,
                    name=identities.get(i),
                    point=point,
                    flag=raw["frequency"],
                    mode=value if isinstance(value, str) else next(iter(value)),
                    proof=r.get("forks", []),
                    falls=m["falls"],
                )
    return groups


def compare(job):
    k, a, b = job
    groups = index(a)
    current = None
    rows = []
    for key, group in groups.items():
        modes = {x["mode"] for x in group.values()}
        if len(modes) <= 1:
            continue
        if current is None:
            current = index(b)
        after = current[key]
        assert group.keys() == after.keys(), (k, key)
        for c in after:
            assert all(
                group[c][attr] == after[c][attr] for attr in ("point", "flag", "dot")
            ), (k, key, group, after)
        dots = {x["dot"] for x in group.values()}
        errors = []
        for dot in dots:
            same = [c for c, x in group.items() if x["dot"] == dot]
            was = {group[c]["mode"] for c in same}
            now = {after[c]["mode"] for c in same}
            if len(was) > 1:
                if now != {"IfPresent"}:
                    errors.append("inconsistent common exit")
                elif not all(after[c]["proof"] for c in same):
                    errors.append("missing choice")
                elif any(after[c]["falls"] != "Sometimes" for c in same):
                    errors.append("different triangle")
            elif was != now:
                errors.append("individual outcome changed")
        rows.append(
            dict(
                program=k,
                scope=key,
                kind="common dot" if len(dots) == 1 else "separate dots",
                before=group,
                after=after,
                errors=errors,
            )
        )
    return rows


if __name__ == "__main__":
    a, b, dest = map(Path, sys.argv[1:])
    jobs = [
        (x.name[:-8], x, b / "pages" / x.name)
        for x in sorted((a / "pages").glob("*.json.gz"))
    ]
    assert jobs and all(x.is_file() for _, _, x in jobs)
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        rows = [x for batch in pool.map(compare, jobs, chunksize=5) for x in batch]
    result = dict(
        pages=len(jobs),
        groups=Counter(x["kind"] for x in rows),
        errors=Counter(e for x in rows for e in x["errors"]),
    )
    dest.mkdir(exist_ok=True, parents=True)
    (dest / "exit-projection.json").write_text(json.dumps(result, indent=2) + "\n")
    (dest / "exit-projection.json.gz").write_bytes(
        gzip.compress(json.dumps(rows, sort_keys=True).encode(), mtime=0)
    )
    print(result)
    assert not result["errors"]
