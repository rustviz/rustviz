"""Probe moves on both arms, at the join and after the last use.

A move rejected at a join need only conflict on one way in. Contrast the
earlier branch-local probes and the signature of a call taking both inputs.
Each rustc invocation emits metadata into a fresh directory.
"""
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import subprocess
import sys


def make_trials(root):
    tests = [
        ("where.rs", "alternatives", "/* left */", "a b", {"a"}),
        ("where.rs", "alternatives", "/* right */", "a b", {"b"}),
        ("where.rs", "alternatives", "/* alternatives */", "a b", {"a", "b"}),
        ("where.rs", "alternatives", "/* after */", "a b", set()),
        ("where.rs", "single", "/* same */", "a b", {"a"}),
        ("where.rs", "optional", "/* optional */", "a b", {"a"}),
        ("where.rs", "joined", "/* together */", "a b", {"a", "b"}),
        ("calls.rs", "joined", "read(r);", "fallback", {"fallback"}),
        ("calls.rs", "one_way", "read(r);", "fallback", {"fallback"}),
        ("alternatives.rs", "through_call", "see(result);", "a b", {"a", "b"}),
        ("alternatives.rs", "moved", "see(copied);", "a b", {"a", "b"}),
        ("alternatives.rs", "successive", "choice = Some(&b);", "a", set()),
        ("alternatives.rs", "again", "see(choice);", "a b", {"a", "b"}),
        ("flows.rs", "swap", "see(&pair);", "a b", {"a","b"}),
        ("flows.rs", "swap", "see(&moved);", "a b", {"a","b"}),
        ("flows.rs", "call", "drop(moved);", "a", {"a"}),
        ("flows.rs", "maybe", "drop(moved);", "a", {"a"}),
        ("flows.rs", "projected", "read(copy);", "text", {"text"}),
    ]
    for file, name, marker, places, blocked in tests:
        text = (root / file).read_text()
        start = text.index("fn " + name + "(")
        i = text.index(marker, start, text.index("\n}", start))
        for place in places.split():
            for expr in (place, "&" + place):
                insert = "let _test = " + expr + "; "
                yield dict(file=file, name=name, marker=marker, expr=expr, span=[i, i + len(insert)],
                           text=text[:i] + insert + text[i:], expected="E0505" if expr in blocked else "accepted")


def ask(job):
    index, trial = job
    tc = Path(os.environ["TC"])
    dest = output / "trial" / str(index)
    dest.mkdir(parents=True, exist_ok=True)
    path = dest / "input.rs"
    path.write_text(trial.pop("text"))
    run = subprocess.run([str(tc / "bin/rustc"), "--sysroot", str(tc), "--edition=2024",
                          "--crate-name=user_code", "--crate-type=lib", "--emit=metadata",
                          "--error-format=json", "--out-dir", str(dest), str(path)],
                         cwd=dest, capture_output=True, timeout=60)
    (dest / "diag.jsonl").write_bytes(run.stderr)
    lo, hi = trial["span"]
    errors = [(e["code"]["code"], e["message"], [
        (s["is_primary"], s["byte_start"], s["byte_end"], s.get("label"))
        for s in e["spans"] if s["file_name"] == str(path)])
        for e in map(json.loads, run.stderr.splitlines()) if e["level"] == "error" and e.get("code")]
    if trial["expected"] == "accepted":
        ok = run.returncode == 0 and not errors
    else:
        ok = bool(run.returncode and errors) and all(
            code == trial["expected"] and any(p and lo <= l < r <= hi for p, l, r, _ in spans)
            and any(not p and l < r < lo and "borrow" in (label or "") for p, l, r, label in spans)
            and any(not p and l >= hi for p, l, r, _ in spans) for code, _, spans in errors)
    return dict(**trial, errors=errors, agreed=ok)


if __name__ == "__main__":
    source, output = (Path(p).resolve() for p in sys.argv[1:])
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        results = list(pool.map(ask, enumerate(make_trials(source))))
    (output / "carrier-probes.json").write_text(json.dumps(results, indent=1) + "\n")
    bad = [r for r in results if not r["agreed"]]
    print("carrier probes", len(results), Counter(r["expected"] for r in results), len(bad), "errors", bad[:1])
    assert not bad
