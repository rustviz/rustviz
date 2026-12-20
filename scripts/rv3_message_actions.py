"""Separate a user's written guard or assertion actions from expansion.

Reconstruct a direct call, the exact assignment to its argument, and
the lifetime at the return. A formatting operation in the same macro
is never enough to identify the source value being borrowed.
"""
from rv3_borrows import edge_matches, issue_store
from rv3_calls import call
from rv3_contact import column
from rv3_guard_positions import identity, on_attempt
from rv3_guard_transfers import dots, judge, real
from rv3_inventory import loc
from rv3_observe import Body, only, pointer_targets
from rv3_panic_paths import reporter
from rv3_paths import outcomes, written_row

MESSAGE = "When assert! evaluates its message, "


def argument(b, n):
    c = call(b, n)
    if (not c or not c.written or len(c.args) != 1 or 1 not in c.args
            or not real(b, b.events[n]["at"][0]) or b.site(n)["macros"]):
        return
    read = c.args[1]
    w = b.definition(read)
    if w is None or not b.reaches(w, read):
        return
    i = only(k for k in b.peers(b.events[w]["at"], ("Borrow", "Reservation"))
             if issue_store(b, k) == w)
    if i is None:
        return
    e = b.events[i]
    arg = b.events[read]
    r = b.events[n]
    if (e["store"] != arg["place"] or e["store"]["projection"] or arg["k"] != "Move"
            or b.site(i)["macros"] or e["at"][0] != r["at"][0]
            or tuple(b.site(i)["span"]) != tuple(c.block["arguments"][0]["span"])):
        return
    end = only(j for j in b.kind["LoanEnd"] if b.events[j]["at"] == r["at"]
               and b.events[j]["successor"] == r["successor"] and edge_matches(b, i, j))
    if end is not None:
        return c, i, w, read, end


def drop_reference(b, n, proof):
    c, i, w, read, end = proof
    if c.block["callee"] != "std::mem::drop" or c.written[-1] != "call":
        return
    q = b.events[i]
    if q["kind"] != "Shared" or q["place"]["projection"] != ["deref"]:
        return
    l = q["place"]["local"]
    if not b.v[l]["guard_ref"]:
        return
    for v in b.kind["GuardView"]:
        info = identity(b, v)
        if not info:
            continue
        start, init, g, name = info
        source = b.events[start]["place"]["local"]
        if (b.events[start]["store"]["local"] != l or not b.reaches(init, i)
                or b.events[start]["at"][0] != q["at"][0]
                or not g[0] <= c.written[0] < c.written[1] <= g[1]):
            continue
        row = written_row(b, n)
        want = f"On L{row}, drop borrows {name} immutably until return."
        for style in range(2):
            chosen = only(t for t in dots(b, source) if t.m.line == written_row(b, start)
                          and on_attempt(b, g, t.m) and t.m.words[style].endswith(" " + want)
                          and t.m.words[style].count(want) == 1)
            judge(b, source, style, "guard reference passed to drop",
                  [v, i, w, read, n, end, row], chosen)


def message_arm(b, n):
    """Work backward to the decision and forward to the reporter.
    Only the direct path containing this written method qualifies."""
    a, z = b.site(n)["span"]
    goal = b.events[n]["at"][0]
    for kind, yes, split, entry, _ in outcomes(b, goal):
        if kind != "bool" or not real(b, split) or yes:
            continue
        start, stop = b.sites[loc(b.blocks[split]["end"])]["span"]
        seen = set()
        k = entry
        while k not in seen and real(b, k):
            seen.add(k)
            block = b.blocks[k]
            window = reporter(b.raw, block)
            if window:
                x, y = window
                if (block["failure_macro"] == "assert_macro" and goal in seen
                        and x <= start < stop < a < z <= y):
                    lane = only(key for (owner, key), arm in b.d.legs.items()
                                if owner == b.owner and arm[-1] == "if"
                                and arm[:2] == arm[4:6] == arm[8:10] == window)
                    if lane:
                        return lane, seen, k
                break
            if block.get("switch"):
                break
            target = only(t for t, j in block["targets"] if not j and not b.blocks[t]["cleanup"])
            if target is None:
                break
            k = target

