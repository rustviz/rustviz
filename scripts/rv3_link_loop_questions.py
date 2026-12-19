"""An unused success copy on an iterator item.

Use the complete receiver of Iterator::next, its Some edge, the loop
pattern receipt and the visible segment from that receipt to the ?
operand. The code panel may omit both highlights in a lowered loop.
"""
from rv3_arguments import sole
from rv3_borrows import erased, issued
from rv3_calls import call
from rv3_contact import column, on_site, resolved_use
from rv3_link_deref import includes
from rv3_link_iterators import issuance
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_question_statements import output
from rv3_link_reused_fields import read
from rv3_link_try import alternatives, extraction, operator, read_into, source
from rv3_observe import only
from rv3_paths import check_path, loop_result
from rv3_transfers import loop_phrase, noncopy, payload, using


def next_item(b, item, get):
    part = payload(b, get)
    if not part:
        return
    case, pos, variant, field, tail = part
    j = loop_result(b, case)
    c = call(b, j) if j is not None else None
    if (not c or pos or field or tail or variant["name"] != "Some" or variant["arity"] != 1
            or c.block["callee"] != "std::iter::Iterator::next" or set(c.args) != {1}
            or not b.reaches(j, get) or not read_into(b, item, get)
            or not loop_phrase(b, item, get, j)):
        return
    a = c.args[1]
    w = b.definition(a)
    res = only(n for n in b.kind["Reservation"] if issuance(b, n) == w) if w is not None else None
    if (res is None or not noncopy(b.events[a]) or sole(b, w) != a
            or b.events[w]["type"] != b.events[a]["type"] or not includes(b, res, j)
            or not only(v for v in b.raw["loans"] if v["loan"] == b.events[res]["loan"]
                        and v.get("activate") == b.events[j]["at"])):
        return
    p = b.events[res]["place"]
    slot = only(b.defs[p["local"]])
    loan = issued(b, slot) if slot is not None else None
    if (loan is None or p["projection"] != ["deref"] or issuance(b, loan) != slot
            or not b.reaches(slot, res) or not includes(b, loan, j)):
        return
    obj = b.events[loan]["place"]
    put = only(b.defs[obj["local"]])
    moved = using(b, put) if put is not None else None
    if moved is None or not noncopy(b.events[moved]) or obj["projection"]:
        return
    k = b.definition(moved)
    inner = call(b, k) if k is not None else None
    ty = b.v[obj["local"]]["ty"]
    if (not inner or inner.block.get("lang") != "IntoIterator" or set(inner.args) != {1}
            or inner.block["callee"] != "std::iter::IntoIterator::into_iter" or sole(b, k) != moved
            or b.events[k]["type"] != b.events[moved]["type"]
            or not all(erased(b.events[r]["type"]) == ty for r in (k, put))
            or not all(erased(b.events[r]["type"]) == "&mut "+ty for r in (w, slot))):
        return
    # A back edge passes this same receiver borrow from the preceding
    # iteration. Branch notices and ends of that loan do not write it.
    def prior(i):
        e = b.events[i]
        return (i == loan or e["k"] == "ReferenceBranch" or
                e["k"] == "LoanEnd" and e["loan"] == b.events[loan]["loan"])

    cycle = only(h for h in b.d.hir["cycle"] if h[4] == b.owner and h[:2] == tuple(c.site["callsite"]))
    chain = [k, moved, put, loan, slot, res, w, a, j]
    if (cycle and b._reaches(put, loan, sibling=prior) and all(b.site(v) == c.site for v in chain)
            and c.site["lowering"] == ["Desugaring(ForLoop)"] and not c.site["macros"]):
        return cycle, [*chain, case[4], get, item]


