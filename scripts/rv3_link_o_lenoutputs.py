"""A len receiver on an explicit return or inside an async body.

The branch spelling comes from both operands of a checked comparison.
Preserve spaces inside the literal. For the polling caption, distinguish
the wrapper argument from the local extracted from the future's frame.
"""
from rv3_borrows import edge_matches, erased, issued
from rv3_boundaries import edges
from rv3_calls import call
from rv3_contact import column, on_site, resolved_use
from rv3_link_branch_ends import decision
from rv3_link_call_ends import continuous
from rv3_link_index_receivers import same_loan
from rv3_link_issuance import reference
from rv3_link_o_lastuse import operand
from rv3_link_o_latches import selection
from rv3_link_o_projections import binding
from rv3_link_patterns import path_to
from rv3_observe import Body, only
from rv3_paths import outcomes, written_row
from rv3_transfers import noncopy, using


STR = "core::str::<impl str>::len"
STRING = "std::string::String"


def invoke(b, n):
    result = b.events[n]
    c = call(b, n)
    if (not c or result.get("callable") or result["place"] != dict(local=0, projection=[])
            or result["type"] != "usize" or b.v[0]["ty"] != "usize" or result["fields"]
            or result["arity"] != 1 or set(c.args) != {1} or not c.block["method"]
            or c.block.get("call_source") != "Normal" or not c.block["real"] or not c.block["checked"]
            or c.block["cleanup"] or c.block["checked_targets"] != c.block["targets"]
            or edges(b, result["at"]) != [tuple(result["successor"])] or c.site["macros"]
            or c.site["lowering"] or c.site["span"] != c.site["callsite"]):
        return
    arg = c.args[1]
    sent = b.events[arg]
    w = b.definition(arg)
    if (w is None or (i := issued(b, w)) is None or reference(b, i) != w
            or sent["k"] != "Move" or not sent["move_out"] or not sent["copy_type"]
            or sent["fields"] or b.site(arg) != c.site):
        return
    q, write = b.events[i], b.events[w]
    site = b.site(i)
    if (q["k"] != "Borrow" or q["kind"] != "Shared" or q["fields"] or not same_loan(b, q)
            or q["store"] != sent["place"] or write["fields"] or not write["auto_ref"]
            or write["unsize_slice"] or write["type"] != sent["type"] or write["repr"] != sent["repr"]
            or site != b.site(w) or site != c.block["arguments"][0] or site["macros"] or site["lowering"]
            or site["span"] != site["callsite"] or site["span"] != c.block.get("bare_receiver")
            or not path_to(b, i, n) or b.users[q["store"]["local"]] != [arg]):
        return
    end = only(k for k in b.kind["LoanEnd"] if b.events[k]["at"] == result["at"]
               and b.events[k]["successor"] == result["successor"] and edge_matches(b, i, k))
    if (end is None or not continuous(b, i, end) or b.site(end) != c.site or b.events[end]["imaginary"]
            or any(written_row(b, j) != site["line"] or b.rows[j]["lane"] != "normal"
                   for j in (i, w, arg, n, end))):
        return
    return c, i, w, arg, end


def expression(b, c, owner, key):
    """HIR assigns an async fn's source call to the written wrapper."""
    site = c.block["arguments"][0]
    app = only(t for t in b.d.hir["application"] if t[4] == owner and t[:2] == tuple(c.site["span"]))
    if (not app or app[-2:] != (1, "method") or app[2] != app[3] or app[2] != site["line"]
            or b.d.source[app[6]:app[7]] != b"len" or not app[0] == site["span"][0] < site["span"][1] < app[6]
            or b.d.source[site["span"][1]:app[6]] != b"." or b.d.source[app[7]:app[1]] != b"()"):
        return
    first = only(t for t in b.d.hir["argument"] if t[4:7] == (owner, app[5], 0))
    use = only(t for t in b.d.hir["use"] if t[4] == owner and t[:2] == tuple(site["span"]))
    if first and use and first[:4] == use[:4] and use[5:7] == (key.start, key.stop) and use[-1] == key.name:
        return app


