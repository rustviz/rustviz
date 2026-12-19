"""A field consumed on one arm and still initialized on the other.

Resolve every component of the argument, the arrow to drop, the
corresponding field dot at the join and both actual incoming edges.
The state at the join alone cannot tell which arm consumed the field.
"""
from rv3_arguments import sole
from rv3_calls import call
from rv3_contact import access_name, field_at, on_site, resolved_use
from rv3_inventory import loc
from rv3_link_branch_products import record
from rv3_link_last_fields import argument
from rv3_link_payloads import agreement
from rv3_link_updates import dot
from rv3_observe import only, quote
from rv3_paths import check_path, direct_outcome
from rv3_transfers import using


def path(b, n, m):
    """The parent token and the token of each specific field, in order."""
    e = b.events[n]
    l = e["place"]["local"]
    steps = e["place"]["projection"]
    d = b.d
    h = m.endpoints[0]
    key = b.binding(m, h)
    if (not key or key.local != l or key.body != b.body or not steps or len(steps) != len(e["fields"])
            or d.by_definition.get((b.body, key.start, key.stop)) != key or b.v[l]["ref"] or b.v[l]["guard_ref"]
            or b.v[l]["copy_type"] or not b.v[l].get("product_fields")):
        return
    s = b.site(n)
    a, z = s["span"]
    use = only(u for u in d.hir["use"] if u[4] == b.owner and a == u[0] < u[1] < z)
    if (not use or use[5:7] != (key.start, key.stop) or use[-1] != key.name
            or not resolved_use(b, l, list(use[:2]), True) or s["macros"] or s["span"] != s["callsite"]):
        return
    owner = only(g for g, col in d.columns.items() if b.binding(m, g) == key and col == key.name
                 and use[:2] in d.tokens.get(g, ()))
    if not owner:
        return
    prev, name, indices = use[:2], key.name, ()
    for step, field in zip(steps, e["fields"], strict=True):
        if not isinstance(step, dict) or set(step) != {"field"}:
            return
        indices += step["field"],
        if field_at(d.members[key], indices) != field or not 0 <= indices[0] < b.v[l]["product_fields"]:
            return
        part = only(v for v in d.hir["field"] if v[4] == b.owner and v[6:8] == prev
                    and a == v[0] < v[1] <= z and str(v[-1]) == field)
        if not part or part[2] != part[3] or d.source[prev[1]:part[1]].decode() != "." + field:
            return
        token = prev[1] + 1, part[1]
        name += "." + field
        owner = only(g for g, col in d.columns.items() if b.binding(m, g) == key and col == name
                     and token in d.tokens.get(g, ()))
        if not owner:
            return
        prev = part[:2]
    if owner == h and prev == (a, z) and b.source(n) == access_name(b, n, m, 0) == name:
        return key, name


def route(b, k):
    """Follow an arm up to its first join, excluding unwinding."""
    seen = set()
    while k not in seen:
        block = b.blocks[k]
        if block["cleanup"] or not block["real"] or block.get("invalid"):
            return
        seen.add(k)
        edge = only(x for x in block["targets"] if not b.blocks[x[0]]["cleanup"])
        if not edge or edge[1]:
            return
        incoming = b.pred.get(tuple(edge), set())
        if tuple(block["end"]) not in incoming:
            return
        if len(incoming) > 1:
            return seen, tuple(block["end"]), tuple(edge)
        k = edge[0]


def predicate(b, branch, truth):
    """The exact boolean read which controls these two source arms."""
    tested = branch["tested"]
    temp = only(b.defs[tested["local"]])
    if temp is None or not b.scratch(tested["local"]):
        return
    read = using(b, temp)
    choice = sole(b, temp)
    if read is None or choice is None:
        return
    v, sw = b.events[read], b.events[choice]
    l = v["place"]["local"]
    if (v["k"] != "Copy" or v["place"]["projection"] or not v["copy_type"] or v["type"] != "bool"
            or sw["op"] != "SwitchInt" or sw["at"] != branch["end"] or sw["place"] != tested
            or b.events[temp]["place"] != tested or b.definition(choice) != temp
            or b.site(read) != b.site(temp) or b.site(choice) != b.site(read)
            or b.site(read)["macros"] or b.source(read) != b.root(l)
            or not resolved_use(b, l, b.site(read)["span"], True)):
        return
    return f"When {b.root(l)} is true, " if truth else "In the else branch, "


