"""A closure lends a captured value to a second, named closure.

The LoanEnd here is in the creator, after invoking that second closure.
Its body can have a separate loan for a method on the same source row.
"""
from typing import NamedTuple

from rv3_arguments import sole
from rv3_borrows import edge_matches, erased
from rv3_boundaries import edges
from rv3_captures import closure_at, inside
from rv3_contact import resolved_use
from rv3_inventory import region_points
from rv3_link_call_ends import continuous
from rv3_link_capture_methods import placed
from rv3_link_captured import construction
from rv3_link_issuance import reference
from rv3_link_o_captureloans import invoke
from rv3_link_o_innerloans import inner_ref, slot
from rv3_link_patterns import path_to
from rv3_observe import LEND, READS, only, quote
from rv3_paths import outcomes
from rv3_receipts import inputs


class Environment(NamedTuple):
    field: object
    inner: int
    name: str
    use: tuple
    store: int
    move: int
    constructor: int


def environment(b, built, i):
    q = b.events[i]
    info = slot(b, built, i)
    if (not info or info[1] or q["loan"] is not None or q["kind"] != "Shared"
            or not b.v[1]["immutable_ref"] or outcomes(b, q["at"][0])):
        return
    f, _ = info
    key = f.binding
    w = inner_ref(b, i, f)
    if w is None or b.events[w]["auto_ref"] or not b.scratch(q["store"]["local"]):
        return
    m = sole(b, w, {"Move"})
    if m is None:
        return
    move = b.events[m]
    a = only(b.peers(move["at"], "Assignment"))
    if a is None or move["op"] != "Aggregate" or move["ordinal"] != 0:
        return
    create = b.events[a]
    child = closure_at(create)
    d = b.d
    if (child not in d.bodies or child in (b.body, b.owner) or create["op"] != "Aggregate"
            or create["aggregate"]["arity"] != 1 or inputs(b, a) != {0: m}
            or not move["move_out"] or not move["copy_type"] or move["place"] != q["store"]
            or move["fields"] or move["type"] != b.events[w]["type"] or b.definition(m) != w
            or not path_to(b, w, m) or not b.site(i) == b.site(a) == b.site(m)
            or create["place"]["projection"] or create["successor"]
            or only(owner for owner, body in d.bodies.items()
                    for e in body["events"] if closure_at(e) == child) != b.body):
        return
    l = create["place"]["local"]
    v = b.v[l]
    name = b.root(l)
    if (not name or not v["user"] or v["arg"] or only(b.defs[l]) != a or v["ty"] != erased(create["type"])
            or not v["ty"].startswith("{closure@") or v["source"]["macros"] or v["source"] != v.get("pattern")):
        return
    h = d.hir
    x, y = b.site(a)["span"]
    decl = only(r for r in h["initializer"] if r[4] == b.owner and r[:2] == (x, y)
                and r[6:] in h["let"] and list(r[10:12]) == v["source"]["span"])
    form = only(r for r in h["closure"] if r[:2] == (x, y))
    body = only(r for r in h["body"] if r[4] == child)
    parent = only(r for r in h["body"] if r[4] == b.body)
    raw = d.bodies[child]
    if (not form or not decl or not body or not parent or raw["kind"] != "Closure"
            or b.site(a)["macros"] or b.site(a)["callsite"] != [x, y]
            or raw["source"]["macros"] or raw["source"]["span"] != raw["source"]["callsite"]
            or not parent[0] < decl[6] < decl[10] < decl[11] < x == raw["source"]["span"][0]
            < raw["source"]["span"][1] <= body[0] < body[1] == y <= decl[7] < parent[1]
            or form[2] != form[3] or form[2] != b.site(a)["line"]
            or not only(r for r in h["definition"] if r[4] == b.owner and r[:2] == decl[10:12]
                        and r[-1] == name)):
        return
    if len(raw["vars"]) < 2:
        return
    recv = raw["vars"][1]
    debug = only(recv.get("names", ()))
    use = only(r for r in h["use"] if r[4] == b.owner and body[0] <= r[0] < r[1] <= body[1])
    if (not recv["arg"] or not recv["immutable_ref"] or recv["ty"] != "&" + v["ty"]
            or [k for k, u in enumerate(raw["vars"]) if u["arg"]] != [1]
            or not debug or debug["place"] != dict(local=1, projection=["deref", {"field": 0}, "deref"])
            or debug["name"] != key.name or debug["source"]["span"] != [key.start, key.stop]
            or debug["source"]["callsite"] != debug["source"]["span"] or debug["source"]["macros"]
            or not use or use[5:7] != (key.start, key.stop) or use[-1] != key.name
            or not resolved_use(f.parent, key.local, list(use[:2]), True)):
        return
    return Environment(f, child, name, use, w, m, a)


