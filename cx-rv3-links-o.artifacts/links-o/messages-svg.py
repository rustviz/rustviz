"""Change the actual message receipts and return clauses, then replay the viewer."""
from svg_replays import run

run([
    ("borrow_ends_from_facts_review", 5, 1, 0, [("panic!", "print!"), "column", "hidden", "lane"]),
    ("diverging_field_holder_1884", 15, 8, 0, [("guard.0", "guard.1"), "row", "role"]),
    ("let_copy_assigned_after_return_930", 4, 5, 0, [
        ("true", "false"), ("reborrow", "move"), "lane", "role", "hidden"]),
    ("let_else_exit_drops_906", 7, 5, 0, [("Err", "Ok"), ("msg", "q"), "column", "hidden"]),
    ("unwind_paths_1884", 7, 26, 0, [("reference", "copy"), "lane", "role", "row"]),
    ("exit_panic_drops", 4, 14, 0, [("0 arm", "1 arm"), ("panic!", "print!"), "lane", "row", "hidden"]),
    ("combos/diverging_arm_using_borrow_allows_mutation_after_if", 3, 22, 0, [
        ("true", "false"), ("immutably", "mutably"), "lane", "column"]),
    ("derive_debug", 7, 7, 0, [("self.width", "self.height"), ("write!", "writeln!"), "column", "row"]),
    ("macro_write_assert_eq", 5, 11, (0, [127]), [("immutably", "mutably")], 127),
    ("macro_write_assert_eq", 5, 11, 1, [("ends", "starts"), "lane", "role", "column"]),
    ("fmt_macro_args_824", 4, 349, 1, [("ends", "starts"), ("r1", "r2"), "lane", "row", "hidden"]),
    ("fmt_macro_args_824", 4, 364, (0, [148]), [("writeln!", "write!")], 148),
    ("fmt_macro_args_824", 4, 364, 1, ["lane", "column", "role"]),
    ("hide_items_814", 11, 48, 1, [("ends", "starts"), "row", "column", "hidden"]),
])
