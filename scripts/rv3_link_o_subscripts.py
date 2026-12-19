"""Prove the loan that supplies an overloaded index operation.

The receiver can have a complete receipt even when the return value
is unnamed. Separate that loan from borrowing the returned place.
"""
from html import unescape

from rv3_arguments import sole
from rv3_borrows import erased, issued, issue_store
from rv3_calls import call
from rv3_contact import anchors, qualifier
from rv3_inventory import region_points
from rv3_link_index import subscript
from rv3_link_index_comparisons import operand, receiver
from rv3_link_index_receivers import inputs, same_loan
from rv3_link_initializers import destination
from rv3_link_issuance import paired, subject
from rv3_link_o_boxonly import contrary
from rv3_link_o_projections import binding
from rv3_link_payloads import agreement
from rv3_link_prepared_refs import anchored
from rv3_link_updates import dot
from rv3_observe import only, quote, statement
from rv3_words import clauses


def typed(b, q):
    """Verify the key, referent type and return type of this Index impl."""
    i, a, m = q.inputs()
    e = b.events[i]
    l = e["place"]["local"]
    if (e["k"] != "Borrow" or e["kind"] != ("Mut { kind: Default }" if q.mutable else "Shared")
            or not same_loan(b, e) or b.v[l]["guard_ref"] or b.site(i) != b.site(a)
            or b.site(m) != b.site(q.result) or b.events[m]["ordinal"] != 1 or b.events[m]["fields"]
            or b.site(i)["lowering"] or b.site(m)["lowering"] or b.rows[i]["lane"] != "normal"
            or contrary(b, i) or not b.reaches(a, m)):
        return
    c = call(b, q.result)
    if c.block["cleanup"] or not c.block["real"] or c.args.get(1) != m:
        return
    prefix = "&mut " if q.mutable else "&"
    start = erased(b.events[a]["type"])
    end = erased(b.events[q.result]["type"])
    if (not start.startswith(prefix) or not end.startswith(prefix) or not end[len(prefix):]
            or any(b.site(n)["macros"] for n in (*q.inputs(), q.result))):
        return
    source, target = start[len(prefix):], end[len(prefix):]
    k = c.args.get(2)
    via = [a, m, q.result]
    if k is None:
        key = b.d.source[q.op[10]:q.op[11]]
        if not key.isdigit():
            return
        ty = "usize"
    else:
        w = b.definition(k)
        if (w is None or not b.reaches(w, k) or b.events[k]["ordinal"] != 2 or b.events[k]["fields"]
                or b.events[k]["place"]["projection"] or b.site(k)["macros"]):
            return
        ty = b.events[k]["type"]
        via.extend([k, w])
    if ty == "usize":
        if source in {"std::vec::Vec<" + target + ">", "std::collections::VecDeque<" + target + ">"}:
            return via
    elif ty in {"std::ops::RangeFull", "std::ops::RangeFrom<usize>", "std::ops::RangeTo<usize>"}:
        if source == target and (source == "str" or source.startswith("[") and source.endswith("]")):
            return via
        if source == "std::string::String" and target == "str":
            return via


def receives(b, q):
    """A direct &v[key] or &mut v[key] initializes one named binding."""
    j = sole(b, q.result, {"Borrow"})
    if j is None:
        return
    e = b.events[j]
    l = e["store"]["local"]
    v = b.v[l]
    pat = v.get("pattern")
    s = b.site(j)
    a, z = s["span"]
    w = issue_store(b, j)
    parent = b.events[q.result]
    if (not b.root(l) or not v["user"] or not pat or v["arg"] or v["guard_ref"]
            or not v["ref"] or v["immutable_ref"] == q.mutable or v["copy_type"] == q.mutable
            or pat["macros"] or v["source"]["macros"]
            or not pat["span"] == pat["callsite"] == v["source"]["span"] == v["source"]["callsite"]
            or e["store"]["projection"] or e["place"] != dict(parent["place"], projection=["deref"])
            or e["fields"] or not b.reaches(q.result, j) or not same_loan(b, e)
            or e["kind"] != b.events[q.loan]["kind"] or w is None or issued(b, w) != j
            or w not in b.defs[l] or b.site(w) != s or s["macros"] or s["lowering"]
            or s["span"] != s["callsite"] or erased(parent["type"]) != v["ty"]
            or erased(b.events[w]["type"]) != v["ty"] or not a < q.op[0] < q.op[1] == z
            or b.d.source[a:q.op[0]].strip() != (b"&mut" if q.mutable else b"&")
            or not only(h for h in b.d.hir["address"] if h[4] == b.owner and h[:2] == (a, z))):
        return
    # Writing through a newly bound &mut does not repoint its slot.
    for n in b.defs[l]:
        if n != w and (not q.mutable or b.events[n]["k"] != "Assignment"
                       or b.events[n]["place"]["projection"] != ["deref"] or not b.reaches(w, n)):
            return
    regions = b.raw["inferred" if e["loan"] is None else "indexed"]
    if tuple(e["at"]) not in region_points(regions.get(str(e["region"]), "")):
        return
    init = only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[:2] == (a, z)
                and list(h[10:12]) == pat["span"] and h[6] <= h[10] < h[11] < a < z <= h[7])
    if not init:
        return
    kind = "a mutable" if q.mutable else "an immutable"
    for t, name in anchors(b, l):
        mark = t.m
        patname = binding(b, mark.binding, l)
        if (not patname or patname[-1] != ("mutref" if q.mutable else "ref")
                or not destination(b, l, t, init) or not anchored(b, mark) or not dot(b, j, mark)
                or mark.line != q.op[2] or init[9] != mark.line):
            continue
        hit = t.match(quote(f"{name} now holds {kind} reference."),
                      quote(f"{name} gets {kind} reference."), context=qualifier(b, j))
        cue = agreement(t, hit)
        if cue not in (None, "On this path, "):
            yield name, hit, cue, [j, w]


