"""Failure is attached to this switch, including the two None exits on one row."""
from observe_case import Trial, only, replace, summary
from rv3_boundaries import edges
from rv3_inventory import loc
from rv3_link_branch_ends import decision
from rv3_link_use_edges import use_edges


def check(name, owner, n):
    t = Trial(use_edges, name, owner, n)
    b = t.b
    i = t.claim[0][0]
    e = b.events[i]
    l = e["place"]["local"]
    z = e["successor"]
    k = e["at"][0]
    other = list(only(pt for pt in edges(b, e["at"]) if pt != tuple(z)))
    target = t.claim[1][0][0]
    m = b.by_target[target].m
    t.detach(0)
    for key, val in (("endpoints", (None, None)), ("role", "line"),
                     ("end", m.line - 1), ("symbols", ("other", ""))):
        t.reject([(b.d.marks, target, replace(m, **{key: val}))], key)
    if m.lane:
        t.reject([(b.d.marks, target, replace(m, lane=""))], "erased lane")
        t.reject([(b.d.marks, target, replace(m, lane=m.lane[:-1] + "0"))], "sibling")
    t.reject([(b.d.tokens, m.handle, set())], "tokens")
    t.reject([(vars(b.d), "strokes", [])], "stroke")
    t.reject([(b.d.hir, "leg", [])], "HIR arm")
    t.reject([(b.v[l], "ref", False)], "reference type")
    t.reject([(b.site(i), "callsite", [8, 9])], "callsite")
    t.reject([(b.blocks[k], "targets", [other])], "edge removed")
    t.reject([(b.blocks[k], "switch", [])], "switch")
    t.reject([(b.blocks[k], "tested", None)], "tested place")
    t.reject([(b.blocks[z[0]], "real", False)], "unreachable")
    for j in t.claim[0]:
        t.change(j, "successor", other)
        t.change(j, "imaginary", True)
        t.change(j, "place", dict(local=0, projection=[]))
    test = decision(b, k, z[0])
    if test:
        case, (r, j) = test
        t.change(r, "type", "u8")
        t.change(r, "move_out", [])
        if case[0] == "variant":
            t.change(j, "input", dict(local=0, projection=[]))
            t.change(j, "variants", list(reversed(b.events[j]["variants"])))
    if len(t.claim[0]) == 2:
        t.wording("no further direct use", "another direct use", 0)
        t.reject([(b.d.hir, "parameter", [])], "HIR parameter")
        t.reject([(b.v[l], "arg", False)], "argument")
        arg = only(b.peers([0, 0], "Parameter", e["place"]))
        t.change(arg, "place", dict(local=0, projection=[]))
    else:
        t.wording("no more direct uses", "more direct uses", 0)
        t.wording("current reference", "incoming reference", 0)
        t.reject([(b.d.hir, "test", [])], "HIR let")
        t.change(only(b.defs[l]), "type", "u8")
    if t.claim[2].startswith("entry"):
        t.reject([(b.sites[loc(z)], "span", [1, 2])], "successor span")
    return t


a = "edition2024/chain_last_use_borrow_end_1279"
b = "edition2024/chain_block_moves_ref_1262"
check(b, 4, 8).wording("matches None", "matches Some", 0)
first = check(a, 7, 9)
first.wording("Rust matches None", "matching Some then None", 0)
second = check(a, 7, 16)
second.wording("matching Some then None", "Rust matches None", 0)
second.reject([(second.d.hir, "test", [h for h in second.d.hir["test"]
                                     if h[4] != second.b.owner or h[6:8] == tuple(second.b.site(16)["span"])])],
              "missing earlier test")
check(a, 8, 19).wording("go is false", "go is true", 0)
x = check("edition2024/let_chain_use_before_end_1424", 4, 57)
x.reject([(x.d.hir, "failure", [])], "prior let-else")
check("edition2024/chain_multiline_split_1291", 11, 8)
check("edition2024/two_ends_one_line_still_borrowed_1440", 5, 99)
check("field_borrow_through_ref_1073", 10, 19).wording("matches None", "matches Some", 0)
check("issue_1909_block_binding", 3, 13)
check("combos/refcell_option_box_take_avoids_double_borrow", 4, 36).wording("is false", "is true", 0)
check("rv3_issues/1609_else_if_bool_no_else", 3, 13).wording("a is false", "a is true", 0)
check("match_mut_ref_param_reborrow", 3, 4).wording("None arm", "Some arm", 0)
check("match_ref_param_reborrow", 3, 4)
check("return_tail_tied_params", 5, 4).wording("other than 0", "other than 1", 0)
check("rv3_issues/1739_repoint_both_nested_arms_mut", 3, 9)
summary()
