"""Inspect the exceptions of reader_errors.py without changing its scores.

python3 -IB direction_replay.py ROUND ROUND_ARTIFACTS
The input is the same per-round folder as for reader_followup, with the
fourth reader's findings and raw answers from both directions as well.
"""

from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import json, sys, gzip, os, re

root, target = map(Path, sys.argv[1:])
sys.path.insert(0, str(Path(__file__).resolve().parent))
import reader_followup as mir


def receiver(header):
    param = header.partition("(_1: ")[2]
    if param.startswith("&mut "):
        return "mutable"
    if param.startswith("&"):
        return "shared"
    return "owned"


def field_change(original, new):
    # Compare the same debug binding within one specific closure. Ordinals
    # (and source lines, kept identical by the empty control) stay fixed.
    result = []

    def fields(obj):
        by = defaultdict(list)
        for sig, name, mode, place, header in obj["fields"]:
            if re.search(r"\b_1\b", place):
                by[sig, name].append((mode, receiver(header), place))
        return by

    a, b = fields(original), fields(new)
    for sig, name in sorted(a.keys() & b.keys()):
        if len(a[sig, name]) != 1 or len(b[sig, name]) != 1:
            continue
        before, after = a[sig, name][0], b[sig, name][0]
        if before[:2] != after[:2]:
            result.append(dict(function=sig, name=name, prior=before, now=after))
    return result


def replay(case):
    prog, row, x, op = [case[k] for k in ("prog", "line", "var", "operation")]
    lines = mir.lines(prog)

    def compile(statement):
        return mir.compile_copy(prog, lines, [x], row, statement)

    before = compile("let _ = ();")
    assert not before["errors"], (case, before)
    expr = {
        "move": f"core::mem::drop({x});",
        "change": f"let _ = core::hint::black_box(&mut {x});",
        "read": f"let _ = core::hint::black_box(&{x});",
    }[op]

    def branch(stmt):
        return "if false { " + stmt + " loop {} }"

    first = compile(expr)
    second = compile(branch(expr))
    for trial, old in ((first, "straight"), (second, "branch")):
        assert bool(trial["errors"]) == (case[old]["where"] != "accepted"), (
            case,
            trial,
        )
        trial["changes"] = field_change(before, trial)
    trial = first if case["direction"] == "straight" else second
    item = dict(test=case, control=before, straight=first, branch=second)
    if trial["changes"]:
        item["evidence"] = "changed capture"
    elif op == "move" and any(
        e[0] == "undropped_manually_drops" for e in trial["errors"]
    ):
        # drop(ManuallyDrop) is itself a deny-by-default lint. Moving
        # to a fresh local does the same transfer without this lint.
        name = "__rustviz_fresh_binding"
        assert not any(name in ln for ln in lines)
        transfer = f"let {name} = {x};"
        item["transfer"] = check = compile(
            transfer if trial is first else branch(transfer)
        )
        item["evidence"] = (
            "fresh local accepts move" if not check["errors"] else "examine transfer"
        )
    elif case["decision"] == "same":
        item["evidence"] = "same for selected direction"
    elif case[case["direction"]]["where"] == "across previous conflict":
        item["evidence"] = "earlier operation conflicts"
    elif (
        op in ("change", "move")
        and not case["prediction"]
        and all(
            any(
                code == "E0525"
                and "implements the `Fn` trait" in reason
                and any(
                    line == row
                    and not primary
                    and f"variable `{x}`" in label
                    and ("`FnOnce`" if op == "move" else "`FnMut`") in label
                    for line, primary, label in spans
                )
                for code, reason, spans in errors
            )
            for errors in (case["errors"], case["isolated_errors"])
        )
    ):
        item["evidence"] = "Fn bound rejects inserted capture use"
    else:
        item["evidence"] = "review"
    return item


def key(x):
    return x["prog"], x["line"], x["mark"], x["operation"]


with gzip.open(target / "directions-review.json.gz") as f:
    by_key = {key(x): x for x in json.load(f)}
with gzip.open(target / "reader4-findings.jsonl.gz") as f:
    raw = [json.loads(r) for r in f]
predictions = set()
for r in raw:
    if not r["rule"].startswith("predict_"):
        continue
    operation = (
        "change"
        if r["rule"] == "predict_rustc_ref_not_mut"
        else re.search("predicts '(\\w+)'", r["why"])[1]
    )
    predictions.add((r["program"], r["line"], r["mark"], operation))
with gzip.open(target / "prediction-cases.jsonl.gz") as f:
    for x in map(json.loads, f):
        if key(x) in predictions:
            by_key[key(x)] = x
assert predictions <= by_key.keys()
tasks = list(by_key.values())
for x in tasks:
    x["in_reader_findings"] = key(x) in predictions
with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
    results = list(pool.map(replay, tasks))
records = Counter(
    (r["test"]["decision"], r["evidence"], r["test"]["operation"]) for r in results
)


def count(group):
    return [
        [a, b, n]
        for (a, b), n in sorted(
            Counter((r["test"]["decision"], r["evidence"]) for r in group).items()
        )
    ]


changes = Counter(
    (t["prior"][0], t["prior"][1], t["now"][0], t["now"][1])
    for r in results
    for t in r[r["test"]["direction"]]["changes"]
)
stats = dict(
    requested=len(tasks),
    programs=len({r["test"]["prog"] for r in results}),
    evidence=[[a, b, c, n] for (a, b, c), n in sorted(records.items())],
    captures=[[*k, n] for k, n in sorted(changes.items())],
    reader=count(r for r in results if r["test"]["in_reader_findings"]),
    directions=count(r for r in results if r["test"]["decision"] != "same"),
)
(target / "direction-replay.json").write_text(json.dumps(stats, indent=2) + "\n")
(target / "direction-replay.json.gz").write_bytes(
    gzip.compress(json.dumps(results, ensure_ascii=False).encode(), mtime=0)
)
print(stats)
for r in results:
    if r["evidence"] != "review":
        continue
    t = r["test"]
    print(
        *(t[k] for k in ("prog", "line", "var", "operation", "decision")),
        t["straight"],
        t["branch"],
    )
