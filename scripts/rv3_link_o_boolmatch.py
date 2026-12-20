"""Read a Boolean match on the value in a binding.

The switch's source span includes the match keyword. Resolve its HIR
use to the actual MIR operand and require the selected outcome on every
route to the operation. This includes code after a diverging arm.
"""
from rv3_arguments import sole
from rv3_borrows import formatting_macro, issued, issue_store, loan_key, mut_required
from rv3_boundaries import edges
from rv3_calls import call
from rv3_contact import column, on_site, ref_kind, resolved_use
from rv3_departures import routes
from rv3_destruction import verify_retained
from rv3_inventory import region_points
from rv3_lending import end_phrases
from rv3_link_branch_ends import decision, names
from rv3_link_call_ends import continuous, formatting_input
from rv3_link_exits import endpoint
from rv3_link_issuance import reference, subject
from rv3_link_o_bindings import identify
from rv3_link_o_boxonly import contrary
from rv3_link_o_lastuse import operand
from rv3_link_o_normal import retained
from rv3_link_o_projections import binding
from rv3_link_o_replaced import writer
from rv3_link_payloads import agreement
from rv3_observe import LEND, READS, only, quote
from rv3_paths import direct_outcome, outcomes, written_row


def choice(b, n):
    """One real dispatch and a use of this very Boolean, including shadowing."""
    e = b.events[n]
    case = only(outcomes(b, e["at"][0]))
    if not case or case[0] != "bool":
        return
    _, value, k, to, _ = case
    bb = b.blocks[k]
    j = only(b.peers(bb["end"], READS))
    if (j is None or not bb["checked"] or bb["cleanup"] or not bb["real"]
            or bb["targets"] != bb["checked_targets"] or len(edges(b, bb["end"])) != 2
            or direct_outcome(b, k, to) != case):
        return
    op = b.events[j]
    p = op["place"]
    l = p["local"]
    site = b.site(j)
    if (op["type"] != "bool" or op["op"] != "SwitchInt" or op["ordinal"] != 0
            or p["projection"] or p != bb["tested"] or not op["copy_type"] or op["k"] != "Copy"
            or b.v[l]["ty"] != "bool" or b.v[l]["guard_ref"] or not b.root(l)
            or site["macros"] or site["lowering"] or site["span"] != site["callsite"]):
        return
    a, z = site["span"]
    use = only(u for u in b.d.hir["use"] if u[4] == b.owner and a < u[0] < u[1] == z)
    if not use:
        return
    key = b.d.by_definition.get((b.body, *use[5:7]))
    if (not binding(b, key, l) or use[-1] != key.name or b.d.source[use[0]:z].decode() != key.name
            or sum(b.root(r) == key.name for r in range(len(b.v))) != 1):
        return
    via = [j]
    if b.v[l]["arg"]:
        if b.defs[l]:
            return
    else:
        defined = decision(b, k, to)
        if not defined or defined[0] != case or defined[1][0] != j:
            return
        w = defined[1][1]
        if b.events[w]["place"] != p or b.events[w]["op"] != "Operator":
            return
        via.append(w)
    whole = only(span for span in b.d.hir["match"] if span[0] == a and span[1] > z)
    if not whole or contrary(b, n):
        return
    legs = {part: leg for (owner, part), leg in b.d.legs.items()
            if owner == b.owner and leg[-1] == "match" and leg[4:8] == whole}
    if len(legs) != 2 or not all(z < leg[8] < leg[9] <= leg[0] < leg[1] <= whole[1]
                                   and leg[:4] in b.d.hir["arm"] for leg in legs.values()):
        return
    # Compare the actual branch pattern only after recovering the
    # forced edge. The pattern alone cannot supply the condition.
    tags = {b.d.source[leg[8]:leg[9]]: part for part, leg in legs.items()}
    if (set(tags) != {b"false", b"true"}
            or any(u[4] == b.owner and a <= u[0] < u[1] <= whole[1]
                   and u[7:9] in [r[8:10] for r in legs.values()] for u in b.d.hir["guard"])):
        return
    lane = tags[b"true" if value else b"false"]
    x, y = b.site(n)["callsite"]
    if a <= x < y <= whole[1]:
        if not legs[lane][0] <= x < y <= legs[lane][1]:
            return
    elif x < whole[1]:
        return
    return "When " + key.name + (" is true, " if value else " is false, "), lane, via


