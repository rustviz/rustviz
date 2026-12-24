"""Repeat the archived one-use insertions to keep rustc's labelled spans.

ask.py kept the primary position, code, message and a set of row numbers.
Comparing a *cause* needs the actual labels, exact columns and roles. Save
unmodified text as well as the primary diagnostic, also for errors caused
at a later use. Never run the crate. A partial journal can be resumed.
"""

import gzip, json, sys, os, tempfile, subprocess, importlib.util, time
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from functools import lru_cache

ask_path, archive, journal = map(Path, sys.argv[1:4])
scope = sys.argv[4]
workers = int(os.environ["STEVEDORE_THREADS"])
spec = importlib.util.spec_from_file_location("ask", ask_path)
ask = importlib.util.module_from_spec(spec)
sys.argv = [str(ask_path), ".", str(journal.parent), str(workers)]
spec.loader.exec_module(ask)


@lru_cache(2048)
def lines(f):
    return Path(f).read_text().rstrip("\n").split("\n")


def spans(m):
    return [
        [
            s["line_start"],
            s["column_start"],
            s["line_end"],
            s["column_end"],
            s["is_primary"],
            s.get("label"),
        ]
        for s in m["spans"]
    ]


def rerun(item):
    k, original = item
    f, i, name, op = k
    prefix = ask.OPS[op].format(name)
    try:
        with tempfile.TemporaryDirectory() as home:
            ok, ms = ask.rustc(home, ask.put(lines(f), i - 1, prefix))
    except (RuntimeError, subprocess.TimeoutExpired, OSError) as err:
        return k, "failed", str(err)[:180], [], []
    raw = ask.errors(ms, i, len(prefix) + 1)
    evidence = [
        [
            ask.code(m),
            m["message"],
            spans(m),
            [[c["message"], spans(c)] for c in m.get("children", []) if c["spans"]],
        ]
        for m in ms
        if m.get("level") == "error" and m.get("spans")
    ]
    return k, "same" if raw == original else "different", len(prefix) + 1, raw, evidence


def queries():
    for item in map(json.loads, gzip.open(archive)):
        for line, here in item.get("lines", {}).items():
            for name, ops in here["vars"].items():
                for op, answer in ops.items():
                    if not answer:
                        continue
                    codes = {a[0] for a in answer}
                    moving = bool(codes & {"E0382", "E0381"})
                    earlier = op == "read" and any(
                        pos != "here" and pos < int(line) and int(line) in rows
                        for code, pos, msg, rows in answer
                    )
                    if (
                        scope == "move"
                        and (moving or earlier)
                        or scope == "rest"
                        and not (moving or earlier)
                    ):
                        yield (item["program"], int(line), name, op), answer


if __name__ == "__main__":
    answered = {}
    if journal.exists():
        for k, verdict, *_ in map(json.loads, journal.open()):
            answered[tuple(k)] = verdict
    pending = []
    counts = Counter()
    for k, a in queries():
        counts["queries"] += 1
        for code, where, msg, rows in a:
            counts[str(code) + " " + ("here" if where == "here" else "elsewhere")] += 1
        if answered.get(k) not in ("same", "different"):
            pending.append((k, a))
    print(scope, len(pending), "to run", dict(counts), flush=True)
    begun = time.monotonic()
    result = Counter()
    with ThreadPoolExecutor(workers) as pool, journal.open("a") as out:
        for lo in range(0, len(pending), 1000):
            for answer in pool.map(rerun, pending[lo : lo + 1000]):
                print(
                    json.dumps(answer, ensure_ascii=False, separators=(",", ":")),
                    file=out,
                )
                answered[answer[0]] = answer[1]
                result[answer[1]] += 1
            out.flush()
            print(
                scope,
                sum(result.values()),
                len(pending),
                dict(result),
                round(time.monotonic() - begun, 1),
                flush=True,
            )
    print(scope, "total", dict(Counter(answered.values())), flush=True)
    journal.with_suffix(".json").write_text(
        json.dumps(dict(inputs=counts, results=Counter(answered.values())), indent=2)
        + "\n"
    )
