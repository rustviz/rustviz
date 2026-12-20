"""Two occurrences of a shared borrow or its end on one dot.

Prove both operations and both copies of the statement together. They
must be on the same linear path. No ordering of interchangeable sentences
identifies an individual loan, and one surviving sentence cannot prove
either member of the pair.
"""
import re
from collections import defaultdict

from rv3_borrows import loan_key
from rv3_calls import call
from rv3_contact import column, on_site
from rv3_lending import end_phrases
from rv3_link_branch_ends import decision
from rv3_link_call_ends import continuous
from rv3_link_issuance import reference, subject, unique_path
from rv3_link_o_boxonly import contrary
from rv3_link_o_projections import binding
from rv3_link_possible import origin
from rv3_observe import only, quote
from rv3_paths import check_path, outcomes, written_row


def linear(b, start, stop):
    """No normal bypass, side entrance or choice between these two sites."""
    k, offset = b.events[start]["at"]
    last, end = b.events[stop]["at"]
    if k == last:
        return offset < end
    seen = set()
    while k != last:
        if k in seen:
            return False
        seen.add(k)
        block = b.blocks[k]
        dest = only(x for x in block["targets"] if not b.blocks[x[0]]["cleanup"])
        if (not dest or dest[1] or dest[0] in block.get("invalid", ())
                or not b.blocks[dest[0]]["real"] or b.pred[tuple(dest)] != {tuple(block["end"])}):
            return False
        k = dest[0]
    return True


def pair(b, entries, m, heads, label, tail):
    if len(entries) != 2:
        return
    (n, i), (j, v) = entries
    a, z = b.site(i)["span"]
    u, w = b.site(v)["span"]
    q, other = b.events[i], b.events[v]
    if (i == v or q["loan"] == other["loan"] or q["store"] == other["store"]
            or max(a, u) < min(z, w)
            or not ((linear(b, i, v) and linear(b, n, j))
                    or (linear(b, v, i) and linear(b, j, n)))):
        return
    # Distinct slots of a conditional aggregate can use the same lender.
    # The two identical starts do not disambiguate the arm's field receipts.
    # Leave those operands to the conditional-product reader.
    if tail is None:
        for h in b.kind["Assignment"]:
            e = b.events[h]
            place = e["place"]
            if (e.get("aggregate") and not place["projection"] and b.scratch(place["local"])
                    and any(z != h and b.events[z]["place"] == place and b.events[z].get("aggregate")
                            for z in b.defs[place["local"]])
                    and linear(b, i, h) and linear(b, v, h)):
                return
    via = []
    cases = outcomes(b, q["at"][0])
    for case in cases:
        checked = decision(b, *case[2:4])
        if not checked or checked[0] != case:
            return
        via.extend(checked[1])
    calls = []
    for event, issue in entries:
        e, borrow = b.events[event], b.events[issue]
        store = reference(b, issue)
        if (store is None or borrow["loan"] is None or borrow["fields"]
                or subject(b, issue, m) != label or b.rows[issue]["rule"]
                or b.rows[event]["rule"] or b.reasons[event] or contrary(b, event)
                or any(not b.blocks[x["at"][0]]["real"] or b.blocks[x["at"][0]]["cleanup"]
                       or outcomes(b, x["at"][0]) != cases for x in (borrow, e))
                or not all(unique_path(b, issue, m, h, distinguished=(i, v)) for h in heads)):
            return
        if tail is None:
            via.append(store)
            continue
        # The same words name two distinct normal returns from the
        # same callee. Each kills its own continuous indexed loan.
        c = call(b, event)
        if (not c or not c.written or c.written[-1] != "call" or c.site["macros"]
                or c.written[:2] != tuple(c.site["span"]) or c.site["span"] != c.site["callsite"]
                or tail not in end_phrases(b, event) or not on_site(b, event, m)
                or e["successor"] != b.events[c.result]["successor"]
                or origin(b, issue, event) != [issue, store] or not continuous(b, issue, event)
                or not all(check_path(b, event, m, h) for h in heads)):
            return
        via.extend([issue, store, c.result])
        calls.append((c.written[:2], c.block["callee"]))
    if calls and (calls[0][0] == calls[1][0] or calls[0][1] != calls[1][1]):
        return
    return [n, j], via


def statements(b, t, label, candidates, tail):
    full = "[Tt]he immutable borrow of " + quote(label)
    if tail is None:
        full += " starts here[.]"
        brief = quote(label + " borrowed (immutable).")
    else:
        explain, short = tail
        full += quote(" ends " + explain + ".")
        brief = "[Tt]he immutable borrow of " + quote(label + " ends" + short + ".")
    hits = [[(p, h) for p, (h, words) in enumerate(seq) if re.fullmatch(rx, words)]
            for seq, rx in zip(t.words, (full, brief), strict=True)]
    heads, other = ([h for _, h in positions] for positions in hits)
    if (len(heads) != 2 or heads != other or "On this path, " in heads
            or len(set(heads)) != 1 and not t.m.lane):
        return
    selected = [(n, i) for n, i in candidates if any(check_path(b, n, t.m, h) for h in heads)]
    if found := pair(b, selected, t.m, heads, label, tail):
        citations = [(t.target, [a, 1], [z, 1]) for (a, _), (z, _) in zip(*hits, strict=True)]
        return (*found, citations)


def run(b):
    issued = defaultdict(list)
    for i in b.kind["Borrow"]:
        q = b.events[i]
        if q["kind"] == "Shared" and not q["place"]["projection"]:
            issued[loan_key(q)].append(i)
    for kind in ("Borrow", "LoanEnd"):
        dots = set()
        groups = defaultdict(list)
        for n in b.kind[kind]:
            p = b.events[n]["place"]
            l = p["local"]
            if p["projection"] or not b.root(l):
                continue
            key = l, written_row(b, n)
            for i in issued.get(loan_key(b.events[n]), ()):
                if b.events[i]["place"] == p:
                    groups[key].append((n, i))
                    if not b.rows[n]["rule"] and not b.reasons[n]:
                        dots.add(key)
        for l, row in sorted(dots):
            candidates = groups[l, row]
            if len(candidates) < 2:
                continue
            tails = [None] if kind == "Borrow" else sorted({
                tail for n, _ in candidates for tail in end_phrases(b, n)
                if tail[0].startswith("when ") and tail[0].endswith(" returns")})
            offers = []
            for t in b.participants[l]:
                m = t.m
                if (m.role != "dot" or m.line != row or not (label := column(b, l, m))
                        or not binding(b, m.binding, l) or b.v[l]["guard_ref"]
                        or m.binding not in b.d.declared[m.handle]
                        or (m.binding.start, m.binding.stop) not in b.d.tokens[m.handle]):
                    continue
                for tail in tails:
                    if result := statements(b, t, label, candidates, tail):
                        offers.append(result)
            if choice := only(offers):
                ns, via, hits = choice
                why = ("two shared borrows on one path" if kind == "Borrow"
                       else "two shared borrow ends at successive calls")
                b.record(ns, hits, why, via=via)
