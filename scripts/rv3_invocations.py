"""Follow both operands of Fn::call at a call through an unnamed receiver."""
from rv3_observe import only, quote
from rv3_paths import check_path


def same_lane(b, event, m):
    if not m.lane:
        return True
    a, z = b.site(event)["callsite"]
    return all((leg := b.d.legs.get((b.body, key))) and leg[0] <= a < z <= leg[1]
               for key in m.lane.split("/"))


def source_arg(b, at, pack, maker, receipt):
    passed = b.events[pack]["place"]
    definition = b.definition(pack)
    if definition is None:
        return
    build = b.events[definition]
    shape = build.get("aggregate")
    if (not shape or shape["kind"] != "tuple" or build["place"] != passed
            or b.site(definition)["span"] != b.site(at)["span"]):
        return
    # Demand one observed transfer per argument before crediting
    # the tuple. No extra caption is needed for ABI packing.
    slots = set()
    refs = []
    sources = []
    for i in b.peers(build["at"], "Move"):
        argument = b.events[i]
        pos = argument["ordinal"]
        if (argument["op"] != "Aggregate" or argument["copy_type"] or not argument["move_out"]
                or pos in slots or pos >= shape["arity"]):
            continue
        j = b.definition(i)
        if j is None:
            continue
        stage = b.events[j]
        if stage["k"] != "Assignment" or stage["op"] != "Use":
            continue
        q = only(b.peers(stage["at"], "Move"))
        if q is None:
            continue
        origin = b.events[q]
        s = origin["place"]
        name = b.root(s["local"])
        if not name or origin["copy_type"] or not origin["move_out"] or s["projection"]:
            continue
        a, z = b.site(q)["span"]
        start, stop = b.site(at)["span"]
        if not start <= a < z <= stop:
            continue
        for t in b.participants[s["local"]]:
            m = t.m
            if (m.role != "dot" or not same_lane(b, q, m) or m.line != b.rows[q]["line"]
                    or m.column != name or (a, z) not in b.d.tokens.get(m.handle, ())):
                continue
            label = quote(name)
            why = quote(maker) + r"\."
            cite = t.match([label + " moves to the callable returned by " + why,
                            "You can’t use " + label + r"(?: until you assign it a new value)?\."],
                           [label + " moved to the callable returned by " + why,
                            r"Unusable(?: until reassigned)?\."],
                           context=lambda m, seq, i, n: check_path(b, q, m, seq[i][0]) and not seq[i+1][0])
            if cite:
                slots.add(pos)
                refs.append(cite)
                sources.extend((q,j,i))
                b.record([q, j, i], [cite, receipt], "moved argument %d of returned callable" % (pos + 1),
                         unbound="fn",via=(at,))
                break
    if slots and slots == set(range(shape["arity"])):
        b.record([definition, pack], refs + [receipt], "all arguments reach this invocation",
                         via=(*sources,at),unbound="fn")


def follows(b, point, end):
    """Unique normal continuation of a call, no later call or fork."""
    bb, pos = point
    seen = set()
    while bb != end[0]:
        if bb in seen:
            return False
        seen.add(bb)
        step = b.blocks[bb]
        if step.get("switch") or step.get("call_source"):
            return False
        edges = [p for p in step["targets"] if not b.blocks[p[0]]["cleanup"]]
        if len(edges) != 1:
            return False
        bb, pos = edges[0]
    return pos <= end[1]


def invocation(b, at):
    call = b.events[at]
    if (call.get("callable") != "Fn" or call["arity"] != 2 or not call["successor"]
            or call["place"]["projection"] or b.site(at)["macros"]):
        return
    actual = {b.events[i]["ordinal"]: i for i in b.peers(call["at"], "Move")}
    if set(actual) != {1, 2}:
        return
    first = b.definition(actual[1])
    if first is None:
        return
    ref = b.events[first]
    if ref["k"] != "Assignment" or ref["op"] != "Ref":
        return
    issue = only(b.peers(ref["at"], "Borrow"))
    if issue is None:
        return
    loan = b.events[issue]
    ix = loan["loan"]
    if (ix is None or loan["kind"] != "Shared" or loan["store"] != ref["place"]
            or any(loan[k] != val for k, val in b.raw["loans"][ix].items())):
        return
    producer = b.definition(issue)
    if producer is None:
        return
    origin = b.events[producer]
    if origin["k"] != "CallResult" or not origin["callee"] or not origin["successor"]:
        return
    maker = origin["callee"].split("::")[-1]
    x, y = b.site(producer)["span"]
    a, z = b.site(at)["span"]
    if not a <= x < y < z or b.site(producer)["macros"] or b.site(first)["span"] != [x, y]:
        return
    end = only(i for i in b.peers(call["at"], "LoanEnd", origin["place"])
               if b.events[i]["loan"] == ix and b.events[i]["successor"] == call["successor"])
    if end is None:
        return
    drop = only(i for i in b.kind["DropSite"] if b.events[i]["place"] == origin["place"]
                and not b.events[i]["replace"] and b.reaches(producer, i))
    if drop is None:
        return
    leave = b.events[drop]
    if leave["place"] not in leave["initialized"] or not follows(b, call["successor"], leave["at"]):
        return
    row = b.rows[at]["line"]
    if any(b.rows[i]["line"] != row for i in (producer, issue, drop)):
        return
    slot = call["place"]["local"]
    for t in b.lines[row]:
        m = t.m
        if not same_lane(b, at, m):
            continue
        if not slot:
            # Function logo, linked to the exact word in the code
            # panel for the producer of this receiver.
            if m.role != "fn" or not any(x <= j < k <= y and b.d.source[j:k].decode() == maker
                                         for j, k in b.d.tokens.get(m.handle, ())):
                continue
            long = r"This function returns the call’s result\."
            short = r"The call’s result is returned\."
        else:
            if (m.role != "dot" or not m.binding or m.binding.local != slot
                    or m.column != b.root(slot)):
                continue
            long = quote(m.column) + r" receives the call’s result\."
            short = quote(m.column) + r" gets the call’s result\."

        def context(mark, seq, i, n):
            return (check_path(b, at, mark, seq[i][0])
                    and not any(prefix for prefix, _ in seq[i+1:i+n]))

        name = quote(maker)
        matched = t.match(["Rust borrows the callable returned by " + name +
                           r" immutably until the call returns\.", r"The temporary goes out of scope\.", long],
                          ["Immutable borrow of " + name + r"’s result until the call returns\.",
                           r"The temporary leaves scope\.", short], context=context)
        if matched:
            ops = [producer, issue, first, actual[1], at, end, drop]
            b.record(ops, [matched], "call through a returned value, loan to normal return, temporary scope",
                         unbound="fn")
            # Any runtime drop still needs a destructor sentence.
            source_arg(b, at, actual[2], maker, matched)
            return


def invocations(b):
    for at in b.kind["CallResult"]:
        invocation(b, at)
