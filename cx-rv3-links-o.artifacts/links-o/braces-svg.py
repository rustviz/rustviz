"""Both the plain clause at the brace and the separate early receipt matter."""
from svg_replays import run

scope = ("goes out of scope", "remains here", "leaves scope", "remains here")
the_end = ("scope for", "contents of", "scope for", "contents of")
attempt = "known_bugs/1699_try_projected_place"
run([
    ("ctor_payload_copy_866", 15, 104, 0, [scope, ("L29", "L30"), ("None", "Some"),
                                          "lane", "column", "row", "role", "hidden"]),
    ("edition2024/progen_1906_1127_01_copied_parameter", 6, 481, 0,
     [("both tests match None", "both tests match Some"), ("L20", "L21"), "role", "row"]),
    ("edition2024/progen_1906_2711_39_invalid_state", 3, 72, 0, [scope, ("L3", "L4"), "lane", "column"]),
    ("edition2024/rv3_1969_00108", 9, 263, 0, [("L18", "L20"), ("L21", "L22"), ("L24", "L26"),
                                             scope, "row", "hidden"]),
    ("exit_maybe_init_1436", 4, 69, 0, [the_end, ("d is false", "d is true"), "role", "lane", "column"]),
    ("exit_maybe_init_1436", 4, 69, 1, [the_end, ("d is true", "d is false"), "column", "row", "hidden"]),
    ("maybe_init_join_1293", 4, 36, 1, [scope, ("x is true", "x is false"), "no-lane", "lane", "row"]),
    ("maybe_moved_returned_1037", 8, 52, 0, [the_end, ("x is false", "x is true"), "row", "column"]),
    (attempt, 6, 44, 0, [scope, "role", "hidden"]),
    (attempt, 6, 44, 1, [("without initializing", "after initializing"), ("takes the early exit", "succeeds"),
                         "column", "row"]),
    (attempt, 6, 46, 0, [scope, ("L19", "L20"), "lane", "column"]),
    (attempt, 14, 61, 0, [scope, ("two ? operations succeed", "one ? operation succeeds"), "row", "hidden"]),
    (attempt, 14, 61, 1, [("L78", "L79"), "column", "row"]),
])
