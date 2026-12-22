"""Cross-check the words actually attached to the final marks against rustc.

Supply roots produced by render.py with INVENTORY=1. JSONL diagnostics go to
stdout, coverage to stderr. Failed renders are separately reported, never kills.
"""

import collections
import concurrent.futures
import difflib
import hashlib
import html
import json
import os
from pathlib import Path
import re
import sys
import xml.etree.ElementTree as ET
import zlib

from rv3_words import clauses, interior_subject, replacement_issues
from rv3_loop_visits import Visits, pass_problem


def local_state(r, place, checked=True):
    """Existential paths at entry to each location. Independently propagate
    the exact requested component, including whole-aggregate writes/moves.
    No checker flow bits or facts/ conclusions enter this calculation."""
    root, path = place["local"], place["projection"]
    if not all(isinstance(p, dict) and ("field" in p or "downcast" in p) for p in path):
        return {}
    effects = collections.defaultdict(list)
    for e in r["events"]:
        p = e.get("place")
        if not p or p["local"] != root:
            continue
        proj = p["projection"]
        if proj != path[: len(proj)]:
            continue
        k = e["k"]
        at = tuple(e["at"])
        if k in ("Assignment", "CallResult"):
            effects[at].append((1, tuple(e.get("successor") or ())))
        if k == "Move" and not e.get("copy_type") and e.get("move_out"):
            effects[at].append((2, ()))
        if k in ("ScopeEnd", "DropSite"):
            effects[at].append((4, ()))
    states = collections.defaultdict(int)
    work = [((0, 0), 1 if r["vars"][root].get("arg") else 4)]
    while work:
        point, bit = work.pop()
        if states[point] & bit:
            continue
        states[point] |= bit
        b, i = point
        bb = r["blocks"][b]
        for to in (bb["checked_targets" if checked else "targets"] if i == bb["end"][1] else [(b, i + 1)]):
            to = tuple(to)
            if r["blocks"][to[0]]["cleanup"]:
                continue
            # MIR moves the source before storing the destination.
            out = bit
            for value, target in sorted(effects.get(point, ()), reverse=True):
                if not target or to == target:
                    out = value
            work.append((to, out))
    return states


def starts(witness):
    for part in re.findall(r"from: (.*?), to:", witness):
        for kind, b, i in re.findall(
            r"(Before|OnEdge)\((?:bb\d+\[\d+\], )?bb(\d+)\[(\d+)\]", part
        ):
            yield int(b), int(i)


def entries(r, witness):
    """Include the normal successor of the first operation of a stroke."""
    yield from starts(witness)
    for b, i in re.findall(r"from: AfterNormal\(bb(\d+)\[(\d+)\]", witness):
        b, i = int(b), int(i)
        block = r["blocks"][b]
        if i != block["end"][1]:
            yield b, i + 1
        else:
            for dest, offset in block["targets"]:
                if not r["blocks"][dest]["cleanup"]:
                    yield dest, offset