def test(b, i, app, mark):
    """True successor of &str == literal, reaching this explicit return."""
    case = only(outcomes(b, b.events[i]["at"][0]))
    leg = b.d.leg(mark)
    if (not case or case[:2] != ("bool", True) or case[3] != b.events[i]["at"][0]
            or not selection(b, case) or not (d := decision(b, *case[2:4])) or d[0] != case
            or not leg or leg[-1] != "if" or "/" in mark.lane or not mark.lane.endswith(".0")
            or b.d.stroke_lanes.get(mark.id) != mark.lane or leg[4:8] not in b.d.hir["if"]
            or not only(t for t in b.d.hir["leg"] if t[4] == b.owner and t[6] == 0
                        and t[:4] + t[7:] == leg and str(t[5]) + ".0" == mark.lane)):
        return
    ret = only(t for t in b.d.hir["return"] if leg[0] < t[0] < app[0] < t[1] == app[1] < leg[1])
    k = d[1][-1]
    c = call(b, k)
    if (not ret or b.d.source[ret[0]:app[0]].strip() != b"return" or not c or c.result != k
            or c.block["callee"] != "std::cmp::PartialEq::eq" or c.block.get("call_source") != "OverloadedOperator"
            or not c.block["method"] or not c.block["checked"] or set(c.args) != {1, 2}
            or c.site["span"] != list(leg[8:10]) or c.site["macros"] or c.site["callsite"] != c.site["span"]
            or b.events[k]["type"] != "bool" or b.events[k]["successor"] != [case[2], 0]
            or b.events[k]["place"] != b.blocks[case[2]]["tested"]):
        return
    op = only(h for h in b.d.hir["operation"] if h[4] == b.owner and h[:2] == leg[8:10] and h[-1] == "binary")
    if (not op or op[0] != op[6] or op[1] != op[11] or b.d.source[op[7]:op[10]].strip() != b"=="
            or not only(h for h in b.d.hir["literal"] if h[4] == b.owner and h[:2] == op[10:12])):
        return
    via = list(d[1])
    for pos, span in enumerate((op[6:8], op[10:12]), 1):
        arg = c.args[pos]
        moved = b.events[arg]
        w = b.definition(arg)
        if (moved["k"] != "Move" or not moved["copy_type"] or not moved["move_out"]
                or erased(moved["type"]) != "&&str" or w is None or (u := issued(b, w)) is None
                or reference(b, u) != w or b.events[u]["kind"] != "Shared" or not same_loan(b, b.events[u])
                or b.site(u) != c.block["arguments"][pos - 1] or b.site(u)["span"] != list(span)
                or b.events[u]["store"] != moved["place"] or moved["type"] != b.events[w]["type"]):
            return
        via.extend([u, w, arg])
        p = b.events[u]["place"]
        l = p["local"]
        if pos == 1:
            if (p["projection"] or b.v[l]["ty"] != "&str" or not b.v[l]["arg"]
                    or not resolved_use(b, l, list(span), True)):
                return
        else:
            z = only(b.defs[l])
            if (z is None or p["projection"] != ["deref"] or not b.scratch(l) or not b.reaches(z, u)
                    or b.events[z]["op"] != "Use" or not b.events[z]["constant"]
                    or erased(b.events[z]["type"]) != "&&str" or b.site(z) != b.site(u)):
                return
            via.append(z)
    return "In the if " + b.d.source[op[0]:op[1]].decode() + " branch, ", via


