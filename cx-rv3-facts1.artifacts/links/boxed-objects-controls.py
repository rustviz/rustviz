"""Pin the Box constructor, input, trait conversion and exact destination."""
from observe_case import Trial, replace, summary
from rv3_link_boxed_objects import boxed_objects, construction, conversion


def check(f, o, index):
    t = Trial(boxed_objects, f, o, index)
    b = t.b
    (i, n, a), ((target, *_),), _ = t.claim
    mark = t.d.marks[target]
    c = construction(b, i)
    w = b.events[a]
    l = w["place"]["local"]
    t.detach(0)
    t.wording("result of Box::new", "result of Box::pin", 0)
    t.wording("boxed trait object", "boxed slice", 0)
    for key, val in (("role", "line"), ("end", mark.end + 1), ("symbols", ("other", "")),
                     ("endpoints", ("false", "false"))):
        t.reject([(t.d.marks, target, replace(mark, **{key: val}))], key)
    t.reject([(t.d.tokens, mark.handle, set())], "no token")
    for key in ("argument", "application"):
        t.reject([(t.d.hir, key, [])], key)
    t.reject([(c.block, "call_source", "OverloadedOperator")], "callee source")
    t.reject([(c.block["arguments"][0], "span", [1, 2])], "operand span")
    t.change(i, "callee", "std::string::String::new")
    t.change(i, "arity", 2)
    t.change(i, "type", "()")
    t.change(n, "move_out", [])
    t.change(n, "copy_type", True)
    t.change(n, "ordinal", 1)
    t.change(n, "op", "Use")
    t.change(n, "type", "std::boxed::Box<Other>")
    t.change(a, "op", "Use")
    t.change(a, "unsize_slice", True)
    t.change(a, "type", b.events[i]["type"])
    t.change(a, "repr", dict(w["repr"], glue=False))
    t.reject([(b.v[l], "ty", "std::boxed::Box<dyn Other>")], "wrong object trait")
    t.reject([(b.v[l], "needs_drop", False)], "wrong drop behavior")
    if c.args:
        sent = c.args[1]
        k = b.events[sent]["place"]["local"]
        t.change(sent, "move_out", [])
        t.change(sent, "type", "()")
        t.change(sent, "copy_type", not b.events[sent]["copy_type"])
        if "closure" in b.v[k]:
            t.reject([(t.d.hir, "closure", [])], "closure")
            t.reject([(b.v[k], "closure", -1)], "wrong closure")
    else:
        t.reject([(t.d.hir, "literal", [])], "literal")
    if mark.binding:
        t.reject([(t.d.hir, "initializer", [])], "initializer")
        t.reject([(t.d.hir, "binding", [])], "binding")
        t.wording("for " + mark.column + ".", "for another.", 0)
        t.wording("holds a Box", "holds a String", 0)
    else:
        t.wording("return value", "second argument", 0)
        t.reject([(t.d.hir, "tail", [])], "no tail expression")
        r, put, dest = conversion(b, a)
        assert dest == 0 and not t.b.reasons[r] and not t.b.reasons[put]
        t.change(r, "move_out", [])
        t.change(r, "type", "()")
        t.change(put, "type", w["type"])
        t.change(put, "op", "Use")
        if c.args:
            t.reject([(t.d.hir, "use", [])], "endpoint not linked")
    return t


check("box_dyn", 4, 1)
check("boxed_closure_borrow_1104", 16, 8)
check("rv3_issues/1704_fnonce_field_and_arg_reassign", 5, 25)
check("nfix1_callee_short_names", 8, 39)
check("shapes/v13b_f11_dyn_mut_param", 11, 18)
check("boxed_closure_borrow_1104", 3, 3)
check("rv3_issues/1635_transitive_outlives", 3, 5)
check("rv3_issues/1790_boxed_fresh_value_b", 4, 3)
summary()
