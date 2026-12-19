"""Test the success dot at the end of each declaration on the rendered drawing."""
from svg_replays import run

main = "let_else_borrow_end_1408"
some = ("Some", "None")
subject = ("borrow of ", "borrow of another ")
ends = (" ends", " starts")
kind = ("immutable", "mutable")
prediction = ("When ", "This branch runs because ")
run([
    ("nested_let_else_1935", 3, 18, 0, [prediction, ("false", "true"), some, ends, "lane", "row", "hidden"]),
    ("edition2024/progen_1906_1127_01_event_on_dead_column", 3, 21, 0,
     [prediction, ("true", "false"), some, subject, "lane", "no-lane", "column"]),
    (main, 3, 13, 0, [some, ends, kind, subject, "row", "lane", "no-lane", "column", "role", "hidden"]),
    (main, 6, 21, 0, [some, ends, "row", "lane", "column"]),
    (main, 7, 22, 0, [some, subject, "row", "lane", "no-lane"]),
    (main, 8, 30, 0, [some, subject, ends, "row", "lane", "hidden"]),
    ("let_else_repoint_unused_1579", 4, 13, 0, [some, kind, ends, "row", "lane", "column"]),
    ("edition2024/progen_1906_1127_01_copied_parameter", 6, 192, 0, [some, ends, "row", "lane"]),
    ("edition2024/rv3_1969_00108", 9, 167, 0, [("succeeds", "fails"), some, ends, "row", "lane"]),
])
