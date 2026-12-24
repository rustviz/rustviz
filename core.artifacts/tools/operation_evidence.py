"""Cross-check disputed call destinations by MIR operand, location and span.

The trace selects the readers' actual questions. Mark evidence only proposes a
route. Every hand-off, including aggregates, has to appear in the separate
rustc event dump. An unrecognized operation is left undecided. No verdict or
threshold of the strict judge changes.
"""

import gzip, json, os, re, sys
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

operators = {
    "Index::index": "[]",
    "IndexMut::index_mut": "[]",
    "Deref::deref": "*",
    "DerefMut::deref_mut": "*",
    "Add::add": "+",
    "Sub::sub": "-",
    "Mul::mul": "*",
    "Neg::neg": "-",
    "Div::div": "/",
    "Rem::rem": "%",
    "Not::not": "!",
    "BitAnd::bitand": "&",
    "BitOr::bitor": "|",
    "BitXor::bitxor": "^",
    "Shr::shr": ">>",
    "Shl::shl": "<<",
    "PartialEq::eq": "==",
    "PartialEq::ne": "!=",
    "PartialOrd::lt": "<",
    "PartialOrd::gt": ">",
    "PartialOrd::le": "<=",
    "PartialOrd::ge": ">=",
}
for name, sign in list(operators.items()):
    if sign in (
        "+",
        "-",
        "*",
        "/",
        "%",
        "&",
        "|",
        "^",
        ">>",
        "<<",
    ) and not name.startswith(("Neg::", "Deref")):
        trait, method = name.split("::")
        operators[trait + "Assign::" + method + "_assign"] = sign + "="
indirect = {"FnOnce::call_once", "FnMut::call_mut", "Fn::call"}


def sign(block, site, source):
    path = block.get("callee") or ""
    fn = "::".join(path.split("::")[-2:])
    a, b = site["callsite"]
    code = source[a:b].decode(errors="replace")
    kind = block.get("call_source")
    if site.get("macros"):
        # rustc reports inner expansions first. Only accept the outer
        # one, with an actual macro invocation in the callsite span.
        outer = site["macros"][-1][1].split("::")[-1]
        written = re.match(r"(?P<path>(?:::)?(?:[\w#]+::)*[\w#]+)\s*!", code)
        if written and written["path"].split("::")[-1].removeprefix("r#") == outer:
            return written["path"] + "!"
        return None
    if "Desugaring(RangeExpr)" in site["lowering"]:
        if "::RangeInclusive::" in path and path.endswith("::new") and "..=" in code:
            return "..="
        if "::Range::" in path and ".." in code and "..=" not in code:
            return ".."
        return None
    if (
        "Desugaring(ForLoop)" in site["lowering"]
        and fn in ("IntoIterator::into_iter", "Iterator::next")
        and re.match(r"for\b", code)
    ):
        return "the loop"
    if kind == "OverloadedOperator" and fn in operators:
        sign = operators[fn]
        if (
            (code.startswith("[") and code.endswith("]"))
            if sign == "[]"
            else sign in code
        ):
            return sign
    if (
        "Desugaring(QuestionMark)" in site["lowering"]
        and "?" in code
        and fn == "Try::branch"
    ):
        return "?"
    if (
        "Desugaring(Await)" in site["lowering"]
        and "await" in code
        and fn == "IntoFuture::into_future"
    ):
        return ".await"
    if (
        kind == "Normal"
        and (fn in indirect or not path)
        and "(" in code
        and ")" in code
    ):
        return "the call"
    return None


def check_path(events, where, route, value, method):
    for i, n in enumerate(route):
        rows = events[tuple(where[n])]
        if not any(
            e.get("place") == value
            and e["k"] in ((method,) if i == 0 else ("Copy", "Move"))
            for e in rows
        ):
            return False
        if i + 1 < len(route):
            outputs = [
                e["place"] for e in rows if e["k"] in ("Assignment", "CallResult")
            ]
            if len(outputs) != 1:
                return False
            value = outputs[0]
    return True


def words(q):
    page = q["page"]
    if q["cause"] == "dest":
        if not isinstance(q.get("claim"), int):
            return
        page = [page[q["claim"]]]
    for row in page:
        c = row["claim"]
        if "Moves" in c:
            v = c["Moves"]
            if "Into" in v["to"]:
                yield v["what"], "Move", v["to"]["Into"]
        if "CopiedTo" in c:
            v = c["CopiedTo"]
            if v["into"]:
                yield v["what"], "Copy", v["to"]["text"]


def from_column(m, what):
    column = (m.get("on") or {}).get("Column", {})
    for key in column.get("places", []):
        if what["place"] == key:
            return "same place"
        # An explicit dereference leaves the reference's column. Check
        # the complete projected operand again against MIR in check_path.
        deref = dict(key, projection=key["projection"] + ["deref"])
        if (
            what["place"] == deref
            and what["text"] == "what " + column["label"] + " points to"
        ):
            return "one dereference"
    return None


