"""Put one use before a jump, in a guard or after a match, and ask rustc.

Pass pairs/sources.json, extension/res_1_1_jumper.rs and an output file.
The two spellings may have different line numbers. All the errors below
must point at the added use, in each spelling independently.
"""

import argparse
from collections import Counter
import json
from pathlib import Path
import re
import os
import subprocess
import tempfile


def inserted(src, which, stmt):
    jumps = list(re.finditer(r"\bcontinue[,;]", src))
    assert len(jumps) == 2
    jump = jumps[which]
    body = f"\n{stmt}\ncontinue;"
    if jump.group().endswith(","):
        body = "{" + body + "},"
    return src[: jump.start()] + body + src[jump.end() :]


def cases(pairs, result):
    for file in sorted((result.parent.parent / "success").glob("same_1_2_*.rs")):
        text = file.read_text()
        yield file.stem, "original", text, None, None
        for which in ("None", "Some(_)"):
            start = which + " => continue,"
            stmt = "drop(value);"
            assert text.count(start) == 1
            yield file.stem, which, text.replace(
                start, which + " => {\n" + stmt + "\ncontinue; },"
            ), stmt, None
        for stmt, err in [("drop(value);", "E0382"), ("drop(x);", None)]:
            start = "if x.is_empty() => {"
            assert text.count(start) == 1
            yield file.stem, "Some(x)", text.replace(
                start, start + "\n" + stmt + "\n"
            ), stmt, err
    for k, p in json.loads(pairs.read_text()).items():
        if not k.startswith("p3_5"):
            continue
        text = Path(p).read_text()
        yield k, "original", text, None, None
        for i in (0, 1):
            for stmt, err in [
                ("let _ = s.len();", None if i == 0 else "E0425"),
                ("drop(s);", None if i == 0 else "E0425"),
                ("drop(item);", "E0382" if i == 0 else None),
                ("let _ = items.len();", "E0382"),
                ("let _ = out.len();", None),
            ]:
                yield k, ("after successful guard" if i == 0 else "in None"), inserted(
                    text, i, stmt
                ), stmt, err
        for use, err in [
            ("drop(s);", "E0507"),
            ("let _ = &item;", None),
            ("drop(item);", "E0505"),
            ("let _ = out.len();", None),
        ]:
            yield k, "in guard", text.replace(
                "if s.len()", "if {\n" + use + "\ns.len()"
            ).replace("< 3 =>", "< 3 } =>"), use, err
    text = result.read_text()
    assert "Ok(t) => {}" in text
    for name, base in [
        ("moved", text),
        ("borrowed", text.replace("Ok(t)", "Ok(ref t)")),
    ]:
        yield name, "original", base, None, None
        for arm, loc, checks in [
            (
                "Ok",
                "Ok" + ("(t)" if name == "moved" else "(ref t)") + " => {",
                [
                    ("drop(x);", "E0382" if name == "moved" else None),
                    ("let _ = t.len();", None),
                ],
            ),
            ("Err", "Err(t) if flag => {", [("drop(x);", "E0382"), ("drop(t);", None)]),
            ("fallback", "_ => {", [("drop(x);", None)]),
            (
                "after match",
                "\n        }\n        ",
                [
                    ("drop(x);", "E0382" if name == "moved" else None),
                    (
                        "if let Err(y) = x { drop(y); }",
                        "E0382" if name == "moved" else None,
                    ),
                ],
            ),
        ]:
            assert base.count(loc) == 1
            for stmt, err in checks:
                yield name, arm, base.replace(loc, loc + "\n" + stmt + "\n"), stmt, err


def check(data, scratch):
    k, arm, text, stmt, code = data
    row = next((r for r, line in enumerate(text.splitlines(), 1) if line == stmt), None)
    tool = Path(os.environ["TC"]) / "bin/rustc"
    compiled = subprocess.run(
        [
            tool,
            "-",
            "--edition=2024",
            "--crate-type=lib",
            "--emit=metadata",
            "--error-format=json",
            "-Awarnings",
        ],
        cwd=scratch,
        input=text,
        capture_output=True,
        text=True,
    )
    errors = []
    for line in compiled.stderr.splitlines():
        d = json.loads(line)
        if d["level"] == "error" and d["spans"]:
            errors.append(
                dict(
                    code=d["code"]["code"],
                    message=d["message"],
                    at=[s["line_start"] for s in d["spans"] if s["is_primary"]],
                )
            )
    record = dict(source=k, arm=arm, use=stmt, line=row, expected=code, errors=errors)
    wanted = [(code, row)] if code else []
    # Moving the scrutinee in the guard also invalidates the binding
    # on a successful guard. Require both errors, at the two sites.
    if code == "E0505":
        pattern = next(
            i for i, line in enumerate(text.splitlines(), 1) if "Some(s)" in line
        )
        wanted.append(("E0382", pattern))
    record["required"] = wanted
    record["confirmed"] = (
        bool(
            compiled.returncode == 1
            and sorted((e["code"], n) for e in errors for n in e["at"])
            == sorted(wanted)
        )
        if code
        else compiled.returncode == 0 and not errors
    )
    if not record["confirmed"]:
        print(record)
    return record


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("pairs", type=Path)
    p.add_argument("result", type=Path)
    p.add_argument("out", type=Path)
    args = p.parse_args()
    with tempfile.TemporaryDirectory() as d:
        runs = [check(k, d) for k in cases(args.pairs, args.result)]
    args.out.write_text(json.dumps(runs, indent=2) + "\n")
    print(len(runs), Counter(k["expected"] for k in runs))
    assert len(runs) == 66 and all(k["confirmed"] for k in runs)


if __name__ == "__main__":
    main()
