"""An owned successful payload of ? with an explicit destination.

The input call, early return, the move out of Continue and the
recipient are different events. An unbound call glyph can prove its
transfer into ?, never placement in a sibling argument's temporary.
"""
from rv3_arguments import sole
from rv3_calls import call
from rv3_contact import access_name, column, on_site, resolved_use
from rv3_destruction import postdominates, single_runtime, verify_retained
from rv3_link_arguments import receipt
from rv3_link_index import subscript
from rv3_link_nested import ordinary
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_question_statements import converted, free
from rv3_link_success import count, forward, position as argument
from rv3_link_try import OPTION, alternatives, extraction, operator
from rv3_link_try_inputs import exit_receipt, leaves
from rv3_members import position
from rv3_observe import only, quote
from rv3_paths import check_path
from rv3_receipts import inputs
from rv3_transfers import noncopy, using
from rv3_writes import written


def preparation(b, c, arg, i, plus):
    m = call(b, i)
    a, z = c.site["span"]
    if (not ordinary(b, m) or m.result != i or m.written[-2:] != (0, "call") or m.args
            or m.written[:2] != (a, z - 1) or m.target() != m.function or m.site["lowering"]
            or not path_to(b, i, arg) or b.d.source[z - 1:z] != b"?" or b.body != b.owner
            or not noncopy(b.events[arg]) or b.events[i]["type"] != b.events[arg]["type"]
            or only(h for h in b.d.hir["question"] if h[4] == b.owner and h[2] <= m.written[2] <= h[3])
            != (*c.site["span"], m.written[2], m.written[2], b.owner)):
        return
    step = forward(b, c, plus)
    if not step:
        return
    r, w = step
    p = b.events[w]["place"]
    l = p["local"]
    v = b.v[l]
    if (not b.scratch(l) or only(b.defs[l]) != w or v["source"] != b.site(w) or v["copy_type"]
            or v["ty"] != "std::string::String" or not v["needs_drop"] or b.events[w]["unsize_slice"]
            or not b.site(w) == b.site(plus[0]) == b.site(plus[1])
            or any(b.events[n]["type"] != v["ty"] for n in [*plus, r, w])):
        return
    return m, r, w


def branches(b, c, m, t, plus, minus, test, ret):
    mark = t.m
    name = m.target()
    if (mark.role != "fn" or mark.column or mark.binding or mark.line != mark.end or mark.lane
            or mark.symbols[0] != name or mark.endpoints[0] or not on_site(b, m.result, mark)
            or not on_site(b, c.args[1], mark) or not on_site(b, minus[1], mark)
            or not on_site(b, ret, mark) or not leaves(b, c, ret, mark)):
        return
    tokens = b.d.tokens.get(mark.handle)
    if not tokens or any(b.d.source[x:y].decode() != name for x, y in tokens):
        return
    launch = receipt(b, t, m.result, "[Tt]" + quote(f"he result of {name} moves to the ? operator."),
                     "[Mm]" + quote(f"ove from {name}’s result to the ? operator."))
    fail = exit_receipt(b, c, minus[1], t)
    start, end = agreement(t, launch), agreement(t, fail)
    if start is None or start == "On this path, " or not end or not check_path(b, c.args[1], mark, start):
        return
    if any(sum(x) != y[0] for x, y in zip(launch[1:], fail[1:], strict=True)):
        from rv3_write_order import intervening_success
        if not intervening_success(b, c, m, t, plus, launch, fail):
            return
    number = count(b, plus[1], test[1])
    if number == 1:
        option = b.events[c.args[1]]["type"].startswith(OPTION)
        label = "If the option is None, " if option else "If the result is Err, "
        if not start and end == label:
            return [launch, fail], "When ? succeeds, "
        if start and end.endswith(" and ? fails, ") and check_path(b, minus[1], mark, end):
            return [launch, fail], end[:-len("fails, ")] + "succeeds, "
    if number == 2 and end == "When one ? succeeds and the next fails, ":
        return [launch, fail], "After two ? operations succeed, "
    if number == 3 and end == "When two ? operations succeed and the next fails, ":
        return [launch, fail], "After three ? operations succeed, "


