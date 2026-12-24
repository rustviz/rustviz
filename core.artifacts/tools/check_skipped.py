"""Try to disprove each new movement qualifier on the independent CFG.

Inputs are the first trial, including which words changed, and the later
one after counting moves of a containing place. A change of the whole
object can take a field regardless of the name used on the arrow.
"""

from collections import Counter, defaultdict
from pathlib import Path
import json, gzip, sys

sys.path.insert(0, str(Path(__file__).parent.resolve()))
from after_events import Facts, matches

first, second = map(Path, sys.argv[1:])
cases = json.load(gzip.open(first / "claim-changes.json.gz"))
counts = Counter()
files = defaultdict(set)
results = []
for k, changes in cases.items():
    p = json.load(gzip.open(second / "pages" / (k + ".json.gz")))
    d = p["checks"]
    marks = {
        h.replace(chr(57344), ""): d["marks"]["list"][i]
        for h, i in d["marks"]["elements"]
    }
    raw = {v["body"]: v for v in d["rustc"]}
    data = {w["body"]: Facts(raw[w["body"]], w) for w in d["witnesses"]}
    for case, old, new, claim in changes:
        if not new:
            continue
        mid = new[0]
        mark = marks[mid]
        b = mark["body"]
        graph = data[b]
        [(s, at)] = [
            c["fact"]["Line"]
            for f, t in mark["reason"]["parts"]
            for c in t["causes"]
            if f == b
        ]
        [statement] = p["claims"][mid]
        m = statement["claim"]["MovedOut"]
        assert dict(m, may=True) == claim["MovedOut"]
        [place] = [w["place"] for w in m["what"]]
        origins = sorted(graph.definitions(graph.starts(at), place))
        states = {what for what, *_ in origins}
        expected = states != {"moved"}
        if (
            not matches(statement["claim"], "MovedOut", expected)
            or "moved" not in states
        ):
            kind = "review"
        else:
            kind = "one way skips" if expected else "every way moves"
            assert not matches(
                {"MovedOut": dict(m, may=not expected)}, "MovedOut", expected
            )
        counts[kind] += 1
        files[kind].add(k)
        results.append(
            dict(file=k, id=mid, body=b, at=at, origins=origins, claim=m, status=kind)
        )
stats = {z: [v, len(files[z])] for z, v in counts.items()}
print(second.name, stats)
(second / "move-coverage.json.gz").write_bytes(
    gzip.compress(
        json.dumps(
            dict(counts=stats, records=results), ensure_ascii=False, indent=1
        ).encode(),
        mtime=0,
    )
)
