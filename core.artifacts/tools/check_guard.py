"""How long does rustc keep the loan which supplied the guard?"""
import json, subprocess, os, sys
from pathlib import Path

where = Path(sys.argv[1])
src = Path("rustviz-plugin/tests/learner/mutex_while_let_temporary.rs").read_text().splitlines(True)
rows = {}
for pos, use in [
    (13, ""), (13, "drop(queue);"), (13, "drop(jobs); drop(queue);"),
    (13, "drop(jobs);"), (14, "drop(queue);")
]:
    lines = src.copy()
    if use:
        lines.insert(pos, use + "\n")
    compiler = Path(os.environ["TC"]) / "bin" / "rustc"
    cmd = [compiler, "-", "--crate-type=lib", "--edition=2024", "--error-format=json",
           "--emit=metadata", "-Awarnings", "-o", where / "guard.rmeta"]
    result = subprocess.run(cmd, input="".join(lines), text=True, capture_output=True, timeout=45)
    errors = [d for d in map(json.loads, result.stderr.splitlines()) if d["level"]=="error" and d["code"]]
    assert result.returncode == (1 if errors else 0), result.stderr
    key = f"after L{pos} {use or 'control'}"
    rows[key] = errors
    print(key, [(x["code"]["code"], [s["label"] for s in x["spans"]]) for x in errors])
(where / "check-guard.json").write_text(json.dumps(rows,indent=2)+"\n")