def invocation(b, i, env):
    ctor = env.constructor
    place = b.events[ctor]["place"]
    j = only(u for u in b.users[place["local"]] if b.events[u]["k"] in LEND | READS)
    if j is None or b.events[j]["k"] != "Borrow" or b.events[j]["kind"] != "Shared" or b.events[j]["place"] != place:
        return
    l = place["local"]
    s = reference(b, j)
    if (s is None or not resolved_use(b, l, b.site(j)["span"], False)
            or not b.reaches(ctor, j) or b.source(j) != env.name or not (abi := invoke(b, j, s))):
        return
    c, operands = abi
    result = b.events[c.result]
    if (not c.block["checked"] or c.block["targets"] != c.block["checked_targets"]
            or not path_to(b, ctor, c.result) or not result["successor"]
            or edges(b, result["at"]) != [tuple(result["successor"])]
            or set(c.args) != {1, 2} or c.written[-2] != 0
            or b.d.bodies[env.inner]["vars"][0]["ty"] != erased(result["type"])):
        return
    param = c.args[2]
    arg = b.events[param]
    args = b.definition(param)
    if (args is None or arg["op"] != "Call" or arg["k"] != "Move" or arg["type"] != "()"
            or arg["ordinal"] != 2 or not arg["move_out"] or sole(b, args) != param
            or b.events[args]["aggregate"] != dict(kind="tuple", arity=0, constants=[])):
        return
    n = only(k for k in b.kind["LoanEnd"] if edge_matches(b, i, k) and b.events[k]["at"] == result["at"]
             and b.events[k]["successor"] == result["successor"])
    q = b.events[i]
    live = set(region_points(b.raw["inferred"].get(str(q["region"]), "")))
    if (n is not None and continuous(b, i, n) and tuple(result["successor"]) not in live
            and all(tuple(b.events[k]["at"]) in live for k in (i, env.move, j, n))):
        return n, [j, s, *operands, args, param]


def titles(b, env, ids, ex, br, opening=False):
    f, key = env.field, env.field.binding
    for t in f.parent.participants[key.local]:
        m = t.m
        if (not m.hit or not placed(b, t, f, ids) or m.lane or b.d.stroke_lanes.get(m.id)
                or not b.d.on_branch(m) or m.column != key.name or b.d.columns.get(m.handle) != key.name
                or (key.start, key.stop) not in b.d.tokens[m.handle] or env.use[:2] not in b.d.tokens[m.handle]):
            continue
        hit = t.match(quote(ex), quote(br), context=inside)
        if hit and all((not opening or k == 0) and seq.count(seq[k]) == 1
                       for seq, (k, _) in zip(t.words, hit[1:], strict=True)):
            yield hit


def start(b, i, env):
    f = env.field
    who = "the captured " + f.binding.name
    name = "the closure in " + env.name
    return only(titles(b, env, [i, env.store, env.move, env.constructor],
                       f"creating {name} borrows {who} for its environment (immutable borrow).",
                       f"{who} captured by immutable reference for {name} (Fn).", True))


def run(b):
    if b.raw["kind"] != "Closure" or not (built := construction(b)):
        return
    for i in b.kind["Borrow"]:
        env = environment(b, built, i)
        if not env or not (invoked := invocation(b, i, env)) or not (hit := start(b, i, env)):
            continue
        n, ops = invoked
        via = [env.store, env.move, env.constructor, *ops]
        key = env.field.binding
        if not b.rows[i]["rule"] and not b.reasons[i]:
            b.record([i], [hit], "nested closure receives a borrow of the captured value", capture=key, via=via)
        if b.rows[n]["rule"] or b.reasons[n]:
            continue
        stem = f"the immutable borrow of the captured {key.name} ends"
        last = only(titles(b, env, [n], f"{stem} when {env.name} returns.", f"{stem} on return from {env.name}."))
        if last and hit[0] != last[0] and b.by_target[hit[0]].m.handle == b.by_target[last[0]].m.handle:
            b.record([n], [hit, last], "nested environment loan ends on the closure call's normal return",
                     capture=key, via=[i, *via])
