"""An end sentence on a reused handle must identify the right lexical slot."""
from svg_replays import run

run([
    ("shared_column_scope_end", 3, 46, 0, [("scope", "loop"), "hidden", "column", "lane", "row", "role"]),
    ("shared_column_let_new_binding", 6, 45, 0, [("scope", "loop"), "hidden", "row", "column"]),
    ("edition2024/shared_name_in_chain_969", 3, 29, 0,
     [("scope", "loop"), ("x goes", "a goes", "x leaves", "a leaves"), "hidden", "row", "lane"]),
    ("edition2024/shared_name_in_chain_969", 3, 30, 0, [("scope", "loop"), "role", "hidden"]),
    ("edition2024/box_write_in_condition_1391", 3, 201, 0, [("scope", "loop"), "row", "hidden"]),
    ("cond_holder_local_ref_1475", 3, 52, 0,
     [("Some arm", "None arm"), ("In the Some arm, ", "On this path, "), "column", "lane", "hidden"]),
    ("shapes/cr_n18_nested_enum", 3, 65, 0, [("then Ok", "then Err"), "row", "lane", "hidden"]),
])
