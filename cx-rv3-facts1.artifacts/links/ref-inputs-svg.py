import sys

from svg_replays import base, read, run


def hover(name, owner, i, text, dot=()):
    # The browser shows a combined caption over coincident triggers.
    # Damage the supplying call node and the linked dot independently.
    b = read(base / sys.argv[1], name, owner)
    nr, (k, _), _ = b.conclusions[b.reasons[i][0]][1][0]
    line = b.by_target[nr].m.line
    clause = b.by_target[nr].words[0][k][1]
    carriers = {tag.get("data-rv-id") for tag in b.d.panel.iter()
                if clause in tag.get("data-tooltip-text", "")}
    raw, = [j for j, m in enumerate(b.d.marks)
            if m.line == line and m.role == "call" and m.id in carriers]
    yield name, owner, i, (0, [raw]), text, raw
    if dot:
        yield name, owner, i, 0, dot


held = "aggregate_hold_end_1941"
run([
    *hover(held, 4, 20, [("*first", "first"), ("read", "write")], ["hidden", "row", "role", "lane", "column"]),
    *hover(held, 19, 20, [("flag is true", "flag is false")], ["lane"]),
    *hover(held, 21, 13, [("opaque_reborrow", "other"), ("else branch", "then arm")]),
    *hover("identity_by_mir_local", 4, 7, [("2 of replace", "1 of replace")], ["role"]),
    *hover("mut_ref_passed_as_shared_1329", 15, 3, [("x in look", "y in look")], ["hidden", "column"]),
    *hover("combos/mut_ref_moves_into_generic_vs_reborrows_concrete", 6, 20, [
        ("_t in generic", "_v in generic"), ("a mutable", "an immutable", "Mutable", "Immutable")], ["row"]),
    *hover("edition2024/progen_1968_6607_guarded_match_reborrow_release", 7, 40, [
        ("_t in take_gen", "_u in take_gen")], ["lane"]),
    ("rv3_issues/1695_mut_read_then_oneline_if", 3, 24, 0, [("else branch", "then arm")]),
    *hover("alias_d_capture", 8, 37, [("a in longest", "b in longest"), ("*x", "x")], ["hidden", "row", "lane"]),
    *hover("field_reborrow_param_1538", 9, 2, [("r in holder", "s in holder")], ["role"]),
    *hover("known_bugs/1823_shared_ref_of_mut_hedge", 11, 15, [("push", "pop")], ["column"]),
    *hover("reference_loan_holders_1862", 8, 5, [("argument 1 of read", "argument 2 of read")], ["row"]),
])
