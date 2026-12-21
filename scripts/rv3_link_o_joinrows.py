"""A possible loan at the end of a multiline expression.

Recover the closing row from a complete HIR for loop or a call whose one
argument joins several paths. Check the normal MIR exit and two histories
of this indexed loan. Its name denotes a resolved local or dereference,
and any named holder is the one that received this particular issuance.
"""
from rv3_borrows import issued
from rv3_boundaries import edges
from rv3_calls import call
from rv3_contact import lane, qualifier, resolved_use
from rv3_end_origins import at_edge, exhaustion, placement, switch
from rv3_link_branch_ends import decision, heading, unique
from rv3_link_call_ends import continuous
from rv3_link_o_alternatives import explicit, labelled
from rv3_link_o_latches import selection
from rv3_link_o_testends import denotation
from rv3_link_o_testlanes import holder
from rv3_link_payloads import agreement
from rv3_link_phases import reservation
from rv3_link_possible import distinct, histories, origin
from rv3_observe import LEND, READS, only, quote
from rv3_paths import loop_result, outcomes, written_row


def exhausted(b, n):
    loop = exhaustion(b, n)
    if not loop or loop[2] >= loop[3] or loop[:4] != loop[6:10]:
        return
    e = b.events[n]
    k = e["at"][0]
    bb = b.blocks[k]
    case = only(outcomes(b, k))
    if not case or case[:2] != ("variant", "None") or not selection(b, case):
        return
    gate = decision(b, *case[2:4])
    step = loop_result(b, case)
    if (not gate or gate[0] != case or step is None or case[3] != k or e["at"] != [k, 0]
            or b.site(step)["callsite"] != b.site(n)["span"]
            or b.site(n)["lowering"] != ["Desugaring(ForLoop)"]):
        return
    # The imaginary edge to the successful arm exists in borrowck MIR.
    # The actual normal exit must instead run to the post-loop block.
    arm = only(j for tag, j in b.blocks[case[2]]["switch"] if tag == "1")
    if (arm is None or arm in (k, e["successor"][0])
            or bb["checked_targets"] != [e["successor"], [arm, 0]]
            or not b.blocks[arm]["real"] or b.blocks[arm]["cleanup"]):
        return
    return loop[3], "After the loop, ", [step, *gate[1]]


def joined(b, arg, j):
    """Each predecessor writes the same temporary from a distinct arm."""
    slot = b.events[j]["place"]["local"]
    k = b.events[j]["at"][0]
    if not b.scratch(slot) or b.events[j]["place"]["projection"] != ["deref"]:
        return
    writes = b.defs[slot]
    if len(writes) < 2 or len(writes) != len(b.pred[k, 0]):
        return
    sites = []
    for w in writes:
        e = b.events[w]
        point = e["at"][0]
        bb = b.blocks[point]
        site = b.site(w)
        if (e["k"] != "Assignment" or e["op"] != "Ref" or e["place"]["projection"]
                or not bb["real"] or bb["cleanup"] or not bb["checked"] or bb["targets"] != [[k, 0]]
                or tuple(bb["end"]) not in b.pred[k, 0] or site["span"] != site["callsite"]
                or site["macros"] or site["lowering"]):
            return
        sites.append(tuple(site["span"]))
    if len(set(sites)) != len(writes) or len({b.events[w]["at"][0] for w in writes}) != len(writes):
        return
    loop = only(h for h in b.d.hir["cycle"] if h[4] == b.owner and h[:4] == arg[:4])
    if loop:
        breaks = [u for u in b.d.hir["jump"] if u[4] == b.owner and u[6:] == (loop[5], "break")]
        if len(breaks) != len(sites) or not all(only(u for u in breaks if
                loop[6] < u[0] < x < y == u[1] < loop[7]) for x, y in sites):
            return
    else:
        legs = [h for h in b.d.hir["leg"] if h[4] == b.owner and h[-1] == "match" and h[7:11] == arg[:4]]
        if len(legs) != len(sites) or {h[:2] for h in legs} != set(sites):
            return
    return list(writes)


