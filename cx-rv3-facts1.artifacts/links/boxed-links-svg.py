"""Actual labeled field, allocation, nested option and cursor write."""
from svg_replays import run

a = "vfix2_tree_insert_cursor"
b = "vfix2_list_append_cursor"
c = "vfix2_loop_cursor_insert"
d = "combos/bst_rotate_reinit_moved_child"
e = "combos/list_node_option_box_drain"
run([
    (a, 7, 43, 0, [("field val", "field left"), "hidden", "column"]),
    (a, 7, 54, 1, [("Node", "List"), ("None", "Some"), "row", "role"]),
    (a, 7, 55, 2, [("Some payload", "None payload"), "lane", "hidden"]),
    (a, 7, 61, 2, [("*slot", "*other"), "column"]),
    (b, 6, 24, 0, [("After the loop ends", "When the loop starts"), "row", "column"]),
    (b, 6, 27, 1, [("List", "Node"), "hidden", "lane"]),
    (b, 6, 31, 2, [("Box::new", "Rc::new"), ("drops", "retains", "dropped", "retained"), "role"]),
    (c, 7, 13, 0, [("val", "key"), "lane", "row"]),
    (c, 7, 56, 1, [("matches None", "matches Some"), "hidden"]),
    (c, 7, 56, 2, [("payload of (*slot)", "payload of (*cur)"), "column"]),
    (d, 14, 13, 0, [("Some value", "None value"), ("field left", "field right"), "hidden", "column"]),
    (d, 14, 20, 1, [("field key", "field name"), ("Branch", "Node"), "role", "row"]),
    (e, 13, 11, 0, [("n2", "n1"), "row", "lane"]),
    (e, 13, 15, 1, [("String::from", "String::new"), "role", "column"]),
])