def prove(q, data, source):
    m = data["marks"]["list"][dict(data["marks"]["elements"])[q["id"]]]
    for what, method, dest in words(q):
        if "place" not in what:
            continue
        if q["cause"] != "dest" and (
            m["to"] != {"Function": dest} or not from_column(m, what)
        ):
            continue
        for body, bundle in (m.get("reason") or {}).get("parts", []):
            for r in bundle["causes"]:
                x = (
                    r["data"]
                    .get("Event", {})
                    .get("what", {})
                    .get("Transfer", {})
                    .get("Give", {})
                )
                if (
                    x.get("method") != method
                    or x["from"]["value"] != what
                    or x["to"]["value"] != {"Into": dest}
                ):
                    continue
                if "Call" not in x["to"]["at"] or "Access" not in r["fact"]:
                    continue
                src = r["fact"]["Access"]["at"]
                stop = x["to"]["at"]["Call"]
                raw = next(b for b in data["rustc"] if b["body"] == body)
                table = next(w for w in data["witnesses"] if w["body"] == body)
                loc = table["locations"]
                at = loc[stop]
                bb = raw["blocks"][at[0]]
                if bb["end"] != at:
                    continue
                site = raw["sites"]["bb%d[%d]" % tuple(at)]
                if dest != sign(bb, site, source):
                    continue
                events = defaultdict(list)
                for item in raw["events"]:
                    events[tuple(item["at"])].append(item)
                paths = (
                    [[src]]
                    if src == stop
                    else (p for p in table["routes"] if p[0] == src and p[-1] == stop)
                )
                for path in paths:
                    if check_path(events, loc, path, what["place"], method):
                        # Two negative controls at the point of comparison.
                        assert sign(bb, site, source) != "different_operator"
                        assert not check_path(
                            events, loc, path, dict(what["place"], local=-1), method
                        )
                        return dict(
                            body=body,
                            compiler=bb.get("callee"),
                            from_place=what["place"],
                            method=method,
                            route=[loc[i] for i in path],
                            span=site["callsite"],
                            sign=dest,
                            source_column=from_column(m, what),
                            lowering=site["lowering"],
                            macros=site.get("macros", []),
                        )
    return None


def one(pair):
    key, qs = pair
    src = (
        Path(sources[key])
        .read_bytes()
        .decode("utf-8-sig")
        .replace("\r\n", "\n")
        .encode()
    )
    d = json.load(gzip.open(root / "pages" / (key + ".json.gz")))["checks"]
    return [
        (key, q["id"], q["cause"], q["text"], q["why"], prove(q, d, src)) for q in qs
    ]


if __name__ == "__main__":
    root, out = map(Path, sys.argv[1:3])
    sources = json.load(open(root / "sources.json"))
    asks = defaultdict(list)
    for lq, lr in zip(
        (root / "trace.jsonl").open(), (root / "review6.jsonl").open(), strict=True
    ):
        row = json.loads(lr)
        if row[0] == "review" and row[6] in ("dest", "one end", "arrow"):
            q = json.loads(lq)
            if any(
                s
                in set(operators.values())
                | {"?", ".await", "..", "..=", "the call", "the loop"}
                or s.endswith("!")
                for _, _, s in words(q)
            ):
                asks[q["file"]].append(q)
    if "--sample" in sys.argv:
        keys = {
            next(
                k
                for k, qs in asks.items()
                if any(s == want for q in qs for _, _, s in words(q))
            )
            for want in ["[]", "?", "the call", "+"]
        }
        cases = [case for k in sorted(keys) for case in one((k, asks[k]))]
    else:
        import multiprocessing

        with ProcessPoolExecutor(
            int(os.environ["STEVEDORE_THREADS"]),
            mp_context=multiprocessing.get_context("fork"),
        ) as pool:
            cases = [
                case
                for group in pool.map(one, sorted(asks.items()), chunksize=8)
                for case in group
            ]
    good = [row for row in cases if row[-1]]
    checks = {
        "disputed": len(cases),
        "verified": len(good),
        "programs": len({row[0] for row in good}),
        "kind": Counter(row[2] for row in good),
        "operation": Counter(row[-1]["sign"] for row in good),
    }
    print(checks)
    print("unresolved", Counter(row[2] for row in cases if not row[-1]))
    if "--sample" not in sys.argv:
        (out / "operations.json").write_text(json.dumps(checks, indent=2) + "\n")
        (out / "operations.json.gz").write_bytes(
            gzip.compress(json.dumps(cases, ensure_ascii=False).encode(), mtime=0)
        )
