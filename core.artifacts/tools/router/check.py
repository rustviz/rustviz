"""Inspect saved RustViz panels with all the repository's arrow rules.
Run each applicable deliberate damage for the standard damage programs.
"""

from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from functools import partial
import gzip, json, os, re, subprocess, sys


def inspect(job, suite=None):
    binary, root, group, damage = job
    results = []
    inputs = [str(binary), "damage" if damage else "read"]
    if suite:
        inputs.append(suite)
    with subprocess.Popen(
        inputs, stdin=subprocess.PIPE, stdout=subprocess.PIPE
    ) as runner:
        for name, src in group:
            path = root / "pages" / (name + ".json.gz")
            data = json.load(gzip.open(path))
            page = dict(
                name=name,
                source=Path(src).read_text(),
                code=data["code_panel"],
                timeline=data["timeline_panel"],
                marks=data["checks"]["marks"],
                rustc=data["checks"]["rustc"],
                witnesses=[
                    {k: w[k] for k in ("body", "locations", "edges", "cuts")}
                    for w in data["checks"]["witnesses"]
                ],
            )
            runner.stdin.write(json.dumps(page, ensure_ascii=False).encode() + b"\n")
            runner.stdin.flush()
            response = runner.stdout.readline()
            if not response:
                raise RuntimeError("reader exited while checking " + name)
            item = json.loads(response)
            assert item["name"] == name
            results.append(item)
        runner.stdin.close()
        assert runner.wait() == 0
    return results


def run(binary, root, dest, suite=None):
    sources = json.loads((root / "sources.json").read_text())
    damage = (
        Path("rustviz-lib/tests/page/damage.rs")
        .read_text()
        .split("pub const PROGRAMS:")[1]
        .split("];")[0]
    )
    names = {k.replace("/", "__") for k in re.findall('"([^"]+)"', damage)}
    groups = defaultdict(list)
    for k, v in sorted(sources.items()):
        if (root / "pages" / (k + ".json.gz")).exists():
            groups[k in names].append((k, v))
    threads = int(os.environ["STEVEDORE_THREADS"])
    jobs = [
        (binary, root, g[i : i + 16], damaged)
        for damaged, g in groups.items()
        for i in range(0, len(g), 16)
    ]
    rows = []
    with ProcessPoolExecutor(threads) as pool:
        for part in pool.map(partial(inspect, suite=suite), jobs):
            rows.extend(part)
    totals = Counter({k: 0 for k in rows[0]["rules"]})
    pages = Counter()
    trials = {}
    misses = []
    evidence = []
    for row in rows:
        totals.update(k for k, *_ in row["issues"])
        pages.update({k for k, *_ in row["issues"]})
        for k, what, spot, caught in row["trials"]:
            issue = trials.setdefault(
                what, dict(rule=k, programs=set(), tried=0, missed=0)
            )
            issue["programs"].add(row["name"])
            issue["tried"] += 1
            if not caught:
                issue["missed"] += 1
                misses.append((row["name"], k, what, spot))
        if row["issues"] or row["trials"]:
            evidence.append(row)
    for v in trials.values():
        v["programs"] = len(v["programs"])
    summary = dict(
        inputs=len(sources),
        checked=len(rows),
        arrows=sum(r["arrows"] for r in rows),
        hops=sum(r["hops"] for r in rows),
        totals={k: [v, pages[k]] for k, v in totals.items()},
        damage_pages=len(groups[True]),
        standard_damages=len(names),
        trials=trials,
        misses=misses,
    )
    dest.mkdir(exist_ok=True, parents=True)
    (dest / "arrows.json").write_text(json.dumps(summary, indent=2) + "\n")
    (dest / "arrows.json.gz").write_bytes(
        gzip.compress(json.dumps(evidence).encode(), mtime=0)
    )
    print(
        root.name,
        summary["checked"],
        summary["arrows"],
        summary["hops"],
        len(groups[True]),
        len(names),
        sum(v["tried"] for v in trials.values()),
        len(misses),
    )
    print({k: v for k, v in totals.items() if v})
    assert not sum(totals.values()) and not misses


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:4]), *sys.argv[4:])
