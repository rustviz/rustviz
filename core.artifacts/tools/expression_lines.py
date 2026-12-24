"""Compare every rendered silent stroke and keep the rest of the page fixed.

Usage: expression_lines.py BEFORE AFTER OUTPUT [BEFORE AFTER OUTPUT ...]
The independent state check lives in structure.rs. Here we inspect the SVG
that actually reaches the browser, including the dashes and pointer flags.
"""

import json, re, gzip, sys, os
from html import unescape
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

silent = re.compile(
    r'<g pointer-events="none" [^>]*data-rv-kind="(?:branch_)?line"[^>]*>.*?</g>', re.S
)
attrs = re.compile(r' data-rv-([a-z-]+)="([^"]*)"')


def geometry(mark, hollow):
    # Two rails are offset symmetrically from the same centre. Compare
    # every bend and every inlet, even when the number of rails changes.
    vectors = []
    for line in re.findall(r"<polyline [^>]*>", mark):
        points = re.search(' points="([^"]+)"', line)[1]
        group = re.search(' data-hash="([^"]+)"', line)[1]
        vectors.append(
            (group, [float(c) for p in points.split() for c in p.split(",")])
        )
    count = 2 if hollow else 1
    paths = []
    for i in range(0, len(vectors), count):
        a, b = vectors[i], vectors[i + count - 1]
        assert a[0] == b[0] and len(a[1]) == len(b[1]) and len(a[1]) % 2 == 0
        paths.append(
            (a[0], [round((x + y) * 0.5, 7) for x, y in zip(a[1], b[1], strict=True)])
        )
    return paths


def split(doc):
    page = doc["timeline_panel"]
    claims = doc["claims"].copy()
    ink = []
    # Count all marks in document order before taking any out. The
    # renderer numbers collisions on identity *including* the state.
    seen = Counter()
    for token in re.findall(' data-rv-id="([^"]*)"', page):
        base = re.sub(r"#[0-9]+$", "", token)
        seen[base] += 1
        assert token == (base if seen[base] == 1 else f"{base}#{seen[base]}"), token

    def take(m):
        mark = m[0]
        data = dict(attrs.findall(mark))
        raw = data["id"]
        data["id"] = unescape(raw)
        lines = re.findall('<polyline [^>]*class="(.*?)"[^>]*>', mark)
        assert lines and len(set(lines)) == 1 and "tooltip" not in mark
        assert "9 5;" not in mark
        dashed = "stroke-dasharray: 4 4;" in mark
        assert not dashed or lines[0] == "hollow"
        assert not claims[data["id"]]
        claims.pop(data["id"])
        brush = "unusable" if dashed else lines[0]
        state = {
            "unusable": "full_privilege_uninit",
            "part": "full_privilege_uninit",
            "solid": "full_privilege",
            "lent": "revoked_privilege",
            "hollow": "partial_privilege",
        }[brush]
        # Rebuild the ID independently, including truncation of long
        # identifiers. Compare actual columns, rows and paths in order.
        assert data.pop("state") == state, data
        prefix = re.sub(r"\s", "_", data["var"]) + "@L" + data["line"]
        if "line-end" in data:
            prefix += "-" + data["line-end"]
        prefix += ":" + data["kind"]
        expected = (prefix + ":" + state)[:112]
        if "&" in expected and ";" not in expected.rsplit("&", 1)[-1]:
            expected = expected.rsplit("&", 1)[0]
        assert re.sub(r"#[0-9]+$", "", raw) == expected, data
        data["id"] = prefix
        data["geometry"] = geometry(mark, lines[0] == "hollow")
        ink.append((data, brush))
        return "<silent/>"

    return silent.sub(take, page), ink, claims


def inspect(item):
    prev, current, name = item
    a, b = [
        json.load(gzip.open(p / "pages" / (name + ".json.gz"))) for p in (prev, current)
    ]
    before, first, left = split(a)
    after, last, right = split(b)
    errors = [key for key in ["height", "code_panel"] if a[key] != b[key]]
    if left != right:
        errors.append("other claims")
    if before != after:
        errors.append("other ink or text")
    if [id for id, _ in first] != [id for id, _ in last]:
        errors.append("stroke position")
    changed = [(mark, x, y) for (mark, x), (_, y) in zip(first, last) if x != y]
    return (
        name,
        Counter(x for _, x in first),
        Counter(y for _, y in last),
        changed,
        errors,
        a["claims"] != b["claims"],
    )


def compare(prev, current, out):
    names = [set(json.load((d / "sources.json").open())) for d in [prev, current]]
    jobs = [(prev, current, key) for key in sorted(names[0] & names[1])]
    ink1, ink2, kinds = Counter(), Counter(), Counter()
    rows = {}
    failed = {}
    renamed = 0
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for key, x, y, p, errors, diff in pool.map(inspect, jobs, chunksize=8):
            renamed += diff
            ink1.update(x)
            ink2.update(y)
            kinds.update(a + " to " + b for _, a, b in p)
            if p:
                rows[key] = p
            if errors:
                failed[key] = errors
    result = dict(
        programs=len(jobs),
        added=sorted(names[1] - names[0]),
        removed=sorted(names[0] - names[1]),
        before=ink1,
        after=ink2,
        changed_empty_claim_keys=renamed,
        changes=kinds,
        programs_changed=len(rows),
        errors=failed,
    )
    out.mkdir(parents=True, exist_ok=True)
    (out / "expression-lines.json").write_text(
        json.dumps(result, indent=2, sort_keys=True) + "\n"
    )
    with gzip.open(out / "expression-lines.json.gz", "wt") as f:
        json.dump(rows, f)
    print(current.name, str(result)[:490], flush=True)
    return bool(failed or result["removed"])


if __name__ == "__main__":
    args = iter(map(Path, sys.argv[1:]))
    sys.exit(max(compare(a, b, c) for a, b, c in zip(args, args, args, strict=True)))
