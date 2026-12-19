"""A named resource moved into a field of a variant.

The same path is spelled on both source and destination. An enclosing
tuple may have another constant, whose initialization is independent.
A replacement additionally needs the destructor and its normal edge.
"""
from rv3_borrows import erased
from rv3_contact import anchors, resolved_use
from rv3_link_inner_values import title_for
from rv3_link_offers import member
from rv3_link_payloads import agreement
from rv3_link_prepared_refs import anchored
from rv3_link_tuple_payloads import fields, transfer
from rv3_link_updates import dot
from rv3_link_variant_refs import origins, receiver
from rv3_link_whole_writes import edge
from rv3_observe import only, quote
from rv3_paths import outcomes
from rv3_receipts import inputs
from rv3_transfers import noncopy, using
from rv3_writes import written


def variant(b, i, shape):
    """A custom single-field variant also needs a matching variant table."""
    if shape["adt"] == "Option":
        return (shape["name"] == "Some" and shape["variant"] == 1 and shape["fields"] == ["0"]
                and b.events[i]["type"].startswith("std::option::Option<"))
    token = shape["adt"] + "::" + shape["name"]
    if b.source(i).partition("{")[0].strip() != token:
        return
    ty = erased(b.events[i]["type"])
    tables = []
    for j in b.kind["Assignment"]:
        e = b.events[j]
        if (e["op"] == "Discriminant" and e.get("variants") and e["input"]
                and not e["input"]["projection"] and b.v[e["input"]["local"]]["ty"] == ty):
            tables.append(e["variants"])
    for choices in tables:
        v = only(q for q in choices if q["name"] == shape["name"])
        if (not v or v["index"] != shape["variant"] or v["arity"] != 1 or v["destructor"]
                or v["glue"] != [0] or v["empty"]):
            return
    return bool(tables)


def chain(b, root):
    i, ids, path = root, [], []
    named = tagged = False
    while all(i != prior for prior, _ in path):
        w = b.events[i]
        shape = w.get("aggregate")
        args = inputs(b, i)
        if (not shape or not args or len(args) != 1 or w["unsize_slice"] or w["fields"]
                or w["place"]["projection"] or w["successor"] or not w["repr"]["glue"]
                or shape.get("destructor") or not b.v[w["place"]["local"]]["needs_drop"]):
            return
        pos, j = only(args.items())
        if shape["kind"] == "tuple":
            if i != root or shape["arity"] != 2 or shape["constants"] != [1 - pos] or not fields(b, i):
                return
        elif shape["kind"] in ("enum", "struct") and shape["arity"] == 1 and not shape["constants"]:
            if shape["kind"] == "enum":
                if not variant(b, i, shape):
                    return
                tagged = True
            elif (shape["adt"] != shape["name"] or shape["variant"] != 0
                    or b.source(i).partition("{")[0].strip() != shape["name"]):
                return
            named |= shape["fields"] != ["0"]
        else:
            return
        span = member(b, i, j)
        if (not span or b.site(i) != b.site(j) or not noncopy(b.events[j])
                or not b.events[j]["repr"]["glue"] or (k := transfer(b, j, span)) is None
                or origins(b, j, span) != [k]):
            return
        ids.extend([j, k])
        path.append((i, pos))
        if not b.events[k].get("aggregate"):
            if named and tagged:
                return ids, path
            return
        i = k


def source(b, stage):
    n = using(b, stage)
    if n is None:
        return
    e = b.events[n]
    w = b.events[stage]
    l = e["place"]["local"]
    v = b.v[l]
    s = b.site(n)
    span = tuple(s["span"])
    if (not b.root(l) or not noncopy(e) or e["fields"] or e["place"]["projection"]
            or not v["needs_drop"] or v["guard_ref"] or v["copy_type"] or w["unsize_slice"]
            or w["fields"] or w["type"] != e["type"] or w["repr"] != e["repr"]
            or erased(w["type"]) != v["ty"] or b.site(stage) != s or not resolved_use(b, l, s["span"], True)
            or outcomes(b, e["at"][0])):
        return
    for t, src in anchors(b, l):
        m = t.m
        if (not dot(b, n, m) or not anchored(b, m) or m.lane or m.column != src
                or m.symbols[0].partition("@")[0] != src or span not in b.d.tokens[m.handle]
                or src != b.source(n) or not only(h for h in b.d.hir["use"] if h[:2] == span
                    and h[4] == b.owner and h[5:7] == (m.binding.start, m.binding.stop) and h[-1] == src)):
            continue
        yield n, t, src


