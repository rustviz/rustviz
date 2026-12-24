"""Check whether a new pointee really stays borrowed while the holder of
the old value has a destructor. Query current rustc in metadata mode.
"""

import json
import subprocess
import sys
from pathlib import Path

file = Path("rustviz-plugin/tests/rv3_issues/1734_boxed_closure_captures_deref_of_ref.rs")
source = file.read_text().splitlines(True)
assert "r = &other;" in source[6] and source[8].strip() == "}"
results = []
for test in ["", "drop(other);", "drop(s);", "drop(m); drop(other);", "drop(m); drop(s);"]:
    trial = source.copy()
    trial.insert(8, "    " + test + "\n")
    p = subprocess.run(
        ["rustc", "-", "-Awarnings", "--edition=2024", "--crate-type=lib",
         "--emit=metadata", "--error-format=json", "-o", str(Path(sys.argv[1]).with_suffix(".rmeta"))],
        input="".join(trial), text=True, capture_output=True, timeout=30,
    )
    errors = [v for v in map(json.loads, p.stderr.splitlines()) if v["level"] == "error" and v["code"]]
    assert p.returncode == (1 if errors else 0), p.stderr
    results.append([test, errors])
    print(test, [(e["code"]["code"], [s["label"] for s in e["spans"]]) for e in errors])
Path(sys.argv[1]).write_text(json.dumps(results, indent=2) + "\n")

assert [[e["code"]["code"] for e in es] for _, es in results] == [[], ["E0505"], ["E0505"], [], []]
for _, (error,) in results[1:3]:
    assert any("when `m` is dropped" in (s["label"] or "") for s in error["spans"])
