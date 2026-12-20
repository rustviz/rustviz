"""Reference patterns on a slice obtained from a Vec.

Follow the receiver through as_slice or Index<RangeFull>, the
PtrMetadata test and the successful branch to the exact Ref. A
ConstantIndex and a Subslice on that branch are separate statements.
"""
from rv3_borrows import erased, issued, issue_store
from rv3_calls import call
from rv3_contact import column, field_at, on_site, qualifier, resolved_use
from rv3_inventory import region_points
from rv3_link_o_boxonly import contrary
from rv3_link_o_projections import binding, measured
from rv3_link_payloads import agreement, returned, source_pattern
from rv3_observe import LEND, only, quote
from rv3_paths import written_row
from rv3_results import vec_array


def receiver(b, c, elem):
    if not c or 1 not in c.args:
        return
    u = c.args[1]
    m = b.events[u]
    a = b.definition(u)
    i = issued(b, a) if a is not None else None
    if i is None:
        return
    q = b.events[i]
    p = q["place"]
    l = p["local"]
    var = b.v[l]
    arg = c.block["arguments"][0]
    if (m["k"] != "Move" or not m["copy_type"] or not m["move_out"] or not b.events[a]["auto_ref"]
            or m["type"] != b.events[a]["type"] or q["loan"] is None or q["kind"] != "Shared"
            or not b.root(l) or erased(m["type"]) != "&std::vec::Vec<" + elem + ">"
            or arg["macros"] or arg["span"] != b.site(i)["span"]):
        return
    key = only(key for h, key in b.addressed.items() if key.local == l and key.body == b.body
               and b.d.columns[h] == b.root(l) and binding(b, key, l))
    if not key:
        return
    name = key.name
    if p["projection"]:
        step = only(p["projection"])
        if not isinstance(step, dict) or "field" not in step or not var["arg"]:
            return
        field = field_at(b.d.members[key], (step["field"],))
        use = only(f for f in b.d.hir["field"] if f[4] == b.owner and f[:2] == tuple(arg["span"]))
        if (not field or not use or use[-1] != field or q["fields"] != [field]
                or not resolved_use(b, l, list(use[6:8]), True)):
            return
        name += "." + field
    elif q["fields"] or erased(m["type"]) != "&" + var["ty"] or not resolved_use(b, l, arg["span"], True):
        return
    return name, [i, a, u, c.result]


def vector(b, i, exact):
    """Exclude contradictory length claims on statically populated vectors."""
    l = b.events[i]["place"]["local"]
    if b.v[l]["arg"] and not b.defs[l]:
        return []
    j = only(b.defs[l])
    if j is None or b.events[j]["k"] != "CallResult" or not b.reaches(j, i):
        return
    c = call(b, j)
    a = vec_array(b, c) if c else None
    if a is not None:
        size = b.events[a]["aggregate"]["arity"]
        if size and (not exact or size == 1):
            return [a, j]


def entire(b, j, elem):
    """Check both the index operand and the shared reborrow of its result."""
    i = issued(b, j)
    if i is None:
        return
    q = b.events[i]
    p = q["place"]
    src = b.v[p["local"]]
    r = only(b.defs[p["local"]])
    x, y = b.site(i)["span"]
    if (r is None or p["projection"] != ["deref"] or q["fields"] or q["loan"] is not None
            or q["kind"] != "Shared" or b.events[j]["auto_ref"] or not b.scratch(p["local"])
            or not src["immutable_ref"] or src["ty"] != "&[" + elem + "]"
            or b.events[r]["k"] != "CallResult" or b.events[r]["place"]["projection"]
            or erased(b.events[r]["type"]) != src["ty"] or not b.reaches(r, i)
            or not only(t for t in b.d.hir["address"] if t[4] == b.owner and t[:2] == (x, y))):
        return
    c = call(b, r)
    proof = receiver(b, c, elem)
    if (not proof or c.block["callee"] != "std::ops::Index::index" or set(c.args) != {1, 2}
            or c.block["call_source"] != "OverloadedOperator" or c.site["macros"]):
        return
    name, via = proof
    u = c.args[2]
    m = b.events[u]
    a = b.definition(u)
    if (a is None or m["type"] != "std::ops::RangeFull" or m["k"] != "Move"
            or not m["copy_type"] or not m["move_out"]):
        return
    w = b.events[a]
    left, right = c.block["arguments"]
    if (w["op"] == "Aggregate" and w["type"] == m["type"] and w["aggregate"]
            and w["aggregate"]["adt"] == "RangeFull" and w["aggregate"]["arity"] == 0
            and b.site(a)["span"] == right["span"] and "Desugaring(RangeExpr)" in right["lowering"]
            and x < left["span"][0] < left["span"][1] <= c.site["span"][0] < right["span"][0]
            and right["span"][1] < c.site["span"][1] == y):
        return name + "[..]", [*via, a, u, i, j]


