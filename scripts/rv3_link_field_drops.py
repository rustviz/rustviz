"""Dropping a field of an incoming pair.

The actual projected use, the private argument, the drop call and its
arrow must agree. Require the field dot on a branch, and an independent
record of the resulting restriction on the parameter. A merged state
can serve only with the opposing transfer through the same switch.
"""
from rv3_contact import column, on_site, resolved_use
from rv3_link_box_contents import delivered
from rv3_link_branch_products import condition, record
from rv3_link_field_joins import path
from rv3_link_last_fields import argument, member
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_updates import dot, say
from rv3_observe import only, quote
from rv3_paths import outcomes
from rv3_transfers import arrow_phrase


def opposite(b, n, key, handle, cue):
    case = only(outcomes(b, b.events[n]["at"][0]))
    if not case or case[0] != "bool":
        return
    _, truth, switch, _, _ = case
    if cue != f"When the Boolean constant tests {str(truth).lower()}, ":
        return
    block = b.blocks[switch]
    temp = only(b.defs[block["tested"]["local"]])
    if temp is None:
        return
    e = b.events[temp]
    if (not e["constant"] or e["type"] != "bool" or e["op"] != "Use" or e["place"] != block["tested"]
            or e["at"][0] != switch or e["bool"] is not truth or b.source(temp) != str(truth).lower()):
        return
    other = f"When the Boolean constant tests {str(not truth).lower()}, "
    l = key.local
    moves = []
    for result in b.kind["CallResult"]:
        data = argument(b, result)
        if not data:
            continue
        q, stage, j = data
        if b.events[q]["place"] != dict(local=l, projection=[]):
            continue
        edge = only(outcomes(b, b.events[q]["at"][0]))
        if (not edge or edge[:3] != ("bool", not truth, switch) or b.events[q]["fields"]
                or b.source(q) != key.name or not resolved_use(b, l, b.site(q)["span"], True)
                or tuple(b.site(q)["span"]) not in b.d.tokens[handle]):
            continue
        for t in b.overlays[0, l]:
            m = t.m
            if (m.role != "arrow" or m.line != m.end or m.lane or m.endpoints != (handle, None)
                    or column(b, l, m, 0) != key.name or m.symbols[1] != "drop"
                    or m.symbols[0].partition("@")[0] != key.name or b.binding(m, handle) != key
                    or not on_site(b, n, m) or not on_site(b, q, m) or not condition(b, j, m, other)
                    or not list(delivered(b, stage, q, b.events[stage]["place"]["local"], m))):
                continue
            hit = say(b, q, t, *arrow_phrase(b, q, key.name, "drop"))
            if agreement(t, hit) == other:
                moves.append((hit, [temp, q, stage, j, result]))
    return only(moves)


def restriction(b, n, j, key, ar, part, cue, names, pos):
    l = key.local
    root = key.name
    here = b.site(n)["span"]
    handle = only(h for h, col in b.d.columns.items() if col == root and b.binding(ar, h) == key
                  and {(key.start, key.stop), (here[0], here[0] + len(root.encode()))} <= b.d.tokens.get(h, set()))
    if not handle:
        return
    lane = part.m.lane if part else ""
    if cue and not lane:
        cross = opposite(b, n, key, handle, cue)
        if not cross:
            return
        left = [f"{root} may have been moved out on an earlier path, so you can’t read it here."]
        right = [f"{root} may have moved.", "No read here."]
        hits, via = [cross[0]], cross[1]
    else:
        hits, via = [], []
        before = [q for q in b.users[l] if b.events[q]["k"] == "Move" and b.reaches(q, n)]
        if before:
            # When the last field moves, count only a drop forming
            # the entire match arm. A separate statement can also
            # have a parent dot whose loss text must be verified
            # by the last-fields reader.
            if not part or not arm_dot(b, n, j, part.m):
                return
            q = only(before)
            prior = member(b, q, key) if q is not None else None
            if (not prior or prior[0] != 1 - pos or b.events[q]["at"][0] != 0
                    or not path_to(b, q, n, only(outcomes(b, b.events[n]["at"][0])))):
                return
            both = " and ".join(names)
            left = [both + " were moved out.", f"You can’t use {root} as a whole."]
            right = [both + " moved out.", f"No whole use of {root}."]
            via.append(q)
        else:
            left = [f"{names[pos]} was moved out, so you can’t use {root} as a whole.",
                    f"You can still read {names[1 - pos]}."]
            right = [names[pos] + " moved out.", names[1 - pos] + " still usable."]
    strokes = [s for s, _ in b.d.strokes if s.hit and s.handle == handle and s.lane == lane
               and s.line == ar.line and s.end > ar.line]
    if (not strokes or len({s.end for s in strokes}) != 1 or any(
            s.hit and s.handle == handle and s.lane == lane and s.line != ar.line and s.end == strokes[0].end
            for s, _ in b.d.strokes)):
        return
    # A changed role removes an item from the stroke table. Compare
    # with all reachable marks spanning this interval before accepting
    # the duplicates that remain.
    if {s.id for s in strokes} != {a.id for a in b.d.marks if a.hit and a.handle == handle
                                  and a.lane == lane and a.line == ar.line and a.end > ar.line}:
        return
    for s in strokes:
        t = only(t for t in b.participants[l] if t.m.id == s.id)
        if not t:
            return
        m = t.m
        if (not on_site(b, n, m) or m.handle != handle or m.line != ar.line or m.end != s.end or m.lane != lane
                or m.role != ("branch_line" if lane else "line") or m.binding != key
                or m.endpoints != (handle, None) or column(b, l, m) != root
                or m.symbols != (ar.symbols[0].rpartition(".")[0], "")
                or m.words != [" ".join(left), " ".join(right)] or lane and not condition(b, n, m, cue)):
            return
        hit = t.match(list(map(quote, left)), list(map(quote, right)))
        if not hit:
            return
        hits.append(hit)
    return hits, via


