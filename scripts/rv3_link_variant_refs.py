"""References routed through a variant or selected inside its payload."""
from rv3_borrows import erased
from rv3_contact import resolved_use
from rv3_link_branch_products import condition
from rv3_link_destructure import alternatives
from rv3_link_inner_values import address
from rv3_link_offers import member
from rv3_link_prepared_refs import anchored, clause, initializer
from rv3_link_selected_refs import lenders, start
from rv3_link_updates import dot
from rv3_members import position
from rv3_observe import LEND, READS, only, quote
from rv3_receipts import binding_end, inputs
from rv3_transfers import using
from rv3_writes import written


def receiver(b, put, edit, path, m):
    # A projected symbol carries its disambiguator before the first dot.
    base, sep, tail = m.symbols[0].partition(".")
    if (not dot(b, put, m) or not anchored(b, m) or m.lane
            or base.partition("@")[0] + sep + tail != m.column):
        return
    key = m.binding
    if edit:
        if (not only(x for x in b.d.hir["use"] if x[4] == b.owner and x[:2] == edit[6:8]
                     and x[5:7] == (key.start, key.stop) and x[-1] == key.name)
                or not only(h for h, title in b.d.columns.items() if title == m.column.partition(".")[0]
                            and b.binding(m, h) == key and edit[6:8] in b.d.tokens[h])):
            return
    else:
        init = initializer(b, put, key)
        if not init or list(init[:2]) != b.site(put)["span"]:
            return
    return address(b, put, path, m) or position(b, put, path, m)


def placed(b, put, edit, path, site, choices):
    l = b.events[put]["place"]["local"]
    for t in b.participants[l]:
        m = t.m
        goal = receiver(b, put, edit, path, m)
        if not goal:
            continue
        for cue in dict.fromkeys(head for head, _ in t.words[0]):
            if (cue == "On this path, " or not condition(b, site.read, m, cue)
                    or choices and (not cue or any(condition(b, a, m, cue) for a in choices))):
                continue
            for noun, proof in lenders(b, site, cue):
                end = binding_end(b, put, m.binding)
                lead = goal if cue else goal[:1].upper() + goal[1:]
                if end and end > m.line:
                    num = only(x for x, row in b.d.physical.items() if row == end)
                    if num is None:
                        continue
                    ex = f"{lead} receives {noun} once the let ends on L{num}."
                    br = f"{lead} gets {noun} at binding (L{num})."
                else:
                    ex = f"{lead} receives {noun}."
                    br = ("store" if cue else "Store") + f" {noun} in {goal}."
                hit = clause(t, cue, quote(ex), quote(br))
                if hit:
                    yield [proof, hit]


def origins(b, n, span):
    r = b.events[n]
    l = r["place"]["local"]
    v = b.v[l]
    starts = b.defs[l]
    if (r["k"] != "Move" or not r["move_out"] or r["fields"] or r["place"]["projection"]
            or not b.scratch(l) or v["source"]["macros"] or tuple(v["source"]["span"]) != span
            or v["source"]["span"] != v["source"]["callsite"] or v["ty"] != erased(r["type"])
            or r["copy_type"] != v["copy_type"] or only(z for z in b.users[l] if b.events[z]["k"] in READS | LEND) != n
            or not alternatives(b, l, n, starts) or any(
                b.events[j]["k"] != "Assignment" or b.events[j]["place"] != r["place"]
                or b.events[j]["type"] != r["type"] or b.events[j]["repr"] != r["repr"]
                or b.site(j)["macros"] or b.site(j)["span"] != b.site(j)["callsite"] for j in starts)):
        return
    if len(starts) == 1 and tuple(b.site(starts[0])["span"]) == span and b.definition(n) == starts[0]:
        return starts
    arms = [h for h in b.d.hir["leg"] if h[4] == b.owner and h[7:9] == span]
    if (len(starts) != 2 or sorted(h[-1] for h in arms) != ["else", "if"]
            or len({h[5] for h in arms}) != 1 or {h[6] for h in arms} != {0, 1}):
        return
    for j in starts:
        x, y = b.site(j)["span"]
        leg = only(h for h in arms if h[0] < x < y < h[1])
        if not leg:
            return
        arms.remove(leg)
    return starts


