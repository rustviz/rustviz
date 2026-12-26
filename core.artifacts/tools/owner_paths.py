"""Swap declarations, bindings and the field that remains a wildcard.
Read each transfer at both dots and its arrow. Check field order against
the definition, the argument place against the MIR path, and the actual
hover against that owner. Faults change just one of these at a time.
"""

from collections import Counter
from itertools import product
from pathlib import Path
import json, gzip, sys
from xml.etree.ElementTree import fromstring


def cases():
    for shape, how, order, binds, used in product(
        ["struct", "enum", "tuple", "array"],
        ["own", "mut", "shared"],
        ["ab", "ba"],
        ["xy", "yx"],
        [1, 2],
    ):
        key = "_".join(["owner", shape, how, order, binds, str(used)])
        mode = {"own": "", "mut": "ref mut ", "shared": "ref "}[how]
        fields = ",".join(k + ": T" for k in order)
        src = "enum T { Text { body: String } }\n"
        src += {
            "enum": "enum E { Pair { " + fields + " } }",
            "struct": "struct E { " + fields + " }",
            "tuple": "enum E { Pair(T,T) }",
            "array": "type E=[T;2];",
        }[shape] + "\n"
        src += "fn demo(mut p:E) {\n    let "
        patterns = []
        expected = {}
        for i, k in enumerate(order if shape in ("tuple", "array") else "ab"):
            n = binds["ab".index(k)]
            j = order.index(k)
            bound = n in "xy"[:used]
            pat = "T::Text { body: " + mode + n + " }" if bound else "_"
            if shape in ("struct", "enum"):
                pat = k + ": " + pat
            patterns.append(pat)
            if not bound:
                continue
            path = [{"downcast": 0}] if shape in ("enum", "tuple") else []
            if shape == "array":
                path.append(
                    {
                        "constant_index": {
                            "offset": j,
                            "from_end": False,
                            "min_length": 2,
                        }
                    }
                )
            else:
                path.append({"field": j})
            path.extend([{"downcast": 0}, {"field": 0}])
            prefix = {
                "struct": "p." + k,
                "enum": "the field " + k + " of the value inside Pair",
                "tuple": "the field " + str(j) + " of the value inside Pair",
                "array": f"p[{j}]",
            }[shape]
            expected[n] = (path, "the field body of the value inside Text in " + prefix)
        a, b = {
            "struct": ("E { ", " }"),
            "enum": ("E::Pair { ", " }"),
            "tuple": ("E::Pair(", ")"),
            "array": ("[", "]"),
        }[shape]
        src += a + ", ".join(patterns) + b + " = p;\n    let _pad = 1;\n    drop(x);\n"
        if used > 1:
            src += "    drop(y);\n"
        yield key, src + "}\nfn main() {}\n", expected


def check(file, expected):
    p = json.load(gzip.open(file))
    body = next(b for b in p["checks"]["rustc"] if b["name"].split("::")[-1] == "demo")
    assert body["vars"][1]["names"][0]["name"] == "p"
    stats = Counter()
    seen = Counter()
    for el in fromstring(p["timeline_panel"]).iter():
        mid = el.get("data-rv-id")
        if not mid:
            continue
        for c in p["claims"].get(mid, []):
            for a in [c["claim"], *c.get("also", [])]:
                if "Moves" in a:
                    target = a["Moves"]["to"].get("Place")
                elif "BorrowMade" in a:
                    target = a["BorrowMade"]["by"].get("Holder")
                else:
                    continue
                if not target or target["text"] not in expected:
                    continue
                n = target["text"]
                q = next(iter(a.values()))["what"]
                path, name = expected[n]
                kind = el.get("data-rv-kind")
                tip = el.get("data-tooltip-text")

                def holds(place, text, title):
                    return (
                        place == {"local": 1, "projection": path}
                        and text == name
                        and name.lower() in title.lower()
                    )

                args = q["place"], q["text"], tip
                assert holds(*args), (file.name, mid, n, args, name)
                seen[n, kind] += 1
                stats[kind] += 1
                short = "the field body of the value inside Text"
                for fault, trial in [
                    (
                        "prefix erased",
                        (args[0], short, tip.lower().replace(name.lower(), short)),
                    ),
                    ("wrong place", ({"local": 1, "projection": path[-2:]}, *args[1:])),
                    (
                        "wrong hover",
                        (*args[:2], tip.lower().replace(name.lower(), short)),
                    ),
                ]:
                    assert not holds(*trial), (mid, fault)
                    stats["rejected " + fault] += 1
    assert seen == Counter(
        {(n, k): count for n in expected for k, count in [("dot", 2), ("arrow", 1)]}
    ), (file.name, seen)
    return stats


if __name__ == "__main__":
    action, dir = sys.argv[1:]
    root = Path(dir)
    root.mkdir(exist_ok=True)
    results = {}
    stats = Counter()
    for k, code, expect in cases():
        if action == "generate":
            (root / (k + ".rs")).write_text(code)
        else:
            assert action == "check"
            result = check(root / "pages" / (k + ".json.gz"), expect)
            stats.update(result)
            results[k] = result
    if results:
        print(len(results), stats)
        (root / "owner-paths.json").write_text(
            json.dumps(dict(stats=stats, pages=results), indent=1) + "\n"
        )
