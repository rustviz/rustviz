"""Compare every printed possibility's branch with both compiler graphs."""

from pathlib import Path
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
import argparse, json, gzip, os


def edges_match(proof, blocks, field):
    """Check the two branches of a split, or the two arrivals at a join."""
    n = proof["at"]
    x, y = proof["along"]

    def edge(a, b):
        return any(dest == b for dest, _ in blocks[a][field])

    if x == y:
        return False
    if proof["entering"]:
        return edge(x, n) and edge(y, n)
    return edge(n, x) and edge(n, y)


def review(proof, blocks, tag):
    normal = edges_match(proof, blocks, "targets")
    checked = edges_match(proof, blocks, "checked_targets")
    group = "real" if normal else "checked only" if checked else "other"
    transfer = tag == "Store" or tag.startswith("Transfer.")
    return group, group == "other" or (transfer and not normal)


def audit(fp):
    p = json.load(gzip.open(fp))
    c = p["checks"]
    bodies = {b["body"]: b for b in c["rustc"]}
    totals = Counter()
    records = []
    unique = set()
    for mid, i in c["marks"]["elements"]:
        mark = c["marks"]["list"][i]
        kind = (
            mark["kind"] if isinstance(mark["kind"], str) else next(iter(mark["kind"]))
        )
        for b, a in mark["reason"]["parts"]:
            body = bodies[b]
            for z in a["causes"]:
                for proof in z.get("forks", []):
                    n = proof["at"]
                    x, y = proof["along"]
                    op = z["data"]
                    tag = next(iter(op))
                    if "Event" in op:
                        event = op["Event"]["what"]
                        tag = next(iter(event))
                        if tag == "Transfer":
                            tag += "." + next(iter(event[tag]))

                    blocks = body["blocks"]
                    group, error = review(proof, blocks, tag)
                    if error:
                        totals["errors"] += 1
                    if group == "real":
                        bad = dict(proof, along=[x, x])
                        assert review(bad, blocks, tag)[1]
                        totals["duplicate caught"] += 1
                    elif group == "checked only":
                        # A valid dataflow fork copied to a receiving dot.
                        for wrong in ("Store", "Transfer.Result"):
                            assert review(proof, blocks, wrong)[1]
                            totals["extra edge caught"] += 1
                    totals[group] += 1
                    totals[group + " " + kind + " " + tag] += 1
                    key = (b, n, x, y, proof["entering"])
                    if key not in unique:
                        unique.add(key)
                        totals[group + " unique"] += 1
                    if group != "real":
                        records.append(
                            dict(
                                mark=mid,
                                operation=tag,
                                body=b,
                                group=group,
                                proof=proof,
                                at=z["at"],
                                source=z.get("supplier"),
                                piece=z.get("piece"),
                            )
                        )
    return totals, records


def run(root):
    stats = Counter()
    pages = {}
    files = sorted((root / "pages").glob("*.json.gz"))
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for f, (d, r) in zip(files, pool.map(audit, files, chunksize=10), strict=True):
            stats.update(d)
            if r:
                pages[f.stem[:-5]] = r
    (root / "fork-counts.json").write_text(
        json.dumps(dict(stats=stats, programs=len(pages)), sort_keys=True, indent=1)
        + "\n"
    )
    (root / "fork-differences.json.gz").write_bytes(
        gzip.compress(json.dumps(pages).encode(), mtime=0)
    )
    print(
        root.name,
        len(files),
        len(pages),
        stats["real"],
        stats["checked only"],
        stats["other"],
        stats["errors"],
        flush=True,
    )

    assert files
    return stats["errors"]


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("pages", nargs="+", type=Path)
    cli.add_argument(
        "--baseline", action="store_true", help="measure errors in earlier drawings"
    )
    args = cli.parse_args()
    errors = sum(map(run, args.pages))
    if errors and not args.baseline:
        raise SystemExit(f"{errors} unsupported branch proofs")
