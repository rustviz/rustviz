"""A call consumes a binding before a separate assignment on the same row.

The recovery clause is only valid for the first store after the move.
Check the incoming absence on that exact replacement edge and identify
the RHS of the restoration independently of the consuming call.
"""
import re

from rv3_arguments import sole
from rv3_borrows import erased, issued
from rv3_link_deref import includes
from rv3_receipts import inputs
from rv3_contact import anchors, on_site, qualifier, resolved_use
from rv3_link_call_reassignments import previous, source
from rv3_link_consumed import destinations, linked, passage
from rv3_link_nested import ordinary
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_updates import dot
from rv3_link_whole_returns import origin
from rv3_observe import only, quote
from rv3_paths import check_path, written_row
from rv3_transfers import arrow_phrase, noncopy, using
from rv3_writes import written


def writes(b, n, c, m):
    p = b.events[n]["place"]
    l = p["local"]
    for d in b.kind["DropSite"]:
        r = b.events[d]
        if (r["place"] != p or not r["tracked"] or not r["glue"] or not r["replace"]
                or not path_to(b, c.result, d) or not dot(b, d, m)):
            continue
        w = only(b.peers(r["normal"], "Assignment", p))
        if w is None or previous(b, w, d) != n:
            continue
        op = written(b, w)
        a = using(b, w)
        v = b.definition(a) if a is not None else None
        if (not op or op[-1] != "assign" or op[0] <= c.written[1] or v is None
                or op[6:8] != tuple(b.site(w)["span"]) or op[6:8] not in b.d.tokens[m.handle]
                or not resolved_use(b, l, list(op[6:8]), True) or b.site(d) != b.site(w)
                or not only(h for h in b.d.hir["stmt"] if h[0] == op[0] and h[1] == op[1]+1)
                or not only(h for h in b.d.hir["use"] if h[:2] == op[6:8]
                            and h[4:7] == (b.owner, m.binding.start, m.binding.stop))
                or tuple(b.site(v)["span"]) != op[10:12] or b.site(v)["macros"]
                or b.site(v)["span"] != b.site(v)["callsite"] or not noncopy(b.events[a])
                or sole(b, v) != a or b.events[a]["place"] != b.events[v]["place"]
                or b.events[v]["type"] != b.events[a]["type"]
                or erased(b.events[v]["type"]) != b.v[b.events[v]["place"]["local"]]["ty"]
                or erased(b.events[v]["type"]) != b.v[l]["ty"]
                or erased(b.events[w]["type"]) != b.v[l]["ty"] or not path_to(b, c.result, v)
                or not path_to(b, v, d) or not path_to(b, d, w)):
            continue
        yield v, d, w, a


def restoration(b, n, c, t, name, cue):
    m = t.m
    put = only(writes(b, n, c, m))
    if not put or not all(dot(b, j, m) and check_path(b, j, m, cue) for j in put):
        return
    v, d, w, a = put
    if b.events[v]["k"] == "CallResult":
        if b.events[w]["type"] != "std::string::String" or not (proved := source(b, w)):
            return
        read, call, old = proved
        if read != a or old != d or call.result != v or not ordinary(b, call):
            return
        fn = call.target()
        line = written_row(b, n)
        head = cue
        others = [i for i in b.defs[m.binding.local] if i != w and written_row(b, i) == line]
        if others:
            from rv3_overwrites import sequence, series, step
            head = "After the first reassignment, "
            order = series(b, m)
            if (cue or not order or order[0] != (d, w, name) or not step(b, w, m, head)
                    or not all(sequence(b, m, s) for s in m.words)):
                return
        suffix = f" (requires mut on {name})."
        expected = [[(head, f"{name} owns a String from {fn} again after the move"+suffix),
                     ("", f"This write runs no destructor for {name}.")],
                    [(head, f"{name} gets a new String from {fn}"+suffix), ("", f"No destructor for {name}.")]]
    else:
        shape = b.events[v].get("aggregate")
        if (not shape or shape["kind"] != "struct" or not shape["destructor"]
                or b.events[v]["op"] != "Aggregate" or not shape["adt"] == shape["name"]
                or not b.v[m.binding.local]["ty"].startswith(shape["name"]+"<")
                or not b.source(v).startswith(shape["name"]+"(")
                or not only(h for h in b.d.hir["application"] if h[4] == b.owner
                            and h[:2] == tuple(b.site(v)["span"]) and h[-2:] == (shape["arity"], "call"))):
            return
        # H(&a) can instantiate different region numbers in the stage
        # and destination. Check both typed products and the actual
        # reference through the write.
        ty = shape["name"]
        slots = inputs(b, v)
        if (shape["fields"] != ["0"] or shape["arity"] != 1 or not slots or set(slots) != {0}
                or not all(re.fullmatch(re.escape(ty)+r"<'\?\d+>", b.events[k]["type"]) for k in (v, w))):
            return
        arg = slots[0]
        init = b.definition(arg)
        j = issued(b, init) if init is not None else None
        if (j is None or b.events[j]["kind"] != "Shared" or b.events[arg]["k"] != "Move"
                or not b.events[arg]["copy_type"] or not b.events[arg]["move_out"]
                or b.events[arg]["type"] != b.events[init]["type"] or sole(b, init) != arg
                or not all(includes(b, j, k) for k in (v, w))
                or not only(h for h in b.d.hir["address"] if h[4] == b.owner
                            and h[:2] == tuple(b.site(init)["span"]))):
            return
        put = (*put, j, init, arg)
        expected = [[(cue, f"{name} now holds a {ty}.")], [(cue, f"{name} holds a {ty}.")]]
    if all(words[2:2+len(seq)] == seq for words, seq in zip(t.words, expected, strict=True)):
        return put, (t.target, [2, len(expected[0])], [2, len(expected[1])])


