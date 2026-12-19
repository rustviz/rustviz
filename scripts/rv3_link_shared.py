"""Shared inputs and the exits of the original lender.

An unindexed immutable reborrow can supply a method input. Its end
remains C10. A separate, indexed loan can actually free the lender at
a switch on one route and on a later return along the other route.
"""
from collections import defaultdict

from rv3_arguments import sole
from rv3_borrows import edge_matches, erased, issued, issue_store
from rv3_calls import call
from rv3_contact import access_name, anchors, on_site, resolved_use
from rv3_inventory import region_points
from rv3_link_issuance import paired, reference, subject
from rv3_link_phases import input_call
from rv3_observe import only, quote
from rv3_paths import backward, direct_outcome, written_row


def shared_argument(b, i):
    """Read a single shared reborrow of a named reference, used once."""
    e = b.events[i]
    p = e["place"]
    if (e["kind"] != "Shared" or p["projection"] != ["deref"]
            or not b.root(p["local"]) or not b.v[p["local"]]["ref"]):
        return
    a = reference(b, i)
    if a is None:
        return
    n = sole(b, a, {"Move"})
    if n is None:
        return
    move = b.events[n]
    if (not move["copy_type"] or not move["move_out"] or move["type"] != b.events[a]["type"]
            or move["place"] != e["store"] or b.definition(n) != a):
        return
    return a, n


def retires(b, i, c):
    end = only(n for n in b.peers(c.block["end"], "LoanEnd", b.events[i]["place"])
               if b.events[n]["successor"] == b.events[c.result]["successor"]
               and edge_matches(b, i, n))
    if end is None:
        return
    issue = b.events[i]
    if issue["loan"] is None:
        # Either point may be listed first, including on a back edge.
        points = set(region_points(b.raw["inferred"].get(str(issue["region"]), "")))
        if tuple(c.block["end"]) not in points or tuple(b.events[end]["successor"]) in points:
            return
    return end


def receiver(b, i, a, n, c):
    if (not c.block.get("method") or c.written[-1] != "method" or c.target() != c.function
            or c.args.get(1) != n or not b.events[a]["auto_ref"]):
        return
    end = retires(b, i, c)
    if end is None:
        return
    l = b.events[i]["place"]["local"]
    x, y = b.site(i)["span"]
    # The start and the named return are a single contiguous receipt.
    # A later issue inside a conditional arm cannot be its receiver.
    if any(leg[4] == b.owner and leg[0] <= x < y <= leg[1] for leg in b.d.hir["leg"]):
        return
    for t in b.participants[l]:
        m = t.m
        if m.lane or not on_site(b, n, m) or not (label := subject(b, i, m)):
            continue
        if label != "*" + m.column:
            continue
        if only(r for r in b.d.hir["application"]
                if r[4] == b.owner and r[8] == m.line and r[-1] == "method"
                and b.d.source[r[6]:r[7]].decode() == c.function) != c.written:
            continue
        stem = f"The immutable reborrow through {m.column} ends"
        hit = t.match(
            [quote(f"The immutable borrow of {label} starts here."),
             quote(f"{stem} when {c.function} returns.")],
            [quote(f"{label} borrowed (immutable)."),
             quote(f"{stem} on return from {c.function}.")],
            context=lambda m, seq, j, w: not any(p for p, _ in seq[j:j+w]))
        if hit:
            missing = [j for j in (i, a, n, end) if not b.rows[j]["rule"] and not b.reasons[j]]
            if missing:
                b.record(missing, [hit], "shared reborrow through named method return",
                         via=[j for j in (i, a, n, c.result, end) if j not in missing])
            return


def slice_input(b, i, a, n):
    """&String to &str for the exact argument named in the slice caption."""
    conv = call(b, n)
    e = b.events[i]
    l = e["place"]["local"]
    span = b.site(i)["span"]
    if (not conv or conv.block.get("call_source") != "OverloadedOperator"
            or conv.block["callee"] != "std::ops::Deref::deref" or not conv.block.get("method")
            or conv.args != {1:n} or len(conv.block["arguments"]) != 1
            or conv.block["arguments"][0]["span"] != span or conv.site["span"] != span
            or conv.block["arguments"][0]["callsite"] != span or conv.site["callsite"] != span
            or conv.site["macros"] or b.v[e["store"]["local"]]["ty"] != "&std::string::String"):
        return
    result = b.events[conv.result]
    tmp = result["place"]["local"]
    if (b.v[tmp]["ty"] != "&str" or erased(result["type"]) != "&str"
            or not b.v[tmp]["immutable_ref"] or not b.v[tmp]["copy_type"]):
        return
    j = sole(b, conv.result, {"Borrow"})
    if (j is None or b.events[j]["place"] != dict(local=tmp, projection=["deref"])
            or b.events[j]["kind"] != "Shared" or b.site(j)["span"] != span):
        return
    stage = reference(b, j)
    if stage is None or b.v[b.events[j]["store"]["local"]]["ty"] != "&str":
        return
    use = sole(b, stage, {"Move"})
    if use is None or not b.events[use]["move_out"] or not b.events[use]["copy_type"]:
        return
    c = input_call(b, stage, use)
    if (not c or c.written[-1] != "method" or not c.block.get("method")
            or c.target() != c.function or c.args.get(2) != use or len(c.block["arguments"]) != 2):
        return
    ends = [retires(b, k, c) for k in (i, j)]
    if None in ends:
        return
    for t in b.participants[l]:
        m = t.m
        if not on_site(b, use, m) or not (label := subject(b, i, m)):
            continue
        hit = paired(b, i, t, quote(f"{c.function} reborrows the slice from {label} immutably."),
                     "[Ii]" + quote(f"mmutable reborrow of the slice from {label} for {c.function}."))
        if hit:
            b.record([n, conv.result], [hit], "String reference supplied for the borrowed str slice",
                     via=[i, a, j, stage, use, c.result, *ends])
            return


