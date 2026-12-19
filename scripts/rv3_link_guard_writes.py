"""DerefMut of a temporary guard, followed by the stated write.

Check the loan against the actual write, including the old payload's
destructor or the success edge of checked arithmetic. Resolve the
lender again on the dot that describes the write through this guard.
"""
from rv3_arguments import sole
from rv3_borrows import erased, issued
from rv3_calls import call
from rv3_contact import column, on_site, resolved_use
from rv3_link_branch_products import record
from rv3_link_deref import includes
from rv3_link_issuance import reference
from rv3_link_o_guardloans import arrow, guard, short
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_observe import only, quote
from rv3_paths import check_path
from rv3_replacements import incoming, plain_drop
from rv3_transfers import using
from rv3_writes import checked, written


def source(b, c, orig, payload):
    p = b.events[orig]["place"]
    l = p["local"]
    ty = "std::cell::RefCell<"+payload+">"
    if not b.scratch(l):
        if p["projection"] == ["deref"]:
            if b.v[l]["ty"] == "&"+ty and b.v[l]["immutable_ref"]:
                return l, "*", []
        elif not p["projection"] and b.v[l]["ty"] == ty:
            return l, "", []
        return
    # &Rc<RefCell<T>> supplies the cell by a separate deref call.
    d = only(b.defs[l])
    if d is None or p["projection"] != ["deref"] or sole(b, d, {"Borrow"}) != orig:
        return
    cv = call(b, d)
    if (not cv or cv.result != d or cv.block["callee"] != "std::ops::Deref::deref"
            or b.events[d]["callee"] != cv.block["callee"] or not cv.block["method"]
            or cv.block["call_source"] != "OverloadedOperator" or set(cv.args) != {1}
            or cv.site != c.site or cv.block["arguments"][0] != b.site(orig)
            or b.v[l]["ty"] != "&"+ty or erased(b.events[d]["type"]) != "&"+ty):
        return
    n = cv.args[1]
    a = b.definition(n)
    i = issued(b, a) if a is not None else None
    e = b.events[n]
    if (i is None or reference(b, i) != a or sole(b, a) != n or not includes(b, i, d)
            or e["k"] != "Move" or not e["move_out"] or not e["copy_type"] or e["fields"]
            or e["type"] != b.events[a]["type"] or b.site(n) != cv.site or b.site(i) != b.site(orig)):
        return
    q = b.events[i]
    root = q["place"]["local"]
    v = b.v[root]
    if (q["place"]["projection"] == ["deref"] and not q["fields"] and q["kind"] == "Shared"
            and v["immutable_ref"] and v["ty"] == erased(e["type"]) == "&std::rc::Rc<"+ty+">"):
        return root, "*", [i, a, n, d]


def receipt(b, t, store, lhs, name):
    put, write = store[-2:]
    if len(store) == 2:
        full = "[Tt]his writes through the mutable RefCell borrow obtained via "+quote(name+".")
        brief = "[Tt]he write uses the RefMut obtained via "+quote(name+".")
        return t.match(full, brief)
    old = store[0]
    mv = using(b, put)
    e = b.events[old]
    if (mv is None or not e["glue"] or plain_drop(b, old) is None
            or e["normal"] != b.events[write]["at"] or b.events[mv]["copy_type"]
            or not b.events[mv]["move_out"] or not (origin := incoming(b, mv))):
        return
    val = origin[0]
    if not (val.startswith("the value moved from ") or val.startswith("the new ")):
        return
    return t.match("[Uu]sing the mutable RefCell borrow via " + quote(name+", Rust drops the old value in "
                   +lhs+" before storing "+val+"."),
                   ["[Tt]he write uses the RefMut from "+quote(name+"."),
                    quote("Old value in "+lhs+" dropped."), quote("The assignment stores "+val+".")])


def proof(b, g):
    base = guard(b, g)
    if not base:
        return
    c, fn, kind, payload, inputs = base
    flow = short(b, c, kind, payload)
    if kind != "RefMut" or not flow or flow[2] != "after the write":
        return
    i, end, until, parts = flow
    a, n, d, *store = parts
    hit = only(arrow(b, c, fn, kind, i, end, until))
    cell = source(b, c, inputs[0], payload)
    if (not hit or not cell or b.events[n]["ordinal"] != 1 or b.definition(n) != a
            or b.events[g]["callee"] != c.block["callee"] or b.events[d]["arity"] != 1):
        return
    u = b.by_target[hit[0]]
    cue = agreement(u, hit)
    if (any(len(stream) != 3 or any(h for h, _ in stream[1:]) for stream in u.words)
            or b.site(n) != b.site(d) or b.site(d)["span"] != b.site(d)["callsite"]
            or not path_to(b, g, i) or not path_to(b, d, store[0])):
        return
    l, prefix, via = cell
    op = written(b, store[-2])
    lhs = "*"+b.source(g)
    span = tuple(b.site(inputs[0])["span"])
    if (not op or not b.root(l) or op[6:8] != tuple(b.site(d)["span"]) or b.source(d) != lhs
            or b.source(g) != b.root(l)+".borrow_mut()" or not resolved_use(b, l, list(span), True)
            or c.written[:2] != (op[6]+1, op[7]) or b.site(g) != c.site
            or b.site(store[-2])["macros"] or b.site(store[-2])["callsite"] != b.site(store[-2])["span"]
            or (op[-1] == "update") != (len(store) == 2)):
        return
    # The arrow names the returned guard and its borrow. Neither
    # citation describes passing the reference to DerefMut or the
    # different reference it returns. Keep both as premises only.
    ids = [g, a]
    if len(store) == 2:
        old = checked(b, store[0])
        if old is None or not prefix:
            return
        ids.extend(store)
        via.append(old)
    cuts = [*inputs, i, *parts, end, *via]
    if not all(on_site(b, j, u.m) and check_path(b, j, u.m, cue) for j in cuts):
        return
    for t in b.participants[l]:
        m = t.m
        k = m.binding
        if (m.role != "dot" or m.line != m.end or m.line != u.m.line or m.endpoints != (m.handle, None)
                or not k or column(b, l, m) != k.name or b.d.by_definition.get((b.body, k.start, k.stop)) != k
                or not {span, (k.start, k.stop)} <= b.d.tokens[m.handle]
                or not only(h for h in b.d.hir["use"] if h[4] == b.owner and h[:2] == span
                            and h[5:7] == (k.start, k.stop) and h[-1] == k.name)
                or not all(on_site(b, j, m) and check_path(b, j, m, cue) for j in cuts)):
            continue
        text = receipt(b, t, store, lhs, prefix+k.name)
        if not text or agreement(t, text) not in ("", cue):
            continue
        if any(h for stream, (pos, size) in zip(t.words, text[1:]) for h, _ in stream[pos+1:pos+size]):
            continue
        yield ids, [hit, text], cuts


def guard_writes(b):
    for g in b.kind["CallResult"]:
        if b.events[g]["callee"] == "std::cell::RefCell::<T>::borrow_mut":
            pair = only(proof(b, g))
            if pair:
                ids, refs, cuts = pair
                record(b, ids, refs, "temporary RefMut dereferenced for the stated write", cuts)