def transfers(b, i, n, a, l, c):
    for symbol, goal in destinations(b, c, 1, n):
        for arrow in b.overlays[0, l]:
            am = arrow.m
            name = linked(b, n, c, l, am, symbol, False)
            if am.lane or not name:
                continue
            moved = arrow.match(*arrow_phrase(b, n, name, goal), context=qualifier(b, a))
            cue = agreement(arrow, moved)
            if (cue in (None, "On this path, ") or moved[1:] != ([0, 1], [0, 1])
                    or not all(on_site(b, j, am) and check_path(b, j, am, cue) for j in (i, n, a, c.result))):
                continue
            for t, label in anchors(b, l):
                m = t.m
                if (m.handle != am.endpoints[0] or m.line != am.line or m.lane or label != name
                        or not origin(b, n, m, m.binding) or not b.events[n]["repr"]["glue"]
                        or m.symbols != (am.symbols[0], "") or not all(dot(b, j, m)
                            and check_path(b, j, m, cue) for j in (i, n, a, c.result))):
                    continue
                loss = t.match([quote(f"{name}’s resource has moved into {symbol}."),
                                quote(f"You can’t use {name} until this assignment gives it a new value.")],
                               [quote(f"{name} moved into {symbol}."),
                                quote("Unusable until this assignment restores it.")], context=qualifier(b, n))
                if (agreement(t, loss) != cue or loss[1:] != ([0, 2], [0, 2])
                        or any(words[1][0] for words in t.words)):
                    continue
                after = restoration(b, n, c, t, name, cue)
                if after:
                    via, hit = after
                    yield [loss, moved, hit], [c.result, *via]


def restored_moves(b):
    if not any("until this assignment restores it." in t.m.words[1] for t in b.target if t.m.role == "dot"):
        return
    for i in b.kind["Assignment"]:
        p = passage(b, i)
        if not p:
            continue
        n, a, l, c = p
        temp = b.events[i]["place"]
        if (not ordinary(b, c) or c.written[-2:] != (1, "call") or c.block.get("method")
                or c.args != {1: a} or not c.written_position(1)
                or b.site(i) != b.site(n) or b.site(a) != c.site or not path_to(b, i, a)
                or temp["projection"] or not b.scratch(temp["local"]) or temp != b.events[a]["place"]
                or not only(h for h in b.d.hir["stmt"] if h[0] == c.written[0] and h[1] == c.written[1]+1)
                or not all(not b.rows[k]["rule"] and not b.reasons[k] for k in (n, i, a))):
            continue
        reading = only(transfers(b, i, *p))
        if reading:
            refs, via = reading
            b.record([n, i, a], refs, "consuming call before a separate restoration", via=via)
