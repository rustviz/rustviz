"""Repeat every independent reader prediction mismatch and isolate paired holders.

For captures, a later refusal is different from a refusal on the probe.
Keep the MIR environment on both sides so a change of capture is visible.
"""

from concurrent.futures import ThreadPoolExecutor
from collections import Counter
from pathlib import Path
import json
import gzip
import os
import re
import subprocess
import sys
import tempfile

root = Path(sys.argv[1])
dest = Path(sys.argv[2])
sources = json.load(open(root / "sources.json"))
findings = list(map(json.loads, open(root / "reader2-findings.jsonl")))


def compile_copy(program, lines, names, row, statement):
    src = lines[: row - 1] + [statement] + lines[row - 1 :]
    with tempfile.TemporaryDirectory() as folder:
        work = Path(folder)
        (work / "probe.rs").write_text("\n".join(src) + "\n")
        cmd = [
            str(Path(os.environ["TC"]) / "bin" / "rustc"),
            "--edition=" + ("2024" if program.startswith("edition2024__") else "2021"),
            "--crate-type=lib",
            "--emit=metadata",
            "--error-format=json",
            "-A",
            "warnings",
            "-Zdump-mir=built",
            "-Zdump-mir-dir=mir",
            "-Zdump-mir-graphviz=no",
            "probe.rs",
        ]
        run = subprocess.run(cmd, cwd=work, capture_output=True, text=True, timeout=20)
        errors = []
        for msg in run.stderr.splitlines():
            r = json.loads(msg)
            if r["level"] != "error" or not r.get("spans"):
                continue
            spans = [
                [s["line_start"], s["column_start"], s["is_primary"], s["label"]]
                for s in r["spans"]
                if s["file_name"] == "probe.rs"
            ]
            errors.append([(r["code"] or {}).get("code"), r["message"], spans])
        assert (run.returncode == 0) == (not errors), run.stderr[:1000]
        fields = []
        for path in sorted((work / "mir").glob("*.mir")):
            mir = path.read_text()
            sig = re.search(r"^fn (.+?)\(_1: (.*)$", mir, re.M)
            if not sig or "{closure" not in sig[1]:
                continue
            for name in names:
                for place in re.findall(
                    r"^\s*debug " + re.escape(name) + r" => (.*?);", mir, re.M
                ):
                    env = "owned"
                    if place.startswith("(*("):
                        env = "mutable" if ": &mut " in place else "shared"
                    fields.append([sig[1], name, env, place, sig[0]])
        return dict(statement=statement, errors=errors, fields=fields)


def lines(name):
    return Path(sources[name]).read_text().splitlines()


def repeat(r):
    prog, row = r["program"], r["line"]
    op, x = re.search(r"predicts '(\w+)' of '(.+?)' is", r["why"]).groups()
    src = lines(prog)

    def ask(stmt):
        return compile_copy(prog, src, [x], row, stmt)

    before = ask("let _ = ();")
    assert not before["errors"], r
    expr = {
        "move": f"core::mem::drop({x});",
        "change": f"let _ = core::hint::black_box(&mut {x});",
        "read": f"let _ = core::hint::black_box(&{x});",
    }[op]
    after = ask(expr)
    direct = [
        code
        for code, msg, spans in after["errors"]
        if any(i == row and p for i, c, p, l in spans)
    ]
    a, b = (set(tuple(x[:3]) for x in z["fields"]) for z in (before, after))
    category = "no change proved"
    if direct:
        category = "here " + "+".join(sorted(set(direct)))
    elif a - b and b - a:
        category = (
            "capture "
            + ",".join(sorted({x[2] for x in a - b}))
            + " to "
            + ",".join(sorted({x[2] for x in b - a}))
        )
    elif after["errors"]:
        category = "elsewhere " + "+".join(sorted(set(x[0] for x in after["errors"])))
    return dict(
        finding=r, at=row, op=op, name=x, category=category, before=before, after=after
    )


