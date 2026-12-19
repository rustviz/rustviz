"""Projections in enum and tuple patterns and alternatives on the same row."""
from dataclasses import replace

from observe_case import Trial, only, summary
from rv3_link_variants import variants
from rv3_transfers import payload


def trial(name, owner, index, field):
    x = Trial(variants, name, owner, index)
    (i, n), refs, _ = x.claim
    b = x.b
    read = b.events[n]
    for j, (k, *_) in enumerate(refs):
        m = x.d.marks[k]
        x.detach(j)
        x.reject([(x.d.marks, k, replace(m, role="call"))], "mark type")
        x.reject([(x.d.marks, k, replace(m, end=99999))], "mark extent")
        x.wording(field, "wrong_field", j)
        if m.role == "arrow":
            for side in (0, 1):
                names = list(m.symbols)
                names[side] = "another"
                x.reject([(x.d.marks, k, replace(m, symbols=tuple(names)))], "endpoint name")
    x.change(i, "place", dict(local=0, projection=[]))
    x.change(i, "type", "i128")
    x.change(i, "constant", True)
    x.change(n, "copy_type", not read["copy_type"])
    x.change(n, "move_out", [] if read["k"] == "Move" else [1])
    x.change(n, "ordinal", 1)
    x.change(n, "type", "i128")
    x.change(n, "fields", ["other"])
    p = read["place"]
    x.change(n, "place", dict(p, local=0))
    for pos, item in enumerate(p["projection"]):
        key = only(item)
        path = list(p["projection"])
        path[pos] = {key: 1 if item[key] == 0 else 0}
        x.change(n, "place", dict(p, projection=path))
    for table in ("case", "payload", "binding", "definition"):
        x.reject([(x.d.hir, table, [])], "missing HIR " + table)
    dst = b.v[b.events[i]["place"]["local"]]
    x.reject([(dst, "names", [])], "lost binding")
    x.reject([(dst["pattern"], "span", [0, 1])], "different pattern")
    case = payload(b, n)
    if case:
        choice, _, variant, _, _ = case
        disc = choice[4]
        x.change(disc, "input", dict(local=0, projection=[]))
        x.change(disc, "op", "Use")
        x.reject([(variant, "arity", variant["arity"] + 1)], "different variant shape")
        x.reject([(b.blocks[choice[2]], "tested", dict(local=0, projection=[]))], "other test")
    return x


trial("arrow_heads_1316", 9, 5, "first field")
trial("arrow_heads_1316", 9, 7, "second field")
trial("arrow_heads_1316", 10, 11, "first field")
trial("arrow_heads_1316", 10, 13, "second field")
ref = trial("arm_ref_handoff_1333", 4, 14, "Some part")
ref.wording("In the Some arm", "In the None arm", 0)
ref.wording("can’t use", "can use", 2)
trial("assign_branch_reborrow_holder_1482", 6, 73, "Some part")
frame = trial("combos/enum_mixed_ref_mut_and_move_fields", 9, 7, "Packet variant")
frame.reject([(frame.d.hir, "case", [h for h in frame.d.hir["case"] if h[7] != "Ping"])],
             "fake single variant")
frame.reject([(frame.d.hir, "payload", [h[:-1] + ("header",) if h[-1] == "payload" else h
                                        for h in frame.d.hir["payload"]])], "different HIR member")
second = trial("combos/expr_nested_match_partial_consume", 11, 14, "second field")
second.change(13, "place", second.b.events[15]["place"])
trial("combos/btree_prune_one_child_drop_flag", 16, 12, "right in the Split")
trial("combos/continue_inside_guarded_match_arm_in_loop", 3, 54, "String in item")
alt = trial("combos/guard_on_or_pattern_runs_per_alt", 3, 79, "pair.1")
alt.wording("pair.1", "pair.0", 1)
alt.reject([(alt.d.marks, 88, replace(alt.d.marks[88], lane="6.1"))], "real sibling arm")
alt.reject([(alt.d.marks, 210, replace(alt.d.marks[210], endpoints=alt.d.marks[208].endpoints))],
           "other valid tuple endpoint")
trial("combos/guard_on_or_pattern_runs_per_alt", 3, 95, "pair.0")
pair = trial("combos/enum_or_pat_drops_unbound_sibling", 16, 3, "second field")
pair.wording("In the Tagged arm", "In the Small arm", 0)
trial("combos/enum_or_pat_drops_unbound_sibling", 16, 5, "Small part")
summary()
