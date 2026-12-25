"""Trace the real edges from word.len() > 4 to a move or drop.

Use only the raw MIR inventory to pick both paths. Compare their effects
with the two actual dots, including the negative control on the previous
page, which put both events on a single dot.
"""

from pathlib import Path
import os, sys, json, re, gzip


def trace(raw, src):
    blocks = raw["blocks"]

    def site(at):
        return raw["sites"]["bb{}[{}]".format(*at)]

    def source(at):
        return src[slice(*site(at)["callsite"])].decode()

    [choice] = [
        b for b in blocks if b.get("switch") and source(b["end"]) == "word.len() > 4"
    ]

    def first(outcome):
        n = dict(choice["switch"]).get(str(outcome), choice["otherwise"])
        path = []
        while n not in path:
            path.append(n)
            for e in raw["events"]:
                if e["at"][0] == n and e["k"] in ("Move", "DropSite"):
                    return dict(
                        instruction=e["k"],
                        place=e["place"],
                        location=e["at"],
                        blocks=path,
                    )
            [n] = [to for to, _ in blocks[n]["targets"] if not blocks[to]["cleanup"]]
        raise AssertionError(path)

    moved = first(1)
    dropped = first(0)
    assert moved["instruction"] == "Move" and dropped["instruction"] == "DropSite"
    assert moved["place"]["local"] == dropped["place"]["local"]
    assert moved["place"]["projection"] == [{"downcast": 1}, {"field": 0}]
    assert not dropped["place"]["projection"]
    [arm] = [b for b in dropped["blocks"] if source(blocks[b]["end"]) == "Some(_)"]
    marker = blocks[arm]
    assert len(marker["checked_targets"]) > 1 and len(marker["targets"]) == 1
    assert marker["targets"][0][0] == dropped["location"][0]
    [scope] = [
        e
        for e in raw["events"]
        if e["at"][0] in dropped["blocks"]
        and e["k"] == "ScopeEnd"
        and source(e["at"]) == ")"
    ]
    assert site(scope["at"])["line"] == 4 and site(marker["end"])["line"] == 5
    return dict(
        test=choice["end"],
        accepted=moved,
        rejected=dropped,
        guard_cleanup=scope["at"],
        pattern=marker["end"],
    )


def dots(checks, place):
    marks = checks["marks"]
    result = []
    for element, i in marks["elements"]:
        m = marks["list"][i]
        if m["kind"] != "Dot":
            continue
        for b, group in m["reason"]["parts"]:
            for c in group["causes"]:
                if "Cleanup" not in c["fact"]:
                    continue
                event = c["data"]["Event"]["what"].get("Leaves")
                if not event or event["what"]["place"] != place:
                    continue
                result.append(
                    [int(re.search(r"@L(\d+):dot:", element)[1]), i, event["then"]]
                )
    return sorted(result, key=lambda z: z[0])


if __name__ == "__main__":
    old, new, out = map(Path, sys.argv[1:])
    name = "inline__loop_lanes_a_temporary_ends_in_the_arms_that_all_leave"
    src = Path(json.loads((new / "sources.json").read_text())[name]).read_bytes()
    a, b = [
        json.load(gzip.open(d / "pages" / (name + ".json.gz")))["checks"]
        for d in (old, new)
    ]
    assert a["rustc"] == b["rustc"]
    [raw] = [r for r in a["rustc"] if r["name"] == "next_long"]
    data = trace(raw, src)
    x, y = [dots(d, data["rejected"]["place"]) for d in (a, b)]
    assert len(x) == len(y) == 2 and x[0][:2] == x[1][:2] and x[0][0] == 4
    assert [r[0] for r in y] == [4, 5] and y[0][1] != y[1][1]
    assert y[0][2] == {"Moved": {"lines": [4]}} and y[1][2] == {
        "Dropped": {"noun": "Option<String>"}
    }
    data.update(before=x, after=y)
    out.mkdir(exist_ok=True, parents=True)
    print(data)
    (out / "guard-path.json").write_text(
        json.dumps(data, indent=2, sort_keys=True) + "\n"
    )
