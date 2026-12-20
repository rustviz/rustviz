"""Simultaneous ends of several shared loans at one operation.

A loan feeding the formatter, a loan live through this whole path,
and one live only on some incoming paths are different obligations.
Require every loan's own region evidence and a complete, unambiguous
multiset of claims in each style on the same pointer. An unqualified
claim cannot stand in for a formatter or a merely possible loan.
"""
from collections import defaultdict

from rv3_boundaries import edges
from rv3_borrows import formatting_macro, loan_key
from rv3_calls import call
from rv3_contact import column, on_site, qualifier, resolved_use
from rv3_lending import end_phrases
from rv3_link_address import reaches_call
from rv3_link_branch_ends import unique
from rv3_link_call_ends import continuous, formatting_input, move
from rv3_link_deref import conversion
from rv3_link_issuance import reference
from rv3_link_o_alternatives import explicit
from rv3_link_o_boxonly import contrary
from rv3_link_o_counted import assign
from rv3_link_o_destinations import adjusted, child
from rv3_link_o_projections import binding
from rv3_link_phases import input_call
from rv3_link_possible import histories, origin
from rv3_link_ref_inputs import inside
from rv3_observe import only, quote
from rv3_paths import check_path, written_row


def method(b, i, a):
    part = child(b, i, a)
    if not part:
        return
    j, stage = part
    u = move(b, stage, "Call")
    if (u is None or not b.events[stage]["auto_ref"] or not inside(b, i, j)
            or not inside(b, j, u) or not (c := input_call(b, stage, u))
            or not reaches_call(b, i, c)):
        return
    if (c.written[-1] == "method" and c.block.get("method")
            and set(c.args) == {1, 2} and c.args[2] == u):
        return " used for " + c.function, [j, stage, u, c.result]


def identity(b, n, t):
    e = b.events[n]
    i = only(j for j in b.kind["Borrow"] if loan_key(b.events[j]) == loan_key(e))
    if i is None or not (steps := origin(b, i, n)):
        return
    q = b.events[i]
    l, k = q["place"]["local"], q["store"]["local"]
    a = steps[1]
    if (q["kind"] != "Shared" or q["fields"] or reference(b, i) != a
            or b.v[k]["ty"] != "&" + b.v[l]["ty"]):
        return
    live = continuous(b, i, n)
    if formatting_macro(b, i):
        if (not live or not resolved_use(b, l, b.site(i)["span"], True)
                or not (c := call(b, n)) or b.events[c.result]["successor"] != e["successor"]
                or not (feed := formatting_input(b, i, a, c))):
            return
        return "formatter", {feed[0]}, [*steps, *feed[1], c.result]
    if explicit(b, i, t.m):
        if not live:
            if histories(b, i, n):
                return "possible", {None}, steps
            return
        if route := method(b, i, a):
            return "method", {"", route[0]}, [*steps, *route[1]]
        if route := adjusted(b, i, a):
            return "destination", {"", route[0]}, [*steps, *route[1]]
        return "ordinary", {""}, steps
    # Implicit receiver of a compiler-inserted Deref of a Vec or String.
    u = move(b, a, "Call")
    if (live and u is not None and resolved_use(b, l, b.site(i)["span"], True)
            and (c := call(b, u)) and (flow := conversion(b, c.result))
            and flow.first == i and flow.moved == u and not flow.adjustment):
        return "conversion", {""}, list(flow.steps())


def captions(src, tails, style, options):
    stem = "the immutable borrow of " + src
    tail = (" " + tails[0], tails[1])[style]
    for suffix in options:
        if suffix is None:
            yield ("the checker stops tracking a possible immutable borrow of " + src + " here.",
                   "a possible immutable borrow of " + src + " ends.")[style], None
        else:
            yield stem + suffix + " ends" + tail + ".", suffix


def pair(b, ns, t, src, roles, tails):
    m = t.m
    # Exact numbers matter even for two identical sentences. Compare
    # assignments of *texts*, not a chosen ordering of the copies.
    picks, descriptions = [], []
    for style, seq in enumerate(t.words):
        valid = {}
        stem = "the immutable borrow of " + src + " "
        ending = "ends" + (" " + tails[0], tails[1])[style] + "."
        maybe = only(captions(src, tails, style, {None}))[0]
        slots = set()
        for k, (_, words) in enumerate(seq):
            text = words[:1].lower() + words[1:]
            if text == maybe or text.startswith(stem) and text.endswith(ending):
                slots.add(k)
        if len(slots) != len(ns):
            return
        for n, (_, options, _) in roles.items():
            choices = dict(captions(src, tails, style, options))
            valid[n] = {}
            for k, (head, words) in enumerate(seq):
                text = words[:1].lower() + words[1:]
                if k in slots and text in choices and head != "On this path, " and check_path(b, n, m, head):
                    valid[n][k] = (head, choices[text])
        positions = sorted(slots)
        order = assign(ns, positions, [seq[k] for k in positions], valid)
        if not order:
            return
        picks.append(order)
        descriptions.append({n: valid[n][order[n]] for n in ns})
    if descriptions[0] != descriptions[1]:
        return
    if not any(suffix for _, suffix in descriptions[0].values()) and not any(
            mode == "possible" for mode, _, _ in roles.values()):
        return
    return {n: (t.target, [picks[0][n], 1], [picks[1][n], 1]) for n in ns}