def variant_subject(r, parent, child, name, arrival):
    """Read the variant from rustc's discriminant assignment. Require
    a unique tested edge and its exact payload MoveOut before arrival.
    This deliberately does not infer the active variant from the text
    of the type, the pattern, or the producer's name for the field.
    """
    blocks = r["blocks"]
    incoming = collections.defaultdict(set)
    for i, b in enumerate(blocks):
        if b["real"] and not b["cleanup"]:
            for target, offset in b["targets"]:
                if not offset and not blocks[target]["cleanup"]:
                    incoming[target].add(i)
    # Walk only forced predecessors. A witness from a different choice
    # or from a sibling move in a previous arm cannot qualify this cut.
    chain = [arrival[0]]
    while len(incoming[chain[-1]]) == 1:
        prev, = incoming[chain[-1]]
        if prev in chain:
            return None
        chain.append(prev)
        if "switch" in blocks[prev]:
            break
    if len(chain) < 2:
        return None
    test = blocks[chain[-1]]
    b, i = test["end"]
    choices = [tag for tag, dest in test.get("switch", ()) if dest == chain[-2]]
    if len(choices) != 1 or test.get("otherwise") == chain[-2]:
        return None
    tests = [e for e in r["events"] if e["at"] == [b, i - 1]
             and e["k"] == "Assignment" and e.get("op") == "Discriminant"
             and e.get("input") == parent and e.get("place") == test.get("tested")]
    if len(tests) != 1:
        return None
    matching = [v for v in (tests[0].get("variants") or ()) if v["tag"] == choices[0]]
    if len(matching) != 1:
        return None
    variant, = matching
    # Resolve the field from the ordered parts of this discriminant.
    # A two-field payload can lose one part and retain its sibling.
    size = variant["arity"]
    fields = [dict(local=parent["local"], projection=[{"downcast": variant["index"]}, {"field": i}])
              for i in range(size)]
    if variant["parts"] != fields or child not in fields:
        return None
    index = fields.index(child)
    expected = fields[index]
    if r["vars"][parent["local"]]["ty"].startswith("std::result::Result<"):
        if size != 1 or variant["name"] not in {"Ok", "Err"}:
            return None
        subject = f"The {variant['name']} part of {name}"
    elif size == 2:
        ordinal = ("first", "second")[index]
        subject = f"The {ordinal} field of {variant['name']}(…) in {name}"
        if local_state(r, fields[1 - index], checked=False).get(arrival) != 1:
            return None
    else:
        return None
    effects = [e for e in r["events"] if e["at"][0] in chain[:-1]
               and (e.get("place") or {}).get("local") == parent["local"]
               and e["k"] in ("Assignment", "CallResult", "Move", "ScopeEnd", "DropSite")]
    if len(effects) != 1 or effects[0]["k"] != "Move" or effects[0]["place"] != expected:
        return None
    if effects[0]["copy_type"] or not effects[0].get("move_out"):
        return None
    return subject


def payload_on_arrival(r, node, record, strings, parent, at):
    """A whole drop or move on a different path can contribute to a
    joined Moved denial. Check a *field* sentence at the predecessor
    instead, only with both exact surface subjects and a raw MoveOut.
    No whole-move sentence can use this proof.
    """
    if node.get("data-rv-kind") != "branch_line" or not node.get("data-rv-leg"):
        return False
    edge = re.match(
        r"DrawnSpan \{ from: OnEdge\(bb(\d+)\[(\d+)\], (bb(\d+)\[(\d+)\])\), to: \[Before\(\3\)\],",
        record["witness"],
    )
    if not edge or parent["projection"]:
        return False
    a = int(edge[1]), int(edge[2])
    z = int(edge[4]), int(edge[5])
    block = r["blocks"][a[0]]
    if (not block["real"] or block["cleanup"] or tuple(block["end"]) != a
            or block["targets"] != [list(z)] or [pt for pt, _ in at] != [z]
            or any(tuple(op["at"]) == a for op in r["events"])):
        return False
    # The single nonempty alternative of Option has a unique field.
    # Derive its name and type without the emitter's descriptor.
    local = parent["local"]
    info = r["vars"][local]
    arg = re.fullmatch(r"std::option::Option<((?:\w+::)*\w+)>", info["ty"])
    names = {n["name"] for n in info.get("names", ()) if n["place"] == parent}
    if len(names) != 1:
        return False
    name, = names
    if arg:
        child = dict(local=local, projection=[{"downcast": 1}, {"field": 0}])
        subject = "The " + arg[1].split("::")[-1] + " in " + name
    else:
        child = record.get("real_partial", {}).get("id")
        subject = variant_subject(r, parent, child, name, a)
        if subject is None:
            return False
        marker = dict(part.split("=", 1) for part in node.get("data-rv-mark", "").split(";") if "=" in part)
        if (record["body"] != r["body"] or node.get("data-rv-id") != record["mark"]
                or node.get("data-hash") != str(record["column_hash"])
                or node.get("data-rv-var") != name or marker.get("b") != str(r["body"])
                or marker.get("g") != node.get("data-rv-leg")
                or marker.get("h") != str(record["column_hash"])
                or record["real_partial"].get("name") != "the" + subject[3:]):
            return False
    if strings != [f"{subject} was moved out, so you can’t use {name} as a whole.",
                   f"{subject} moved out. No whole use of {name}."]:
        return False
    if record.get("real_partial", {}).get("id") != child:
        return False
    # All real histories at this cut must have lost this field, not
    # the whole. Whole moves affect the child too, so require both
    # bits. Do not credit a write back or an expired local.
    return (local_state(r, child, checked=False).get(a) == 2
            and local_state(r, parent, checked=False).get(a) == 1
            and any(e["k"] == "Move" and not e["copy_type"] and e.get("move_out")
                    and e["place"] == child for e in r["events"]))