def marks(b, n, lane):
    e = b.events[n]
    l = e["place"]["local"]
    for t in b.participants[l]:
        m = t.m
        if (m.role != "dot" or m.end != m.line or m.endpoints != (m.handle, None)
                or not on_site(b, n, m) or not b.d.on_branch(m)
                or not (label := column(b, l, m)) or not binding(b, m.binding, l)
                or m.symbols[0].partition("@")[0] != m.column):
            continue
        if m.lane and (m.lane != lane or b.d.stroke_lanes.get(m.id) != lane):
            continue
        if not m.lane and b.d.stroke_lanes.get(m.id):
            continue
        yield t, label


def phrase(t, head, full, short):
    def context(m, words, i, width):
        return words[i][0] == head and not any(s for s, _ in words[i+1:i+width])

    hit = t.match(full, short, context=context)
    if hit and agreement(t, hit) == head:
        return hit


def ends(b, n, head, lane):
    e = b.events[n]
    p = e["place"]
    i = only(j for j in b.kind["Borrow"] if loan_key(b.events[j]) == loan_key(e))
    if (i is None or b.rows[i]["rule"] or e["loan"] is None or p["projection"]
            or not continuous(b, i, n) or edges(b, e["at"]) != [tuple(e["successor"])]
            or any(j != n and b.events[j]["place"] == p and written_row(b, j) == written_row(b, n)
                   for j in b.kind["LoanEnd"])):
        return
    q = b.events[i]
    a = issue_store(b, i)
    k = q["store"]["local"]
    if (a is None or issued(b, a) != i or q["store"]["projection"] or b.site(a) != b.site(i)
            or "activate" in b.raw["loans"][e["loan"]]):
        return
    c = call(b, n)
    via = [i, a]
    if c:
        via.append(c.result)
    if formatting_macro(b, i):
        data = c and formatting_input(b, i, a, c)
        if not data:
            return
        via += data[1]
    elif b.site(i)["macros"]:
        return
    for t, name in marks(b, n, lane):
        key = t.m.binding
        x, y = b.site(i)["span"]
        if not only(h for h in b.d.hir["use"] if h[4] == b.owner and x <= h[0] < h[1] <= y
                    and h[5:7] == (key.start, key.stop) and h[-1] == key.name):
            continue
        for suffix in names(b, i, n):
            if bool(suffix) != bool(b.root(k)):
                continue
            stem = quote("the " + ref_kind(b.v[k]) + " borrow of " + name + suffix + " ends")
            for full, short in end_phrases(b, n):
                hit = phrase(t, head, stem + quote(" " + full + "."), stem + quote(short + "."))
                if hit:
                    yield [n], [hit], "loan end", via


def assigned(b, i, a, head, lane):
    q = b.events[i]
    l, k = q["place"]["local"], q["store"]["local"]
    if (q["kind"] != "Shared" or q["loan"] is None or q["place"]["projection"]
            or q["store"]["projection"] or only(b.defs[k]) != a or not b.v[k]["user"]
            or b.v[k]["ty"] != "&" + b.v[l]["ty"] or b.events[a]["auto_ref"]
            or b.site(i)["macros"] or b.site(i)["span"] != b.site(i)["callsite"]
            or "activate" in b.raw["loans"][q["loan"]] or b.events[a]["successor"] is not None
            or tuple(q["at"]) not in region_points(b.raw["indexed"].get(str(q["region"]), ""))):
        return
    x, y = b.site(i)["span"]
    addr = only(h for h in b.d.hir["address"] if h[4] == b.owner and h[:2] == (x, y))
    use = only(h for h in b.d.hir["use"] if h[4] == b.owner and x < h[0] < h[1] == y)
    if not addr or not use:
        return
    for t in b.overlays[0, l]:
        m = t.m
        if (m.role != "arrow" or not on_site(b, i, m) or m.line != m.end or not b.d.on_branch(m)
                or m.lane or not (name := column(b, l, m, 0)) or not (dst := column(b, k, m, 1))
                or tuple(s.partition("@")[0] for s in m.symbols) != tuple(b.d.columns.get(h) for h in m.endpoints)):
            continue
        src = b.binding(m, m.endpoints[0])
        if (not binding(b, src, l) or use[5:7] != (src.start, src.stop) or use[-1] != src.name):
            continue
        hit = phrase(t, head, quote(dst + " receives an immutable reference to " + name + "."),
                     quote(name + " borrowed for " + dst + " (immutable)."))
        if not hit:
            continue
        for u in b.participants[k]:
            d = u.m
            if (d.role != "dot" or d.handle != m.endpoints[1] or d.line != d.end or not b.d.on_branch(d)
                    or d.endpoints != (d.handle, None) or not on_site(b, i, d) or column(b, k, d) != dst
                    or not binding(b, d.binding, k) or d.lane
                    or b.v[k]["source"]["span"] != [d.binding.start, d.binding.stop]):
                continue
            held = phrase(u, head, quote(dst + " now holds an immutable reference."),
                          quote(dst + " gets an immutable reference."))
            if held:
                yield [i], [hit, held], "binding receives reference", [a]


