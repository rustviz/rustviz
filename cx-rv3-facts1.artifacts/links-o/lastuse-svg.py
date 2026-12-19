"""Real SVG edits for the last direct use of a reference variable (PYTHONPATH=$A:$A/links:$O/links-o)."""
from svg_replays import run

run([
    ("mem_swap_ref_vars_1230", 4, 32, (0, [58]), [("direct use of r1.", "direct use of r2.")], 81),
    ("mem_swap_ref_vars_1230", 4, 32, 0, ["hidden", "row", "role", "lane"], 81),
    ("alias_d_via", 8, 32, 0, [("ast direct use of x", "ast direct read of x"), "hidden", "row"]),
    ("known_bugs/1732_stored_loan_kinds", 20, 16, (0, [331]), [("direct use of p.", "direct use of q.")], 368),
    ("known_bugs/1732_stored_loan_kinds", 20, 16, 0, ["hidden", "row", "role"], 368),
])
