"""The lending expression can be distinct from the arrow's destination."""
from rv3_arguments import operator, sole
from rv3_calls import call, logo
from rv3_contact import access_name, on_site, qualifier
from rv3_cut_inputs import address, argument, end, maker_of, ref
from rv3_cut_text import link, phrase, right_row
from rv3_link_arguments import temporary
from rv3_link_call_refs import endpoint
from rv3_link_try import alternatives, operator as question, read_into
from rv3_observe import only, quote
from rv3_paths import written_row
from rv3_transfers import noncopy, using


def visible(b, c, t):
    m = t.m
    if (m.role != "arrow" or m.line != m.end or m.endpoints[0] or m.symbols[0] != c.target()
            or not on_site(b, c.result, m) or c.target() not in c.names()):
        return
    peers = [u for u in b.lines[m.line] if u.m.symbols == m.symbols
             and u.m.endpoints == m.endpoints and u.m.lane == m.lane]
    icon = only(u for u in peers if u.m.role == "fn")
    return (icon and logo(c, icon.m) and icon.m.words == [c.target()]*2
            and only(u for u in peers if u.m.role == "arrow") is t)


def success(b, v):
    """Both the source ? and the method must resolve to *this* payload."""
    if v.style != "receiver" or v.how != "immutably":
        return
    n = using(b, v.maker)
    if n is None or not read_into(b, v.maker, n) or b.site(v.maker) != b.site(v.issue):
        return
    p = b.events[n]["place"]
    if p["projection"]:
        return
    slot = only(b.defs[p["local"]])
    if slot is None or not b.reaches(slot, n):
        return
    read = using(b, slot)
    if read is None:
        return
    j = only(b.defs[b.events[read]["place"]["local"]])
    q = j is not None and question(b, j)
    if not q or q[0].site["span"] != b.site(v.issue)["span"]:
        return
    arms = alternatives(b, q[0])
    if not arms or arms[0] != (slot, read):
        return
    return [j, *q[1:], *arms[2], slot, read, n]


def delivery(b, v):
    """Follow the result from its staging local into the arrow's field."""
    move = sole(b, v.final, {"Move"})
    if move is None or not noncopy(b.events[move]) or b.definition(move) != v.final:
        return
    put = only(k for k in b.peers(b.events[move]["at"], "Assignment") if using(b, k) == move)
    if (put is None or b.events[move]["type"] != b.events[put]["type"]
            or b.events[move]["type"] != b.events[v.final]["type"]):
        return
    value = b.events[put]
    drops = [k for k in b.kind["DropSite"] if b.events[k]["place"] == value["place"]
             and b.events[k]["normal"] == value["at"]]
    # A replacement terminator survives in borrowck MIR even when
    # the previous field moved away. Only accept an occupied old
    # place and an unconditional retained drop for this exact write.
    from rv3_link_call_writes import old_value
    from rv3_link_o_replaced import writer
    if len(drops) != 1:
        return
    d, = drops
    e = b.events[d]
    block = b.blocks[e["at"][0]]
    if (not block["checked"] or not block["real"] or block["cleanup"]
            or block["targets"] != block["checked_targets"] or block["end"] != e["at"]
            or not b.reaches(v.final, d) or writer(b, d) != put or e["glue_paths"] != [value["place"]]
            or not e["arrivals"] or any(a["absent"] or not (a["root"] and a["any"] and a["whole"])
                                        for a in e["arrivals"])):
        return
    c = call(b, v.final)
    if not c or c.result != v.final or not old_value(b, c, put):
        return
    return put, move, drops


def result(b, v):
    if v.style not in ("direct", "receiver") or v.count != 1 or v.how != "immutably":
        return
    c = call(b, v.final)
    trace = list(v.via)
    if v.style == "receiver":
        source, path = success(b, v), delivery(b, v)
        if not source or not path:
            return
        put, move, drops = path
        trace.extend([*source, put, move, *drops])
    else:
        maker = call(b, v.maker)
        if (not maker or not maker.written or maker.written[-1] != "call" or maker.site["macros"]
                or maker.target() not in maker.names() or maker.site["span"] != maker.site["callsite"]
                or b.v[v.local]["needs_drop"]):
            return
        put, move = v.final, None
    hits = []
    for t in b.lines[written_row(b, v.end)]:
        if not visible(b, c, t) or not right_row(b, v, t):
            continue
        name = access_name(b, put, t.m, 1)
        if not name or endpoint(b, c, put, move, t.m) != (quote(name), ""):
            continue
        cue = t.words[0][0][0]
        if v.style == "receiver":
            if not cue or "?" not in cue:
                continue
            loan = f"{v.name} borrows the ? result immutably for the call."
            replacement = "replacement String" if drops else "value"
            if drops and b.events[put]["type"] != "std::string::String":
                continue
            tail = " as a replacement" if drops else ""
            left = [loan, f"The {replacement} returned by {v.name} moves to {name}."]
            right = [loan, f"Move from {v.name}’s result to {name}{tail}."]
        else:
            start = f"{v.name} borrows {maker.target()}’s result immutably"
            left = [start + " until the call returns.", f"{name} receives the value returned by {v.name}."]
            right = [start + " for the call.", f"{name} gets {v.name}’s result."]
        hit = phrase(t, left, right, cue=cue)
        if hit and hit[1][0] == hit[2][0] == 0:
            hits.append(hit)
    hit = only(hits)
    if hit:
        return v.ids, [hit], tuple(trace)


