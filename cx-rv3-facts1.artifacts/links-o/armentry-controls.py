"""End an indexed loan only on the precise selected arm."""
import sys

from observe_case import Body, Trial, base, only, pointer_targets, rb, replace, summary
from rv3_borrows import issue_store
from rv3_inventory import loc
from rv3_link_branch_ends import decision
from rv3_link_o_armentry import run
from rv3_link_phases import reservation
from rv3_observe import LEND, READS
from static_cases import runtime_rejected


def check(program, owner, n, mode, phrase):
    x = Trial(run, program, owner, n, expect="loan ends at " + mode)
    b = x.b
    e = b.events[n]
    k, z = e["at"][0], e["successor"][0]
    branch = b.blocks[k]
    i = only(j for kind in LEND for j in b.kind[kind] if b.events[j]["loan"] == e["loan"])
    q = b.events[i]
    a = issue_store(b, i)
    target = x.claim[1][0][0]
    m = b.by_target[target].m
    assert x.claim[0] == (n,) and len(x.claim[1]) == 1
    x.detach(0)
    x.wording(" ends", " continues", 0)
    x.wording("mutable", "unknown", 0)
    x.wording(phrase, "different", 0)
    x.reject([(b.d.stroke_lanes, m.id, "other")], "stroke")
    for key, val in (("role", "call"), ("lane", ""), ("end", m.end + 1),
                     ("endpoints", m.endpoints[::-1]), ("words", [s + " " + s for s in m.words])):
        x.reject([(x.d.marks, target, replace(m, **{key: val}))], key)
    for field in ("use", "definition", "binding"):
        x.reject([(x.d.hir, field, [])], field)
    x.change(i, "region", 99999)
    x.change(i, "store", dict(local=0, projection=[]))
    x.change(i, "kind", "Mut { kind: Default }" if q["kind"] == "Shared" else "Shared")
    x.change(a, "op", "Use")
    x.change(a, "type", "&Other")
    x.change(n, "place", q["store"])
    x.change(n, "imaginary", True)
    x.change(n, "successor", [0, 0])
    x.reject([(b.raw["loans"][q["loan"]], "place", q["store"])], "other loan")
    x.reject([(b.raw["indexed"], str(q["region"]), "")], "region gap")
    x.reject([(b.raw, "region_exits", [v for v in b.raw["region_exits"]
                                      if v != [e["successor"], e["loan"]]])], "missing cut")
    x.reject([(b.site(n), "macros", [["test", "other"]])], "callsite")
    if b.root(q["store"]["local"]):
        x.wording("created for ", "passed to ", 0)
        slot = b.v[q["store"]["local"]]
        x.reject([(slot, "user", False)], "unnamed holder")
        x.reject([(slot["source"], "span", [0, 1])], "holder site")
    if q["k"] == "Reservation":
        seq = reservation(b, i)
        x.change(seq.activate, "place", q["store"])
        x.change(seq.store, "auto_ref", False)
        x.change(seq.move, "ordinal", 99)
    read = only(b.peers(e["at"], READS))
    x.change(read, "ordinal", 1)
    x.change(read, "copy_type", False)
    x.change(read, "op", "Call")
    x.change(read, "place", q["store"])
    x.change(read, "type", "bool")
    x.reject([(branch, "tested", q["store"])], "tested")
    x.reject([(branch, "checked_targets", [])], "unchecked")
    x.reject([(branch, "invalid", [z])], "invalid")
    x.reject([(branch, "otherwise", k)], "otherwise")
    x.reject([(branch, "switch", [["99", branch["switch"][0][1]], *branch["switch"][1:]])], "tag")
    x.reject([(b.blocks[z], "cleanup", True)], "cleanup")
    end = b.sites[loc(e["successor"])]
    x.reject([(end, "span", [0, 1]), (end, "callsite", [0, 1])], "successor location")
    if mode.endswith("match arm"):
        for field in ("match", "arm", "leg"):
            x.reject([(x.d.hir, field, [])], field)
        key = b.owner, m.lane
        leg = b.d.legs[key]
        phantom = (*leg[:4], b.owner, int(m.lane.split(".")[0]), 0, *leg[8:10])
        x.reject([(x.d.hir, "guard", [phantom])], "guarded")
        x.reject([(x.d.legs, key, (*leg[:8], 0, 1, *leg[10:]))], "arm pattern")
        x.reject([(x.d.legs, key, (*leg[:2], m.line + 1, *leg[3:]))], "arm row")
        x.reject([(branch, "switch", [[branch["switch"][0][0], z if branch["switch"][0][1] != z else k],
                                       *branch["switch"][1:]])], "arm destination")
    if mode == "integer match arm":
        l = branch["tested"]["local"]
        if b.v[l]["arg"]:
            x.reject([(b.v[l], "arg", False)], "local test")
        else:
            initial = only(b.defs[l])
            x.change(initial, "constant", False)
            x.change(initial, "op", "Ref")
            x.change(initial, "type", "bool")
            x.reject([(b.v[l], "arg", True)], "shadowed argument")
            x.reject([(b.site(initial), "macros", [["test", "other"]])], "macro operand")
            x.reject([(x.d.hir, "literal", [])], "tested literal")
            x.reject([(x.d.hir, "initializer", [])], "selector initializer")
            runtime_rejected(x, phrase, "This branch runs")
        x.reject([(b.v[l], "ty", "bool")], "argument type")
        return x
    made = decision(b, k, z)[1][1]
    x.change(made, "op", "Use")
    x.change(made, "variants", [])
    x.change(made, "input", dict(local=0, projection=[]))
    x.change(made, "place", q["store"])
    x.reject([(b.events[made]["variants"][1], "arity", 0)], "Some arity")
    if q["k"] == "Reservation":
        x.change(seq.invoke.result, "callee", "unrelated::as_mut")
        x.reject([(x.d.hir, "application", [])], "application")
    if "else" in mode:
        x.reject([(end, "ends_slot", 0)], "unrelated cleanup")
        x.reject([(x.d.hir, "test", [])], "other test")
        x.reject([(x.d.hir, "if", [])], "other if")
        yes = b.owner, m.lane[:-1] + "0"
        then = b.d.legs[yes]
        x.reject([(x.d.legs, yes, (*then[:1], then[1] + 1, *then[2:]))], "then boundary")
        if q["k"] == "Borrow":
            x.reject([(x.d.hir, "address", [])], "address")
        if mode == "else entry on None":
            leg = b.d.legs[b.owner, m.lane]
            x.reject([(x.d.legs, (b.owner, m.lane), (*leg[:-1], "if"))], "other branch")

    return x


