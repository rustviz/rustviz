"""Which lenders can be present together at the point of a stated end?
Layer 1, independent of the drawing, replays the issues and region exits
exported by rustc on each path to a release. Layer 2 maps each sentence
to a release via its evidence. A projection in 'of' must come from an
issue that reaches the release. Distinct issues can prove the same
name. This is a census for review, not a checker for unrelated ends
on the same row, inactive edges of an imaginary arm or caller loans.
"""

from collections import Counter, defaultdict, deque
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from functools import lru_cache
import json, sys, os, gzip


class Regions:
    def __init__(self, b, checked=False):
        self.steps = defaultdict(dict)
        self.issues = set()
        for l in b["loans"]:
            self.issues.add(l["loan"])
            n, t = l["at"]
            self.steps[n].setdefault(t, [set(), set()])[1].add(l["loan"])
        for (n, t), i in b["region_exits"]:
            self.steps[n].setdefault(t, [set(), set()])[0].add(i)
        self.steps = {n: sorted(times.items()) for n, times in self.steps.items()}
        self.targets = {
            q["end"][0]: [
                k
                for k, _ in q["checked_targets" if checked else "targets"]
                if not b["blocks"][k]["cleanup"]
            ]
            for q in b["blocks"]
            if not q["cleanup"]
        }
        self.active = lru_cache(maxsize=128)(self.run)

    def run(self, at, loans):
        if loans - self.issues or at[0] not in self.targets:
            return {}
        first = (0, frozenset())
        todo = deque([first])
        seen = {first: None}
        result = {}

        def record(value, state):
            if value in result:
                return
            backwards = []
            while state is not None:
                backwards.append(state[0])
                state = seen[state]
            result[value] = list(reversed(backwards))

        while todo:
            if len(seen) > 200000:
                return {}
            state = todo.popleft()
            n, active = state
            saved = False
            for t, (kill, add) in self.steps.get(n, ()):
                if n == at[0] and not saved and t > at[1]:
                    record(active, state)
                    saved = True
                active = (active - kill) | (loans & add)
            if not saved and n == at[0]:
                record(active, state)
            for k in self.targets[n]:
                z = (k, active)
                if z not in seen:
                    todo.append(z)
                    seen[z] = state
        return result


def identity(name):
    return json.dumps(name, sort_keys=True)


def classify(paths, labels, required):
    if not paths:
        return "unmapped", []
    samples = []
    for active, route in sorted(paths.items(), key=lambda p: sorted(p[0])):
        actual = set().union(*(labels[z] for z in active))
        samples.append(
            dict(
                ids=sorted(active),
                route=route,
                missing=[json.loads(key) for key in sorted(required - actual)],
            )
        )
    good = sum(not row["missing"] for row in samples)
    tag = (
        "always"
        if good == len(samples)
        else (
            "sometimes"
            if good
            else "never" if any(z["ids"] for z in samples) else "absent"
        )
    )
    return tag, samples


def scan(file):
    p = json.load(gzip.open(file))
    c = p["checks"]
    stats = Counter()
    rows = []
    ws = {w["body"]: w for w in c["witnesses"]}
    raw = {b["body"]: b for b in c["rustc"]}
    cache = {}
    for mid, i in c["marks"]["elements"]:
        m = c["marks"]["list"][i]
        for j, item in enumerate(p["claims"].get(mid, [])):
            for z in [item["claim"], *item.get("also", [])]:
                if "BorrowEnds" not in z:
                    continue
                claim = z["BorrowEnds"]
                loans = frozenset(claim["loans"])
                names = set(map(identity, claim["of"]))
                family = (
                    "several"
                    if len(names) > 1
                    else "issue group" if len(loans) > 1 else "single"
                )
                stats["claims"] += 1
                stats[family] += 1
                times = defaultdict(set)
                labels = defaultdict(set)
                for k, l in c["steps"][str(i)][j]:
                    body, group = m["reason"]["parts"][k]
                    cause = group["causes"][l]
                    fact = cause["fact"]
                    if "End" not in fact:
                        continue
                    r = ws[body]["releases"][fact["End"]]
                    if r["loan"] not in loans:
                        continue
                    times[(body, r["from"])].add(r["loan"])
                    what = cause["data"]["Event"]["what"]
                    loan = (
                        what["End"]["loan"]
                        if "End" in what
                        else what["Transfer"]["Back"]["to"]["value"]
                    )
                    assert loan["loan"] == r["loan"]
                    labels[r["loan"]].update(
                        identity(n) for n in [loan["what"], *loan.get("also", [])]
                    )
                normal = checked = "several points"
                paths = other = []
                if len(times) == 1:
                    (((b, point), ids),) = times.items()
                    if ids != loans or set().union(*labels.values()) != names:
                        normal = checked = "missing link"
                    else:
                        if b not in cache:
                            cache[b] = (Regions(raw[b]), Regions(raw[b], True))
                        real, all_paths = cache[b]
                        at = tuple(ws[b]["locations"][point])
                        normal, paths = classify(real.active(at, loans), labels, names)
                        checked, other = classify(
                            all_paths.active(at, loans), labels, names
                        )
                verdict = "may" if item.get("may", False) else "certain"
                stats[f"{family} {verdict} {normal}"] += 1
                if normal != checked:
                    stats["imaginary changes"] += 1
                if family != "single" or normal != "always" or checked != normal:
                    row = dict(
                        mid=mid,
                        index=j,
                        family=family,
                        certainty=verdict,
                        claim=claim,
                        times=[(b, n, sorted(v)) for (b, n), v in times.items()],
                        normal=normal,
                        checked=checked,
                        paths=paths,
                    )
                    if paths != other:
                        row["checkedPaths"] = other
                    rows.append(row)
    return stats, rows


if __name__ == "__main__":
    for d in map(Path, sys.argv[1:]):
        stats = Counter()
        rows = {}
        with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
            files = sorted((d / "pages").glob("*.json.gz"))
            for file, (s, r) in zip(
                files, pool.map(scan, files, chunksize=11), strict=True
            ):
                stats.update(s)
                if r:
                    rows[file.name[:-8]] = r
        print(d, len(files), stats, flush=True)
        (d / "end-inputs.json").write_text(
            json.dumps(dict(stats=stats, cases=rows), indent=1) + "\n"
        )
