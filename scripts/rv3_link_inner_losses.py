"""An array element and the contents of another field leave one record.

Check the array pattern and the later dereference as two separate
projections of the same parameter. A field stroke describes the local
restriction. A second stroke must account for both missing values on
their parent and for the member that remains usable.
"""
from rv3_contact import access_name, column, field_at, on_site, resolved_use
from rv3_link_array_patterns import coordinates, pattern
from rv3_link_box_contents import delivered
from rv3_link_branch_products import condition, record
from rv3_link_last_fields import argument
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_updates import say
from rv3_observe import only, quote
from rv3_paths import outcomes, written_row
from rv3_transfers import arrow_phrase, noncopy, using


def projection(b, n, m):
    e = b.events[n]
    l = e["place"]["local"]
    v = b.v[l]
    field = only(e["fields"])
    h = m.endpoints[0]
    key = b.binding(m, h)
    if (not field or e["place"]["projection"] != [{"field": 1}, "deref"]
            or not key or key.local != l or key.name != b.root(l) or not v["arg"]
            or v["ref"] or v["guard_ref"] or v["copy_type"] or v.get("product_fields") != 3
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key or b.site(n)["lowering"]):
        return
    table = b.d.members[key]
    if (set(table) != {(0,), (1,), (2,)} or len(set(table.values())) != 3
            or field_at(table, (1,)) != field):
        return
    a, z = b.site(n)["span"]
    name = key.name + "." + field
    use = only(x for x in b.d.hir["use"] if x[4] == b.owner and x[0] == a + 1 and x[1] < z)
    if (not use or use[5:7] != (key.start, key.stop) or use[-1] != key.name
            or not resolved_use(b, l, list(use[:2]), True)
            or not only(x for x in b.d.hir["field"] if x[4] == b.owner and x[:2] == (a + 1, z)
                        and x[6:8] == use[:2] and x[-1] == field and x[2] == x[3] == m.line)
            or (use[1] + 1, z) not in b.d.tokens.get(h, ())
            or b.source(n) != "*" + name or access_name(b, n, m, 0) != "*" + name
            or column(b, l, m, 0, field=True) != name or not m.symbols[0].endswith("." + field)
            or m.symbols[0].rpartition(".")[0].partition("@")[0] != key.name):
        return
    parent = only(g for g, col in b.d.columns.items() if col == key.name and b.binding(m, g) == key
                  and {use[:2], (key.start, key.stop)} <= b.d.tokens.get(g, set()))
    if parent:
        return key, parent, name, table[(0,)], key.name + "." + table[(2,)]


def earlier(b, n, key, member):
    l = key.local
    origin = only(q for q in b.kind["Parameter"] if b.events[q]["place"] == dict(local=l, projection=[]))
    if origin is None or any(b.reaches(q, n) for q in b.defs[l]):
        return
    q = only(q for q in b.users[l] if b.events[q]["k"] == "Move" and b.reaches(q, n))
    if q is None or not b.reaches(origin, q) or not path_to(b, q, n) or written_row(b, q) >= written_row(b, n):
        return
    e = b.events[q]
    parts = e["place"]["projection"]
    if (len(parts) != 2 or parts[0] != {"field": 0} or coordinates(e, 2) != [0]
            or not noncopy(e) or e["fields"] != [member] or e["op"] != "Use"):
        return
    i = only(i for i in b.peers(e["at"], "Assignment") if using(b, i) == q)
    if i is None or b.events[i]["repr"] != e["repr"] or b.events[i]["fields"]:
        return
    plan = pattern(b, i, q, 2, [0], member)
    if not plan:
        return
    init, _ = plan
    use = only(u for u in b.d.hir["use"] if u[4] == b.owner and init[0] <= u[0] < u[1] <= init[1])
    if (not use or use[5:7] != (key.start, key.stop) or use[-1] != key.name
            or not resolved_use(b, l, list(use[:2]), True)
            or not only(h for h in b.d.hir["field"] if h[4] == b.owner and h[:2] == init[:2]
                        and h[6:8] == use[:2] and h[-1] == member)
            or b.d.source[init[0]:init[1]].decode() != key.name + "." + member):
        return
    return origin, q, i


def lines(b, n, key, m, h, name, symbol, cue, left, right):
    visible = [s for s, _ in b.d.strokes if s.hit and s.handle == h and s.line == m.line and s.end > m.line]
    if not visible or len({(s.end, s.lane) for s in visible}) != 1:
        return
    leg = visible[0].lane
    if bool(cue) != bool(leg) or any(s.hit and s.handle == h and s.end == visible[0].end
                                    and s.lane == leg and s.line != m.line for s, _ in b.d.strokes):
        return
    if {s.id for s in visible} != {a.id for a in b.d.marks if a.hit and a.handle == h
                                  and a.line == m.line and a.end > m.line}:
        return
    hits = []
    for s in visible:
        t = only(t for t in b.participants[key.local] if t.m.id == s.id)
        if not t:
            return
        a = t.m
        if (not on_site(b, n, a) or a.lane != leg or a.end != s.end or a.line != m.line
                or a.role != ("branch_line" if leg else "line") or a.binding != key
                or a.handle != h or a.endpoints != (h, None) or a.symbols != (symbol, "")
                or column(b, key.local, a, field=True) != name or not condition(b, n, a, cue)
                or a.words != [" ".join(left), " ".join(right)]):
            return
        hit = t.match(list(map(quote, left)), list(map(quote, right)))
        if not hit:
            return
        hits.append(hit)
    return leg, hits


def loss(b, n, key, m, h, name, cue, src):
    return lines(b, n, key, m, h, name, m.symbols[0], cue,
                 [f"{src} was moved out, so you can’t use {name} as a whole."],
                 [f"{src} moved out.", f"No whole use of {name}."])


def proof(b, n, stage, j):
    l = b.events[n]["place"]["local"]
    k = b.events[stage]["place"]["local"]
    for t in b.overlays[0, l]:
        m = t.m
        if (m.role != "arrow" or m.end != m.line or m.lane or m.symbols[1] != "drop"
                or not all(on_site(b, q, m) for q in (n, stage, j)) or not (shape := projection(b, n, m))
                or not list(delivered(b, stage, n, k, m))):
            continue
        key, parent, name, member, rest = shape
        prev = earlier(b, n, key, member)
        if not prev:
            continue
        origin, q, i = prev
        sent = say(b, n, t, *arrow_phrase(b, n, "*" + name, "drop"))
        cue = agreement(t, sent)
        if (cue in (None, "On this path, ") or not condition(b, j, m, cue)
                or outcomes(b, b.events[n]["at"][0]) != outcomes(b, b.events[q]["at"][0])):
            continue
        root = key.name
        first = root + "." + member + "[0]"
        both = first + " and *" + name
        child = loss(b, n, key, m, m.endpoints[0], name, cue, "*" + name)
        whole = lines(b, n, key, m, parent, root, m.symbols[0].rpartition(".")[0], cue,
                      [both + " were moved out.", f"You can’t use {root} as a whole.", f"You can still read {rest}."],
                      [both + " moved out.", f"No whole use of {root}.", rest + " still usable."])
        if child and whole and child[0] == whole[0]:
            yield [sent, *child[1], *whole[1]], [origin, q, i]


def inner_losses(b):
    for result in b.kind["CallResult"]:
        args = argument(b, result)
        if args and (data := only(proof(b, *args))):
            hits, via = data
            record(b, args, hits, "dereferenced field after an array element moved", [result, *via])
