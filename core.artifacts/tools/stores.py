"""Classify the store behind every kind-11 sentence, without using the line.

Join the exact MIR instruction to the raw compiler scan, then compare its
span against assignment and compound-assignment expressions in the HIR of
that body. Preserve the operands, ranges and enclosing macros for review.
"""

from collections import Counter
from concurrent.futures import ProcessPoolExecutor
import gzip, os, json, sys
from pathlib import Path

root, dest = map(Path, sys.argv[1:3])
sources = json.load(open(root / "sources.json"))


def classify(body, loc, event, src):
    written = body["sites"]["bb%d[%d]" % tuple(loc)]
    store = [
        v
        for v in body["events"]
        if v["at"] == loc and v["k"] in ("Assignment", "CallResult")
    ]
    if len(store) != 1:
        return "no single MIR write", [v["k"] for v in store], written, [], None
    [store] = store
    link = event["through"] or event["what"]
    same = (
        store["place"] == link["place"]
        if not event["through"]
        else store["place"]
        == dict(link["place"], projection=link["place"]["projection"] + ["deref"])
    )
    # The assignment LHS or its full expression can supply a MIR span.
    # A method call on this line can have a different instruction and span.
    bounds = written["span"]
    visible = written["callsite"]
    matches = []
    for x in body.get("assignments", []):
        expr = x["expr"]["span"]
        lhs = x["left"]["span"]
        if expr == bounds:
            relation = "expression"
        elif lhs == bounds:
            relation = "left side"
        elif expr[0] <= bounds[0] and bounds[1] <= expr[1]:
            relation = "inside"
        elif bounds[0] <= expr[0] and expr[1] <= bounds[1]:
            relation = "enclosing"
        else:
            continue
        matches.append([relation, x])
    exact = [
        (relation, a)
        for relation, a in matches
        if relation in ("expression", "left side")
    ]
    if not same:
        tag = "MIR destination differs"
    elif store["k"] != "Assignment":
        tag = store["k"]
    elif len(exact) == 1:
        relation, a = exact[0]
        tag = "compound assignment" if a["assign_op"] else "assignment"
        if written["macros"] or a["expr"]["macros"]:
            tag = "macro " + tag
        elif written["lowering"] or a["expr"]["lowering"]:
            tag = "lowered " + tag
    elif len(exact) > 1:
        tag = "several matching HIR spans"
    elif matches:
        tag = "overlap only"
    else:
        tag = "no HIR span"
    return (
        tag,
        (store["k"], store["op"], store["place"]),
        written,
        matches,
        src[slice(*visible)].decode(errors="replace"),
    )


def one(k):
    src = Path(sources[k]).read_bytes()
    q = json.load(gzip.open(root / "pages" / (k + ".json.gz")))
    raw = {b["body"]: b for b in q["checks"]["rustc"]}
    witness = {b["body"]: b for b in q["checks"]["witnesses"]}
    marks = q["checks"]["marks"]
    counts = Counter()
    evidence = []
    for mid, i in marks["elements"]:
        claims = [
            (n, c)
            for n, c in enumerate(q["claims"].get(mid, []))
            if set(c["claim"]) & {"Changes", "ChangesThrough"}
        ]
        if not claims:
            continue
        causes = []
        for bid, part in marks["list"][i]["reason"]["parts"]:
            for c in part["causes"]:
                e = c["data"].get("Event", {}).get("what", {})
                if isinstance(e, dict) and "Change" in e:
                    causes.append((bid, c, e["Change"]))
        for n, claim in claims:
            counts["sentences"] += 1
            value = next(iter(claim["claim"].values()))
            reasons = [
                (bid, c, e)
                for bid, c, e in causes
                if value["what"] == e["what"] and value.get("through") == e["through"]
            ]
            if not reasons:
                counts["missing reason"] += 1
                evidence.append([mid, n, "missing reason", claim, causes])
                continue
            for bid, c, e in reasons:
                loc = witness[bid]["locations"][c["fact"]["Access"]["at"]]
                tag, *data = classify(raw[bid], loc, e, src)
                counts[tag] += 1
                evidence.append([mid, n, tag, bid, loc, *data])
    return k, counts, evidence


if __name__ == "__main__":
    count, support = Counter(), Counter()
    records = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for k, c, ev in pool.map(one, sorted(sources), chunksize=5):
            count.update(c)
            support.update(c.keys())
            if ev:
                records[k] = ev
    counts = {k: [n, support[k]] for k, n in count.items()}
    print(root.name, "source assignments", counts, flush=True)
    (dest / "stores.json").write_text(json.dumps(counts, indent=2) + "\n")
    (dest / "stores.json.gz").write_bytes(
        gzip.compress(json.dumps(records, ensure_ascii=False).encode(), mtime=0)
    )
