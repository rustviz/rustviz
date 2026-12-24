"""Compile copies of the same annotated assignment. Read rustc's evidence
about both loans before, between and after the two final uses, and try
dropping the second use. No code is linked or executed.
"""

import json
import subprocess
import sys
from pathlib import Path


source = Path("rustviz-plugin/tests/borrow_end_nll.rs").read_text().splitlines(True)
assert "(m1, m2)" in source[69] and "m1.push" in source[70] and "m2.push" in source[71]


def ask(var, line, second=True):
    src = source.copy()
    if not second:
        src[71] = "\n"
    if var:
        src[line - 1 : line - 1] = [f"    let _check = &mut {var};\n"]
    p = subprocess.run(
        [
            "rustc", "-", "--crate-name=probe", "--crate-type=lib", "-Awarnings",
            "--edition=2024", "--emit=metadata", "--error-format=json", "-o", str(Path(sys.argv[1]).with_suffix(".rmeta")),
        ],
        input="".join(src),
        capture_output=True,
        text=True,
        timeout=30,
    )
    errors = []
    for raw in p.stderr.splitlines():
        d = json.loads(raw)
        if d["level"] == "error" and d["code"]:
            errors.append(
                dict(code=d["code"]["code"], message=d["message"],
                     places=[[s["line_start"], s["label"], s["text"][0]["text"]]
                             for s in d["spans"]])
            )
    assert p.returncode == (1 if errors else 0), p.stderr
    assert [d["code"] for d in errors] == (["E0499"] if var and line < 73 and second else [])
    return dict(insert=var, before=line, both=second, errors=errors)


data = [ask(None, 0)]
for name in ["u", "w"]:
    for n in [71, 72, 73]:
        data.append(ask(name, n))
    data.append(ask(name, 72, False))

Path(sys.argv[1]).write_text(json.dumps(data, indent=2) + "\n")
print("swap probes", len(data), "rejected", sum(bool(a["errors"]) for a in data))
