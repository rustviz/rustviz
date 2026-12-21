"""A shared reference returned by one call and passed to the next.

Resolve the incoming addresses in written order, including two
different formals supplied by one owner. Then check the single normal
result and the exact receiving argument. A compiler adjustment may
reborrow the result, or the argument may take the reference directly.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import on_site, qualifier, resolved_use
from rv3_link_address import address_chain, formal
from rv3_link_call_ends import continuous
from rv3_link_deref import includes
from rv3_link_shared import retires
from rv3_link_guards import origin as guard_origin
from rv3_link_issuance import paired, reference, subject, unique_path
from rv3_link_nested import ordinary
from rv3_link_patterns import path_to
from rv3_link_success import forward
from rv3_link_try import alternatives, operator
from rv3_observe import only, quote
from rv3_paths import check_path
from rv3_results import parameter


def written_call(b, c):
    if (not ordinary(b, c) or c.written[-1] != "call" or c.block.get("method") or c.site["lowering"]
            or only(c.names()) != c.function or c.target() != c.function
            or only(h for h in b.d.hir["application"] if h[4] == b.owner and h[2:4] == c.written[2:4]
                    and b.d.source[h[6]:h[7]].decode() == c.function) != c.written):
        return
    return only(raw for raw in b.d.bodies.values() if raw["name"] == c.block["callee"])


def receiver(b, inner):
    # Screen for the product's normal MIR edge, unique use and inferred
    # shared adjustment. No audit records or prior coverage conclusions.
    try:
        from rv3_result_order import consumer
    except ModuleNotFoundError as error:
        if error.name != "rv3_result_order":
            raise
        return
    i = inner.result
    e = b.events[i]
    l = e["place"]["local"]
    v = b.v[l]
    raw = written_call(b, inner)
    if (not raw or not v["immutable_ref"] or not v["copy_type"] or v["ty"] != erased(e["type"])
            or raw["vars"][0]["ty"] != v["ty"] or not b.scratch(l) or e["place"]["projection"]
            or only(b.defs[l]) != i or b.body != b.owner):
        return
    flow = consumer(b, inner)
    if not flow:
        return
    outer, pos, adjusted = flow
    target = written_call(b, outer)
    if (not target or pos != 1 or outer.written_position(pos) != (1, 1)
            or not outer.argument(0) or outer.argument(0)[:5] != inner.written[:5]
            or not outer.written[7] < inner.written[0] < inner.written[1] < outer.written[1]):
        return
    move = outer.args[pos]
    moved = b.events[move]
    name = parameter(outer, pos)
    if (not name or not moved["copy_type"] or moved["place"]["projection"]
            or not path_to(b, i, move) or erased(moved["type"]) != v["ty"]):
        return
    dest = name + " in " + outer.function
    if adjusted:
        j = sole(b, i, {"Borrow"})
        a = reference(b, j)
        if (a is None or not b.events[a]["auto_ref"] or b.events[j]["loan"] is not None
                or b.definition(move) != a or b.events[a]["type"] != moved["type"]
                or b.site(j)["span"] != inner.site["span"] or b.site(j)["macros"]
                or formal(b, outer, pos) != name or not all(b.rows[q]["rule"] == "C8" for q in (j, a, move))):
            return
        return outer, [j, a, move], (f"{dest} receives an immutable reborrow of {inner.function}’s result.",
                                    f"Immutable reborrow of {inner.function}’s result for {dest}.")
    if b.definition(move) == i and moved["type"] == e["type"]:
        return outer, [move], (f"The result of {inner.function} goes to {dest}.",
                               f"{inner.function}’s result goes to {dest}.")


def inputs(b, inner):
    if set(inner.args) not in ({1}, {1, 2}):
        return
    parts = []
    for pos in range(1, len(inner.args) + 1):
        arg = inner.argument(pos - 1)
        formal_name = formal(b, inner, pos)
        if not arg or not formal_name or inner.written_position(pos) != (pos, len(inner.args)):
            return
        i = only(j for j in b.kind["Borrow"] if b.site(j)["span"] == list(arg[:2])
                 and b.root(b.events[j]["place"]["local"]))
        chain = address_chain(b, i) if i is not None else None
        if (not chain or chain[0].result != inner.result or chain[1] != pos
                or chain[2][-1] != inner.args[pos] or parts and parts[-1][2][1] >= arg[0]):
            return
        l = b.events[i]["place"]["local"]
        span = (arg[0] + 1, arg[1])
        if b.source(i) != "&" + b.root(l) or not resolved_use(b, l, list(span), True):
            return
        parts.append((l, chain[2], span, formal_name))
    return parts


def question(b, outer, info):
    """A question can separate the input call from the loan-end dot.

    The source panel may have no links on the nested operand tokens
    here. Prove the exact initializer through Try::branch and Continue
    to the binding on the outer glyph, in addition to both HIR uses.
    """
    j = sole(b, outer.result, {"Move"})
    op = j is not None and call(b, j)
    data = op and operator(b, op.result)
    if (not data or data[1:] != (j, outer.result) or list(info[:2]) != op.site["span"]
            or b.d.source[info[1]-1:info[1]] != b"?" or not (arms := alternatives(b, op))):
        return
    step = forward(b, op, arms[0])
    init = only(h for h in b.d.hir["initializer"] if h[:5] == info)
    if not step or not init:
        return
    k = b.events[step[1]]["place"]["local"]
    name = b.root(k)
    key = b.d.by_definition.get((b.body, *init[10:12]))
    if (not key or key.local != k or key.name != name or only(b.defs[k]) != step[1]
            or b.events[step[1]]["place"]["projection"]):
        return
    t = only(t for t in b.lines[info[2]] if t.m.role == "fn" and t.m.symbols == (outer.function, name))
    if not t:
        return
    m = t.m
    tag = m.endpoints[1]
    if (m.column or m.binding or m.end != m.line or m.endpoints[0] or b.binding(m, tag) != key
            or init[10:12] not in b.d.tokens[tag] or not on_site(b, j, m) or not on_site(b, outer.result, m)):
        return
    full = "[Tt]" + quote(f"he result of {outer.function} goes to the ? operator.")
    brief = "[Tt]" + quote(f"ransfer of {outer.function}’s result to the ? operator.")
    hit = t.match(full, brief, context=qualifier(b, outer.result))
    if hit and hit[1:] == ([0, 1], [0, 1]) and t.words[0][0][0] == t.words[1][0][0]:
        return hit, [j, op.result, *arms[0], *step]


def carrier(b, inner, outer, t, items, forms, shortened):
    m = t.m
    key = m.binding
    if (not key or key.body != b.body or key.local != items[0][0] or m.symbols[1] or m.symbols[0].partition("@")[0] != key.name
            or (key.start, key.stop) not in b.d.tokens[m.handle] or not on_site(b, inner.result, m)
            or not on_site(b, outer.result, m) or m.role == "call" and m.lane):
        return
    expected = []
    starts = {steps[0] for _, steps, _, _ in items}
    for l, steps, token, param in items:
        name = subject(b, steps[0], m, roles=("call", "dot"))
        if name != b.root(l) or not shortened and token not in b.d.tokens[m.handle]:
            return
        dest = param + " in " + inner.function
        expected.append((f"{dest} receives an immutable reborrow of &{name}.",
                         f"Immutable reborrow of &{name} for {dest}."))
    if forms:
        expected.append(forms)
    if any(len(seq) < len(expected) for seq in t.words):
        return
    cue = t.words[0][0][0]
    if (cue == "On this path, " or not check_path(b, inner.result, m, cue)
            or not check_path(b, outer.result, m, cue) or any(
                not unique_path(b, j, m, cue, distinguished=starts - {j}) for j in starts)):
        return
    for s, seq in enumerate(t.words):
        for pos, words in enumerate(expected):
            text = words[s]
            if s and not pos and cue:
                text = "i" + text[1:]
            if (seq[pos] != (cue if pos == 0 else "", text)
                    or sum(w == text for _, w in seq) != 1):
                return
    return (t.target, [0, len(expected)], [0, len(expected)])


def release_dot(b, inner, outer, t, parts):
    """The question can leave only the two matching ends on this dot."""
    if len(parts) != 2 or t.m.lane or t.m.symbols[1]:
        return
    refs, via = [], []
    for pos, (_, steps, _, name) in enumerate(parts):
        i = steps[0]
        end = retires(b, i, outer)
        label = subject(b, i, t.m)
        if (end is None or not label or not continuous(b, i, end)
                or not on_site(b, end, t.m) or not check_path(b, end, t.m, "")):
            return
        common = f"The immutable borrow of {label} used for {name} in {inner.function} ends"
        full = quote(f"{common} when {outer.function} returns.")
        brief = quote(f"{common} on return from {outer.function}.")
        hit = t.match(full, brief, context=qualifier(b, end))
        if (not hit or hit[1:] != ([pos, 1], [pos, 1]) or any(seq[pos][0] for seq in t.words)):
            return
        refs.append(hit)
        via.append(end)
    return refs, via


def proof(b, inner, outer, items, forms):
    refs, extra = [], []
    questions = [h for h in b.d.hir["question"] if h[4] == b.owner
                 and h[:2] == (outer.written[0], outer.written[1] + 1)]
    if questions:
        if len(questions) != 1 or not (q := question(b, outer, questions[0])):
            return
        extra.extend(q[1])
    for local in dict.fromkeys(x[0] for x in items):
        pieces = [x for x in items if x[0] == local]
        relay = forms if local == items[0][0] else None
        targets = [t for t in b.participants[local] if t.m.line == inner.written[2]]
        trigger = only(t for t in targets if t.m.role == "call")
        if not trigger:
            return
        start = carrier(b, inner, outer, trigger, pieces, relay, questions)
        if not start:
            return
        refs.append(start)
        dots = [t for t in targets if t.m.role == "dot" and t.m.handle == trigger.m.handle
                and t.m.symbols == trigger.m.symbols and t.m.binding == trigger.m.binding]
        received = only(hit for t in dots if (hit := carrier(b, inner, outer, t, pieces, relay, questions)))
        if received:
            if b.by_target[received[0]].words[0][0][0] != trigger.words[0][0][0]:
                return
            refs.append(received)
        elif questions and len(dots) == 1 and (lost := release_dot(b, inner, outer, dots[0], pieces)):
            refs.extend(lost[0])
            extra.extend(lost[1])
        else:
            return
    if questions:
        refs.append(q[0])
    return refs, extra


def shared_results(b):
    for i in b.kind["CallResult"]:
        if b.rows[i]["rule"] or b.reasons[i] or not b.v[b.events[i]["place"]["local"]]["immutable_ref"]:
            continue
        inner = call(b, i)
        data = inner and receiver(b, inner)
        if not data:
            continue
        outer, transfer, forms = data
        parts = inputs(b, inner)
        if parts and (result := proof(b, inner, outer, parts, forms)):
            refs, extra = result
            keys = [i] + (transfer if len(transfer) == 1 and not b.rows[transfer[0]]["rule"] else [])
            via = [n for _, steps, _, _ in parts for n in steps]
            b.record(keys, refs, "nested shared result delivered after its inputs",
                     via=[*via, outer.result, *extra, *(j for j in transfer if j not in keys)])


def guarded(b, view, reader):
    """A match guard borrows the bound &String through a guard slot.

    Both the implicit dereference and the str method share one written
    application. Require the two MIR calls and the intermediate &str.
    """
    origin = guard_origin(b, view)
    if not origin:
        return
    guard, slot, g, _, _, tag, via = origin
    q = b.events[guard]
    l = q["place"]["local"]
    if (tag != "Some" or q["place"]["projection"] or not b.root(l)
            or b.v[l]["ty"] != "&std::string::String" or b.v[q["store"]["local"]]["ty"] != "&&std::string::String"):
        return
    i = only(n for n in b.kind["Borrow"] if b.events[n]["place"] == dict(q["store"], projection=["deref", "deref"])
             and b.reaches(slot, n))
    if i is None or b.events[i]["kind"] != "Shared" or (a := reference(b, i)) is None:
        return
    moved = sole(b, a, {"Move"})
    inner = moved is not None and call(b, moved)
    if (not inner or not inner.written or inner.args != {1: moved}
            or inner.block["callee"] != "std::ops::Deref::deref"
            or inner.block["call_source"] != "OverloadedOperator" or not inner.block.get("method")
            or b.definition(moved) != a or not b.events[moved]["move_out"] or not b.events[moved]["copy_type"]
            or b.events[moved]["type"] != b.events[a]["type"] or erased(b.events[a]["type"]) != b.v[l]["ty"]
            or erased(b.events[inner.result]["type"]) != "&str" or not includes(b, i, inner.result)):
        return
    flow = reader.consumer(b, inner)
    if not flow:
        return
    outer, pos, adjusted = flow
    use = outer.argument(0)
    fn = outer.function
    j = sole(b, inner.result, {"Borrow"})
    if (not adjusted or pos != 1 or not ordinary(b, outer) or inner.written != outer.written
            or outer.written[-2:] != (1, "method") or outer.target() != fn or outer.block["callee"]
            != "std::str::<impl str>::" + fn or not outer.block.get("method")
            or not use or use[:2] != tuple(b.site(i)["span"]) or b.site(j)["span"] != b.site(i)["span"]
            or inner.site["macros"] or inner.site["span"] != outer.site["span"]
            or not g[0] <= use[0] < use[1] < inner.written[1] <= g[1]
            or any(c.block["arguments"][0]["span"] != list(use[:2]) for c in (inner, outer))
            or not resolved_use(b, l, list(use[:2]), True)):
        return
    stage = reference(b, j)
    k = outer.args[1]
    if (stage is None or not b.events[stage]["auto_ref"] or not b.events[k]["copy_type"]
            or erased(b.events[k]["type"]) != "&str" or b.events[stage]["type"] != b.events[k]["type"]
            or b.definition(k) != stage or not includes(b, i, outer.result)
            or not all(b.rows[z]["rule"] == "C8" for z in (j, stage, k))):
        return
    # The guard borrows the reference slot, not its referent. Its
    # exact NLL edge separates the two steps on *s in both captions.
    cut = only(n for n in b.peers(b.events[i]["at"], "LoanEnd", q["place"])
               if b.events[n]["successor"] == b.events[inner.result]["at"]
               and continuous(b, guard, n))
    if cut is None:
        return
    receipts = []
    cue = "When Rust matches Some, "
    name = b.root(l)
    for role in ("dot", "call"):
        t = only(t for t in b.participants[l] if t.m.line == use[2] and t.m.role == role)
        if not t:
            return
        m = t.m
        key = m.binding
        if (not key or key.name != name or key.body != b.body or key.local != l
                or m.lane or m.line != m.end or m.endpoints != (m.handle, None)
                or m.symbols[0].partition("@")[0] != name or m.symbols[1] or m.column != name
                or not {use[:2], (key.start, key.stop)} <= b.d.tokens[m.handle]
                or not all(on_site(b, u, m) and check_path(b, u, m, cue)
                           for u in (i, cut, inner.result, j, outer.result))):
            return
        incoming = paired(b, i, t, quote(f"{fn} borrows *{name} immutably."),
                          quote(f"immutable borrow of *{name} for {fn}."))
        sent = paired(b, inner.result, t, quote(f"{fn} reborrows the slice from {name} immutably."),
                      quote(f"immutable reborrow of the slice from {name} for {fn}."))
        ended = paired(b, guard, t, quote(f"the immutable borrow of {name} ends here."),
                       quote(f"the immutable borrow of {name} ends."))
        if not all(reader.distinct(t, hit) for hit in (incoming, ended, sent)):
            return
        for seq, (start, _), (mid, _), (last, _) in zip(
                t.words, incoming[1:], ended[1:], sent[1:], strict=True):
            if (mid != start+1 or last != mid+1
                    or any(seq[idx][0] != cue for idx in (start, mid, last))):
                return
        receipts.extend([incoming, ended, sent])
    # Only the assignment of the input borrow is stated. Reborrowing
    # the slice does not describe passing &String to Deref or the &str
    # it returns. Keep those steps as prerequisites for identification.
    return [a], receipts, [view, guard, slot, *via, i, cut, moved, inner.result,
                           j, stage, k, outer.result]


def result_relays(b):
    shared_results(b)
    if b.kind["GuardView"]:
        try:
            import rv3_result_order as reader
        except ModuleNotFoundError as error:
            if error.name != "rv3_result_order":
                raise
            return
        for view in b.kind["GuardView"]:
            if data := guarded(b, view, reader):
                keys, refs, via = data
                if all(not b.rows[k]["rule"] and not b.reasons[k] for k in keys):
                    b.record(keys, refs, "borrow of the guarded String for a str method", via=via)
