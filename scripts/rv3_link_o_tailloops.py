"""A labelled loop is itself the tail expression.

Two let-else failures and a final format call all write the function
result. Each local comes into existence at a different stage. Follow
each applicable route from the last switch to the destructor. Only
the moves into the return slot may remove a whole value.
"""
from rv3_borrows import formatting_macro, issued, macro_call
from rv3_contact import resolved_use
from rv3_inventory import loc
from rv3_link_branch_ends import decision
from rv3_link_call_ends import continuous
from rv3_link_jumps import destination, identified, normal
from rv3_link_o_breakflags import consistent
from rv3_link_o_breakparts import result
from rv3_link_o_breaksites import STRING, formatted
from rv3_link_o_fallthrough import source
from rv3_link_o_latches import selection
from rv3_link_o_questionends import attached
from rv3_link_o_residualdrops import destruction
from rv3_link_o_returnflags import flagged
from rv3_link_o_tempends import checked
from rv3_link_reused_fields import read
from rv3_observe import only
from rv3_paths import outcomes
from rv3_scope_exits import forced
from rv3_transfers import noncopy, payload, using


def option(b, case, other, failure):
    if (case[:2] != ("variant", "Some") or other[:2] != ("variant", "None")
            or case[2] != other[2] or case[4] != other[4] or not selection(b, case) or not selection(b, other)):
        return
    _, _, k, yes, j = case
    take = decision(b, k, yes)
    skip = decision(b, k, other[3])
    if not take or not skip or take[0] != case or skip[0] != other or take[1] != skip[1]:
        return
    test, value = take[1]
    init = only(h for h in b.d.hir["initializer"] if h[4:] == failure[4:])
    p = b.events[value]["input"]
    if (not init or value != j or not p or p["projection"]
            or b.v[p["local"]]["ty"] != f"std::option::Option<{STRING}>"
            or tuple(b.site(test)["span"]) != init[10:12] or tuple(b.site(value)["span"]) != init[:2]
            or any(b.site(i)["macros"] or b.site(i)["lowering"] or b.site(i)["span"] != b.site(i)["callsite"]
                   for i in (test, value)) or failure[6:14] not in b.d.hir["let"]
            or failure[:4] not in b.d.hir["block"]):
        return
    prior = source(b, value)
    # The checked Some edge has an extra imaginary edge into its own
    # failure block. Execution takes only the payload transfer.
    bb = b.blocks[yes]
    edge = only(bb["targets"])
    if (prior is None or not edge or edge[1] or not bb["checked"] or bb["end"] != [yes, 0]
            or bb["checked_targets"] != [edge, [other[3], 0]]
            or b.sites[loc(bb["end"])]["span"] != b.site(test)["span"] or not checked(b, edge[0])):
        return
    m = only(i for i in b.kind["Move"] if b.events[i]["at"][0] == edge[0]
             and b.events[i]["place"] == dict(local=p["local"], projection=[dict(downcast=1), dict(field=0)]))
    if m is None or not noncopy(b.events[m]) or not (item := payload(b, m)) or item[:2] != (case, 0):
        return
    w = only(b.peers(b.events[m]["at"], "Assignment"))
    if w is None or using(b, w) != m:
        return
    place = b.events[w]["place"]
    v = b.v[place["local"]]
    if (not place["projection"] and v["user"] and v["pattern"] == b.site(test)
            and v["source"] == b.site(w) == b.site(m) and b.events[m]["type"] == b.events[w]["type"] == STRING
            and only(b.defs[place["local"]]) == w and init[10] < b.site(w)["span"][0] < b.site(w)["span"][1] < init[11]):
        return w, [*prior, test, value, m, w]


def argument(b, w, create):
    p = b.events[w]["place"]
    i = only(i for i in b.users[p["local"]] if b.events[i]["k"] == "Borrow")
    if (i is None or b.events[i]["place"] != p or formatting_macro(b, i) != macro_call(b, create)
            or not resolved_use(b, p["local"], b.site(i)["span"], True) or not b.reaches(w, i)):
        return
    store = only(b.peers(b.events[i]["at"], "Assignment", b.events[i]["store"]))
    e = b.events[create]
    end = only(n for n in b.peers(e["at"], "LoanEnd", p) if b.events[n]["successor"] == e["successor"]
               and macro_call(b, n) == macro_call(b, create) and continuous(b, i, n))
    if store is not None and issued(b, store) == i and end is not None:
        return i, store, end


