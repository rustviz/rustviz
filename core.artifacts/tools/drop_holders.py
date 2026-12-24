"""Check kind 21 on a page against rustc, independently of the table of endings.

At the end of this particular loan (BorrowSet index), find the exact MIR
Drop and compare the named place. Check the surviving post-elaboration
instruction too. Ignore clean-up edges and compiler-proven invalid discriminants.
"""

from pathlib import Path
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
import gzip, json, os, sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "judge"))
from evidence import Body

folder = Path(sys.argv[1])
paths = json.load(open(folder / "sources.json"))


def ending(b, n):
    blocks = {0}
    todo = list(blocks)
    while todo:
        blk = b.next_block[todo.pop()]
        for t in blk["targets"]:
            if b.active(t) and t[0] not in blk.get("invalid", ()) and t[0] not in blocks:
                blocks.add(t[0])
                todo.append(t[0])
    return {
        tuple(x["at"])
        for x in b.events
        if x["k"] == "LoanEnd"
        and x["loan"] == n
        and not x["imaginary"]
        and x["at"][0] in blocks
        and (not x.get("successor") or x["successor"][0] in blocks)
    }


def check(k, mid, c, b):
    h = c["holder"]
    p = h.get("place")
    end = sorted(ending(b, c["loan"]))
    out = dict(file=k, mark=mid, body=b.id, loan=c["loan"], holder=h, line=c["line"], end=end)
    if len(end) != 1:
        return dict(out, verdict="several exits" if end else "no exit")
    at = end[0]
    targets = [x for x in b.by_point[at] if x["k"] == "DropSite"]
    if len(targets) != 1:
        return dict(out, verdict="no unique drop")
    d = targets[0]
    r = [x for x in b.raw["runtime"] if not x["cleanup"] and x["at"] and tuple(x["at"]) == at]
    var = b.variable(d["place"])
    l, u = b.span(at)
    out.update(
        source=[l, u],
        place=d["place"],
        ty=var["ty"],
        lowering=var["source"]["lowering"],
        runtime=[[x["runtime"], x["place"]] for x in r],
        live=d.get("drop_live", False),
        absent=d.get("absent"),
        replace=d["replace"],
        text=(
            "\n".join(s.decode() for s in b.src.splitlines()[l - 1 : c["line"]])
            if d["replace"]
            else None
        ),
    )
    if not r:
        return dict(out, verdict="no runtime instruction")
    if p != d["place"]:
        return dict(out, verdict="wrong owner")
    if not any(x["place"]["local"] == p["local"] for x in r):
        return dict(out, verdict="runtime elsewhere")
    if not l <= c["line"] <= u:
        return dict(out, verdict="different line")
    if not var["needs_drop"]:
        return dict(out, verdict="trivial type")
    if h["text"] == "the loop" and not any("ForLoop" in x for x in out["lowering"]):
        return dict(out, verdict="not an iterator")
    return dict(out, verdict="matched")


def one(k):
    raw = gzip.decompress((folder / "pages" / (k + ".json.gz")).read_bytes())
    if b"UntilDrop" not in raw:
        return []
    data = json.loads(raw)
    checks = data["checks"]
    marks = checks["marks"]
    src = Path(paths[k]).read_bytes()
    bodies = {b["body"]: Body(b, src) for b in checks["rustc"]}
    results = []
    for mid, i in marks["elements"]:
        mid = mid.replace(chr(57344), "")
        m = marks["list"][i]
        for x in data["claims"].get(mid, []):
            c = x["claim"]
            if type(c) == dict and "UntilDrop" in c:
                claim = c["UntilDrop"]
                b = bodies[m["body"]]
                report = check(k, mid, claim, b)
                if (
                    report["verdict"] in ("matched", "different line")
                    and claim["what"].get("place") != report["place"]
                ):
                    wrong = check(k, mid, dict(claim, holder=claim["what"]), b)
                    assert wrong["verdict"] == "wrong owner"
                    report["caught"] = wrong["holder"]
                results.append(report)
    return results


if __name__ == "__main__":
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        results = [r for part in pool.map(one, sorted(paths), chunksize=16) for r in part]
    assert results
    with (folder / "drop-holders.json.gz").open("wb") as f:
        f.write(
            gzip.compress(
                json.dumps(results, ensure_ascii=False, separators=(",", ":")).encode(), mtime=0
            )
        )
    print(
        folder.name,
        "kind 21",
        len(results),
        "in",
        len({r["file"] for r in results}),
        dict(Counter(r["verdict"] for r in results)),
        "planted",
        sum("caught" in r for r in results),
    )
