"""An explicit next call whose receiver states both possible return variants."""
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import anchors, on_site, qualifier, resolved_use
from rv3_lending import receiver_chain
from rv3_link_branch_ends import decision
from rv3_link_iterators import issuance
from rv3_link_payloads import agreement
from rv3_observe import only, quote
from rv3_paths import loop_result, named_next, outcomes
from rv3_transfers import noncopy


def tested_return(b, c, receiver):
    e = b.events[c.result]
    slot = e["place"]
    k, pos = e["successor"]
    if (pos or slot["projection"] or not b.scratch(slot["local"])
            or b.pred.get((k, pos)) != {tuple(e["at"])}
            or only(b.defs[slot["local"]]) != c.result
            or not e["type"].startswith("std::option::Option<")
            or erased(e["type"]) != b.v[slot["local"]]["ty"]):
        return
    split = b.blocks[k]
    arms = {}
    for dest, offset in split["targets"]:
        if dest in split.get("invalid", ()):
            continue
        check = decision(b, k, dest)
        if offset or not check or named_next(b, check[0]) != (b.root(receiver), receiver, c.result):
            return
        case, steps = check
        if case[1] in arms:
            return
        arms[case[1]] = steps
    if set(arms) != {"Some", "None"} or arms["Some"] != arms["None"]:
        return
    d = b.events[arms["Some"][1]]
    if (d["input"] == slot and d["at"][0] == k
            and [(v["name"], v["tag"], v["arity"]) for v in d["variants"]]
            == [("None", "0", 0), ("Some", "1", 1)]):
        return arms["Some"]


def prior_exit(b, case, before):
    """A preceding loop's None edge can dominate a later unguarded call."""
    if case[:2] != ("variant", "None"):
        return False
    j = loop_result(b, case)
    if j is None:
        previous = named_next(b, case)
        if not previous:
            return False
        j = previous[2]
    a, z = b.site(j)["callsite"]
    return any(row[4] == b.owner and row[0] <= a < z <= row[1] <= before
               for row in b.d.hir["cycle"])


def after_while(b, c, cases):
    """A named next in the head of the one earlier while-let."""
    from rv3_paths import cycle

    if not (case := only(cases)) or not prior_exit(b, case, c.written[0]):
        return
    previous = named_next(b, case)
    if not previous:
        return
    _, _, split, leave, disc = case
    _, receiver, j = previous
    old = call(b, j)
    if (not old or not old.written or not (arg := old.argument(0))
            or not resolved_use(b, receiver, list(arg[:2]), True)
            or old.site != b.site(disc) or b.events[j]["successor"] != [split, 0]
            or not (steps := tested_return(b, old, receiver)) or steps[1] != disc
            or not cycle(b, split) or cycle(b, leave)
            or b.pred.get((leave, 0)) != {tuple(b.blocks[split]["end"])}):
        return
    a, z = old.written[:2]
    loop = only(h for h in b.d.hir["cycle"]
                if h[4] == b.owner and h[0] < a < z < h[1] < c.written[0])
    if (loop and only(r for r in b.d.hir["while_pattern"] if r[4:8] == loop[:4] and r[1] < a)):
        return [j, *steps]


def both_variants(b, i, c, l):
    cases = outcomes(b, b.events[c.result]["at"][0])
    guarded = any(not prior_exit(b, path, c.written[0]) for path in cases)
    after = after_while(b, c, cases)
    ordinary = qualifier(b, c.result, distinguish=guarded)

    def select(m, seq, pos, size):
        if seq[pos][0] == "After the loop ends on None, ":
            return (after and not seq[pos+1][0] and b.d.on_branch(m)
                    and m.column == b.d.columns.get(m.handle))
        return ordinary(m, seq, pos, size)

    hits = []
    for t, name in anchors(b, l):
        m = t.m
        if (m.line != m.end or m.endpoints != (m.handle, None)
                or not on_site(b, i, m) or not on_site(b, c.result, m)
                or c.argument(0)[:2] not in b.d.tokens.get(m.handle, ())):
            continue
        for extra in (f" (requires mut on {name})", ""):
            hit = t.match([quote(f"next borrows {name} mutably{extra} until the call returns."),
                           quote("next returns Some(item) or None.")],
                          ["[Mm]" + quote(f"utable borrow of {name} for next{extra} until return."),
                           quote("next returns Some or None.")],
                          context=select)
            cue = agreement(t, hit)
            if (cue is not None and cue != "On this path, "
                    and all(seq.count(seq[pos+1]) == 1
                            for seq, (pos, _) in zip(t.words, hit[1:], strict=True))):
                hits.append((hit, after if cue == "After the loop ends on None, " else []))
    return only(hits)


def next_returns(b):
    for j in b.kind["CallResult"]:
        e = b.events[j]
        if (e["callee"] != "std::iter::Iterator::next" or b.rows[j]["rule"] or b.reasons[j]
                or not (c := call(b, j)) or c.result != j or c.block.get("lang") != "IteratorNext"
                or c.block.get("call_source") != "Normal" or not c.written
                or c.written[-2:] != (1, "method") or c.target() != "next"
                or c.site["macros"] or c.site["lowering"] or set(c.args) != {1}
                or not (arg := c.argument(0)) or c.block.get("bare_receiver") != list(arg[:2])):
            continue
        moved = c.args[1]
        store = b.definition(moved)
        if store is None or not noncopy(b.events[moved]):
            continue
        i = only(n for n in b.peers(b.events[store]["at"], "Reservation")
                 if issuance(b, n) == store)
        if i is None:
            continue
        loan = b.events[i]
        l = loan["place"]["local"]
        link = receiver_chain(b, i, store)
        if (loan["place"]["projection"] or loan["kind"] != "Mut { kind: TwoPhaseBorrow }"
                or not link or link[0].result != j or link[1:] != (1, [i, store, moved], [])
                or not resolved_use(b, l, list(arg[:2]), True)
                or not only(x for x in b.raw["loans"] if x["loan"] == loan["loan"]
                            and x.get("activate") == e["at"])):
            continue
        end = only(n for n in b.peers(e["at"], "LoanEnd")
                   if b.events[n]["loan"] == loan["loan"] and b.events[n]["place"] == loan["place"]
                   and not b.events[n]["imaginary"] and b.events[n]["successor"] == e["successor"])
        if end is None or not (steps := tested_return(b, c, l)):
            continue
        # One receiver, one occurrence on this line. Two next calls
        # sharing a dot cannot borrow each other's outcome sentence.
        same_line = [n for n in b.users[l] if b.events[n]["k"] == "Reservation"
                     and b.events[n]["place"] == loan["place"]
                     and b.site(n)["line"] == c.site["line"]]
        if same_line == [i] and (pair := both_variants(b, i, c, l)):
            hit, prior = pair
            b.record([j], [hit], "next returns Some with an item or None", via=[*prior, *link[2], end, *steps])