def receipts(b, put, path, edit, giver, src):
    l = b.events[put]["place"]["local"]
    for t in b.participants[l]:
        m = t.m
        goal = receiver(b, put, edit, path, m)
        if not goal or t.target == giver.target or any(not dot(b, i, m) for i, _ in path):
            continue
        offer = giver.match([quote(f"{src}’s resource has moved."), quote(f"You can’t use {src}."),
                             quote(f"This provides the value moved from {src} for {goal}.")],
                            [quote(f"{src} moved."), quote("Unusable."),
                             quote(f"The value moved from {src} supplies {goal}.")])
        receipt = t.match(quote(f"{title_for(goal)} receives the value moved from {src}."),
                          quote(f"Store the value moved from {src} in {goal}."))
        if (agreement(t, receipt) != "" or agreement(giver, offer) != ""
                or any(prefix for target in (t, giver) for seq in target.words for prefix, _ in seq)):
            continue
        hits = [offer]
        if edit:
            name = m.column
            drop = t.match(quote(f"Rust drops the old value in {name} before replacing it."),
                           quote(f"Old value in {name} dropped."))
            if not drop or not all(d[0] == 0 and d[0] < r[0] for d, r in zip(drop[1:], receipt[1:])):
                continue
            hits.append(drop)
        elif b.events[put]["aggregate"].get("name") == "Some":
            name = m.column
            value = t.match(quote(f"{name} now holds the Some variant with 1 field."),
                            quote(f"{name} holds the Some variant (1 field)."))
            if not value or not all(v[0] == 0 and r[0] == 1 for v, r in zip(value[1:], receipt[1:])):
                continue
            hits.append(value)
        yield [*hits, receipt]


def variant_resources(b):
    for put in b.kind["Assignment"]:
        w = b.events[put]
        p = w["place"]
        if (not b.root(p["local"]) or p["projection"] or not w["repr"]["glue"] or w["fields"]
                or w["unsize_slice"] or w["successor"] or b.site(put)["macros"]
                or b.site(put)["span"] != b.site(put)["callsite"]
                or b.v[p["local"]]["ty"] != erased(w["type"])):
            continue
        i, edit, steps, via = put, None, [], [put]
        if w["op"] == "Use":
            a = using(b, put)
            edit = written(b, put)
            if (a is None or not edit or edit[-1] != "assign" or edit[6:8] != tuple(b.site(put)["span"])
                    or b.site(a) != b.site(put) or not noncopy(b.events[a])
                    or not resolved_use(b, p["local"], list(edit[6:8]), True)
                    or b.events[a]["repr"] != w["repr"] or b.events[a]["type"] != w["type"]
                    or (i := transfer(b, a, edit[10:12])) is None or origins(b, a, edit[10:12]) != [i]):
                continue
            via = edge(b, i, put)
            if not via or len(via) != 2:
                continue
            steps = [i, a, put]
        elif w["op"] != "Aggregate":
            continue
        data = chain(b, i)
        if not data:
            continue
        ids, path = data
        proof = only(source(b, ids[-1]))
        if not proof:
            continue
        n, t, src = proof
        hits = only(receipts(b, put, path, edit, t, src))
        keys = [n, *ids, *steps]
        if (not edit and len(path) == 2 and w["aggregate"].get("name") == "Some"
                and b.events[path[1][0]]["aggregate"]["kind"] == "struct"):
            # The existing direct-field rule reads the loss and inner
            # operand. This conclusion covers construction of the struct
            # and delivery of that whole struct into the outer payload.
            via.extend([n, *ids[2:]])
            keys = ids[:2]
        if (hits and len(set(keys)) == len(keys)
                and not any(b.reasons[k] or b.rows[k]["rule"] for k in keys)):
            b.record(keys, hits, "resource delivered through a named variant field", via=via)
