"""Require each formerly silent group with exactly one survivor to supply
one certain consequence with all of the right witnesses and a filled triangle."""

import gzip, json, re, sys
from collections import Counter
from copy import deepcopy
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from joint_drops import single


def failures(r):
    if not single(r) or not r["ways"] or {len(e) for e in r["ways"]} != {1}:
        return {"ways"}
    if {n for seq in r["ways"] for n in seq} != set(r["blocks"]):
        return {"untaken"}
    if not r["types"] or len(set(r["types"].values())) != 1:
        return {"types"}
    if len(r["dots"]) != 1:
        return {"count"}
    noun = re.sub(r"(?:\b\w+::)+", "", next(iter(r["types"].values())))
    d = r["dots"][0]
    problems = set()
    if r["hidden"] or {i for i, _ in d["anchors"]} != set(r["ids"]):
        problems.add("evidence")
    for i, cause in d["anchors"]:
        e = cause["Event"]
        if e["may"] or e["what"]["Leaves"]["then"] != {"Dropped": {"noun": noun}}:
            problems.add("reason")
    claims = [(i, q) for i, q in enumerate(d["claims"]) if "ItsDropped" in q["claim"]]
    if (
        len(claims) != 1
        or claims[0][1].get("may")
        or claims[0][1]["claim"] != {"ItsDropped": {"noun": noun}}
    ):
        problems.add("claim")
    if sorted(d["linked"]) != sorted(r["ids"]):
        problems.add("link")
    if (
        sum(
            "The " + noun + " it owns is dropped here." in q["text"] for q in d["items"]
        )
        != 1
    ):
        problems.add("noun")
    if (
        d["drop"] != "true"
        or len(d["triangles"]) != 1
        or "fill: var(--rv-drop-notch)" not in d["triangles"][0]
    ):
        problems.add("triangle")
    return problems


def check(before, current):
    old = json.load(open(before / "joint-drops.json"))["cases"]
    now = json.load(open(current / "joint-drops.json"))["cases"]
    counts = Counter()
    checked = []
    for k, parts in old.items():
        for prior in parts:
            if not single(prior) or prior["hidden"] != prior["ids"]:
                continue
            (r,) = [
                z
                for z in now[k]
                if (z["body"], z["point"], z["jump"])
                == (prior["body"], prior["point"], prior["jump"])
            ]
            for key in ("places", "ids", "ways", "types", "blocks"):
                assert r[key] == prior[key], (k, key)
            assert len(r["dots"]) == 1, k
            p = json.load(gzip.open(current / "pages" / (k + ".json.gz")))["checks"]
            dot = r["dots"][0]
            num = dict(p["marks"]["elements"])[dot["mid"]]
            refs = p["marks"]["list"][num]["reason"]["parts"]
            linked = []
            for n, q in enumerate(dot["claims"]):
                if "ItsDropped" not in q["claim"]:
                    continue
                for part, j in p["steps"][str(num)][n]:
                    f = refs[part][1]["causes"][j]["fact"]
                    if "Cleanup" in f:
                        linked.append(f["Cleanup"])
            dot["linked"] = linked
            assert not failures(r), (k, failures(r), r)
            checked.append([k, dot["mid"], linked])

            def plant(name, test, fn):
                bad = deepcopy(r)
                fn(bad, bad["dots"][0])
                assert test in failures(bad), (name, k, test)
                counts[name] += 1

            plant("no survivor on one pass", "ways", lambda z, d: z["ways"].append([]))
            plant(
                "two survivors on one pass",
                "ways",
                lambda z, d: z["ways"].append(z["blocks"]),
            )
            plant(
                "one landing omitted",
                "evidence",
                lambda z, d: z["hidden"].append(z["ids"][0]),
            )
            plant("lost one cause", "evidence", lambda z, d: d["anchors"].pop())
            plant("lost link", "link", lambda z, d: d["linked"].pop())
            plant(
                "uncertain cause",
                "reason",
                lambda z, d: d["anchors"][0][1]["Event"].update(may=True),
            )
            plant("lost claim", "claim", lambda z, d: d["claims"].clear())
            plant(
                "wrong type",
                "noun",
                lambda z, d: [
                    i.update(text="The tuple it owns is dropped here.")
                    for i in d["items"]
                ],
            )
            plant("no triangle", "triangle", lambda z, d: d["triangles"].clear())
            plant(
                "hollow with solid attribute",
                "triangle",
                lambda z, d: d.update(
                    triangles=["fill: none; stroke: var(--rv-drop-notch)"]
                ),
            )
    assert checked
    (current / "joint-mutations.json").write_text(
        json.dumps(dict(counts=counts, checked=checked), indent=1) + "\n"
    )
    print(current.name, len(checked), sum(counts.values()), counts)


if __name__ == "__main__":
    check(*map(Path, sys.argv[1:]))
