"""Diagnose the move probes that themselves consume a value on each pass.

Keep every raw objection. In a new compiler run require the diagnostic
to recur at the addition and ask whether the *earlier* move is also the
one we inserted. One loop iteration can run the same added statement
again. Report any other diagnostic on that statement separately.
"""

from concurrent.futures import ThreadPoolExecutor
from collections import Counter, defaultdict
import gzip, importlib.util, json, os, sys, tempfile
from pathlib import Path

ask, source = map(Path, sys.argv[1:])
jobs = int(os.environ["STEVEDORE_THREADS"])
spec = importlib.util.spec_from_file_location("ask", ask)
probe = importlib.util.module_from_spec(spec)
sys.argv = [str(ask), ".", str(source), str(jobs)]
spec.loader.exec_module(probe)


def examine(key):
    path, row, name = key
    lines = Path(path).read_text().rstrip("\n").split("\n")
    prefix = probe.OPS["move"].format(name)
    with tempfile.TemporaryDirectory() as home:
        ok, details = probe.rustc(home, probe.put(lines, row - 1, prefix))
    reply = probe.errors(details, row, len(prefix) + 1)
    same = reply == queries[key]
    evidence = []
    for m in details:
        if probe.code(m) != "E0382":
            continue
        if not any(
            s["is_primary"]
            and s["line_start"] == row
            and s["column_start"] <= len(prefix) + 1
            for s in m.get("spans", ())
        ):
            continue
        evidence.append(
            [
                (s["line_start"], s["column_start"], s.get("label"), s["is_primary"])
                for s in m["spans"]
            ]
        )
    self_move = [
        any(
            r == row and c <= len(prefix) + 1 and "previous iteration" in (label or "")
            for r, c, label, p in err
        )
        for err in evidence
    ]
    status = (
        "diagnostics changed"
        if not same
        else (
            "no repeated error"
            if ok or not evidence
            else (
                "only inserted move"
                if all(self_move)
                else "also earlier move" if any(self_move) else "prior move"
            )
        )
    )
    return [*key, status, evidence, reply]


queries = {}
for line in gzip.open(source / "silent.jsonl.gz", "rt"):
    path, row, name, op, what, kind, lane, errors = json.loads(line)
    if what == "move" and op == "move" and kind in ("silent", "different reason"):
        queries[path, row, name] = errors
totals = Counter()
programs = defaultdict(set)
with ThreadPoolExecutor(jobs) as pool:
    trials = list(pool.map(examine, sorted(queries)))
for case in trials:
    totals[case[3]] += 1
    programs[case[3]].add(case[0])
summary = {k: [n, len(programs[k])] for k, n in totals.items()}
print(source.name, "loop probes", summary)
(source / "self-moves.json.gz").write_bytes(
    gzip.compress(
        json.dumps(dict(counts=summary, tests=trials), ensure_ascii=False).encode(),
        mtime=0,
    )
)
