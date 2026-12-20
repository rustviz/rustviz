"""Loan ends identified by the destination of a reborrow.

An explicit address can be adjusted again before it enters a field or
a parameter. Follow both Ref instructions and the sole operand. When
several loans end on this edge, require a separate matching sentence
for each. The roles must agree across both styles.
"""
from collections import defaultdict

from rv3_arguments import sole
from rv3_borrows import formatting_macro, issued, issue_store, loan_key
from rv3_calls import call
from rv3_contact import anchors, field_at, on_site
from rv3_inventory import region_points
from rv3_lending import end_phrases, receiver_chain
from rv3_link_address import address_chain, formal
from rv3_link_call_ends import continuous, formatting_input, move
from rv3_link_issuance import reference
from rv3_link_o_alternatives import explicit
from rv3_link_o_boxonly import contrary
from rv3_link_o_counted import assign
from rv3_link_offers import member
from rv3_link_replacements import component, replacement
from rv3_members import assignment, position
from rv3_observe import only
from rv3_paths import check_path
from rv3_transfers import using
from rv3_writes import written


def child(b, i, a):
    q = b.events[i]
    j = sole(b, a, {"Borrow"})
    if j is None:
        return
    e = b.events[j]
    stage = reference(b, j)
    if (stage is None or e["kind"] != "Shared" or e["loan"] is not None
            or e["place"] != dict(q["store"], projection=["deref"]) or e["fields"]
            or q["region"] == e["region"] or b.site(i)["span"] != b.site(j)["span"] or b.site(j)["macros"]
            or b.v[q["store"]["local"]]["ty"] != b.v[e["store"]["local"]]["ty"]):
        return
    return j, stage


def slot(b, made, u, i):
    """Match the actual write and, for a product, the exact field."""
    e = b.events[made]
    l = e["place"]["local"]
    span = tuple(b.site(i)["span"])
    if b.site(made)["macros"] or b.site(made)["callsite"] != b.site(made)["span"]:
        return
    if e["op"] == "Use" and using(b, made) == u:
        edit = written(b, made)
        if not edit or edit[-1] != "assign" or edit[10:12] != span:
            return
        path = e["place"]["projection"]
        if len(path) != 1 or (path != ["deref"] and not isinstance(path[0], dict)):
            return
        for t in b.participants[l]:
            m = t.m
            if m.role != "dot" or not on_site(b, made, m) or not m.binding:
                continue
            addr = assignment(b, made, m, None)
            if not addr:
                continue
            if path == ["deref"]:
                if not b.v[l]["ref"] or b.v[l]["immutable_ref"]:
                    continue
            elif "field" not in path[0] or e["fields"] != [field_at(b.d.members[m.binding], (path[0]["field"],))]:
                continue
            yield addr, ()
        return
    if (e["op"] != "Aggregate" or not e["aggregate"] or e["aggregate"]["kind"] not in ("tuple", "struct")
            or member(b, made, u) != span):
        return
    idx = b.events[u]["ordinal"]
    if b.root(l):
        pat = b.v[l].get("pattern")
        if not pat or not only(r for r in b.d.hir["initializer"] if r[4] == b.owner
                               and list(r[:2]) == b.site(made)["span"] and list(r[10:12]) == pat["span"]):
            return
        for t in b.participants[l]:
            m = t.m
            if m.role != "dot" or not on_site(b, made, m) or not m.binding:
                continue
            name = position(b, made, [(made, idx)], m)
            if (name and field_at(b.d.members[m.binding], (idx,)) == name.partition(".")[2]
                    and b.d.by_definition.get((b.body, m.binding.start, m.binding.stop)) == m.binding):
                yield name, ()
    else:
        transfer = sole(b, made, {"Move"})
        if transfer is None:
            return
        put = only(b.peers(b.events[transfer]["at"], "Assignment"))
        proof = replacement(b, put) if put is not None else None
        if not proof or proof[0].event != made or proof[1] != transfer:
            return
        for t in b.participants[b.events[put]["place"]["local"]]:
            part = component(b, proof[0], idx, put, t)
            if part and part[1]:
                yield part[0], (transfer, put)


def adjusted(b, i, a):
    pair = child(b, i, a)
    if not pair:
        return
    j, stage = pair
    chain = address_chain(b, i)
    if chain:
        c, index, steps = chain
        name = formal(b, c, index)
        recipient = (name + " in " + c.function if name else "argument " + str(index) + " of " + c.function)
        return " used for " + recipient, [*steps, c.result]
    trace = receiver_chain(b, i, a)
    if trace and trace[3]:
        c, _, steps, coercions = trace
        first = coercions[0]
        op = call(b, first)
        if (len(coercions) == 1 and op and op.block["callee"] == "std::ops::Deref::deref"
                and op.block["call_source"] == "OverloadedOperator" and steps[:4] == [i, a, j, stage]
                and op.args == {1: move(b, stage, "Call")} and steps[5] == first):
            return " used for dereferencing", [*steps, c.result]
        return
    if not b.events[stage]["auto_ref"]:
        return
    for op in ("Aggregate", "Use"):
        u = move(b, stage, op)
        if u is None:
            continue
        made = only(b.peers(b.events[u]["at"], "Assignment"))
        if (made is None or b.events[made]["op"] != op
                or tuple(b.events[u]["at"]) not in region_points(b.raw["inferred"].get(str(b.events[j]["region"]), ""))):
            return
        target = only(set(slot(b, made, u, i)))
        if target:
            name, via = target
            return " for " + name, [i, a, j, stage, u, made, *via]


