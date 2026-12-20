"""A parameter used on exactly one side of a two-way decision.

The caption states both outcomes. Check the skipped edge against both
boundary records and the other edge against a real use of the same
entry value. Do not claim the use itself from this switch-row caption.
"""
from rv3_arguments import sole
from rv3_borrows import erased, issued
from rv3_boundaries import edges, paired_caller, peer, related_input
from rv3_calls import call
from rv3_contact import anchors, on_site, resolved_use
from rv3_link_index_receivers import same_loan
from rv3_link_issuance import reference
from rv3_observe import LEND, READS, only
from rv3_paths import check_path, direct_outcome, outcomes
from rv3_transfers import using


def tested_length(b, d):
    w = b.events[d]
    j = only(b.peers(w["at"], READS))
    if (w["operator"] != "Gt" or not isinstance(w["usize"], int) or j is None
            or b.events[j]["op"] != "Operator" or b.events[j]["ordinal"] != 0
            or not b.events[j]["copy_type"] or b.events[j]["place"]["projection"]
            or b.events[j]["type"] != "usize" or b.site(j) != b.site(d)):
        return
    n = b.definition(j)
    if n is None or sole(b, n) != j:
        return
    c = call(b, n)
    if (not c or c.result != n or set(c.args) != {1} or not c.written or c.written[-1] != "method"
            or b.events[n]["callee"] != "std::string::String::len" or b.events[n]["type"] != "usize"
            or b.events[n]["successor"] != [w["at"][0], 0]):
        return
    a = b.definition(c.args[1])
    i = issued(b, a) if a is not None else None
    if i is None or reference(b, i) != a or sole(b, a) != c.args[1]:
        return
    e = b.events[i]
    l = e["place"]["local"]
    test = only(u for u in b.d.hir["operation"] if u[4] == b.owner and u[-1] == "binary"
                and list(u[:2]) == b.site(d)["span"] and u[6:8] == c.written[:2])
    if (not test or not only(u for u in b.d.hir["literal"] if u[4] == b.owner and u[:2] == test[10:12])
            or e["place"]["projection"] or e["kind"] != "Shared" or not same_loan(b, e)
            or b.v[l]["ty"] != "std::string::String" or b.events[n]["place"]["projection"]
            or not resolved_use(b, l, b.site(i)["span"], True)
            or b.site(i) != c.block["arguments"][0] or b.site(n)["span"] != list(c.written[:2])
            or b.source(n) != b.root(l)+".len()" or b.source(d) != b.source(n)+" > "+str(w["usize"])):
        return
    return b.source(d), [j, n, c.args[1], a, i]


def condition(b, n):
    e = b.events[n]
    k = e["at"][0]
    blk = b.blocks[k]
    site = b.site(n)
    r = only(b.peers(e["at"], READS))
    if r is None or b.site(r) != site or site["macros"] or site["lowering"] or site["span"] != site["callsite"]:
        return
    read = b.events[r]
    p = read["place"]
    if (p != blk["tested"] or p["projection"] or read["op"] != "SwitchInt" or read["ordinal"]
            or not read["copy_type"] or read["type"] != "bool" or read["fields"]):
        return
    a, z = site["span"]
    if read["k"] == "Copy" and not read["move_out"]:
        # In a custom MIR body the switch can test the parameter
        # directly and the instruction's span covers the whole match.
        l = p["local"]
        h = only(u for u in b.d.hir["use"] if u[4] == b.owner and a < u[0] < u[1] < z
                 and b.d.source[a:u[0]].strip() == b"match")
        if (h and b.v[l]["arg"] and not b.defs[l] and h[-1] == b.root(l)
                and h[2] == h[3] == site["line"] and resolved_use(b, l, list(h[:2]), True)
                and only(u for u in b.d.hir["match"] if u[:2] == (a, z))):
            return (b.root(l), [r], False)
        return
    d = b.definition(r)
    if (read["k"] != "Move" or not read["move_out"] or d is None or sole(b, d) != r
            or b.defs[p["local"]] != [d] or not b.scratch(p["local"]) or b.site(d) != site):
        return
    w = b.events[d]
    if (w["k"] != "Assignment" or w["place"] != p or w["at"][0] != k or w["type"] != "bool"
            or w["fields"] or w["successor"] is not None or w["auto_ref"]):
        return
    if w["op"] == "Operator":
        if result := tested_length(b, d):
            return result[0], [r, d, *result[1]], True
        return
    j = using(b, d)
    if j is None or w["op"] != "Use" or b.site(j) != site:
        return
    f = b.events[j]
    l = f["place"]["local"]
    if (f["k"] == "Copy" and f["copy_type"] and not f["move_out"] and not f["place"]["projection"]
            and f["type"] == b.v[l]["ty"] == "bool" and b.source(j) == b.root(l)
            and resolved_use(b, l, site["span"], True) and only(u for u in b.d.hir["use"]
                if u[4] == b.owner and u[:2] == (a, z) and u[-1] == b.root(l))):
        return b.root(l), [r, d, j], False