def last_call(b, switch, start, end, place):
    """One normal path, with a last direct reborrow that feeds the call."""
    k = start
    prev = b.blocks[switch]["end"]
    y = b.events[end]
    visited = set()
    while k not in visited:
        block = b.blocks[k]
        if (not block["real"] or block["cleanup"] or block.get("invalid")
                or b.pred.get((k, 0)) != {tuple(prev)}):
            return
        visited.add(k)
        target = only(dst for dst in block["targets"] if not b.blocks[dst[0]]["cleanup"])
        if not target or target[1] != 0:
            return
        if block["end"] == y["at"]:
            if target != y["successor"] or backward(b, k, switch) != start:
                return
            break
        prev = block["end"]
        k = target[0]
    else:
        return
    last = only(t for t in b.kind["ReferenceLastUse"] if b.events[t]["place"] == place
                and b.events[t]["at"][0] in visited and not b.events[t]["also_defines"])
    if last is None:
        return
    i = only(b.peers(b.events[last]["at"], "Borrow", dict(place, projection=["deref"])))
    if i is None or not (steps := shared_argument(b, i)):
        return
    a, n = steps
    c = call(b, end)
    if (not c or not c.written or c.site["macros"] or c.function not in c.names()
            or b.events[c.result]["successor"] != y["successor"] or retires(b, i, c) is None):
        return
    from rv3_lending import receiver_chain
    trace = receiver_chain(b, i, a)
    if trace and trace[0].result == c.result and n in trace[2]:
        return [last, *trace[2], c.result]


def common_end(b, i, ends):
    e = b.events[i]
    p = e["place"]
    holder = e["store"]
    l = p["local"]
    dst = holder["local"]
    if (e["kind"] != "Shared" or p["projection"] or holder["projection"]
            or not b.root(l) or not b.root(dst) or not b.v[dst]["immutable_ref"]):
        return
    a = issue_store(b, i)
    if (a is None or issued(b, a) != i or not resolved_use(b, l, b.site(i)["span"], False)
            or b.v[dst]["ty"] != "&" + b.v[l]["ty"]
            or tuple(e["at"]) not in region_points(b.raw["indexed"].get(str(e["region"]), ""))
            or not all(edge_matches(b, i, n) and b.reaches(a, n) for n in ends)):
        return
    test = only(n for n in ends if b.blocks[b.events[n]["at"][0]].get("switch"))
    if test is None:
        return
    other = next(n for n in ends if n != test)
    cut = b.events[test]
    switch = cut["at"][0]
    block = b.blocks[switch]
    if (cut["at"] != block["end"] or len(block["targets"]) != 2 or block.get("invalid")
            or cut["successor"] not in block["targets"] or cut["successor"][1] != 0):
        return
    to = only(dst[0] for dst in block["targets"] if dst != cut["successor"] and dst[1] == 0)
    if to is None:
        return
    cases = [direct_outcome(b, switch, k) for k in (cut["successor"][0], to)]
    if not all(cases) or {x[:2] for x in cases} != {("bool", True), ("bool", False)}:
        return
    branch = only(j for j in b.peers(cut["at"], "ReferenceBranch", holder)
                  if not b.events[j]["imaginary"] and b.events[j]["successor"] == cut["successor"])
    if branch is None or not (call_route := last_call(b, switch, to, other, holder)):
        return
    name = only({label for _, label in anchors(b, dst)})
    if not name:
        return
    for t, label in anchors(b, l):
        m = t.m
        if (m.lane or not all(on_site(b, j, m) for j in ends) or m.end != m.line
                or m.endpoints != (m.handle, None) or access_name(b, i, m) != label):
            continue
        stem = f"The immutable borrow of {label} created for {name} ends"
        hit = t.match(quote(stem + " here on both paths."), quote(stem + " on both paths."),
                      context=lambda m, seq, j, w: not seq[j][0])
        if hit:
            b.record(ends, [hit], "one lender released at the test or the last call",
                     via=[i, a, branch, *call_route])
            return


def shared(b):
    by_loan = defaultdict(list)
    for n in b.kind["LoanEnd"]:
        if not b.rows[n]["rule"] and b.events[n]["loan"] is not None:
            by_loan[b.events[n]["loan"]].append(n)
    for i in b.kind["Borrow"]:
        if b.rows[i]["rule"]:
            continue
        ends = by_loan.get(b.events[i]["loan"], ())
        if len(ends) == 2 and not any(b.reasons[x] for x in ends):
            common_end(b, i, ends)
        steps = shared_argument(b, i)
        if not steps:
            continue
        a, n = steps
        if b.reasons[n]:
            continue
        c = input_call(b, a, n)
        if c:
            receiver(b, i, a, n, c)
        else:
            slice_input(b, i, a, n)
