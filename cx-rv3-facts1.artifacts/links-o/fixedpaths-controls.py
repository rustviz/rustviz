"""An edge in borrow checking can have a fixed input. Check the edge and forbid predictions."""
from observe_case import Trial, summary
import rv3_link_o_bindings as storage
import rv3_link_o_bothpaths as both
import rv3_link_o_fallthrough as failure
import rv3_link_o_receipts as creation
from rv3_link_o_boxonly import contrary
from rv3_link_o_options import fixed_input
from static_cases import runtime_rejected


def check(name, owner, rows, reader, kind, condition, replacement, discr=None):
    for n in rows:
        x = Trial(reader.run, name, owner, n)
        b = x.b
        assert b.events[n]["k"] == kind and set(x.claim[0]) == set(rows)
        if not discr:
            assert contrary(b, n)
        else:
            j, proof = discr
            e = b.events[j]
            assert e["op"] == "Discriminant"
            if proof == "direct":
                assert fixed_input(b, j, e["input"])[0] == "Some"
            elif proof == "receiver":
                assert failure.fixed_receiver(b, j, e["input"])
            else:
                assert proof == "local" and failure.returns_some(b, j, e["input"])
            x.change(j, "input", dict(local=0, projection=[]))
        for pos in range(len(x.claim[1])):
            x.detach(pos)
            x.wording(condition, "On this path", pos)
            runtime_rejected(x, condition, replacement, pos)
        if kind == "LoanEnd":
            x.change(n, "imaginary", True)
            x.change(n, "successor", b.events[n]["at"])
            loan = b.events[n]["loan"]
            x.reject([(b.raw["loans"][loan], "place", dict(local=0, projection=[]))], "origin")
            if reader is both:
                cut = next(r for r in rows if b.blocks[b.events[r]["at"][0]].get("switch"))
                branch = b.blocks[b.events[cut]["at"][0]]
                x.reject([(branch, "checked_targets", [b.events[cut]["successor"]])], "missing checked leg")
                x.wording("both paths", "the Some path")
            else:
                x.wording("None", "Some")
                x.reject([(x.d.hir, "test", [])], "missing condition")
        elif kind == "Borrow":
            a = creation.creation(b, n)[0]
            x.change(a, "op", "Use")
            x.change(n, "store", dict(local=0, projection=[]))
            x.reject([(x.d.hir, "address", [])], "not an address")
            for pos in (0, 1):
                x.wording("tests true", "tests false", pos)
        else:
            x.reject([(x.d.hir, "definition", [])], "no binding")
            x.reject([(b.blocks[b.events[n]["at"][0]], "real", False)], "unreachable exit")
            x.wording("Some" if n == 49 else "None", "None" if n == 49 else "Some")


check("closure_in_one_line_arm_1420", 7, [18, 22], both, "LoanEnd", "on both paths",
      "because the None arm runs", (16, "receiver"))
check("rv3_1935_33", 5, [20, 25], both, "LoanEnd", "on both paths",
      "because the None arm runs", (18, "direct"))
check("else_if_let_same_name_else_let", 3, [49], storage, "ScopeEnd", "In the Some arm",
      "The Some arm runs")
check("else_if_let_same_name_else_let", 3, [142], storage, "ScopeEnd", "When both tests match None",
      "Both tests match None")
check("nested_arm_lender_end_1418", 4, [34], failure, "LoanEnd", "When c is false and matching None",
      "This path runs because c is false and the test yields None")
check("rv3_v2_reference_contents", 14, [68], failure, "LoanEnd", "When Rust matches None",
      "The None arm runs", (66, "local"))
for name, owners in (("vfix7_unreachable_in_dead_region", (6, 7)), ("vfix8_one_line_dead_row", (4, 5))):
    for owner in owners:
        check(name, owner, [3], creation, "Borrow", "When the Boolean constant tests true",
              "The Boolean constant is true")
summary()