def partial_certainty(r, parent, witness, states):
    """Check the individual moved fields, not a representative child.

    An incoming state with an intact field refutes a definite move.
    In the other direction, demand an actual field MoveOut on every
    path to every entry and no possible later refill. A path that
    reaches a new invocation of the same let defeats this last test.
    """
    first = list(entries(r, witness))
    local = parent["local"]
    for e in r["events"]:
        if e["k"] != "Move" or not e.get("move_out") or e.get("copy_type"):
            continue
        place = e["place"]
        projection = place["projection"]
        if (local != place["local"] or not projection
                or projection[:-1] != parent["projection"]
                or not all(isinstance(p, dict) and "field" in p for p in projection)):
            continue
        key = (r["body"], str(place))
        if key not in states:
            states[key] = local_state(r, place)
        incoming = [states[key].get(pt, 0) for pt in first]
        if not incoming:
            continue
        if any(bits & 1 for bits in incoming):
            yield place, "intact", first
        elif all(bits == 2 for bits in incoming):
            writes = {tuple(q["at"]) for q in r["events"]
                      if q["k"] in ("Assignment", "CallResult")
                      and q["place"]["local"] == local
                      and (q["place"]["projection"] == projection[:len(q["place"]["projection"])]
                           or projection == q["place"]["projection"][:len(projection)])}
            seen, todo = set(), first.copy()
            while todo:
                b, i = todo.pop()
                if (b, i) in seen:
                    continue
                seen.add((b, i))
                if (b, i) in writes:
                    break
                block = r["blocks"][b]
                if i == block["end"][1]:
                    todo.extend((to, j) for to, j in block["checked_targets"]
                                if not r["blocks"][to]["cleanup"])
                else:
                    todo.append((b, i + 1))
            else:
                # Check the far end as well. The entry on one route
                # after a tail move is not necessarily the full set of
                # paths at the merge. Demand a concrete normal history
                # carrying the intact field into that very end point.
                exits = []
                for tail in re.findall(r"to: (.*?), avoid:", witness):
                    for kind, b, i in re.findall(
                        r"(Before|AfterNormal|OnEdge)\((?:bb\d+\[\d+\], )?bb(\d+)\[(\d+)\]", tail
                    ):
                        b, i = int(b), int(i)
                        if kind != "AfterNormal":
                            exits.append((b, i))
                        elif i < r["blocks"][b]["end"][1]:
                            exits.append((b, i + 1))
                        else:
                            exits.extend((z, j) for z, j in r["blocks"][b]["targets"]
                                         if not r["blocks"][z]["cleanup"])
                real = (*key, "executable")
                if real not in states:
                    states[real] = local_state(r, place, checked=False)
                mixed = [pt for pt in exits if states[real].get(pt, 0) == 3]
                if mixed:
                    yield place, "mixed-end", (first, mixed)
                else:
                    yield place, "moved", first


def inside(region, b, i):
    for lo, hi in re.findall(rf"\bbb{b}\[(\d+)(?:\.\.=(\d+))?\]", region):
        if int(lo) <= i <= int(hi or lo):
            return True
    return False


