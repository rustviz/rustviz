"""An independent spelling test for implicit Deref and DerefMut.

Follow compiler stores from an issued loan, across overloads, to its
first written consumer. Compare the resulting name on every mark, even
when the strict trace did not challenge this part of that sentence.
Neither the core route nor its adjustment classification is available.
Run with the inspection page directory and an output directory.
"""

import gzip, json, os, re, sys
from pathlib import Path
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor

sys.path.insert(0, str(Path(__file__).resolve().parent))
from evidence import Body, prefix
from operation_token import sign


def dereference(block):
    return block.get("call_source") == "OverloadedOperator" and (
        block.get("callee") or ""
    ).endswith(("::Deref::deref", "::DerefMut::deref_mut"))


def named_call(b, at):
    block = b.next_block[at[0]]
    symbol = sign(block, b.site(at), b.src)
    if symbol:
        return symbol
    if block.get("call_source") != "Normal" or not block.get("callee"):
        return
    name = block["callee"].rsplit("::", 1)[-1]
    code = b.code(at)
    # A function written as Type::new has a qualified name.
    # Keep the actual prefix when both source and callee contain it.
    pattern = (
        r"(?<!\w)((?:[a-zA-Z_]\w*::)*" + re.escape(name) + r")\s*(?:::<[^()]*>)?\s*\("
    )
    found = re.search(pattern, code)
    if found and re.sub(r"::<[^<>]*>", "", block["callee"]).endswith(found[1]):
        return found[1]


def consumer(b, loan):
    at = tuple(loan["at"])
    value = loan["store"]
    via = []
    implicit = []
    visited = set()
    while at not in visited:
        visited.add(at)
        direct = b.after(at)
        if len(direct) != 1:
            return
        at = direct[0]
        events = b.by_point.get(at, ())
        uses = [
            e
            for e in events
            if e.get("place")
            and (prefix(value, e["place"]) or prefix(e["place"], value))
            and e["k"]
            in (
                "Borrow",
                "Reservation",
                "Copy",
                "Move",
                "Assignment",
                "CallResult",
                "DropSite",
                "ScopeEnd",
            )
        ]
        if not uses:
            continue
        if len(uses) != 1:
            return
        use = uses[0]
        via.append([at, value, use["k"]])
        if use["k"] in ("Borrow", "Reservation"):
            if use["place"] != dict(value, projection=value["projection"] + ["deref"]):
                return
            value = use["store"]
        elif use["k"] in ("Copy", "Move") and use["place"] == value:
            if use["op"] == "Call":
                block = b.next_block[at[0]]
                if use["ordinal"] < 1 or list(at) != block["end"]:
                    return
                result = [e for e in events if e["k"] == "CallResult"]
                if not dereference(block) or b.code(at).strip().startswith("*"):
                    if not implicit:
                        return
                    return dict(
                        adjustments=implicit,
                        route=via,
                        call=at,
                        spelling=named_call(b, at),
                        callee=block.get("callee"),
                        bytes=b.site(at)["callsite"],
                        argument=use["ordinal"],
                    )
                if len(result) != 1 or not b.active(result[0]["successor"]):
                    return
                implicit.append([at, block["callee"], b.site(at)["callsite"]])
                value = result[0]["place"]
            else:
                dest = [
                    e
                    for e in events
                    if e["k"] == "Assignment" and e["op"] in ("Use", "Cast")
                ]
                if len(dest) != 1:
                    return
                value = dest[0]["place"]
        else:
            return
        var = b.variable(value)
        if not var or not value["local"] or value["projection"]:
            return
        if var["user"]:
            if not implicit:
                return
            names = [a["name"] for a in var.get("names", []) if a["place"] == value]
            if len(names) == 1:
                return dict(
                    adjustments=implicit, route=via, storage=value, spelling=names[0]
                )
            return


def agrees(found, by):
    if not found.get("spelling"):
        return False
    if "storage" in found:
        dest = by.get("Holder", {})
        return (
            dest.get("place") == found["storage"]
            and dest.get("var", dest.get("text")) == found["spelling"]
        )
    return by.get("Call") == found["spelling"]


def check(job):
    root, name, src = job
    doc = json.load(gzip.open(root / "pages" / (name + ".json.gz")))
    checks = doc["checks"]
    cases = []
    interesting = {
        r["body"]: r for r in checks["rustc"] if any(map(dereference, r["blocks"]))
    }
    if not interesting:
        return []
    code = Path(src).read_bytes()
    paths = {}
    for i, r in interesting.items():
        b = Body(r, code)
        for loan in r["loans"]:
            if b.active(loan["at"]):
                chain = consumer(b, loan)
                if chain:
                    # A source assignment may be the issue itself.
                    # Its named destination precedes any automatic
                    # conversion when the reference is later used.
                    store = loan["store"]
                    var = b.variable(store)
                    if var and var["user"]:
                        names = [
                            n["name"]
                            for n in var.get("names", [])
                            if n["place"] == store
                        ]
                        chain = dict(
                            initial=loan["at"],
                            later=chain,
                            storage=store,
                            spelling=names[0] if len(names) == 1 else None,
                        )
                    paths[i, loan["loan"]] = (loan, chain)
    marks = checks["marks"]
    for mid, m in marks["elements"]:
        body = marks["list"][m]["body"]
        for sentence in doc["claims"].get(mid, []):
            claim = sentence["claim"]
            if not isinstance(claim, dict) or "BorrowMade" not in claim:
                continue
            c = claim["BorrowMade"]
            item = paths.get((body, c.get("loan")))
            if not item:
                continue
            loan, chain = item
            by = c["by"]
            note = "unknown name"
            if c["what"].get("place") != loan["place"]:
                note = "projected subject"
            elif not isinstance(by, dict):
                note = "different kind of receiver"
            elif agrees(chain, by):
                note = (
                    "assigned reference" if "storage" in chain else "written operation"
                )
                if "initial" in chain:
                    note = "named before adjustment"
                for altered in [
                    {"Call": "deref"},
                    {"Call": "deref_mut"},
                    {"Call": "absent_method"},
                ]:
                    if agrees(chain, altered):
                        raise AssertionError([mid, chain, altered])
            elif chain.get("spelling"):
                note = "check name"
            cases.append(
                dict(
                    program=name,
                    mark=mid,
                    body=body,
                    loan=loan,
                    subject=c["what"],
                    named=by,
                    raw=chain,
                    status=note,
                )
            )
    return cases


def run(root, out):
    items = json.loads((root / "sources.json").read_bytes())
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        rows = [
            c
            for group in pool.map(
                check, ((root, k, v) for k, v in items.items()), chunksize=6
            )
            for c in group
        ]
    good = [
        c
        for c in rows
        if c["status"]
        in ("written operation", "assigned reference", "named before adjustment")
    ]
    result = dict(
        pages=len(items),
        questions=len(rows),
        identified=len(good),
        programs=len({c["program"] for c in good}),
        rejected_replacements=3 * len(good),
        counts=Counter(c["status"] for c in rows),
        names=Counter(c["raw"]["spelling"] for c in good),
    )
    out.mkdir(parents=True, exist_ok=True)
    (out / "receivers.json").write_text(
        json.dumps(result, sort_keys=True, indent=2) + "\n"
    )
    (out / "receivers.json.gz").write_bytes(
        gzip.compress(json.dumps(rows, sort_keys=True).encode(), mtime=0)
    )
    print(
        root.name,
        result["counts"],
        result["identified"],
        result["programs"],
        result["rejected_replacements"],
    )


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
