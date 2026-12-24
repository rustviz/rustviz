"""Report every reader rule against the preceding run and preserve nonzero ties."""

import sys, json
from pathlib import Path

old, new = map(Path, sys.argv[1:3])
name = "reader2" if "v2" in sys.argv[3:] else "reader"
left, right = [json.loads((d / (name + ".json")).read_text()) for d in (old, new)]
a, b = left["counts"], right["counts"]
assert a.keys() == b.keys()
still = [r for r in a if r != "total" and a[r][0] == b[r][0] and b[r][0]]
lines = [
    f"## {len(a)-1} rules from {left['run']} to {right['run']}",
    "",
    "Each pair gives findings and affected programs. Counts come from the independent reader before any correction.",
    "",
    "| Rule | Earlier | Current |",
    "|---|---:|---:|",
]
for r in a:
    lines.append(f"| {r} | {a[r][0]}/{a[r][1]} | {b[r][0]}/{b[r][1]} |")
lines += ["", "### Unchanged nonzero finding counts", ""]
for r in still:
    lines.append(f"- `{r}` remained at {b[r][0]}.")
if not still:
    lines.append("None.")
(new / (name + "-delta.md")).write_text("\n".join(lines) + "\n")
print(right["run"], name, left["run"], "->", right["run"])
for r in b:
    print(f"{r}: {a[r][0]} -> {b[r][0]}" + (" (still nonzero)" if r in still else ""))
