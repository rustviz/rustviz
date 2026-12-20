"""Read the order of writes and the destination of a successful ? payload.

These are attachment checks, with no event credit. Use the independent
MIR inventory and actual browser words. A drawing can have other writes
or transfers for which this screen establishes no relation.
"""
from rv3_arguments import sole
from rv3_borrows import edge_matches, issue_store
from rv3_calls import call
from rv3_contact import check_path, on_site, qualifier
from rv3_guards import guards
from rv3_lending import receiver_chain
from rv3_link_index import subscript
from rv3_link_issuance import paired, subject
from rv3_link_patterns import path_to
from rv3_link_try import alternatives, extraction, operator, read_into
from rv3_observe import Body, READS, only, pointer_targets, quote
from rv3_results import parameter
from rv3_transfers import noncopy, using
from rv3_writes import written

MISPLACED = "misplaced success argument"
REVERSED = "out of order write"


def candidate(words):
    return any("success value for " in s or " prepared success value" in s
               or "element of " in s and "borrow" in s.lower()
               or "RefMut" in s and "obtained via " in s for s in words)


def payloads(b):
    """Continue.0 -> binding -> unnamed slot -> one specific move."""
    for j in b.kind["CallResult"]:
        if b.blocks[b.events[j]["at"][0]].get("lang") != "TryBranch":
            continue
        data = operator(b, j)
        if not data:
            continue
        c, arg, inner = data
        arms = alternatives(b, c)
        if not arms:
            continue
        (i, n), _, _ = arms
        slot = b.events[i]["place"]
        r = only(k for k in b.users[slot["local"]] if b.events[k]["k"] in READS)
        if r is None:
            continue
        moved = b.events[r]
        if (moved["place"] != slot or not noncopy(moved) or moved["fields"]
                or not b.reaches(i, r) or not path_to(b, i, r)):
            continue
        put = only(k for k in b.peers(moved["at"], "Assignment") if using(b, k) == r)
        if (put is None or not read_into(b, put, r) or not b.scratch(b.events[put]["place"]["local"])
                or b.site(put)["span"] != c.site["span"] or b.site(put)["macros"]):
            continue
        k = sole(b, put, {"Move"})
        if (k is None or not noncopy(b.events[k]) or b.definition(k) != put
                or not path_to(b, put, k)):
            continue
        yield c, inner, (i, n), put, k


def arguments(b, flows):
    for c, maker, (i, n), put, k in flows:
        inner, outer = call(b, maker), call(b, k)
        if (not inner or not inner.written or inner.result != maker or not outer or not outer.written
                or inner.written[0] != c.site["span"][0] or inner.written[1] + 1 != c.site["span"][1]
                or inner.site["macros"] or outer.site["macros"]):
            continue
        slot = b.events[k]["ordinal"]
        if outer.args.get(slot) != k or not slot:
            continue
        formal = parameter(outer, slot)
        arg = outer.argument(slot - 1)
        if not formal or not arg or list(arg[:2]) != c.site["span"]:
            continue
        source, consumer = inner.target(), outer.target()
        if not source or not consumer:
            continue
        # Match the result at a unique function logo on the operand
        # row. A distinct argument can own another value on this row.
        t = only(t for t in b.lines[c.site["line"]] if t.m.role == "fn"
                 and (t.m.symbols[1] or t.m.symbols[0]) == source and t.m.line == t.m.end
                 and on_site(b, maker, t.m) and on_site(b, k, t.m))
        if not t:
            continue
        event = b.events[maker]
        if b.v[event["place"]["local"]]["copy_type"] or event["place"]["projection"]:
            continue
        yield t, [maker, c.result, n, i, put, k], source, formal, consumer


