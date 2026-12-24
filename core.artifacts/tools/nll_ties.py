"""Check the proof for each additional NLL reason against a *second*
compilation with stock rustc -Znll-facts. Each step needs a real
outlives edge. The last origin must be in the local's type, and there
must be a path to that use or drop without a new definition.
"""

import csv
import gzip
import json
import os
import subprocess
import sys
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

base = Path(sys.argv[1]).resolve()
paths = json.load(open(base / "sources.json"))


def facts(p, name):
    with (p / (name + ".facts")).open() as f:
        yield from csv.reader(f, delimiter="\t")


def loc(at, where):
    return f"{where}(bb{at[0]}[{at[1]}])"


def body(p, v, w):
    issues = {id: (r, pt) for r, id, pt in facts(p, "loan_issued_at")}
    types = set(facts_tuple(p, "use_of_var_derefs_origin"))
    drops = set(facts_tuple(p, "drop_of_var_derefs_origin"))
    edges = {(a, b) for a, b, _ in facts(p, "subset_base")}
    backward = defaultdict(list)
    for a, b in facts(p, "cfg_edge"):
        backward[b].append(a)
    kills = set(facts_tuple(p, "var_defined_at"))
    seeds = defaultdict(list)
    for how, name in [(False, "var_used_at"), (True, "var_dropped_at")]:
        for place, node in facts(p, name):
            seeds[place, how].append(node)

    def reaches(var, drop):
        seen = set(seeds[var, drop])
        todo = list(seen)
        while todo:
            for node in backward[todo.pop()]:
                if node not in seen and (var, node) not in kills:
                    seen.add(node)
                    todo.append(node)
        return seen

    live = {}
    records = []
    for n, loan, local, drop, chain in w["ties"]:
        here = w["locations"][n]
        at = loc(here, "Start")
        chain = ["'?" + str(i) for i in chain]
        start = next(l["at"] for l in v["loans"] if l["loan"] == loan)
        name = "_" + str(local)
        table = drops if drop else types
        if (name, drop) not in live:
            live[name, drop] = reaches(name, drop)
        result = "matched"
        if not chain or issues.get("bw" + str(loan)) != (chain[0], loc(start, "Mid")):
            result = "issue"
        elif any((a, b) not in edges for a, b in zip(chain, chain[1:])):
            result = "subset"
        elif (name, chain[-1]) not in table:
            result = "local"
        elif at not in live[name, drop]:
            result = "no use"
        records.append([result, v["name"], n, at, loan, start, name, drop, chain])
    return records


def facts_tuple(p, name):
    return (tuple(r) for r in facts(p, name))


def one(k):
    raw = gzip.decompress((base / "pages" / (k + ".json.gz")).read_bytes())
    doc = json.loads(raw)["checks"]
    if not any(w["ties"] for w in doc["witnesses"]):
        return k, []
    work = base / "nll" / k
    if not (work / "libuser_code.rmeta").exists():
        work.mkdir(parents=True, exist_ok=True)
        cmd = [
            str(Path(os.environ["TC"]) / "bin" / "rustc"), "--edition=2024", "--crate-type=lib", "--emit=metadata",
            "--crate-name=user_code", "-Znll-facts", "-Awarnings", paths[k],
        ]
        subprocess.run(cmd, cwd=work, env={**os.environ, "CARGO_MANIFEST_DIR": str(work)},
                       check=True, timeout=90)
    dumps = work / "nll-facts"
    bodies = {v["body"]: v for v in doc["rustc"]}
    records = []
    for w in doc["witnesses"]:
        if not w["ties"]:
            continue
        v = bodies[w["body"]]
        p = dumps / v["name"]
        if not p.is_dir() and "::" in v["name"]:
            # The .facts directory spells the impl by index. Require a
            # unique method and match the loan indices and MIR locations.
            methods = [x for x in dumps.iterdir() if x.name.endswith("-" + v["name"].split("::")[-1])]
            if len(methods) == 1:
                p = methods[0]
        if not p.is_dir():
            records.extend([["missing body", v["name"], *t] for t in w["ties"]])
            continue
        records.extend(body(p, v, w))
    return k, records


if __name__ == "__main__":
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        results = {k: v for k, v in pool.map(one, sorted(paths), chunksize=10) if v}
    (base / "ties.json.gz").write_bytes(
        gzip.compress(json.dumps(results, separators=(",", ":")).encode(), mtime=0)
    )
    print(base.name, "ties", len(results), "programs",
          Counter(x[0] for v in results.values() for x in v))
    assert all(x[0] == "matched" for v in results.values() for x in v)