def pattern(b, l, n):
    v = b.v[l]
    pat = v.get("pattern")
    item = only(b.defs[l])
    get = using(b, item) if item is not None else None
    if (get is None or not pat or not v["copy_type"] or v["ref"] or not v["user"]
            or b.events[get]["k"] != "Copy" or b.events[get]["move_out"]
            or b.events[n]["place"] != b.events[item]["place"] or not b.reaches(item, n)
            or not v["ty"].startswith("std::option::Option<")
            or b.site(item) != v["source"] or b.site(get) != b.site(item)
            or pat["span"] != v["source"]["span"] or pat["macros"]
            or pat["lowering"] != ["Desugaring(ForLoop)"]):
        return
    origin = next_item(b, item, get)
    if not origin:
        return
    loop, chain = origin
    d = b.d
    span = tuple(pat["span"])
    actual = tuple(b.site(n)["span"])
    name = b.root(l)
    if (not name or not loop[0] < span[0] < span[1] < actual[0] < actual[1] < loop[1]
            or tuple(pat["callsite"]) != loop[:2] or b.source(item) != name or b.source(n) != name
            or not only(h for h in d.hir["lowered"] if h[4] == b.owner and h[7:9] == loop[:2]
                        and h[-2:] == ("iteration", "Some") and h[0] <= actual[0] < actual[1] <= h[1])
            or not only(h for h in d.hir["definition"] if h[4] == b.owner and h[:2] == span and h[-1] == name)
            or not only(h for h in d.hir["binding"] if h[:2] == span and h[4:6] == (name, "value"))
            or not only(h for h in d.hir["use"] if h[4] == b.owner and h[5:7] == span and h[:2] == actual
                        and h[-1] == name) or not resolved_use(b, l, list(actual), True)):
        return
    return chain


def bridge(b, n, t, chain):
    m = t.m
    h = m.handle
    key = m.binding
    if (not key or m.role != "dot" or m.end != m.line or m.lane or m.endpoints != (h, None)
            or column(b, key.local, m) != key.name or m.symbols != (key.name, "")
            or b.d.chosen.get(h) != key or only(b.d.bindings[key.name]) != key
            or only(b.d.declared[h]) != key or only(x for x, label in b.d.columns.items()
                                                    if label == key.name) != h
            or (key.start, key.stop) != tuple(b.site(chain[-1])["span"])
            or key.line >= m.line or not on_site(b, n, m)):
        return
    if b.d.tokens[h] and not {(key.start, key.stop), tuple(b.site(n)["span"])} <= b.d.tokens[h]:
        return

    def segment(role, end):
        return only(u for u in b.participants[key.local] if u.m.role == role and u.m.binding == key
                    and u.m.handle == h and u.m.line == key.line and u.m.end == end and not u.m.lane
                    and u.m.hit and u.m.endpoints == m.endpoints and u.m.symbols == m.symbols
                    and column(b, key.local, u.m) == key.name and b.d.on_branch(u.m))

    first = segment("dot", key.line)
    line = segment("line", m.line)
    cue = "On each pass, "
    if (not first or not line or not all(on_site(b, i, first.m) and check_path(b, i, first.m, cue)
                                        for i in chain[-2:])):
        return
    name = key.name
    start = read(first, cue, [f"{name} now holds a copy of the iterator’s next Option."],
                 [f"{name} gets a copy of the iterator’s next Option."])
    state = read(line, "", [f"{name} owns its Option here.", "This value’s type implements Copy."],
                 [f"{name} owns its Option.", "Its type is Copy."])
    if start and state:
        return start, state


def loop_questions(b):
    if not b.d.hir["cycle"] or not b.d.hir["question"]:
        return
    for j in b.kind["CallResult"]:
        data = operator(b, j)
        if not data:
            continue
        c, arg, i = data
        n = using(b, i)
        a, z = c.site["span"]
        row = c.site["line"]
        if (n is None or b.events[n]["k"] != "Copy" or not read_into(b, i, n)
                or not path_to(b, i, arg) or b.site(i) != b.site(n) or b.site(arg) != c.site
                or b.site(n)["span"] != [a, z-1] or b.d.source[z-1:z+1] != b"?;"
                or not only(r for r in b.d.hir["stmt"] if r == (a, z+1, row, row))
                or not only(r for r in b.d.hir["question"] if r == (a, z, row, row, b.owner))):
            continue
        chain = pattern(b, b.events[n]["place"]["local"], n)
        arms = alternatives(b, c)
        if not chain or not arms:
            continue
        plus, minus, test = arms
        out = output(b, c, plus)
        if not out or not b.events[out[2]]["copy_type"] or b.events[out[2]]["move_out"]:
            continue
        for t, refs in source(b, c, i, n):
            origin = bridge(b, n, t, chain)
            hit = extraction(b, plus, t)
            cue = "On each pass where ? succeeds, "
            if (origin and all(agreement(t, r) == "On each pass, " for r in refs)
                    and agreement(t, hit) == cue and all(on_site(b, k, t.m) and check_path(b, k, t.m, cue)
                                                        for k in out)
                    and all(r[1:] == ([pos, 1], [pos, 1]) for pos, r in enumerate([*refs, hit]))):
                b.record(out[2:], [*origin, *refs, hit], "unused success copy of an iterator item",
                         via=[*chain, n, i, arg, j, *test, *out[:2], *minus])
                break
