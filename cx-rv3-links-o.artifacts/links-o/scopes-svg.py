"""Real SVG edits for sibling storage ends (needs PYTHONPATH=$A:$A/links:$O/links-o)."""
from svg_replays import run

run([
    ("call_arg_before_try_1195", 10, 104, 1, [("early on L17 or L18", "early on L17 or L19"),
                                               ("When ? returns early on L17 or L18, w", "w"),
                                               "hidden", "column", "role", "row"]),
    ("call_arg_before_try_1195", 10, 96, 0, [("On this path, w", "w"), (", w ", ", q ")]),
    ("edition2024/let_chain_use_before_end_1424", 5, 63, 0, [("break at L24", "break at L23"), "lane"]),
    ("edition2024/ctor_let_chain_949", 6, 69, 1, [("w.len() &amp;gt; 2", "w.len() &amp;gt; 3")]),
    ("geometry_1907/rv3_1907_2711_18_arrow_along_leg", 8, 106, 1, [("if s4.len() &amp;gt; 1 branch", "if s4.len() &amp;gt; 2 branch"), "lane", "row"]),
    ("combos/try_op_in_arm_after_or_pat_move_drops_moved_binding", 3, 53, 1, [("On this path, s", "s"), "lane", "column"]),
])