def accesses(b, l, start):
    """Conservatively collect all direct accesses after entering an arm."""
    todo, seen = [start], set()
    while todo:
        k = todo.pop()
        if k in seen:
            continue
        seen.add(k)
        todo.extend(j for j, _ in edges(b, b.blocks[k]["end"]))
    kinds = LEND | READS | {"ReferentWrite", "Assignment", "CallResult"}
    return [i for i, e in enumerate(b.events) if e["place"]["local"] == l
            and e["k"] in kinds and e["at"][0] in seen]


def split(b, n):
    e = b.events[n]
    k = e["at"][0]
    block = b.blocks[k]
    l = e["place"]["local"]
    v = b.v[l]
    if (e["imaginary"] or not e["successor"] or e["place"]["projection"] or block["end"] != e["at"]
            or not v["ref"] or not v["immutable_ref"] or not v["arg"] or v["guard_ref"]
            or not v["copy_type"] or b.defs[l] or not b.root(l) or outcomes(b, k)
            or len(block["targets"]) != 2 or block["targets"] != block["checked_targets"]
            or len(block.get("switch") or []) != 1 or block.get("invalid")
            or peer(b, n, "ReferenceBranch") != n):
        return
    parameter = only(i for i in b.kind["Parameter"] if b.events[i]["place"] == e["place"])
    boundary = peer(b, n, "CallerBoundary")
    if (parameter is None or boundary is None or b.site(boundary) != b.site(n)
            or b.events[boundary] != dict(e, k="CallerBoundary")):
        return
    skip, j = e["successor"]
    other = only(q for q in edges(b, e["at"]) if q != (skip, j))
    outcome = direct_outcome(b, k, skip)
    if (not other or j or other[1] or not outcome or outcome[0] != "bool"
            or direct_outcome(b, k, other[0]) != ("bool", not outcome[1], k, other[0], None)
            or any(b.pred.get(s) != {tuple(e["at"])} for s in (other, (skip, 0)))
            or accesses(b, l, skip)):
        return
    read = only(accesses(b, l, other[0]))
    if read is None:
        return
    u = b.events[read]
    end = only(b.peers(u["at"], "ReferenceLastUse", e["place"]))
    if (end is None or u["at"][0] != other[0] or u["fields"] or b.events[end]["also_defines"]
            or b.site(end) != b.site(read) or b.site(end)["macros"] or b.site(end)["lowering"]
            or b.site(end)["span"] != b.site(end)["callsite"] or related_input(b, end) != [read]
            or ("bool", not outcome[1], k, other[0], None) not in outcomes(b, other[0])):
        return
    last = paired_caller(b, end)
    if (last is None or b.events[last]["imaginary"] or b.site(last) != b.site(end)
            or b.rows[end]["lane"] != "normal"):
        return
    if u["k"] == "Copy":
        if u["place"] != e["place"] or not u["copy_type"] or u["move_out"] or erased(u["type"]) != v["ty"]:
            return
    elif (u["k"] != "Borrow" or u["kind"] != "Shared" or u["place"]["projection"] != ["deref"]
          or not same_loan(b, u) or reference(b, read) is None):
        return
    return boundary, outcome[1], [parameter, read, end, last]


def proof(b, n, boundary, skips, read, details):
    e = b.events[n]
    l = e["place"]["local"]
    test, _, comparison = details
    a, z = b.site(read)["span"]
    u = only(u for u in b.d.hir["use"] if u[4] == b.owner and a <= u[0] < u[1] <= z
             and u[-1] == b.root(l))
    if not u or not resolved_use(b, l, list(u[:2]), True):
        return
    for t, name in anchors(b, l):
        m = t.m
        key = m.binding
        if (m.lane or m.line != m.end or name != b.root(l) or not key
                or m.endpoints != (m.handle, None) or m.symbols[1] or m.symbols[0].partition("@")[0] != name
                or not on_site(b, n, m) or not on_site(b, boundary, m) or not check_path(b, n, m, "")
                or u[5:7] != (key.start, key.stop) or b.d.chosen.get(m.handle) != key
                or not {u[:2], u[5:7]} <= b.d.tokens[m.handle]):
            continue
        def when(value):
            if comparison:
                return test if value else "("+test+") is false"
            return test+" is "+str(value).lower()
        case = when(not skips)
        ex = f"The arm taken when {case} uses {name} directly, while the other arm skips that use."
        br = [f"Direct use of {name} when {case}.", f"No such use when {when(skips)}."]
        if t.words[0] == [("", ex)] and t.words[1] == [("", x) for x in br]:
            return t.target, [0, 1], [0, 2]


def skipped_uses(b):
    for n in b.kind["ReferenceBranch"]:
        if b.reasons[n] or b.rows[n]["rule"] or not (parts := split(b, n)):
            continue
        caller, skips, evidence = parts
        if b.reasons[caller] or b.rows[caller]["rule"] or not (test := condition(b, n)):
            continue
        if hit := proof(b, n, caller, skips, evidence[1], test):
            b.record([n, caller], [hit], "caller reference unused on this switch edge",
                     via=[*test[1], *evidence])
