"""The callee loses its own value on this return, even for an unknown T."""
from dataclasses import replace

from observe_case import Trial, summary
from rv3_link_whole_returns import whole_returns


def check(f, o, n):
    x = Trial(whole_returns, f, o, n)
    b = x.b
    (read, i), refs, _ = x.claim
    assert read == n
    for pos, (k, *_) in enumerate(refs):
        x.detach(pos)
        m = x.d.marks[k]
        for attr, val in (("end", 9999), ("role", "fn")):
            x.reject([(x.d.marks, k, replace(m, **{attr: val}))], attr)
        if m.lane:
            x.reject([(x.d.marks, k, replace(m, lane=""))], "lost lane")
    x.wording("return value", "other argument", 0)
    x.wording("moved", "copied", 1)
    k = refs[0][0]
    m = x.d.marks[k]
    for symbols in ((m.symbols[0], "consumer"), (m.symbols[0] + "@other", "caller")):
        x.reject([(x.d.marks, k, replace(m, symbols=symbols))], "wrong endpoint")
    for table in ("definition", "use", "editable"):
        x.reject([(x.d.hir, table, [])], "no " + table)
    source = b.events[n]["place"]
    var = b.v[source["local"]]
    x.reject([(var, "names", [])], "no debug place")
    x.reject([(var, "needs_drop", not var["needs_drop"])], "source representation")
    x.reject([(b.v[0], "ty", "bool")], "output slot type")
    x.reject([(b.v[0], "copy_type", True)], "Copy result type")
    x.change(i, "place", source)
    x.change(i, "type", "bool")
    x.change(i, "successor", [0, 0])
    x.change(n, "ordinal", 1)
    x.change(n, "copy_type", True)
    x.change(n, "move_out", [])
    x.change(n, "place", dict(source, projection=["deref"]))
    x.reject([(x.d.tokens, m.endpoints[0], x.d.tokens[m.endpoints[0]] - {tuple(b.site(n)["span"])})],
             "missing use token")
    if b.raw["kind"] == "Closure":
        x.reject([(x.d.hir, "closure", [])], "missing closure")
        if "until reassigned" in x.d.marks[refs[1][0]].words[1]:
            x.wording("until", "even after", 1)
            x.reject([(x.d.hir, "editable", [(*v[:4], 0) for v in x.d.hir["editable"]])],
                     "immutable closure binding")
    return x


combo = "combos/"
check("closure_kept_by_callee", 3, 2)
check("closure_arg_ref_captures", 7, 2)
check("known_bugs/1128_mut_ref_through_generic", 3, 2)
check(combo + "cond_init_generic_param_used_twice_only_if_copy", 5, 27)
check(combo + "generic_array_slice_pat_copy_vs_move", 7, 4)
tree = combo + "generic_tree_eval_unwind_drop_diff"
check(tree, 12, 7).wording("One arm", "Two arm", 1)
check(tree, 12, 20).wording("boom is false", "boom is true", 0)
loop = combo + "return_value_moves_generic_t_vs_copies_t_copy"
check(loop, 3, 27).wording("loop runs out of items", "loop exits early", 0)
check(loop, 3, 30).wording("items is true", "items is false", 1)
closure = combo + "closure_return_val_drops_closure_locals_only"
check(closure, 4, 22).wording("is true", "is false", 1)
check(closure, 4, 39).wording("is false", "is true", 0)
check("vfix1_closure_break_in_loop", 4, 79).wording("After the loop", "On each pass", 0)
check("shapes/v13_s45_closure_returns_local", 4, 15)
check("vfix1_closure_early_return", 4, 7).wording("long is false", "long is true", 1)
summary()
