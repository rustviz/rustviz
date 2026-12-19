"""Separate the guard loan, its dereference and the underlying receiver exit."""
import sys

from observe_case import Body, Trial, base, only, pointer_targets, rb, replace, summary
from rv3_calls import call
from rv3_destruction import single_runtime
from rv3_link_o_guardloans import guard, root, run, short


def check(path, owner, g, n, reason, word):
    x = Trial(run, path, owner, n, expect=reason)
    b = x.b
    c, fn, kind, payload, via = guard(b, g)
    orig, a, u, _ = via
    e = b.events[g]
    l = e["place"]["local"]
    h = fn.endpoints[1]
    x.wording(word, "other", 0)
    for j, (target, *_) in enumerate(x.claim[1]):
        x.detach(j)
        m = b.by_target[target].m
        for key, value in (("role", "title"), ("end", m.end + 1), ("endpoints", m.endpoints[::-1]),
                           ("words", [s + " " + s for s in m.words])):
            x.reject([(x.d.marks, target, replace(m, **{key: value}))], key)
    x.reject([(b.v[l]["source"], "span", [0, 1])], "wrong guard expression")
    x.reject([(x.d.columns, h, "Other")], "wrong temporary handle")
    x.reject([(b.v[l], "needs_drop", False)], "no guard destructor")
    x.reject([(b.v[l], "ty", "Other")], "wrong guard type")
    x.reject([(c.block["arguments"][0], "span", [0, 1])], "wrong receiver span")
    x.change(g, "callee", "std::cell::RefCell::<T>::try_borrow")
    x.change(g, "type", "&Other")
    x.change(g, "arity", 0)
    x.change(orig, "kind", "Mut { kind: Default }")
    x.change(a, "auto_ref", False)
    x.change(u, "ordinal", 0)
    x.change(u, "copy_type", False)
    x.change(u, "move_out", [])
    if reason == destruction:
        i, rc = root(b, orig, payload)
        site = only(b.peers(b.events[n]["at"], "DropSite", e["place"]))
        retained = single_runtime(b, site)
        actual = only(r for r in b.raw["runtime"] if r["runtime"] == b.events[retained]["runtime"])
        x.reject([(actual, "glue", False)], "no runtime drop")
        x.reject([(actual, "place", b.events[i]["place"])], "other destructor")
        x.change(site, "normal", [0, 0])
        x.change(site, "replace", True)
        x.change(site, "initialized", [])
        x.reject([(x.d.hir, "use", [])], "receiver use")
        x.wording(kind, "Other", 1)
        if rc:
            x.change(rc[3], "callee", "other")
            x.change(rc[2], "ordinal", 0)
            x.change(rc[0], "store", e["place"])
        end = n
    else:
        i, end, until, steps = short(b, c, kind, payload)
        assert x.claim[0] == (i, end)
        j, move, d, *more = steps
        cv = call(b, d)
        x.wording("ends", "continues", 0)
        x.wording("returns a temporary", "returns a named", 0)
        x.change(i, "kind", "Shared" if kind == "RefMut" else "Mut { kind: Default }")
        x.change(i, "store", e["place"])
        x.change(j, "auto_ref", not b.events[j]["auto_ref"])
        x.change(move, "copy_type", not b.events[move]["copy_type"])
        x.change(move, "ordinal", 0)
        x.change(d, "callee", "other")
        x.change(d, "type", "&Other")
        x.reject([(cv.block["arguments"][0], "span", [0, 1])], "different operand")
        if until == "after the write":
            x.change(more[-2], "place", e["place"])
            x.change(more[-2], "type", "Other")
            if len(more) == 3:
                x.change(more[0], "normal", [0, 0])
                x.change(more[0], "replace", False)
        else:
            method = call(b, more[-1])
            x.change(method.args[1], "ordinal", 0)
            x.change(method.result, "successor", [0, 0])
            x.wording(method.function, "other", 0)
    q = b.events[i]
    x.change(end, "successor", [0, 0])
    x.change(end, "imaginary", True)
    x.change(i, "region", 99999)
    x.reject([(b.raw["loans"][q["loan"]], "kind", "Other")], "mismatched loan")
    cut = [b.events[end]["successor"], q["loan"]]
    x.reject([(b.raw, "region_exits", [r for r in b.raw["region_exits"] if r != cut])], "missing exit")
    return x


shared = "temporary Ref loan through method return"
mutable = "temporary RefMut loan through method return"
write = "temporary RefMut loan through write"
destruction = "receiver loan through guard destruction"
both = "combos/bool_short_circuit_holds_refcell_temp_to_stmt_end"
deref = "refcell_deref_assign_move"
check("cell_through_ref_1149", 6, 20, 22, mutable, "mutably")
check(both, 4, 8, 23, shared, "immutably")
check(both, 4, 43, 55, mutable, "RefMut").wording("true", "false", 0)
check("combos/guard_borrows_refcell_temporary", 4, 22, 27, shared, "Some")
check("combos/closure_in_ed2024_if_let_else_after_refcell_temp_drop", 5, 9, 20, mutable, "push")
check(deref, 4, 8, 20, write, "after the write")
check("shapes/v13_s13_rc_refcell_two_owners", 5, 18, 20, write, "RefMut")
check("combos/rc_refcell_list_pop_via_mem_replace", 13, 117, 128, write, "Cons")
check("approx_runtime_borrow_685", 10, 25, 37, destruction, "ends")
check("bkfix3_review", 10, 129, 141, destruction, "shared")
check(deref, 4, 8, 27, destruction, "RefMut")
check("combos/let_wild_drops_refmut_immediately_unlike_named", 4, 6, 10, destruction, "cell")

# The existing paired rule on the adjacent line remains the only reader.
folder = base / sys.argv[1]
for path, ns in (("approx_runtime_borrow_685", [19, 21]), ("bkfix3_review", [159, 174, 176])):
    d = rb.Drawing(folder, folder / (path + ".rs.z"))
    b = Body(d, d.bodies[10], list(pointer_targets(d)))
    run(b)
    assert all(not b.reasons[n] for n in ns)
summary()
