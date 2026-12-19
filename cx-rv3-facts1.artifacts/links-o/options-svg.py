"""Edit either leg in the actual SVG. Each side is a premise for the group."""
from svg_replays import run

p = "edition2024/"
block = p + "chain_block_moves_ref_1262"
two = p + "let_chain_use_before_end_1424"
run([
    (block, 4, 7, 0, [("ends for None", "ends for Some"), "hidden", "lane", "row", "role", "column"]),
    (block, 4, 20, 1, [("created for r", "created for x"), ("take", "other"), "hidden", "row", "lane"]),
    (p + "progen_1906_2711_01_event_on_dead_column", 3, 11, 1,
     [("flag is true and", "flag is false and"), "lane", "hidden", "column"]),
    (p + "normal_fork_ends_1884", 8, 18, 0, [("of *s", "of s"), "role", "lane", "column"]),
    (two, 3, 41, 0, [("continues for Some", "continues for None"), "row", "role", "hidden"]),
    (two, 3, 42, 1, [("When Rust matches Some", "When Rust matches None"), "lane", "hidden", "column"]),
    (two, 3, 48, 2, [("ends here.", "starts here.", " ends.", " starts."), "row"]),
    (p + "chain_last_use_borrow_end_1279", 8, 28, 1, [("go is false", "go is true"), "hidden", "lane"]),
    (p + "whole_value_moved_by_chain_953", 4, 161, 0, [
        ("created for r ", "created for z "), ("When Rust matches Some", "When Rust matches None"), "row", "lane", "role", "column", "hidden"]),
    (p + "rv3_1935_11", 3, 21, 0, [("When Rust matches Some", "When Rust matches None"), ("len", "other"), "row", "hidden", "lane"]),
])
