"""Lifetime statements at an exact use on a column shared by bindings.

A shared column does not supply a global binding. Require the dot's own
declaration, a linked token for that declaration or use, and the resolved
HIR use at this exact MIR operand. Follow one reaching definition through
the method or formatter call. A generic path or another use on the same
row cannot disambiguate the column.
"""
from rv3_borrows import formatting_macro, issued, issue_store
from rv3_boundaries import edges
from rv3_calls import call
from rv3_contact import on_site
from rv3_link_branch_ends import decision, unique
from rv3_link_call_ends import continuous, formatting_input
from rv3_link_o_lastuse import operand
from rv3_link_o_latches import selection
from rv3_link_o_projections import binding
from rv3_link_payloads import agreement
from rv3_link_phases import reservation
from rv3_observe import only, quote
from rv3_paths import check_path, loop_result, lowered, outcomes, written_row


def token(b, i, m):
    """Resolve the operand to this one local even across a second loop."""
    l = b.events[i]["place"]["local"]
    h, key = m.handle, m.binding
    v = b.v[l]
    if (m.role != "dot" or not m.hit or m.endpoints != (h, None) or m.line != m.end
            or m.lane or not on_site(b, i, m) or not b.d.on_branch(m)
            or b.binding(m, h) or h in b.d.chosen or len(b.d.declared[h]) < 2
            or not binding(b, key, l) or key not in b.d.declared[h]
            or v["source"]["span"] != [key.start, key.stop] or v["guard_ref"] or not v["user"]
            or m.column != key.name or m.column != b.d.columns[h] or b.root(l) != key.name):
        return
    site = b.site(i)
    x, y = site["span"]
    use = only(u for u in b.d.hir["use"] if u[4] == b.owner and u[:2] == (x, y))
    if (not use or use[5:7] != (key.start, key.stop) or use[-1] != key.name
            or not {(x, y), (key.start, key.stop)}.intersection(b.d.tokens[h])
            or b.d.source[x:y].decode() != key.name):
        return
    w = only(b.defs[l])
    if (w is None or b.events[w]["place"]["projection"] or not b.reaches(w, i)
            or not site["callsite"][0] <= x < y <= site["callsite"][1]):
        return
    return w


def from_entry(b, block):
    """Require a normal entry path even if a missing arm hid a switch."""
    todo = [block]
    seen = set()
    while todo:
        k = todo.pop()
        if k in seen or not b.blocks[k]["real"] or b.blocks[k]["cleanup"]:
            continue
        if k == 0:
            return True
        seen.add(k)
        todo.extend(p for p, _ in b.pred.get((k, 0), ()))
    return False


def branch(b, i, n):
    cases = outcomes(b, b.events[i]["at"][0])
    if (not cases or cases != outcomes(b, b.events[n]["at"][0])
            or not from_entry(b, b.events[i]["at"][0])):
        return
    via = []
    for c in cases:
        gate = decision(b, *c[2:4])
        if not gate or gate[0] != c or not selection(b, c):
            return
        via.extend(gate[1])
        step = loop_result(b, c)
        if lowered(b, c, "ForLoop"):
            if step is None or not b.reaches(step, c[4]):
                return
            via.append(step)
    return cases, via


def invocation(b, i, n):
    q, e = b.events[i], b.events[n]
    p = q["place"]
    l = p["local"]
    c = call(b, n)
    if (not c or not continuous(b, i, n) or b.events[c.result]["successor"] != e["successor"]
            or edges(b, e["at"]) != [tuple(e["successor"])] or c.block["cleanup"]
            or not c.block["checked"] or c.block["targets"] != c.block["checked_targets"]
            or q["fields"] or q["store"]["projection"] or b.rows[i]["rule"]
            or any(j != n and b.events[j]["place"] == p and written_row(b, j) == written_row(b, n)
                   for j in b.kind["LoanEnd"])):
        return
    if q["k"] == "Reservation":
        phases = reservation(b, i)
        if (phases and phases.end == n and phases.method() and phases.invoke.result == c.result
                and p["projection"] == ["deref"] and b.v[l]["ty"] == "&mut std::string::String"
                and c.block["callee"] == "std::string::String::push" and c.target() == "push"
                and phases.move == c.args.get(1) and b.events[phases.activate]["place"] == p):
            return "push", [*phases.cuts(), c.result]
        return
    mac = formatting_macro(b, i)
    a = issue_store(b, i)
    if (not mac or mac[1] not in ("println", "format") or p["projection"] or a is None
            or issued(b, a) != i or b.site(i) != b.site(a)
            or b.v[q["store"]["local"]]["ty"] != "&" + b.v[l]["ty"]
            or b.site(i)["lowering"] != ["Desugaring(FormatLiteral { source: true })"]
            or any(j != i and b.events[j]["place"] == p and written_row(b, j) == written_row(b, i)
                   for j in b.kind["Borrow"])):
        return
    flow = formatting_input(b, i, a, c)
    if flow:
        return mac[1] + "!", [i, a, *flow[1], c.result]


def phrase(b, n, t, long, short):
    hit = t.match(long, short, context=lambda m, seq, j, size: check_path(b, n, m, seq[j][0]))
    if hit and unique(t, hit):
        return hit


