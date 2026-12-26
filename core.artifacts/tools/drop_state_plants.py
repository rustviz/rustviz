"""Try to give an optional value a definite description and the reverse."""

from pathlib import Path
from collections import Counter
import sys, json, gzip, copy

sys.path.insert(0, str(Path(__file__).resolve().parent))
from checked_drops import faults, check
from box_exits import triangles
from field_reverse import proof
from xml.etree.ElementTree import fromstring
from field_names import tick_shape


def planted(d):
    data = json.load(open(d / "checked-drops.json"))
    counts = Counter()
    results = []
    for key, case in data["cases"].items():
        if not case["records"]:
            continue
        page = json.load(gzip.open(d / "pages" / (key + ".json.gz")))
        for w in page["checks"]["witnesses"]:
            for field in w["field_ends"]:
                fate, kind, bad = check(field)
                assert not bad
                if fate not in ("Conditional", "Always"):
                    continue
                changed = copy.deepcopy(field)
                changed["end"]["fate"]["Drop"] = (
                    "Conditional" if fate == "Always" else "Always"
                )
                assert check(changed)[2]
                counts["field certainty"] += 1
        shapes = triangles(page)
        for r in case["records"]:
            assert not faults(r)
            dot = r["claim"]["mid"]
            # One triangle describes all drops here. An optional
            # replacement can be followed on the same line by a
            # compulsory final drop of the incoming value.
            final = [
                i
                for i, q in enumerate(page["claims"][dot])
                if i != r["claim"]["j"]
                and isinstance(q["claim"], dict)
                and "ItsDropped" in q["claim"]
                and not q.get("may")
                and not q.get("when")
            ]
            if final:
                assert (
                    r["claim"]["kind"] == "OldDropped" and min(final) > r["claim"]["j"]
                )
                counts["also drops the new value"] += 1
            if shapes[dot] == "Never":
                assert r["claim"]["claim"]["when"] == "When ? returns early"
                tree = fromstring(page["timeline_panel"])
                (node,) = [e for e in tree.iter() if e.get("data-rv-id") == dot]
                shapes[dot] = tick_shape(tree, node)
                counts["exit tick"] += 1
            assert shapes[dot] == ("Always" if r["joint"] or final else "Sometimes"), (
                key,
                dot,
                shapes[dot],
                r,
            )
            for fault in ["certainty", "hover", "path", "lost evidence"]:
                bad = copy.deepcopy(r)
                if fault == "certainty":
                    bad["claim"]["conditional"] = not r["claim"]["conditional"]
                if fault == "hover":
                    bad["claim"]["text"] = [
                        (
                            "If it still owns a String, that is dropped here."
                            if r["joint"]
                            else "The String it owns is dropped here."
                        )
                    ]
                if fault == "path":
                    bad["checked"] = [
                        [[False] * len(x), route] for x, route in bad["checked"]
                    ]
                if fault == "lost evidence":
                    bad["checked"] = []
                assert faults(bad), (key, dot, fault)
                counts[fault] += 1
            results.append([key, dot, shapes[dot]])
    (d / "drop-mutants.json").write_text(
        json.dumps(dict(counts=counts, checked=results), indent=1) + "\n"
    )
    print(d.name, counts, flush=True)


if __name__ == "__main__":
    d = Path(sys.argv[1])
    for k in ["examples", "extra", "main"]:
        planted(d / k)
    if (d / "census.json").exists():
        rows = []
        for k, a, b in json.load(open(d / "census.json")):
            p = json.load(gzip.open(d / "main/pages" / (k + ".json.gz")))
            checked = proof(b, p, {"records": []})
            assert checked, (k, b)
            rows.append([k, b[0:4], checked])
        (d / "recheck.json").write_text(json.dumps(rows, indent=1) + "\n")
        print("reverse", len(rows))
