"""A source offer needs both its input slot and the original loss of use."""
from dataclasses import replace

from observe_case import Trial, summary
from rv3_members import members
from rv3_products import products


def trial(name, owner, n, stage, read, slot, writer, word, wrong, *, call=None, cite=0):
    x = Trial(members if call is None else products, name, owner, n)
    b = x.b
    x.wording(word, wrong, cite)
    x.wording("value moved from", "value copied from", cite)
    x.detach(cite)
    nr = x.claim[1][cite][0]
    dot = x.d.marks[nr]
    x.reject([(x.d.marks, nr, replace(dot, role="fn"))], "role")
    x.reject([(x.d.hir, "use", [])], "unresolved source")
    x.change(stage, "op", "Cast")
    x.change(stage, "type", "bool")
    x.change(read, "copy_type", True)
    x.change(read, "move_out", [])
    x.change(read, "type", "bool")
    x.change(slot, "ordinal", 34)
    x.change(slot, "move_out", [])
    x.change(slot, "copy_type", True)
    x.change(writer, "type", "bool")
    x.reject([(b.site(stage), "span", [1, 2])], "unrelated input")
    x.reject([(b.site(writer), "macros", ["expansion"])], "unrelated constructor")
    shape = b.events[writer]["aggregate"]
    x.change(writer, "aggregate", dict(shape, arity=20))
    if shape["kind"] in ("enum", "struct"):
        x.change(writer, "aggregate", dict(shape, fields=["changed"] * shape["arity"]))
    if b.applications.get(tuple(b.site(writer)["span"])):
        x.reject([(x.d.hir, "argument", [])], "no argument")
    else:
        x.reject([(x.d.hir, "member_expr", [])], "no field")
    if call is not None:
        x.change(call, "ordinal", 21)
        x.change(call, "move_out", [])
        x.change(call, "copy_type", True)
        block = b.blocks[b.events[call]["at"][0]]
        x.reject([(block, "call_source", "OverloadedOperator")], "not a normal call")
    else:
        x.detach(1)
    return x


f = "constructor_provenance_st2"
x = trial(f, 9, 10, 10, 11, 13, 12, "String in o", "String in other")
x.reject([(x.d.hir, "initializer", [])], "unverified aliased constructor")
x.change(12, "aggregate", dict(x.b.events[12]["aggregate"], variant=0))
x = trial(f, 9, 64, 62, 63, 65, 64, "nest.0", "nest.1")
x.wording("Option", "Result", 3)
x = trial("mut_ref_param_into_holder_1289", 5, 2, 2, 3, 7, 6, "Some payload", "None payload")
x.wording("moved", "copied", 2)
x = trial("rv3_value_origins", 17, 26, 26, 27, 29, 28, "p.right", "p.left")
x.wording("All fields", "Few fields", 2)
x = trial("rv3_value_origins", 17, 90, 90, 91, 95, 94, "first field", "second field", call=100)
x.wording("second field", "first field", 2)
x.change(96, "move_out", [])
x = trial("drop_exit_sites_1904", 8, 32, 32, 33, 36, 34, "second field", "first field", call=40, cite=2)
x.wording("guard", "other", 2)
f = "struct_literal_moves_1143"
x = trial(f, 20, 1, 1, 2, 4, 3, "field name", "field other", call=7)
x = trial(f, 21, 5, 5, 6, 8, 7, "push", "insert", call=13)
x = trial(f, 27, 4, 4, 5, 7, 6, "p8.name", "p8.other", call=10)
x = trial(f, 32, 1, 1, 2, 4, 3, "Some value", "None value", call=10)
x.change(7, "move_out", [])
x = trial("combos/option_box_let_else_pop_and_reinit", 10, 9, 9, 10, 12, 11, "field top", "field next", call=18)
x.change(15, "move_out", [])
x = trial("combos/expr_nested_match_partial_consume", 11, 38, 38, 39, 42, 40,
          "second field", "first field", call=46, cite=1)
x.wording("first field", "second field", 0)
x.wording("both tests match Pair", "both tests match Left")
summary()