def branch(b, c, i, w, _arg, _end, dot):
    q = b.events[i]
    key = dot.binding
    l = q["place"]["local"]
    if (b.raw["kind"] != "Fn" or q["place"]["projection"] != ["deref"] or q["loan"] is not None
            or not binding(b, key, l) or not b.v[l]["user"] or b.v[l]["arg"] or b.v[l]["ty"] != "&str"
            or erased(b.events[w]["type"]) != "&str" or not c.written or c.target() != "len"
            or expression(b, c, b.owner, key) != c.written or not resolved_use(b, l, b.site(i)["span"], True)
            or not {(key.start, key.stop), tuple(b.site(i)["span"])} <= b.d.tokens[dot.handle]):
        return
    last = only(b.peers(q["at"], "ReferenceLastUse", dict(local=l, projection=[])))
    prior = only(b.defs[l])
    if (last is None or b.events[last]["also_defines"] or b.site(last) != b.site(i)
            or operand(b, last) != [i, w] or prior is None or not b.reaches(prior, i)):
        return
    value = b.events[prior]
    span = tuple(b.site(prior)["span"])
    if (value["op"] != "Use" or not value["constant"] or erased(value["type"]) != "&str"
            or not only(t for t in b.d.hir["initializer"] if t[4] == b.owner and t[:2] == span
                        and t[10:12] == (key.start, key.stop))
            or not only(t for t in b.d.hir["literal"] if t[4] == b.owner and t[:2] == span)
            or not (proof := test(b, i, c.written, dot))):
        return
    head, via = proof
    name = key.name
    words = [[f"len reborrows *{name} immutably.", f"this is the last direct use of the reference in {name}."],
             [f"immutable reborrow of *{name} for len.", f"last direct use of {name}."]]
    return [i, last], [prior, *via], head, words, "last use and shared receiver on a tested return"


def wrapper(b, key, frame):
    """Tie the coroutine and its sole frame field to the async fn."""
    name = b.raw["name"].removesuffix("::{closure#0}")
    plain = name.rsplit("::", 1)[-1]
    if (b.raw["kind"] != "Closure" or name == b.raw["name"]
            or frame["ty"] != "{async fn body of " + plain + "()}"
            or frame.get("frame") != dict(body=b.body, fields=1, resources=[0])
            or not frame["arg"] or frame["source"] != b.raw["source"]
            or not b.v[2].get("resume") or b.v[2]["ty"] != "std::future::ResumeTy"):
        return
    parent = only(raw for raw in b.d.bodies.values() if raw["name"] == name and raw["kind"] == "Fn")
    if not parent:
        return
    a = Body(b.d, parent, b.target)
    pos = key.start, key.stop
    span = tuple(b.raw["source"]["span"])
    if (a.root(1) != key.name or not a.v[1]["arg"] or a.v[1]["ty"] != STRING
            or a.v[0]["ty"] != "impl std::future::Future<Output = usize>"
            or a.v[0]["source"]["lowering"] != ["Desugaring(Async)"]
            or not only(t for t in b.d.hir["parameter"] if t[:2] == pos and t[4:] == (a.body, 0))
            or not only(t for t in b.d.hir["definition"] if t[:2] == pos and t[4] == a.body and t[-1] == key.name)
            or not only(t for t in b.d.hir["binding"] if t[:2] == pos and t[4:] == (key.name, "value"))
            or any(not only(t for t in b.d.hir["body"] if t[:2] == span and t[4] == owner)
                   for owner in (b.body, a.body))):
        return
    creation = only(a.defs[0])
    if creation is None or a.site(creation) != b.raw["source"]:
        return
    build = a.events[creation]
    move = only(a.peers(build["at"], "Move"))
    if (build["op"] != "Aggregate" or build["place"]["projection"] or build["type"] != a.v[0]["ty"]
            or move is None or not noncopy(a.events[move]) or a.events[move]["op"] != "Aggregate"
            or a.events[move]["ordinal"] != 0 or a.events[move]["type"] != STRING
            or a.events[move]["place"] != dict(local=1, projection=[]) or a.events[move]["fields"]):
        return
    outside = b.d.by_definition.get((a.body, *pos))
    if (not outside or outside.body != a.body or outside.local != 1 or outside.name != key.name
            or not only(h for h, declarations in b.d.declared.items()
                        if key in declarations and outside in declarations and pos in b.d.tokens.get(h, ()))):
        return
    return a, plain


