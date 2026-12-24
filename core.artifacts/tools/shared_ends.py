"""Follow reported conflicting drops by compiler cleanup, across layout changes.

At a shared exit look for two different outcomes and one written fork.
For disjoint exits record both byte spans. Keep two replacement drops in
the inventory too, because those need separate source references.
"""

from pathlib import Path
from collections import Counter, defaultdict
import sys, os, gzip, json


def read(d, program):
    return json.load(gzip.open(d / "pages" / (program + ".json.gz")))["checks"]


def find(p, mark):
    return p["marks"]["list"][dict(p["marks"]["elements"])[mark]]


def facts(p, marks):
    witnesses = {w["body"]: w for w in p["witnesses"]}
    for mark in marks:
        for b, group in mark["reason"]["parts"]:
            w = witnesses[b]
            for c in group["causes"]:
                k = c["fact"].get("Cleanup")
                if k is None:
                    continue
                de = w["cleanup"][k]
                jump = c.get("jump")
                assert jump == de["jump"]
                what = c["data"]["Event"]["what"]
                n = de["at"] if jump is None else jump
                assert de["replaced"] == ("Old" in what.get("Destruction", {}))
                assert ("Leaves" in what) == (not de["replaced"])
                effect = (
                    what["Leaves"]["then"] if "Leaves" in what else what["Destruction"]
                )
                yield (b, k), dict(
                    body=b,
                    cleanup=k,
                    point=de["at"],
                    jump=jump,
                    marked=w["places"][n][0],
                    raw=de["frequency"],
                    old_value=de["replaced"],
                    effect=effect,
                    forks=c.get("forks", []),
                )


def compare(p, q, item):
    before = dict(facts(p, [find(p, item["mark"])]))
    assert len(before) >= 2, item
    after = {}
    for k, x in facts(q, [m for m in q["marks"]["list"] if m["kind"] == "Dot"]):
        if k in before:
            if k in after:
                assert after[k] == x
            after[k] = x
    assert before.keys() == after.keys()
    same = defaultdict(list)
    for k, x in before.items():
        y = after[k]
        for name in set(x) - {"effect", "forks"}:
            assert x[name] == y[name]
        assert x["marked"][0] <= x["marked"][1]
        if not x["old_value"]:
            same[x["jump"], x["marked"][1]].append(k)
    # A reassignment can itself be between two returns on the
    # same line. Its replacement is independent of either exit.
    exits = [x for x in after.values() if not x["old_value"]]
    assert not exits or len(exits) >= 2, item
    if not exits:
        assert all(x["old_value"] for x in before.values())
        kind = "distinct replacements"
    elif len(same) > 1:
        kind = "different jumps"
    else:
        kind = "one scope end"
    if kind == "one scope end":
        effects = {str(x["effect"]) for x in exits}
        if len(effects) > 1:
            passed = "contradiction"
        elif effects == {"IfPresent"} and all(x["forks"] for x in exits):
            passed = "conditional"
        else:
            passed = "review"
    else:
        spans = {tuple(x["marked"]) for x in (exits or after.values())}
        passed = "separate pieces" if len(spans) > 1 else "common piece"
    return dict(
        program=item["program"],
        mark=item["mark"],
        kind=kind,
        result=passed,
        prior=list(before.values()),
        current=list(after.values()),
    )


def report(old, new, out):
    rows = []
    for row in map(
        json.loads, (old / "reader-findings.jsonl").read_text().splitlines()
    ):
        if row["rule"] != "hover_contradict_drop":
            continue
        k = row["program"]
        rows.append(compare(read(old, k), read(new, k), row))
    counts = Counter(x["kind"] + " / " + x["result"] for x in rows)
    out.mkdir(parents=True, exist_ok=True)
    (out / "shared-ends.json.gz").write_bytes(
        gzip.compress(json.dumps(rows, sort_keys=True).encode(), mtime=0)
    )
    (out / "shared-ends.json").write_text(
        json.dumps(
            dict(
                reports=len(rows),
                programs=len({x["program"] for x in rows}),
                counts=counts,
            ),
            indent=2,
        )
        + "\n"
    )
    print(len(rows), counts)
    if old != new:
        assert all(
            r["result"] == "conditional" for r in rows if r["kind"] == "one scope end"
        )


if __name__ == "__main__":
    report(*map(Path, sys.argv[1:]))
