"""A while-let exit reported at the closing brace.

Trace the Option from its method call to the discriminant, the exact
None edge and the actual Some binding. A loan can survive every lap
and leave through the very same switch on a later iteration.
"""
from rv3_arguments import sole
from rv3_borrows import erased, issued, issue_store
from rv3_boundaries import edges
from rv3_calls import call
from rv3_contact import access_name, resolved_use
from rv3_inventory import region_points
from rv3_link_branch_ends import decision, names, unique
from rv3_link_call_ends import continuous
from rv3_link_deref import consumer
from rv3_link_o_boxonly import contrary
from rv3_link_o_dereferencing import receiver, syntax
from rv3_link_o_latches import selection
from rv3_link_o_projections import binding
from rv3_link_patterns import path_to
from rv3_link_phases import reservation
from rv3_observe import only, quote
from rv3_paths import cycle
from rv3_transfers import payload, using


def dispatch(b, n):
    end = b.events[n]
    k = end["at"][0]
    to, at = end["successor"]
    block = b.blocks[k]
    if (at or block["end"] != end["at"] or not block["real"] or block["cleanup"]
            or block.get("otherwise") != to or len(block.get("switch", ())) != 1
            or block["switch"][0][0] != "1" or not cycle(b, k)):
        return
    no = decision(b, k, to)
    yes = decision(b, k, block["switch"][0][1])
    if (not no or not yes or no[0][:2] != ("variant", "None") or yes[0][:2] != ("variant", "Some")
            or not selection(b, no[0]) or not selection(b, yes[0]) or no[1] != yes[1]):
        return
    switch, disc = no[1]
    d = b.events[disc]
    place = d["input"]
    step = only(b.defs[place["local"]])
    if (step is None or place["projection"] or not b.scratch(place["local"])
            or not b.reaches(step, disc) or b.events[step]["place"] != place
            or b.events[step]["k"] != "CallResult" or b.events[step]["successor"] != [k, 0]
            or b.site(disc) != b.site(step) or b.site(n) != b.site(switch)
            or [(v["name"], v["index"], v["tag"], v["arity"]) for v in d["variants"]]
               != [("None", 0, "0", 0), ("Some", 1, "1", 1)]):
        return
    c = call(b, step)
    if not c or c.result != step or set(c.args) != {1} or not c.written or c.written[-1] != "method":
        return
    store = b.definition(c.args[1])
    if store is None:
        return
    x = only(j for j in b.peers(b.events[store]["at"], "Reservation")
             if b.events[j]["store"] == b.events[store]["place"])
    ph = reservation(b, x) if x is not None else None
    if (ph and ph.store == store and ph.move == c.args[1] and ph.invoke.result == step
            and c.block["arguments"][0] == b.site(x) and b.site(ph.move) == c.site
            and not b.events[ph.move]["fields"] and not b.events[store]["fields"]
            and not b.events[x]["fields"] and b.source(x) == b.root(b.events[x]["place"]["local"])
            and resolved_use(b, b.events[x]["place"]["local"], b.site(x)["span"], True)):
        return ph, yes[0], switch, disc


def loop_for(b, switch, disc):
    p, s = b.site(switch), b.site(disc)
    if any(a["macros"] or a["lowering"] or a["span"] != a["callsite"] for a in (p, s)):
        return
    test = only(h for h in b.d.hir["test"] if h[4] == b.owner
                and h[6:8] == tuple(p["span"]) and h[10:12] == tuple(s["span"]))
    if not test:
        return
    leg = only(h for h in b.d.hir["leg"] if h[4] == b.owner and h[11:15] == test[:4] and h[-1] == "if")
    if not leg:
        return
    loop = only(h for h in b.d.hir["cycle"] if h[4] == b.owner and h[:4] == leg[7:11])
    fallback = only(h for h in b.d.hir["leg"] if h[4:6] == leg[4:6] and h[-1] == "else")
    if (loop and fallback and fallback[:4] == loop[:4] and fallback[7:15] == leg[7:15]
            and loop[0] < test[0] < test[1] <= leg[0] < leg[1] == loop[1]
            and b.d.source[loop[0]:test[0]].strip() == b"while"
            and b.d.source[loop[1]-1:loop[1]] == b"}"):
        return loop


