"""Check the written source, value, predicate, lane and reachable dot."""
from svg_replays import run

run([
    ("adapter_loops_on_mut_1066", 9, 50, 0, [("each pass", "every exit"), (" i.", " j."),
                                             "lane", "column", "row", "role", "hidden"]),
    ("index_assign_through_ref", 3, 38, 0, [(" i.", " x."), "hidden"]),
    ("p4_indexed_holders", 6, 29, 0, [(" i.", " c."), "lane"]),
    ("cast_let_binding", 3, 28, 0, [("is false", "is true"), "hidden"]),
    ("constructor_articles_1950", 4, 15, 0, [("one.", "two."), "column"]),
    ("combos/closure_coerces_to_fn_ptr_only_when_capturing_nothing", 5, 2, 0, [(" f.", " x."), "role"]),
    ("arm_join_boundaries_1966", 12, 12, 0, [("Some arm", "None arm"), (" flag.", " other."),
                                            "lane", "column", "row", "role", "hidden"]),
    ("edition2024/scrutinee_temp_split_chain_1386", 5, 6, 0, [("Ok arm", "Err arm"), "lane", "column"]),
    ("combos/btree_prune_one_child_drop_flag", 16, 22, 0, [("Split arm", "Empty arm"), "row"]),
    ("loop_break_destructure_init_1396", 12, 17, 0, [("is false", "is true"), "hidden"]),
    ("arm_binding_value_1327", 7, 27, 0, [("None arm", "Some arm"), "column"]),
    ("aggregate_operand_loans_1657", 31, 19, 0, [("flag is true", "flag is false"), (" carried.", " other."),
                                               "lane", "row", "hidden", "role", "column"]),
    ("assign_branch_keeps_ref_1430", 3, 48, 0, [("else branch", "then branch")]),
])
