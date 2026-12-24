"""Classify branch return marks which the SVG test found off a stroke.

Record all the lines of the column and the raw holder state on the
edge. The result is a diagnostic, not a reason to dismiss a missing
stroke. Run return_dots.py on each input first, then pass pairs of
inspection and evidence directories.
"""

from pathlib import Path
import sys, collections, gzip, json


def analyze(root):
    pages = json.load(gzip.open(root / "return-dots.json.gz"))
    reports = []
    for program, records in pages.items():
        failures = [
            (key, mid, role, *dot)
            for key, mid, *dots in records
            for role, dot in zip(["holder", "lender"], dots, strict=True)
            if len(dot) == 4 and dot[-1] != "on stroke"
        ]
        if not failures:
            continue
        doc = json.load(gzip.open(root / "pages" / (program + ".json.gz")))
        q = doc["checks"]
        ms = q["marks"]
        marks = {k: ms["list"][j] for k, j in ms["elements"]}
        for (b, j, e, jump), arrow, role, name, x, y, status in failures:
            w = next(w for w in q["witnesses"] if w["body"] == b)
            rel = w["releases"][j]
            a, z = w["edges"][e]
            var = marks[name]["on"]["Column"]
            stops = [
                (s, blocked, carry)
                for s, label, h, place, stops, stores, joins in w["gap_table"]["stops"]
                if h == var["hash"]
                for edge, blocked, carry in stops
                if edge == e
            ]
            rs = [(k, m) for k, m in marks.items() if m["on"] == marks[name]["on"]]
            dot = marks[name]
            n = dot["rows"][0]
            lines = [m["rows"] for k, m in rs if "line:" in k]
            touches = [l for l in lines if min(l) <= n <= max(l)]
            others = [
                c["fact"]
                for body, part in dot["reason"]["parts"]
                for c in part["causes"]
                if c["fact"] != {"End": j}
            ]
            group = (
                "additional event on dot"
                if others
                else (
                    "line on same row"
                    if touches
                    else (
                        "blocked"
                        if any(a for _, a, _ in stops)
                        else (
                            "stopped before conflict"
                            if any(t for _, _, t in stops)
                            else "no stretch" if not lines else "gap"
                        )
                    )
                )
            )
            reports.append(
                dict(
                    program=program,
                    body=b,
                    release=j,
                    edge=e,
                    role=role,
                    group=group,
                    where=name,
                    position=[x, y],
                    status=status,
                    stops=stops,
                    at=[w["decisions"][u][0] for u in [a, z]],
                    lines=lines,
                    others=others,
                )
            )
    return reports


def main(root, dest):
    rows = analyze(root)
    counts = collections.Counter(x["role"] + " " + x["group"] for x in rows)
    before = json.loads((root / "return-dots.json").read_text())["counts"]
    assert sum(
        before.get(w + " " + s, 0)
        for w in ["holder", "lender"]
        for s in ["off stroke", "no strokes"]
    ) == len(rows)
    summary = dict(
        marks=len(rows), programs=len({x["program"] for x in rows}), groups=counts
    )
    (dest / "return-support.json").write_text(
        json.dumps(summary, indent=2, sort_keys=True) + "\n"
    )
    (dest / "return-support.json.gz").write_bytes(
        gzip.compress(json.dumps(rows, sort_keys=True).encode(), mtime=0)
    )
    print(root.name, summary)


if __name__ == "__main__":
    for folder, dest in zip(sys.argv[1::2], sys.argv[2::2], strict=True):
        main(Path(folder), Path(dest))