check("arm_value_after_early_exit_1501", 4, 5, "integer match arm", "For values other than 0")
check("combos/option_box_as_deref_mut_reborrows_inner", 3, 12, "implicit else entry on None", "When Rust matches None")
check("edition2024/progen_1906_1127_45_sibling_holder", 3, 8, "else entry on None", "When Rust matches None")
check("else_if_let_name_reuse", 3, 11, "else entry on None", "When Rust matches None")
check("field_moves_with_struct_1283", 8, 15, "None match arm", "In the None arm")
check("geometry_1907/rv3_1907_1127_04_arrow_along_leg", 3, 8, "else entry on None", "When Rust matches None")
check("geometry_1907/rv3_1907_1127_09_arrow_along_leg", 3, 9, "implicit else entry on None", "When Rust matches None")
check("known_bugs/1626_repoint_return_let_else", 4, 9, "integer match arm", "In the 1 arm")
check("known_bugs/1626_repoint_return_let_else", 4, 7, "integer match arm", "In the _ arm")
check("known_bugs/1662_arm_loan_kinds", 4, 8, "integer match arm", "In the _ arm")
check("known_bugs/1662_arm_loan_kinds", 4, 10, "integer match arm", "In the 1 arm")
check("ref_move_fields_2024", 6, 12, "None match arm", "In the None arm")
check("rv3_issues/1567_match_reborrow_param_end_b", 3, 6, "integer match arm", "For values other than 1")
check("rv3_issues/1648_match_reborrow_inner_if_reads", 3, 8, "integer match arm", "For values other than 1")
check("rv3_issues/1801_else_if_no_final_else_join", 3, 7, "else entry on None", "When Rust matches None")

