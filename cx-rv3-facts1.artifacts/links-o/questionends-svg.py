"""Visible failure notices must identify the right path, variable and effect."""
from svg_replays import run

run([
    ("try_block_drops_1656", 4, 33, 0, [("inner", "outer"), ("dropped", "kept"), "row", "role", "hidden"]),
    ("try_block_drops_1656", 5, 62, 0, [("second?", "first?"), ("fails", "succeeds"), "lane", "row"]),
    ("try_block_drops_1656", 6, 186, 0, [("fails", "succeeds"), ("dropped", "kept"), "column", "hidden"]),
    ("rv3_issues/1726_try_block_scope_end", 3, 30, 0, [("scope", "loop"), "role", "lane", "column"]),
    ("shapes/cr_p17_try_closure", 4, 56, 0, [("dropped", "kept"), "row", "hidden", "lane"]),
    ("shapes/v13_s43_closure_q_returns_local", 4, 39, 0, [("out goes", "s goes"), "role", "column", "row"]),
    ("combos/closure_returning_option_uses_try_op_independently", 4, 70, 0, [
        ("early exit", "other path"), "column", "row", "hidden"]),
    ("edition2024/if_let_chain_else_try", 4, 60, 0, [
        ("matching Some", "matching None"), ("fails", "succeeds"), "lane", "role", "hidden"]),
    ("edition2024/if_let_chain_else_try_moved", 4, 157, 0, [("scope", "loop"), "lane", "row", "column"]),
    ("loop_exit_texts_1043", 14, 25, 0, [("initializing q", "initializing r"), "column", "lane", "role"]),
    ("shapes/cr_p17_try_closure", 4, 45, 0, [("without", "after"), "role", "column", "hidden"]),
    ("vfix1_closure_question_owned", 4, 73, 0, [("fails", "succeeds"), "row", "lane", "hidden"]),
])
