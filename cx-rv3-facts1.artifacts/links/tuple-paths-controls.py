"""Sibling moves may only be ignored if a different field is proved."""
from observe_case import Trial, only, replace, summary
from rv3_link_tuple_paths import fields, literal, payload, tuple_paths, using


def carriers(t, j):
    t.detach(j)
    ix = t.claim[1][j][0]
    m = t.d.marks[ix]
    t.reject([(t.d.marks, ix, replace(m, role="call"))], "role")
    if m.lane:
        t.reject([(t.d.marks, ix, replace(m, lane=""))], "stripped lane")
    return m


def trial(f, o, i):
    t = Trial(tuple_paths, f, o, i)
    b = t.b
    n = using(b, i)
    assert t.claim[0] == (n, i)
    p = b.events[n]["place"]
    a = only(b.defs[p["local"]])
    q = literal(b, a)
    path = fields(b, q, n)
    pos = int(path[0])
    member = q.operands[pos]
    seed = b.definition(member)
    m = carriers(t, 0)
    ordinal = ("first", "second", "third")[pos]
    t.wording(ordinal + " field of a temporary", "other field of a temporary", 0)
    t.wording("temporary tuple", "temporary array", 0)
    if len(t.claim[1]) > 1:
        assert m.role == "arrow"
        carriers(t, 1)
        t.wording("moved out", "was copied", 1)
        t.wording("can’t use", "can use", 1)
        if len(path) > 1:
            t.wording("String in" if "Some" in path else "first field", "other value", 0)
        t.wording(" to " + b.root(b.events[i]["place"]["local"]) + ".", " to other.", 0)
    else:
        assert m.role == "dot"
        t.wording("Move from", "Copy from", 0)
    h = m.endpoints[1] if m.role == "arrow" else m.handle
    key = t.d.chosen[h]
    t.reject([(t.d.tokens, h, t.d.tokens[h] - {(key.start, key.stop)})], "lost binding token")
    for k in ("product_expr", "member_expr", "definition"):
        t.reject([(t.d.hir, k, [])], "lost " + k)
        t.reject([(t.d.hir, k, t.d.hir[k] * 2)], "duplicate " + k)
    t.reject([(b.v[key.local]["pattern"], "span", [0, 1])], "wrong pattern")
    t.change(n, "place", dict(p, projection=[dict(field=(pos+1) % q.shape["arity"]), *p["projection"][1:]]))
    t.change(n, "fields", ["adjacent"])
    t.change(n, "ordinal", 1)
    t.change(i, "place", dict(local=0, projection=[]))
    t.change(i, "op", "Cast")
    t.change(a, "aggregate", dict(q.shape, arity=q.shape["arity"] + 1))
    t.change(a, "type", "(Other, Other)")
    t.change(member, "ordinal", q.shape["arity"])
    t.change(seed, "type", "Other")
    for j in (n, member):
        t.change(j, "move_out", [])
        t.change(j, "copy_type", True)
        t.change(j, "type", "Other")
    if "Some" in path:
        case, _, info, _, _ = payload(b, n)
        z = case[-1]
        t.change(z, "variants", [dict(x, name="Other") if x == info else x for x in b.events[z]["variants"]])
        t.change(z, "input", dict(local=0, projection=[]))
    if f == "ctor_let_950":
        t.reject([(t.d.hir, "argument", [])], "lost argument")
        ctor = b.events[seed]["aggregate"]
        t.change(seed, "aggregate", dict(ctor, destructor=True))
    if f == "tuple_scrutinee_nested" and o == 3:
        # The prior movement must prove a different field. Damage its
        # own proof, or make it take the very same slot.
        t.change(20, "move_out", [])
        t.change(20, "place", p)
        t.change(20, "fields", ["1"])


def insert():
    t = Trial(tuple_paths, "tuple_scrutinee_nested", 4, 12)
    assert set(t.claim[0]) == {8, 9, 10, 11, 12, 13, 14, 19}
    for k in range(4):
        m = carriers(t, k)
        t.wording("second field of a temporary", "first field of a temporary", k)
        if m.role == "dot":
            t.reject([(t.d.tokens, m.handle, set())], "lost source token")
    for k in ("product_expr", "member_expr", "use"):
        t.reject([(t.d.hir, k, [])], "lost " + k)
        t.reject([(t.d.hir, k, t.d.hir[k] * 2)], "duplicate " + k)
    for n in (9, 11, 13, 14, 19):
        t.change(n, "ordinal", 3)
        t.change(n, "move_out", [])
        t.change(n, "copy_type", True)
        t.change(n, "type", "Other")
    for a in (8, 10, 12, 17):
        t.change(a, "op", "Cast")
    t.change(9, "place", t.b.events[11]["place"])


insert()
trial("ctor_let_950", 14, 9)
trial("edition2024/assignment_replacements_p4", 13, 10)
trial("edition2024/assignment_replacements_p4", 13, 14)
trial("edition2024/scrutinee_temp_taken_chain_1367", 4, 17)
trial("iflet_tuple_pattern", 3, 23)
trial("match_tuple_literal_moves", 3, 24)
trial("or_pattern_tuple_scrutinee_nested", 3, 23)
trial("or_pattern_tuple_scrutinee_nested", 4, 25)
trial("rv3_call_result_projections", 9, 203)
trial("scrutinee_temp_taken_1367", 9, 13)
trial("tuple_scrutinee_call_temp_942", 4, 149)
trial("tuple_scrutinee_nested", 3, 21)
trial("tuple_scrutinee_nested", 4, 26)
trial("tuple_scrutinee_nested", 5, 21)
trial("tuple_scrutinee_part_columns", 7, 19)
trial("tuple_scrutinee_var_field_977", 7, 161)
trial("value_not_resource_1163", 17, 17)
summary()