def join(b, n, c):
    e = b.events[n]
    p = e["place"]
    l = p["local"]
    if not b.v[l]["arg"]:
        return
    origin = only(i for i in b.kind["Parameter"] if b.events[i]["place"] == dict(local=l, projection=[]))
    here = e["at"][0]
    pred = only(b.pred.get((here, 0), ()))
    if origin is None or not pred or c.block["end"][0] != here:
        return
    branch = b.blocks[pred[0]]
    result = direct_outcome(b, pred[0], here)
    if (not result or result[0] != "bool" or len(branch["targets"]) != 2 or branch.get("invalid")
            or list(pred) != branch["end"]):
        return
    a, z = c.site["span"]
    leg = only(v for v in b.d.hir["leg"] if v[4] == b.owner and v[0] < a < z < v[1]
               and v[-1] == ("if" if result[1] else "else") and v[6] == int(not result[1])
               and list(v[11:13]) == b.sites[loc(pred)]["span"])
    other = only(x for x in branch["targets"] if x[0] != here)
    if (not leg or not other or other[1] or b.pred.get(tuple(other)) != {pred}
            or (direct_outcome(b, pred[0], other[0]) or ())[:2] != ("bool", not result[1])):
        return
    taken, skipped = route(b, here), route(b, other[0])
    if (not taken or not skipped or taken[0] & skipped[0] or taken[2] != skipped[2]
            or b.pred[taken[2]] != {taken[1], skipped[1]}):
        return
    # The parameter is initialized on entry. Exclude any transfer
    # changing this field, a prefix or one of its components before
    # the branch or on either incoming route, except this move.
    blocks = set()
    todo = [pred[0]]
    while todo:
        h = todo.pop()
        if h not in blocks:
            blocks.add(h)
            todo.extend(x[0] for x in b.pred.get((h, 0), ()))
    arms = taken[0] | skipped[0]
    if 0 not in blocks or blocks & arms or taken[2][0] in blocks | arms:
        return
    for j, item in enumerate(b.events):
        if (j == n or item["at"][0] not in blocks | arms
                or item["k"] not in ("Assignment", "Move", "CallResult", "ScopeEnd", "DropSite", "ReferentWrite")
                or item["place"]["local"] != l):
            continue
        q = item["place"]["projection"]
        size = min(len(q), len(p["projection"]))
        if q[:size] == p["projection"][:size]:
            return
    cue = predicate(b, branch, result[1])
    if cue:
        return origin, cue


def receipts(b, c, n, a, j, expected):
    local = b.events[n]["place"]["local"]
    for arrow in b.overlays[0, local]:
        m = arrow.m
        if (m.role != "arrow" or m.lane or m.end != m.line or m.endpoints[1] is not None or m.symbols[1] != "drop"
                or not all(on_site(b, q, m) for q in (n, a, j, c.result)) or not (found := path(b, n, m))):
            continue
        key, name = found
        glyph = only(t.m for t in b.overlays[0, local] if t.m.role == "fn" and t.m.symbols == m.symbols
                     and t.m.endpoints == m.endpoints and not t.m.lane and t.m.line == m.line == t.m.end
                     and t.m.words == ["drop", "drop"] and c.written[6:8] in b.d.tokens.get(t.m.handle, ()))
        if not glyph:
            continue
        text = "[Mm]" + quote(f"ove from {name} to drop.")
        sent = arrow.match(text, text)
        cue = agreement(arrow, sent)
        if cue != expected or not all(check_path(b, q, m, cue) for q in (n, j)):
            continue
        if not all(len(seq) == 1 for seq in arrow.words):
            if (b.events[n]["type"] != "std::string::String"
                    or arrow.words[0][1:] != [("", "This String value isn’t Copy.")]
                    or arrow.words[1][1:] != [("", name + " has a non-Copy type.")]):
                continue
            sent = (arrow.target, [0, 2], [0, 2])
        for t in b.participants[local]:
            r = t.m
            if (r.binding != key or r.column != name or r.handle != m.endpoints[0] or r.lane
                    or r.symbols[0] != m.symbols[0] or not dot(b, n, r) or not dot(b, j, r)):
                continue
            state = t.match([quote(name + " may have been moved out."),
                             quote("Only some incoming paths leave it initialized, so you can’t read it.")],
                            quote(name + " isn’t initialized on every path because of a possible move."),
                            context=lambda _, seq, start, count:
                            [x for x, _ in seq[start:start+count]] == ["At the join, "] + [""] * (count - 1))
            if agreement(t, state) == "At the join, ":
                yield sent, state


def field_joins(b):
    for result in b.kind["CallResult"]:
        args = argument(b, result)
        if not args:
            continue
        n, a, j = args
        if b.reasons[n] or b.rows[n]["rule"] or not b.events[n]["fields"]:
            continue
        c = call(b, result)
        if branch := join(b, n, c):
            origin, cue = branch
            if evidence := only(receipts(b, c, n, a, j, cue)):
                record(b, [n, a, j], list(evidence), "field moved to drop on one incoming path", [result, origin])
