"""What reaches a switch at which a borrowed reference stops?

Keep the compiler's liveness of the holder, the incoming uses and the
actual origin carriers. Count them independently of where the pin was
drawn. Require the graph visit and the drawn dot to belong to the same
release. Run return_dots.py first. Give pairs of input and output paths.
"""

import json, sys, os, gzip
from pathlib import Path
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor


def record(job):
    path, program, dots = job
    raw = json.load(gzip.open(path / "pages" / (program + ".json.gz")))["checks"]
    visits = defaultdict(list)
    bodies = {}
    for w in raw["witnesses"]:
        body = w["body"]
        bodies[body] = w
        for s, pins, rows, tags in w["paths"]:
            if not tags:
                continue
            for r, line in rows:
                for n, jump, entry, exit, marks in line:
                    for i in marks:
                        if tags[i] == "gives" and pins[i]["way"] is not None:
                            visits[
                                (body, pins[i]["fact"]["End"], pins[i]["way"], jump)
                            ].append((s, r, n))
    result = []
    for key, mid, holder, lender in dots:
        b, i, edge, jump = key
        w = bodies[b]
        release = w["releases"][i]
        origin = w["locations"][release["from"]]
        if not visits[tuple(key)]:
            raise AssertionError((program, key, mid))
        for slot, row, node in visits[tuple(key)]:
            fork = node == release["from"]
            if not release["surviving"]:
                continue
            for which, s, live, inputs, carriers in w["arriving"]:
                if which != i:
                    continue
                here = any(h == s for h, _, d in carriers)
                prev = any(active for _, active, _ in inputs)
                used = any(read for _, _, read in inputs)
                group = [
                    "fork" if fork else "arm",
                    "live" if live else "inactive",
                    "carrier" if here else "past holder",
                    "read" if used else "incoming" if prev else "absent",
                    holder[3],
                ]
                result.append(
                    dict(
                        program=program,
                        key=key,
                        mark=mid,
                        point=origin,
                        visit=[slot, row, node],
                        group=group,
                        holder=holder,
                        lender=lender,
                        last=s,
                        inputs=inputs,
                        carriers=carriers,
                        release=release,
                    )
                )
    return result


def main(root, out):
    gs = json.load(gzip.open(root / "return-dots.json.gz"))
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        rows = [
            r
            for group in pool.map(
                record, [(root, k, v) for k, v in gs.items()], chunksize=4
            )
            for r in group
        ]
    groups = Counter(" / ".join(row["group"]) for row in rows)
    out.mkdir(exist_ok=True, parents=True)
    result = dict(
        counts=groups, marks=len(rows), programs=len({r["program"] for r in rows})
    )
    (out / "fork-inputs.json").write_text(
        json.dumps(result, indent=2, sort_keys=True) + "\n"
    )
    (out / "fork-inputs.json.gz").write_bytes(
        gzip.compress(json.dumps(rows, sort_keys=True).encode(), mtime=0)
    )
    print(root.name, result)


if __name__ == "__main__":
    for a, b in zip(sys.argv[1::2], sys.argv[2::2], strict=True):
        main(Path(a), Path(b))
