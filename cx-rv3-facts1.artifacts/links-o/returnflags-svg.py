"""Every possible destructor needs the right words and the right departure."""
from svg_replays import run

mixed = "known_bugs/1660_try_after_diverging_assignment"
run([
    ("return_if_value", 3, 10, 0, [
        ("b is true", "b is false"), ("resource is dropped", "resource is kept", "dropped", "kept"),
        "lane", "row", "role", "column", "hidden"]),
    ("stop_bar_under_dot_1375", 4, 14, 0, [("c is true", "c is false"), "no-lane", "column", "hidden"]),
    ("vfix6_exit_drop_after_short_circuit", 13, 15, 0, [
        ("a is false", "a is true"), ("and b is true", "and b is false"), "row", "hidden"]),
    ("scope_drop_edges", 8, 52, 0, [("0 arm", "1 arm"), ("spare", "base"), "row", "role"]),
    ("call_arg_before_try_1195", 10, 105, 0, [
        ("one ? succeeds and the next fails", "? succeeds"), "column", "row", "hidden"]),
    ("edition2024/cn2w2_producers_batch_b", 22, 58, 0, [("? takes the early exit", "? succeeds"), "role"]),
    (mixed, 3, 55, 0, [("d is true", "d is false"), "no-lane", "hidden"]),
    (mixed, 3, 55, 1, [("o? fails", "o? succeeds"), ("only if", "even if", "if initialized", "unconditionally"),
                       "row", "lane", "hidden"]),
    ("rv3_issues/1784_try_before_loop_assign", 3, 59, 1, [("i &amp;gt; n", "i &amp;lt; n"), "role", "hidden"]),
])
