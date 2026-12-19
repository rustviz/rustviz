"""Damage the guard arrow and the separate write on the lender."""
from svg_replays import run

a = "refcell_deref_assign_move"
b = "shapes/v13_s13_rc_refcell_two_owners"
c = "combos/ed2024_let_chain_drops_refcell_before_else"
d = "combos/refcell_const_never_static_promoted"
e = "combos/refcell_option_box_take_avoids_double_borrow"
f = "combos/rc_refcell_list_pop_via_mem_replace"
end = ("after the write", "before the write")
run([
    (a, 4, 8, 0, [("RefMut", "Ref"), end, "row", "destination"]),
    (a, 4, 12, 0, [("mutably", "immutably"), "hidden", "lane"]),
    (a, 4, 14, 1, [("moved from v", "moved from u"), "column", "role"]),
    (a, 4, 13, 1, [("*cell.borrow_mut()", "*other.borrow_mut()"), "row", "hidden"]),
    (b, 5, 18, 0, [("temporary", "named"), "hidden", "lane"]),
    (b, 5, 21, 0, [end, "row", "role"]),
    (b, 5, 22, 1, [("via *c", "via *d"), "row", "role"]),
    (b, 5, 23, 1, ["lane", "column"]),
    (b, 5, 30, 1, [("via *c", "via c"), "hidden"]),
    (b, 5, 31, 0, [("mutably", "immutably"), "destination"]),
    (c, 4, 144, 1, [("new Some", "new None"), "column", "role"]),
    (c, 4, 145, 0, [end, "lane"]),
    (d, 5, 31, 1, [("via *r", "via *s"), "row"]),
    (d, 5, 32, 0, [end, "role"]),
    (e, 4, 55, 0, [("true", "false"), "destination"]),
    (e, 4, 59, 1, [("true", "false"), "column"]),
    (f, 13, 117, 0, [("Cons", "Other"), "role", "hidden"]),
    (f, 13, 121, 1, [("moved from tail", "moved from other"), "row", "role"]),
])
