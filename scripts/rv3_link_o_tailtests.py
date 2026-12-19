"""Statements conditional on a comparison at the tail of a block.

The outer SwitchInt has the span of the whole block. Recover its exact
comparison and the preceding successful let test before interpreting
the heading. Use the forced branch at the operation, not a result on
some path to a shared join.
"""
from rv3_borrows import formatting_macro, issued, issue_store, loan_key
from rv3_boundaries import edges
from rv3_calls import call
from rv3_contact import access_name, anchors, on_site
from rv3_inventory import loc
from rv3_lending import end_phrases
from rv3_lexical_ends import block_test
from rv3_link_branch_ends import decision, names, unique
from rv3_link_call_ends import continuous, formatting_input
from rv3_link_exits import endpoint
from rv3_link_o_bindings import complete, enclosure, identify
from rv3_link_o_boxonly import contrary
from rv3_link_o_lastuse import operand
from rv3_observe import only, quote
from rv3_paths import backward, outcomes, written_row


def span(b, case):
    return tuple(b.sites[loc(b.blocks[case[2]]["end"])]["span"])


def selection(b, n):
    cases = outcomes(b, b.events[n]["at"][0])
    for a in cases:
        if a[:2] != ("variant", "Some") or not (first := decision(b, *a[2:4])) or first[0] != a:
            continue
        disc = b.events[a[4]]
        test = only(h for h in b.d.hir["test"] if h[4] == b.owner and h[6:8] == span(b, a)
                    and h[10:12] == tuple(b.site(a[4])["span"]))
        if (not test or disc["input"]["projection"]
                or not b.v[disc["input"]["local"]]["ty"].startswith("std::option::Option<")):
            continue
        for z in cases:
            if (z[0] != "bool" or backward(b, z[2], a[2]) != a[3]
                    or not (second := decision(b, *z[2:4])) or second[0] != z
                    or not (term := block_test(b, z))):
                continue
            outer = span(b, z)
            arm = only(r for (owner, _), r in b.d.legs.items() if owner == b.owner and r[-1] == "if"
                       and r[8] == test[0] and test[1] < outer[0] < outer[1] == r[9] <= r[0])
            if arm and not contrary(b, n):
                yield a, z, arm, "When matching Some and " + term + ", ", [*first[1], *second[1]]


def clause(b, t, path, long, short):
    hit = t.match(long, short, context=lambda m, seq, i, size: seq[i][0] == path and b.d.on_branch(m))
    if hit and unique(t, hit):
        return hit


def scope(b, l, ends):
    if (len(ends) != 2 or any(b.reasons[j] or not endpoint(b, j) for j in ends)
            or b.site(ends[0])["span"] != b.site(ends[1])["span"]):
        return
    w = only(b.defs[l])
    if w is None or enclosure(b, w, ends[0]) != "if let" or not complete(b, w, ends):
        return
    legs = [only(selection(b, j)) for j in ends]
    if not all(legs):
        return
    (a, first, arm, _, steps), (other, second, else_arm, _, via) = legs
    if (other != a or first[2] != second[2] or first[1] == second[1] or first[3] == second[3]
            or arm != else_arm or arm[1] != b.site(ends[0])["span"][1] or steps != via
            or span(b, a) != tuple(b.v[l]["pattern"]["span"])):
        return
    for t in b.participants[l]:
        m = t.m
        label = identify(b, l, m, written_row(b, ends[0]))
        if not label or m.lane or not all(on_site(b, j, m) for j in ends):
            continue
        long = quote(label + " goes out of scope.")
        short = quote(label) + r" (?:leaves|goes out of) scope\."
        hits = [clause(b, t, leg[3], long, short) for leg in legs]
        if all(hits) and all(sum(s in (label + " goes out of scope.", label + " leaves scope.")
                                 for _, s in seq) == 2 for seq in t.words):
            for j, hit in zip(ends, hits, strict=True):
                b.record([j], [hit], "scope on one result of the block comparison", via=[w, *steps])
            return


