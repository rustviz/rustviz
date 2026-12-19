import sys

from svg_replays import run

cases = [
    ("arrow_tracks_1300", 8, 52, 0, [("d.len()", "v.len()"), "hidden", "row", "column", "lane", "role"]),
    ("exit_outer_borrow_loop", 3, 29, 0, [("created for r", "created for u"), ("d is true", "d is false")]),
    ("for_break_borrow_end", 3, 354, 0, [("c.len()", "v.len()"), "row"]),
    ("if_exit_borrow_end", 3, 294, 0, [("created for w", "created for x"), "lane"]),
    ("shapes/str8_loop_repoint_bottom_read_top", 6, 112, 0, [
        ("possible", "definite"), ("created for w", "created for r"), "hidden", "role", "column"]),
    ("combos/loop_back_edge_conditional_borrow_extends_lender", 3, 93, 0, [
        ("*a", "*b"), ("i == 0", "i == 1"), "lane", "row"]),
]
if "--relocated" in sys.argv:
    cases.extend([
        ("vfix8_while_true_back_edge", 6, 57, 0, [("c is true", "c is false"), "lane"]),
        ("break_field_out_1280", 17, 27, 0, [
            ("c is true", "c is false"), ("all fields", "some fields"), ("Nothing", "Something"),
            "hidden", "role", "row", "column", "lane"]),
        ("exit_maybe_init_1436", 6, 104, 0, [
            ("only if", "even if", "if initialized", "when empty"), ("x &amp;gt; 2", "x == 2"),
            ("ends here", "continues here", "End of scope", "Start of scope"), "lane", "row", "column"]),
        ("exit_maybe_init_1436", 6, 93, 0, [("x &amp;gt; 3", "x == 3"), "role", "hidden"]),
        ("exit_maybe_init_1436", 6, 101, 0, [("initialized", "empty"), "row"]),
        ("for_iterator_continue_outer", 3, 152, 0, [
            ("continue at L6", "continue at L5"), ("s ==", "s !="), "hidden", "row", "lane"]),
    ])
run(cases)