def starts(b, i, head, lane):
    q = b.events[i]
    p = q["place"]
    k = q["store"]["local"]
    a = issue_store(b, i)
    if (a is None or issued(b, a) != i or only(b.peers(q["at"], LEND)) != i
            or any(j != i and b.events[j]["place"] == p and written_row(b, j) == written_row(b, i)
                   for j in b.kind["Borrow"])):
        return
    if b.root(k):
        yield from assigned(b, i, a, head, lane)
        return
    if reference(b, i) != a:
        return
    kind = ref_kind(b.v[k])
    mac = formatting_macro(b, i)
    for t, label in marks(b, i, lane):
        if mac:
            if p["projection"]:
                continue
            flow = only((c.result, data[1]) for j in b.kind["CallResult"] if (c := call(b, j))
                        and (data := formatting_input(b, i, a, c)))
            key = t.m.binding
            x, y = b.site(i)["span"]
            if not flow or not only(h for h in b.d.hir["use"] if h[4] == b.owner and h[:2] == (x, y)
                                    and h[5:7] == (key.start, key.stop) and h[-1] == key.name):
                continue
            stem = quote(mac[1] + "! borrows " + label + " immutably")
            hit = phrase(t, head, stem + r" for formatting\.", stem + r"\.")
            if hit:
                yield [i], [hit], "formatter borrows", [a, flow[0], *flow[1]]
            continue
        name = subject(b, i, t.m)
        if not name:
            continue
        why = "requires mut on " + label if kind == "mutable" and mut_required(b, t.m, p) else ""
        full = "the " + kind + " borrow of " + name + " starts here" + (" (" + why + ")" if why else "")
        short = name + " borrowed (" + kind + (", " + why if why else "")
        hit = phrase(t, head, quote(full + "."), quote(short + ")."))
        if hit:
            yield [i], [hit], "borrow starts", [a]
            continue
        arg = sole(b, a, {"Move"})
        c = call(b, arg) if arg is not None else None
        if (kind != "immutable" or not c or c.args.get(1) != arg or not b.events[a]["auto_ref"]
                or b.definition(arg) != a or b.events[arg]["op"] != "Call" or not on_site(b, arg, t.m)):
            continue
        for fn in c.names():
            hit = phrase(t, head, quote(fn + " borrows " + name + " immutably."),
                         quote("immutable borrow of " + name + " for " + fn + "."))
            if hit:
                yield [i], [hit], "call borrows", [a, arg, c.result]


def last(b, i, head, lane):
    e = b.events[i]
    p = e["place"]
    l = p["local"]
    via = operand(b, i)
    if (not via or p["projection"] or not b.v[l]["ref"] or e["also_defines"]
            or any(j != i and b.events[j]["place"] == p and written_row(b, j) == written_row(b, i)
                   for j in b.kind["ReferenceLastUse"])):
        return
    if not resolved_use(b, l, b.site(i)["span"], False):
        return
    if b.events[via[0]]["k"] in LEND and reference(b, via[0]) != via[1]:
        return
    for t, name in marks(b, i, lane):
        for slot in ("", "current "):
            full = "this is the last direct use of the " + slot + "reference in " + name + "."
            short = "last direct use of " + ("the current reference in " if slot else "") + name + "."
            hit = phrase(t, head, quote(full), quote(short))
            if hit:
                yield [i], [hit], "last reference use", via


