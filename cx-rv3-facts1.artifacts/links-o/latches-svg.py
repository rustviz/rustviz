"""Break the guard, exit and resource claim on the actual jump dots."""
from svg_replays import run

scope = ("goes out of scope", "remains in scope")
drop = ("is dropped", "is retained", "Resource dropped", "Resource retained")
some = ("matching Some", "matching None")
each = ("On each pass", "On first entry")
chain = "combos/continue_inside_if_let_chain_drops_moved_binding"
run([
    ("exit_if_let_local_break", 4, 58, 0, [some, scope, drop, "lane", "column", "hidden"]),
    ("exit_if_let_local_break", 4, 102, 0, [each, drop, "role", "row"]),
    ("s1_lifecycle_paths", 10, 63, 0, [scope, each, some, "row", "column"]),
    (chain, 3, 63, 0, [("Some and matching Some", "Some"), scope, "column", "hidden"]),
    (chain, 3, 83, 0, [some, drop, "row", "lane"]),
    ("exit_continue_in_match", 4, 45, 0, [("Err", "Ok"), scope, drop, "lane", "role", "hidden"]),
    ("exit_break_continue_drops", 4, 86, 0, [("3 arm", "2 arm"), scope, "column", "row", "lane"]),
    ("exit_loop_body_all_exit", 4, 31, 0, [("other than 5", "equal to 5"), drop, "lane", "role"]),
    ("loop_break_join_1296", 4, 16, 0, [("other than 3", "other than 4"), scope, "row", "column"]),
    ("for_iterator_drop", 3, 82, 0, [each, drop, scope, "row", "lane", "column", "role"]),
    ("for_tuple_pattern_move", 3, 108, 0, [each, scope, drop, "lane", "column", "hidden"]),
])