def literal(b, put, edit, i, path, pos):
    shape = b.events[i]["aggregate"]
    span = tuple(b.site(i)["span"])
    expr = only(h for h in b.d.hir["product_expr"] if h[:2] == span and h[4] == b.owner)
    if not expr or expr[6:] != (shape["kind"], shape["arity"]):
        return
    field = shape["fields"][pos] if shape["kind"] == "struct" else pos
    part = only(h for h in b.d.hir["member_expr"] if h[4:6] == expr[4:6] and h[-1] == field)
    if (not part or not span[0] < part[0] < part[1] < span[1]
            or not only(h for h in b.d.hir["literal"] if h[4] == b.owner and h[:2] == part[:2])):
        return
    for t in b.participants[b.events[put]["place"]["local"]]:
        goal = receiver(b, put, edit, (*path, (i, pos)), t.m)
        if goal:
            hit = clause(t, "", quote(f"{goal} receives a constant."), quote(f"Store a constant in {goal}."))
            if hit:
                yield hit


def tree(b, put, edit, i, path=(), others=()):
    e = b.events[i]
    s = e.get("aggregate")
    ops = inputs(b, i)
    if (not s or not ops or s["kind"] not in ("struct", "tuple", "array", "enum")
            or s.get("destructor") or e["repr"]["glue"] or e["fields"] or e["unsize_slice"]
            or e["successor"] is not None or e["place"]["projection"] or e["type"] == "()"
            or b.site(i)["macros"] or b.site(i)["span"] != b.site(i)["callsite"]
            or any(i == k for k, _ in path)):
        return
    if s["kind"] == "enum" and (s["arity"] != 1 or s["fields"] != ["0"]
            or (s["adt"], s["name"], s["variant"]) not in (("Option", "Some", 1), ("Result", "Ok", 0))):
        return
    ids, hits, via = ([] if i == put else [i]), [], []
    for pos, n in ops.items():
        span = member(b, i, n)
        route = (*path, (i, pos))
        if not span or b.site(n) != b.site(i) or not (starts := origins(b, n, span)):
            return
        ids.append(n)
        for j in starts:
            choices = (*others, *(k for k in starts if k != j))
            if b.events[j].get("aggregate"):
                # A direct Some(tuple) binding has its own complete
                # reading in rv3_link_tuple_payloads. Do not recover its
                # inputs from the fields alone if the variant title fails.
                if (not path and i == put and s.get("adt") == "Option"
                        and b.events[j]["aggregate"]["kind"] == "tuple"):
                    return
                part = tree(b, put, edit, j, route, choices)
                if not part:
                    return
                keys, proof, support = part
                ids.extend(keys)
                hits.extend(proof)
                via.extend(support)
                continue
            if not any(b.events[k]["aggregate"]["kind"] == "enum" for k, _ in route):
                return
            if len(route) == 1 and not choices:
                return
            site = start(b, put, edit, n, j)
            if not site:
                return
            proof = only(placed(b, put, edit, route, site, choices))
            if not proof:
                return
            # A reference to the same place may pass through another
            # implicit Ref. The final receipt does not state that adjustment.
            via.extend([site.read, site.start, *site.indirect])
            if site.what == "copy":
                ids.append(site.start)
            hits.extend(proof)
    for pos in s["constants"]:
        hit = only(literal(b, put, edit, i, path, pos))
        if not hit:
            return
        hits.append(hit)
    return ids, hits, via


def variant_refs(b):
    for put in b.kind["Assignment"]:
        w = b.events[put]
        l = w["place"]["local"]
        if (not b.root(l) or w["fields"] or w["place"]["projection"] or w["unsize_slice"]
                or w["successor"] is not None or b.v[l]["ty"] != erased(w["type"]) or b.site(put)["macros"]
                or w["repr"]["glue"] or b.site(put)["span"] != b.site(put)["callsite"]):
            continue
        root, edit, extra = put, None, []
        if w["op"] == "Use":
            n = using(b, put)
            if n is None or (root := b.definition(n)) is None or not b.events[root].get("aggregate"):
                continue
            r = b.events[n]
            edit = written(b, put)
            if (not edit or edit[-1] != "assign" or edit[:2] != tuple(b.site(put)["span"])
                    or not resolved_use(b, l, list(edit[6:8]), True) or b.site(n) != b.site(put)
                    or origins(b, n, edit[10:12]) != [root] or r["repr"] != w["repr"]
                    or r["copy_type"] != b.v[l]["copy_type"] or erased(r["type"]) != b.v[l]["ty"]):
                continue
            extra.extend([n, put])
        elif w["op"] != "Aggregate":
            continue
        part = tree(b, put, edit, root)
        if part:
            keys, hits, via = part
            ids = [*extra, *keys]
            if (ids and all(hits.count(hit) == 1 for hit in hits)
                    and all(not b.rows[k]["rule"] and not b.reasons[k] for k in ids)):
                b.record(ids, hits, "references received inside a variant", via=[put, *via])