def plans(b, loop, jumps, writes):
    if (len(writes) != 3 or len(jumps) != 3 or loop[:4] not in b.d.hir["tail"]
            or not only(h for h in b.d.hir["body"] if h[4] == b.owner and h[0] < loop[0] < loop[1] < h[1])
            or loop[:4] not in b.d.hir["loop"]):
        return
    via, arms, moved = [], [], []
    for jp, i in zip(jumps, writes, strict=True):
        e = b.events[i]
        a, z = b.site(i)["callsite"]
        if (jp[-1] != "break" or jp[2] != jp[3] or not jp[0] < a < z == jp[1]
                or b.d.hir["exits"].count(jp[:4] + loop[:4]) != 1 or e["type"] != STRING
                or e["place"] != dict(local=0, projection=[]) or not checked(b, e["at"][0])):
            return
        via.append(i)
        arms.append(outcomes(b, e["at"][0]))
        if i == writes[-1]:
            break
        move = using(b, i)
        if (move is None or result(b, i, move) != [i, move] or b.events[move]["place"]["projection"]
                or not resolved_use(b, b.events[move]["place"]["local"], b.site(move)["span"], True)):
            return
        moved.append(b.events[move]["place"])
        via.append(move)
    if (list(map(len, arms)) != [1, 2, 2] or arms[1][0] != arms[2][0]
            or not (made := formatted(b, writes[2]))):
        return
    via.extend(made)
    tests = []
    for jp, yes, no, ret in zip(jumps[:2], arms[2], (arms[0][0], arms[1][1]), writes[:2], strict=True):
        fail = only(h for h in b.d.hir["failure"] if h[4] == b.owner and h[0] < jp[0] < jp[1] < h[1])
        if not fail or not (match := option(b, yes, no, fail)) or not forced(b, no[3], b.events[ret]["at"][0]):
            return
        w, facts = match
        addr = argument(b, w, made[0])
        if not addr:
            return
        via.extend([*facts, *addr])
        tests.append(w)
    fallback = only(b.defs[moved[0]["local"]])
    if (fallback is None or not only(h for h in b.d.hir["initializer"] if h[4] == b.owner
                                     and h[:2] == tuple(b.site(fallback)["span"])
                                     and h[10:12] == tuple(b.v[moved[0]["local"]]["source"]["span"]))
            or b.site(fallback)["macros"] or b.site(fallback)["lowering"]
            or b.site(fallback)["span"] != b.site(fallback)["callsite"]
            or b.events[fallback]["place"] != moved[0] or b.events[fallback]["type"] != STRING
            or b.events[fallback]["k"] != "CallResult" or not checked(b, b.events[fallback]["at"][0])
            or b.events[tests[0]]["place"] != moved[1] or not forced(b, arms[2][0][3], arms[2][1][2])
            or not forced(b, arms[2][1][3], b.events[writes[-1]]["at"][0])):
        return
    via.append(fallback)
    # Position in this list is the first exit at which the binding
    # exists. The first two are moved into the result on that exit.
    return [fallback, *tests], [cases[-1] for cases in arms], via


def intact(b, e, tests, writes, live):
    """The last decision of each applicable exit identifies a distinct
    route to this site. Check all intermediate joins in the export.
    """
    histories = {}
    for case, w in zip(tests, writes, strict=True):
        path = [case[2], case[3]]
        while path[-1] != e["at"][0]:
            k = path[-1]
            edge = only(normal(b, k))
            # option() verified the extra borrowck edge for Some.
            if (not edge or edge[1] or edge[0] in path
                    or not checked(b, k) and not (k == case[3] and case[1] == "Some")):
                return False
            path.append(edge[0])
        if b.events[w]["at"][0] not in path[1:-1]:
            return False
        for j in range(len(path)-1):
            histories.setdefault(tuple(path[j:]), set()).add(w in live)
    return consistent(b, e, histories)