def discard(b, i):
    """The wildcard discards the reference. The referent can live longer."""
    a = ref(b, i)
    if a is None or b.events[i]["kind"] != "Shared" or not b.events[a].get("ignored_let"):
        return
    maker, n = maker_of(b, i), end(b, i)
    if n is None or maker is None:
        return
    c = call(b, maker)
    span = address(b, i, maker)
    issue, cut = b.events[i], b.events[n]
    block, j = issue["at"]
    if (not span or not c or not c.written or c.target() not in c.names() or c.site["macros"]
            or b.events[maker]["successor"] != issue["at"] or cut["at"] != [block, j+1]
            or cut["successor"] != [block, j+2] or b.site(n) != b.site(i)
            or b.users[issue["store"]["local"]]):
        return
    decl = only(r for r in b.d.hir["initializer"] if r[4] == b.owner and list(r[:2]) == span
                and b.d.source[r[10]:r[11]] == b"_" and r[6:14] in b.d.hir["let"])
    if not decl:
        return
    hits = []
    for t in b.overlays[1, issue["place"]["local"]]:
        m = t.m
        if (not visible(b, c, t) or not link(b, m.endpoints[1], issue["place"]["local"])
                or not on_site(b, i, m) or not on_site(b, n, m)
                or not only(u for u in b.lines[m.line] if u.m.endpoints == m.endpoints
                            and u.m.symbols == m.symbols and u.m.lane == m.lane and temporary(b, c, u.m))
                or any(not qualifier(b, i)(m, seq, 0, len(seq)) for seq in t.words)):
            continue
        text = "The immutable borrow of this temporary ends at let _."
        hit = phrase(t, [f"This temporary receives the value returned by {c.target()}.", text],
                     [f"This temporary holds {c.target()}’s result.", text])
        if hit:
            hits.append(hit)
    hit = only(hits)
    if hit:
        return (i, n), [hit], (maker, a)


def comparison(b, j):
    p = b.events[j]
    c = call(b, j)
    if (p["place"] != dict(local=0, projection=[]) or p["type"] != "bool" or not c or c.written
            or not p["successor"] or set(c.args) != {1, 2} or operator(b, c) not in ("==", "!=")
            or p["callee"] != "std::cmp::PartialEq::" + c.function or b.body != b.owner
            or c.site["macros"] or only(b.defs[0]) != j):
        return
    ids, trace, roots = [], [j], set()
    for pos in (1, 2):
        moved = c.args[pos]
        slot = b.definition(moved)
        if slot is None or sole(b, slot, {"Move"}) != moved or not argument(b, slot, moved):
            return
        i = only(u for u in b.peers(b.events[slot]["at"], "Borrow") if ref(b, u) == slot)
        if i is None:
            return
        issue = b.events[i]
        l = issue["place"]["local"]
        n, maker = end(b, i), maker_of(b, i)
        if (issue["kind"] != "Shared" or not b.v[l]["ty"].startswith("(") or maker is None or n is None
                or b.site(i)["span"] != c.block["arguments"][pos-1]["span"] or b.site(maker) != b.site(i)
                or any(p[k] != b.events[n][k] for k in ("at", "successor")) or l in roots):
            return
        roots.add(l)
        ids.extend([i, n])
        trace.extend([maker, slot, moved])
    row = written_row(b, j)
    t = only(t for t in b.lines[row] if t.m.role == "arrow" and t.m.endpoints == (None, None)
             and t.m.symbols == (c.function, "caller"))
    if (not t or t.m.end != row or t.m.binding or t.m.lane
            or not all(on_site(b, n, t.m) for n in (*ids, *trace))
            or not all(qualifier(b, j)(t.m, seq, 0, len(seq)) for seq in t.words)):
        return
    start = f"{c.function} borrows both temporary tuples immutably"
    hit = phrase(t, [start + " until the call returns.", f"The call to {c.function} supplies this function’s return value."],
                 [start + " for the call.", f"{c.function}’s result is returned."])
    if hit:
        return tuple(ids), [hit], tuple(trace)
