"""Check exact two-style scope explanations at already verified drop sites.

The parent reader checks the drop-tree coverage and occurrence, the
retained runtime operations and guards, and resolves the mark on its lane.
Here any named field or binding and any extra clause also needs independent
support. No product receipt or classification is used.
"""
import re

from rv3_borrows import erased
from rv3_contact import field_at
from rv3_link_o_projections import binding
from rv3_departures import routes
from rv3_inventory import loc, unoccupied
from rv3_observe import only, quote, WRITERS
from rv3_paths import outcomes, written_row
from rv3_transfers import noncopy, using


def checked_block(raw, k):
    # The extra target of FalseEdge participates in borrow checking
    # only. It may never supply a real predecessor.
    bb = raw["blocks"][k]
    real, checked = bb["targets"], bb["checked_targets"]
    return (bb["checked"] and bb["real"] and not bb["cleanup"]
            and (checked == real or not bb.get("switch") and len(real) == 1
                 and len(checked) == 2 and checked[:1] == real)
            and all(i == 0 and 0 <= u < len(raw["blocks"]) for u, i in checked))


def checked_site(b, i):
    e = b.events[i]
    q = e["place"]
    loc = e["at"]
    block = b.blocks[loc[0]]
    end = e["normal"]
    if (not end or not e["tracked"] or not e["drop_live"] or not e["glue"]
            or not e["glue_paths"] or not b.v[q["local"]]["needs_drop"]
            or q in e["absent"] or q not in e["initialized"] or e["replace"]
            or not checked_block(b.raw, loc[0]) or block["end"] != loc
            or block["targets"] != block["checked_targets"]
            or [t for t in block["targets"] if not b.blocks[t[0]]["cleanup"]] != [end]
            or not checked_block(b.raw, end[0])):
        return False
    # Compare both edge lists on each predecessor of the actual drop,
    # not just at the two points chosen to identify the branch.
    seen = set()
    todo = [loc[0]]
    while todo:
        k = todo.pop()
        if k in seen:
            continue
        if not checked_block(b.raw, k):
            return False
        seen.add(k)
        todo.extend(u for u, _ in b.pred[k, 0])
    return 0 in seen


def visible(b, m, l, name):
    key = m.binding
    return (m.role == "dot" and m.line == m.end and m.column == name
            and m.column == b.d.columns.get(m.handle) and m.endpoints == (m.handle, None)
            and m.symbols[0].partition("@")[0] == name and not m.symbols[1]
            and b.d.on_branch(m) and binding(b, key, l)
            and (key.start, key.stop) in b.d.tokens[m.handle])


def runtime(b, site, run, graph):
    k = run["runtime"][0]
    node = graph[k]
    return (len(graph) == len(b.raw["runtime_graph"]) and not node["flag"]
            and not node["box"] and not node["dispatch"] and not run["pointer"] and not run["saved"]
            and all(u in graph for u in node["targets"])
            and len([u for u in node["targets"] if not graph[u]["cleanup"]]) == 1
            and not run["cleanup"] and run["glue"] and run["at"] == b.events[site]["at"]
            and [r for r in b.raw["runtime"] if r["at"] == run["at"] and not r["cleanup"]]
            == [{k: v for k, v in run.items() if k != "k"}])


