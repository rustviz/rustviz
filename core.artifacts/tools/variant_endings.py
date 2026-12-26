"""For variant_probes.py. Enumerate tags in rustc's lowered graph.
In each generated function the discriminant of v is stable. A successful
match consumes a key, and each selected tag has zero or one drops left.
Only after computing all required outcomes do we read the drawn dots.
"""

from collections import Counter, defaultdict
from pathlib import Path
from xml.etree.ElementTree import fromstring
import argparse, sys, json, gzip


def obligations(b):
    graph = {q["bb"]: q for q in b["runtime_graph"] if not q["cleanup"]}
    gates = [q["dispatch"] for q in graph.values() if q["dispatch"]]
    assert gates
    owner = gates[0]["subject"]
    assert all(g["subject"] == owner for g in gates)
    tags = {q["tag"]: q["variant"] for g in gates for q in g["tags"]}
    local = owner["local"]
    steps = {r["runtime"][0]: r for r in b["runtime"] if r["glue"] and not r["cleanup"]}
    landings = defaultdict(dict)
    for tag, variant in tags.items():
        n = 0
        visited = set()
        effects = []
        actions = []
        while True:
            assert n not in visited
            visited.add(n)
            q = graph[n]
            assert local not in q["alias"] and not any(
                v == local for v, _ in q["writes"]
            )
            if q["dispatch"]:
                actions.append(tuple(q["at"]))
            if n in steps:
                z = steps[n]
                assert z["place"]["local"] == local
                proj = z["place"]["projection"]
                assert not proj or proj[0] == dict(downcast=variant)
                effects.append((n, z["type"], proj))
            if q["select"]:
                which, choices, default = q["select"]
                assert which == local
                n = dict(choices).get(tag, default)
            else:
                choices = [k for k in q["targets"] if k in graph]
                if not choices:
                    break
                (n,) = choices
        assert len(effects) <= 1
        (action,) = actions
        landings[action][tag] = effects
    assert len(landings) == 2
    for action, answers in landings.items():
        raw = [e for group in answers.values() for e in group]
        assert raw
        if all(not proj for _, _, proj in raw):
            continue
        assert all(proj for _, _, proj in raw)
        names = Counter(
            {"std::string::String": "String", "std::vec::Vec<u8>": "Vec<u8>"}[ty]
            for _, ty, _ in raw
        )
        yield action, answers, [
            (name, freq == len(answers)) for name, freq in names.items()
        ]


def actual(page, body, at):
    c = page["checks"]
    ids = dict(c["marks"]["elements"])
    w = next(w for w in c["witnesses"] if w["body"] == body)
    seen = []
    for element in fromstring(page["timeline_panel"]).iter():
        mid = element.get("data-rv-id")
        if mid not in ids:
            continue
        i = ids[mid]
        m = c["marks"]["list"][i]
        if m["kind"] != "Dot":
            continue
        parts = m["reason"]["parts"]
        for j, item in enumerate(page["claims"].get(mid, [])):
            causes = []
            for r, s in c["steps"][str(i)][j]:
                bid, group = parts[r]
                z = group["causes"][s]
                if (
                    bid == body
                    and tuple(w["locations"][z["at"]]) == at
                    and any(k in z["fact"] for k in ("Cleanup", "Member"))
                ):
                    causes.append(z["fact"])
            if not causes:
                continue
            details = json.loads(element.get("data-rv-details"))
            bullets = [
                details["items"][a]
                for a, refs in enumerate(c["bullets"][str(i)])
                if j in refs
            ]
            for claim in [item["claim"], *item.get("also", [])]:
                if type(claim) != dict:
                    continue
                plain = claim.get("ItsDropped")
                value = plain or claim.get("DroppedIfThere")
                if not value:
                    continue
                seen.append(
                    dict(
                        mid=mid,
                        causes=causes,
                        may=item.get("may", False),
                        noun=value["noun"],
                        certain=bool(plain),
                        bullets=bullets,
                        notch=element.get("data-rv-drop"),
                        triangles=[
                            child.get("style", "")
                            for child in element
                            if child.tag.endswith("polygon")
                        ],
                    )
                )
    return seen


