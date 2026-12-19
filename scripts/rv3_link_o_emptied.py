"""A replacement with nothing left to destroy after earlier moves.

The old place can be a field or the contents of a Box. A bit on the
root alone cannot tell us which payloads remain. Check the preceding
moves, every selected tag, the actual write and the absence of glue at
this particular terminator in the elaboration.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_boundaries import edges
from rv3_calls import call
from rv3_contact import access_name, column, on_site, qualifier, resolved_use
from rv3_destruction import selected_tags
from rv3_link_branch_ends import decision
from rv3_link_o_exhausted import moved
from rv3_link_o_projections import binding
from rv3_link_o_replaced import absent, subject, writer
from rv3_link_payloads import agreement
from rv3_observe import WRITERS, only, quote
from rv3_paths import written_row
from rv3_receipts import article
from rv3_results import result_names
from rv3_transfers import noncopy, type_label, using
from rv3_writes import written

STRING = "std::string::String"
OPTION = "std::option::Option<"


def emptied(b, i, part, ty, names):
    """Walk every real predecessor up to an exact move of the needed part."""
    e = b.events[i]
    pending = [tuple(e["at"])]
    seen, uses = set(), set()
    while pending:
        point = pending.pop()
        if point in seen:
            continue
        seen.add(point)
        k, step = point
        prev = [(k, step - 1)] if step else [u for u in b.pred[point] if point in edges(b, list(u))]
        if not prev or point == (0, 0):
            return
        for u in prev:
            relevant = [n for n in b.peers(list(u), WRITERS | {"Move", "DropSite", "Borrow", "Reservation", "ScopeEnd"})
                        if b.events[n]["place"]["local"] == part["local"]]
            if not relevant:
                pending.append(u)
                continue
            n = only(relevant)
            if n is None or not moved(b, e, n):
                return
            op = b.events[n]
            if (op["place"] != part or op["op"] != "Use" or op["fields"] != names
                    or erased(op["type"]) != ty or len(op["move_out"]) != 1):
                return
            uses.add(n)
    return sorted(uses)


def option(b, e, w):
    """None needs no glue. On each Some history verify its sole payload move."""
    p = e["place"]
    field = dict(local=p["local"], projection=p["projection"] + [{"downcast": 1}, {"field": 0}])
    if (e["glue_paths"] != [p] or field not in e["absent"] or p not in e["initialized"]
            or not w["type"].endswith(">")):
        return
    cast = dict(local=p["local"], projection=p["projection"] + [{"downcast": 1}])
    active = field in e["initialized"]
    state = [dict(absent=False, init=True, place=cast), dict(absent=True, init=active, place=field)]
    cuts = [x for x in e["arrivals"] if len(x["via"]) == 2]
    if (not cuts or e["absent"] != [field] or e["initialized"] != [p, cast] + ([field] if active else [])
            or not all(x["any"] and x["root"] and not x["absent"] and x["parts"] == state for x in cuts)):
        return
    table = [dict(arity=0, destructor=False, empty=True, glue=[], index=0, name="None", parts=[], tag="0"),
             dict(arity=1, destructor=False, empty=False, glue=[0], index=1, name="Some", parts=[field], tag="1")]
    via, taken = set(), set()
    for item in selected_tags(b, e["at"], p):
        if not item:
            return
        variants, active, moves = item
        tag = only(active)
        j = only(n for n in b.kind["Assignment"] if b.events[n]["variants"] is variants)
        if (variants != table or not tag or j is None or b.events[j]["input"] != p
                or len(moves) != len(tag["parts"])):
            return
        k = b.events[j]["at"][0]
        block = b.blocks[k]
        to = dict(block["switch"]).get(tag["tag"], block["otherwise"])
        test = decision(b, k, to)
        if not test or test[0] != ("variant", tag["name"], k, to, j):
            return
        via.update(test[1])
        for n in moves:
            op = b.events[n]
            if (not moved(b, e, n) or op["op"] != "Use" or op["place"] != field
                    or op["fields"] != w["fields"] + ["0"] or len(op["move_out"]) != 1
                    or erased(w["type"]) != OPTION + erased(op["type"]) + ">"):
                return
            taken.add(n)
    if taken and via:
        return sorted(via | taken)


def history(b, i, a):
    e, w = b.events[i], b.events[a]
    p, at = e["place"], e["at"]
    l = p["local"]
    bb, v = b.blocks[at[0]], b.v[l]
    if (not bb["real"] or bb["cleanup"] or not e["tracked"] or not e["drop_live"]
            or edges(b, at) != [tuple(e["normal"])] or not v["needs_drop"] or v["guard_ref"]
            or not b.blocks[e["normal"][0]]["real"] or b.site(i)["lowering"]
            or not b.raw["runtime_graph"] or list(b.peers(at, "RuntimeDrop"))
            or any(r["at"] == at and not r["cleanup"] for r in b.raw["runtime"] + b.raw["runtime_graph"])):
        return
    cuts = [x for x in e["arrivals"] if len(x["via"]) == 2]
    if (sorted(x["via"] for x in cuts) != sorted([k, at[0]] for k, _ in b.pred[at[0], 0])
            or any(x["whole"] for x in cuts)):
        return
    ty = erased(w["type"])
    if e["glue_paths"] == [p] and p in e["absent"]:
        if (not p["projection"] or e["absent"] != [p]
                or e["initialized"] != ([p] if any(x["root"] for x in cuts) else [])
                or not all(x["absent"] and not x["parts"] and x["root"] == x["any"] for x in cuts)):
            return
        if via := emptied(b, i, p, ty, w["fields"]):
            return "place", via
    elif ty.startswith(OPTION):
        if via := option(b, e, w):
            return "variant", via
    elif p["projection"] == ["deref"] and ty == "(" + STRING + ", i32)":
        part = dict(local=l, projection=["deref", {"field": 0}])
        if (e["glue_paths"] != [part] or e["absent"] != [part] or e["initialized"] != [p]
                or not cuts or not all(x["root"] and not x["absent"] and x["parts"] == [
                    dict(absent=True, init=False, place=part)] for x in cuts)):
            return
        if via := emptied(b, i, part, STRING, ["0"]):
            return "tuple", via


def headings(b, a, label):
    """Reconstruct the clause which carries the path of the no-drop clause."""
    w = b.events[a]
    ty = erased(w["type"])
    name = quote(label)
    if w["place"]["projection"][:1] == ["deref"]:
        yield "[Tt]his assignment writes a new value to " + name + r"\.", name + r" is written here\.", []
        return
    if typ := type_label(ty):
        item = quote(article(typ) + ".")
        yield name + " now holds " + item, name + " holds " + item, []
    m = using(b, a)
    if m is None or not noncopy(b.events[m]):
        return
    n = b.definition(m)
    if n is None or b.events[n]["k"] != "CallResult" or sole(b, n) != m:
        return
    c, src, op = call(b, n), b.events[n], b.events[m]
    if (not c or c.result != n or src["place"] != op["place"] or src["type"] != op["type"]
            or src["type"] != w["type"] or b.site(n)["callsite"] != list(written(b, a)[10:12])
            or written_row(b, n) != written_row(b, a)):
        return
    for fn in result_names(b, c):
        typ = "String" if ty == STRING else "value"
        verb = " owns" if ty == STRING else " holds"
        yield (quote(label + " now" + verb + " a " + typ + " moved from " + fn + "’s result."),
               quote(label + " gets a " + typ + " from " + fn + " (moved)."), [n, m])


def nested(b, a, m):
    """For an auto-dereferenced field on the root dot, check the staged RHS too."""
    w = b.events[a]
    steps = w["place"]["projection"]
    l = w["place"]["local"]
    if (len(steps) != 3 or steps[:2] != ["deref", "deref"] or not isinstance(steps[-1], dict)
            or set(steps[-1]) != {"field"} or not b.v[l]["ty"].startswith("std::boxed::Box<std::boxed::Box<")
            or len(w["fields"]) != 1 or column(b, l, m) != m.column):
        return
    label = access_name(b, a, m)
    key = m.binding
    site = written(b, a)
    if not label or label != m.column + "." + w["fields"][0] or b.source(a) != key.name + "." + w["fields"][0]:
        return
    field = only(h for h in b.d.hir["field"] if h[4] == b.owner and h[:2] == site[6:8]
                 and h[-1] == w["fields"][0])
    if not field or not only(h for h in b.d.hir["use"] if h[4] == b.owner and h[:2] == field[6:8]
                             and h[5:7] == (key.start, key.stop) and h[-1] == key.name):
        return
    u = using(b, a)
    j = b.definition(u) if u is not None else None
    v = using(b, j) if j is not None and b.events[j]["k"] == "Assignment" else None
    if v is None or sole(b, j) != u or not b.scratch(b.events[j]["place"]["local"]):
        return
    op = b.events[v]
    root = op["place"]["local"]
    name = b.root(root)
    if (op["place"]["projection"] or not name or b.source(v) != name or b.site(v)["span"] != list(site[10:12])
            or not resolved_use(b, root, b.site(v)["span"], True)
            or not all(noncopy(b.events[n]) and b.events[n]["type"] == w["type"] for n in (v, u))
            or b.events[j]["type"] != w["type"] or b.v[root]["ty"] != erased(w["type"])):
        return
    return label, (quote(label + " receives the value moved from " + name + "."),
                   quote("Store the value moved from " + name + " in " + label + "."), [v, j, u])


def receipts(b, i, a):
    l = b.events[i]["place"]["local"]
    for t in b.participants[l]:
        m = t.m
        if (m.role != "dot" or m.endpoints != (m.handle, None) or m.end != m.line
                or not binding(b, m.binding, l) or not on_site(b, i, m) or not on_site(b, a, m)
                or b.d.stroke_lanes.get(m.id, m.lane) != m.lane):
            continue
        if label := subject(b, a, m):
            clauses = headings(b, a, label)
        elif staged := nested(b, a, m):
            label, heading = staged
            clauses = [heading]
        else:
            continue
        ex = quote("This write runs no destructor for " + label + ".")
        br = quote("No destructor for " + label + ".")
        for first, second, via in clauses:
            hit = t.match([first, ex], [second, br], context=qualifier(b, i))
            path = agreement(t, hit)
            if (path in (None, "On this path, ") or absent(b, i) and (not path or not via)
                    or any(size != 2 or words.count(words[j + 1]) != 1
                           for words, (j, size) in zip(t.words, hit[1:], strict=True))):
                continue
            x, y = b.site(i)["span"]
            if not path and any(owner == b.owner and leg[0] <= x < y <= leg[1]
                                and part not in m.lane.split("/") for (owner, part), leg in b.d.legs.items()):
                continue
            yield hit, via


def run(b):
    for i in b.kind["DropSite"]:
        if b.rows[i]["rule"] or b.reasons[i] or (a := writer(b, i)) is None:
            continue
        proof = history(b, i, a)
        if proof and (claim := only(receipts(b, i, a))):
            kind, via = proof
            hit, rhs = claim
            b.record([i], [hit], "no replacement destructor after moves from " + kind, via=[*via, *rhs, a])
