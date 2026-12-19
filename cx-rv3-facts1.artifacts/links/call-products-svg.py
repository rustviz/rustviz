"""A missing or duplicated receipt must not turn a repeated input into a unique one."""
from svg_replays import run

alias = "edition2024/assignment_review_p4"
loop = "combos/list_iterative_drop_mem_replace"
arm = "combos/rc_refcell_list_pop_via_mem_replace"
run([
    (alias, 35, 0, 0, [("Label(…).", "Label(…) as argument 3."), "row", "column", "hidden"]),
    (alias, 35, 5, 1, [(" as argument 2", ""), ("argument 3", "argument 2"), "role"]),
    (alias, 35, 6, 2, [("repeated", "other"), ("argument 2", "argument 1"), "source"]),
    (alias, 35, 65, 0, [("Label(…)", "token(…)"), ("self_block", "repeated"), "lane"]),
    (alias, 35, 69, 1, [("argument 3", "argument 2"), "hidden"]),
    (alias, 35, 70, 0, [("argument 2", "argument 3"), "row"]),
    (alias, 35, 74, 1, [("receives", "returns"), "column"]),
    ("combos/assign_drop_vs_mem_replace_drop_point_shift", 10, 15, 0,
     [("Guard(…)", "Guard"), ("replace", "swap"), "source", "destination"]),
    ("combos/mem_swap_and_replace_avoid_drop_at_site", 10, 9, 0,
     [("argument 2", "argument 1"), "role", "hidden"]),
    ("combos/panic_between_mem_replace_and_drop_unwinds_both_values", 10, 7, 0,
     [(" as argument 2", ""), "row"]),
    (loop, 12, 7, 0, [("Nil", "Cons"), "lane"]),
    (loop, 12, 25, 0, [("On each pass", "On the first pass"), "column"]),
    (arm, 13, 35, 0, [("replace", "take"), "row"]),
    (arm, 13, 83, 0, [("Cons arm", "Nil arm"), ("receives Nil", "receives Cons(…)"), "hidden"]),
])
