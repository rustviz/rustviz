"""Conditional claims survive fixed values. A prediction of the outcome must fail."""
from svg_replays import run

tests = []
for program, owner, n in (("closure_in_one_line_arm_1420", 7, 18), ("rv3_1935_33", 5, 25)):
    tests.append((program, owner, n, 0, [
        ("on both paths", "because the None arm runs"), ("borrow of o", "borrow of other"),
        "hidden", "role", "row", "column", "lane"]))
for n, cue, prediction in ((49, "In the Some arm", "The Some arm runs"),
                           (142, "When both tests match None", "Both tests match None")):
    tests.append(("else_if_let_same_name_else_let", 3, n, 0, [
        (cue, prediction), ("scope", "loop"), "column", "role", "row", "lane", "hidden"]))
for program, owner, n, cue in (
        ("nested_arm_lender_end_1418", 4, 34, "When c is false and matching None"),
        ("rv3_v2_reference_contents", 14, 68, "When Rust matches None"),
        ("arm_ref_handoff_1333", 4, 12, "When Rust matches None"),
        ("iflet_call_value_borrow_row_1548", 6, 28, "When Rust matches None"),
        ("let_else_borrow_end_1408", 3, 8, "When Rust matches None"),
        ("mut_ref_moved_in_arm_1416", 5, 7, "When c is false"),
        ("mut_ref_moved_in_arm_1416", 9, 12, "When c is true and c is false"),
        ("assign_branch_reborrow_holder_1482", 6, 20, "When Rust matches None")):
    tests.append((program, owner, n, 0, [
        (cue, "This path always runs"), ("ends", "starts"), "column", "lane", "hidden", "role", "row"]))
for program, owner in (("vfix7_unreachable_in_dead_region", 6), ("vfix8_one_line_dead_row", 5)):
    for pos in (0, 1):
        fields = ["column"] if pos else ["source", "destination"]
        tests.append((program, owner, 3, pos, [
            ("When the Boolean constant tests true", "The Boolean constant is true"),
            ("tests true", "tests false"), *fields, "lane", "row", "role", "hidden"]))
for program, owner, n in (("whole_value_moved_by_chain_953", 4, 148), ("rv3_1935_11", 3, 8)):
    tests.append(("edition2024/" + program, owner, n, 0, [
        ("ends for None and continues for Some", "ends because the None arm runs"),
        ("for Some", "for None"), "lane", "column", "role", "row", "hidden"]))
run(tests)