def store(b, n, w, t):
    """The last move into the place written on the left side."""
    z = only(b.peers(b.events[n]["at"], "Assignment"))
    if z is None or not path_to(b, w, n) or b.definition(n) != w or not noncopy(b.events[n]):
        return
    dest = b.events[z]
    p = dest["place"]
    l = p["local"]
    m = t.m
    if (not column(b, l, m, field=True) or not on_site(b, z, m) or b.site(n) != b.site(z)
            or b.events[n]["type"] != b.events[w]["type"] or not b.root(l)):
        return
    if dest.get("aggregate"):
        shape = dest["aggregate"]
        slot = b.events[n]["ordinal"]
        parts = inputs(b, z)
        if (shape["kind"] != "tuple" or not parts or parts.get(slot) != n
                or member(b, z, n) != tuple(b.site(w)["span"]) or p["projection"]):
            return
        name = position(b, z, [(z, slot)], m)
        if name and name == m.column:
            return name, [n], [z], "tuple"
        return
    op = written(b, z)
    s = b.site(z)
    name = access_name(b, z, m)
    if (not op or op[-1] != "assign" or list(op[10:12]) != b.site(w)["span"] or s["macros"]
            or not s["span"] == s["callsite"] == list(op[6:8]) or using(b, z) != n
            or dest["type"] != b.events[n]["type"] or dest["successor"] or dest["unsize_slice"]
            or not name or name != b.source(z) or name.lstrip("*") != m.column
            or not resolved_use(b, l, s["span"], not p["projection"])):
        return
    ref = list(b.peers(dest["at"], "ReferentWrite"))
    if b.v[l]["ref"]:
        if (p["projection"] != ["deref"] or b.v[l]["immutable_ref"] or len(ref) != 1
                or b.events[ref[0]]["place"] != p or b.events[ref[0]]["successor"] or b.site(ref[0]) != s):
            return
    elif ref:
        return
    old = only(k for k in b.kind["DropSite"] if b.events[k]["place"] == p
               and b.events[k]["replace"] and b.events[k]["normal"] == dest["at"])
    if old is None or not path_to(b, w, old):
        return
    run = only(k for k in b.peers(b.events[old]["at"], "RuntimeDrop", p) if not b.events[k]["cleanup"])
    if run is None or b.events[run]["type"] != dest["type"]:
        return
    state = "write"
    if guard := b.events[run].get("guard"):
        # On a partially moved input the old value is dropped on one
        # edge only. Returning from that drop rejoins the skip edge.
        site = b.events[old]
        graph = {node["bb"]: node for node in b.raw["runtime_graph"]}
        if (p["projection"] or not site["tracked"] or not site["drop_live"] or not site["glue"]
                or site["initialized"] != [p] or site["absent"] != [p] or site["glue_paths"] != [p]
                or b.events[run]["variant_gate"] or guard["switch"] not in graph
                or verify_retained(b, site, b.events[run], graph) != p
                or not postdominates(b.raw, site["at"], guard["switch"])
                or [j for j in graph[guard["on"]]["targets"] if j in graph and not graph[j]["cleanup"]]
                != [guard["off"]]):
            return
        state = "flag"
    return name, [n, z, *ref], [old, run], state


def received(b, plus, t, cue, n, name, state):
    if state == "write":
        delivery = receipt(b, t, n, quote(f"{name} receives the success value from ?."),
                           "[Ss]" + quote(f"tore the success value from ? in {name}."))
        loss = extraction(b, plus, t)
        if agreement(t, delivery) == cue == agreement(t, loss):
            return [delivery, loss]
        return
    # Here a single condition governs the entire adjacent sequence.
    give = quote(f"{name} receives the success value from ?.")
    own = quote(f"{name} now owns a String.")
    put = quote(f"Store the success value from ? in {name}.")
    has = quote(f"{name} owns a String.")
    ex = [quote("the value extracted by ? moves, leaving its old location empty.")]
    br = [quote("move from the success payload of ?."), quote("Old location empty.")]
    if state == "flag":
        ex.extend([quote(f"Rust checks a drop flag and drops {name} only if it still holds a value."), own, give])
        br.extend([quote(f"{name} dropped if initialized."), has, put])
    else:
        ex.extend([give, own])
        br.extend([put, has])
    part = receipt(b, t, n, ex, br)
    if (cue == "When ? succeeds, " and agreement(t, part) == cue
            and part[1:] == ([0, len(ex)], [0, len(br)])
            and all(len(seq) == len(pattern) and not any(head for head, _ in seq[1:])
                    for seq, pattern in zip(t.words, (ex, br), strict=True))):
        return [part]


