"""Retry incomplete probes with separate logs. A process failure is never a refusal.

Record the original edition, statement and the diagnostics. If a process
fails before its answer can be read, check the same use in a reduced type
as a control. The control is a separate question.
"""

from pathlib import Path
import os, sys, json, gzip, subprocess, tempfile, time

sys.path.insert(0, str(Path(__file__).resolve().parent))
import reader_errors as reader

root, target = map(Path, sys.argv[1:])
sources = json.loads((root / "sources.json").read_bytes())
rows = []
with gzip.open(target / "prediction-cases.jsonl.gz") as f:
    for x in map(json.loads, f):
        if "decision" not in x:
            rows.append(x)


def compile_one(src):
    path = Path(tmp) / "probe.rs"
    path.write_text(src)
    started = time.monotonic()
    try:
        r = subprocess.run(
            [
                "rustc",
                "--edition=2021",
                "--crate-type=lib",
                "--emit=metadata",
                "-A",
                "warnings",
                "--error-format=json",
                "-o",
                str(path.with_suffix(".rmeta")),
                str(path),
            ],
            text=True,
            capture_output=True,
            timeout=25,
        )
    except subprocess.TimeoutExpired:
        return dict(code=None, timeout=25)
    errors = []
    issues = []
    for line in r.stderr.splitlines():
        if not line.startswith("{"):
            if len(issues) < 4:
                issues.append(line[:120])
            continue
        d = json.loads(line)
        if d.get("level") != "error" or not d.get("code"):
            continue
        errors.append(
            [
                d["code"]["code"],
                d["message"][:240],
                [
                    (a["line_start"], a["is_primary"], a.get("label") or "")
                    for a in d["spans"]
                ],
            ]
        )
    return dict(
        code=r.returncode,
        diagnostics=errors,
        process=issues,
        time=round(time.monotonic() - started, 2),
    )


with tempfile.TemporaryDirectory() as tmp:
    assert all(x["prog"] == "no_crash__type_ever_larger" for x in rows)
    for x in rows:
        src = Path(sources[x["prog"]]).read_text()
        x["original"] = compile_one(src)
        name, op, n = x["var"], x["operation"], x["line"]
        stmt = {
            "change": f"let _ = core::hint::black_box(&mut {name});",
            "move": f"core::mem::drop({name});",
            "read": f"let _ = core::hint::black_box(&{name});",
        }[op]
        x["statement"] = stmt

        def ask(src):
            lines = src.splitlines()
            lines.insert(n - 1, stmt)
            reply = compile_one("\n".join(lines))
            if reply["code"] in (0, 1):
                reply["verdict"] = reader.diagnostic(
                    reply["code"], reply["diagnostics"], n
                )
            return reply

        x["same"] = ask(src)
        simple = src.replace("Box<Nest<(T, T)>>", "Box<Nest<T>>")
        assert simple != src
        x["control"] = ask(simple)
        print(
            x["operation"],
            x["line"],
            x["original"]["code"],
            x["same"]["code"],
            x["control"]["verdict"],
            flush=True,
        )
(target / "interruptions.json").write_text(json.dumps(rows, indent=2) + "\n")
for x in rows:
    assert x["control"]["verdict"]["where"] == "at use" and not x["prediction"], x[
        "control"
    ]
