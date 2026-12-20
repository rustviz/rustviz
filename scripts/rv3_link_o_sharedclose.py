"""A single lexical close reached from two paths after one binding.

A short-circuited condition may have a common StorageDead for several
failures and a separate one after the body, all on the same brace. An
unconditional scope clause can state that lexical fact only after a
complete cut. An explicit early return needs its own disjoint clause.
"""
from rv3_borrows import erased
from rv3_contact import action, lane, qualifier
from rv3_link_branch_ends import decision, unique
from rv3_link_exits import arrival, endpoint, subject
from rv3_link_o_bindings import complete, enclosure, identify
from rv3_link_o_boxonly import contrary
from rv3_link_o_projections import binding
from rv3_link_payloads import agreement
from rv3_observe import only, quote
from rv3_paths import check_path, outcomes, written_row


def choices(b, n):
    evidence = []
    cases = outcomes(b, b.events[n]["at"][0])
    for case in cases:
        item = decision(b, *case[2:4])
        if not item or item[0] != case:
            return
        evidence.extend(item[1])
    if cases and not contrary(b, n):
        return cases, evidence


def partition(b, l, n, j):
    w = only(b.defs[l])
    if (w is None or b.events[w]["place"] != b.events[n]["place"]
            or erased(b.events[w]["type"]) != b.v[l]["ty"]
            or not endpoint(b, n) or not endpoint(b, j) or b.site(n) != b.site(j)
            or not (form := enclosure(b, w, n)) or not complete(b, w, (n, j))):
        return
    left, right = arrival(b, n), arrival(b, j)
    if (not left or left[2] is not None or not right
            or not (a := choices(b, n)) or not (z := choices(b, j))):
        return
    cases, extra = a
    rest, more = z
    via = [w, j, *extra, *more]
    if form == "if let":
        if right[2] is not None:
            return
        pat = b.v[l]["pattern"]["span"]
        test = only(t for t in b.d.hir["test"] if t[4] == b.owner and list(t[6:8]) == pat)
        if not test or not set(cases).difference(rest):
            return
        # A successful earlier pattern must dominate both ends.
        chosen = only(c for c in cases if c in rest and c[0] == "variant"
                      and tuple(b.site(c[4])["span"]) == test[10:12])
        if (not chosen or chosen not in outcomes(b, b.events[w]["at"][0])
                or not all(test[1] <= b.site(steps[0])["span"][0]
                           for c in set(cases).symmetric_difference(rest)
                           for _, steps in [decision(b, *c[2:4])])):
            return
        return "chain", via, None
    row, _, writer, leave = right
    if (form != "let" or writer is None or not leave or leave.residual
            or row == written_row(b, n) or not b.blocks[leave.write[0]]["real"]
            or b.events[writer]["place"] != dict(local=0, projection=[])
            or not any(c[0] == d[0] and c[2] == d[2] and c[1] != d[1] and c[3] != d[3]
                       for c in cases for d in rest)):
        return
    line = only(k for k, original in b.d.physical.items() if original == leave.line)
    if line:
        return "return", [*via, writer], (line, leave)


def read(b, l, n, j, t, mode, earlier):
    m = t.m
    if (m.lane or m.line != written_row(b, n) or not binding(b, m.binding, l)
            or not (label := subject(b, n, m)) or identify(b, l, m, m.line) != label
            or not lane(b, n, m) or not lane(b, j, m)):
        return
    name = quote(label)
    full = name + " goes out of scope"
    brief = name + " leaves scope"
    common = t.match(full + "[.]", brief + "[.]", context=lambda mark, seq, k, width: not seq[k][0])
    if (not common or not unique(t, common) or not check_path(b, n, m, "")
            or not check_path(b, j, m, "")):
        return
    if mode == "chain" and all(len(words) == 1 for words in action(b,t,m.binding).words):
        return [common], "one lexical close after a let chain"
    if any(len(words) != 2 for words in t.words):
        return
    if mode == "return":
        line, departure = earlier
        tail = quote(" on return at L" + str(line) + ".")
        other = t.match(full + tail, brief + tail, context=qualifier(b, j, departure, distinguish=True))
        why = "ordinary close paired with a line-specific return"
    else:
        other = t.match(full + "[.]", brief + "[.]", context=qualifier(b, j, distinguish=True))
        why = "ordinary close paired with a failed condition"
    prefix = agreement(t, other)
    if (prefix and prefix.startswith("When ") and unique(t, other)
            and not check_path(b, n, m, prefix)):
        return [common, other], why


def run(b):
    for n in b.kind["ScopeEnd"]:
        if b.rows[n]["rule"] or b.reasons[n]:
            continue
        p = b.events[n]["place"]
        l = p["local"]
        j = only(h for h in b.users[l] if h != n and b.events[h]["k"] == "ScopeEnd")
        if j is None or not b.reasons[j] or not (proof := partition(b, l, n, j)):
            continue
        mode, via, earlier = proof
        found = only(result for t in b.participants[l] if (result := read(b, l, n, j, t, mode, earlier)))
        if not found:
            continue
        hits, why = found
        # The earlier independent lexical proof must already account
        # for this exact occurrence, including any return qualifier.
        if any(b.conclusions[k][:2] != [(j,), [hits[-1]]] for k in b.reasons[j]):
            continue
        b.record([n], hits, why, via=list(dict.fromkeys(via)))
