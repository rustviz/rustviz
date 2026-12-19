"""Copies routed through the hidden pattern of a destructuring assignment.

MIR copies the field to a binding, copies the binding to a scratch
slot, and moves that scratch value into the actual destination.
Neither the name of the binding nor the type of the new value says
where the copy came from.
"""
from rv3_borrows import erased
from rv3_contact import access_name, resolved_use
from rv3_link_branch_products import condition
from rv3_link_destructure import Landing, alternatives, deliveries
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_prepared_refs import anchored, clause
from rv3_link_updates import dot
from rv3_observe import LEND, READS, only, quote
from rv3_paths import written_row
from rv3_receipts import inputs
from rv3_transfers import using


def transfer(b, i, n, ty, kind):
    w, e = b.events[i], b.events[n]
    p = w["place"]
    return (not p["projection"] and not w["fields"] and not w["unsize_slice"] and w["successor"] is None
            and erased(ty) == b.v[p["local"]]["ty"] and b.v[p["local"]]["copy_type"]
            and not w["repr"]["glue"] and w["type"] == ty == e["type"] and e["copy_type"] and not e["repr"]["glue"]
            and e["k"] == kind and bool(e["move_out"]) == (kind == "Move")
            and not b.site(i)["macros"] and b.site(i) == b.site(n)
            and b.site(i)["span"] == b.site(i)["callsite"] and using(b, i) == n)


def relay(b, i, kind):
    w = b.events[i]
    l = w["place"]["local"]
    n = only(j for j in b.users[l] if b.events[j]["k"] in READS | LEND)
    if (n is None or only(b.defs[l]) != i or b.events[n]["place"] != w["place"]
            or b.v[l]["source"]["span"] != b.site(i)["span"] or b.events[n]["fields"]
            or b.site(n) != b.site(i) or not b.reaches(i, n) or not path_to(b, i, n)):
        return
    a = only(b.peers(b.events[n]["at"], "Assignment"))
    if a is not None and transfer(b, a, n, w["type"], kind):
        return n, a


def landing(b, a):
    w = b.events[a]
    l = w["place"]["local"]
    v = b.v[l]
    pat = v.get("pattern")
    if (not v["user"] or v.get("names") or v["arg"] or not v["copy_type"] or v["guard_ref"]
            or not pat or pat["macros"] or pat["span"] != pat["callsite"] or w["op"] != "Use"):
        return
    n = using(b, a)
    if n is None or not transfer(b, a, n, w["type"], "Copy"):
        return
    span = tuple(b.site(a)["span"])
    if not pat["span"][0] <= span[0] < span[1] <= pat["span"][1]:
        return
    one = relay(b, a, "Copy")
    if not one or not b.scratch(b.events[one[1]]["place"]["local"]):
        return
    two = relay(b, one[1], "Move")
    if not two:
        return
    end = two[1]
    dst = b.events[end]["place"]["local"]
    if not b.root(dst) or not resolved_use(b, dst, list(span), True):
        return
    h = b.d.hir
    operation = only(r for r in h["operation"] if r[4] == b.owner and r[-1] == "assign"
                     and r[:2] == r[6:8] == r[10:12] == span)
    use = only(r for r in h["use"] if r[4] == b.owner and r[:2] == r[5:7] == span)
    defs = sorted(r for r in h["definition"] if r[4] == b.owner
                  and pat["span"][0] <= r[0] < r[1] <= pat["span"][1])
    init = only(r for r in h["initializer"] if r[4] == b.owner and list(r[10:12]) == pat["span"]
                and r[6] <= r[10] < r[11] < r[0] < r[1] <= r[7])
    e = b.events[n]
    if (not operation or not use or not init or not only(r for r in h["binding"]
            if r[:2] == span and r[4:6] == (use[-1], "value"))):
        return
    pos = only(p for p, r in enumerate(defs) if r[:2] == span and r[-1] == use[-1])
    if pos is None or e["place"]["projection"] != [dict(field=pos)] or e["fields"] != [str(pos)]:
        return
    return Landing(n, (n, a, *one, *two), init, end), pos, len(defs)


def through_test(b, start, n):
    """An earlier tuple input can cross a test for the next input.

    Require that both successors go directly to the consumer, with
    the same saved value still reaching the read on each path.
    """
    if b.definition(n) != start or not b.reaches(start, n):
        return False
    src, pos = b.events[start]["at"]
    dst = b.events[n]["at"][0]
    branch = b.blocks[src]
    targets = branch["targets"]
    return (branch["end"][1] > pos and len(branch.get("switch") or []) == 1
            and len(targets) == len({x for x, _ in targets}) == 2
            and all(not w and k not in (src, dst) and b.blocks[k]["targets"] == [[dst, 0]]
                    for k, w in targets)
            and all(b.blocks[k]["real"] and b.blocks[k]["checked"]
                    and not b.blocks[k]["cleanup"] and not b.blocks[k].get("invalid")
                    and b.blocks[k]["checked_targets"] == b.blocks[k]["targets"]
                    for k in [src, dst, *(x for x, _ in targets)]))