def some(b, i, step, case, switch, disc):
    """Follow normal edges through the binding. Ignore the fake fallback."""
    slot = b.events[step]["place"]["local"]
    read = only(j for j in b.users[slot] if payload(b, j))
    if read is None or payload(b, read)[0] != case:
        return
    r = b.events[read]
    put = only(b.peers(r["at"], "Assignment"))
    if (put is None or using(b, put) != read or not b.reaches(step, read)
            or r["place"]["projection"] != [{"downcast": 1}, {"field": 0}]
            or r["k"] not in ("Move", "Copy") or r["op"] != "Use" or r["fields"] != ["0"]
            or r["ordinal"] or bool(r["move_out"]) != (r["k"] == "Move")
            or r["copy_type"] != (r["k"] == "Copy") or b.site(read) != b.site(put)):
        return
    w = b.events[put]
    l = w["place"]["local"]
    ty = erased(r["type"])
    v = b.v[l]
    if (w["place"]["projection"] or not v["user"] or v.get("pattern") != b.site(switch)
            or not b.root(l) or b.source(put) != b.root(l) or v["source"] != b.site(put)
            or not only(h for h in b.d.hir["definition"] if h[4] == b.owner
                        and h[:2] == tuple(b.site(put)["span"]) and h[-1] == b.root(l))
            or not ty == erased(w["type"]) == v["ty"] or not v["ref"] or v["copy_type"] != r["copy_type"]
            or not erased(b.events[step]["type"]) == b.v[slot]["ty"] == f"std::option::Option<{ty}>"
            or not path_to(b, disc, read, case)):
        return
    q = b.events[i]
    points = set(region_points(b.raw["indexed"].get(str(q["region"]), "")))
    stop = {tuple(loc) for loc, loan in b.raw["region_exits"] if loan == q["loan"]}
    now = case[3], 0
    seen = set()
    while now in points and now not in stop and now not in seen and list(now) != q["at"]:
        if now == tuple(r["at"]):
            return ty, [put, read]
        seen.add(now)
        now = only(edges(b, list(now)))


def iterator(b, i, x, ty):
    """Vec's overloaded dereference feeds the one slice iterator advanced here."""
    q = b.events[i]
    l = b.events[x]["place"]["local"]
    created = only(b.defs[l])
    if (created is None or q["place"]["projection"] or b.events[x]["place"]["projection"]
            or b.v[b.events[x]["store"]["local"]]["ty"] != "&mut " + b.v[l]["ty"]
            or not path_to(b, created, x) or not b.v[l]["user"]
            or [j for j in b.users[l] if b.events[j]["k"] != "ScopeEnd"] != [x]):
        return
    store = only(b.peers(q["at"], "Assignment", q["store"]))
    move = sole(b, store, {"Move"}) if store is not None else None
    if move is None or not (op := call(b, move)):
        return
    src = receiver(b, op.result)
    if (not src or src.first != i or syntax(b, src) != "receiver" or not src.target.startswith("[")
            or not src.target.endswith("]") or not (used := consumer(b, src))):
        return
    c, pos, via = used
    fn = "iter_mut" if src.mutable else "iter"
    elem = src.target[1:-1]
    kind = "IterMut" if src.mutable else "Iter"
    if (pos == 1 and c.result == created and c.target() == c.function == fn and c.site == op.site
            and c.block["callee"] == "core::slice::<impl [T]>::" + fn and c.written[-1] == "method"
            and erased(b.events[created]["type"]) == b.v[l]["ty"] == f"std::slice::{kind}<'_, {elem}>"
            and b.v[q["place"]["local"]]["ty"] == f"std::vec::Vec<{elem}>"
            and ty == ("&mut " if src.mutable else "&") + elem):
        return [*src.steps(), *via, created]