def field_types(b, l, key):
    """Bind each non-Copy field to its own typed constructor operand.
    For a directly returned struct find the callee's unique _0 write.
    The HIR projection names must agree at the same indices."""
    y = only(b.defs[l])
    if y is None:
        return {}
    raw, init = b.raw, b.events[y]
    if init["place"] != dict(local=l, projection=[]) or erased(init["type"]) != b.v[l]["ty"]:
        return {}
    if init["k"] == "CallResult":
        raw = only(d for d in b.d.bodies.values() if d["name"] == init["callee"]
                   and d["vars"][0]["ty"] == b.v[l]["ty"])
        if not raw:
            return {}
        init = only(e for e in raw["events"] if e["k"] in WRITERS and e["place"]["local"] == 0
                    and not raw["blocks"][e["at"][0]]["cleanup"])
    if (not init or init.get("op") != "Aggregate" or not checked_block(raw, init["at"][0])
            or erased(init["type"]) != b.v[l]["ty"] or not (ag := init.get("aggregate"))
            or ag["kind"] != "struct" or ag["destructor"] or ag["arity"] != b.v[l].get("product_fields")):
        return {}
    out = {}
    for u in raw["events"]:
        if u["at"] != init["at"] or not noncopy(u):
            continue
        k = u["ordinal"]
        if (k in out or k in ag["constants"] or not 0 <= k < len(ag["fields"])
                or ag["fields"][k] != field_at(b.d.members[key], (k,))):
            return {}
        if u["repr"]["glue"]:
            out[k] = erased(u["type"])
    return out


def complete(t, text, short, context):
    if (tuple(t.m.words) != (text, short) or any(len(seq) != 2 for seq in t.words)
            or any(prefix for seq in t.words for prefix, _ in seq)):
        return
    return t.match(*([quote(s) for _, s in seq] for seq in t.words), context=context)


def moved_into(b, n):
    move = b.events[n]
    dest = only(b.peers(move["at"], "Assignment"))
    if dest is None or not noncopy(move) or using(b, dest) != n:
        return
    slot = b.events[dest]["place"]
    if (slot["projection"] or not b.v[slot["local"]]["user"]
            or slot["local"] == move["place"]["local"]):
        return
    l = slot["local"]
    var = b.v[l]
    name = b.root(l)
    lo, hi = var["source"]["span"]
    key = only(key for (body, x, y), key in b.d.by_definition.items()
               if body == b.body and lo <= x < y <= hi and key and key.local == l)
    if (name and binding(b, key, l) and name == key.name
            and (b.defs[l] == [dest] or only(a for a in b.defs[l] if b.site(a)["span"] == [lo, hi]) == dest)
            and erased(move["type"]) == erased(b.events[dest]["type"]) == var["ty"]
            and checked_block(b.raw, move["at"][0])
            and [j for j in range(len(b.v)) if b.root(j) == name] == [l]):
        return name


def moved_on_entry(b, site, field, spelling, ty):
    """Require a real move on every incoming route since initialization.

    In particular two arms may have separate moves of the same field.
    The caller also requires that this exact path is absent at the join.
    """
    todo = [tuple(b.events[site]["at"])]
    seen = set()
    found = False
    while todo:
        point = todo.pop()
        if point in seen:
            continue
        seen.add(point)
        bb, i = point
        pred = [(bb, i-1)] if i else b.pred[point]
        if point == (0, 0) or not pred:
            return False
        for prior in pred:
            reached = False
            for j in b.at.get(loc(prior), ()):
                e = b.events[j]
                if e["place"]["local"] != field["local"]:
                    continue
                if (e["place"] == field and noncopy(e) and e.get("fields") == [spelling]
                        and erased(e["type"]) == ty and checked_block(b.raw, e["at"][0])):
                    found = reached = True
                elif e["k"] in WRITERS | {"ScopeEnd", "DropSite", "Move"}:
                    return False
            if not reached:
                todo.append(prior)
    return found


def partial(b, site, t, name, context, kept, run):
    from rv3_destruction import subject_name
    e = b.events[site]
    q = e["place"]
    gone = only(e["absent"])
    if (not gone or gone in e["initialized"] or q not in e["initialized"]
            or q not in e["glue_paths"] or gone not in e["glue_paths"]
            or gone["local"] != q["local"] or kept["local"] != q["local"]
            or gone == kept or kept != run["place"]
            or any(len(p["projection"]) != 1 or "field" not in p["projection"][0]
                   for p in (kept, gone))):
        return
    skip = subject_name(b, gone, t.m)
    retain = subject_name(b, kept, t.m)
    types = field_types(b, q["local"], t.m.binding)
    x, y = (p["projection"][0]["field"] for p in (gone, kept))
    if (not skip or not retain or skip == retain or not skip.startswith(name+".")
            or set(types) != {x, y} or erased(run["type"]) != types[y]
            or run.get("fields") != retain.split(".")[1:]
            or not moved_on_entry(b, site, gone, skip.split(".")[-1], types[x])):
        return
    return complete(t, f"{name} goes out of scope. {skip} was moved out, so only {retain} is dropped.",
                    f"{name} goes out of scope. {retain} dropped ({skip} moved out).", context)


