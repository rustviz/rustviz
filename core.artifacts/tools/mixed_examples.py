"""Check individual uses where printing separate source rows changes the reading.

Run in the worktree with an output directory as argument. Only request
compiler metadata. In particular, use patterns to let rustc distinguish
array elements instead of borrowing the entire array before indexing.
"""
from collections import Counter
from pathlib import Path
import json
import sys

sys.path.insert(0, str(Path(__file__).parent))
from holder_gaps import compile_copy


def cases():
    for line, ok, bad in [
        (3, ["p", "p.a", "p.b"], []),
        (4, ["p.a"], ["p", "p.b"]),
        (8, ["first"], ["p", "p.a", "p.b"]),
        (35, ["item", "text"], []),
        (36, ["item"], ["text"]),
        (42, ["name"], ["item", "text"]),
    ]:
        for part in ok + bad:
            yield "rare/intact_drop_fields", line, f"let _check = &{part};", part in bad
    for line in (21, 22, 23):
        for i in range(3):
            pattern = ["_"] * 3
            pattern[i] = "ref extra"
            code = "let [" + ", ".join(pattern) + "] = rs;"
            yield "slice_patterns_all_elems_1302", line, code, line == 23 or (line == 22 and i == 0)


def run(dest):
    dest.mkdir(parents=True, exist_ok=True)
    results = []
    counts = Counter()
    for name, n, code, bad in cases():
        src = (Path("rustviz-plugin/tests") / (name + ".rs")).read_text().splitlines(keepends=True)
        src.insert(n - 1, "    " + code + "\n")
        errors = compile_copy(dest / "copy.rs", "".join(src))
        assert bad == bool(errors) and all(
            e["code"] == "E0382" and any(k == n and primary for k, primary, _ in e["labels"])
            for e in errors
        ), (n, code, errors)
        counts["E0382" if errors else "accepted"] += 1
        results.append(dict(program=name, before=n, insertion=code, diagnostics=errors))
    print(counts)
    (dest / "copies.json").write_text(json.dumps(results, indent=2) + "\n")


if __name__ == "__main__":
    run(Path(sys.argv[1]))
