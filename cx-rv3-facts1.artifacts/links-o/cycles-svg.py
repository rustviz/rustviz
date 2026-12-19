"""Change each part of the loop caption and move its hover off the column."""
from svg_replays import run

pair = "for_tuple_pattern_borrow"
tree = "vfix2_tree_insert_cursor"
exit_case = "copy_arrow_partial_result"
last = "edition2024/while_cond_move_968"
run([
    # In these three hovers the coincident call node contributes the borrow sentence.
    ("shadow_matrix_patterns", 5, 90, (0, [284]), [("on None", "on Some"), ("println!", "print!")], 284),
    ("shadow_matrix_patterns", 5, 90, 0, ["role", "row", "column", "lane"]),
    (exit_case, 7, 63, (0, [132]), [("on None", "on Some"), ("len", "other")], 132),
    (exit_case, 7, 67, 0, [("len", "other"), ("ends", "continues"), "hidden", "column", "lane"]),
    (pair, 3, 59, (0, [47]), [("each pass", "first pass"), ("println!", "print!")], 47),
    (pair, 3, 59, 0, ["role", "row", "column"]),
    (pair, 3, 61, 0, [("each pass", "every third pass"), ("last direct", "first direct"), "lane", "hidden"]),
    (pair, 3, 130, 0, [("each pass", "first pass"), ("scope", "view"), "column", "hidden"]),
    ("box_list_while_let_2018", 6, 72, 0, [("Nothing", "Something"), ("None", "Some"), "row", "role"]),
    ("cons_list_while_let_2018", 13, 74, 0, [("Nil", "Cons"), "role", "lane", "column"]),
    (last, 5, 113, 0, [("dropped", "moved"), ("None", "Some"), "hidden", "role"]),
    (last, 5, 118, 0, ["column", "row", "lane"]),
    (tree, 7, 19, 0, [("node.left", "node.right"), ("node.val", "node.key"), "lane", "no-lane", "hidden"]),
    (tree, 7, 29, 0, [("false", "true"), "lane", "column"]),
    ("cursor_as_mut_main_2023", 6, 45, 0, [("n.next", "n.val"), ("mutable", "immutable"), "role", "row"]),
])
