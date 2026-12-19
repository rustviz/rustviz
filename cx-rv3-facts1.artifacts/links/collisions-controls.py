"""Re-run the combined reader so a second proof cannot hide a wrong field."""
from observe_case import Trial, only, replace, summary


def ledger(b):
    b.prove()


array = "combos/generic_array_slice_pat_copy_vs_move"
for n in (3, 4, 5, 6, 7, 8, 9, 14):
    t = Trial(ledger, array, 10, n)
    for i in range(3):
        # Also check the two positions not named by the edited sentence.
        t.wording(f"element {i}", f"element {(i+1)%3}", i)
    t.wording("element 1", "element 3")
    t.change(8, "ordinal", 2)
    t.change(4, "callee", "other::from")
    t.detach(0)

for n in (2, 3, 4, 5, 8):
    t = Trial(ledger, "struct_literal_moves_1143", 24, n)
    t.wording("v5[0].name", "v5[0].other", 2)
    t.wording("v5[0].name", "v5[1].name", 2)
    t.wording("field name", "field other", 0)
    t.change(8, "ordinal", 1)
    t.detach(2)

for f, o, n, label, other in (
        ("vec_element_evaluation_1682", 3, 2, "values[0]", "values[1]"),
        ("shapes/v13_s39_big150", 21, 67, "events[0]", "events[2]"),
        ("shapes/v13_s39_big150", 21, 69, "events[2]", "events[0]")):
    t = Trial(ledger, f, o, n)
    t.wording(label, other)
    k = only(i for i, m in enumerate(t.d.marks) if m.role == "dot" and label in m.words[0]
             and "now owns the Vec that vec! creates." in m.words[0])
    m = t.d.marks[k]
    t.reject([(t.d.marks, k, replace(m, role="arrow"))], "receiver role")
    t.reject([(t.d.marks, k, replace(m, hit=None))], "receiver hidden")
    t.reject([(t.d.marks, k, replace(m, line=m.line-1))], "receiver row")
    t.reject([(t.d.marks, k, replace(m, lane="9999.1"))], "receiver lane")
    t.reject([(t.d.marks, k, replace(m, column="other"))], "receiver column")
    t.reject([(t.d.tokens, m.handle, set())], "receiver token")
    for h in ("initializer", "member_expr"):
        t.reject([(t.d.hir, h, [])], "missing " + h)
        t.reject([(t.d.hir, h, t.d.hir[h] * 2)], "duplicate " + h)
summary()
