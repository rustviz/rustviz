"""Count enum tests and whole and individual drop instructions sharing an exit."""

from collections import defaultdict, Counter
from concurrent.futures import ProcessPoolExecutor
import gzip, sys, json, os
from pathlib import Path


def scan(f):
    p = json.load(gzip.open(f))
    s = Counter()
    records = []
    for w in p["checks"]["witnesses"]:
        sites = defaultdict(list)
        for i, u in enumerate(w["cleanup"]):
            s["effects"] += 1
            tests = w["discriminants"].get(str(i), [])
            if tests:
                s["tested"] += 1
            sites[u["at"], u["jump"]].append((i, u, tests))
        for (at, jump), group in sites.items():
            s["entrances"] += 1
            if not any(t for i, u, t in group):
                continue
            s["with tag"] += 1
            key = (
                "replace"
                if group[0][1]["replaced"]
                else "parts" if group[0][1]["in_parts"] else "whole"
            )
            s[key] += 1
            target = group[0][1]["whole"]
            owner = any(u["place"] == target for i, u, t in group)
            members = [i for i, u, t in group if u["member"]]
            choice = [
                i
                for i, u, t in group
                if len(t) == 1
                and len(t[0][2]) > 1
                and u["frequency"] == "Sometimes"
                and all(
                    v["present"] and not v["absent"] and not v["partial"]
                    for _, v in u["inputs"]
                )
            ]
            s["selected"] += len(choice)
            if len(members) > 1:
                s["several"] += 1
            if owner:
                s["whole instruction"] += 1
            if not (owner or len(members) > 1):
                continue
            if owner and choice:
                s["selected with whole"] += 1
            if owner and key == "parts":
                s["parts with whole"] += 1
            if len(choice) > 1 and len(members) > 1:
                s["multiple selected"] += 1
            records.append(
                dict(
                    body=w["body"],
                    at=at,
                    jump=jump,
                    group=group,
                    kind=key,
                    members=members,
                    choice=choice,
                    owner=owner,
                )
            )
    return s, records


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
        (d / "enum-groups.json").write_text(
            json.dumps(dict(stats=stats, cases=rows), indent=1) + "\n"
        )