def holder(b, q):
    """The holder clause qualifies the receiver, without crediting the second loan."""
    data = only(receives(b, q))
    if not data:
        return
    goal, held, cue, via = data
    i = q.loan
    l = b.events[i]["place"]["local"]
    how = "mutably" if q.mutable else "immutably"
    for t in b.participants[l]:
        m = t.m
        label = subject(b, i, m)
        if (not label or not anchored(b, m) or not binding(b, m.binding, l)
                or not all(dot(b, j, m) for j in (*q.inputs(), q.result))
                or b.d.stroke_lanes.get(m.id, m.lane) != m.lane or b.source(i) != m.column
                or q.op[6:8] not in b.d.tokens[m.handle]):
            continue
        purpose = f" for {q.text} to supply {goal}."
        kind = "[Mm]utable" if q.mutable else "[Ii]mmutable"
        hit = paired(b, i, t, quote(f"Rust borrows {label} {how}" + purpose),
                     kind + " borrow of " + quote(label + purpose))
        if agreement(t, hit) == cue:
            yield [hit, held], via


def proof(b, q):
    if view := only(inputs(b, q)):
        t, hit = view
        l = b.events[q.loan]["place"]["local"]
        if (agreement(t, hit) not in (None, "On this path, ") and binding(b, t.m.binding, l)
                and b.d.stroke_lanes.get(t.m.id, t.m.lane) == t.m.lane):
            return [hit], [], "through a reference"
    if (view := only(receiver(b, q))) and (args := operand(b, q)):
        return [view[1]], args[2], "in an assertion operand"
    if view := only(holder(b, q)):
        return *view, "into an explicit reference"


def combined(b, hit):
    """Check the two physical contributors to the same dispatched hover.

    The circle supplies the branch and binding. The call glyph at that
    exact point supplies the indexing sentence, even on an offset leg.
    """
    pos, *ranges = hit
    t = b.by_target[pos]
    m = t.m
    other = only(u.m for u in b.lines[m.line] if u.m.role == "call" and u.m.handle == m.handle)
    if (not other or not m.hit or not other.hit or other.words != m.words or other.lane
            or other.endpoints != m.endpoints or other.symbols != m.symbols or other.column != m.column
            or other.end != m.end or other.binding != m.binding or b.binding(other, m.handle) != m.binding
            or b.d.stroke_lanes.get(m.id, "") != m.lane):
        return False
    nodes = [el for el in b.d.panel.iter() if el.get("data-rv-id") in (m.id, other.id)]
    circle, glyph = (only(el for el in nodes if el.get("data-rv-id") == key) for key in (m.id, other.id))
    if (circle is None or glyph is None or circle.tag.rsplit("}", 1)[-1] != "circle"
            or glyph.tag.rsplit("}", 1)[-1] != "use" or any(el.get("transform")
                or el.get("data-hash") != m.handle
                or b.d.physical.get(int(el.get("data-rv-line", 0))) != m.line for el in nodes)):
        return False
    x, y = circle.get("cx"), circle.get("cy")
    if (not x or not y or (x, y) != (glyph.get("x"), glyph.get("y"))
            or not m.lane and float(x) != b.d.axes.get(m.handle)
            or float(y) + 5 != b.d.baselines.get(m.line)):
        return False
    for key, seq, (j, size) in zip(("text", "brief"), t.words, ranges, strict=True):
        attr = "data-tooltip-" + key
        line, label = ([statement(w) for w in clauses(unescape(el.get(attr, "")))] for el in (circle, glyph))
        if size != 1 or seq[j] in line or label.count(seq[j]) != 1:
            return False
    return True


def run(b):
    for n in b.kind["CallResult"]:
        if b.events[n]["callee"] not in {"std::ops::Index::index", "std::ops::IndexMut::index_mut"}:
            continue
        q = subscript(b, n)
        if (not q or b.rows[q.loan]["rule"] or b.reasons[q.loan] or not (via := typed(b, q))
                or not (view := proof(b, q))):
            continue
        hits, rest, why = view
        if combined(b, hits[0]):
            b.record([q.loan], hits, "borrow of an indexing receiver " + why, via=[*via, *rest])