# Statically checked destinations remain conditional when the scrutinee
# has a fixed value. Demand the constructor, including a field receiver.
check("outer_ref_end_in_match_arm", 3, 5, "integer match arm", "For values other than 1")
check("repoint_match_read_first_806", 3, 9, "integer match arm", "In the 1 arm")
check("repoint_match_read_first_806", 3, 7, "integer match arm", "In the _ arm")
check("dead_loan_write_796", 8, 5, "integer match arm", "For values other than 0")
for program, owner, n, store, mode in (
        ("field_write_return_in_line_1349", 6, 14, 1, "None match arm"),
        ("match_local_ref_reborrow", 3, 8, 1, "None match arm"),
        ("if_let_binding_borrow", 5, 8, 1, "else entry on None"),
        ("iflet_call_borrow_else", 3, 13, 3, "else entry on None"),
        ("edition2024/rv3_1955_06", 11, 16, 6, "else entry on None"),
        ("assign_branch_reborrow_holder_1482", 6, 21, 10, "implicit else entry on None"),
        ("assign_branch_reborrow_holder_1482", 11, 28, 14, "implicit else entry on None"),
        ("shapes/v13b_f03_option_mut_juggle", 3, 22, 11, "implicit else entry on None"),
        ("vfix5_write_through_stored_reference", 6, 31, 7, "implicit else entry on None")):
    phrase = "When Rust matches None" if "else" in mode else "In the None arm"
    x = check(program, owner, n, mode, phrase)
    runtime_rejected(x, phrase, "Rust matches None at runtime")
    agg = x.b.events[store]["aggregate"]
    assert agg["name"] == "Some" and agg["variant"] == 1
    x.reject([(agg, "variant", 0)], "wrong constructor")
    x.reject([(agg, "adt", "Other")], "other enum")
    if program == "assign_branch_reborrow_holder_1482" and owner == 11:
        x.reject([(x.d.hir, "field", [])], "receiver field")
        x.change(17, "ordinal", 1)

# Unsupported tuple selector, two reaching definitions and nested edges.
folder = base / sys.argv[1]
for program, owner, n in (
        ("match_binding_end_in_nested_arm_1513", 3, 8),
        ("vfix6_stored_reference_alternatives", 5, 32),
        ("two_ends_nested_arm_1559", 9, 32)):
    d = rb.Drawing(folder, folder / (program + ".rs.z"))
    b = Body(d, d.bodies[owner], list(pointer_targets(d)))
    run(b)
    assert b.events[n]["k"] == "LoanEnd" and not b.reasons[n]
# Preserve the direct Ref proof on an implicit failure.
for program, owner, n in (("geometry_1907/rv3_1907_1127_23_arrow_along_leg", 3, 8),
                          ("geometry_1907/rv3_1907_2711_20_arrow_along_leg", 4, 24)):
    d = rb.Drawing(folder, folder / (program + ".rs.z"))
    b = Body(d, d.bodies[owner], list(pointer_targets(d)))
    run(b)
    assert not b.reasons[n]
    checked = Body(d, d.bodies[owner], list(pointer_targets(d)))
    checked.prove()
    assert [checked.conclusions[j][2] for j in checked.reasons[n]] == [
        "loan ends on implicit failure at the end of the if"]
summary()