def returning(b, n):
    e = b.events[n]
    c = call(b, n)
    if (not c or c.written_position(1) != (1, 1) or c.written[-1] != "call"
            or c.site != b.site(n) or b.events[c.result]["successor"] != e["successor"]
            or c.block["checked_targets"] != c.block["targets"] or c.written[2] >= c.written[3]):
        return
    arg = c.argument(0)
    g = c.args[1]
    a = b.definition(g)
    if (not arg or arg[3] != c.written[3] or a is None or b.site(a) != c.block["arguments"][0]
            or b.events[g]["place"]["projection"] or b.events[g]["k"] != "Move"
            or b.events[a]["at"][0] != e["at"][0] or not b.events[a]["auto_ref"]):
        return
    j = only(b.peers(b.events[a]["at"], LEND))
    if j is None or b.site(j) != b.site(a) or b.events[j]["store"] != b.events[g]["place"]:
        return
    if b.events[j]["k"] == "Reservation":
        p = reservation(b, j)
        if not p or p.invoke.result != c.result or p.store != a or p.move != g:
            return
        trace = list(p.cuts())
    elif issued(b, a) == j and b.events[j]["kind"] == "Shared":
        trace = [j, a, g]
    else:
        return
    defs = joined(b, arg, j)
    if not defs:
        return
    for case in outcomes(b, e["at"][0]):
        choice = decision(b, *case[2:4])
        if not choice or choice[0] != case or not selection(b, case):
            return
        trace.extend(choice[1])
    return c.written[3], "", [*defs, *trace, c.result]


def address(b, i, a, m):
    q = b.events[i]
    p = q["place"]
    v = b.v[p["local"]]
    if explicit(b, i, m):
        return True
    if b.source(i, "span") != m.binding.name or b.site(i)["lowering"] or q["fields"]:
        return False
    ty = v["ty"]
    if p["projection"] == ["deref"] and v["ref"] and not v["immutable_ref"] and b.events[a]["auto_ref"]:
        ty = ty.removeprefix("&mut ")
    elif p["projection"] or q["kind"] != "Shared":
        return False
    return b.v[q["store"]["local"]]["ty"] == ("&" if q["kind"] == "Shared" else "&mut ") + ty


def paired(b, n, peer, t, via, other, tail, subject, *, branch=False):
    """A named mutable address and a distinct two-phase loan end together."""
    m = t.m
    if (not tail or b.site(n) != b.site(peer) or b.events[n]["loan"] == b.events[peer]["loan"]
            or b.events[via[0]]["k"] != "Reservation"
            or not distinct(b, other[0], peer, m, t.words[0][0][0], tail)):
        return
    if branch:
        if (not m.lane or b.d.stroke_lanes.get(m.id) != m.lane
                or any(placement(b, j, m) != "selected branch entry" for j in (peer, n))):
            return

        def context(mark, seq, pos, width):
            return (not pos and width == 2 and seq[0][0].startswith("On each pass where ")
                    and not seq[1][0] and heading(b, peer)(mark, seq, 0, 1)
                    and at_edge(b, n)(mark, seq, 1, 1))
    else:
        if placement(b, peer, m) != "for loop exhaustion" or exhausted(b, peer) != exhausted(b, n):
            return

        def context(mark, seq, pos, width):
            return all(qualifier(b, j)(mark, seq, pos, width) for j in (peer, n))

    loans = [(other[0], tail), (via[0], "")]
    hit = labelled(b, t, loans, subject, context, headed=True)
    if hit and unique(t, hit):
        return hit


def marks(b, n, via, row, head, suffix, pair=None, peer=None):
    i, a = via[:2]
    q = b.events[i]
    mode = "immutable" if q["kind"] == "Shared" else "mutable"
    for t in b.participants[q["place"]["local"]]:
        m = t.m
        if (m.role != "dot" or m.line != row or m.end != row or not m.hit
                or m.endpoints != (m.handle, None) or not b.d.on_branch(m)
                or (head and placement(b, n, m) != "for loop exhaustion")
                or (not head and (not lane(b, n, m) or bool(outcomes(b, b.events[n]["at"][0])) != bool(m.lane)
                                  or m.lane and b.d.stroke_lanes.get(m.id) != m.lane))
                or not (src := denotation(b, i, m)) or not address(b, i, a, m)
                or not distinct(b, i, n, m, head, suffix)):
            continue
        stem = quote(mode + " borrow of " + src)
        if pair:
            other, tail = pair
            if (denotation(b, other[0], m) != src or not address(b, *other[:2], m)
                    or any(len(seq) != 2 for seq in t.words)):
                continue
            if "’s possible " in m.words[0]:
                hit = paired(b, n, peer, t, via, other, tail, mode + " borrow of " + src)
                if agreement(t, hit) == head:
                    yield hit
                continue
            # Two loans of one place. Distinguish the definite one
            # from the possible one, or the named holder from the
            # two-phase loan with no named holder. Cite both clauses.
            if tail:
                first = "possible " + stem + quote(tail)
                long, short = "the checker stops tracking a " + first, "a " + first
            else:
                long = short = "the " + stem
            hit = t.match([long + (r" here\." if tail else r" ends here\."),
                           "The checker stops tracking a possible " + stem + r" here\."],
                          [short + r" ends\.", "A possible " + stem + r" ends\."],
                          context=qualifier(b, n))
        else:
            if any(len(seq) != 1 for seq in t.words):
                continue
            stem = "possible " + stem + quote(suffix)
            hit = t.match(("the" if head else "The") + " checker stops tracking a " + stem + r" here\.",
                          ("a " if head else "A ") + stem + r" ends\.", context=qualifier(b, n))
        if agreement(t, hit) == head and unique(t, hit):
            yield hit