def arm_dot(b, n, j, m):
    # A match arm consisting of the drop itself can end the field's
    # line. The incoming segment then terminates exactly here.
    call = b.site(j)["span"]
    arm = only(h for h in b.d.hir["leg"] if h[4] == b.owner and list(h[:2]) == call
               and h[-1] == "match" and h[2] == h[3] == m.line)
    return (arm and m.lane == f"{arm[5]}.{arm[6]}" and m.end == m.line
            and on_site(b, n, m) and on_site(b, j, m) and m.endpoints == (m.handle, None)
            and b.d.on_branch(m) and any(s.lane == m.lane and s.handle == m.handle
                                        and s.role == "branch_line" and s.line < m.line == s.end
                                        for s, _ in b.d.strokes))


def proof(b, n, stage, j):
    e = b.events[n]
    l = e["place"]["local"]
    v = b.v[l]
    if (not v["arg"] or v.get("product_fields") != 2 or b.defs[l]
            or len(e["fields"]) != 1 or b.site(n)["lowering"]):
        return
    origin = only(i for i in b.kind["Parameter"] if b.events[i]["place"] == dict(local=l, projection=[]))
    if origin is None:
        return
    prior = only(q for q in b.users[l] if b.events[q]["k"] == "Move" and b.reaches(q, n))
    if not b.reaches(origin, n if prior is None else prior):
        return
    k = b.events[stage]["place"]["local"]
    for arrow in b.overlays[0, l]:
        m = arrow.m
        if (m.role != "arrow" or m.end != m.line or m.lane or m.symbols[1] != "drop"
                or not all(on_site(b, q, m) for q in (n, stage, j)) or not (source := path(b, n, m))
                or not list(delivered(b, stage, n, k, m))):
            continue
        key, label = source
        field = member(b, n, key)
        table = b.d.members[key]
        if (not field or set(table) != {(0,), (1,)} or len(set(table.values())) != 2
                or m.symbols[0].rpartition(".")[0].partition("@")[0] != key.name
                or not m.symbols[0].endswith("." + str(field[1][-1]))):
            continue
        names = [key.name + "." + table[(h,)] for h in range(2)]
        words = arrow_phrase(b, n, label, "drop")
        sent = say(b, n, arrow, *words)
        cue = agreement(arrow, sent)
        if cue in (None, "On this path, ") or not all(condition(b, q, m, cue) for q in (stage, j)):
            continue
        parts = [p for p in b.participants[l] if p.m.role == "dot" and p.m.line == m.line
                 and p.m.handle == m.endpoints[0]]
        part = only(parts)
        claims = [sent]
        if parts:
            if not part:
                continue
            d = part.m
            if (d.binding != key or d.symbols != (m.symbols[0], "") or column(b, l, d, field=True) != label
                    or not (dot(b, n, d) and dot(b, j, d) or arm_dot(b, n, j, d))):
                continue
            moved = say(b, n, part, *words)
            if agreement(part, moved) != cue:
                continue
            claims.append(moved)
        elif cue or key.line != m.line:
            continue
        loss = restriction(b, n, j, key, m, part, cue, names, field[0])
        if loss:
            yield [*claims, *loss[0]], [origin, *loss[1]]


def field_drops(b):
    for i in b.kind["CallResult"]:
        args = argument(b, i)
        if args and (data := only(proof(b, *args))):
            hits, via = data
            record(b, args, hits, "field passed to drop with a restricted parameter", [i, *via])
