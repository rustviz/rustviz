"""Compare reverse censuses and check each formerly missing replacement end to end.

Input is two --checks snapshots, each processed by drop_census and drop_paths.
Use the real, normal drop in elaborated MIR, origin in borrow-check MIR,
*its own* normal successor, exact HIR assignment and SVG. Do not count another
drop or a move mentioning the same variable as an explanation.
"""
import gzip
import json
import sys
from collections import Counter, defaultdict
from pathlib import Path
from xml.etree import ElementTree as ET


def census(path):
    return json.load(gzip.open(path / "drop-census-records.json.gz"))


def causes(mark, body):
    return [c for b, part in mark["reason"]["parts"] if b == body
            for c in part["causes"] if c["fact"] not in part.get("omitted", [])]


def event(cause):
    return cause["data"].get("Event", {}).get("what", {})


def contains(haystack, term):
    if type(haystack) is list:
        return any(contains(e, term) for e in haystack)
    if type(haystack) is dict:
        return haystack == term or any(contains(e, term) for e in haystack.values())
    return haystack == term


def site(t, point):
    b, i = point
    return t["sites"][f"bb{b}[{i}]"]


def movement(t, start, passage, store):
    """Trace a transfer through single-definition locals in raw MIR.

    At each leg the *very same* place must be moved, the normal CFG must
    reach the consumer, and no competing definition can supply it. A move
    into a constructor is a component of the eventual assignment.
    """
    def real(at):
        b = t["blocks"][at[0]]
        return b["real"] and not b["cleanup"]

    def reaches(a, b):
        if a[0] == b[0] and a[1] < b[1]:
            return True
        work, seen = [a[0]], set()
        while work:
            i = work.pop()
            if i in seen:
                continue
            seen.add(i)
            for target in t["blocks"][i]["targets"]:
                if real(target):
                    if target[0] == b[0]:
                        return True
                    work.append(target[0])
        return False

    events = [e for e in t["events"] if e["k"] in ("Assignment", "Move", "CallResult") and real(e["at"])]
    assert passage["method"] == "Move"
    source = passage["from"]
    if "Call" in source:
        origin, = [e for e in events if e["at"] == start and e["k"] == "CallResult"]
    else:
        src = source["value"]["place"]
        read, = [e for e in events if e["at"] == start and e["k"] == "Move" and e["place"] == src]
        origin, = [e for e in events if e["at"] == start and e["k"] == "Assignment"]
    chain = []
    constructors, fields, extracted = [], [], []
    while True:
        if origin.get("aggregate"):
            assert origin["aggregate"]["arity"] > read["ordinal"]
            constructors.insert(0, origin["aggregate"])
            fields.insert(0, {"field": read["ordinal"]})
        chain.append([origin["at"], origin["place"], origin["op"], origin.get("type")])
        if origin == store:
            break
        carrier = origin["place"]
        assert not carrier["projection"], (origin, store)
        definitions = [e for e in events if e["k"] in ("Assignment", "CallResult")
                       and e["place"]["local"] == carrier["local"]]
        assert definitions == [origin], definitions
        # A tuple is sometimes only a carrier for destructuring. Check
        # that a projected use takes exactly the operand that went in.
        read, = [e for e in events if e["k"] == "Move" and e["place"]["local"] == carrier["local"]
                 and fields[:len(e["place"]["projection"])] == e["place"]["projection"]]
        for part in read["place"]["projection"]:
            shape = constructors.pop(0)
            assert shape["kind"] == "tuple" and fields.pop(0) == part
            extracted.append([read["at"], read["place"], shape])
        assert reaches(origin["at"], read["at"]) and len(chain) < len(events)
        origin, = [e for e in events if e["at"] == read["at"] and e["k"] == "Assignment"]
        assert origin["op"] in ("Use", "Aggregate")
    recipient = passage["to"]["value"]
    if constructors:
        # A field input must not be described as the producer of the whole value.
        assert "New" in recipient or recipient.get("Into", {}).get("supply") == "Value", recipient
    else:
        assert "Place" in recipient or "Produced" in recipient.get("Into", {}).get("supply", {}), recipient
    return {"chain": chain, "constructors": constructors, "extracted": extracted}