def receipts(b, i, n, m):
    """Prove the original borrow and name the unique exact return edge."""
    q = b.events[i]
    e = b.events[n]
    a = issue_store(b, i)
    c = call(b, n)
    if (q["k"] != "Borrow" or q["place"]["projection"] or q["store"]["projection"]
            or b.rows[i]["rule"] or a is None or issued(b, a) != i or not continuous(b, i, n)
            or not c or b.events[c.result]["successor"] != e["successor"]
            or edges(b, e["at"]) != [tuple(e["successor"])]
            or not (name := access_name(b, i, m)) or not on_site(b, n, m)):
        return
    key = m.binding
    if b.d.by_definition.get((b.body, key.start, key.stop)) != key:
        return
    via = [i, a, c.result]
    mac = formatting_macro(b, i)
    if mac:
        flow = formatting_input(b, i, a, c)
        if (not flow or not on_site(b, i, m)
                or any(j != i and b.events[j]["place"] == q["place"] and formatting_macro(b, j) == mac
                       for j in b.kind["Borrow"])):
            return
        via.extend(flow[1])
    else:
        x, y = b.site(i)["span"]
        if (b.site(i)["macros"] or not only(r for r in b.d.hir["use"] if r[4] == b.owner
                and x <= r[0] < r[1] <= y and r[5:7] == (key.start, key.stop) and r[-1] == key.name)):
            return
    return name, mac, via


def formatter(b, t, i, path, name, mac, via):
    q = b.events[i]
    if not (start := only(selection(b, i))) or start[3] != path:
        return
    stem = quote(mac[1] + "! borrows " + name + " immutably")
    hit = clause(b, t, path, stem + r" for formatting\.", stem + r"\.")
    if not hit:
        return
    if not b.reasons[i]:
        b.record([i], [hit], "formatting borrow after the block comparison", via=via[1:])
    j = only(b.peers(q["at"], "ReferenceLastUse", q["place"]))
    l = q["place"]["local"]
    if (j is None or b.reasons[j] or b.rows[j]["rule"] or not b.v[l]["ref"]
            or b.events[j]["also_defines"] or operand(b, j) != via[:2]
            or any(u != j and b.events[u]["place"] == q["place"] and written_row(b, u) == t.m.line
                   for u in b.kind["ReferenceLastUse"])):
        return
    last = clause(b, t, path, quote("this is the last direct use of the reference in " + name + "."),
                  quote("last direct use of " + name + "."))
    if last:
        b.record([j], [last, hit], "final direct formatting read after the block comparison", via=via)


def loan(b, n, t):
    e = b.events[n]
    p = e["place"]
    i = only(j for j in b.users[p["local"]] if b.events[j]["k"] == "Borrow"
             and loan_key(b.events[j]) == loan_key(e))
    if i is None or not (proof := receipts(b, i, n, t.m)):
        return
    name, mac, via = proof
    selected = only(selection(b, n))
    if not selected:
        return
    path = selected[3]
    via.extend(selected[4])
    if mac:
        formatter(b, t, i, path, name, mac, [*via, n])
    if (b.reasons[n] or any(j != n and b.events[j]["place"] == p and written_row(b, j) == t.m.line
                            for j in b.kind["LoanEnd"])):
        return
    form = "immutable" if b.events[i]["kind"] == "Shared" else "mutable"
    for suffix in names(b, i, n):
        stem = quote("the " + form + " borrow of " + name + suffix + " ends")
        for full, short in end_phrases(b, n):
            hit = clause(b, t, path, stem + quote(" " + full + "."), stem + quote(short + "."))
            if hit:
                b.record([n], [hit], "loan ends on call return after the block comparison", via=via)
                return


def run(b):
    for l in sorted({b.events[i]["place"]["local"] for i in b.kind["ScopeEnd"] if not b.reasons[i]}):
        ends = [j for j in b.users[l] if b.events[j]["k"] == "ScopeEnd"]
        if any("When matching Some and " in t.m.words[0] for t in b.participants[l]):
            scope(b, l, ends)
    for n in b.kind["LoanEnd"]:
        e = b.events[n]
        if b.rows[n]["rule"] or e["place"]["projection"]:
            continue
        for t, _ in anchors(b, e["place"]["local"]):
            m = t.m
            if (m.line == written_row(b, n) and m.end == m.line and m.endpoints == (m.handle, None)
                    and "When matching Some and " in m.words[0]):
                loan(b, n, t)
