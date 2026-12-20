"""An existing String reference supplies a str parameter or the return place.

Check the overloaded Deref call and its one successful reborrow. A
parameter receipt identifies one written argument, including when the
same binding supplies two different parameters on the same row.
"""
from collections import defaultdict

from rv3_arguments import sole
from rv3_borrows import erased, issue_store, issued
from rv3_calls import call
from rv3_contact import column, qualifier
from rv3_link_address import formal
from rv3_link_branch_products import record
from rv3_link_deref import consumer, conversion, couple, includes
from rv3_link_issuance import paired, reference, subject
from rv3_link_nested import ordinary
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_prepared_refs import anchored, clause
from rv3_link_updates import dot
from rv3_observe import only, quote
from rv3_paths import check_path, written_row


def first(b, q, t):
    l = b.events[q.first]["place"]["local"]
    m = t.m
    key = m.binding
    label = subject(b, q.first, m)
    if (not key or not label or label != "*" + key.name or key.local != l
            or not anchored(b, m) or not dot(b, q.first, m) or not dot(b, q.result, m)
            or m.symbols[0].partition("@")[0] != key.name or m.symbols[1]
            or tuple(b.site(q.first)["span"]) not in b.d.tokens.get(m.handle, ())
            or not b.v[l]["ref"] or b.v[l]["guard_ref"]):
        return
    return label


def argument(b, q):
    route = consumer(b, q)
    if not route:
        return
    c, pos, steps = route
    loan, store, moved = steps
    if (not ordinary(b, c) or c.written[-1] != "call" or c.block.get("method")
            or c.function != c.target() or not c.written_position(pos)
            or c.args.get(pos) != moved or not path_to(b, q.result, loan)
            or not path_to(b, store, moved) or not b.reaches(q.result, loan)
            or b.definition(moved) != store or b.site(moved) != c.site
            or c.block["arguments"][pos - 1] != b.site(q.first)
            or b.site(loan) != b.site(q.first) or b.events[loan]["fields"]
            or erased(b.events[moved]["type"]) != "&str" or not includes(b, q.first, loan)):
        return
    name = formal(b, c, pos)
    if name:
        return c, pos, name, steps


def group(b, t, entries):
    entries.sort(key=lambda x: x[1][1])
    ids, hits, via = [], [], []
    names = {arg[2] for q, arg in entries}
    starts = {q.first for q, arg in entries}
    if len(starts) != len(entries) or len(names) != len(entries):
        return
    for q, (c, pos, name, (loan, store, moved)) in entries:
        label = first(b, q, t)
        if not label or not dot(b, moved, t.m):
            return
        dest = name + " in " + c.function
        verb = "reborrow" if b.events[q.first]["loan"] is None else "borrow"
        a = quote(f"Rust {verb}s {label} immutably to dereference it.")
        z = "[Ii]" + quote(f"mmutable {verb} of {label} for dereferencing.")
        ex = quote(f"{dest} receives an immutable reborrow of the str reached through {label}.")
        br = "[Ii]" + quote(f"mmutable reborrow of the str reached through {label} for {dest}.")
        hit = couple(b, q, t, a, z, ex, br, starts - {q.first})
        if not hit:
            return
        cue = t.words[0][hit[1][0]][0]
        if (cue == "On this path, " or not check_path(b, moved, t.m, cue)
                or hits and any(prev[0] + prev[1] > new[0]
                                for prev, new in zip(hits[-1][1:], hit[1:], strict=True))):
            return
        ids.extend((q.store, q.moved, q.result, store, moved))
        hits.append(hit)
        via.extend((q.first, loan, c.result))
    # These clauses are visible on both the lender dot and its
    # attached call. Require both ends of that shared hover.
    m = t.m
    other = only(s for s in b.lines[m.line] if s.m.role == "call"
                 and s.m.handle == m.handle and s.m.end == m.end)
    if (not other or other.m.symbols != m.symbols or other.m.endpoints != m.endpoints
            or other.m.column != m.column or other.m.lane != m.lane or other.m.binding != m.binding
            or other.m.words != m.words or other.words != t.words
            or any(subject(b, q.first, other.m, roles=("call",)) != "*" + m.binding.name
                   for q, _ in entries)):
        return
    return ids, hits + [(other.target, *hit[1:]) for hit in hits], via


def returned(b, q, t, label):
    u = sole(b, q.result)
    if u is None or b.events[u]["k"] != "Borrow":
        return
    a = issue_store(b, u)
    if a is None:
        return
    e = b.events[u]
    w = b.events[a]
    p = b.events[q.result]["place"]
    v = b.v[0]
    site = b.site(q.first)
    if (e["place"] != dict(p, projection=["deref"]) or e["fields"] or e["kind"] != "Shared"
            or e["store"] != dict(local=0, projection=[]) or issued(b, a) != u
            or w["place"] != e["store"] or not w["auto_ref"] or w["successor"]
            or erased(w["type"]) != "&str" or v["ty"] != "&str" or not v["immutable_ref"]
            or not path_to(b, q.result, u) or not b.reaches(q.result, u)
            or not includes(b, q.first, u) or not includes(b, u, a)
            or b.site(u) != site or b.site(a) != site or not dot(b, u, t.m)
            or not only(h for h in b.d.hir["tail"] if list(h[:2]) == site["span"]
                        and h[2] == h[3] == written_row(b, u))):
        return
    ex = quote(f"Rust borrows {label} immutably to dereference it.")
    br = "[Ii]" + quote(f"mmutable borrow of {label} for dereferencing.")
    start = paired(b, q.first, t, ex, br)
    if not start:
        start = paired(b, q.first, t, "[Tt]" + quote(f"he immutable borrow of {label} starts here."),
                       quote(f"{label} borrowed (immutable)."))
    cue = agreement(t, start)
    if cue is None or cue == "On this path, ":
        return
    key = t.m.binding
    for edge in b.overlays[0, key.local]:
        m = edge.m
        if (m.role != "arrow" or m.line != m.end or m.line != t.m.line or m.lane
                or m.endpoints != (t.m.handle, None) or m.symbols != (t.m.symbols[0], "caller")
                or column(b, key.local, m, 0) != key.name or b.binding(m, t.m.handle) != key):
            continue
        hit = edge.match("[Tt]" + quote(f"his function returns an immutable reference by reborrowing "
                                       f"the result of dereferencing {label}."),
                         "[Tt]" + quote(f"he return value reborrows the result of dereferencing {label}."),
                         context=qualifier(b, u))
        if agreement(edge, hit) == cue:
            yield [q.store, q.moved, q.result, a], [start, hit], [q.first, u]


