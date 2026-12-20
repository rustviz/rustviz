"""A reference delivered as the complete payload of a custom enum.

Check the written constructor, index and member. A tuple inside a
variant requires another typed delivery and a separate constant receipt.
All targets must identify the precise arm selected by the compiler.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_contact import anchors, column, on_site, resolved_use
from rv3_inventory import region_points
from rv3_link_branch_products import continues
from rv3_link_initializers import destination
from rv3_link_issuance import reference
from rv3_link_joined_values import condition
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_return_refs import exact
from rv3_link_updates import dot
from rv3_observe import READS, only, quote
from rv3_paths import check_path, outcomes, written_row
from rv3_receipts import inputs
from rv3_transfers import tuple_fields


def variant(b, i):
    e = b.events[i]
    a = e.get("aggregate")
    if (not a or a["kind"] != "enum" or a["arity"] != 1 or a["constants"] or a["destructor"]
            or a["adt"] in ("Option", "Result") or a["variant"] < 0 or not only(a["fields"])
            or e["place"]["projection"] or e["fields"] or e["unsize_slice"] or e["successor"] is not None
            or b.site(i)["macros"] or b.site(i)["span"] != b.site(i)["callsite"] or b.body != b.owner
            or b.raw["kind"] != "Fn" or not b.source(i).startswith(a["adt"] + "::" + a["name"])
            or not b.blocks[e["at"][0]]["real"] or b.blocks[e["at"][0]]["cleanup"]):
        return
    k = e["place"]["local"]
    ty = b.v[k]["ty"]
    if ty != erased(e["type"]) or ty.partition("<")[0] != a["adt"] or k and not b.root(k):
        return
    # Cross-check the compiler's variant number and payload name in
    # the HIR layout of this same type. Only the operation itself and
    # its own body supply the construction and transfer evidence.
    idx, field = a["variant"], a["fields"][0]
    layouts = set()
    for h in b.d.hir["case"]:
        if h[5:7] != (":", idx):
            continue
        key = b.d.by_definition.get((h[4], *h[:2]))
        if not key or b.d.bodies[key.body]["vars"][key.local]["ty"] != ty:
            continue
        members = tuple(str(r[8]) for r in b.d.hir["payload"] if r[:8] == (*h[:7], 0))
        layouts.add((h[7:], members))
    if layouts != {((a["name"], 1, 0), (field,))}:
        return
    x, y = b.site(i)["span"]
    if not only(u for u in b.d.hir["body"] if u[4] == b.body and u[0] <= x < y <= u[1]):
        return
    n = (inputs(b, i) or {}).get(0)
    if n is not None and member(b, i, n):
        return k, n, a["name"]


def cut(b, i):
    case = only(outcomes(b, b.events[i]["at"][0]))
    if not case:
        return
    how, yes, block, to, _ = case
    tested = b.blocks[block]
    n = only(b.peers(tested["end"], READS))
    if n is None:
        return
    e = b.events[n]
    if (e["op"] != "SwitchInt" or e["place"] != tested["tested"] or e["ordinal"] != 0
            or not e["copy_type"] or not tested["switch"]):
        return
    x, y = b.site(i)["span"]
    leg = only(h for h in b.d.hir["leg"] if h[4] == b.body and h[0] <= x < y <= h[1])
    if not leg:
        return
    legs = [h for h in b.d.hir["leg"] if h[4:6] == leg[4:6]]
    if any(h[4:6] == leg[4:6] for h in b.d.hir["guard"]):
        return
    if how == "bool":
        name = condition(b, block, yes, (x, y), legs)
        stage = b.definition(n)
        if (name and name[2] == 2 and stage is not None and e["type"] == "bool"
                and e["k"] == "Move" and e["move_out"] and b.site(n) == b.site(stage)):
            return ("When " + name[0] + ", " if yes else "In the else branch, "), [stage, n]
    if how == "test" and leg[-1] == "match" and leg[:2] == (x, y):
        token = b.d.source[leg[11]:leg[12]].decode()
        if (token.isdecimal() and only(s for s, dest in tested["switch"] if dest == to) == token
                and only(r for r in b.d.hir["match"] if r == leg[7:11])):
            return "In the " + token + " arm, ", [n]


def carried(b, i, n):
    m = b.definition(n)
    if m is None or sole(b, m) != n or not path_to(b, m, n) or b.site(i) != b.site(n):
        return
    a, e = b.events[m], b.events[n]
    if (e["k"] != "Move" or e["op"] != "Aggregate" or not e["move_out"] or not e["copy_type"]
            or e["fields"] or a["fields"] or e["place"] != a["place"] or e["type"] != a["type"]
            or e["repr"] != a["repr"] or a["unsize_slice"] or e["place"]["projection"]
            or not b.v[e["place"]["local"]]["copy_type"] or member(b, i, n) != tuple(b.site(m)["span"])):
        return
    return m


def constant(b, k, tag, cue):
    e = b.events[k]
    if (e["aggregate"] != dict(kind="tuple", arity=2, constants=[1]) or e["place"]["projection"]
            or not b.scratch(e["place"]["local"]) or b.site(k)["macros"]
            or b.site(k)["span"] != b.site(k)["callsite"]):
        return
    h = only(r for r in b.d.hir["product_expr"] if r[4] == b.body and list(r[:2]) == b.site(k)["span"])
    if not h or h[6:] != ("tuple", 2):
        return
    c = only(r for r in b.d.hir["member_expr"] if r[4:7] == (*h[4:6], 1))
    if not c or not only(r for r in b.d.hir["literal"] if r[:5] == c[:5]):
        return
    goal = "the second field of the " + tag + " payload of the return value"
    for t in b.lines[written_row(b, k)]:
        m = t.m
        if (m.role != "fn" or m.handle or m.symbols != ("↩", "") or m.endpoints != (None, None)
                or m.lane or m.binding or m.column or m.line != m.end or not on_site(b, k, m)
                or not check_path(b, k, m, cue)):
            continue
        hit = t.match(quote(goal + " receives a constant."), quote("store a constant in " + goal + "."))
        if agreement(t, hit) == cue:
            yield hit


def lender(b, i, n, m, chain):
    q = only(b.peers(b.events[m]["at"], "Borrow"))
    if q is None or reference(b, q) != m or not b.events[m]["auto_ref"] or b.site(m) != b.site(q):
        return
    e = b.events[q]
    l = e["place"]["local"]
    v = b.v[l]
    if (e["place"]["projection"] != ["deref"] or e["fields"] or e["kind"] != "Shared"
            or not v["ref"] or not v["immutable_ref"] or not v["copy_type"] or v["guard_ref"]
            or not b.root(l) or erased(b.events[m]["type"]) != v["ty"]
            or b.site(m)["macros"] or b.site(m)["span"] != b.site(m)["callsite"]):
        return
    regions = b.raw["inferred" if e["loan"] is None else "indexed"]
    live = set(region_points(regions.get(str(e["region"]), "")))
    if any(tuple(b.events[r]["at"]) not in live for r in (q, n, i, *chain)):
        return
    roots = b.kind["Parameter"] if v["arg"] else b.defs[l]
    start = only(j for j in roots if b.events[j]["place"] == dict(local=l, projection=[]) and b.reaches(j, q))
    if start is not None:
        return q, l, start


def source(b, j, m, l):
    key = m.binding
    span = tuple(b.site(j)["span"])
    if (not key or key.body != b.owner or key.local != l or b.source(j) != key.name
            or m.symbols[0].split("@")[0] != key.name or m.symbols[1]):
        return False
    definition = key.start, key.stop
    tokens = b.d.tokens.get(m.handle, ())
    debug = only(n for n in b.v[l]["names"] if n["place"] == dict(local=l, projection=[]))
    return (debug and debug["name"] == key.name and not debug["source"]["macros"]
            and debug["source"]["span"] == debug["source"]["callsite"] == list(definition)
            and span in tokens and definition in tokens and resolved_use(b, l, list(span), True)
            and b.d.by_definition.get((b.body, *definition)) == key
            and only(h for h in b.d.hir["definition"] if h[4] == b.body and h[:2] == definition
                     and h[-1] == key.name)
            and only(h for h in b.d.hir["use"] if h[4:7] == (b.body, *definition)
                     and h[:2] == span and h[-1] == key.name))


def returned(b, i, j, l, goal, cue):
    for t in b.overlays[0, l]:
        m = t.m
        if (m.role != "arrow" or m.lane or m.end != m.line or m.endpoints[1] is not None
                or m.symbols[1] != "caller" or not on_site(b, j, m) or not on_site(b, i, m)
                or not check_path(b, j, m, cue) or not check_path(b, i, m, cue)):
            continue
        src = exact(b, m, l, b.site(j)["span"])
        if not src or src != b.root(l):
            continue
        hit = t.match(quote(goal + f" receives an immutable reference to *{src}."),
                      quote(f"*{src} borrowed for {goal} (immutable)."))
        if agreement(t, hit) != cue:
            continue
        for d, name in anchors(b, l):
            a = d.m
            if (not dot(b, j, a) or a.lane or name != src or a.handle != m.endpoints[0]
                    or a.binding != b.binding(m, a.handle) or a.symbols != (m.symbols[0], "")
                    or not source(b, j, a, l)):
                continue
            receipt = d.match("[Tt]" + quote(goal[1:] + f" receives an immutable reference to *{src}."),
                              "[Ss]" + quote(f"tore an immutable reference to *{src} in {goal}."))
            if continues(d, receipt, cue):
                yield [hit, receipt]


def named(b, i, j, k, l, tag, cue):
    pat = b.v[k].get("pattern")
    if not pat:
        return
    x, y = b.site(i)["span"]
    decl = only(h for h in b.d.hir["initializer"] if h[4] == b.body and h[0] <= x < y <= h[1]
                and list(h[10:12]) == pat["span"])
    if not decl or decl[2] != decl[3] or len(b.defs[k]) != 2:
        return
    for t, name in anchors(b, k):
        m = t.m
        if (not destination(b, k, t, decl) or not dot(b, i, m) or m.lane
                or m.symbols[0].split("@")[0] != name or m.symbols[1]
                or (m.binding.start, m.binding.stop) not in b.d.tokens[m.handle]):
            continue
        title = t.match(quote(f"{name} now holds the {tag} variant with 1 field."),
                        quote(f"{name} holds the {tag} variant (1 field)."))
        if agreement(t, title) != cue:
            continue
        for d, src in anchors(b, l):
            if (not dot(b, j, d.m) or d.m.lane or not source(b, j, d.m, l)
                    or column(b, l, d.m) != src or not check_path(b, j, d.m, cue)):
                continue
            got = t.match(quote(f"the {tag} payload of {name} receives an immutable reference to *{src}."),
                          quote(f"store an immutable reference to *{src} in the {tag} payload of {name}."))
            start = d.match(quote(f"the immutable borrow of *{src} starts here."),
                            quote(f"*{src} borrowed (immutable)."),
                            context=lambda _, words, a, size: words[a][0] == cue)
            if agreement(t, got) == agreement(d, start) == cue:
                yield [start, title, got]


def enum_loans(b):
    for i in b.kind["Assignment"]:
        if b.rows[i]["rule"] or b.reasons[i] or not (top := variant(b, i)):
            continue
        k, n, tag = top
        split = cut(b, i)
        m = carried(b, i, n)
        if not split or m is None:
            continue
        cue, via = split
        chain = []
        addition = []
        goal = "the " + tag + " payload of the return value"
        if not k and b.events[m].get("aggregate"):
            pair = tuple_fields(erased(b.events[m]["type"]))
            p = (inputs(b, m) or {}).get(0)
            if (not pair or p is None or pair[0] != erased(b.events[p]["type"])
                    or not (extra := only(constant(b, m, tag, cue)))):
                continue
            chain = [n, m]
            addition = [extra]
            goal = "the first field of " + goal
            n = p
            m = carried(b, chain[1], n)
        if m is None or not (proof := lender(b, i, n, m, chain)):
            continue
        j, l, start = proof
        readings = named(b, i, j, k, l, tag, cue) if k else returned(b, i, j, l, goal, cue)
        refs = only(readings)
        if refs:
            # A named local uses the separate loan-start reading for its Ref.
            ids = [r for r in (m, n, *chain, i) if not (k and r == m)
                   and not b.rows[r]["rule"] and not b.reasons[r]]
            related = [r for r in (m, n, *chain, i) if r not in ids]
            b.record(ids, [*refs, *addition], "immutable reborrow in a selected enum payload",
                     via=[start, j, *via, *related], unbound={h[0]: "fn" for h in addition})