def companion(b, n, i, u):
    e, f = b.events[n], b.events[u]
    if (b.rows[u]["rule"] or b.reasons[u] or f["imaginary"] or f["loan"] is None
            or e["at"] != f["at"] or e["successor"] != f["successor"]):
        return
    j = only(j for j in b.kind["Borrow"] if b.events[j]["loan"] == f["loan"])
    if j is None or not (other := origin(b, j, u)):
        return
    tail = holder(b, j, other[1])
    if (tail is None or b.events[i]["store"] == b.events[j]["store"]
            or (b.events[i]["kind"] == "Shared") != (b.events[j]["kind"] == "Shared")):
        return
    if tail:
        if b.events[i]["k"] == "Reservation" and histories(b, j, u):
            return other, tail
    elif b.events[i]["k"] == "Borrow" and continuous(b, j, u):
        return other, tail


def comparison(b, n, gate):
    """Match the selected if and the tested integer to an iteration of next."""
    condition, (read, test) = gate
    k, to = condition[2:4]
    guards = outcomes(b, to)
    op = b.events[test]
    if (condition[:2] != ("bool", True) or not selection(b, condition)
            or len(guards) != 2 or guards[1] != condition or guards[0][:2] != ("variant", "Some")
            or not selection(b, guards[0]) or op["op"] != "Operator" or op["operator"] != "Eq"
            or b.definition(read) != test or b.site(n) != b.site(test) or b.site(test) != b.site(read)):
        return
    step = loop_result(b, guards[0])
    some = decision(b, *guards[0][2:4])
    arg = only(b.peers(op["at"], READS))
    if step is None or not some or some[0] != guards[0] or arg is None:
        return
    span = tuple(b.site(n)["span"])
    eq = only(h for h in b.d.hir["operation"] if h[4] == b.owner and h[:2] == span and h[-1] == "binary")
    if (not eq or b.d.source[eq[7]:eq[10]].strip() != b"=="
            or not only(h for h in b.d.hir["literal"] if h[4] == b.owner and h[:4] == eq[10:14])):
        return
    leg = only(h for h in b.d.hir["leg"] if h[4] == b.owner and h[-1] == "if"
               and h[11:15] == eq[:4] and h[7:11] in b.d.hir["if"])
    if not leg or not only(h for h in b.d.hir["cycle"] if h[4] == b.owner and h[0] < leg[7] < leg[8] < h[1]
                           and h[:2] == tuple(b.site(step)["callsite"])):
        return
    move = b.events[arg]
    store = b.definition(arg)
    if (move["k"] != "Move" or not move["move_out"] or move["ordinal"] or move["place"]["projection"]
            or move["op"] != "Operator" or not move["copy_type"] or b.site(arg) != b.site(n)
            or store is None or b.events[store]["op"] != "Use"):
        return
    src = only(b.peers(b.events[store]["at"], READS))
    if src is None or b.site(src) != b.site(store):
        return
    copy = b.events[src]
    l = copy["place"]["local"]
    init = only(b.defs[l])
    if (copy["k"] != "Copy" or copy["op"] != "Use" or copy["place"]["projection"] or not copy["copy_type"]
            or copy["type"] != move["type"] or b.v[l]["ty"] != copy["type"] or not b.root(l)
            or b.site(src)["macros"] or b.site(src)["lowering"] or b.site(src)["span"] != b.site(src)["callsite"]
            or tuple(b.site(src)["span"]) != eq[6:8] or not resolved_use(b, l, list(eq[6:8]), True)
            or init is None or b.events[init]["at"][0] != guards[0][3] or b.events[init]["op"] != "Use"
            or b.events[init]["place"]["projection"] or not b.reaches(init, src)):
        return
    item = only(b.peers(b.events[init]["at"], READS))
    if item is None:
        return
    value = b.events[item]
    expected = dict(local=b.events[step]["place"]["local"], projection=[{"downcast": 1}, {"field": 0}])
    if (value["k"] == "Copy" and value["place"] == expected and value["fields"] == ["0"]
            and value["op"] == "Use" and value["type"] == copy["type"] and value["copy_type"]
            and b.reaches(step, item)):
        return f"{leg[5]}.{leg[6]}", [arg, store, src, init, item, step, *some[1]]


