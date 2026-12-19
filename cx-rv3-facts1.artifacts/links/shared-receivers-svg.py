"""Both triggers must say which receiver the method borrows."""
from svg_replays import run

f = "same_name_bindings_1400"
cases = []
for o, i in [(3, 32), (3, 62), (5, 47), (5, 78), (5, 129), (6, 42), (6, 79)]:
    cases.append((f, o, i, 0, [("*e", "e"), "hidden", "column"]))
    cases.append((f, o, i, 1, [("push", "pop"), "source", "lane"]))
cases.extend([
    (f, 3, 3, 1, [("Some arm", "None arm"), "row"]),
    (f, 6, 4, 0, [("None then Some", "Some then None"), "role"]),
])
for file, i, var in [("combos/closure_return_val_drops_closure_locals_only", 25, "buf"),
                     ("shapes/v13_s45_closure_returns_local", 4, "v"),
                     ("vfix1_closure_break_in_loop", 59, "out"),
                     ("vfix1_closure_question_owned", 57, "out")]:
    cases.append((file, 4, i, 0, [("requires mut on " + var, "requires mut on other"), "source", "row"]))
    cases.append((file, 4, i, 1, [("push", "pop"), "column", "hidden"]))
run(cases)
