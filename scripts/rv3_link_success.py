"""Follow the successful path of a question mark into its destination.

The receipt at a new binding need not say how the operand was
evaluated. A call can take a prepared argument after a second test.
Require the two exact projections and a single, direct use of the
internal Continue binding, then identify the particular destination.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_contact import anchors, on_site, qualifier, resolved_use
from rv3_link_nested import ordinary
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_phases import input_call
from rv3_link_shared import shared_argument
from rv3_link_try import alternatives, operator, read_into, recipient, source
from rv3_observe import LEND, READS, only, quote
from rv3_paths import lowered, outcomes
from rv3_results import parameter
from rv3_transfers import using


def forward(b, c, arm):
    i, n = arm
    e = b.events[i]
    l = e["place"]["local"]
    r = only(k for k in b.users[l] if b.events[k]["k"] in READS | LEND)
    if (r is None or b.rows[i]["rule"] != "C8" or not path_to(b, i, r)
            or b.events[r]["place"] != e["place"] or not b.reaches(i, r)
            or b.events[r]["k"] != b.events[n]["k"]
            or erased(b.events[r]["type"]) != b.v[l]["ty"]):
        return
    put = only(k for k in b.peers(b.events[r]["at"], "Assignment") if using(b, k) == r)
    if (put is None or not read_into(b, put, r) or b.site(r) != b.site(put)
            or b.site(put)["macros"] or b.site(put)["span"] != c.site["span"]
            or b.site(put)["callsite"] != c.site["span"]):
        return
    return r, put


def count(b, n, test):
    """Count the forced success edges at the instruction under test."""
    cases = [x for x in outcomes(b, b.events[n]["at"][0]) if lowered(b, x, "QuestionMark")]
    if all(x[1] == "Continue" for x in cases) and any(x[4] == test for x in cases):
        return len(cases)


def wording(b, n, test, t, hit):
    path = agreement(t, hit)
    if not path or "fails" in path:
        return
    number = count(b, n, test)
    if ((number == 1 and "? succeeds" in path)
            or (number == 2 and "two ? operations succeed" in path)):
        return path


def receiver(b, c, arg, maker):
    """A method on a named shared reference returned the operand of ?."""
    if b.events[maker]["k"] != "CallResult" or b.events[maker]["arity"] != 1:
        return
    for u in b.kind["Borrow"]:
        if b.site(u)["line"] != c.site["line"] or not (pair := shared_argument(b, u)):
            continue
        w, sent = pair
        inner = input_call(b, w, sent)
        if (not ordinary(b, inner) or inner.result != maker or inner.written[-1] != "method"
                or not inner.block.get("method") or not b.events[w]["auto_ref"]
                or inner.args != {1: sent} or not path_to(b, w, sent)):
            continue
        l = b.events[u]["place"]["local"]
        span = b.site(u)["span"]
        if (not resolved_use(b, l, span, True)
                or list(inner.argument(0)[:2]) != span or b.site(w) != b.site(u)):
            continue
        copied = b.events[arg]["copy_type"]
        name = inner.target()
        action, short = ("goes", "Transfer of") if copied else ("moves", "Move from")
        for t, _ in anchors(b, l):
            m = t.m
            if (m.endpoints != (m.handle, None) or m.line != m.end
                    or not all(on_site(b, x, m) for x in (u, maker, arg))):
                continue
            hit = t.match("[Tt]he result of " + quote(name + " " + action + " to the ? operator."),
                          quote(short + " " + name + "’s result to the ? operator."),
                          context=qualifier(b, maker))
            if agreement(t, hit) not in (None, "On this path, "):
                yield t, [hit], [u, w, sent]


def origin(b, c, arg, maker):
    n = using(b, maker)
    if n is not None:
        for t, refs in source(b, c, maker, n):
            yield t, refs, [n]
    elif b.events[maker]["k"] == "CallResult":
        yield from receiver(b, c, arg, maker)


def position(b, put):
    sent = sole(b, put, {"Move"})
    if sent is None:
        return
    e = b.events[sent]
    outer = input_call(b, put, sent)
    if (not ordinary(b, outer) or not e["move_out"]
            or b.v[e["place"]["local"]]["copy_type"] != e["copy_type"]
            or b.site(put) != outer.block["arguments"][e["ordinal"] - 1]):
        return
    slot = e["ordinal"]
    formal = parameter(outer, slot)
    arity = len(outer.block["arguments"])
    if outer.written[-1] == "method":
        recv = outer.argument(0)
        if (not outer.block.get("method") or slot == 1 or not recv
                or list(recv[:2]) != outer.block["arguments"][0]["span"]
                or recv[1] > outer.written[6]):
            return
        arity -= 1
    if formal:
        body = only(q for q in b.d.bodies.values() if q["name"] == outer.block["callee"])
        var = only(x for x in body["vars"][slot]["names"] if x["name"] == formal)
        if (not var or var["place"] != dict(local=slot, projection=[])
                or only(k for k in outer.args if parameter(outer, k) == formal) != slot):
            return
        return sent, outer, formal + " in " + outer.target()
    if arity == 1:
        return sent, outer, outer.target()


def argument(b, data, arms, r, put):
    c, arg, maker = data
    (i, n), negative, test = arms
    found = position(b, put)
    if not found:
        return
    sent, outer, name = found
    copied = b.events[r]["copy_type"]
    if (not copied or b.v[b.events[r]["place"]["local"]]["ref"]
            or b.reasons[put] or b.rows[put]["rule"]):
        return
    for t, refs, via in origin(b, c, arg, maker):
        m = t.m
        if not all(on_site(b, x, m) for x in (n, r, sent)):
            continue
        start = t.match(r"[Tt]his copies the success value from \?\.",
                        r"[Cc]opy from the success value from \?\.", context=qualifier(b, n))
        tail = quote(" the success value for " + name + ".")
        stage = t.match("[Tt]his copies" + tail, "[Cc]opy" + tail, context=qualifier(b, r))
        passed = t.match("[Tt]his passes the prepared success value to " + quote(name + "."),
                         "[Tt]he success value goes to " + quote(name + "."), context=qualifier(b, sent))
        first = wording(b, n, test[1], t, start)
        if (not first or wording(b, r, test[1], t, stage) != first
                or not wording(b, sent, test[1], t, passed)):
            continue
        if any(not start[k][0] < stage[k][0] < passed[k][0] for k in (1, 2)):
            continue
        b.record([n, i, r, put, sent], [*refs, start, stage, passed], "success copy prepared then passed",
                 via=[*via, maker, arg, c.result, *test, *negative, outer.result])
        return


def success_bindings(b):
    for j in b.kind["CallResult"]:
        if b.blocks[b.events[j]["at"][0]].get("lang") != "TryBranch":
            continue
        data = operator(b, j)
        if not data:
            continue
        c, arg, maker = data
        arms = alternatives(b, c)
        if not arms or not path_to(b, maker, arg):
            continue
        positive, negative, test = arms
        chain = forward(b, c, positive)
        if not chain:
            continue
        r, put = chain
        l = b.events[put]["place"]["local"]
        v = b.v[l]
        if b.scratch(l):
            argument(b, data, arms, r, put)
            continue
        if (not b.root(l) or not v["user"] or v["guard_ref"] or not v.get("pattern")
                or b.reasons[put] or b.rows[put]["rule"] or v["pattern"]["macros"]
                or only(k for k in b.defs[l] if b.site(k)["span"] == c.site["span"]) != put):
            continue
        recipient(b, c, positive, [], [maker, arg, j, *test, *negative],
                  applies=lambda t, hit: wording(b, put, test[1], t, hit))
