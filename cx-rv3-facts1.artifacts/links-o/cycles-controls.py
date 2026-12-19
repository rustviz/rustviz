"""The same words in a neighboring loop or on the opposite outcome do not suffice."""
import sys

from observe_case import Body, Trial, base, only, pointer_targets, rb, replace, summary
from rv3_link_o_cycles import item, run, select
from rv3_paths import loop_result


def check(path, owner, n, expect, text):
    x = Trial(run, path, owner, n, expect=expect)
    b = x.b
    i = x.claim[0][0]
    e = b.events[i]
    l = e["place"]["local"]
    info = select(b, i)
    case, loop, repeat, rest, via = info
    _, tag, k, to, disc = case
    target = x.claim[1][0][0]
    t = b.by_target[target]
    m = t.m
    x.detach(0)
    x.wording(text, "other", 0)
    x.wording("On each pass" if repeat else "After the loop ends on " + tag, "On another edge", 0)
    for key, v in (("role", "call"), ("end", m.end + 1), ("endpoints", m.endpoints[::-1]),
                   ("words", [s + " " + s for s in m.words])):
        x.reject([(x.d.marks, target, replace(m, **{key: v}))], key)
    if m.lane:
        x.reject([(x.d.marks, target, replace(m, lane=""))], "lost branch")
    x.reject([(x.d.hir, "definition", [])], "missing HIR")
    x.reject([(x.d.hir, "cycle", [])], "no loop")
    x.reject([(b.site(disc), "span", [0, 1])], "other discriminant span")
    x.reject([(b.blocks[k], "checked_targets", [])], "wrong checked edge")
    x.reject([(b.blocks[k], "switch", [])], "other routing")
    x.change(via[0], "op", "Use")
    x.change(disc, "op", "Use")
    x.change(disc, "input", dict(local=0, projection=[]))
    x.change(disc, "variants", [])
    if loop_result(b, case) is None:
        x.reject([(x.d.hir, "while_pattern", [])], "missing pattern")
        x.reject([(x.d.hir, "test", [])], "not the HIR test")
        slot = b.events[disc]["input"]["local"]
        if b.scratch(slot):
            j = only(b.defs[slot])
            x.change(j, "successor", [0, 0])
        else:
            x.reject([(x.d.hir, "use", [])], "not the tested local")
    else:
        result = loop_result(b, case)
        j = b.events[result]["at"][0]
        x.reject([(b.blocks[j], "lang", None)], "not next")
        x.change(result, "successor", [0, 0])
    for c in rest:
        x.reject([(b.blocks[c[2]], "checked", False)], "unchecked inner condition")
    if data := item(b, i, info, t):
        _, (a, j), _ = data
        x.reject([(x.d.tokens, m.handle, set())], "unbound repeated column")
        x.reject([(b.v[l]["pattern"], "span", [0, 1])], "wrong loop binding")
        x.change(a, "place", dict(local=0, projection=[]))
        x.change(j, "place", b.events[disc]["input"])
    if e["k"] == "ScopeEnd":
        x.reject([(b.site(i), "ends_slot", -1)], "wrong storage")
    elif e["k"] == "DropSite":
        x.change(i, "tracked", False)
        x.change(i, "drop_live", False)
        if len(x.claim[0]) > 1:
            op = only(o for o in x.raw["runtime"] if not o["cleanup"] and o["at"] == e["at"])
            x.reject([(op, "glue", False)], "no drop")
        else:
            x.change(i, "glue_paths", [])
    elif e["k"] == "Borrow":
        x.change(i, "store", e["place"])
        x.change(i, "region", 99999)
        if e["fields"]:
            x.change(i, "fields", ["other"])
            x.reject([(x.d.hir, "field", [])], "field")
            x.reject([(x.d.hir, "address", [])], "no address")
            x.change(i, "kind", "Shared")
    elif e["k"] == "ReferenceLastUse":
        x.change(i, "also_defines", True)
    else:
        x.change(i, "imaginary", True)
        x.change(i, "successor", [0, 0])
    return x


after = " after loop exit"
each = " on a loop pass"
row = "edition2024/while_cond_move_968"
pair = "for_tuple_pattern_borrow"
tree = "vfix2_tree_insert_cursor"
check("shadow_matrix_patterns", 5, 90, "formatter borrows" + after, "println!")
check("copy_arrow_partial_result", 7, 63, "call borrows" + after, "len")
check("copy_arrow_partial_result", 7, 67, "loan end" + after, "len")
check("box_list_while_let_2018", 6, 72, "nothing left to drop" + after, "Nothing")
check("cons_list_while_let_2018", 13, 74, "scope ends" + after, "Nil")
check(row, 5, 118, "whole value dropped" + after, "dropped")
check(pair, 3, 59, "item formatter borrow" + each, "println!")
check(pair, 3, 64, "final direct item use" + each, "last direct")
check(pair, 3, 130, "item scope ends" + each, "scope")
check("same_name_bindings_1400", 6, 51, "item scope ends" + each, "scope")
check(tree, 7, 19, "mutable item field borrow" + each, "node.left").wording("node.val", "node.other", 0)
check(tree, 7, 29, "mutable item field borrow" + each, "node.right")
check("cursor_as_deref_mut_2023", 6, 26, "mutable item field borrow" + each, "n.next")

# The storage end on the Break edge of ? cannot cite the success receipt.
folder = base / sys.argv[1]
d = rb.Drawing(folder, folder / "vfix1_closure_question_owned.rs.z")
b = Body(d, d.bodies[4], list(pointer_targets(d)))
run(b)
assert not b.reasons[73]
summary()