def raw_call_source(text, timeline, node, record, r, borrow, strings, name):
    """Validate the raw identifier twice, at its binding and at the read.
    Rustc records the symbol without the raw prefix. Require the exact
    byte ranges and the receiver operand of this particular call.
    """
    place = borrow["place"]
    loan = record["fact"]["loan"]
    token = "r#" + name
    handle = node.get("data-hash")
    issue = "bb%d[%d]" % tuple(borrow["at"])
    if (not text or not handle or not name or place["projection"] or not borrow["store"]
            or record["body"] != r["body"] or record["mark"] != node.get("data-rv-id")
            or str(record["column_hash"]) != handle or node.get("data-rv-kind") != "call"
            or node.get("data-rv-var") != token or loan["source"]["name"] != token
            or not record["mark"].startswith(token + "@L")
            or loan["source"]["id"] != place or loan["index"] != borrow["loan"]
            or loan["region"] != borrow["region"] or loan["issue"] != issue
            or len(strings) != 2 or any(s.count(token) != 1 for s in strings)):
        return False
    decls = [n for n in r["vars"][place["local"]].get("names", ())
             if n["place"] == place and n["name"] == name]
    site = r["sites"][issue]
    if len(decls) != 1 or node.get("data-rv-line") != str(site["line"]):
        return False
    for anchor in [decls[0]["source"], site]:
        lo, hi = anchor["span"]
        if (anchor["macros"] or anchor["lowering"] or anchor["callsite"] != [lo, hi]
                or not 0 <= lo < hi <= len(text) or text[lo:hi] != token.encode()):
            return False
    block = r["blocks"][borrow["at"][0]]
    call = (record["fact"].get("to") or {}).get("Call")
    if (not call or call["argument"] != 1 or call["at"] != "bb%d[%d]" % tuple(block["end"])
            or block["end"][1] != borrow["at"][1] + 1 or not block.get("arguments")
            or block["arguments"][0] != site
            or not any(e["at"] == block["end"] and e["k"] == "Move" and e["op"] == "Call"
                       and e["place"] == borrow["store"] for e in r["events"])):
        return False
    headers = [h for h in timeline.iter() if h.get("data-rv-kind") == "header"
               and (h.get("data-hash") == handle or h.get("data-rv-var") == token)]
    return (len(headers) == 1 and headers[0].get("data-rv-id") == "hdr:" + token
            and headers[0].get("data-hash") == handle and headers[0].get("data-rv-var") == token
            and "".join(headers[0].itertext()) == token)


def raw_spelling_input(root, path):
    # Only original bytes matching the rendered input manifest.
    relative = path.relative_to(root).with_suffix("")
    manifest = root.parent / "sources.tsv"
    if not manifest.is_file():
        return None
    if relative.parts[0] == "generated":
        candidates = [root.parent / key / relative.name for key in ("examples", "generated")]
    elif relative.parts[0] == "combos" and "COMBOS" in os.environ:
        candidates = [Path(os.environ["COMBOS"]) / relative.name]
    else:
        candidates = [Path("rustviz-plugin/tests") / relative]
    files = [p for p in candidates if p.is_file()]
    if len(files) == 1:
        data = files[0].read_bytes()
        if hashlib.sha256(data).hexdigest() + "\t" + str(relative) in manifest.read_text().splitlines():
            return data
    return None


def qualified_shadow(raw, timeline, node, record, r, borrow, physical, strings, name):
    """A shared header can have several distinct declarations.

    Require the exact rustc binding and the same token, header, call
    and declaration label in both styles. No general suffix stripping.
    """
    src = borrow["place"]
    loan = record["fact"]["loan"]
    label = loan["source"]
    if (borrow.get("loan") != loan["index"] or borrow["region"] != loan["region"]
            or loan["issue"] != "bb%d[%d]" % tuple(borrow["at"])
            or record["body"] != r["body"] or record["mark"] != node.get("data-rv-id")):
        return False
    var = node.get("data-rv-var", "")
    col = var.partition("@")[0]
    handle = node.get("data-hash")
    if (src["projection"] or label.get("id") != src or not handle
            or str(record.get("column_hash")) != handle
            or not re.fullmatch(re.escape(name) + r"[₀-₉]+", col)
            or not node.get("data-rv-id", "").startswith(var + "@L")
            or node.get("data-rv-kind") != "call"):
        return False
    bindings = [p for p in r["vars"][src["local"]].get("names", [])
                if p["place"] == src and p["name"] == name]
    if len(bindings) != 1:
        return False
    source = bindings[0]["source"]
    line = source["line"]
    if (source["lowering"] or source["macros"] or source["callsite"] != source["span"]
            or [p for v in r["vars"] for p in v.get("names", [])
                if p["source"]["line"] == line and p["name"] == name] != bindings):
        return False
    display = f"{col}(L{line})"
    if len(strings) != 2 or label["name"] != display or not all(s.count(display) == 1 for s in strings):
        return False
    headers = [x for x in timeline.iter() if x.get("data-rv-kind") == "header"
               and (x.get("data-rv-var") == var or x.get("data-hash") == handle)]
    if len(headers) != 1:
        return False
    h, = headers
    if (h.get("data-rv-var") != var or h.get("data-hash") != handle
            or h.get("data-rv-id") != "hdr:" + var or "".join(h.itertext()) != col
            or not all(h.get("data-tooltip-" + attr, "").count(display + " shadows " + name + ".") == 1
                       for attr in ("text", "brief"))):
        return False
    rows = [x for x in ET.fromstring(raw["code_panel"]).iter()
            if x.get("data-rv-kind") == "code_line"
            and (n := int(x.get("data-rv-line", 0))) and physical.get(n, n) == line]
    return (len(rows) == 1 and [t.text for t in rows[0].iter()
                               if t.get("data-hash") == handle] == [name])