def argument_hits(b, route, s):
    t, indices, source, formal, consumer = route
    maker, _, n, _, put, k = indices
    dest = formal + " in " + consumer + "."
    seq = t.words[s]
    expected = [
        (maker, "the result of " + source + " moves to the ? operator." if not s
         else "move from " + source + "’s result to the ? operator."),
        (n, "the value extracted by ? moves, leaving its old location empty." if not s
         else "move from the success payload of ?."),
        (put, ("this moves the success value for " if not s else "move the success value for ") + dest),
        (k, ("this passes the prepared success value to " if not s else "the success value goes to ") + dest),
    ]
    hits = []
    for index, text in expected:
        at = only(a for a, (prefix, sentence) in enumerate(seq)
                  if sentence in (text, text[0].upper() + text[1:])
                  and (index == maker or prefix)
                  and check_path(b, index, t.m, prefix))
        if at is None or hits and at <= hits[-1]:
            break
        hits.append(at)
    return hits


def intervening_success(b, c, m, t, plus, launch, fail):
    """Between launch and failure allow only this exact success transfer.

    Require the same producer, Try::branch and Continue extraction, the
    particular HIR argument and all of its words in both styles. This
    only establishes adjacency for a launch/failure pair.
    """
    from rv3_link_success import count
    arms = alternatives(b, c)
    if not arms or arms[0] != plus:
        return False
    number = count(b, plus[1], arms[2][1])
    cue = {1: "When ? succeeds, ", 2: "After two ? operations succeed, ",
           3: "After three ? operations succeed, "}.get(number)
    if not cue or not check_path(b, plus[1], t.m, cue):
        return False
    route = only(r for r in arguments(b, list(payloads(b)))
                 if r[0] is t and r[1][:4] == [m.result, c.result, plus[1], plus[0]])
    if not route:
        return False
    for s, (start, stop) in enumerate(zip(launch[1:], fail[1:], strict=True)):
        a, size = start
        expected = [a, a + 1, a + 2 + s, a + 3 + s]
        if size != 1 or stop[0] != a + 4 + s or argument_hits(b, route, s) != expected:
            return False
        seq = t.words[s]
        if s and seq[a + 2] != ("", "Old location empty."):
            return False
        cues = {seq[pos][0] for pos in expected[1:]}
        if cues != {cue}:
            return False
    return True


def inspect_arguments(b, flows):
    for route in arguments(b, flows):
        t, indices, source, formal, consumer = route
        for s in (0, 1):
            seq = t.words[s]
            hits = argument_hits(b, route, s)
            if len(hits) == 4 and (not s or seq[hits[1]+1:hits[1]+2] == [("", "Old location empty.")]):
                b.d.stats["success move on producing call"] += 1
            else:
                b.d.flag(t.m, MISPLACED, [b.body, indices, source, formal, consumer, hits], s)


def indexed(b, flows):
    for j in b.kind["CallResult"]:
        q = subscript(b, j)
        if not q or not q.mutable:
            continue
        e = b.events[j]
        l = e["place"]["local"]
        ptr = dict(local=l, projection=["deref"])
        w = only(k for k in b.defs[l] if b.events[k]["place"] == ptr and b.events[k]["k"] == "Assignment")
        if w is None:
            continue
        store = b.events[w]
        a = store["at"]
        edit = written(b, w)
        n = only(k for k in b.peers(a, "LoanEnd") if edge_matches(b, q.loan, k)
                 and b.events[k]["successor"] == [a[0], a[1]+1])
        changed = only(b.peers(a, "ReferentWrite", ptr))
        if (n is None or changed is None or not edit or edit[6:8] != q.op[:2]
                or not path_to(b, j, w) or not path_to(b, q.loan, j)):
            continue
        drop = only(k for k in b.kind["DropSite"] if b.events[k]["place"] == ptr
                    and b.events[k]["replace"] and b.events[k]["normal"] == a
                    and path_to(b, j, k))
        if store["repr"]["glue"] != (drop is not None):
            continue
        owner = b.events[q.loan]["place"]["local"]
        for t in b.participants[owner]:
            m = t.m
            if m.role != "dot" or not all(on_site(b, k, m) for k in [j, w, n]):
                continue
            name = subject(b, q.loan, m)
            if not name:
                continue
            verb = "reborrow" if name.startswith("*") else "borrow"
            start = paired(b, q.loan, t,
                           quote(f"Rust {verb}s {name} mutably for {q.text}."),
                           "[Mm]" + quote(f"utable {verb} of {name} for {q.text}."))
            if drop is not None:
                action = t.match(quote(f"Rust drops the old element of {name} before storing the new one."),
                                 "[Dd]" + quote(f"rop the old element of {name} before replacing it."),
                                 context=qualifier(b, w))
            else:
                action = t.match("[Tt]" + quote(f"his assignment changes an element of {name}."),
                                 "[Ww]" + quote(f"rite to an element of {name}."), context=qualifier(b, w))
            end = t.match("[Tt]" + quote(f"he mutable borrow of {name} ends here."),
                          "[Tt]" + quote(f"he mutable borrow of {name} ends."), context=qualifier(b, n))
            if not action or not end:
                continue
            parts = [(w, action), (n, end)]
            if start:
                parts.insert(0, (q.loan, start))
                for c, maker, pair, put, k in flows:
                    if (using(b, w) == k and list(edit[10:12]) == c.site["span"]
                            and path_to(b, put, q.loan)):
                        earlier = extraction(b, pair, t)
                        if earlier:
                            parts.insert(0, (pair[1], earlier))
            yield t, parts