def compare(expected, seen, all_tags):
    bad = []
    # Check the truth of each individual type as well as the joint
    # quantifier. One certain disjunction means no disjunct is
    # individually certain. Two independent conditionals would also
    # allow an exit with nothing left or one with both.
    individual = Counter()
    for row in seen:
        names = row["noun"].split(" or ")
        for name in names:
            individual[name, row["certain"] and len(names) == 1] += 1
    if Counter(expected) != individual:
        bad.append("identity or frequency")
    if len(seen) != 1 or seen[0]["certain"] != all_tags:
        bad.append("joint frequency")
    for row in seen:
        noun = row["noun"]
        if row["notch"] != ("true" if all_tags else "maybe"):
            bad.append("notch")
        ink = (
            "fill: var(--rv-drop-notch)" if all_tags else "stroke: var(--rv-drop-notch)"
        )
        if len(row["triangles"]) != 1 or ink not in row["triangles"][0]:
            bad.append("triangle")
        if row["may"]:
            bad.append("exit")

        def tells(b):
            s = b["text"]
            return (
                b.get("pieces")
                and (
                    f"The {noun} it owns is dropped here."
                    if row["certain"]
                    else f"If it still owns a {noun}, that is dropped here."
                )
                in s
            )

        if not any(map(tells, row["bullets"])):
            bad.append("bullet")
    return bad


def run(d):
    files = json.load(open(d / "sources.json"))
    stats = Counter()
    rows = {}
    for key in files:
        f = d / "pages" / (key + ".json.gz")
        stats["programs"] += 1
        if not f.exists():
            stats["undrawn"] += 1
            continue
        p = json.load(gzip.open(f))
        (body,) = [b for b in p["checks"]["rustc"] if b["name"] == "f"]
        ((at, answers, expected),) = obligations(body)
        seen = actual(p, body["body"], at)
        all_tags = all(answers.values())
        issues = compare(expected, seen, all_tags)
        rows[key] = dict(
            at=at, answers=answers, expected=expected, seen=seen, issues=issues
        )
        if issues:
            stats["wrong"] += 1
            continue
        stats["correct"] += 1
        if len(expected) > 1:
            both = [
                dict(
                    seen[0],
                    noun=n,
                    certain=False,
                    bullets=[
                        dict(
                            text=f"If it still owns a {n}, that is dropped here.",
                            pieces=[1],
                        )
                    ],
                )
                for n, _ in expected
            ]
            assert compare(expected, both, all_tags) == ["joint frequency"]
            stats["refused separate conditional statements"] += 1
        for i, z in enumerate(seen):
            for label, field in [
                ("missing", None),
                ("verb", dict(certain=not z["certain"])),
                ("owner", dict(noun="Choice")),
                ("another type", dict(noun=z["noun"] + " or Choice")),
                (
                    "one missing",
                    (
                        dict(noun=z["noun"].split(" or ")[0])
                        if " or " in z["noun"]
                        else None
                    ),
                ),
                ("bullet", dict(bullets=[])),
                ("exit", dict(may=True)),
                ("notch", dict(notch="maybe" if all_tags else "true")),
                ("triangle", dict(triangles=[])),
            ]:
                if label == "one missing" and field is None:
                    continue
                changed = (
                    seen[:i]
                    + ([] if field is None else [dict(z, **field)])
                    + seen[i + 1 :]
                )
                assert compare(expected, changed, all_tags)
                stats["refused " + label] += 1
    (d / "variant-endings.json").write_text(
        json.dumps(dict(stats=stats, cases=rows), indent=1) + "\n"
    )
    print(d, stats, flush=True)
    return stats["wrong"] + stats["undrawn"]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pages", nargs="+", type=Path)
    parser.add_argument("--baseline", action="store_true")
    args = parser.parse_args()
    if sum(run(d) for d in args.pages) and not args.baseline:
        sys.exit(1)
