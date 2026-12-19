"""Run on actual anonymous dots, a named source and its transfer arrow."""
from svg_replays import run
import sys

plain = "for_break_drops"
returned = "breakless_loop_return_1041"
nested = "for_iterator_break_outer"
arm = "for_head_temp_in_arm_1535"
residual = "try_block_drops_1656"
run([
    (plain, 3, 6, 0, [("from it", "from w"), "hidden", "row"]),
    (plain, 3, 6, 1, [("moved", "remains"), "column"]),
    (plain, 3, 6, 2, [("loop", "closure"), "role"]),
    (plain, 3, 95, 1, [("copy.is_empty()", "w.is_empty()"), "role", "hidden", "column", "lane"]),
    (plain, 3, 95, 2, [("iterator", "temporary"), "row"]),
    (returned, 8, 39, 1, [("is false", "is true"), "lane"]),
    (returned, 8, 62, 2, [(" 0,", " 1,"), "column"]),
    (arm, 3, 13, 1, [("c is true", "c is false"), "hidden", "lane"]),
    ("exit_if_let_local_break", 3, 60, 2, [("matching Some", "matching None"), "role"]),
    (nested, 3, 53, 0, [("from row", "from rows"), "hidden"]),
    (nested, 3, 138, 1, [("L4", "L3"), "role"]),
    (nested, 3, 147, 1, [("iterator", "temporary"), "column", "row"]),
    ("for_iterator_continue_outer", 4, 120, 1,
     [("On this path", "After the loop"), "lane"] if "--prior" in sys.argv else
     [("In the if s == &amp;quot;x&amp;quot; branch", "After the loop"), ("s ==", "s !="), "lane"]),
    (residual, 6, 100, 0, [("from nested_iter", "from next"), "role"]),
    (residual, 6, 157, 1, [("On this path", "After the loop"), "hidden"]),
    ("vfix1_closure_question_owned", 4, 113, 1, [("? fails", "? succeeds"), "column", "lane"]),
])
