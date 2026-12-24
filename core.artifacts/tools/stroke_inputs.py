"""Compare actual stroke inputs, their first joint and the compiler state.

Inputs from --checks are raw layout endpoints, MIR graph, initialized,
uninitialized, storage, ever-initialized, part missing, and loan IDs.
Enumerate meetings by arriving stroke rather than by painted lane.
"""

from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip, json, os, sys


def union(states):
    return list(map(any, zip(*states, strict=True)))


def audit(w, counts, issues):
    edges = w["edges"]
    active = w["active"]
    original = {e: n for e, (_, n) in enumerate(edges)}
    inputs = defaultdict(set)
    for e, n in original.items():
        inputs[n].add(e)

    def key(at):
        if "Before" in at:
            return at["Before"]
        if "Along" in at:
            return original[at["Along"]]
        return at["Entering"][1]

    for s, joins, paths in w["joins"]:

        def issue(name, *why):
            issues.append((name, w["body"], s, n, *why))

        sets = defaultdict(list)
        for a, z, lane, u, v, ways, via, spans in paths:
            by = defaultdict(set)
            for e in set(ways) | set(via):
                if e in original and len(inputs[original[e]]) > 1:
                    by[original[e]].add(e)
            for n, own in by.items():
                sets[n, z].append((lane, v, spans, own, own.intersection(via)))
        for (n, z), arrivals in sets.items():
            ins, out, loans, parts, missing = joins[str(n)]
            lost = {e: set(q) for (e, _), q in zip(ins, parts, strict=True)}
            values = dict(ins)
            assert set(values) == inputs[n]
            all_ways = set().union(*(a[3] for a in arrivals))
            if all_ways != inputs[n]:
                counts["part of a join"] += 1
                continue
            # StorageLive, initialized, uninitialized and ever-initialized
            # are sets. A partial value derives from more than one bit.
            joined = union(values.values())
            if out[:4] != joined[:4]:
                issue("value union", ins, out)
            absent = set().union(*lost.values())
            if set(missing) != absent:
                issue("missing part union", ins, parts, missing)
            if joined[4] != out[4]:
                counts["partial status changes at union"] += 1
            joined[4] = joined[0] and bool(absent)
            if out[4] != joined[4]:
                issue("partial union", ins, out, parts)
            for e, bits in values.items():
                if bits[4] != (bits[0] and bool(lost[e])):
                    issue("input part", e, bits)
            reached = set().union(*(active[e] for e in all_ways))
            if set(loans) != reached:
                issue("loan union", sorted(reached), loans)
            counts["whole inputs"] += 1
            if len(arrivals) < 2:
                continue
            if len({v for _, v, *_ in arrivals}) > 1:
                issue("split landing", z)
            if len({p[-1][1] for _, _, p, *_ in arrivals}) > 1:
                issue("different height", z)
            counts["meetings"] += 1
            if any(a[4] for a in arrivals):
                counts["shared tails"] += 1
            for lane, v, spans, own, via in arrivals:
                if own == all_ways:
                    continue
                before = union(values[e] for e in own)
                before[4] = before[0] and any(lost[e] for e in own)
                private = set().union(*(active[e] for e in own))
                different = before != joined or private != reached
                counts["separate arrivals"] += 1
                if different:
                    counts["different inputs"] += 1
                # The first usable gap of an empty arm can already be
                # in the shared body (e.g. two alternatives of one
                # pattern). Check a private gap that actually continues.
                previous = False
                for a, b, what, at, status in spans:
                    if what != "here":
                        continue
                    if key(at) != n:
                        previous = True
                        continue
                    counts["reach gap"] += 1
                    actual = set(active[at["Along"]]) if "Along" in at else set(loans)
                    if previous:
                        counts["approaches"] += 1
                        if different:
                            counts["reject premature union"] += 1
                        if status != before or actual != private:
                            issue(
                                "changed before meeting",
                                a,
                                b,
                                at,
                                sorted(own),
                                before,
                                status,
                                sorted(private),
                                sorted(actual),
                            )
                    elif different:
                        counts["first opening"] += 1
                    if "Along" in at and at["Along"] not in own:
                        issue("neighbor", a, at, sorted(own))
            for start, _, _, l, _, _, _, after in paths:
                if start != z:
                    continue
                if l != arrivals[0][1]:
                    issue("separate departure", z)
                counts["departures"] += 1
                for a, b, what, at, status in after:
                    if what == "here" and key(at) == n:
                        counts["joined gap"] += 1
                        if status != out:
                            issue("late union", a, b, at, status, out)
                    if what == "here":
                        break


def check(path):
    page = json.load(gzip.open(path))
    counts = Counter()
    issues = []
    for w in page["checks"]["witnesses"]:
        audit(w, counts, issues)
    return path.name[:-8], counts, issues


def main(folder):
    files = sorted((folder / "pages").glob("*.json.gz"))
    counts = Counter()
    examples = defaultdict(list)
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for k, c, issues in pool.map(check, files, chunksize=6):
            counts.update(c)
            for name, *args in issues:
                examples[name].append([k, *args])
    print(
        folder.name,
        len(files),
        dict(counts),
        {k: len(v) for k, v in examples.items()},
        flush=True,
    )
    (folder / "stroke-inputs.json").write_text(
        json.dumps(
            dict(files=len(files), counts=counts, issues=examples),
            indent=2,
            sort_keys=True,
        )
        + "\n"
    )


if __name__ == "__main__":
    for arg in sys.argv[1:]:
        main(Path(arg))
