"""Edit the receiver dot and any supporting destination separately."""
from svg_replays import run

action = ("borrows", "copies", "borrow of", "copy of")
address = ("v[0]", "v[2]")
reference = ("reference", "value")
guard = ("words.len()) is false", "words.len()) is true")
projected = "known_bugs/projected_receiver_loans_1898"
borrowed = "edition2024/progen_1906_2711_09_borrow_kind_mismatch"
branch = "known_bugs/1686_let_else_unused_ref"
cases = [
    ("fn_ret_ref_mut", 3, 1, 0, [address, action, "hidden", "row", "role"]),
    ("index_reborrow_through_ref", 4, 36, 0, [("rv[0]", "rv[1]"), ("*rv", "rv"), "column", "lane"]),
    ("known_bugs/1123_self_reslice", 3, 19, 0, [("[1..]", "[..1]"), action, "hidden", "row"]),
    ("fubatch1_loop_exit_lines", 4, 22, 0, [guard, ("words[i]", "words[j]"), "role", "lane"]),
    ("fubatch1_loop_exit_lines", 4, 43, 0, [guard, ("*words", "words"), "column", "row"]),
    ("return_elem_reborrow", 7, 15, 0, [("w[n]", "w[0]"), action, "role", "lane"]),
    ("combos/labeled_loop_borrow_released_on_break_outer", 3, 37, 0,
     [("On each pass", "On the final pass"), ("v[i]", "v[j]"), "hidden", "row"]),
    (projected, 3, 28, 0, [address, action, "column", "hidden"]),
    (projected, 6, 108, 0, [("out[0]", "out[1]"), action, "row", "lane"]),
    ("p4_iterator_storage", 28, 59, 0, [("wrapped.0", "wrapped.1"), action, "role", "hidden"]),
    (borrowed, 3, 1, 0, [address, ("to supply m.", "to supply n."), "column", "role"]),
    (borrowed, 3, 1, 1, [reference, "row", "lane", "hidden"]),
    ("edition2024/rv3_1969_00030", 15, 29, 0, [("s[..]", "s[0]"), ("immutably", "mutably", "Immutable", "Mutable"), "row"]),
    (branch, 3, 41, 0, [("When Rust matches None", "When Rust matches Some"), address, "lane", "hidden"]),
    (branch, 3, 41, 1, [("When Rust matches None", "When Rust matches Some"), reference, "column", "role"]),
    ("write_through_mut_ref_to_ref_897", 8, 20, 0, [("v[1]", "v[0]"), ("*v", "v"), "row"]),
    ("write_through_mut_ref_to_ref_897", 8, 20, 1, [reference, "column", "hidden"]),
]

# Select the actual call for word edits, and independently re-dispatch
# after changing the dot and the overlaid call at their shared position.
glyphs = [31, 86, 19, 151, 150, 151, 123, 163, 168, 148, 86, None, 106, 42, None, 173, None]
trials = []
for case, glyph in zip(cases, glyphs, strict=True):
    name, owner, event, cite, edits = case
    if glyph is None:
        trials.append(case)
        continue
    change = [edit for edit in edits if not isinstance(edit, str)]
    move = [edit for edit in edits if isinstance(edit, str)]
    trials.append((name, owner, event, (cite, [glyph]), change + ["source", "column"], glyph))
    trials.append((name, owner, event, cite, move))
run(trials)