def role(b, n, t):
    e = b.events[n]
    i = only(j for j in b.kind["Borrow"] if loan_key(b.events[j]) == loan_key(e))
    if i is None or e["loan"] is None or not continuous(b, i, n) or contrary(b, n):
        return
    q = b.events[i]
    if q["kind"] != "Shared" or q["place"]["projection"] or q["store"]["projection"]:
        return
    a = issue_store(b, i)
    if a is None or issued(b, a) != i:
        return
    k = q["store"]["local"]
    if explicit(b, i, t.m):
        if b.root(k):
            name = only({h for dot, h in anchors(b, k)
                         if (key := dot.m.binding) and b.d.by_definition.get((b.body, key.start, key.stop)) == key})
            if name:
                return " created for " + name, [i, a]
        elif reference(b, i) == a:
            return adjusted(b, i, a)
    elif formatting_macro(b, i) and reference(b, i) == a and (c := call(b, n)):
        if steps := formatting_input(b, i, a, c):
            return steps[0], [i, a, *steps[1], c.result]


def match(b, ns, t, src):
    m = t.m
    if (m.end != m.line or m.endpoints != (m.handle, None) or not all(on_site(b, n, m) for n in ns)
            or m.binding is None or b.d.by_definition.get((b.body, m.binding.start, m.binding.stop)) != m.binding):
        return
    roles = {n: role(b, n, t) for n in ns}
    if not all(roles.values()):
        return
    suffixes = [s for s, _ in roles.values()]
    targets = {n for n, (s, _) in roles.items() if s != " for formatting" and not s.startswith(" created for ")}
    if not targets:
        return
    endings = list(end_phrases(b, ns[0]))
    if len(endings) != 1:
        return
    long, short = endings[0]
    stem = "the immutable borrow of " + src
    # On a line with several calls the two tails have to distinguish
    # this return from every other return at this same lender mark.
    for j in b.kind["LoanEnd"]:
        if (j not in ns and b.events[j]["place"] == b.events[ns[0]]["place"]
                and not b.rows[j]["rule"] and b.rows[j]["lane"] == "normal" and on_site(b, j, m)
                and any(x == long or y == short for x, y in end_phrases(b, j))):
            return
    answer = []
    bare = []
    outside = any(owner == b.owner and leg[0] <= b.site(n)["callsite"][0] < b.site(n)["callsite"][1] <= leg[1]
                 and part not in m.lane.split("/")
                 for n in ns for (owner, part), leg in b.d.legs.items())
    for seq, tail in zip(t.words, (" " + long, short), strict=True):
        text = [s[:1].lower() + s[1:] for _, s in seq]
        slots = [k for k, s in enumerate(text) if s.startswith(stem + " ") and s.endswith(" ends" + tail + ".")]
        if len(slots) != len(ns):
            return
        # At most one unqualified statement can be identified by the
        # others. A pair with the same destination cannot distinguish
        # the plain member from the qualified one.
        plain = {k for k in slots if text[k] == stem + " ends" + tail + "."}
        if len(plain) > 1 or len(ns) == 1 and plain:
            return
        allow = {}
        for n, (suffix, _) in roles.items():
            options = {suffix}
            if len(ns) > 1 and n in targets and suffixes.count(suffix) == 1:
                options.add("")
            allow[n] = {k for k in slots if any(text[k] == stem + s + " ends" + tail + "." for s in options)
                        and (not outside or seq[k][0]) and seq[k][0] != "On this path, "
                        and check_path(b, n, m, seq[k][0])}
        choice = assign(ns, slots, [seq[k] for k in slots], allow)
        if not choice:
            return
        answer.append(choice)
        bare.append({n for n, k in choice.items() if k in plain})
    if bare[0] != bare[1]:
        return
    hits = {}
    for n in ns:
        left, right = (pick[n] for pick in answer)
        if t.words[0][left][0] != t.words[1][right][0]:
            return
        hit = t.target, [left, 1], [right, 1]
        if b.reasons[n]:
            if not any(hit in b.conclusions[k][1] for k in b.reasons[n]):
                return
        elif n in targets:
            hits[n] = hit
    if hits:
        return roles, hits, bare[0]


def run(b):
    groups = defaultdict(list)
    for n in b.kind["LoanEnd"]:
        e = b.events[n]
        if not e["place"]["projection"] and e["successor"] and b.rows[n]["lane"] == "normal":
            groups[e["place"]["local"], tuple(e["at"]), tuple(e["successor"])].append(n)
    for (l, _, _), ns in groups.items():
        if (len(ns) > 6 or not b.root(l) or all(b.reasons[n] for n in ns)
                or any(b.rows[n]["rule"] or b.events[n]["loan"] is None for n in ns)):
            continue
        proof = only(part for t, name in anchors(b, l) if (part := match(b, ns, t, name)))
        if not proof:
            continue
        roles, hits, bare = proof
        via = list(dict.fromkeys(j for _, steps in roles.values() for j in steps))
        for n, hit in hits.items():
            descr = roles[n][0]
            what = ("distinct remaining loan" if n in bare else
                    "deref" if descr == " used for dereferencing" else
                    "parameter" if descr.startswith(" used") else "slot")
            b.record([n], [hit], "end identified by reborrow destination, " + what, via=via)