def selected(b, n, e, targets):
    """The same pair can also end on one actual loop branch."""
    i = only(j for j in b.kind["Reservation"] if b.events[j]["loan"] == e["loan"])
    if (i is None or not (via := origin(b, i, n)) or not histories(b, i, n)
            or holder(b, i, via[1]) != ""):
        return
    row = written_row(b, n)
    peer = only(j for j in b.kind["LoanEnd"] if j != n and b.events[j]["place"] == e["place"]
                and written_row(b, j) == row)
    if peer is None or not (pair := companion(b, n, i, peer)) or not switch(b, peer):
        return
    other, tail = pair
    gate = decision(b, e["at"][0], e["successor"][0])
    if not gate or not (proof := comparison(b, n, gate)):
        return
    branch, flow = proof
    hits = []
    for t in targets:
        m = t.m
        if (not m.hit or m.line != row or m.end != row or m.lane != branch or not b.d.on_branch(m)
                or m.endpoints != (m.handle, None) or any(len(seq) != 2 for seq in t.words)
                or not (src := denotation(b, i, m)) or denotation(b, other[0], m) != src
                or not address(b, i, via[1], m) or not address(b, *other[:2], m)):
            continue
        subject = "mutable borrow of " + src
        hit = paired(b, n, peer, t, via, other, tail, subject, branch=True)
        if hit:
            hits.append(hit)
    if hit := only(hits):
        b.record([peer, n], [hit], "named and reserved loans at the selected loop branch",
                 via=other + gate[1] + via + flow)


def run(b):
    for n in b.kind["LoanEnd"]:
        e = b.events[n]
        k = e["at"][0]
        bb = b.blocks[k]
        loc = b.site(n)
        l = e["place"]["local"]
        if (e["loan"] is None or e["imaginary"] or b.rows[n]["rule"] or b.reasons[n] or not b.root(l)
                or bb["end"] != e["at"] or not bb["real"] or not bb["checked"] or bb["cleanup"]
                or loc["span"] != loc["callsite"] or loc["macros"]):
            continue
        targets = [t for t in b.participants[l] if t.m.role == "dot" and "stops tracking " in t.m.words[0]
                   and "possible " in t.m.words[0]]
        if not targets:
            continue
        if switch(b, n) and not loc["lowering"]:
            labelled_targets = [t for t in targets if "’s possible " in t.m.words[0]]
            if labelled_targets:
                selected(b, n, e, labelled_targets)
            continue
        if (not any(t.m.line > written_row(b, n) for t in targets)
                or edges(b, e["at"]) != [tuple(e["successor"])]):
            continue
        target = exhausted(b, n) if loc["lowering"] else returning(b, n)
        if not target:
            continue
        row, head, trace = target
        i = only(j for j in b.kind["Borrow"] + b.kind["Reservation"] if b.events[j]["loan"] == e["loan"])
        if (i is None or not (via := origin(b, i, n)) or not histories(b, i, n)
                or (suffix := holder(b, i, via[1])) is None):
            continue
        peers = [j for j in b.kind["LoanEnd"] if j != n and b.events[j]["place"] == e["place"]
                 and written_row(b, j) == written_row(b, n)]
        pair = None
        if peers:
            if len(peers) != 1 or not head or suffix or not (pair := companion(b, n, i, peers[0])):
                continue
            trace.extend(pair[0])
        elif b.events[i]["k"] != "Borrow":
            continue
        hit = only(marks(b, n, via, row, head, suffix, pair, only(peers)))
        if hit:
            what = "loop exhaustion" if head else "return from a call with a joined argument"
            why = "two distinct loans at " if pair else "possible loan at "
            b.record([n, *peers], [hit], why + what, via=via + trace, rows={row: what})
