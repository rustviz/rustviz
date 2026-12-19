"""Loan ends at exhaustion after another loop or inside a selected branch.

A second loop may start after a break from the first. Require the
actual None edge to dominate the next call before accepting 'both'.
A numbered loop must denote the switch feeding this exact exit.
"""
import re

from rv3_calls import call
from rv3_contact import access_name
from rv3_departures import routes
from rv3_end_origins import exhaustion
from rv3_link_branch_ends import decision, names, unique
from rv3_link_call_ends import continuous
from rv3_link_o_latches import selection
from rv3_link_o_projections import binding
from rv3_link_o_reused import from_entry
from rv3_link_phases import reservation
from rv3_link_possible import origin
from rv3_observe import LEND, only, quote
from rv3_passes import numbered
from rv3_paths import backward, check_path, cycle, exhaustion_prefix, loop_result, outcomes


def checked(b, case):
    """Independently recover the HIR loop, its Iterator::next and its switch."""
    _, label, k, to, j = case
    bb = b.blocks[k]
    step = loop_result(b, case)
    dispatch = decision(b, k, to)
    if (step is None or not dispatch or dispatch[0] != case or dispatch[1][-1] != j
            or not selection(b, case) or not cycle(b, k)
            or not bb["real"] or bb["cleanup"] or bb["invalid"] != [bb["otherwise"]]):
        return
    dest = {tag: z for tag, z in bb["switch"]}
    if (len(bb["switch"]) != 2 or set(dest) != {"0", "1"} or dest["0" if label == "None" else "1"] != to
            or dest["0"] == dest["1"] or not decision(b, k, dest["1" if label == "None" else "0"])):
        return
    op = b.events[step]
    block = b.blocks[op["at"][0]]
    if (op["callee"] != "std::iter::Iterator::next" or block["callee"] != op["callee"]
            or not block["real"] or not block["checked"] or block["cleanup"]
            or op["successor"] != [k, 0] or op["successor"] not in block["checked_targets"]
            or b.events[j]["input"] != op["place"] or b.events[j]["op"] != "Discriminant"
            or [(v["index"], v["name"], v["tag"]) for v in b.events[j]["variants"]]
               != [(0, "None", "0"), (1, "Some", "1")]):
        return
    sites = [b.site(i) for i in [step, *dispatch[1]]]
    loop = only(x for x in b.d.hir["cycle"] if x[4] == b.owner
                and all(s["callsite"] == list(x[:2]) for s in sites))
    if (not loop or any(s["macros"] or "Desugaring(ForLoop)" not in s["lowering"]
                        or not loop[0] <= s["span"][0] < s["span"][1] <= loop[1] for s in sites)):
        return
    return loop, step, dest, [step, *dispatch[1]]


def exit_point(b, n, loop):
    """Match the real exit separately from the borrow checker's extra edge."""
    e = b.events[n]
    k, at = e["at"]
    bb = b.blocks[k]
    if (at or e["imaginary"] or not bb["real"] or bb["cleanup"] or not bb["checked"]
            or not from_entry(b, k) or e["successor"][1] or b.site(n)["macros"]
            or b.site(n)["callsite"] != list(loop[:2]) or b.site(n)["span"] != list(loop[:2])):
        return
    cases = outcomes(b, k)
    case = only(c for c in cases if c[3] == k and c[1] == "None" and loop_result(b, c) is not None)
    if not case or not (result := checked(b, case)):
        return
    hir, step, dest, via = result
    if (hir != loop or bb["checked_targets"] != [e["successor"], [dest["1"], 0]]
            or bb["targets"] != [e["successor"]] or e["successor"][0] == dest["1"]
            or not b.blocks[e["successor"][0]]["real"] or b.blocks[e["successor"][0]]["cleanup"]):
        return
    return case, step, via, cases


