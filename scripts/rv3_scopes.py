"""Parameters and the end of storage, independently of runtime destruction."""
from rv3_contact import anchors, qualifier, indefinite
from rv3_departures import routes
from rv3_observe import quote
from rv3_paths import written_row, outcomes


def parameters(b):
    for i in b.kind["Parameter"]:
        if b.rows[i]["rule"]:
            continue
        e = b.events[i]
        l = e["place"]["local"]
        v = b.v[l]
        if not v["arg"] or e["place"]["projection"] or e["at"] != [0,0]:
            continue
        src = v.get("pattern") or v["source"]
        for t, name in anchors(b, l, ends=(1,)):
            m = t.m
            h = m.handle if m.role == "dot" else m.endpoints[1]
            owner = b.binding(m,h)
            if m.line != owner.line or m.lane:
                continue
            a,z = src["callsite"]
            if not a <= owner.start < owner.stop <= z:
                continue
            intro = quote(name) + " receives " + indefinite(v)
            receipt = t.match(intro + r" from the caller\.", intro + r"\.", context=qualifier(b,i))
            if receipt:
                b.record([i], [receipt], "parameter at declaration",
                         rows={owner.line:"parameter pattern"})
                break


def scope(b, i, exit, siblings):
    # The braces reader also asks for one early return directly.
    from rv3_scope_returns import consistent_paths
    if consistent_paths(b):
        return _scope(b, i, exit, siblings)


def _scope(b, i, exit, siblings):
    e = b.events[i]
    l = e["place"]["local"]
    natural = written_row(b, i)
    rt = routes(b.d, b.raw)
    alt = [j for j in siblings if j != i and written_row(b, j) == natural]
    where = exit.write[0] if exit else e["at"][0]
    separate = bool(alt) and any(set(outcomes(b, where)).difference(
        outcomes(b, b.events[j]["at"][0])) for j in alt)
    for t, name in anchors(b, l):
        m = t.m
        if m.line != natural and not (exit and m.line == exit.line):
            continue
        if not rt.lane(m, exit.span if exit else None):
            continue
        subject = quote(name)
        if exit:
            if m.line == exit.line and b.d.before_binding(m.binding,exit.write):
                receipt = t.match("[Ee]xecution leaves this scope without initializing "+subject+r"\.",
                                  "[Ss]cope ends without initializing "+subject+r"\.",
                                  context=qualifier(b,i,exit,distinguish=True))
                if receipt:
                    return receipt
            for row, original in b.d.physical.items():
                if exit.line != original:
                    continue
                suffix = f" on return at L{row}" + r"\."
                receipt = t.match(subject+" goes out of scope"+suffix, subject+" leaves scope"+suffix,
                                  context=qualifier(b,i,exit))
                if receipt:
                    return receipt
        # Some end-of-storage notices are the first sentence of the
        # drop notice. Destruction has its own evidence and decision.
        context = qualifier(b,i,exit,distinguish=separate and m.line==natural)
        receipt = (t.match(subject+r" goes out of scope\.", subject+r" (?:leaves|goes out of) scope\.",
                           context=context)
                   or t.match("[Tt]he scope for "+subject+r" ends(?: here)?\.",
                              "[Ee]nd of scope for "+subject+r"\.", context=context))
        if receipt:
            return receipt


def scopes(b):
    parameters(b)
    from rv3_scope_returns import consistent_paths
    if not consistent_paths(b):
        return
    rt = routes(b.d,b.raw)
    for i in b.kind["ScopeEnd"]:
        if b.rows[i]["rule"]:
            continue
        q = b.events[i]["place"]
        if q["projection"] or b.site(i).get("ends_slot") != q["local"]:
            continue
        siblings = [j for j in b.users[q["local"]] if b.events[j]["k"] == "ScopeEnd"]
        exits = rt.origins(b.events[i]["at"])
        from rv3_scope_returns import declared, interrupted
        if declared(b, i, exits, siblings):
            continue
        if interrupted(b, i, exits):
            continue
        if None in exits and b.raw["kind"] == "Closure":
            from rv3_scope_returns import closure_ends
            if closure_ends(b, i):
                continue
        if None in exits:
            from rv3_scope_returns import unresolved_split
            if unresolved_split(b, i):
                continue
        elif len(exits) > 1:
            from rv3_scope_returns import mixed_ends
            if mixed_ends(b, i, exits):
                continue
        receipts = [_scope(b,i,k,siblings) for k in sorted(exits, key=lambda x: x.write if x else ())]
        if receipts and all(receipts):
            b.record([i], receipts, "lexical end on each arrival",
                         rows={k.line:"return ending storage" for k in exits if k})