def same_reference(b, init, i, route):
    """The only admitted interruption is one previous reborrow.
    Check the store, activation, call and end at its normal successor,
    and allow just those accesses in the definition-to-use walk."""
    if b.reaches(init, i):
        return True
    addr = b.events[i]
    if addr["kind"] != "Shared" or addr["place"]["projection"] != ["deref"]:
        return False
    entry = (addr["at"][0], 0)
    prev = only(b.pred.get(entry, ()))
    if not prev:
        return False
    n = only(k for k in b.kind["CallResult"] if tuple(b.events[k]["at"]) == prev)
    if n is None or prev[0] not in route or not (proof := argument(b, n)):
        return False
    c, start, w, passed, stop = proof
    r = b.events[start]
    if (c.written[-1] != "method" or not c.block.get("method")
            or r["k"] != "Reservation" or r["kind"] != "Mut { kind: TwoPhaseBorrow }"
            or r["place"] != addr["place"] or tuple(b.events[stop]["successor"]) != entry
            or not b.reaches(init, start)):
        return False
    use = only(j for j in b.kind["Activation"] if tuple(b.events[j]["at"]) == prev
               and b.events[j]["loan"] == r["loan"] and b.events[j]["place"] == r["place"])
    if use is None or b.raw["loans"][r["loan"]].get("activate") != list(prev):
        return False
    # Other outgoing LoanEnd events at the same cut refer to cleanup.
    losses = {j for j in b.at[loc(prev)] if b.events[j]["k"] == "LoanEnd"
              and b.events[j]["loan"] == r["loan"] and b.events[j]["place"] == r["place"]
              and (j == stop or b.blocks[b.events[j]["successor"][0]]["cleanup"])}
    return b._reaches(init, i, sibling=({start, use} | losses).__contains__)


