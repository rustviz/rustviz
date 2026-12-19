"""Check real field targets, both styles and both effects of replacement."""
from svg_replays import run

run([
    ("assign_unmodelled_place", 7, 4, 0, [("self.name", "self.id"), ("drops the old", "keeps the old",
                                          "dropped.", "kept."), "column", "lane", "row", "hidden", "role"]),
    ("combos/destr_assign_updates_disjoint_fields_through_mut_ref", 11, 53, 0,
     [("p.a", "p.b"), ("writes a new", "reads a new", "is written", "is read"), "hidden", "row"]),
    ("combos/destr_assign_into_moved_struct_fields", 6, 17, 0,
     [("no destructor", "a destructor", "No destructor", "A destructor"), "column", "row", "hidden"]),
    ("box_contents_write_after_move_928", 3, 6, 0, [("*e", "e"), "hidden"]),
    ("box_list_while_let_2018", 6, 62, 0, [("On each pass, ", "On this path, "), ("an Option", "a String"),
                                        "hidden", "role"]),
])
