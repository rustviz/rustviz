"""Layout, ownership after the move and the exact slot of a returned payload."""
from observe_case import Trial, only, replace, summary
from rv3_box_layout import layout
from rv3_link_box_contents import box_contents
from rv3_link_box_results import box_results
from rv3_transfers import transfers


def read(b):
    transfers(b)
    box_contents(b)
    box_results(b)


def check(f, o, n):
    t = Trial(read, f, o, n)
    b = t.b
    l = b.events[n]["place"]["local"]
    i = only(b.peers(b.events[n]["at"], "Assignment"))
    key, size = layout(b.d, b.raw, dict(local=l, projection=[]))
    sizes = b.d.hir["box_size"]
    slot = only(h for h in sizes if h[:2] == (key.start, key.stop) and h[4] == b.body)
    assert slot and slot[5] == size
    for other in (0 if size else 8, "unknown", -1):
        wrong = [h if h != slot else (*h[:5], other, h[6]) for h in sizes]
        t.reject([(b.d.hir, "box_size", wrong)], "wrong layout")
    t.reject([(b.d.hir, "box_size", [*sizes, slot])], "duplicate size")
    t.reject([(b.d.hir, "box_size", [])], "no size")
    t.reject([(b.d.hir, "box_size", [(*slot[:4], 999, *slot[5:])])], "wrong body")
    t.reject([(b.d.hir, "box_size", [(*slot[:6], "other")])], "wrong owner")
    for ix, (target, *bounds) in enumerate(t.claim[1]):
        t.detach(ix)
        m = b.by_target[target].m
        for prop, v in (("role", "title"), ("symbols", ("other", "")), ("end", m.end + 1)):
            t.reject([(b.d.marks, target, replace(m, **{prop: v}))], prop)
        if m.lane:
            t.reject([(b.d.marks, target, replace(m, lane=""))], "erased path")
        for style, (start, size) in enumerate(bounds):
            for j in range(start, start + size):
                cue, text = b.by_target[target].words[style][j]
                words = list(m.words)
                words[style] = words[style].replace(cue + text, "Other event.")
                t.reject([(b.d.marks, target, replace(m, words=words))], "sentence " + str(style))
    for key in ("definition", "use"):
        t.reject([(b.d.hir, key, [])], key)
    t.reject([(b.v[l], "ty", "std::boxed::Box<other>")], "payload type")
    t.reject([(b.site(n), "callsite", [9, 11])], "callsite")
    t.change(n, "place", dict(local=l, projection=[]))
    t.change(n, "move_out", [])
    t.change(n, "copy_type", True)
    t.change(n, "type", "Other")
    t.change(i, "type", "Other")
    t.change(i, "unsize_slice", True)
    t.change(i, "op", "Cast")
    if "result position" in t.claim[2]:
        t.reject([(b.d.hir, "tail", [])], "no tail")
        t.reject([(b.v[0], "ty", "()")], "return type")
        if len(t.claim[0]) > 2:
            _, _, j, a = t.claim[0]
            t.change(j, "ordinal", 1)
            t.change(j, "move_out", [])
            shape = b.events[a]["aggregate"]
            t.change(a, "aggregate", dict(shape, arity=3))
            if shape["kind"] == "enum":
                t.change(a, "aggregate", dict(shape, variant=0))
            else:
                t.reject([(b.d.hir, "product_expr", [])], "product")
    return t


zst = "box_zst_drop_1608"
out = "box_contents_returned_1191"
check(zst, 7, 8).wording("c is true", "c is false", 0)
check(zst, 8, 4)
check(zst, 9, 9)
check("rv3_owner_lines_1852", 16, 4)
check("box_contents_move", 6, 7)
check("box_plain_contents_scope_end_929", 6, 19)
check("rv3_issues/1673_box_field_move_b", 6, 10)
check("combos/expr_eval_panic_unwind_drops_sibling", 11, 8)
check("combos/slice_pat_through_box_array_partial_move", 3, 6)
check(out, 3, 2)
check(out, 6, 2).wording("the String in", "the tuple in", 0)
check(out, 7, 2).wording("second field", "first field", 2)
check(out, 9, 4)
check(out, 11, 2).wording("element 0", "element 1", 0)
# Earlier, independently credited transfers must now also fail closed
# under missing, zero, unknown and ambiguous layout data.
check("box_contents_move_string", 3, 4)
check("box_payload_whole_move_898", 4, 347)
check("combos/panic_after_moving_inner_box_frees_outer_box_shell_on_unwind", 4, 3)
summary()