def scalar_type(b, sibling, field):
    types = set()
    for j in b.users[sibling["local"]]:
        e = b.events[j]
        if e["place"] != sibling or e.get("fields") != [field]:
            continue
        if e["k"] == "Copy" and e["copy_type"]:
            types.add(e["type"])
        if e["k"] == "Borrow" and e["kind"] == "Shared" and (p := e.get("store")) and not p["projection"]:
            ty = b.v[p["local"]]["ty"]
            if ty.startswith("&"):
                types.add(ty[1:])
    ty = only(types)
    if ty and re.fullmatch(r"bool|char|[iu](?:size|8|16|32|64|128)|f(?:16|32|64|128)", ty):
        return ty


def scalar(b, site, t, name, context):
    from rv3_destruction import subject_name
    e = b.events[site]
    q = e["place"]
    src = only(e["absent"])
    if (not src or src in e["initialized"] or q not in e["initialized"]
            or e["glue_paths"] != [src]
            or src["local"] != q["local"] or len(src["projection"]) != 1
            or src["projection"][0] not in ({"field": 0}, {"field": 1})):
        return
    i = src["projection"][0]["field"]
    sibling = dict(local=q["local"], projection=[dict(field=1-i)])
    gone = subject_name(b, src, t.m)
    side = subject_name(b, sibling, t.m)
    n = only(j for j in b.kind["Move"] if b.events[j]["place"] == src and b.reaches(j, site))
    if (not gone or not side or n is None or b.events[n].get("fields") != gone.split(".")[1:]
            or field_types(b, q["local"], t.m.binding) != {i: erased(b.events[n]["type"])}
            or not (dest := moved_into(b, n)) or not (ty := scalar_type(b, sibling, side.split(".")[-1]))):
        return
    article = "an" if ty.startswith(("i", "f")) else "a"
    return complete(t, f"{name} goes out of scope. Nothing is left to drop: {gone} moved to {dest}, "
                    f"and {side} is {article} {ty}.", f"{name} leaves scope. Nothing dropped.", context)


def no_destructor(b, e, graph):
    return (not e["replace"] and e["tracked"] and e["drop_live"] and not e["drop_origins"]
            and not any(x["op"] in ("drop", "box", "call") and x["at"] == e["at"]
                        and not x["cleanup"] for x in graph.values())
            and unoccupied(b.raw, e, b.events, b.defs))


def returned(b, end):
    block = b.blocks[end[0]]
    return block["real"] and not block["cleanup"] and block["end"] == end and not block["targets"]


