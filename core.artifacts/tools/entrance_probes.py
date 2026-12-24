"""Repeat new insertion disagreements, including the previous iteration.

Keep all the original reports. Insert a read at the same location, and
check the span of the first move on each rejected repeat. Compile to
metadata only. Pass inbox/ask.py, old and new op directories and OUT.
"""

import sys, json, tempfile, importlib.util
from pathlib import Path

ask, old, new, out = map(Path, sys.argv[1:])
spec = importlib.util.spec_from_file_location("ask", ask)
probe = importlib.util.module_from_spec(spec)
sys.argv = [str(ask), ".", str(new), "1"]
spec.loader.exec_module(probe)


def questions(d):
    result = {}
    for line in (d / "exact.jsonl").open():
        i = json.loads(line)
        if i[1] in [
            "different body",
            "different declaration",
            "no HIR column",
            "unresolved name",
            "probe failed",
        ]:
            continue
        result[i[0], i[2], i[8], i[3], i[4], tuple(i[13]), i[5]] = i
    return result


def trial(src, row, expr):
    text = probe.put(src, row - 1, expr)
    with tempfile.TemporaryDirectory() as home:
        ok, msgs = probe.rustc(home, text)
    errors = probe.errors(msgs, row, len(expr) + 1)
    spans = [
        [s["line_start"], s["column_start"], s.get("label"), s["is_primary"]]
        for d in msgs
        if d.get("level") == "error"
        for s in d.get("spans", [])
    ]
    return dict(expression=expr, accepted=ok, errors=errors, spans=spans)


a, b = map(questions, (old, new))
rows = []
bad = []
for key in sorted(b.keys() - a.keys()):
    group, path, body, row, label, ident, op = key
    lines = Path(path).read_text().rstrip("\n").split("\n")
    take = probe.OPS[op].format(label)
    experiment = trial(lines, row, take)
    read = trial(lines, row, probe.OPS["read"].format(label))
    leave = trial(lines, row, take + " return __mk();")
    first = [
        s
        for s in experiment["spans"]
        if s[0] == row
        and s[1] <= len(take) + 1
        and "previous iteration" in (s[2] or "")
    ]
    if (
        group != "state"
        or op != "move"
        or not first
        or experiment["accepted"]
        or not read["accepted"]
        or not leave["accepted"]
    ):
        bad.append(key)
    rows.append(
        dict(
            original=b[key],
            key=key,
            probe=experiment,
            read=read,
            leave=leave,
            prior=first,
        )
    )
out.mkdir(exist_ok=True, parents=True)
(out / "entrance-probes.json").write_text(
    json.dumps(dict(rows=rows, unresolved=bad), indent=2, sort_keys=True) + "\n"
)
print(new.name, len(rows), "new questions", len(bad), "unresolved", bad[:2])
if bad:
    sys.exit(1)
