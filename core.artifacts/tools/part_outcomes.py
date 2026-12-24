"""Follow each hidden projected drop to the next render.

The key is the same source file, body, elaborated basic block, operation
and exact projection. A change in mark identity, visit or row cannot
remove a previously unaccounted drop from the denominator.
"""

from collections import Counter
from pathlib import Path
import gzip, json, sys

hidden = "hidden conditional part"


def census(x):
    data = json.load(gzip.open(x / "drop-census-records.json.gz"))
    rows = {}
    for key, records in data.items():
        for b, bb, op, row, place, kind, result, marks, *_ in records:
            identity = key, b, bb, op, json.dumps(place, sort_keys=True)
            assert identity not in rows, identity
            rows[identity] = (result, row, kind, marks)
    return rows


def describe(ty):
    if ty.startswith("["):
        return "array"
    if ty.startswith("("):
        return "tuple"
    if ty.startswith("std::option::Option<"):
        return "Option"
    if ty.startswith("std::result::Result<"):
        return "Result"
    if ty.startswith("std::boxed::Box<"):
        return "Box"
    return ty


def check(before, after, out):
    old = census(before)
    new = census(after)
    groups = Counter()
    types = Counter()
    records = []
    stats = Counter()
    source = None
    for ident in sorted(old.keys() | new.keys()):
        src, b, bb, op, address = ident
        previous = old.get(ident, ["new"])[0]
        current, row, kind, marks = new.get(ident, ("missing", None, None, None))
        if previous != hidden and current != hidden:
            continue
        assert current != "missing", ident
        phase = "old" if previous == hidden else "additional"
        stats[phase + " / " + current] += 1
        if source != src:
            page = json.load(gzip.open(after / "pages" / (src + ".json.gz")))["checks"]
            raw = {x["body"]: x for x in page["rustc"]}
            tables = {x["body"]: x for x in page["witnesses"]}
            source = src
        place = json.loads(address)
        ty = raw[b]["vars"][place["local"]]["ty"]
        details = []
        for i, relation, result, ids, frequency, jump in marks:
            item = tables[b]["cleanup"][i]
            if result == hidden:
                assert not ids and item["member"] and item["in_parts"]
            elif result == "said":
                assert ids
            peers = [
                (j, x["place"], x["frequency"])
                for j, x in enumerate(tables[b]["cleanup"])
                if x["at"] == item["at"] and x["jump"] == item["jump"] and x["member"]
            ]
            details.append(
                dict(
                    index=i,
                    result=result,
                    marks=ids,
                    peers=peers,
                    frequency=frequency,
                    jump=jump,
                )
            )
        if current == hidden:
            types[ty] += 1
            failed = [p for p in details if p["result"] == hidden]
            assert failed
            if any(p["frequency"] == "Always" for p in failed):
                cause = "shared exit"
            else:
                cause = "conditional members"
            groups[describe(ty) + " / " + cause] += 1
        records.append(
            dict(
                file=src,
                body=b,
                bb=bb,
                op=op,
                place=place,
                kind=kind,
                ty=ty,
                row=row,
                previous=previous,
                current=current,
                proofs=details,
            )
        )
    payload = dict(
        total=sum(v[0] == hidden for v in old.values()),
        changes=stats,
        shapes=groups,
        types=types,
        records=records,
    )
    (out / "part-outcomes.json.gz").write_bytes(
        gzip.compress(
            json.dumps(payload, sort_keys=True, ensure_ascii=False).encode(), mtime=0
        )
    )
    (out / "part-outcomes.json").write_text(
        json.dumps(
            {k: v for k, v in payload.items() if k != "records"},
            sort_keys=True,
            indent=2,
        )
        + "\n"
    )
    print("previously hidden", payload["total"], dict(stats), dict(groups))


if __name__ == "__main__":
    check(*map(Path, sys.argv[1:]))