def receipt(b, t, src, roles, hits):
    """The formatter start and two distinct ends form one joint proof.

    The earlier macro reader can cite a receipt and a generic end.
    Preserve that evidence. The additional qualified end, together
    with the actual formatting argument, accounts for the second loan.
    """
    if len(roles) != 2:
        return
    n = only(k for k in roles if roles[k][0] == "formatter")
    if n is None:
        return
    i = roles[n][2][0]
    label = formatting_macro(b, i)[1] + "!"
    text = quote(label + " borrows " + src + " immutably")
    start = t.match(text + r" for formatting\.", text + r"\.", context=qualifier(b, i))
    if not start or not unique(t, start) or not on_site(b, i, t.m):
        return
    other = only(k for k in roles if k != n)
    if b.reasons[n] and not any(hits[n] in b.conclusions[k][1]
                                or b.conclusions[k][1] == [start, hits[other]] for k in b.reasons[n]):
        return
    return start


def read(b, ns, t):
    e = b.events[ns[0]]
    l = e["place"]["local"]
    m = t.m
    if (m.role != "dot" or m.endpoints != (m.handle, None) or m.line != m.end
            or not binding(b, m.binding, l) or not (src := column(b, l, m))
            or not all(on_site(b, j, m) for j in ns)):
        return
    roles = {j: identity(b, j, t) for j in ns}
    if not all(roles.values()):
        return
    kinds = {k for k, _, _ in roles.values()}
    # Keep the established possible-only, counted and destination
    # proofs responsible for their complete groups even on damaged text.
    endings = list(end_phrases(b, ns[0]))
    if "possible" in kinds and not kinds - {"possible", "formatter"}:
        return
    if (kinds != {"formatter"} and kinds <= {"destination", "formatter"}
            and len(endings) == 1):
        return
    if not kinds & {"formatter", "possible", "destination", "method"}:
        return
    for tails in endings:
        if any(j not in ns and b.events[j]["place"] == e["place"] and written_row(b, j) == m.line
               and ("possible" in kinds or any(a == tails[0] or z == tails[1] for a, z in end_phrases(b, j)))
               for j in b.kind["LoanEnd"]):
            continue
        hits = pair(b, ns, t, src, roles, tails)
        if not hits:
            continue
        claims = [hits[j] for j in ns]
        targets = [j for j in ns if kinds == {"formatter"} or roles[j][0] != "formatter"]
        if not targets or any(b.reasons[j] for j in targets):
            continue
        if len(targets) < len(ns):
            start = receipt(b, t, src, roles, hits)
            if not start:
                continue
            claims.append(start)
        if kinds == {"formatter"}:
            reason = "separate formatting loans"
        elif "possible" in kinds:
            reason = "live and possible loans"
        elif "formatter" in kinds:
            reason = "prior loan and formatter"
        else:
            reason = "loans distinguished by use"
        via = [j for _, _, steps in roles.values() for j in steps] + [j for j in ns if j not in targets]
        yield targets, claims, reason, via


def run(b):
    groups = defaultdict(list)
    for n in b.kind["LoanEnd"]:
        e = b.events[n]
        if e["successor"] and not e["place"]["projection"] and b.root(e["place"]["local"]):
            groups[e["place"]["local"], tuple(e["at"]), tuple(e["successor"])].append(n)
    for (l, at, successor), ns in groups.items():
        if (not 2 <= len(ns) <= 6 or all(b.reasons[n] for n in ns)
                or any(b.rows[n]["rule"] or b.events[n]["loan"] is None for n in ns)
                or len({b.events[n]["loan"] for n in ns}) != len(ns)
                or edges(b, list(at)) != [successor] or contrary(b, ns[0])):
            continue
        result = only(proof for t in b.participants[l] for proof in read(b, ns, t))
        if result:
            targets, hits, reason, via = result
            b.record(targets, hits, "common loan exit, " + reason, via=list(dict.fromkeys(via)))