def receipt(b, i, n, t, fn):
    m = t.m
    w = token(b, i, m)
    if w is None or not on_site(b, n, m):
        return
    name = m.column
    if fn == "push":
        start = phrase(b, n, t, quote(f"push borrows *{name} mutably until the call returns."),
                       quote(f"mutable borrow of *{name} for push until return."))
        end = None
    else:
        # The viewer combines the formatter receipt from the call
        # with the end statement on the dot. Check both triggers.
        paired = only(u for u in b.participants[m.binding.local] if u.m.role == "call"
                      and u.m.handle == m.handle and u.m.binding == m.binding
                      and u.m.line == u.m.end == m.line and u.m.endpoints == m.endpoints
                      and u.m.lane == m.lane and u.m.column == m.column and u.m.hit
                      and u.m.words == m.words and b.d.on_branch(u.m) and on_site(b, i, u.m))
        if not paired:
            return
        loan = quote(f"{fn} borrows {name} immutably")
        start = phrase(b, i, t, loan + r" for formatting\.", loan + r"\.")
        stem = "[Tt]he immutable borrow of " + quote(name) + " ends"
        end = phrase(b, n, t, stem + quote(f" when the call in {fn} returns."),
                     stem + quote(f" on return in {fn}."))
        if not end:
            return
    head = agreement(t, start)
    if not head or head == "On this path, " or not check_path(b, i, m, head):
        return
    if end:
        other = agreement(t, end)
        if other != head and not (other == "" and b.v[m.binding.local]["ref"] and all(
                end[z][0] == start[z][0] + 2 and seq[start[z][0]+1][0] == head
                for z, seq in enumerate(t.words, 1))):
            return
    return w, head, start, end


def last_use(b, i, t, head, via):
    p = b.events[i]["place"]
    j = only(b.peers(b.events[i]["at"], "ReferenceLastUse", p))
    if (j is None or b.rows[j]["rule"] or not b.v[p["local"]]["ref"]
            or b.events[j]["also_defines"] or operand(b, j) != via[:2] or not on_site(b, j, t.m)
            or any(u != j and b.events[u]["place"] == p and written_row(b, u) == t.m.line
                   for u in b.kind["ReferenceLastUse"])):
        return
    name = quote(t.m.column)
    hit = phrase(b, j, t, "this is the last direct use of the reference in " + name + r"\.",
                 "last direct use of " + name + r"\.")
    if agreement(t, hit) == head:
        return j, hit
    hit = phrase(b, j, t, "This is the last direct use of the current reference in " + name + r"\.",
                 "Last direct use of the current reference in " + name + r"\.")
    if agreement(t, hit) == "" and len(b.defs[p["local"]]) == 1:
        return j, hit


def close(b, n, t, head, cases):
    m = t.m
    l = m.binding.local
    j = only(u for u in b.users[l] if b.events[u]["k"] == "ScopeEnd")
    if j is None or b.rows[j]["rule"] or b.reasons[j] or not b.v[l]["ref"]:
        return
    e = b.events[j]
    k, start = b.events[n]["successor"]
    site = b.site(j)
    if (e["at"][0] != k or start > e["at"][1] or site.get("ends_slot") != l
            or e["place"]["projection"] or site["macros"] or outcomes(b, k) != cases
            or b.pred[k, 0] != {tuple(b.events[n]["at"])} or b.source(j, "span") != "}"):
        return
    if site["lowering"]:
        step = loop_result(b, cases[-1])
        if (site["lowering"] != ["Desugaring(ForLoop)"] or step is None
                or b.site(step)["callsite"] != site["callsite"]):
            return
    elif site["span"] != site["callsite"]:
        return
    name = quote(m.column)
    for u in b.participants[l]:
        d = u.m
        if (d.binding != m.binding or d.role != "dot" or d.lane or d.handle != m.handle or d.column != m.column
                or d.endpoints != (d.handle, None) or d.line != d.end or not on_site(b, j, d) or not d.hit):
            continue
        hit = phrase(b, j, u, name + r" goes out of scope\.", name + r" leaves scope\.")
        if agreement(u, hit) == head:
            yield j, hit


def run(b):
    for i in b.kind["Borrow"] + b.kind["Reservation"]:
        q = b.events[i]
        l = q["place"]["local"]
        if (q["loan"] is None or not b.root(l) or not any(
                t.m.role == "dot" and t.m.line == written_row(b, i) and not b.binding(t.m, t.m.handle)
                for t in b.participants[l])):
            continue
        n = only(v for v in b.kind["LoanEnd"] if b.events[v]["loan"] == q["loan"])
        if (n is None or b.rows[n]["rule"] or b.reasons[n] or not (path := branch(b, i, n))
                or not (flow := invocation(b, i, n))):
            continue
        fn, via = flow
        got = only((t, terms) for t in b.participants[l] if (terms := receipt(b, i, n, t, fn)))
        if not got:
            continue
        t, (w, head, start, end) = got
        refs = [start]
        steps = [*via, w, *path[1]]
        if end:
            refs.append(end)
            last = last_use(b, i, t, head, via)
            if agreement(t, end) != head:
                if not last or any(last[1][z][0] != start[z][0] + 1 for z in (1, 2)):
                    continue
                refs.append(last[1])
            # A reference received as an iterator item already has its
            # own intake, formatter and last-use proof in cycles.
            if not (head == "On each pass, " and b.v[l]["ref"]):
                if not b.reasons[i]:
                    b.record([i], refs, "formatter input on a shared column", via=steps[1:])
                if last and not b.reasons[last[0]]:
                    b.record([last[0]], [start, last[1]], "last formatter use on a shared column", via=steps)
        b.record([n], refs, "borrow ends at " + fn + " on a shared column", via=steps)
        if ((fn == "push" and head != "On each pass, "
             or head == "When this iterator yields an item after another ends, ")
                and (final := only(close(b, n, t, head, path[0])))):
            s, hit = final
            b.record([s], [hit, start], "reference leaves scope on a shared column", via=[n, *steps])
