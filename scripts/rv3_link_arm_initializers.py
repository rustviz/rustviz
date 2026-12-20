"""Two complete aggregate assignments on the two arms of a let.

Read the qualified receipts on the destination's own column, one
sentence per assignment. A statement of the product and its shape
does not state a transfer of any particular member.
"""
from rv3_arguments import sole
from rv3_borrows import erased, issued
from rv3_contact import anchors, resolved_use
from rv3_link_field_joins import predicate
from rv3_link_issuance import reference
from rv3_link_joined_values import condition
from rv3_link_offers import member
from rv3_link_supplied_refs import moved
from rv3_link_updates import dot
from rv3_observe import only
from rv3_paths import check_path, direct_outcome, outcomes, written_row
from rv3_receipts import aggregate_phrases, inputs


def writer(b, l, i):
    e, s = b.events[i], b.site(i)
    a = e.get("aggregate")
    if (not a or a["kind"] not in ("struct", "tuple", "array") or e["k"] != "Assignment"
            or e["place"] != dict(local=l, projection=[]) or e["successor"] or e["auto_ref"]
            or e["fields"] or e["unsize_slice"] or erased(e["type"]) != b.v[l]["ty"]
            or e["repr"]["glue"] or b.v[l]["needs_drop"] or s["macros"] or s["lowering"]
            or s["span"] != s["callsite"] or not only(t for t in b.d.hir["tail"] if list(t[:2]) == s["span"])
            or only(b.peers(e["at"], "Assignment")) != i):
        return
    parts = inputs(b, i)
    if not parts or set(parts) != {0}:
        return
    n = parts[0]
    j = b.definition(n)
    q = issued(b, j) if j is not None and b.events[j].get("op") == "Ref" else None
    if (q is None or reference(b, q) != j or not moved(b, j, n) or b.site(n) != s
            or member(b, i, n) != tuple(b.site(j)["span"]) or b.site(j) != b.site(q)
            or b.events[n]["copy_type"] != (b.events[q]["kind"] == "Shared")
            or b.events[j]["auto_ref"] != (a["kind"] == "struct")):
        return
    product = only(h for h in b.d.hir["product_expr"] if h[4] == b.owner and list(h[:2]) == s["span"])
    if not product or product[6:] != (a["kind"], a["arity"]):
        return
    if a["kind"] == "tuple":
        const = only(h for h in b.d.hir["member_expr"] if h[4:7] == (b.owner, product[5], 1))
        if (a["arity"] != 2 or a["constants"] != [1] or not const
                or not only(h for h in b.d.hir["literal"] if h[4] == b.owner and h[:2] == const[:2])):
            return
    elif a["arity"] != 1 or a["constants"]:
        return
    elif a["kind"] == "struct":
        if a["name"] != a["adt"] or a["variant"] or a["destructor"]:
            return
    elif b.v[l]["ty"] != "["+erased(b.events[n]["type"])+"; 1]":
        return
    phrase = only((long, short) for long, short, extra in aggregate_phrases(b, i, parts)
                  if not extra and long.startswith("now holds "))
    if phrase:
        return phrase, q


def split(b, first, second, legs):
    cases = [only(outcomes(b, b.events[j]["at"][0])) for j in (first, second)]
    if (not all(cases) or cases[0][:2] != ("bool", True) or cases[1][:2] != ("bool", False)
            or cases[0][2] != cases[1][2]):
        return
    head = cases[0][2]
    branch = b.blocks[head]
    if (not branch["checked"] or not branch["real"] or branch["cleanup"] or branch.get("invalid")
            or branch["targets"] != branch["checked_targets"] or len(branch["targets"]) != 2
            or branch["switch"] != [["0", cases[1][3]]] or branch["otherwise"] != cases[0][3]
            or not (cue := predicate(b, branch, True))):
        return
    test = only(b.defs[branch["tested"]["local"]])
    choice = b.events[sole(b, test)]
    if (choice["k"] != "Move" or not choice["move_out"] or choice["ordinal"] != 0
            or not choice["copy_type"] or choice["type"] != "bool" or choice["fields"]):
        return
    joins, ends = set(), set()
    for i, case in zip((first, second), cases, strict=True):
        block = b.blocks[b.events[i]["at"][0]]
        join = only(block["targets"])
        if (not join or not block["real"] or block["cleanup"] or not block["checked"]
                or block["targets"] != block["checked_targets"] or direct_outcome(b, head, case[3]) != case
                or not condition(b, head, case[1], b.site(i)["span"], legs)):
            return
        ends.add(tuple(block["end"]))
        joins.add(tuple(join))
    if len(ends) == 2 and len(joins) == 1 and b.pred.get(only(joins)) == ends:
        return [cue, "In the else branch, "]


def receipt(b, t, l, writes, arms):
    m = t.m
    key = m.binding
    name = b.root(l)
    if (not key or m.role != "dot" or m.column != name or m.symbols != (name, "") or m.lane
            or key.local != l or key.body != b.body or key.line != m.line
            or (key.start, key.stop) not in b.d.tokens[m.handle]
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key
            or not all(dot(b, i, m) and written_row(b, i) == m.line for i in writes)):
        return
    init = only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[10:12] == (key.start, key.stop))
    if not init or init[6:10] != b.d.decls.get(key) or not init[2] == init[3] == m.line:
        return
    legs = [h for h in b.d.hir["leg"] if h[4] == b.owner and h[7:9] == init[:2]]
    cues = split(b, *writes, legs) if len(legs) == 2 else None
    if not cues:
        return
    long, short = [], []
    for pos, (cue, i, (pair, _)) in enumerate(zip(cues, writes, arms, strict=True)):
        if not check_path(b, i, m, cue) or check_path(b, writes[1-pos], m, cue):
            return
        long.append((cue, name+" "+pair[0]+"."))
        short.append((cue, name+" "+pair[1]+"."))
    if b.events[writes[0]]["aggregate"]["kind"] == "array":
        for cue, (_, q) in zip(cues, arms, strict=True):
            loan = b.events[q]
            src = loan["place"]["local"]
            who = b.root(src)
            a, z = b.site(q)["span"]
            if (loan["kind"] != "Shared" or loan["place"]["projection"] or not who
                    or b.source(q) != "&"+who or not resolved_use(b, src, [a+1, z], True)):
                return
            long.append((cue, f"{name}[0] receives an immutable reference to {who}."))
            short.append((cue, f"store an immutable reference to {who} in {name}[0]."))
    if t.words == [long, short]:
        for k, i in enumerate(writes):
            b.record([i], [(t.target, [k, 1], [k, 1])], "qualified aggregate initializer on this arm")


def arm_initializers(b):
    for l, ds in list(b.defs.items()):
        if (len(ds) != 2 or not b.root(l) or not b.v[l]["user"] or b.v[l]["ref"]
                or any(b.rows[i]["rule"] or b.reasons[i] for i in ds)):
            continue
        writes = sorted(ds, key=lambda j: b.site(j)["span"])
        shape = b.events[writes[0]].get("aggregate")
        if not shape or shape != b.events[writes[1]].get("aggregate"):
            continue
        arms = [writer(b, l, j) for j in writes]
        if all(arms):
            for t, name in anchors(b, l):
                if name == b.root(l):
                    receipt(b, t, l, writes, arms)