def check(page, source, rec):
    body, block, op, row, place, kind, outcome, proof = rec
    assert (op, kind, outcome) == ("Drop", "temporary", "said"), rec
    (id_, how, status, (mid,), frequency, jump), = proof
    assert (how, status, frequency, jump) == ("exact", "said", "Always", None), proof
    doc = page["checks"]
    t, = [b for b in doc["rustc"] if b["body"] == body]
    witness, = [w for w in doc["witnesses"] if w["body"] == body]
    drop, = [item for item in t["runtime"] if item["runtime"][0] == block]
    assert drop["glue"] and not drop["cleanup"]
    assert (drop["pointer"] or drop)["place"] == place
    origin, = [e for e in t["events"] if e["at"] == drop["at"] and e["k"] == "DropSite"]
    assert origin["replace"] and origin["glue"] and origin["place"] == place
    store, = [e for e in t["events"] if e["at"] == origin["normal"] and e["k"] == "Assignment"]
    assert store["place"] == place
    root = t["vars"][place["local"]]
    assert root["ref"] and not root["immutable_ref"] and not root.get("names")
    span = site(t, origin["at"])["span"]
    assert site(t, store["at"])["span"] == span
    cleanup = witness["cleanup"][id_]
    assert cleanup["replaced"] and block in cleanup["blocks"]
    assert witness["locations"][cleanup["at"]] == origin["at"]
    m = doc["marks"]
    marks = {k: m["list"][i] for k, i in m["elements"]}
    dot = marks[mid]
    assert dot["kind"] == "Dot" and "drop" in dot["events"] and "acquire" in dot["events"]
    assert dot["falls"] == "Always"
    elt, = [e for e in ET.fromstring(page["timeline_panel"]).iter() if e.get("data-rv-id") == mid]
    notch = [child for child in elt.iter() if child.tag.endswith("}polygon")
             and "fill: var(--rv-drop-notch)" in child.get("style", "")]
    assert notch, mid
    events = causes(dot, body)
    old, = [c for c in events if c["fact"] == {"Cleanup": id_}]
    assert old["at"] == cleanup["at"]
    value = event(old)["Destruction"]["Old"]
    assert value["frequency"] == "Always" and value["of"]["place"] == place
    assignment, = [a for a in t["assignments"] if a["left"]["span"] == span
                   and a["expr"]["callsite"] == old["piece"]]
    receipt = [c for c in events if witness["locations"][c["at"]] == store["at"]
               and contains(event(c).get("Store"), value["of"])]
    assert receipt, (mid, value, store["at"])
    text = value["of"]["text"]
    target = dot["on"]["Column"]
    assert target["body"] == body and place in target["places"]
    shared = target["places"][0] != place
    if shared:
        # A projection can live on a base column. A name with an
        # ambiguous result may not be credited to one of its inputs.
        assert target["label"] in text and value["of"].get("var"), (target, value)
    else:
        assert target["label"] == text and not value["of"].get("var")
        assert not any(m["on"] == dot["on"] and "Line" in m["kind"] for m in marks.values())
    arrows, routes = [], []
    for k, mark in marks.items():
        if mark["kind"] != "Arrow":
            continue
        for c in causes(mark, body):
            transfer = event(c).get("Transfer")
            if not transfer or not ({"Give", "Result"} & transfer.keys()):
                continue
            passage, = transfer.values()
            dest = passage["to"]["at"]
            if not isinstance(dest, dict) or "Column" not in dest:
                continue
            if witness["locations"][dest["Column"][1]] != store["at"]:
                continue
            assert mark["to"] == dot["on"] and "move" in mark["events"]
            route = movement(t, witness["locations"][c["at"]], passage, store)
            if not route["constructors"]:
                assert contains(passage["to"]["value"], value["of"])
            arrows.append(k)
            routes.append(route)
    return dict(body=body, block=block, row=row, place=place, at=origin["at"],
                store=store["at"], cleanup=id_, dot=mid, arrows=arrows, routes=routes, column=target["label"],
                column_hash=target["hash"], primary=target["places"][0],
                shared=shared, pointer=bool(drop["pointer"]), name=text, noun=value["noun"],
                left=source[slice(*span)].decode(), piece=old["piece"],
                assignment=source[slice(*old["piece"])].decode(), when=old["data"]["Event"]["when"],
                receipt=[event(c)["Store"] for c in receipt], notch=len(notch))


def run(before, after, out):
    first, last = census(before), census(after)
    assert first.keys() == last.keys()
    sources = json.loads((after / "sources.json").read_text())
    assert last.keys() <= sources.keys()
    stats = Counter()
    records, issues = {}, []
    for key in sorted(first):
        raw = None
        for a, b in zip(first[key], last[key], strict=True):
            stats["normal"] += 1
            assert a[:6] == b[:6], (key, a, b)
            if a[6] != "missing replacement through reference":
                assert a[6] == b[6], (key, a, b)
                stats["other, same status"] += 1
                if a != b:
                    stats["other, changed evidence"] += 1
                    issues.append([key, "changed evidence", a, b])
                continue
            if raw is None:
                raw = json.load(gzip.open(after / "pages" / (key + ".json.gz")))
                source = Path(sources[key]).read_bytes()
            try:
                hit = check(raw, source, b)
                records.setdefault(key, []).append(hit)
                stats["explained"] += 1
                stats["shared column" if hit["shared"] else "expression column"] += 1
                stats["lowered address"] += int(hit["pointer"])
                stats["with heading"] += int(bool(hit["when"]))
                stats["arrows"] += len(hit["arrows"])
                stats["through aggregate"] += sum(bool(r["constructors"]) for r in hit["routes"])
                stats["from extracted field"] += sum(bool(r["extracted"]) for r in hit["routes"])
                stats["no arrow"] += int(not hit["arrows"])
            except (AssertionError, ValueError, KeyError, TypeError) as error:
                import traceback
                stats["error"] += 1
                issues.append([key, "error", b, traceback.format_exc()])
    stats["programs changed"] = len(records)
    stats["distinct dots"] = sum(len({h["dot"] for h in entries}) for entries in records.values())
    result = dict(counts=stats, issues=issues, records=records)
    (out / "replacements.json").write_text(json.dumps(result, indent=1, ensure_ascii=False) + "\n")
    print(after.name, stats, flush=True)
    assert not stats["error"] and stats["normal"] == stats["other, same status"] + stats["explained"]


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
