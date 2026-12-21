"""Method reborrows in a closure built and called inside another closure.

The first sentence on the dot is the enclosing body's capture. Prove
that transport separately. Follow the *inner* reference through any
String-to-str adjustment to its own normal return, then read only the
two explicitly qualified inner sentences.
"""
from rv3_borrows import edge_matches, erased
from rv3_boundaries import edges
from rv3_calls import call
from rv3_captures import closure_at
from rv3_link_call_ends import continuous, move
from rv3_link_captured import construction
from rv3_link_issuance import reference
from rv3_link_o_captureremnants import creator, exact
from rv3_link_o_innerloans import inner_ref
from rv3_link_o_nestedloans import environment, invocation, start
from rv3_observe import Body, only
from rv3_paths import outcomes

STRING = "std::string::String"


def transport(b):
    parent = only(k for k, raw in b.d.bodies.items() for e in raw["events"] if closure_at(e) == b.body)
    if parent in (None, b.body, b.owner) or b.d.bodies[parent]["kind"] != "Closure":
        return
    a = Body(b.d, b.d.bodies[parent], b.target)
    built = construction(a)
    if not built or not creator(a, built):
        return
    for j in a.kind["Borrow"]:
        env = environment(a, built, j)
        if (not env or env.inner != b.body or env.field.ty != STRING
                or erased(a.events[env.move]["type"]) != "&" + STRING
                or b.v[1]["source"] != a.site(env.constructor)
                or not invocation(a, j, env)):
            continue
        hit = start(a, j, env)
        if hit and hit[1:] == ([0, 1], [0, 1]):
            yield parent, env, hit[0]


def single(b, i, w):
    m = move(b, w, "Call")
    c = call(b, m) if m is not None else None
    if (not c or not c.written or c.written[-2:] != (1, "method") or not c.block["method"]
            or c.args != {1: m} or c.block["arguments"] != [b.site(i)] or not c.argument(0)
            or list(c.argument(0)[:2]) != b.site(i)["span"] or c.site["macros"]
            or c.site["lowering"] or c.site["span"] != c.site["callsite"]
            or c.block["cleanup"] or not c.block["real"] or not c.block["checked"]
            or c.block["checked_targets"] != c.block["targets"] or outcomes(b, c.block["end"][0])):
        return
    e = b.events[c.result]
    if (e["callee"] == c.block["callee"] and e["arity"] == 1 and e["at"] == c.block["end"]
            and e["successor"] and edges(b, e["at"]) == [tuple(e["successor"])]):
        return c


def finish(b, i, c):
    ret = b.events[c.result]
    n = only(j for j in b.kind["LoanEnd"] if edge_matches(b, i, j))
    if n is None or not continuous(b, i, n):
        return
    e, q = b.events[n], b.events[i]
    if (e["loan"] is None and not e["imaginary"] and e["at"] == ret["at"]
            and e["successor"] == ret["successor"]
            and e["place"] == q["place"] and e["issue"] == q["at"] and e["region"] == q["region"]):
        return n


def adjusted(b, i, c):
    """Require a unique Deref result feeding the written method."""
    e = b.events[c.result]
    p = e["place"]
    l = p["local"]
    if (p["projection"] or not b.scratch(l) or only(b.defs[l]) != c.result
            or c.block["call_source"] != "OverloadedOperator" or e["callee"] != "std::ops::Deref::deref"
            or erased(e["type"]) != "&str" or b.v[l]["ty"] != "&str" or not b.v[l]["immutable_ref"]):
        return
    j = only(u for u in b.users[l] if b.events[u]["k"] == "Borrow")
    if j is None:
        return
    q = b.events[j]
    w = reference(b, j)
    if (q["place"] != dict(local=l, projection=["deref"]) or q["kind"] != "Shared"
            or q["at"] != e["successor"] or b.site(j) != b.site(i) or not b.reaches(c.result, j)
            or w is None or not b.events[w]["auto_ref"] or erased(b.events[w]["type"]) != "&str"
            or not (end := single(b, j, w)) or end.written != c.written or c.site != end.site
            or end.block["callee"] != "std::str::<impl str>::to_uppercase"):
        return
    n = finish(b, j, end)
    if n is not None:
        return end, [j, w, end.args[1], n]


def method(b, i, env):
    q, site = b.events[i], b.site(i)
    f = env.field
    if (q["kind"] != "Shared" or q["loan"] is not None or q["fields"] != [None]
            or q["place"] != only(b.v[1]["names"])["place"] or site["macros"] or site["lowering"]
            or site["span"] != site["callsite"] or site["span"] != list(env.use[:2])
            or b.source(i) != f.binding.name or outcomes(b, q["at"][0])):
        return
    w = inner_ref(b, i, f)
    if w is None or reference(b, i) != w or not (c := single(b, i, w)):
        return
    via = [w, c.args[1], c.result]
    if b.events[w]["auto_ref"]:
        if c.block["callee"] != STRING + "::len":
            return
        ty = "usize"
    else:
        change = adjusted(b, i, c)
        if not change:
            return
        c, more = change
        via.extend([*more, c.result])
        ty = STRING
    n = finish(b, i, c)
    if (n is not None and c.target() == c.function and c.block["call_source"] == "Normal"
            and b.events[c.result]["place"] == dict(local=0, projection=[])
            and b.events[c.result]["type"] == b.v[0]["ty"] == ty):
        return n, c.function, via


def run(b):
    if b.raw["kind"] != "Closure" or not b.v[1]["immutable_ref"] or not b.kind["Borrow"]:
        return
    context = only(transport(b))
    if not context:
        return
    parent, env, target = context
    f, t = env.field, b.by_target.get(target)
    if not t:
        return
    for i in b.kind["Borrow"]:
        info = method(b, i, env)
        if not info:
            continue
        n, fn, via = info
        if (any(b.rows[j]["rule"] or b.reasons[j] for j in (i, n))
                or not exact(b, f, t, [i, n, *via], f.binding.name)):
            continue
        actor = "the captured " + f.binding.name
        stem = "the immutable borrow of " + actor + " ends"
        cue = "Inside the inner closure, "
        ex = [(cue, f"{fn} borrows {actor} immutably."), (cue, f"{stem} when {fn} returns.")]
        br = [(cue, f"immutable borrow of {actor} for {fn}."), (cue, f"{stem} on return from {fn}.")]
        if [part[1:] for part in t.words] == [ex, br]:
            b.record([i, n], [(target, [1, 2], [1, 2])], "inner method reborrows the forwarded capture",
                     capture=f.binding, nested_parent=parent, via=via)