def polling(b, c, i, w, _arg, end, dot):
    q = b.events[i]
    key = dot.binding
    l = q["place"]["local"]
    v = b.v[l]
    if (not key or (key.body, key.local, key.name) != (b.body, l, b.root(l)) or l <= 2
            or q["place"]["projection"] or q["loan"] is None or v["ty"] != STRING
            or not v["user"] or v["arg"] or v["copy_type"] or not v["needs_drop"]
            or erased(b.events[w]["type"]) != "&" + STRING or c.written or dot.lane
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key
            or b.d.declared.get(dot.handle) != [key] or outcomes(b, q["at"][0])
            or not (origin := wrapper(b, key, b.v[1]))):
        return
    a, name = origin
    app = expression(b, c, a.body, key)
    init = only(b.defs[l])
    if (not app or not only(t for t in b.d.hir["tail"] if t == app[:4])
            or init is None or not b.reaches(init, i) or not path_to(b, init, i)
            or (take := using(b, init)) is None):
        return
    value, field = b.events[init], b.events[take]
    site = b.site(init)
    if (value["place"] != q["place"] or not noncopy(field) or value["type"] != field["type"]
            or field["type"] != STRING or field["fields"] != [None]
            or field["place"] != dict(local=1, projection=[dict(field=0)])
            or site != v.get("introducer") or site != a.v[1]["source"] or site != b.site(take)
            or site["lowering"] != ["Desugaring(Async)"] or site["macros"]
            or site["span"] != site["callsite"] or site["span"] != [key.start, key.stop]):
        return
    for local, place in ((b.v[1], field["place"]), (v, q["place"])):
        debug = only(local.get("names", ()))
        if (not debug or debug["name"] != key.name or debug["place"] != place
                or debug["source"]["span"] != site["span"]):
            return
    head = f"While polling {name}’s future, "
    words = [[f"len borrows {key.name} immutably.", f"the immutable borrow of {key.name} ends when len returns."],
             [f"immutable borrow of {key.name} for len.", f"the immutable borrow of {key.name} ends on return from len."]]
    return [i, end], [init, take], head, words, "shared receiver and normal return in the polled future"


def captions(b, c, i):
    l = b.events[i]["place"]["local"]
    line = written_row(b, i)
    if b.source(i) != b.root(l):
        return
    views = []
    for role in ("dot", "call"):
        t = only(t for t in b.participants[l] if t.m.role == role and t.m.line == line)
        if not t:
            return
        m = t.m
        if (not m.hit or m.line != m.end or m.endpoints != (m.handle, None) or not b.d.on_branch(m)
                or not m.binding or m.binding != b.d.chosen.get(m.handle) or m.binding.local != l
                or m.binding.body != b.body or m.symbols[1] or b.d.stroke_lanes.get(m.id, m.lane) != m.lane
                or column(b, l, m) != b.root(l) or not on_site(b, i, m) or not on_site(b, c.result, m)):
            return
        views.append(t)
    t, u = views
    if (u.words == t.words and u.m.symbols == t.m.symbols and u.m.endpoints == t.m.endpoints
            and not u.m.lane and u.m.binding == t.m.binding):
        return t, u


def run(b):
    for n in b.kind["CallResult"]:
        f = b.events[n]["callee"]
        if f not in (STR, STRING+"::len") or not (data := invoke(b, n)):
            continue
        c, i, w, arg, end = data
        if not (views := captions(b, c, i)):
            continue
        dot, cue = views
        proof = (branch if f == STR else polling)(b, *data, dot.m)
        if not proof:
            continue
        ids, extra, head, words, why = proof
        # The call and dot share a joined hover. A change to the
        # call alone can leave the dot's prefix intact and append
        # another version of the loan. Require the entire sequence.
        name = dot.m.binding.name
        expected = [[(head, word) for word in pair] for pair in words]
        if f == STR:
            term = f"The immutable reborrow through {name} ends"
            expected[0].extend([("", term + " when len returns."), ("", f"{name} goes out of scope.")])
            expected[1].extend([("", term + " on return from len."), ("", f"{name} leaves scope.")])
        else:
            expected[0].append((head, f"Rust drops {name} here."))
            expected[1].append((head, f"{name} dropped."))
        if dot.words != expected:
            continue
        active = [j for j in ids if not b.reasons[j] and not b.rows[j]["rule"]]
        if active:
            # The return-path dot is on the branch stroke. The call
            # glyph mirrors the two sentences without a branch stroke.
            via = [j for j in dict.fromkeys([i, w, arg, n, end, *extra, *ids]) if j not in active]
            b.record(active, [(dot.target, [0, 2], [0, 2])], why, via=via)
