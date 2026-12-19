from svg_replays import run

branch = "edition2024/else_if_ended_borrow_join_1326"
run([
    ("edition2024/chain_multiline_split_1291", 8, 23, 0, [("matching Some", "matching None"), "column", "row", "hidden"]),
    (branch, 6, 0, 0, [("c is true", "c is false"), "lane", "row", "hidden"]),
    (branch, 6, 1, 0, [("c is false", "c is true"), ("bump", "write"), "column", "role"]),
    (branch, 8, 21, 0, [("go is false", "go is true"), ("direct use", "indirect use")]),
    (branch, 8, 34, 0, [("mutably", "immutably", "Mutable borrow", "Immutable borrow"), "role"]),
    (branch, 9, 27, 0, [("n == 0", "n == 1"), "row"]),
    ("ended_borrow_join_legs_1370", 12, 20, 0, [("b is true", "b is false"), "hidden"]),
    ("ended_borrow_join_legs_1370", 12, 26, 0, [("bumpb", "bump"), "role"]),
    ("fork_release_marks_1884", 5, 15, 0, [("flag is true", "flag is false"), "lane"]),
    ("fork_release_marks_1884", 9, 13, 0, [("*child", "*m"), "column"]),
    ("fork_release_marks_1884", 18, 1, 0, [("write", "read"), "row"]),
    ("ref_end_on_other_path_1425", 9, 16, 0, [("ends", "starts")]),
    ("shapes/v13b_f13_mem_take_field", 8, 32, 0, [("? succeeds", "? fails"), "hidden", "lane"]),
])
