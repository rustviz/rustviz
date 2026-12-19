"""Mutable methods on a reused pattern column or a closure-local variable.

The borrowed place comes from the receiver token, followed back to its
own HIR binding and MIR local. A shared handle does not identify a
binding and mut on a closure's local can be part of the MIR span.
"""
from rv3_borrows import erased
from rv3_contact import on_site
from rv3_link_active_inputs import duration, shown
from rv3_link_branch_products import record
from rv3_link_phases import phases, same_row, uninterrupted
from rv3_link_updates import dot
from rv3_observe import only, quote


def source(b, ph, m):
    d = b.d
    i = ph.reserve
    p = b.events[i]["place"]
    l = p["local"]
    v = b.v[l]
    k = m.binding
    h = m.handle
    site = b.site(i)
    span = tuple(site["span"])
    if (not k or (k.body, k.local) != (b.body, l) or not v["user"] or v["arg"] or v["guard_ref"]
            or d.columns.get(h) != m.column or m.column != k.name or b.root(l) != k.name
            or site["macros"] or site["span"] != site["callsite"] or b.source(i) != k.name
            or b.site(ph.store) != site or not all(dot(b, j, m) for j in ph.cuts())
            or span not in d.tokens[h] or only(x for x in d.columns if span in d.tokens.get(x, ())) != h):
        return
    # A unique occurrence of the receiver on this row, actually linked
    # to this column. Check the definition in both directions.
    use = only(x for x in d.hir["use"] if x[4] == b.owner and x[:2] in d.tokens[h]
               and x[2] <= m.line <= x[3])
    if (not use or use[:2] != span or use[-1] != k.name or not use[2] == use[3] == m.line
            or not k.start <= use[5] < use[6] == k.stop or not use[7] == use[8] == k.line
            or not only(x for x in d.hir["definition"] if x[4] == b.owner
                        and x[:4] == use[5:9] and x[-1] == k.name)
            or d.by_definition.get((k.body, k.start, k.stop)) != k
            or d.equivalent[k.body, k.start, k.stop] != [k]):
        return
    debug = only(q for q in v["names"] if q["place"] == dict(local=l, projection=[]))
    if (not debug or debug["name"] != k.name or debug["source"] != v["source"]
            or v["source"]["macros"] or not [k.start, k.stop] == v["source"]["span"] == v["source"]["callsite"]):
        return
    binding = only(x for x in d.hir["binding"] if x[:4] == use[5:9] and x[4] == k.name)
    if not binding:
        return
    ty = erased(b.events[ph.move]["type"])
    if p["projection"] == ["deref"]:
        if (b.body == b.owner and binding[5] == "mutref" and k.start == use[5]
                and v["ref"] and not v["immutable_ref"] and not v["copy_type"]
                and ty == v["ty"] and ty.startswith("&mut ") and h not in d.chosen
                and len(d.declared[h]) > 1 and k in d.declared[h] and b.binding(m, h) in (None, k)):
            return "*" + k.name, ""
    elif not p["projection"] and b.raw["kind"] == "Closure" and b.owner != b.body:
        decl = use[5:7]
        start = b.raw["source"]["span"][0]
        scope = only(x for x in d.hir["closure"] if x[0] == start and start < k.start < k.stop < span[0] < span[1] <= x[1])
        if (scope and binding[5] == "value" and b.binding(m, h) == k and decl in d.tokens[h]
                and d.source[k.start:decl[0]].strip() == b"mut" and ty == "&mut " + v["ty"]
                and only(x for x in d.hir["editable"] if x[:4] == use[5:9] and x[4])):
            return k.name, f" (requires mut on {k.name})"


def receipt(b, ph, t):
    if not (pair := source(b, ph, t.m)):
        return
    actor, why = pair
    name = ph.invoke.function
    m = t.m
    other = only(a for a in b.lines[m.line] if a.m.role == "call" and a.m.handle == m.handle)
    if (not other or other.m.symbols != m.symbols or other.m.binding != m.binding
            or other.m.column != m.column or other.m.lane != m.lane or other.m.endpoints != m.endpoints
            or other.m.end != m.line or not all(on_site(b, j, other.m) for j in ph.cuts())):
        return
    # Coincident call text can add a conflicting second borrower to
    # the shared hover. Account for the entire reading at either trigger.
    last = None
    if not why:
        place = dict(local=m.binding.local, projection=[])
        last = only(b.peers(b.events[ph.reserve]["at"], "ReferenceLastUse", place))
        if last is None or b.events[last]["also_defines"] or not dot(b, last, m):
            return
    hits = []
    for a in (t, other):
        hit = shown(b, ph, a, quote(f"{name} borrows {actor} mutably{why} until the call returns."),
                    "[Mm]" + quote(f"utable borrow of {actor} for {name}{why} until return."))
        if not hit or any(bound != [int(last is not None), 1] for bound in hit[1:]):
            return
        if last is None:
            if any(len(seq) != 1 for seq in a.words):
                return
        else:
            cue = a.words[0][0][0]
            tail = f"last direct use of the current reference in {m.binding.name}."
            from rv3_paths import check_path
            if (not cue or not check_path(b, last, m, cue)
                    or not all(len(seq) == 2 and seq[1][0] == cue for seq in a.words)
                    or a.words[0][0] != (cue, "this is the " + tail)
                    or a.words[1][0] != (cue, tail)):
                return
            hit = (a.target, [0, 2], [0, 2])
        hits.append(hit)
    if t.words == other.words:
        return hits, last


def shared_receivers(b):
    for i in b.kind["Reservation"]:
        if b.rows[i]["rule"] or b.reasons[i] or not (ph := phases(b, i)):
            continue
        q = b.events[i]
        loan = b.raw["loans"][q["loan"]]
        if (not ph.method() or b.site(ph.move) != ph.invoke.site or ph.end is None or duration(b, ph) != "until return"
                or same_row(b, i) != [i]
                or not uninterrupted(b, ph) or not all(q[k] == loan[k] for k in ("at", "kind", "loan", "place", "store"))
                or q["fields"] or b.events[ph.move]["fields"] or ph.invoke.written[2] != ph.invoke.written[3]):
            continue
        proof = only(h for t in b.participants[q["place"]["local"]] if t.m.role == "dot"
                     and (h := receipt(b, ph, t)))
        if proof:
            hits, last = proof
            record(b, ph.cuts(), hits, "mutable method receiver resolved at its code token",
                   [ph.invoke.result, ph.end, last])
