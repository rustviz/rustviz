"""Cross-check an enclosing assignment/return independently of a component arrow.

Use call_components on the earlier snapshot to provide a fixed set of
questions even when the new page lost an arrow. Follow the raw call site
back to the shown source, and the aggregate to its own receipt.
"""

from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from xml.etree.ElementTree import fromstring
import gzip, html, json, os, re, sys


def compact(ty):
    # Only for checking the concrete Copy result spellings in this set.
    ty = re.sub(r"'[?\w]+ ", "", ty)
    ty = re.sub(r"(?:\b\w+::)+", "", ty)
    ty = re.sub(r" \+ '[?\w]+", "", ty)
    return ty


def annotate(d, expected):
    return sorted(k for k, v in expected.items() if d.get(k) != v)


def events(m, body):
    for b, part in m["reason"]["parts"]:
        if b == body:
            for z in part["causes"]:
                if "Event" in z["data"]:
                    yield z, z["data"]["Event"]["what"]


def check(job):
    path, questions, source = job
    src = Path(source).read_text(encoding="utf-8-sig").encode()
    c = json.load(gzip.open(path))
    xml = {
        e.get("data-rv-id"): e
        for e in fromstring(c["timeline_panel"]).iter()
        if e.get("data-rv-id")
    }
    checks = c["checks"]
    ids = {m: checks["marks"]["list"][j] for m, j in checks["marks"]["elements"]}
    bodies = {b["body"]: b for b in checks["rustc"]}
    indexes = {w["body"]: w["locations"] for w in checks["witnesses"]}
    stats = Counter()
    errors = []
    for r in questions:
        mid, body, at = r["mid"], r["body"], r["at"]
        if r["method"] != "Copy":
            continue
        b = bodies[body]
        loc = indexes[body]
        record = next(
            e for e in b["events"] if e["k"] == "CallResult" and e["at"] == loc[at]
        )
        agg = next(
            e
            for e in b["events"]
            if e["k"] == "Assignment" and e["at"] == loc[r["aggregate"]]
        )
        v = b["vars"][record["place"]["local"]]
        assert v["copy_type"]
        group = agg["aggregate"].get("adt") or agg["aggregate"]["kind"]
        stats["questions"] += 1
        if mid not in ids or mid not in xml:
            errors.append([mid, "missing arrow"])
            continue
        pairs = [
            (z, e["Transfer"]["Result"])
            for z, e in events(ids[mid], body)
            if e.get("Transfer", {}).get("Result", {}).get("from") == {"Call": at}
        ]
        if len(pairs) != 1:
            errors.append([mid, "source", len(pairs)])
            continue
        z, result = pairs[0]
        into = result["to"]["value"].get("Into", {})
        supply = into.get("supply")
        call = supply.get("Copied") if type(supply) == dict else None
        site = b["sites"]["bb{}[{}]".format(*record["at"])]
        kind = compact(record["type"])
        start, end = site["callsite"]
        expr = src[start:end].decode()
        sign = record["callee"]
        if sign == "std::ops::Index::index":
            # Its span is only the subscript. Check that exactly the
            # preceding identifier is included on these simple receivers.
            assert expr.startswith("[") and expr.endswith("]")
            start -= len(re.search(rb"\w+$", src[:start]).group(0))
            sign = "[]"
        elif re.fullmatch(r"std::ops::Fn(Once|Mut)?::call(_once|_mut)?", sign):
            sign = "the call"
        elif sign.endswith("PartialEq::eq"):
            assert "==" in expr
            sign = "=="
        elif sign == "std::ops::Add::add":
            sign = "+"
        elif not expr.startswith(sign + "("):
            sign = sign.split("::")[-1]
            assert sign in expr, (sign, expr)
        prefix = "The call" if sign == "the call" else sign
        article = "an" if re.fullmatch(r"i[0-9]+", kind) else "a"
        words = f"{prefix} copies {article} {kind} into the new {group}."
        item = words
        when = z["data"]["Event"]["when"]
        if when:
            assert when == "When ? succeeds" and b"?" in src[:start]
            words = when + ", " + words
        dest = r["destination"]
        final = next(
            e
            for e in b["events"]
            if e["k"] == "Assignment" and e["at"] == loc[r["via"][-1]]
        )
        whole = []
        for key, m in ids.items():
            if m["kind"] not in ("Dot", "Arrow"):
                continue
            for cause, e in events(m, body):
                if dest == "Caller":
                    x = e.get("Transfer", {}).get("Result", {})
                    if x.get("from") == "Expression" and x["to"]["at"] == "Caller":
                        if (
                            x["to"]["value"]["Caller"]["noun"] == group
                            and cause["at"] == r["via"][-1]
                        ):
                            whole.append(key)
                elif m["kind"] == "Dot" and cause["at"] == dest["Column"][1]:
                    obj = e.get("Store", {}).get("Into", {})
                    if (
                        obj.get("what", {}).get("place") == final["place"]
                        and obj.get("noun") == group
                    ):
                        whole.append(key)
        observed = dict(
            destination=result["to"]["at"],
            source=call,
            method=result["method"],
            noun=into.get("noun"),
            aggregate=into.get("what", {}).get("text"),
            span=z.get("piece"),
            arrow=html.unescape(xml[mid].get("data-tooltip-text", "")),
            items=[
                (i.get("heading"), i["text"])
                for i in json.loads(xml[mid].get("data-rv-details", "{}")).get(
                    "items", []
                )
            ],
            receipt=bool(whole),
        )
        expected = dict(
            destination=dest,
            source=sign,
            method="Copy",
            noun=kind,
            aggregate="the new " + group,
            span=[start, end],
            arrow=words,
            items=[(when, item)],
            receipt=True,
        )
        faults = annotate(observed, expected)
        if faults:
            stats.update(faults)
            errors.append([mid, {k: [observed[k], expected[k]] for k in faults}])
        else:
            stats["confirmed"] += 1
            for k, wrong in dict(
                destination=None,
                source="make",
                method="Move",
                noun=group,
                aggregate="the new " + kind,
                span=[start + 1, end],
                arrow="A value is returned.",
                items=[],
                receipt=False,
            ).items():
                assert k in annotate({**observed, k: wrong}, expected)
                stats["mutants rejected"] += 1
    return stats, errors


def run(path, base):
    cases = json.load(open(base / "call-components.json"))["cases"]
    todo = {k: rs for k, rs in cases.items() if any(r["method"] == "Copy" for r in rs)}
    counts = Counter()
    findings = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        sources = json.load(open(path / "sources.json"))
        jobs = (
            (path / "pages" / (k + ".json.gz"), rs, sources[k])
            for k, rs in todo.items()
        )
        for k, (stats, errors) in zip(todo, pool.map(check, jobs)):
            counts.update(stats)
            if errors:
                findings[k] = errors
    print(path, len(findings), counts, flush=True)
    (path / "component-links.json").write_text(
        json.dumps(dict(counts=counts, errors=findings), indent=1) + "\n"
    )


if __name__ == "__main__":
    base, *paths = map(Path, sys.argv[1:])
    for p in paths:
        run(p, base)
