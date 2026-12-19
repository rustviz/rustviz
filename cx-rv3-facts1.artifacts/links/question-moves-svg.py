"""Vary the exact ?, drop condition, field, reference and caller."""
from svg_replays import run

f = "try_reassign_1151"
exit_case = "exit_maybe_moved_1194"
arg = "call_arg_before_try_1195"
run([
    (f, 7, 1, 0, [("bar", "maybe"), "column", "source"]),
    (f, 7, 7, 3, [("success value", "error value"), "hidden"]),
    (f, 7, 12, 1, [("result is Err", "result is Ok"), "destination"]),
    (f, 7, 21, 2, [("to s.", "to x."), "source", "row"]),
    (f, 9, 4, 2, [("p.f", "p.g"), "destination"]),
    (f, 9, 24, 3, [("p.f", "p.g"), "column"]),
    (f, 9, 10, 0, [("maybe", "other"), "hidden"]),
    (f, 10, 10, 0, [("maybe", "bar"), "column"]),
    (f, 10, 21, 1, [("option is None", "option is Some"), "source"]),
    (f, 11, 14, 2, [("*w", "*u"), "role"]),
    (f, 11, 30, 3, [("*w", "w"), "lane"]),
    (f, 11, 31, 4, [("old location", "other location", "Old location", "Other location"), "column"]),
    (f, 12, 16, 2, [("succeeds", "fails"), "hidden"]),
    (f, 12, 20, 1, [("returns an error", "returns a value", "returns Err", "returns Ok"), "destination"]),
    (f, 13, 24, 3, [("pair.1", "pair.0"), "source", "column"]),
    (f, 13, 10, 2, [("pair.1", "pair.0"), "lane"]),
    (exit_case, 5, 32, 3, [("only if it still holds a value", "unconditionally", "if initialized", "always"),
                           "column", "hidden"]),
    (exit_case, 10, 23, 0, [("1 arm", "0 arm"), "role"]),
    (exit_case, 10, 28, 1, [("n == 1", "n == 2"), "source"]),
    (exit_case, 10, 24, 3, [("succeeds", "fails"), "hidden"]),
    (arg, 10, 4, 0, [("bar", "other"), "source", "lane"]),
    (arg, 10, 52, 1, [("next fails", "next succeeds"), "hidden"]),
    (arg, 10, 69, 1, [("two ?", "three ?"), "row", "column"]),
])