def piece(b, i):
    q = b.events[i]
    p, dst = q["place"], q["store"]
    path = p["projection"]
    if (q["kind"] != "Shared" or q["loan"] is not None or len(path) != 2 or path[0] != "deref"
            or q["fields"] or dst["projection"] or not b.scratch(p["local"])):
        return
    tail = path[1] == {"subslice": {"from": 1, "from_end": True, "to": 0}}
    if not tail and path[1] != {"constant_index": {"offset": 0, "min_length": 1, "from_end": False}}:
        return
    l, k = p["local"], dst["local"]
    v, w = b.v[l], b.v[k]
    pat = w.get("pattern")
    site = b.site(i)
    if (not v["immutable_ref"] or not v["ty"].startswith("&[") or not v["ty"].endswith("]")
            or not b.root(k) or not w["user"] or w["guard_ref"] or not pat or pat["macros"]
            or site["macros"] or site["span"] != site["callsite"] or site != w["source"]
            or not pat["span"][0] <= site["span"][0] < site["span"][1] <= pat["span"][1]
            or any(loan["at"] == q["at"] for loan in b.raw["loans"])
            or tuple(q["at"]) not in region_points(b.raw["inferred"].get(str(q["region"]), ""))):
        return
    elem = v["ty"][2:-1]
    a = issue_store(b, i)
    j = only(b.defs[l])
    if (a is None or issued(b, a) != i or only(b.peers(q["at"], LEND)) != i
            or b.events[a]["auto_ref"] or only(b.defs[k]) != a or b.site(a) != site
            or w["ty"] != (v["ty"] if tail else "&" + elem)
            or j is None or b.events[j]["place"] != dict(local=l, projection=[])
            or b.site(j)["macros"] or b.site(j)["span"] != v["source"]["span"]
            or not source_pattern(b, tuple(pat["span"]), tuple(b.site(j)["span"]))
            or not b.reaches(j, i) or contrary(b, i)):
        return
    steps = measured(b, i, 1)
    if (not steps or b.events[steps[-1]]["k"] != "Copy" or b.definition(steps[-1]) != j):
        return
    exact = b.events[steps[1]]["operator"] == "Eq"
    if exact and (tail or b.events[j]["k"] == "CallResult"):
        return
    if b.events[j]["k"] == "CallResult":
        c = returned(b, j)
        proof = receiver(b, c, elem)
        if (not proof or c.block["callee"] != "std::vec::Vec::<T, A>::as_slice" or set(c.args) != {1}
                or c.written[-1] != "method" or c.function != c.target() or c.function != "as_slice"):
            return
        text = "as_slice’s result from index 1 onward" if tail else "element 0 of the slice returned by as_slice"
        mode = "as_slice"
    else:
        proof = entire(b, j, elem)
        if not proof:
            return
        text = proof[0] + ("[1..]" if tail else "[0]")
        mode = "full range"
    init = vector(b, proof[1][0], exact)
    if init is not None:
        return k, mode, tail, text, [a, *steps, *proof[1], *init]


def receipt(b, i, k, mode, part):
    for t in b.lines[written_row(b, i)]:
        m = t.m
        if (m.role != "dot" or m.lane or m.line != m.end or m.endpoints != (m.handle, None)
                or not on_site(b, i, m) or not (name := column(b, k, m))
                or not (pat := binding(b, m.binding, k)) or pat[-1] != "ref"
                or list(pat[:2]) != b.site(i)["span"]):
            continue
        first = "[Tt]" + quote("his stores an immutable reference to " + part + " in " + name + ".")
        brief = "[Bb]" + quote("orrow of " + part + " for " + name + ".")
        context = qualifier(b, i)
        if mode == "full range":
            hit = t.match(first, brief, context=context)
            if agreement(t, hit) == "":
                yield [hit]
            continue
        cue = "When the L" + str(b.site(i)["line"]) + " slice is nonempty, "
        dot = t.match(quote(name + " now holds an immutable reference."),
                      quote(name + " gets an immutable reference."), context=context)
        if agreement(t, dot) != cue:
            continue
        for u in b.lines[m.line]:
            arrow = u.m
            if (arrow.role != "arrow" or arrow.line != arrow.end or arrow.lane
                    or arrow.endpoints != (None, m.handle) or arrow.symbols[0] != "as_slice"
                    or column(b, k, arrow, 1) != name or not on_site(b, i, arrow)):
                continue
            hit = u.match(first, brief, context=context)
            if agreement(u, hit) == cue:
                yield [hit, dot]


def run(b):
    for i in b.kind["Borrow"]:
        if b.rows[i]["rule"] or b.reasons[i] or not (proof := piece(b, i)):
            continue
        k, mode, tail, part, steps = proof
        hits = only(receipt(b, i, k, mode, part))
        if hits:
            desc = "subslice" if tail else "first element"
            b.record([i], hits, "slice pattern borrows " + desc + " via " + mode, via=steps)
