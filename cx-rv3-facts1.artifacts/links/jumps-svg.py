"""Replay both styles on the real jump and brace dots."""
import sys
from svg_replays import run

if "--relocated" not in sys.argv:
    run([
        ("arm_join_boundaries_1966", 15, 16, 0,
         [("flag is true", "flag is false"), ("dropped.", "moved."), "row", "lane"]),
        ("combos/list_labeled_loop_break_value", 10, 47, 0,
         [("matching Cons", "matching Nil"), "hidden", "column"]),
        ("combos/reinit_moved_field_before_continue_outer", 6, 164, 0,
         [("dropped.", "moved."), ("j == 0", "i == 0"), "role"]),
        ("crfix3_labeled_continue_break", 3, 65, 0, [("j == i", "j != i"), "lane", "hidden"]),
        ("copy_local_exit_scope_1348", 6, 41, 0, [("scope.", "storage."), "role",
         ("x &amp;lt;= 2", "x &amp;lt; 2") if "--prior" in sys.argv else ("x &amp;gt; 1", "x &amp;gt;= 1")]),
        ("exit_loop_body_all_exit", 3, 48, 0, [("dropped.", "moved."), "row"]),
        ("exit_loop_body_all_exit", 3, 56, 0, [("is false", "is true"), "column"]),
        ("exit_break_continue_drops", 4, 80, 0, [("the 2 arm", "the 3 arm"), "row"]),
        ("for_break_drops", 3, 91, 0, [("copy.is_empty()", "w.is_empty()"), "hidden"]),
        ("for_iterator_continue_outer", 4, 118, 0,
         [("On this path", "After the loop"), "lane", "column"] if "--prior" in sys.argv else
         [("In the if s == &amp;quot;x&amp;quot; branch", "After the loop"),
          ("s ==", "s !="), "lane", "column"]),
        ("or_pattern_while_let_different_places", 3, 56, 0, [("scope.", "storage."), "role"]),
    ])
else:
    nested = "combos/break_outer_labeled_loop_drops_two_nested_scopes"
    both = "combos/continue_after_moving_outer_var_rejected_unlike_loop_local"
    run([
        (nested, 8, 69, 0, [("On each pass where i == 0 and j == 1", "After the loop"),
                           ("i == 0", "i != 0"), ("j == 1", "j != 1"), "hidden", "lane"]),
        (nested, 8, 71, 0, [("i != 0", "i == 0"), ("dropped.", "moved."), "row", "lane"]),
        (nested, 8, 73, 0, [("j != 1", "j == 1"), "column"]),
        (both, 3, 56, 0, [("flag is false", "flag is true"), ("dropped.", "moved."), "hidden"]),
        (both, 3, 58, 0, [(" or ", " and "), "role"]),
        ("combos/labeled_loop_unwraps_option_box_chain_with_break_value", 6, 53, 0,
         [("is false", "is true"), "row"]),
        ("break_field_out_1280", 12, 17, 0, [("c is true", "c is false"), "lane"]),
        ("loop_break_value_receivers", 4, 25, 0, [("scope.", "storage."), "role"]),
        ("scope_drop_review", 30, 49, 0, [("skip is true", "skip is false"), "hidden"]),
        ("combos/reinit_moved_field_before_continue_outer", 6, 157, 0, [("j == 0", "i == 0"), "column"]),
    ])
