"""One immutable loan ending on both outcomes of a two-way test.

One end is the switch edge. The other is a statement edge reached
through the opposite outcome. In addition to checking that the latter
outcome is necessary, require it to force that statement on every
normal continuation. Neither a possible loan at a join nor a return
from a call can use this wording.
"""
from collections import defaultdict

from rv3_borrows import issued, issue_store
from rv3_boundaries import edges
from rv3_contact import access_name, on_site, qualifier
from rv3_link_branch_ends import decision, unique
from rv3_link_call_ends import continuous
from rv3_link_o_boxonly import contrary
from rv3_link_o_fallthrough import fixed_receiver, returns_some
from rv3_link_o_options import fixed_input
from rv3_observe import LEND, only, quote
from rv3_paths import written_row
from rv3_scope_exits import forced


def fork(b, i, s, other):
    e, o = b.events[s], b.events[other]
    k, j = e["at"][0], o["at"][0]
    block = b.blocks[k]
    if (not block.get("switch") or block["end"] != e["at"] or k == j
            or len(block["targets"]) != 2 or len(edges(b, e["at"])) != 2
            or o["at"][1] >= b.blocks[j]["end"][1]
            or o["successor"] != [j, o["at"][1] + 1]):
        return
    skip = e["successor"]
    take = only(t for t in block["targets"] if t != skip)
    if (not take or skip[1] or take[1] or skip[0] in (k, j) or take[0] == k
            or b.pred[take[0], 0] != {tuple(e["at"])}):
        return
    left = decision(b, k, skip[0])
    right = decision(b, k, take[0])
    if (not left or not right or left[1] != right[1]
            or left[0][0] != right[0][0] or left[0][1] == right[0][1]):
        return
    # "Both paths" needs two genuine alternatives. The borrow
    # checker also exports the untaken edge of a fixed input.
    read, test = left[1]
    if contrary(b, s):
        return
    if left[0][0] == "bool" and fixed_input(b, read, block["tested"]):
        return
    if left[0][0] == "variant":
        p = b.events[test]["input"]
        if fixed_input(b, test, p) or fixed_receiver(b, test, p) or returns_some(b, test, p):
            return
    if (forced(b, b.events[i]["at"][0], k) and forced(b, take[0], j)
            and all(continuous(b, i, n) for n in (s, other))):
        # continuous checks *every* predecessor against the region.
        # In particular it rejects an arrival through the skip target,
        # which is outside this region.
        return left[1]


def run(b):
    loans = defaultdict(list)
    for n in b.kind["LoanEnd"]:
        loan = b.events[n]["loan"]
        if loan is not None:
            loans[loan].append(n)
    for loan, ends in loans.items():
        if len(ends) != 2 or any(b.rows[n]["rule"] or b.reasons[n] for n in ends):
            continue
        i = only(n for kind in LEND for n in b.kind[kind] if b.events[n]["loan"] == loan)
        if i is None or b.rows[i]["rule"]:
            continue
        q = b.events[i]
        l = q["place"]["local"]
        if (q["k"] != "Borrow" or q["kind"] != "Shared" or not b.root(l)
                or q["place"]["projection"] or q["store"]["projection"]):
            continue
        a = issue_store(b, i)
        if a is None or issued(b, a) != i or "activate" in b.raw["loans"][loan]:
            continue
        row = written_row(b, ends[0])
        if row is None or written_row(b, ends[1]) != row:
            continue
        steps = only(v for s, o in (ends, reversed(ends)) if (v := fork(b, i, s, o)))
        if not steps:
            continue
        # An unqualified pair cannot choose between two loans of this
        # place ending twice on this same row, even on different edges.
        if any(key != loan and sum(b.events[n]["place"] == q["place"]
                                   and written_row(b, n) == row for n in siblings) >= 2
               for key, siblings in loans.items()):
            continue
        for t in b.participants[l]:
            m = t.m
            if (m.role != "dot" or m.endpoints != (m.handle, None) or m.end != row
                    or not all(on_site(b, n, m) for n in ends)):
                continue
            src = access_name(b, i, m)
            if not src:
                continue
            stem = "[Tt]he immutable borrow of " + quote(src) + " ends"
            first, second = (t.match(stem + r" here on both paths\.", stem + r" on both paths\.",
                                     context=qualifier(b, n)) for n in ends)
            if first and first == second and unique(t, first):
                b.record(ends, [first], "loan ends on both outcomes of one branch", via=[i, a, *steps])
                break