def option(b, site, graph):
    """Read both clauses together, including the early return line inside
    a sentence. The two arms have no independent sentence headings."""
    e = b.events[site]
    q = e["place"]
    rt = routes(b.d, b.raw)
    sites = [j for j in b.kind["DropSite"] if b.events[j]["place"] == q]
    decl = b.v[q["local"]]
    name = b.root(q["local"])
    if (not name or q["projection"] or not decl["arg"] or not e["normal"]
            or decl["ty"] != "std::option::Option<std::string::String>"
            or len(sites) != 2 or any(b.reasons[j] or b.rows[j]["rule"] for j in sites)
            or not returned(b, e["normal"])):
        return
    edges = {}
    for j in sites:
        event = b.events[j]
        if (event["normal"] != e["normal"] or not checked_site(b, j)
                or event["glue_paths"] != [q]
                or not no_destructor(b, event, graph)
                or list(b.peers(event["at"], "RuntimeDrop"))):
            return
        case = only(outcomes(b, event["at"][0]))
        if not case or case[0] != "variant" or b.events[case[4]]["input"] != q:
            return
        edges[case[1]] = j, case
    if set(edges) != {"Some", "None"}:
        return
    (yes, x), (no, y) = edges["Some"], edges["None"]
    success, failure = b.events[yes], b.events[no]
    switch = b.blocks[x[2]]
    if (x[2] != y[2] or x[3] == y[3] or x[4] != y[4]
            or not checked_block(b.raw, x[2]) or switch["targets"] != switch["checked_targets"]
            or sorted(t for t in switch["targets"] if t[0] not in switch["invalid"])
            != sorted([[x[3], 0], [y[3], 0]])
            or rt.origins(success["at"]) != {None}):
        return
    early = only(rt.origins(failure["at"]))
    if not early or early.residual or y not in outcomes(b, early.write[0]):
        return
    part = dict(local=q["local"], projection=[dict(downcast=1), dict(field=0)])
    n = only(j for j in b.kind["Move"] if b.events[j]["place"] == part)
    if (n is None or b.events[n].get("fields") != ["0"] or x not in outcomes(b, b.events[n]["at"][0])
            or not b.reaches(n, yes) or b.events[n]["type"] != "std::string::String"
            or part not in success["absent"] or part in success["initialized"]
            or not (dest := moved_into(b, n))):
        return
    from rv3_destruction import path_context
    for t in b.participants[q["local"]]:
        m = t.m
        if (not visible(b, m, q["local"], name)
                or m.line != written_row(b, yes) or m.line != written_row(b, no)
                or not path_context(b, yes, t) or not path_context(b, no, t, early)):
            continue
        hit = complete(t, f"Parameter {name} goes out of scope when the function returns. "
                       f"Nothing is left to drop. If {name} matches Some({dest}), its String moved to {dest}. "
                       f"If {name} was None, it held no String and the function returned at L{early.line}.",
                       f"{name} goes out of scope on return. Nothing to drop. Some’s String moved to {dest}. "
                       f"On None, the function returned at L{early.line}.", None)
        if hit:
            b.record([yes, no], [hit], "both empty option returns", via=[n, x[4]])
            return bool(b.reasons[site])


def revised(b, site, t, name, context, shape, places, runs, graph):
    e = b.events[site]
    q = e["place"]
    l = q["local"]
    if (q["projection"] or e["replace"] or not e["normal"] or name != b.root(l)
            or not visible(b, t.m, l, name) or not checked_site(b, site)
            or t.m.line != written_row(b,site) or len(runs) > 1
            or any(not runtime(b, site, b.events[j], graph) for j in runs)
            or any(b.events[j]["guard"] or b.events[j]["variant_gate"] for j in runs)):
        return
    decl = b.v[l]
    ty = decl["ty"]
    if (decl["arg"] and not returned(b, e["normal"]) or
            not decl["arg"] and only(b.peers(e["normal"], "ScopeEnd", q)) is None):
        return
    if shape == "whole" and places == [q] and q in e["initialized"] and q not in e["absent"]:
        kind = {"std::rc::Rc": "Rc", "std::sync::Arc": "Arc"}.get(ty.partition("<")[0])
        run = b.events[runs[0]]
        if (kind and ty.endswith(">") and run["place"] == q and erased(run["type"]) == ty
                and e["glue_paths"] == [q]
                and not run.get("fields")):
            return complete(t, f"{name} goes out of scope. Its {kind} is dropped.",
                            f"{name} goes out of scope. {kind} dropped.", context)
    if shape == "parts" and len(places) == 1:
        return partial(b, site, t, name, context, places[0], b.events[runs[0]])
    if (shape == "no runtime destructor" and decl.get("product_fields") == 2
            and no_destructor(b, e, graph)):
        return scalar(b, site, t, name, context)
