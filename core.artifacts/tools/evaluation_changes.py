"""Measure the effect of evaluating each operation before positioning its marks.

Take pairs of folders, old then new, followed by a reporting directory.
Compare each occurrence, by compiler access and displayed role. Keep
both visit graphs, including rows with one step and shared cleanups.
A confirmed change still needs independent coverage on both drawings.
"""

from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip, json, os, sys


def key(x):
    return json.dumps(x, sort_keys=True, separators=(",", ":"))


def read(f):
    return json.load(gzip.open(f))


def items(p):
    return p["checks"]["marks"]["list"]


def model(p):
    events = defaultdict(list)
    states = Counter()
    for m in items(p):
        desc = [m[k] for k in ("kind", "on", "to", "rows")]
        for body, group in m["reason"]["parts"]:
            for r in group["causes"]:
                tag = [body, r["fact"], r.get("jump"), *desc]
                if "Event" not in r["data"]:
                    states[key([tag, r])] += 1
                    continue
                data = r["data"]["Event"]
                what = data["what"]
                action = next(iter(what))
                if action == "Transfer":
                    action = next(iter(what["Transfer"]))
                signature = key([*tag, action])
                events[signature].append((r, data, action, body))
    return events, states


def shortened(d):
    what = d["what"]
    if "Leaves" in what:
        return {"Leaves": what["Leaves"]["what"]}
    if "Destruction" in what and "Part" in what["Destruction"]:
        return {
            k: v for k, v in what["Destruction"]["Part"].items() if k != "frequency"
        }
    return what


def check(job):
    k, a, b = job
    before, after = map(read, (a, b))
    totals = Counter()
    issues = Counter()
    details = []

    def flag(cat, reason):
        issues[cat] += 1
        if issues[cat] <= 2:
            details.append([cat, reason])

    changed = {
        axis
        for axis in ["code_panel", "height", "timeline_panel", "claims"]
        if before[axis] != after[axis]
    }
    if not changed:
        return k, [], totals, issues, details
    x, y = before["checks"], after["checks"]
    if x["rustc"] != y["rustc"]:
        flag("raw compiler facts", None)
    for old, new in zip(x["witnesses"], y["witnesses"], strict=True):
        for name in (
            "body",
            "locations",
            "edges",
            "operations",
            "cuts",
            "active",
            "forks",
            "decisions",
            "cleanup",
            "releases",
        ):
            if old[name] != new[name]:
                flag("graph or evidence " + name, old["body"])
        if old["joins"] != new["joins"]:
            flag("changed join evidence", old["body"])
    a1, s1 = model(before)
    a2, s2 = model(after)
    if s1 != s2:
        flag(
            "non-event reason", [list((s1 - s2).keys())[:1], list((s2 - s1).keys())[:1]]
        )
    for m in sorted(set(a1) | set(a2)):
        if len(a1[m]) != len(a2[m]):
            flag("occurrence count", [m, len(a1[m]), len(a2[m])])
            continue
        for old, new in zip(a1[m], a2[m]):
            if old == new:
                continue
            (r, x, op, body), (s, y, _, _) = old, new
            if shortened(x) != shortened(y):
                flag("meaning", [m, x, y])
            when = x["when"], y["when"]
            subj = op + " " + json.loads(m)[3]
            if x["may"] != y["may"]:
                cat = ("now possible " if y["may"] else "now certain ") + subj
                totals[cat] += 1
                if totals[cat] == 1:
                    fork = (r if x["may"] else s).get("forks", [None])[0]
                    details.append([cat, m, fork])
            if when[0] != when[1]:
                cat = "introduction " + str(when[0]) + " -> " + str(when[1])
                totals[cat] += 1
                if totals[cat] == 1:
                    details.append([cat, m])
            if x["what"] != y["what"]:
                totals["effect " + subj] += 1
                if totals["effect " + subj] == 1:
                    details.append(["effect", m, x, y])
            if r.get("forks") != s.get("forks"):
                totals["new evidence " + subj] += 1
            for field in ("fact", "at", "way", "jump", "arms", "row"):
                if r.get(field) != s.get(field):
                    flag("place " + field, [m, r.get(field), s.get(field)])
    if not totals:
        flag("no changed evidence", list(changed))
    return k, sorted(changed), totals, issues, details


def run(before, after, out):
    jobs = [
        (f.name[:-8], f, after / "pages" / f.name)
        for f in sorted((before / "pages").glob("*.json.gz"))
    ]
    assert jobs and all(b.exists() for k, a, b in jobs)
    findings = {}
    changes, counts, programs, errors = map(lambda _: Counter(), range(4))
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for k, axes, tally, bad, notes in pool.map(check, jobs, chunksize=5):
            if not axes:
                continue
            changes.update(axes)
            counts.update(tally)
            programs.update(tally.keys())
            errors.update(bad)
            findings[k] = dict(axes=axes, errors=bad, changes=tally, examples=notes)
    summary = dict(
        pages=len(jobs),
        changed=len(findings),
        axes=changes,
        events={k: (v, programs[k]) for k, v in counts.items()},
        unresolved=errors,
    )
    print(before.name, after.name, summary)
    out.mkdir(exist_ok=True, parents=True)
    (out / "evaluated-effects.json").write_text(
        json.dumps(summary, indent=2, sort_keys=True) + "\n"
    )
    (out / "evaluated-effects.json.gz").write_bytes(
        gzip.compress(key(findings).encode(), mtime=0)
    )
    return len(errors)


if __name__ == "__main__":
    assert (len(sys.argv) - 1) % 3 == 0
    assert not sum(
        run(*map(Path, sys.argv[i : i + 3])) for i in range(1, len(sys.argv), 3)
    )
