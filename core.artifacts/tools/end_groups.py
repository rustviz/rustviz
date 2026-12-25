"""Relate each lender to the right loan(s) on each individual bullet.

BorrowEnds serializes a set of lenders and a list of loans. Swapping
lenders between bullets can preserve BOTH overall lists. Re-form the
groups using loan identities, holders, branches, certainty and heading
from the mark. Require equality in both directions and test sensitivity
by exchanging subjects on multi-end captions.
"""

import argparse, gzip, json, os, sys
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from claim_order import encode
from translate import evidence


def endings(m):
    rows = defaultdict(set)
    for body, marks in m["reason"]["parts"]:
        for r in marks["causes"]:
            if r["fact"] in marks.get("omitted", []):
                continue
            f = r["data"].get("Event")
            if not f:
                continue
            what = f["what"]
            if "End" in what:
                end = what["End"]
                last = end["last"]
                branch = end["branch"]
                loan = end["loan"]
            elif "Back" in what.get("Transfer", {}):
                end = what["Transfer"]["Back"]
                cause = end["from"]["value"]
                last, branch = (cause["last"], cause["branch"]) if isinstance(cause, dict) and "last" in cause else (cause, end["branch"])
                loan = end["to"]["value"]
            else:
                continue
            may = f["may"]
            key = (
                f["when"],
                may,
                loan["how"],
                encode(None if may else last),
                not may and branch,
            )
            rows[(key, loan.get("loan"))].update(
                encode(x) for x in [loan["what"], *loan.get("also", [])]
            )
    return rows


def groups(items):
    for s in evidence(items):
        v = s["claim"]
        if not isinstance(v, dict) or "BorrowEnds" not in v:
            continue
        b = v["BorrowEnds"]
        key = (
            s.get("when"),
            s.get("may", False),
            b["how"],
            encode(b["last"]),
            b["branch"],
        )
        yield [(key, i) for i in b["loans"] or [None]], set(map(encode, b["of"]))


def check(file):
    x = json.load(gzip.open(file))
    ms = x["checks"]["marks"]
    idx = dict(ms["elements"])
    out = []
    c = Counter(pages=1)
    for mid, items in x["claims"].items():
        c["captions"] += 1
        if mid not in idx:
            if list(groups(items)):
                out.append((mid, "missing mark"))
            continue
        rows = endings(ms["list"][idx[mid]])
        seen = set()
        subjects = []
        for keys, names in groups(items):
            c["end groups"] += 1
            c["loan ids"] += len(keys)
            if len(keys) > 1:
                c["shared groups"] += 1
            expected = set().union(*(rows.get(k, set()) for k in keys))
            if any(k not in rows for k in keys) or expected != names:
                out.append(
                    (mid, "unsupported group", keys, sorted(names), sorted(expected))
                )
            seen.update(keys)
            subjects.append((names, expected))
        if rows.keys() - seen:
            out.append((mid, "missing groups", sorted(rows.keys() - seen, key=encode)))
        for idx1, (a, exp) in enumerate(subjects):
            for b, other in subjects[:idx1]:
                if a != b:
                    c["swapped groups"] += 1
                    if a == other or b == exp:
                        out.append((mid, "accepted swap"))
    c["errors"] = len(out)
    return c, [(file.name[:-8], *e) for e in out]


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("pages", type=Path)
    p.add_argument("out", type=Path)
    args = p.parse_args()
    files = sorted((args.pages / "pages").glob("*.json.gz"))
    assert len(files) == len(json.loads((args.pages / "sources.json").read_text()))
    c, by = Counter(), Counter()
    args.out.mkdir(parents=True, exist_ok=True)
    with ProcessPoolExecutor(
        int(os.environ["STEVEDORE_THREADS"])
    ) as pool, gzip.GzipFile(args.out / "end-groups.jsonl.gz", "wb", mtime=0) as f:
        for stats, found in pool.map(check, files, chunksize=4):
            c.update(stats)
            by.update(k for k, n in stats.items() if n)
            for row in found:
                f.write((encode(row) + "\n").encode())
    result = {k: [c[k], by[k]] for k in sorted(c)}
    print(args.pages.name, result, flush=True)
    (args.out / "end-groups.json").write_text(json.dumps(result, indent=2) + "\n")
    assert c["end groups"] and not c["errors"]


if __name__ == "__main__":
    main()
