"""Account separately for every changed hover on a shared dot and glyph.

The direct-record comparison reports the absence of a proof on an
unlabelled glyph. Check that case and the case of two labelled nodes.
Verify both originals and the viewer's exact result in both versions.
The reporter supplies no coverage credit.
"""
from read import *
from collections import Counter
import csv

B = Path(os.environ["RUNDIR"]) / "big"
before, after, table = sys.argv[1:4]
keys = {("explain", 0, "data-tooltip-text"), ("brief", 1, "data-tooltip-brief")}
counts = Counter()
with (B/(table+".tsv")).open() as f:
    for r in csv.DictReader(f, delimiter="\t"):
        if ":call:" not in r["mark"]:
            assert "missing record" not in r["reason"]
            continue
        prefix = r["suite"]+"-" if r["suite"] in ("generated", "examples") else ""
        name = r["file"]+".z"
        for build, mode in [(before, "old"), (after, "new")]:
            tag = prefix+build
            doc = get(B/tag/name)
            hits = dict(get(B/("hit-"+tag)/name)["list"])
            i = int(r["element"])
            call = hits[i]
            assert call["id"] == r["mark"] and call["hit"]
            (j,) = [k for k, h in hits.items() if ":dot:" in h["id"] and h["words"] == call["words"]]
            assert hits[j]["hit"]
            panel = ET.fromstring(doc["timeline_panel"])
            def node(k):
                ident = hits[k]["id"]
                (n,) = [e for e in panel.iter() if e.get("data-rv-id") == ident]
                actual = [x for x in doc["audit"]["records"] if x["mark"] == ident]
                recorded = [int(s.split(":")[0]) for s in n.get("data-rv-proofs", "").split()]
                assert [x["id"] for x in actual] == recorded
                return n
            dot, glyph = node(j), node(i)
            for a in ("data-rv-line", "data-rv-var", "data-hash"):
                assert dot.get(a) and dot.get(a) == glyph.get(a)
            for a in ("x", "y"):
                assert dot.get("c"+a) and dot.get("c"+a) == glyph.get(a)
            assert dot.get("data-rv-proofs")
            assert (r["reason"] == "missing record") == (not glyph.get("data-rv-proofs"))
            for style, slot, attr in keys:
                left = html.unescape(dot.get(attr, ""))
                right = html.unescape(glyph.get(attr, ""))
                assert left and bool(right) == bool(glyph.get("data-rv-proofs"))
                assert " ".join([left, right] if right else [left]) == call["words"][slot]
                if style == r["style"]:
                    assert r[mode] == call["words"][slot]
            if r["style"] == "explain":
                counts[mode, "joined" if right else "dot only"] += 1
                print(build, name, i, "draws from", j, hits[j]["id"], "and" if right else "under", call["id"])
print(counts)