def witnesses(b, l, jp, role, final):
    for t in b.participants[l]:
        m = t.m
        if (m.line != jp[2] or not m.hit or m.lane or not b.d.on_branch(m) or b.d.stroke_lanes.get(m.id)
                or not identified(b, l, m) or not (label := attached(b, l, m)) or m.symbols != (label, "")
                or not any(s.handle == m.handle and s.role == "line" and not s.lane
                           and s.line < m.line == s.end for s, _ in b.d.strokes)):
            continue
        head = "When both tests match Some, " if final else "When matching Some then None, "
        long, brief = [], []
        if role == 2:
            long.append(f"format! borrows {label} immutably for formatting.")
            brief.append(f"format! borrows {label} immutably.")
        if role:
            term = ("The" if role == 2 else "the") + f" immutable borrow of {label} ends"
            long.append(term + " when the call in format! returns.")
            brief.append(term + " on return in format!.")
        if role == 2:
            close = label + " goes out of scope."
            long.extend([close, "Its resource is dropped."])
            brief.extend([close, "Resource dropped."])
        else:
            long.append(label + "’s resource is dropped when the function returns.")
            brief.append(label + " dropped on return.")
        if hit := read(t, head, long, brief):
            yield hit


def claim(b, loop, jumps, writes, role, w, tests, graph):
    p = b.events[w]["place"]
    l = p["local"]
    n = only(j for j in b.users[l] if b.events[j]["k"] == "DropSite")
    if n is None or b.rows[n]["rule"] or b.reasons[n]:
        return
    e = b.events[n]
    if (e["place"] != p or e["replace"] or b.site(n)["span"][1] != loop[1] or not checked(b, e["at"][0])
            or b.v[l]["ty"] != STRING or any(destination(b, n, jp) != loop for jp in jumps[role:])
            or any(not b.reaches(w, i) for i in writes[role:])):
        return
    if role == 2:
        kept = destruction(b, n)
        if not kept or not b.reaches(w, n):
            return
        keys = [n, *kept]
        first = role
    else:
        runtime = flagged(b, n, graph)
        move = only(j for j in b.users[l] if b.events[j]["k"] == "Move")
        if (runtime is None or move is None or move != using(b, writes[role])
                or b.events[runtime]["fields"] or b.events[runtime]["runtime"] != [b.events[runtime]["guard"]["on"], 0]):
            return
        keys = [n, runtime]
        first = role + 1
    if not intact(b, e, tests[role:], writes[role:], writes[first:]):
        return
    hits, rows = [], {}
    for jp in jumps[first:]:
        hit = only(witnesses(b, l, jp, role, jp == jumps[-1]))
        if not hit or jp[2] in rows:
            return
        hits.append(hit)
        rows[jp[2]] = "loop break writes the function result on this path"
    return keys, hits, rows


def run(b):
    if len(b.defs[0]) != 3 or not b.kind["DropSite"]:
        return
    loop = only(h for h in b.d.hir["cycle"] if h[4] == b.owner and h[:4] in b.d.hir["tail"])
    if not loop:
        return
    jumps = sorted(h for h in b.d.hir["jump"] if h[4] == b.owner and h[6] == loop[5])
    writes = sorted(b.defs[0], key=lambda i: b.site(i)["callsite"])
    plan = plans(b, loop, jumps, writes)
    if not plan:
        return
    starts, tests, via = plan
    graph = {g["bb"]: g for g in b.raw["runtime_graph"]}
    if (len(graph) != len(b.raw["runtime_graph"]) or any(k not in graph for g in graph.values() for k in g["targets"])):
        return
    for role, w in enumerate(starts):
        proof = claim(b, loop, jumps, writes, role, w, tests, graph)
        if proof:
            keys, hits, rows = proof
            b.record(keys, hits, "intact on each applicable break from the tail loop", via=via, rows=rows)