def read(arg):
    root, path = arg
    stats = collections.Counter()
    out = []
    raw = json.loads(zlib.decompress(path.read_bytes()))
    if "audit" not in raw:
        return ["failed " + str(path)], {"failed": 1}
    bodies = {
        r["body"]: r
        for r in map(
            json.loads,
            zlib.decompress(path.with_suffix(".rustc").read_bytes()).splitlines(),
        )
    }
    stats["programs"] = 1
    records = raw["audit"]["records"]
    # Reconstruct the visible row mapping without the renderer's rows.
    original = Path("rustviz-plugin/tests") / path.relative_to(root).with_suffix("")
    physical = {}
    # Generated and combination fixtures can hide a declaration too.
    # Use their exact digest-checked source and the observed code rows.
    source = original.read_bytes() if original.is_file() else raw_spelling_input(root, path)
    if source is not None:
        lines = source.decode().splitlines()
        panel = [
            n
            for n in ET.fromstring(raw["code_panel"]).iter()
            if n.get("data-rv-kind") == "code_line"
        ]
        if len(lines) != len(panel):

            def norm(t):
                return "".join(t.split("// rustviz:")[0].split())

            visible = [
                norm(re.sub(r"^\s*\d+\s*", "", "".join(n.itertext()))) for n in panel
            ]
            match = difflib.SequenceMatcher(
                None, visible, list(map(norm, lines)), autojunk=False
            )
            for a, b, size in match.get_matching_blocks():
                for i in range(size):
                    physical[int(panel[a + i].get("data-rv-line"))] = b + i + 1
    states = {}
    visits = {}
    seen = set()
    conflicts = {}
    reported = set()
    timeline = ET.fromstring(raw["timeline_panel"])
    for node in timeline.iter():
        for spec in node.get("data-rv-proofs", "").split():
            ix, start, stop, bs, be = map(int, re.split("[:-]", spec))
            if ix in seen:
                continue
            seen.add(ix)
            x = records[ix]
            mark = node.get("data-rv-id")

            def flag(code, why):
                stats["!" + code] += 1
                out.append(
                    json.dumps(
                        dict(
                            file=str(path.relative_to(root)),
                            proof=ix,
                            mark=mark,
                            issue=code,
                            why=why,
                            text=x["explain"],
                        ),
                        ensure_ascii=False,
                    )
                )

            if x["mark"] != mark:
                flag("identity", x["mark"])
            stats["records"] += 1
            strings = []
            for attr, lo, hi, key in [
                ("text", start, stop, "explain"),
                ("brief", bs, be, "brief"),
            ]:
                value = node.get("data-tooltip-" + attr, "")
                matches = [
                    t
                    for t in (value, html.unescape(value))
                    if t.encode()[lo:hi] == x[key].encode()
                ]
                if not matches:
                    flag("range", [attr, lo, hi, value])
                else:
                    strings.append(matches[0].encode()[lo:hi].decode())
                    for sentence in clauses(strings[-1]):
                        if bad:=interior_subject(sentence):
                            flag("sentence case", [attr,bad[0],sentence])
            if len(strings) != 2:
                continue
            fact = x["fact"]
            k = fact["kind"]
            r = bodies.get(x["body"])
            if not r:
                continue
            if any("each pass" in s or "After the loop, " in s for s in strings):
                if x["body"] not in visits:
                    visits[x["body"]] = Visits(r)
                if problem := pass_problem(visits[x["body"]], x, strings, stats):
                    flag("loop visit", [problem, x["witness"]])
            # The contradicting sentences often have different proof
            # records. Read the whole attribute and consult the static
            # MIR at the drop witness before flagging an ordering
            # error. A scope drop immediately after a write is legal.
            if k in ("Store", "WriteThrough", "Drop"):
                if node not in conflicts:
                    conflicts[node] = [(attr,reason,name) for attr in ("text","brief")
                                       for reason,name in replacement_issues(
                                           html.unescape(node.get("data-tooltip-"+attr,"")))]
                for attr,reason,name in conflicts[node]:
                    key = (node,attr,reason,name)
                    if key in reported:
                        continue
                    if reason != "conflicting destructor":
                        if k != "Drop" or fact["place"]["name"] != name:
                            continue
                        if not any(e["k"]=="DropSite" and e["replace"] and
                                   x["witness"]=="Point(At(bb%d[%d]))"%tuple(e["at"]) and
                                   e["place"]==fact["place"]["id"] and
                                   any(w["k"]=="Assignment" and w["place"]==e["place"]
                                       and w["at"]==e["normal"] for w in r["events"])
                                   for e in r["events"]):
                            continue
                    reported.add(key)
                    flag(reason,[attr,name])
            if (
                k == "Access"
                and isinstance(fact["access"], dict)
                and "Moved" in fact["access"]
            ):
                place = fact["place"]
                key = (r["body"], str(place["id"]))
                if key not in states:
                    states[key] = local_state(r, place["id"])
                at = [(pt, states[key].get(pt, 0)) for pt in entries(r, x["witness"])]
                if not at:
                    continue
                stats["field" if place["id"]["projection"] else "local"] += 1
                definite = (
                    " was moved out" in strings[0]
                    or " moved, no read here" in strings[1]
                )
                if definite and any(bits & 1 for _, bits in at):
                    if payload_on_arrival(r, node, x, strings, place["id"], at):
                        stats["definite payload on incoming edge"] += 1
                    else:
                        flag("certainty", [at, strings[1]])
            if k == "Access" and isinstance(fact["access"], dict):
                access, value = next(iter(fact["access"].items()))
                if access in ("Partial", "PartMoved"):
                    parent = fact["place"]["id"]
                    child = (value.get("missing") or {}).get("id")
                    facts = list(partial_certainty(r, parent, x["witness"], states))
                    if facts:
                        stats["partial"] += 1
                    for field, status, at in facts:
                        if status == "mixed-end":
                            stats["partial mixed end"] += 1
                        if access == "Partial" and child == field and status in ("intact", "mixed-end"):
                            flag("partial-strength", [field, at])
                        if status == "moved" and any(
                            re.search(r"\bPart of .*? may have|\bPossible partial move", s)
                            for s in strings
                        ):
                            flag("partial-weak", [field, at])
                            break
            if k not in ("Borrow", "End"):
                continue
            l = fact["loan"]
            if k == "End":
                edge = re.fullmatch(
                    r"Edge\(bb\d+\[\d+\], bb(\d+)\[(\d+)\]\)", x["witness"]
                )
                region = r.get(
                    "indexed" if l["index"] is not None else "inferred", {}
                ).get(str(l["region"]))
                if edge and region:
                    stats["end"] += 1
                    # Kill, StorageDead and region exit are different reasons.
                    # An explicit lifetime-continuation statement is not a claim of exit.
                    if (
                        inside(region, *map(int, edge.groups()))
                        and "lifetime continues" not in strings[0]
                    ):

                        flag("inside", [x["witness"], l["region"]])
                continue
            pt = list(map(int, re.findall(r"\d+", l["issue"])))
            borrow = next(
                (
                    e
                    for e in r["events"]
                    if e["k"] in ("Borrow", "Reservation") and e["at"] == pt
                ),
                None,
            )
            if not borrow:
                continue
            if "Call" in (fact.get("to") or {}):
                # For an argument passed via another reference, the
                # mutability word describes the reborrow, not the root.
                final = borrow
                arg = (
                    (fact.get("usage") or {}).get("Argument")
                    if isinstance(fact.get("usage"), dict)
                    else None
                )
                if arg and arg.get("via") and arg.get("passed"):
                    legs = [
                        e
                        for e in r["events"]
                        if e["k"] == "Borrow"
                        and e["place"] == arg["via"]
                        and e["store"] == arg["passed"]
                        and e["region"] == arg["region"]
                    ]
                    if len(legs) == 1:
                        final = legs[0]
                for t in strings:
                    m = re.search(
                        r"\b(immutable|mutable) (?:re)?borrow\b|\b(?:re)?borrows? .*?\b(immutably|mutably)\b",
                        t,
                        re.I,
                    )
                    if m:
                        stats["kind"] += 1
                        if (m[1] or m[2]).lower().startswith("imm") != (
                            final["kind"] == "Shared"
                        ):
                            flag("kind", [final["kind"], t])
                            break
                src = borrow["place"]
                names = [
                    n["name"]
                    for n in r["vars"][src["local"]].get("names", [])
                    if n["place"] == src
                ]
                if len(names) == 1 and node.get("data-rv-kind") == "call":
                    stats["name"] += 1
                    display = l["source"]["name"]
                    qualified = "(L" in display and qualified_shadow(
                        raw, timeline, node, x, r, borrow, physical, strings, names[0])
                    if qualified:
                        stats["qualified call source"] += 1
                    spelled = display.startswith("r#") and raw_call_source(
                        raw_spelling_input(root, path), timeline, node, x, r, borrow, strings, names[0])
                    if spelled:
                        stats["raw call source"] += 1
                    if (not qualified and not spelled and not re.fullmatch(
                        re.escape(names[0]) + r"[₀-₉]*", display
                    )) or not all(
                        re.search(r"(?<!\w)" + re.escape(display) + r"(?!\w)", t)
                        for t in strings
                    ):

                        flag("name", [names, l["source"]["name"], strings])
                    col = node.get("data-rv-var", "").split("@")[0]
                    if not qualified and col not in (display, names[0]):
                        flag("column", [col, display])
                    site = r["sites"][l["issue"]]
                    row = int(node.get("data-rv-line", 0))
                    row = physical.get(row, row)
                    # For multidimensional indexing the call can begin on
                    # the next row. Demand the actual Index::index MIR site.
                    callee = fact["to"]["Call"]
                    loc = callee["at"]
                    call = r["sites"].get(loc)
                    index = call and any(
                        e["k"] == "CallResult"
                        and e.get("callee", "")
                        and e["callee"].endswith("::index")
                        and ("bb%d[%d]" % tuple(e["at"])) == loc
                        for e in r["events"]
                    )
                    if site["line"] != row and not (index and call["line"] == row):
                        flag("row", [row, site["line"]])
                # Arrows and call glyphs denote one operation. An owner
                # dot can collect additional steps in a closure body.
                if node.get("data-rv-kind") in ("arrow", "call") and node.get(
                    "data-rv-effect"
                ):
                    stats["issuer"] += 1
                    if not any(
                        q.split("@")[-1].split("/")[0] == l["issue"]
                        for q in node.get("data-rv-effect").split()
                    ):
                        flag("issuer", [l["issue"], node.get("data-rv-effect")])
    return out, stats


if __name__ == "__main__":
    counts = collections.Counter()
    with concurrent.futures.ProcessPoolExecutor(int(os.environ.get("JOBS", 5))) as pool:
        for errors, stats in pool.map(
            read,
            (
                (Path(d), p)
                for d in sys.argv[1:]
                for p in sorted(Path(d).rglob("*.rs.z"))
            ),
            chunksize=5,
        ):
            counts.update(stats)
            for line in errors:
                print(line)
    print(counts, file=sys.stderr)
    sys.exit(int(any(k.startswith("!") or k == "failed" for k in counts)))