def guarded(b):
    # Reuse the independent guard traces, including the guard's
    # own destructor, and match the exact original loan to its end.
    guards(b)
    for events, cites, _ in b.conclusions:
        if len(cites) != 2 or not any(b.events[i]["k"] == "ReferentWrite" for i in events):
            continue
        w = only(i for i in events if b.events[i]["k"] == "Assignment")
        n = only(n for n in b.kind["LoanEnd"] if any(
            b.conclusions[k][1][0] == cites[0] and len(b.conclusions[k][1]) == 2
            and b.conclusions[k][1][1][0] == cites[1][0] for k in b.reasons[n]))
        if w is None or n is None or not path_to(b, w, n):
            continue
        t = b.by_target[cites[1][0]]
        if t.m.role != "dot":
            continue
        i = only(i for i in b.kind["Borrow"] if edge_matches(b, i, n))
        if i is None:
            continue
        name = subject(b, i, t.m)
        store = issue_store(b, i)
        flow = receiver_chain(b, i, store) if store is not None else None
        if not name or not flow or flow[0].target() != "borrow_mut" or flow[1] != 1:
            continue
        end = only(b.conclusions[k][1][-1] for k in b.reasons[n])
        if not end:
            continue
        parts = [(w, cites[1]), (n, end)]
        relay = only(k for k in b.kind["CallResult"] if b.events[k]["callee"] == "std::ops::Deref::deref"
                     and path_to(b, i, k) and path_to(b, k, flow[0].result)
                     and call(b, k) and call(b, k).args.get(1) == sole(b, store))
        if relay is not None:
            adjustment = t.match(quote(f"borrow_mut reborrows *{name} immutably."),
                                 "[Ii]" + quote(f"mmutable reborrow of *{name} for borrow_mut."),
                                 context=qualifier(b, relay))
            if adjustment:
                parts.insert(0, (relay, adjustment))
        yield t, parts


def inspect(d):
    if not any(candidate(m.words) for m in d.marks if m.hit):
        return
    targets = list(pointer_targets(d))
    for raw in d.bodies.values():
        b = Body(d, raw, targets)
        flows = list(payloads(b))
        inspect_arguments(b, flows)
        for route in (indexed(b, flows), guarded(b)):
            for t, parts in route:
                for s in (0, 1):
                    seen = [item[s+1] for _, item in parts]
                    if all(a+width <= z for (a, width), (z, _) in zip(seen, seen[1:])):
                        d.stats["ordered write and release"] += 1
                    else:
                        d.flag(t.m, REVERSED, [b.body, parts, [b.events[i]["at"] for i, _ in parts]], s)