def pair_change(task):
    program, row, first, second, x, mask = task
    src = lines(program)
    remove = {first: 1, second: 2}
    removed = []
    for n, bit in remove.items():
        if mask & bit:
            removed.append(src[n - 1].strip())
            src[n - 1] = ""
    control = compile_copy(program, src, [x], row, "let _ = ();")
    assert not control["errors"], task
    reply = compile_copy(program, src, [x], row, f"let _ = &mut {x};")
    codes = [
        code
        for code, msg, spans in reply["errors"]
        if any(i == row and p for i, c, p, l in spans)
    ]
    assert codes or not reply["errors"], task
    return dict(
        program=program,
        row=row,
        remove=removed,
        variable=x,
        mask=mask,
        result=codes or ["ok"],
        details=reply,
    )


if __name__ == "__main__":
    tasks = []
    # Keep both sets of examples even after the reader stops flagging
    # them. A diagnostic picks just one later use. Removing each use
    # in turn distinguishes an address from the loans that use keeps.
    samples = {
        ("borrow_end_nll", 71): ("m1.", "m2.", "u", "w"),
        ("destructure_cycle_1343", 22): ("m1.", "m2.", "u", "w"),
        ("ref_swap_keeps_borrow", 25): ("m1.", "m2.", "u", "w"),
        ("known_bugs__1625_repoint_live_reborrow", 9): ("*r =", "*a =", "x", "y"),
        ("known_bugs__1625_repoint_live_reborrow", 22): (
            "*cursor =",
            "*first =",
            "old",
            "new",
        ),
        ("rv3_issues__1625_repoint_with_live_reborrow", 7): ("*r =", "*a =", "x", "y"),
    }
    sys.path.insert(0, str(Path(__file__).parent))
    from reader_targets import check

    verified_targets = check(lines, compile_copy, findings, dest)
    unfamiliar = (
        {
            (r["program"], r["line"])
            for r in findings
            if r["rule"] == "ref_target_rustc_mismatch"
        }
        - samples.keys()
        - verified_targets
    )
    assert not unfamiliar, unfamiliar
    for (program, row), (left, right, old, new) in samples.items():
        a, b = lines(program)[row - 1 : row + 1]
        assert a.strip().startswith(left) and b.strip().startswith(right), (
            program,
            a,
            b,
        )
        tasks.extend(
            (program, at, row, row + 1, x, mask)
            for x in (old, new)
            for mask in range(4)
            for at in range(row, row + 3)
        )
    tasks.extend(
        ("inline__two_borrows_top", 47, 50, 52, "p", mask) for mask in range(4)
    )
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        results = list(
            pool.map(
                repeat, (r for r in findings if r["rule"] == "predict_rustc_disagree")
            )
        )
        pairs = list(pool.map(pair_change, tasks))
    # Two by two matrix, before each use and after both. In a swap
    # each use keeps both origins. After a reassignment only the
    # surviving reborrow needs the old loan, and it also keeps the new.
    for t, result in zip(tasks, pairs, strict=True):
        program, at, first, second, x, mask = t
        if program == "inline__two_borrows_top":
            expect = ["E0596"] if mask == 3 else ["E0502", "E0596"]
        else:
            a, b, old, new = samples[program, first]
            both = a.startswith("m1.") or x == new
            live = (at <= first and not mask & 1 and both) or (
                at <= second and not mask & 2
            )
            expect = ["E0499"] if live else ["ok"]
        assert sorted(result["result"]) == expect, (t, result)
    print("paired uses", len(pairs), "verified")
    counts = Counter((r["category"], r["op"]) for r in results)
    print(len(results), dict(counts))
    for row in pairs:
        if row["program"] in ("ref_swap_keeps_borrow", "inline__two_borrows_top"):
            print(row["row"], row["variable"], row["mask"], row["result"])
    dest.mkdir(exist_ok=True, parents=True)
    for key, data in (("paired", pairs), ("environments", results)):
        (dest / (key + ".json.gz")).write_bytes(
            gzip.compress(json.dumps(data, ensure_ascii=False).encode(), mtime=0)
        )
    (dest / "changes.json").write_text(
        json.dumps([[*k, n] for k, n in sorted(counts.items())], indent=2) + "\n"
    )
