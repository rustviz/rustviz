from svg_replays import run

tupled = "t2_result_targets"
question = "edition2024/progen_1906_2711_remaining_02"
local = "cond_holder_local_ref_1475"
held = "reference_arm_privileges_1962"
one = "struct_literal_moves_1143"
node = "combos/list_node_option_box_drain"
loss = ("You can’t use", "You can use", "Unusable", "Usable")
until = ("until you assign", "after you assign", "until reassigned", "after reassignment")
origin = ("value moved from", "copy of")
wrong = ("Some payload", "None payload")
run([
    (tupled, 23, 115, 0, [loss, ("_all.0", "_all.1"), "row"]),
    (tupled, 23, 116, 1, [("home", "ip"), ("_all.0", "_all.2"), "destination"]),
    (tupled, 23, 128, 2, [origin, ("_all.0", "_all.3"), "column"]),
    (tupled, 23, 119, 0, [("isn’t Copy", "is Copy"), "hidden"]),
    (tupled, 23, 120, 1, [("list", "home"), "source"]),
    (tupled, 23, 130, 2, [("list", "home"), "role"]),
    (tupled, 23, 131, 0, [("_all.3", "_all.4"), "column"]),
    ("issue_1909_range_init", 3, 2, 0, [loss, until, "row"]),
    ("issue_1909_range_init", 3, 5, 2, [("tp.0", "tp.1"), "hidden"]),
    ("known_bugs/1636_self_struct_update", 9, 22, 0, [("outer.pair", "outer.tag"), until, "hidden"]),
    ("edition2024/rv3_1969_00067", 8, 6, 1, [("p.b", "p.a"), "source", "destination"]),
    ("stored_borrow_holder_moved_990", 15, 135, 2, [("vb", "va"), "column"]),
    (question, 10, 68, 0, [("succeeds", "fails"), "no-lane"]),
    (question, 10, 69, 1, [("p.a", "p.b"), "row"]),
    (question, 10, 73, 2, [("succeeds", "fails"), "lane"]),
    (local, 3, 18, 0, [loss, ("When n", "When m"), "hidden"]),
    (local, 3, 19, 1, [origin, wrong, "column"]),
    (local, 3, 22, 2, [("L16", "L12"), wrong, "no-lane"]),
    (local, 3, 30, 2, [("else branch", "then branch"), ("1 field", "2 fields"), "no-lane"]),
    (local, 3, 227, 0, [("other than 0", "other than 1"), "role"]),
    (local, 5, 16, 2, [("L84", "L82"), wrong, "row"]),
    (node, 12, 7, 1, [wrong, ("Head arm", "Tail arm"), "hidden"]),
    (node, 12, 10, 2, [("L17", "L16"), ("node", "other"), "no-lane"]),
    (held, 3, 28, 0, [loss, ("0 arm", "1 arm"), "column"]),
    (held, 5, 21, 1, [("true", "false"), wrong, "row"]),
    (one, 23, 1, 0, [loss, "role"]),
    (one, 23, 2, 1, [("field name", "field age"), wrong, "hidden"]),
    (one, 23, 4, 2, [("name of the Some", "age of the Some"), origin, "lane"]),
])