def result(b, c, plus, w, glyph, cue):
    m = glyph.m
    key = b.binding(m, m.endpoints[1])
    if not key or key.body != b.body:
        return
    h = m.endpoints[1]
    for t in b.participants[key.local]:
        dot = t.m
        if (dot.role != "dot" or dot.handle != h or dot.endpoints != (h, None) or dot.binding != key
                or dot.symbols != (m.symbols[1], "") or b.d.columns[h] != dot.column
                or dot.line != dot.end or dot.line != m.line or dot.lane != m.lane
                or not on_site(b, w, dot) or not check_path(b, plus[1], dot, cue)):
            continue
        if key.local == b.events[w]["place"]["local"]:
            if [key.start, key.stop] != c.site["span"] or b.d.temp_bindings.get(h) != key:
                continue
            drop = only(k for k in b.kind["DropSite"] if b.events[k]["place"] == b.events[w]["place"]
                        and single_runtime(b, k) is not None and on_site(b, k, dot))
            if drop is None:
                continue
            hit = extraction(b, plus, t)
            finish = receipt(b, t, drop, quote("Rust drops this temporary here."),
                             quote("this temporary dropped."))
            if agreement(t, hit) == cue == agreement(t, finish):
                yield [], [hit, finish], [drop, single_runtime(b, drop)]
            continue
        n = sole(b, w)
        dest = store(b, n, w, t) if n is not None else None
        if not dest:
            continue
        name, ids, via, state = dest
        arrow = only(u for u in b.lines[m.line] if u.m.role == "arrow" and u.m.symbols == m.symbols
                     and u.m.endpoints == m.endpoints and u.m.lane == m.lane and u.m.end == m.end)
        if not arrow or b.binding(arrow.m, h) != key or not on_site(b, n, arrow.m):
            continue
        text = "[Mm]" + quote(f"ove from the success value from ? to {name}.")
        send = receipt(b, arrow, n, text, text)
        marks = received(b, plus, t, cue, n, name, state)
        if marks and agreement(arrow, send) == cue:
            yield ids, [send, *marks], via


def indexed(b, w):
    # The indexed destination has no arrow for the successful value.
    # Check the written RHS to locate the expression at the call glyph.
    n = sole(b, w)
    if n is None or not noncopy(b.events[n]) or b.definition(n) != w or not path_to(b, w, n):
        return
    z = only(b.peers(b.events[n]["at"], "Assignment"))
    if z is None or using(b, z) != n or b.events[z]["type"] != b.events[w]["type"]:
        return
    op = written(b, z)
    p = b.events[z]["place"]
    if (not op or op[-1] != "assign" or list(op[10:12]) != b.site(w)["span"]
            or p["projection"] != ["deref"] or b.site(z)["span"] != list(op[6:8])):
        return
    k = only(i for i in b.defs[p["local"]] if not b.events[i]["place"]["projection"])
    if k is None or not path_to(b, w, k) or not path_to(b, k, n):
        return
    view = subscript(b, k)
    if view and view.mutable and view.op[:2] == op[6:8]:
        return [view.loan, view.stage, view.moved, k, n, z]


def question_moves(b):
    for j in b.kind["CallResult"]:
        if b.blocks[b.events[j]["at"][0]].get("lang") != "TryBranch" or not (data := operator(b, j)):
            continue
        c, arg, i = data
        arms = alternatives(b, c)
        if not arms:
            continue
        plus, minus, test = arms
        start = preparation(b, c, arg, i, plus)
        tail = converted(b, c, plus, minus) if start else None
        if not tail:
            continue
        m, r, w = start
        for t in b.lines[c.site["line"]]:
            proof = branches(b, c, m, t, plus, minus, test, tail[-1])
            if not proof:
                continue
            hits, cue = proof
            # The conditional return certifies the failure path. It
            # does not describe copying the Break field or converting it.
            via = [j, *test, *tail]
            ids = [i, arg]
            if t.m.endpoints[1]:
                delivery = only(result(b, c, plus, w, t, cue))
                if not delivery:
                    continue
                extra, refs, steps = delivery
                hits.extend(refs)
                ids.extend([*plus, r, w, *extra])
                via.extend(steps)
                reason = "question mark moves its payload to the stated destination"
            else:
                if not free(b, t, t.m.line, m.target()) or not check_path(b, plus[1], t.m, cue):
                    continue
                if target := argument(b, w):
                    sent, outer, _ = target
                    via.extend([sent, outer.result])
                elif steps := indexed(b, w):
                    via.extend(steps)
                else:
                    continue
                via.extend([*plus, r, w])
                reason = "owned result supplied to question mark within an expression"
            fresh = [k for k in ids if not b.rows[k]["rule"] and not b.reasons[k]]
            if fresh:
                b.record(fresh, hits, reason, via=[*via, *(k for k in ids if k not in fresh)], unbound="fn")
            break
