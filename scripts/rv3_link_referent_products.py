"""A complete struct is prepared, then moved into *r after the old drop.

Match the written names to the MIR ordinals at each nesting depth.
The two receipts for each non-literal field name both its place behind
the reference and its path in the whole value. A repeated call needs
a distinct field on its own incoming glyph as well.
"""
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import column, on_site
from rv3_link_conditional_moves import moves
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_prepared_refs import anchored
from rv3_link_referents import place
from rv3_link_result_inputs import stage
from rv3_link_reused_fields import STRING, exact, new_string, read, use
from rv3_link_updates import dot
from rv3_link_whole_writes import edge, token
from rv3_observe import only
from rv3_paths import check_path
from rv3_receipts import inputs
from rv3_transfers import using
from rv3_writes import written


def supply(b, a, span, field):
    e = b.events[a]
    if e["type"] != STRING or e["fields"] or e["unsize_slice"]:
        return
    if e["k"] == "CallResult":
        fn = new_string(b, a, span)
        if not fn:
            return
        c = call(b, a)
        text = f"{fn}’s result to field {field} of a temporary."
        hit = only(hit for t in b.lines[c.written[2]]
                   if t.m.role == "fn" and not t.m.binding and not t.m.lane and t.m.line == t.m.end
                   and t.m.endpoints == (None, None) and t.m.symbols == (fn, "")
                   and c.written[6:8] in b.d.tokens.get(t.m.handle, ())
                   and on_site(b, a, t.m) and check_path(b, a, t.m, "")
                   and (hit := read(t, "", ["This moves " + text], ["Move from " + text])))
        if hit:
            return [a], [], hit, "the result of " + fn
        return
    loss = only(moves(b, a))
    if loss:
        n, t, label, cue, hit = loss
        m = t.m
        if (not cue and not m.lane and anchored(b, m) and use(b, m.binding, span)
                and span in b.d.tokens[m.handle] and m.symbols == (label, "")
                and hit == read(t, "", [f"{label}’s resource has moved.", f"You can’t use {label}."],
                                [f"{label} moved.", "Unusable."])):
            return [], [a, n], hit, "the value moved from " + label


def product(b, i, prefix=""):
    e = b.events[i]
    s = e.get("aggregate")
    args = inputs(b, i)
    if (not s or s["kind"] != "struct" or s["variant"] or s["destructor"] or not args
            or not s["adt"] == s["name"] == e["type"] or e["fields"] or e["unsize_slice"]
            or e["successor"] is not None or not e["repr"]["glue"]
            or b.v[e["place"]["local"]].get("product_fields") != s["arity"]
            or s["constants"] != [p for p in range(s["arity"]) if p not in args]):
        return
    expr = only(x for x in b.d.hir["product_expr"] if x[4] == b.body and list(x[:2]) == b.site(i)["span"])
    if not expr or expr[6:] != ("struct", s["arity"]) or expr[2] != expr[3]:
        return
    # A complete display follows field order. Withhold on reordered
    # fields even if the leaf names would separately match.
    members = sorted(x for x in b.d.hir["member_expr"] if x[4:6] == expr[4:6])
    if ([x[6] for x in members] != s["fields"] or len(members) != s["arity"]
            or len(set(s["fields"])) != s["arity"]):
        return
    ids, via, refs, leaves, sequence = [], [], [], [], []
    for p, item in enumerate(members):
        path = prefix + "." + item[6]
        span = item[:2]
        if p not in args:
            if not only(q for q in b.d.hir["literal"] if q[:5] == item[:5]):
                return
            leaves.append((path, "a constant"))
            continue
        n = args[p]
        a = stage(b, n, span)
        if (a is None or member(b, i, n) != span or b.site(n) != b.site(i)
                or not expr[0] < span[0] < span[1] < expr[1]):
            return
        if b.events[a].get("aggregate"):
            nested = product(b, a, path)
            if not nested:
                return
            keys, steps, hits, values, order = nested
            ids.extend(keys)
            via.extend(steps)
            refs.extend(hits)
            leaves.extend(values)
            sequence.extend(order)
        else:
            source = supply(b, a, span, item[6])
            if not source:
                return
            keys, steps, hit, value = source
            ids.extend(keys)
            via.extend(steps)
            refs.append(hit)
            leaves.append((path, value))
            sequence.append(a)
        ids.append(n)
    sequence.append(i)
    return [*ids, i], via, refs, leaves, sequence


