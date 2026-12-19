"""Require a destructor call for this Box and no other normal child."""
import sys

from observe_case import Body, Trial, base, pointer_targets, rb, replace, summary
from rv3_link_o_boxonly import allocation, contrary, run
from rv3_observe import only
from rv3_overwrites import same_place


def check(name, body, i, old=False):
    reason = "sole Box destructor before replacement" if old else "sole Box destructor after a payload move"
    x = Trial(run, name, body, i, expect=reason)
    b = x.b
    e = b.events[i]
    slot = e["place"]["local"]
    t = x.claim[1][0][0]
    m = x.d.marks[t]
    k = m.binding
    x.detach(0)
    x.reject([(x.d.marks, t, replace(m, role="call"))], "not dot")
    x.reject([(x.d.marks, t, replace(m, end=m.end + 1))], "row extent")
    x.reject([(x.d.hir, "definition", [h for h in x.d.hir["definition"] if h[:2] != (k.start, k.stop)])],
             "missing definition")
    x.wording("destructor", "constructor", 0)
    x.reject([(x.raw["vars"][slot], "ty", "Token")], "different type")
    x.reject([(x.raw["vars"][slot], "needs_drop", False)], "no glue")
    for key in ("glue", "tracked", "drop_live"):
        x.change(i, key, False)
    for key in ("glue_paths", "initialized", "absent"):
        x.change(i, key, [])
    x.change(i, "replace", not old)
    x.change(i, "normal", [e["normal"][0], 1])
    x.change(i, "absent", [e["place"]])
    graph = x.raw["runtime_graph"]
    block = only(r for r in graph if not r["cleanup"] and r["at"] == e["at"])
    box = block["box"]
    x.reject([(block, "op", "call")], "other call")
    x.reject([(block, "cleanup", True)], "cleanup")
    x.reject([(block, "targets", [block["bb"]])], "missing continuation")
    x.reject([(box, "borrow", [block["bb"] + 1, 0])], "other borrow")
    x.reject([(box, "method", "Token::drop")], "other destructor")
    x.reject([(box, "place", dict(local=0, projection=[]))], "other root")
    x.reject([(box, "receiver", slot)], "receiver is not fresh")
    extra = dict(block, bb=1 + max(r["bb"] for r in graph), box=None, op="drop", targets=[block["bb"]])
    x.reject([(x.raw, "runtime_graph", graph + [extra])], "additional child")
    if old:
        x.wording("old value", "new value", 0)
        j = same_place(b, i)
        x.change(j, "place", dict(local=0, projection=[]))
    return x


check("box_field_move_all", 6, 11)
x = check("known_bugs/1699_try_projected_place", 4, 35)
x.wording("allocation", "value", 0)
e = x.b.events[35]
x.change(35, "initialized", e["initialized"] + [dict(local=e["place"]["local"], projection=["deref"])])
check("box_zst_drop_1608", 8, 8, True)
x = check("box_rebox_branch_1220", 3, 12, True)
x.wording("c is true", "c is false", 0)
x = check("box_list_while_let_link_only_2018", 5, 23)
x.wording("On each pass, ", "On this path, ", 0)
x = check("box_contents_returned_1191", 4, 3)
x.reject([(x.d.hir, "leave", [])], "not a return")
x = check("rv3_issues/1699_try_box_deref_early_drop", 3, 26)
x.wording("takes the early exit", "succeeds", 0)
x.reject([(x.d.hir, "question", [])], "not a question")
x = check("rv3_issues/1699_try_box_deref_early_drop", 3, 23)
x.wording("succeeds", "takes the early exit", 0)

# The false edge of a literal true is still checked. Only the precise
# conditional reading qualifies. The sidereturns suite also rejects a
# runtime prediction through both the isolated and production readers.
folder = base / sys.argv[1]
d = rb.Drawing(folder, folder / "rv3_issues/1743_return_if_rebox.rs.z")
body = Body(d, d.bodies[3], list(pointer_targets(d)))
assert allocation(body, 32) == [] and contrary(body, 32)
body.prove()
assert not body.rows[32]["rule"] and len(body.reasons[32]) == 1
assert body.conclusions[body.reasons[32][0]][2] == "Box destructor on a checked Boolean leg"
# A partially restored pointee has both bits set. Do not certify the
# complete absence of its contents from the drop graph alone.
d = rb.Drawing(folder, folder / "box_payload_whole_move_898.rs.z")
body = Body(d, d.bodies[4], list(pointer_targets(d)))
for i in (351, 353, 358):
    e = body.events[i]
    inside = dict(local=e["place"]["local"], projection=["deref"])
    assert inside in e["initialized"] and inside in e["absent"]
    assert allocation(body, i) == []
body.prove()
assert all(not body.rows[i]["rule"] and not body.reasons[i] for i in (351, 353, 358))
summary()
