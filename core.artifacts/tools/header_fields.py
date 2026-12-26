"""Which field headers have a source occurrence at their actual anchor?

Check the declaration piece against the raw local's anchor and the field
name. A local binding declared before a field use is not the use. Only
count direct projections that start exactly at the compiler's location.
"""

from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import re, os, sys, json, gzip


def audit(job):
    path, source = job
    page = json.load(gzip.open(path))
    c = page["checks"]
    bs = {b["body"]: b for b in c["rustc"]}
    src = Path(source).read_text(encoding="utf-8-sig").encode()
    stats = Counter()
    rows = []
    for mid, i in c["marks"]["elements"]:
        m = c["marks"]["list"][i]
        if m["kind"] != "Header":
            continue
        stats["all"] += 1
        col = m["on"]["Column"]
        p = col["places"][0]
        proj = p["projection"]
        if not proj or "field" not in proj[-1]:
            continue
        stats["fields"] += 1
        b = bs[col["body"]]
        v = b["vars"][p["local"]]
        segments = col["label"].split(".")
        if len(segments) < 2:
            continue
        ranges = {
            tuple(z["piece"])
            for body, part in m["reason"]["parts"]
            for z in part["causes"]
            if z.get("piece")
        }
        if not ranges:
            stats["no piece"] += 1
        a, z = v["source"]["callsite"]
        ref = src[a:z].decode()
        if v["static"]:
            stats["from static"] += 1
        pattern = rb"\s*\.\s*".join(re.escape(x.encode()) for x in segments[1:])
        match = re.compile(rb"\s*\.\s*" + pattern + rb"(?![a-zA-Z0-9_])").match(src, z)
        if match is None:
            stats["no written suffix"] += 1
            continue
        target = a, match.end()
        if ranges == {target}:
            status = "full"
        elif ranges == {(a, z)}:
            status = "root only"
        else:
            status = "other"
        if not ranges:
            status = "silent"
        stats[status] += 1
        related = []
        for other, j in c["marks"]["elements"]:
            y = c["marks"]["list"][j]
            if y["on"] != m["on"] or other == mid:
                continue
            relevant = {
                tuple(z["piece"])
                for _, part in y["reason"]["parts"]
                for z in part["causes"]
                if z.get("piece")
                and isinstance(z["fact"], dict)
                and set(z["fact"]) & {"Line", "Entry", "Strand"}
            }
            if relevant:
                related.append([other, sorted(relevant)])
                signal = (
                    "full"
                    if relevant == {target}
                    else "root only" if relevant == {(a, z)} else "other"
                )
                kind = (
                    y["kind"] if isinstance(y["kind"], str) else next(iter(y["kind"]))
                )
                stats[kind + " " + signal] += 1
        rows.append(
            dict(
                mark=mid,
                root=ref,
                projection=src[slice(*target)].decode(),
                expected=target,
                actual=sorted(ranges),
                status=status,
                related=related,
            )
        )
    return stats, rows


def run(d):
    src = json.load(open(d / "sources.json"))
    stats = Counter()
    cases = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        jobs = ((d / "pages" / (k + ".json.gz"), v) for k, v in src.items())
        for k, (s, r) in zip(src, pool.map(audit, jobs, chunksize=12)):
            stats.update(s)
            if r:
                cases[k] = r
    print(d.name, len(cases), stats, flush=True)
    (d / "header-fields.json").write_text(
        json.dumps(dict(stats=stats, cases=cases), indent=1) + "\n"
    )


if __name__ == "__main__":
    for d in sys.argv[1:]:
        run(Path(d))
