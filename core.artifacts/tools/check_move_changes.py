"""Match the earlier E0382 diagnostics to the new claims, by compiler place and line."""

import json, gzip, sys, re
from collections import Counter, defaultdict
from pathlib import Path

before, after = map(Path, sys.argv[1:3])


def document(folder, key):
    return json.load(gzip.open(folder / "pages" / (key + ".json.gz")))


def states(page):
    out = {}
    for mid, cs in page["claims"].items():
        if not re.search(r":(?:branch_)?line:", mid):
            continue
        # Changing the stated reason can change the kind of line. Match
        # only when the same column and same span have a single state.
        key = re.split(r":(?:branch_)?line:", mid)[0]
        out.setdefault(key, []).append((mid, cs))
    return out


def check():
    probes = defaultdict(list)
    for r in (before / "review6.jsonl").read_text().splitlines():
        rec = json.loads(r)
        if "revised" in rec[-1]:
            probes[rec[2]].append((rec[3], rec[-1]["evidence"]))
    counts = Counter()
    detail = []
    for key, proofs in probes.items():
        p = document(before, key)
        q = document(after, key)
        other = states(q)
        for mid, e in proofs:
            assert e["read"]["code"] == "E0382"
            old = p["claims"][mid]
            what = next(
                c["claim"]["NoValue"]["what"]
                for c in old
                if "NoValue" in c["claim"]
                and c["claim"]["NoValue"]["what"]["place"] == e["field"]
            )
            candidates = other.get(re.split(r":(?:branch_)?line:", mid)[0], [])
            new, cs = (
                (mid, q["claims"][mid])
                if mid in q["claims"]
                else candidates[0] if len(candidates) == 1 else (None, [])
            )
            moves = [c["claim"]["MovedOut"] for c in cs if "MovedOut" in c["claim"]]
            match = [
                m
                for m in moves
                if m["what"] == [what]
                and m["may"]
                and m["lines"] == [e["line"]]
                and m["whole"] is None
            ]
            status = "matched" if len(match) == 1 else "check"
            counts[status] += 1
            detail.append(
                dict(
                    program=key,
                    mark=mid,
                    field=what,
                    now=new,
                    claims=cs,
                    compiler=e,
                    result=status,
                )
            )
            if status != "matched":
                print("inspect", key, mid, new, str(cs)[:128])
    record = dict(
        previous=before.name,
        current=after.name,
        programs=len(probes),
        counts=counts,
        records=detail,
    )
    print(len(probes), "programs", dict(counts))
    (after / "move-check.json.gz").write_bytes(
        gzip.compress(json.dumps(record, ensure_ascii=False, indent=2).encode(), mtime=0)
    )


if __name__ == "__main__":
    check()
