"""Inspect alternative lowerings of the same position on a single stroke.

Keep the raw missing-way count. Report the original instruction spans
and active loans of each root for all positions touched. The metadata-only
controls in arm_controls.py test a use on both sides of an or-pattern.
"""

import gzip, json, sys
from pathlib import Path
from collections import Counter


def compare(pages, report):
    cases = json.load(gzip.open(report / "entrances.json.gz"))
    rows = []
    counts = Counter()
    for name, entries in cases.items():
        interesting = [
            x
            for x in entries
            if x[0] in ("missing on one way", "error unused matching stroke")
        ]
        if not interesting:
            continue
        page = json.load(gzip.open(pages / "pages" / (name + ".json.gz")))
        for reason, body, slot, line, cut, missed, strokes in interesting:
            w = next(x for x in page["checks"]["witnesses"] if x["body"] == body)
            r = next(x for x in page["checks"]["rustc"] if x["body"] == body)
            selected = {n for _, kind, n, _, _ in strokes if kind == "here"}
            gap = w["cuts"][cut]

            def detail(n):
                location = w["locations"][n]
                site = r["sites"]["bb%d[%d]" % tuple(location)]
                ways = [e for e in gap[3] if w["edges"][e][1] == n]
                loans = {l for e in ways for l in w["active"][e]}
                relevant = [
                    k
                    for k in r["loans"]
                    if k["place"]["local"] == slot and k["loan"] in loans
                ]
                return dict(
                    point=n,
                    location=location,
                    span=site["callsite"],
                    line=site["line"],
                    ways=ways,
                    active=sorted(loans),
                    on_place=relevant,
                )

            ways = [detail(n) for n in sorted(selected | {missed})]
            if len(selected) != 1:
                result = "several active strokes or none"
            elif ways[0]["span"] != ways[-1]["span"]:
                result = "different source expressions"
            elif ways[0]["on_place"] != ways[-1]["on_place"]:
                result = "different loans on the place"
            else:
                result = "same span and loans on root"
            counts[result] += 1
            rows.append(
                dict(
                    program=name,
                    body=r["name"],
                    slot=slot,
                    line=line,
                    missing=missed,
                    positions=ways,
                    observed=reason,
                    comparison=result,
                )
            )
    out = dict(totals=counts, cases=rows)
    (report / "entrance-copies.json").write_text(
        json.dumps(out, indent=2, sort_keys=True) + "\n"
    )
    print(pages.name, dict(counts), flush=True)


if __name__ == "__main__":
    for a, b in zip(sys.argv[1::2], sys.argv[2::2], strict=True):
        compare(Path(a), Path(b))