def writers(b, goal, pos, count):
    r = b.events[goal.read]
    l = r["place"]["local"]
    span = goal.initializer[:2]
    if b.root(l):
        if resolved_use(b, l, list(span), True):
            return [(goal.read, span)], [], []
        return
    i = only(b.defs[l])
    if i is None or not b.scratch(l):
        return
    w = b.events[i]
    if (w.get("aggregate") != dict(kind="tuple", arity=count, constants=[])
            or not b.v[l]["copy_type"] or w["place"]["projection"] or w["fields"]
            or erased(w["type"]) != b.v[l]["ty"] or tuple(b.site(i)["span"]) != span
            or b.site(i)["macros"] or not b.reaches(i, goal.read) or not path_to(b, i, goal.read)):
        return
    args = inputs(b, i)
    if not args or pos not in args:
        return
    j = args[pos]
    e = b.events[j]
    p = e["place"]
    u = p["local"]
    part = member(b, i, j)
    if (not part or b.site(i) != b.site(j) or e["k"] != "Move" or not e["move_out"]
            or not e["copy_type"] or e["repr"]["glue"] or e["fields"] or p["projection"] or not b.scratch(u)
            or e["type"] != r["type"] or b.v[u]["source"]["span"] != list(part)
            or only(x for x in b.users[u] if b.events[x]["k"] in READS | LEND) != j):
        return
    starts = b.defs[u]
    if not alternatives(b, u, j, starts) and not (len(starts) == 1 and through_test(b, starts[0], j)):
        return
    legs = [h for h in b.d.hir["leg"] if h[4] == b.owner and h[7:9] == part]
    if len(starts) != 1 and (len(starts) != len(legs) or sorted(h[-1] for h in legs) != ["else", "if"]):
        return
    origins = []
    for a in starts:
        n = using(b, a)
        x, y = b.site(a)["span"]
        if (n is None or not transfer(b, a, n, e["type"], "Copy")
                or b.events[a]["place"] != p or b.events[n]["fields"] or b.events[n]["place"]["projection"]
                or not resolved_use(b, b.events[n]["place"]["local"], [x, y], True)):
            return
        if len(starts) == 1:
            if part != (x, y):
                return
        else:
            arm = only(h for h in legs if h[0] <= x < y <= h[1])
            if not arm:
                return
            legs.remove(arm)
        origins.append((n, (x, y)))
    return origins, [*starts, j], [i]


def evidence(b, t, name, n, span, split):
    l = b.events[n]["place"]["local"]
    for src in b.participants[l]:
        m = src.m
        if not dot(b, n, m) or not anchored(b, m) or not src.words[0]:
            continue
        label = access_name(b, n, m)
        key = m.binding
        if (not label or m.column != label or m.symbols[0].partition("@")[0] != m.column
                or b.d.by_definition.get((b.body, key.start, key.stop)) != key
                or not only(h for h in b.d.hir["use"] if h[:2] == span
                            and h[4:7] == (b.owner, key.start, key.stop) and h[-1] == key.name)):
            continue
        root = only(h for h, title in b.d.columns.items() if title == label.partition(".")[0]
                    and b.binding(m, h) == key)
        if root is None or span not in b.d.tokens[root]:
            continue
        cue = src.words[0][0][0]
        if (bool(cue) != split or cue == "On this path, " or not condition(b, n, m, cue)
                or not condition(b, n, t.m, cue)):
            continue
        start = clause(src, cue, "[Tt]" + quote(f"his copies the value in {label}."),
                       "[Cc]" + quote(f"opy from {label}."))
        stage = clause(src, cue, [quote(f"This prepares a copy of {label} in a temporary."),
                                  quote(f"The assignment to {name} uses that value.")],
                       quote(f"a copy of {label} prepared in a temporary for {name}."))
        hit = clause(t, cue, quote(f"{name} receives a copy of {label}."),
                     "[Ss]" + quote(f"tore a copy of {label} in {name}."))
        if start and stage and hit and all(start[h][0] < stage[h][0] for h in (1, 2)):
            yield cue, [start, stage, hit]


def unpacked_copies(b):
    for a in b.kind["Assignment"]:
        route = landing(b, a)
        if not route:
            continue
        goal, pos, count = route
        path = writers(b, goal, pos, count)
        if not path:
            continue
        origins, extra, via = path
        for t, name in deliveries(b, goal):
            m = t.m
            if (not dot(b, goal.final, m) or not anchored(b, m)
                    or m.symbols[0].partition("@")[0] != m.column
                    or tuple(b.site(a)["span"]) not in b.d.tokens[m.handle]
                    or written_row(b, goal.final) != m.line):
                continue
            refs = [only(evidence(b, t, name, n, span, len(origins) > 1)) for n, span in origins]
            if not all(refs) or len({q for q, _ in refs}) != len(refs):
                continue
            b.record([*goal.steps, *extra, *(n for n, _ in origins)], [r for _, hits in refs for r in hits],
                     "field copied through a destructuring assignment", via=via)
            break