def close(b, n, head, lane):
    e = b.events[n]
    p = e["place"]
    l = p["local"]
    if p["projection"] or b.site(n)["macros"] or b.site(n)["span"] != b.site(n)["callsite"]:
        return
    scoped = e["k"] == "ScopeEnd"
    via = []
    mode = "scope ends"
    if scoped:
        if not endpoint(b, n):
            return
        ids = [n]
    else:
        graph = {bb["bb"]: bb for bb in b.raw["runtime_graph"]}
        if (not e["tracked"] or not e["glue"] or not e["drop_live"] or not e["normal"]
                or not b.v[l]["needs_drop"] or e["at"] != b.blocks[e["at"][0]]["end"]
                or edges(b, e["at"]) != [tuple(e["normal"])]
                or p not in e["initialized"] or routes(b.d, b.raw).origins(e["at"]) != {None}):
            return
        if e["replace"]:
            w = writer(b, n)
            run = only(b.peers(e["at"], "RuntimeDrop"))
            if w is None or run is None or b.rows[run]["rule"] or b.reasons[run]:
                return
            r = b.events[run]
            if (r["saved"] or r["pointer"] or r["variant_gate"] or r["place"] != p
                    or r["type"] != b.v[l]["ty"] or bool(r["guard"]) != (p in e["absent"])
                    or r["guard"] and r["guard"]["switch"] not in graph
                    or verify_retained(b, e, r, graph) != p):
                return
            mode = "guarded replacement drop" if r["guard"] else "replacement drop"
            ids = [n, run]
            via = [w]
        else:
            kept = retained(b, n, graph)
            if p in e["absent"] or not kept or kept[0] != "whole":
                return
            mode = "whole value dropped"
            ids = [n, *kept[1]]
    for j in b.users[l]:
        if (j != n and b.events[j]["k"] == e["k"] and b.events[j]["place"] == p
                and written_row(b, n) == written_row(b, j)
                and not set(outcomes(b, e["at"][0])).difference(outcomes(b, b.events[j]["at"][0]))):
            return
    for t, label in marks(b, n, lane):
        if identify(b, l, t.m, written_row(b, n)) != label:
            continue
        full = [quote(label + " goes out of scope.")]
        short = [quote(label) + r" (?:goes out of|leaves) scope\."]
        if mode == "guarded replacement drop":
            full = [quote("Rust checks a drop flag and drops " + label + " only if it still holds a value.")]
            short = [quote(label + " dropped if initialized.")]
        elif mode == "replacement drop":
            full = [quote("Rust drops the old value in " + label + " before replacing it.")]
            short = [quote("old value in " + label + " dropped.")]
        elif not scoped:
            # Accept a whole-value drop without promising that the
            # current variant has payload. The two styles must agree.
            for a, z in (("Its resource is dropped.", "Resource dropped."),
                         ("Its value is dropped.", "Value dropped.")):
                hit = phrase(t, head, [*full, quote(a)], [*short, quote(z)])
                if hit:
                    yield ids, [hit], mode, via
            continue
        hit = phrase(t, head, full, short)
        if hit:
            yield ids, [hit], mode, via


def run(b):
    if (not any(owner == b.owner and t[-1] == "match" for (owner, _), t in b.d.legs.items())
            or not any(" is true, " in t.m.words[0] or " is false, " in t.m.words[0]
                       for t in b.by_target.values())):
        return
    for kind, read in (("Borrow", starts), ("LoanEnd", ends), ("ReferenceLastUse", last),
                       ("ScopeEnd", close), ("DropSite", close)):
        for n in b.kind[kind]:
            if b.rows[n]["rule"] or b.reasons[n] or not b.root(b.events[n]["place"]["local"]):
                continue
            selected = choice(b, n)
            if selected:
                head, lane, via = selected
                result = only(read(b, n, head, lane))
                if result:
                    ids, hits, reason, steps = result
                    b.record(ids, hits, reason + " on Boolean match outcome", via=[*via, *steps])
