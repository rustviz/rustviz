"""A skip must match the move. Exactly one field can remain to be dropped."""
import sys

from observe_case import Body, Trial, base, only, pointer_targets, rb, replace, summary
from rv3_link_o_skipped import pair, run


def check(program, owner, i, n):
    x = Trial(run, program, owner, n, expect="sole sibling after moving a temporary field")
    b = x.b
    h, l, c, move, label, via = pair(b, i)
    site = b.events[i]
    old = b.events[move]
    kept = b.events[h]
    assert x.claim[0] == (i, h) and len(x.claim[1]) == 2
    for j, (pos, *_) in enumerate(x.claim[1]):
        m = x.d.marks[pos]
        x.detach(j)
        x.wording("field " + label if j == 0 else c.target() + "’s result", "other field", j)
        for attr, value in (("role", "call"), ("end", m.line + 1), ("endpoints", m.endpoints[::-1])):
            x.reject([(x.d.marks, pos, replace(m, **{attr: value}))], attr)
        if m.lane:
            x.reject([(x.d.marks, pos, replace(m, lane=""))], "missing lane")
            x.reject([(x.d.hir, "test", [])], "missing condition")
    x.wording("skip", "drop", 0)
    pos, left, _ = x.claim[1][0]
    head = b.by_target[pos].words[0][left[0]][0]
    if head:
        x.wording(head, "When an unknown path runs, ", 0)
    x.reject([(x.d.hir, "application", [])], "no call")
    x.reject([(x.d.hir, "application", x.d.hir["application"] * 2)], "ambiguous call")
    x.change(c.result, "callee", "other")
    x.change(c.result, "successor", [0, 0])
    x.change(c.result, "type", "Other")
    x.reject([(b.v[l], "product_fields", 3)], "size")
    x.reject([(b.v[l], "needs_drop", False)], "glue type")
    x.reject([(b.v[l], "user", True)], "named owner")
    for z in (i, move, c.result):
        x.reject([(b.site(z), "macros", ["m!"])], "origin")
    # Inspect the actual construction of the callee's returned object.
    body = only(a for a in x.d.bodies.values() if a["name"] == c.block["callee"])
    ret = only(e for e in body["events"] if e.get("aggregate") and e["place"]["local"] == 0)
    shape = ret["aggregate"]
    x.reject([(shape, "fields", shape["fields"][::-1])], "reordered struct")
    x.reject([(shape, "destructor", True)], "owns destructor")
    x.reject([(shape, "arity", 3)], "another product")
    x.reject([(ret, "type", "Other")], "other return type")
    for operand in [e for e in body["events"] if e["k"] == "Move" and e["at"] == ret["at"]]:
        x.reject([(operand, "ordinal", 1 - operand["ordinal"])], "duplicate operand")
        x.reject([(operand, "type", "Other")], "operand type")
        x.reject([(operand, "move_out", [])], "operand move")
    x.change(move, "place", kept["place"])
    x.change(move, "fields", kept["fields"])
    x.change(move, "copy_type", True)
    x.change(move, "move_out", [])
    x.change(move, "ordinal", 123)
    if old["op"] == "Aggregate":
        x.change(via[-1], "type", "Other")
    for prop in ("drop_live", "glue", "tracked", "normal", "initialized", "absent", "glue_paths", "arrivals"):
        x.change(i, prop, [] if isinstance(site[prop], list) else False)
    x.change(i, "replace", True)
    x.reject([(site["arrivals"][0], "whole", True)], "whole arrival")
    x.reject([(b.blocks[site["at"][0]], "real", False)], "imaginary")
    retained = only(r for r in b.raw["runtime"] if r["runtime"] == kept["runtime"])
    node = only(r for r in b.raw["runtime_graph"] if r["bb"] == kept["runtime"][0])
    for prop, value in (("fields", old["fields"]), ("place", old["place"]), ("type", "Other"),
                        ("guard", {"flag": 123}), ("glue", False)):
        x.reject([(retained, prop, value)], "retained " + prop)
    x.reject([(node, "op", "goto")], "lost destructor")
    x.reject([(node, "targets", [])], "missing successor")
    x.reject([(node, "at", [999, 999])], "other site")
    x.reject([(node, "cleanup", True)], "cleanup")


check("temporary_field_moved_out", 13, 3, 3)
check("temporary_field_moved_out", 13, 9, 151)
check("combos/rest_pat_on_temp_drops_skipped_before_stmt", 13, 7, 19)
check("combos/struct_update_from_temp_drops_overridden_field_at_semicolon", 13, 6, 6)
check("temporary_let_else_update_matched_field", 28, 31, 690)
check("temporary_let_else_update_matched_field", 28, 90, 90)
check("scrutinee_literal_temps_954", 11, 131, 315)
check("scrutinee_literal_temps_954", 11, 135, 135)
check("tuple_scrutinee_call_field_1350", 7, 84, 284)
check("tuple_scrutinee_field_bind_976", 7, 90, 90)

folder = base / sys.argv[1]
for name, owner, i in (("enum_payload_destructure_temp", 6, 27), ("block_break_local_1288", 7, 13),
                       ("tuple_scrutinee_drops", 10, 116), ("for_pattern_rest_drop_1434", 7, 91)):
    d = rb.Drawing(folder, folder / (name + ".rs.z"))
    b = Body(d, d.bodies[owner], list(pointer_targets(d)))
    run(b)
    assert not b.reasons[i]
summary()
