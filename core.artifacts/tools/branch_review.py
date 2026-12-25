"""For every new strict finding keep the exact compiler edges and single-use tests.

Usage: python3 -IB branch_review.py OUTPUT SCRATCH BASELINE NEW
No verdict is changed. Each occurrence is compared with multiplicity.
"""

from collections import Counter
import json, gzip, sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import arm_controls as checks

out, scratch, previous, current = map(Path, sys.argv[1:5])
paths = json.load((current / "sources.json").open())


def flags(root):
    return Counter(
        tuple(r[1:8])
        for r in map(json.loads, (root / "review6.jsonl").open())
        if r[0] == "review"
    )


def point_probes(name, line, probes):
    text = Path(paths[name]).read_text()
    lines = text.splitlines(True)
    one = lines[line - 1]
    # Enlarge the anchor only to distinguish identical statements.
    left = line - 1
    while text.count("".join(lines[left:line])) != 1:
        assert left > 0
        left -= 1
    prefix = "".join(lines[left : line - 1])
    for use, diagnostic in probes:
        checks.check(
            "probe_" + str(len(checks.results)),
            text,
            prefix + one,
            prefix + use + " " + one,
            diagnostic,
        )


def compare(mark, page, body, key):
    w = next(x for x in page["checks"]["witnesses"] if x["body"] == body)
    r = next(x for x in page["checks"]["rustc"] if x["body"] == body)
    cases = []
    for _, reasons in mark["reason"]["parts"]:
        for cause in reasons["causes"]:
            n = cause["at"]
            entry = dict(point=n, locations=w["locations"][n], mark=cause)
            if "End" in cause["fact"]:
                back = cause["data"]["Event"]["what"]["Transfer"]["Back"]
                val = back["from"]["value"]
                assert val["branch"] if isinstance(val, dict) and "branch" in val else back["branch"]
                place = back["to"]["value"]
                loan = place["loan"]
                e = cause["way"]
                start, end = w["edges"][e]
                assert loan not in w["active"][e]
                paths = {
                    i: (b, w["active"][i])
                    for i, (a, b) in enumerate(w["edges"])
                    if a == start
                }
                assert any(loan in v for _, v in paths.values())
                entry.update(
                    result="one release edge and one continuing edge",
                    paths=paths,
                    edge=e,
                    source=start,
                    loan=loan,
                    statement=place["what"]["text"],
                )
            else:
                state = cause["data"]["State"]["Here"]
                at = cause["fact"]["Line"][1]
                edges = [e for e, (_, b) in enumerate(w["edges"]) if b == n]
                if "Along" in at:
                    edges = [at["Along"]]
                active = {e: w["active"][e] for e in edges}
                entry.update(arriving=active, result="see insertion tests")
                if "Reference" in state or "Lent" in state:
                    if "Reference" in state:
                        x = state["Reference"]
                        target, holder = x["to"]["place"], x["what"]["place"]
                    else:
                        x = state["Lent"]
                        target, holder = x["loan"]["what"]["place"], x["by"][0]["place"]
                    loans = [
                        l
                        for l in r["loans"]
                        if l["place"] == target
                        and l["store"] == holder
                        and all(l["loan"] in ids for ids in active.values())
                    ]
                    if active and loans:
                        entry.update(
                            result="same loan, exact projection and holder on all inputs",
                            loans=loans,
                        )
            cases.append(entry)
    return cases


a, b = flags(previous), flags(current)
entries = []
totals = Counter()
for flag in sorted((b - a).elements()):
    category, name, key, *_ = flag
    page = json.load(gzip.open(current / "pages" / (name + ".json.gz")))
    marks = page["checks"]["marks"]
    mark = marks["list"][dict(marks["elements"])[key]]
    evidence = compare(mark, page, mark["body"], key)
    totals.update(z["result"] for z in evidence)
    entries.append(dict(finding=flag, evidence=evidence))
print("New", len(entries), "gone", sum((a - b).values()), dict(totals), flush=True)
(out / "branch-review.json").write_text(
    json.dumps(
        dict(new=entries, gone=sorted((a - b).elements()), totals=totals),
        indent=2,
        sort_keys=True,
    )
    + "\n"
)

# The two loops may finish without an iteration. A read inside the
# assigned path works, an unconditional read after the loop fails.
for name, label, yes, no in [
    ("edition2024__loop_always_breaks_1467", "m", 159, 162),
    ("issue_1909_review_drop", "s", 27, 29),
]:
    use = f"let _={label}.len();"
    point_probes(name, yes, [(use, None)])
    point_probes(name, no, [(use, "E0381")])
point_probes("issue_1909_review_drop", 29, [("s=String::new();", "E0384")])
# Neither the successful match nor the shadowing binding happened here.
point_probes("exit_after_nested_reinit_1135", 59, [("let _=o.as_ref();", None)])
point_probes(
    "inline__geometry_routes_sibling_brush_raw_identifier",
    6,
    [("let _=r#gen.as_str();", None)],
)
# This is inside a reserved call, before activation.
point_probes(
    "inline__review_intervals_clear_return_ends_the_restriction_3",
    6,
    [("let _=v.len();", None), ("v.clear();", "E0499")],
)
# r retains p.a but cannot retain p.b beyond the last use of r2.
point_probes("inline__two_borrows_top", 50, [("drop(p.b);", "E0505")])
point_probes(
    "inline__two_borrows_top", 51, [("drop(p.b);", None), ("drop(p.a);", "E0505")]
)
point_probes(
    "shapes__str8_match_arm_after_continuation", 21, [("let _=b.len();", "E0502")]
)
point_probes(
    "shapes__str8_match_arm_after_continuation", 22, [("let _=b.len();", None)]
)
(out / "branch-review-controls.json").write_text(
    json.dumps(checks.results, indent=2, sort_keys=True) + "\n"
)
print(
    "Insertions",
    len(checks.results),
    "accepted",
    sum(x["accepted"] for x in checks.results),
    flush=True,
)