def student_method(b, n, proof, arm):
    c, i, w, arg, end = proof
    lane, route, report = arm
    if c.written[-1] != "method" or not c.block.get("method"):
        return
    q = b.events[i]
    l = q["place"]["local"]
    orig = b.root(l)
    if not orig or not b.v[l]["user"]:
        return
    row = written_row(b, n)
    use = b.events[n]
    done = b.events[end]
    method = c.function
    evidence = [c.written[:4], i, w, arg, n, end, report]
    if q["place"]["projection"] == ["deref"]:
        parent = only(k for k in b.kind["Borrow"] if b.events[k]["store"] ==
                      {"local": l, "projection": []} and b.events[k]["at"][0] in route
                      and b.events[k]["kind"] == "Mut { kind: Default }" and
                      not b.events[k]["place"]["projection"])
        if (parent is None or (init := issue_store(b, parent)) is None or not same_reference(b, init, i, route)
                or not b.v[l]["ref"] or b.v[l]["immutable_ref"]):
            return
        source = b.events[parent]["place"]["local"]
        root = b.root(source)
        if not root:
            return
        if q["k"] == "Reservation" and q["kind"] == "Mut { kind: TwoPhaseBorrow }":
            when = only(j for j in b.kind["Activation"] if b.events[j]["at"] == use["at"]
                        and b.events[j]["loan"] == q["loan"] and b.events[j]["place"] == q["place"])
            if when is None or b.raw["loans"][q["loan"]].get("activate") != use["at"]:
                return
            full = f"{method} borrows *{orig} mutably until the call returns."
            brief = f"mutable borrow of *{orig} for {method} until return."
            for style, text in enumerate((full, brief)):
                carrier = only(t for t in b.lines[row] if t.m.role == "fn"
                               and t.m.line == t.m.end and not t.m.lane
                               and t.m.words[style] == MESSAGE + text)
                judge(b, l, style, "assertion message activation", [parent, when, *evidence], carrier)
        elif q["k"] == "Borrow" and q["kind"] == "Shared":
            stop = only(k for k in b.kind["LoanEnd"] if b.events[k]["at"] == done["at"]
                        and b.events[k]["successor"] == done["successor"]
                        and edge_matches(b, parent, k))
            if stop is None:
                return
            for style in range(2):
                label = (f"immutable borrow of *{orig} for {method}." if style
                         else f"{method} borrows *{orig} immutably.")
                suffix = (f"ends on return from {method}." if style else f"ends when {method} returns.")
                outer = f"The mutable borrow of {root} created for {orig} " + suffix
                short = f"The immutable borrow of *{orig} " + suffix
                target = only(t for t in dots(b, source) if t.m.line == row and t.m.lane == lane
                              and t.words[style] == [(MESSAGE, label), ("", outer), ("", short)])
                judge(b, source, style, "assertion message reborrow",
                      [parent, stop, *evidence], target)
        return
    if q["place"]["projection"] or q["kind"] != "Shared":
        return
    result = use["place"]
    tmp = result["local"]
    if (not result["projection"] and b.v[tmp]["user"] and (name := b.root(tmp))
            and b.v[tmp]["copy_type"] and not b.v[tmp]["ref"] and not use["unit"]):
        for style in range(2):
            label = (f"immutable borrow of {orig} for {method}." if style
                     else f"{method} borrows {orig} immutably.")
            suffix = (f"ends on return from {method}." if style else f"ends when {method} returns.")
            release = f"the immutable borrow of {orig} " + suffix
            output = (f"{name} gets {method}’s result." if style
                      else f"{name} receives the value returned by {method}.")
            carrier = only(t for t in b.lines[row] if t.m.role == "fn"
                           and t.m.line == t.m.end and not t.m.lane
                           and t.words[style] == [(MESSAGE, label), ("", "T" + release[1:]),
                                                  ("", output)])
            judge(b, l, style, "assertion message result", [tmp, *evidence], carrier)
        return
    if result["projection"] or not b.scratch(tmp):
        return
    drop = only(j for j in b.users[tmp] if b.events[j]["k"] == "DropSite"
                and b.events[j]["place"] == result and b.events[j]["at"][0] in route
                and b.events[j]["drop_live"] and b.events[j]["glue"] and b.events[j]["tracked"]
                and result in b.events[j]["initialized"] and b.reaches(n, j)
                and written_row(b, j) == row)
    if drop is None:
        return
    for style in range(2):
        suffix = (f"ends on return from {method}." if style else f"ends when {method} returns.")
        label = f"the immutable borrow of {orig} " + suffix
        left = only(t for t in dots(b, l) if t.m.line == row and t.m.lane == lane
                    and t.words[style] == [
                        (MESSAGE, f"immutable borrow of {orig} for {method}." if style else
                         f"{method} borrows {orig} immutably."), (MESSAGE, label)])
        text = "this temporary dropped." if style else "Rust drops this temporary here."
        right = only(t for t in b.participants[tmp] if t.m.line == t.m.end == row
                     and t.m.role == "dot" and t.m.endpoints == (t.m.handle, None)
                     and t.m.binding == b.d.temp_bindings.get(t.m.handle)
                     and t.m.words[style] == MESSAGE + text)
        judge(b, l, style, "written message temporary and release", [drop, *evidence], left and right)


def inspect(d):
    messages = any(q.get("failure_macro") == "assert_macro" for raw in d.bodies.values()
                   for q in raw["blocks"])
    if not messages and not d.hir["guard"]:
        return
    targets = list(pointer_targets(d))
    for raw in d.bodies.values():
        b = Body(d, raw, targets)
        for n in b.kind["CallResult"]:
            if not (proof := argument(b, n)):
                continue
            if d.hir["guard"]:
                drop_reference(b, n, proof)
            if messages and (arm := message_arm(b, n)):
                student_method(b, n, proof, arm)
