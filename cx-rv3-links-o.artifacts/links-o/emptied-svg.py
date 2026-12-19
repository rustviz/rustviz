"""Edit the no-destructor clause, its heading and the actual row and anchor."""
from svg_replays import run

effect = ("runs no destructor", "runs a destructor", "No destructor", "Destructor")
write = ("This assignment writes", "This assignment reads", "is written", "is read")
kind = ("an Option", "a Result")
pair = "box_payload_reassign_893"
cases = "edition2024/let_chain_join_before_if_1460"
run([
    (pair, 7, 9, 0, [effect, write, ("*bm", "*b2"), "row", "column", "hidden"]),
    (pair, 7, 168, 0, [effect, ("*b3", "b3"), "lane", "role", "source"]),
    ("issue_1909_review_drop", 3, 3, 0, [write, effect, ("*b", "b"), "column", "role"]),
    ("or_pattern_let_different_fields_reassign", 6, 54, 0,
     [effect, ("p.a", "p.b"), ("String::from", "String::new"), "lane", "row"]),
    ("or_pattern_let_reassign_holds", 6, 63, 0, [effect, ("p.a", "p.b"), kind, "hidden", "row"]),
    ("combos/partial_move_and_reinit_through_nested_box", 6, 6, 0,
     [effect, ("bb.a", "bb.b"), ("fresh", "old"), "source", "lane", "column"]),
    ("combos/reinit_moved_field_before_continue_outer", 6, 136, 0,
     [effect, ("format!", "println!"), ("On each pass", "On the last pass"), "row", "role"]),
    ("combos/partial_move_one_arm_reinit_restores_whole_struct", 6, 8, 0,
     [effect, ("swap is true", "swap is false"), ("p.a", "p.b"), "column", "hidden"]),
    ("rv3_facts_review_1833", 34, 23, 0, [effect, ("t.1", "t.0"), ("c is true", "c is false"), "lane", "row"]),
    (cases, 6, 31, 0, [effect, kind, ("c is true", "c is false"), "source", "lane", "row"]),
    (cases, 9, 39, 0, [effect, kind, ("else branch", "then branch"), "hidden", "column"]),
    (cases, 11, 80, 0, [effect, ("c is true and c is true", "c is true and c is false"), "role", "lane"]),
    ("cursor_take_2023", 6, 30, 0, [effect, ("take", "put"), ("On each pass", "On this path"), "row", "column"]),
    ("combos/bst_rotate_reinit_moved_child", 13, 18, 0,
     [effect, ("root.left", "root.right"), ("Node then Some", "Node then None"), "lane", "source"]),
    ("combos/option_box_let_else_pop_and_reinit", 9, 16, 0,
     [effect, ("st.top", "st.base"), ("matches Some", "matches None"), "hidden", "column"]),
])