def field(b, n):
    # Use the independent projected-lender reader present in the
    # measured product. The initial address and its reborrow differ.
    try:
        from rv3_link_o_reffields import access, lender
    except ModuleNotFoundError as error:
        if error.name != "rv3_link_o_reffields":
            raise
        return
    c = call(b, n)
    e = b.events[n]
    if (not c or c.result != n or c.block["callee"] != "std::ops::Deref::deref"
            or c.block.get("call_source") != "OverloadedOperator" or not c.block.get("method")
            or e["arity"] != 1 or set(c.args) != {1} or c.block["arguments"] != [c.site]
            or erased(e["type"]) != "&str" or e["place"]["projection"]
            or not b.scratch(e["place"]["local"]) or b.v[e["place"]["local"]]["ty"] != "&str"):
        return
    j = c.args[1]
    d = b.definition(j)
    r = b.events[j]
    if (d is None or sole(b, d) != j or r["k"] != "Move" or not r["move_out"] or not r["copy_type"]
            or r["fields"] or erased(r["type"]) != "&std::string::String"
            or r["type"] != b.events[d]["type"] or not path_to(b, d, j)):
        return
    i = issued(b, d)
    if i is None or reference(b, i) != d or b.events[i]["kind"] != "Shared":
        return
    p = b.events[i]["place"]
    h = only(b.defs[p["local"]])
    if (h is None or not b.scratch(p["local"]) or p["projection"] != ["deref"]
            or sole(b, h) != i or b.events[h]["auto_ref"] or not path_to(b, h, i)
            or erased(b.events[h]["type"]) != "&std::string::String" or not b.reaches(h, i)):
        return
    u = issued(b, h)
    if (u is None or reference(b, u) != h or b.events[u]["kind"] != "Shared"
            or len(b.events[u]["fields"]) != 1 or not includes(b, u, n) or not includes(b, i, n)
            or any(b.site(a) != c.site for a in (u, h, i, d, j))):
        return
    proof = access(b, u)
    if not proof or proof[0] != h:
        return
    key = proof[1]
    for t in b.participants[key.local]:
        m = t.m
        label = lender(b, u, m, key)
        if (not label or m.binding != key or label != m.column or not dot(b, n, m)
                or not anchored(b, m) or m.symbols[1] or b.source(n) != "&" + label):
            continue
        start = paired(b, u, t, "[Tt]" + quote(f"he immutable borrow of {label} starts here."),
                       quote(f"{label} borrowed (immutable)."))
        cue = agreement(t, start)
        if (cue is None or cue == "On this path, " or not check_path(b, n, m, cue)
                or not check_path(b, i, m, cue)):
            continue
        middle = clause(t, cue, quote(f"Rust reborrows {label} through the temporary immutable reference."),
                        "[Tt]" + quote(f"he temporary reborrows {label} immutably."))
        end = clause(t, cue, quote(f"Rust calls Deref on {label} and gets an immutable reference to str."),
                     quote(f"Deref on {label} returns an immutable reference to str."))
        if (middle and end and all(a[0] < z[0] < y[0]
                                   for a, z, y in zip(start[1:], middle[1:], end[1:], strict=True))):
            yield [d, j, n], [start, middle, end], [u, h, i]


def str_inputs(b):
    calls = defaultdict(list)
    for n in b.kind["CallResult"]:
        if b.events[n].get("callee") != "std::ops::Deref::deref":
            continue
        if proof := only(field(b, n)):
            ids, hits, via = proof
            record(b, ids, hits, "Deref reborrows the addressed String field", via)
            continue
        q = conversion(b, n)
        if (not q or q.mutable or q.adjustment or q.target != "str" or b.site(q.first) != b.site(n)
                or b.site(q.moved) != b.site(n) or b.events[q.first]["fields"]):
            continue
        l = b.events[q.first]["place"]["local"]
        use = argument(b, q)
        if use:
            calls[use[0].result, l].append((q, use))
            continue
        proof = only(p for t in b.participants[l] if (label := first(b, q, t))
                     for p in returned(b, q, t, label))
        if proof:
            ids, hits, via = proof
            record(b, ids, hits, "Deref and reborrow to the return place", via)
    for (_, l), entries in calls.items():
        proof = only(item for t in b.participants[l] if (item := group(b, t, entries)))
        if proof:
            ids, hits, via = proof
            record(b, ids, hits, "Deref and reborrow to named str parameters", via)