def receiver(b, i, loop):
    """Trace the activated slice borrow into this loop's IntoIterator call."""
    q = b.events[i]
    if q["place"]["projection"] != ["deref"] or not (phase := reservation(b, i)) or not phase.method():
        return
    j = phase.invoke.result
    span = b.site(j)["span"]
    if (b.events[j]["callee"] != "core::slice::<impl [T]>::iter_mut"
            or b.site(j)["macros"] or not loop[0] <= span[0] < span[1] <= loop[1]):
        return
    u = only(b.users[b.events[j]["place"]["local"]])
    if (u is None or b.definition(u) != j or b.events[u]["k"] != "Move"
            or b.events[u]["op"] != "Call" or b.events[u]["place"] != b.events[j]["place"]
            or b.site(u)["callsite"] != list(loop[:2]) or not (into := call(b, u))
            or into.block.get("lang") != "IntoIterator" or into.args != {1: u}
            or b.events[into.result]["callee"] != "std::iter::IntoIterator::into_iter"):
        return
    return [j, u, into.result]


def context(b, i, n, case, step, loop, cases, m, text):
    k = case[3]
    iters = [c for c in cases if loop_result(b, c) is not None]
    if not text or text == "On this path, " or not check_path(b, n, m, text):
        return
    if text == "After both iterators run out, ":
        prior = only(c for c in iters if c != case)
        proof = checked(b, prior) if prior and prior[1] == "None" else None
        if not proof or proof[0][1] > loop[0] or proof[1] == step:
            return
        if (backward(b, b.events[step]["at"][0], prior[2]) == prior[3]
                and backward(b, k, prior[2]) == prior[3] and from_entry(b, prior[2])):
            return proof[3]
        return
    if match := re.fullmatch(r"When the loop on L([0-9]+) runs out of items, ", text):
        row = int(match[1])
        if (b.d.physical.get(row) == loop[2] and numbered(b, k, iters, row, False)
                and only(x for x in b.d.hir["cycle"] if x[4] == b.owner and x[2] == loop[2]) == loop):
            return []
        return
    if not m.lane and b.events[i]["k"] == "Reservation":
        if text == "After the loop, ":
            if [j for j in b.kind["LoanEnd"] if b.events[j]["loan"] == b.events[i]["loan"]
                    and not b.rows[j]["rule"]] != [n]:
                return
        elif text != exhaustion_prefix(b, case):
            return
        return receiver(b, i, loop)
    if m.lane and len(iters) == 1:
        # A lone exhaustion heading could fall back to the legacy
        # unlaned proof if the branch information were stripped.
        gate = only(c for c in cases if c != case and c[0] == "bool")
        if gate and text.endswith(" and the iterator ends, "):
            choice = decision(b, *gate[2:4])
            if choice and choice[0] == gate and selection(b, gate):
                return choice[1]


def receipts(b, i, n, loop, point):
    q = b.events[i]
    l = q["place"]["local"]
    case, step, via, cases = point
    for t in b.participants[l]:
        m = t.m
        if (m.role != "dot" or m.line != loop[3] or m.line != m.end or not m.hit
                or m.endpoints != (m.handle, None) or not binding(b, m.binding, l)
                or m.lane != b.d.stroke_lanes.get(m.id, "") or not b.d.on_branch(m)
                or not routes(b.d, b.raw).lane(m, list(loop[:2])) or not (src := access_name(b, i, m))):
            continue
        kind = "immutable" if q["kind"] == "Shared" else "mutable"
        for suffix in names(b, i, n):
            stem = quote("the " + kind + " borrow of " + src + suffix + " ends")
            hit = t.match(stem + r" here\.", stem + r"\.")
            if not hit or not unique(t, hit):
                continue
            label = t.words[0][hit[1][0]][0]
            extra = context(b, i, n, case, step, loop, cases, m, label)
            if extra is not None:
                yield hit, [*via, *extra]


def run(b):
    for n in b.kind["LoanEnd"]:
        e = b.events[n]
        if (b.reasons[n] or b.rows[n]["rule"] or e["loan"] is None or not b.root(e["place"]["local"])
                or "Desugaring(ForLoop)" not in b.site(n)["lowering"]
                or not (loop := exhaustion(b, n)) or not (point := exit_point(b, n, loop))):
            continue
        i = only(u for kind in LEND for u in b.kind[kind] if b.events[u]["loan"] == e["loan"])
        if (i is None or not (via := origin(b, i, n)) or not continuous(b, i, n)):
            continue
        proof = only(receipts(b, i, n, loop, point))
        if proof:
            hit, tests = proof
            b.record([n], [hit], "loan ends on exhaustion of the selected iterator",
                     via=[*via, *tests], rows={loop[3]: "normal exit of the tested for loop"})
