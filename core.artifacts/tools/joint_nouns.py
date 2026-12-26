"""How many scopes speak for several cleanup actions? Count their subjects and the tests behind them."""

from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import json, sys, os, gzip


def scan(f):
    p = json.load(gzip.open(f))
    c = p["checks"]
    ws = {w["body"]: w for w in c["witnesses"]}
    s = Counter()
    out = []
    for mid, i in c["marks"]["elements"]:
        m = c["marks"]["list"][i]
        if m["kind"] != "Dot":
            continue
        for b, r in m["reason"]["parts"]:
            for cause in r["causes"]:
                if "Cleanup" not in cause["fact"]:
                    continue
                act = cause["data"]["Event"]["what"].get("Leaves")
                if not act:
                    continue
                s["leaves"] += 1
                if act["then"] == "None" or "Moved" in act["then"]:
                    continue
                name = "conditional" if act["then"] == "IfPresent" else "fixed"
                s[name] += 1
                j = cause["fact"]["Cleanup"]
                w = ws[b]
                u = w["cleanup"][j]
                if not u["in_parts"]:
                    continue
                s["parts " + name] += 1
                if u["member"]:
                    s["member " + name] += 1
                out.append(
                    dict(
                        body=b,
                        mid=mid,
                        i=j,
                        act=act,
                        member=u["member"],
                        place=u["place"],
                        tests=w["discriminants"].get(str(j), []),
                        claim=p["claims"].get(mid, []),
                    )
                )
    return s, out


if __name__ == "__main__":
    for d in map(Path, sys.argv[1:]):
        stats = Counter()
        rows = {}
        with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
            files = sorted((d / "pages").glob("*.json.gz"))
            for f, (s, r) in zip(
                files, pool.map(scan, files, chunksize=9), strict=True
            ):
                stats.update(s)
                if r:
                    rows[f.name[:-8]] = r
        print(d, len(files), stats, flush=True)
        (d / "joint-nouns.json").write_text(
            json.dumps(dict(stats=stats, cases=rows), indent=1) + "\n"
        )