def source(b, i, ph, ty):
    x = ph.reserve
    c = ph.invoke
    q = b.events[i]
    l = q["place"]["local"]
    pos = b.site(i)["span"]
    if q["fields"]:
        return
    if c.function == "next" and c.block["callee"] == "std::iter::Iterator::next" and i != x:
        if resolved_use(b, l, pos, True) and (chain := iterator(b, i, x, ty)):
            return chain, tuple(pos)
        return
    r = b.events[x]
    if (r["place"]["projection"] != ["deref"] or c.function not in ("as_mut", "as_deref_mut")
            or c.block["callee"] != "std::option::Option::<T>::" + c.function or not ty.startswith("&mut ")):
        return
    inner = ty.removeprefix("&mut ")
    if c.function == "as_deref_mut":
        inner = "std::boxed::Box<" + inner + ">"
    expected = f"&mut std::option::Option<{inner}>"
    if not b.v[r["place"]["local"]]["ty"] == b.v[r["store"]["local"]]["ty"] == expected:
        return
    if i == x:
        return [], tuple(pos)
    # The same switch can also kill the original loan from which the
    # cursor was initialized. Resolve the name inside the written &mut.
    a = issue_store(b, i)
    if (a is None or issued(b, a) != i or q["place"]["projection"] or b.events[a]["auto_ref"]
            or q["kind"] != "Mut { kind: Default }" or expected != "&mut " + b.v[l]["ty"]
            or q["store"] != dict(local=r["place"]["local"], projection=[])
            or b.site(i)["macros"] or b.site(i)["callsite"] != pos or not path_to(b, a, x)
            or not only(h for h in b.d.hir["address"] if h[4] == b.owner and list(h[:2]) == pos)):
        return
    u = only(h for h in b.d.hir["use"] if h[4] == b.owner and pos[0] < h[0] < h[1] == pos[1])
    if u and resolved_use(b, l, list(u[:2]), True) and b.d.source[pos[0]:u[0]].strip() == b"&mut":
        return [i, a], u[:2]


def caption(b, i, loop, t, cursor, token):
    q = b.events[i]
    l = q["place"]["local"]
    m = t.m
    if (m.role != "dot" or not m.line == m.end == loop[3] or m.lane or b.d.stroke_lanes.get(m.id)
            or not b.d.on_branch(m) or m.endpoints != (m.handle, None) or not binding(b, m.binding, l)
            or b.binding(m, m.handle) != m.binding or token not in b.d.tokens.get(m.handle, ())
            or m.symbols[1] or m.symbols[0].partition("@")[0] != m.column
            or not (label := access_name(b, i, m)) or m.column != label.lstrip("*")):
        return
    form = "immutable" if q["kind"] == "Shared" else "mutable"
    stem = f"the {form} borrow of {label} ends"
    if cursor:
        head = "After the loop ends on None, "
        hit = t.match(quote(stem + " here."), quote(stem + "."))
    else:
        head = ""
        text = quote("T" + stem[1:] + " for None and continues for Some.")
        hit = t.match(text, text)
    if hit and unique(t, hit) and t.words[0][hit[1][0]][0] == head:
        return hit


def run(b):
    starts = {b.events[i]["loan"]: i for i in b.kind["Reservation"] + b.kind["Borrow"]}
    for n in b.kind["LoanEnd"]:
        e = b.events[n]
        if b.rows[n]["rule"] or b.reasons[n] or e["loan"] is None:
            continue
        i = starts.get(e["loan"])
        if (i is None or not (proof := dispatch(b, n)) or "" not in names(b, i, n)
                or not continuous(b, i, n) or contrary(b, n)):
            continue
        ph, case, switch, disc = proof
        loop = loop_for(b, switch, disc)
        if not loop or not (value := some(b, i, ph.invoke.result, case, switch, disc)):
            continue
        ty, steps = value
        if not (identified := source(b, i, ph, ty)):
            continue
        via, token = identified
        hit = only(h for t in b.participants[e["place"]["local"]]
                   if (h := caption(b, i, loop, t, i == ph.reserve, token)))
        if hit:
            b.record([n], [hit], "while-let loan ends on None and reaches the binding on Some",
                     via=[*via, *ph.cuts(), ph.invoke.result, switch, disc, *steps],
                     rows={loop[3]: "closing brace of the tested while-let loop"})