def receipt(t, name, caller, leaves):
    head = [f"Rust drops the old value in *{name} before replacing it.",
            f"This assignment writes a new value to *{name}.",
            (f"This is the last direct use of the caller’s reference in {name}." if caller else
             f"This is the last direct use of the current reference in {name}.")]
    brief = [f"Old value in *{name} dropped.", f"*{name} is written here.",
             (f"Last direct use of parameter {name}." if caller else
              f"Last direct use of the current reference in {name}.")]
    for path, value in leaves:
        head.append(f"(*{name}){path} receives {value}.")
        brief.append(f"Store {value} in (*{name}){path}.")
    for path, value in leaves:
        if value != "a constant":
            head.append(f"Moving the whole value carries {value} into {name}{path}.")
            subject = value[0].upper() + value[1:]
            brief.append(f"{subject} goes to {name}{path} with the whole value.")
    return read(t, "", head, brief)


def distinct(b, refs):
    """The leaf receipts occur in source order. When a call repeats,
    require the field-specific glyphs to agree in that same order.
    """
    if len({r[0] for r in refs}) != len(refs):
        return False
    previous = {}
    for p, *_ in refs:
        m = b.by_target[p].m
        if m.role != "fn":
            continue
        node = only(x for x in b.d.panel.iter() if x.get("data-rv-id") == m.id)
        if node is None or not node.get("x") or not node.get("y"):
            return False
        x, y = float(node.get("x")), float(node.get("y"))
        prior = previous.get(m.symbols)
        if prior and (prior[0] >= x or prior[1] != y or prior[2] != m.handle):
            return False
        previous[m.symbols] = x, y, m.handle
    return True


def replacement(b, put):
    w = b.events[put]
    p = w["place"]
    l = p["local"]
    v = b.v[l]
    name = b.root(l)
    if (p["projection"] != ["deref"] or not name or not v["ref"] or v["immutable_ref"]
            or v["guard_ref"] or v["copy_type"] or v["ty"] != "&mut " + w["type"] or w["successor"] is not None or w["fields"]
            or w["unsize_slice"] or not w["repr"]["glue"] or b.owner != b.body):
        return
    j = using(b, put)
    h = written(b, put)
    if (j is None or b.site(j) != b.site(put) or not h or h[2] != h[3] or h[-1] != "assign"
            or not h[0] == h[6] < h[7] < h[10] < h[11] == h[1] or not exact(b, put, h[6:8])
            or only(n for n in b.defs[l] if b.events[n]["place"] == p and written(b, n) == h) != put):
        return
    i = stage(b, j, h[10:12])
    if i is None or w["repr"] != b.events[i]["repr"] or w["type"] != b.events[i]["type"]:
        return
    old = edge(b, i, put)
    root = dict(local=l, projection=[])
    change = only(b.peers(w["at"], "ReferentWrite", p))
    last = only(b.peers(w["at"], "ReferenceLastUse", root))
    start = only(n for n in [*b.kind["Parameter"], *b.defs[l]] if b.events[n]["place"] == root)
    if (not old or len(old) != 2 or b.events[old[1]]["place"] != p or not path_to(b, old[0], put)
            or change is None or b.events[change]["successor"] is not None or last is None
            or b.events[last]["also_defines"] or any(b.site(n) != b.site(put) for n in (change, last))
            or start is None or not b.reaches(start, old[0])
            or v["arg"] != (b.events[start]["k"] == "Parameter")
            or not v["arg"] and (b.events[start]["op"] != "Ref" or erased(b.events[start]["type"]) != v["ty"])):
        return
    built = product(b, i)
    if not built:
        return
    keys, steps, refs, leaves, order = built
    ids = [*keys, j]
    via = [*steps, start, *old, put, change, last]
    if (len(set(ids + via)) != len(ids + via) or not distinct(b, refs)
            or not all(path_to(b, a, z) for a, z in zip(order, order[1:]))):
        return
    final = only(hit for t in b.participants[l] if dot(b, put, t.m) and not t.m.lane
                 and column(b, l, t.m) == name and token(b, l, h, t.m)
                 and place(b, put, h, t.m) == "*" + name and not b.d.stroke_lanes.get(t.m.id)
                 and all(on_site(b, n, t.m) and check_path(b, n, t.m, "") for n in ids)
                 and (hit := receipt(t, name, v["arg"], leaves)))
    if final:
        return ids, [final, *refs], via


def proofs(b):
    for i in b.kind["Assignment"]:
        w = b.events[i]
        if w["op"] == "Use" and w["place"]["projection"] == ["deref"]:
            if result := replacement(b, i):
                yield result


def referent_products(b):
    for ids, refs, via in proofs(b):
        b.record(ids, refs, "struct fields carried by a whole replacement through a reference",
                 via=via, unbound="fn")
