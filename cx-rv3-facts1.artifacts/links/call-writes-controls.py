"""Successful call, real destination, drop and replacement are separate premises."""
from dataclasses import replace
import re

from observe_case import Trial, only, summary
from rv3_link_call_writes import assigned, call_writes, old_value


def check(f, o, i, method, place):
    x = Trial(call_writes, f, o, i)
    (z, j, put), refs, _ = x.claim
    assert put == i
    b = x.b
    c = assigned(b, i, j)
    for u, (k, *_) in enumerate(refs):
        x.detach(u)
        m = x.d.marks[k]
        x.wording(method, "other_function", u)
        for style in (0, 1):
            words = list(m.words)
            words[style] = re.sub(r"(?<!\w)" + re.escape(place) + r"(?!\w)", "unrelated", words[style])
            x.reject([(x.d.marks, k, replace(m, words=words))], "wrong recipient")
        for attr, val in (("end", 10000), ("role", "fn")):
            x.reject([(x.d.marks, k, replace(m, **{attr: val}))], attr)
    mark, dot = [x.d.marks[r[0]] for r in refs]
    if dot.lane:
        x.reject([(x.d.marks, refs[1][0], replace(dot, lane=""))], "lost destination lane")
    glyph = only(t.m for t in b.lines[mark.line] if t.m.role == "fn" and t.m.endpoints == mark.endpoints
                 and t.m.lane == mark.lane and c.written[6:8] in x.d.tokens[t.m.handle])
    x.reject([(x.d.tokens, glyph.handle, x.d.tokens[glyph.handle] - {c.written[6:8]})], "glyph token")
    x.reject([(x.d.marks, refs[0][0], replace(mark, symbols=(method, "wrong")))], "other endpoint name")
    for key in ("use", "operation", "application"):
        x.reject([(x.d.hir, key, [])], "no HIR " + key)
    if b.events[i]["fields"]:
        x.reject([(x.d.hir, "field", [])], "no field path")
        x.change(i, "fields", ["wrong"])
    for n in (i, j, z):
        x.change(n, "place", dict(local=0, projection=[]))
        x.change(n, "type", "u32")
    x.change(i, "op", "Ref")
    x.change(j, "move_out", [])
    x.change(j, "ordinal", 1)
    x.change(j, "copy_type", not b.events[j]["copy_type"])
    x.change(z, "callee", "other")
    x.change(z, "successor", [0, 0])
    if "replacement String" in dot.words[0]:
        d, r = old_value(b, c, i)
        x.change(d, "replace", False)
        x.change(d, "tracked", False)
        x.change(d, "initialized", [])
        x.change(d, "absent", [b.events[i]["place"]])
        x.change(d, "normal", [0, 0])
        x.change(d, "place", dict(local=0, projection=[]))
        run = only(q for q in x.raw["runtime"] if q["runtime"] == b.events[r]["runtime"])
        for prop, value in (("cleanup", True), ("place", dict(local=0, projection=[])), ("glue", False)):
            x.reject([(run, prop, value)], "retained " + prop)
        if "old value" in dot.words[1]:
            x.wording("old value", "new value", 1)
        if "requires mut" in dot.words[0]:
            x.reject([(x.d.hir, "editable", [])], "no mutability evidence")
            x.wording("requires mut", "no need for mut", 1)
    return x


check("borrow_struct_field_overwrite_call", 26, 31, "mk", "o.inner")
check("borrow_struct_field_overwrite_call", 27, 22, "M::new", "p.inner")
check("borrow_struct_field_overwrite_call", 28, 25, "view", "o.inner")
check("borrow_struct_overwrite_call", 18, 24, "make", "hold")
check("borrow_through_aggregate_1340", 51, 94, "pair", "q7").wording("received", "moved", 1)
check("combos/enum_cond_then_let_chain_drop_flag", 9, 16, "len", "n").wording("matching Owned", "matching Ref", 0)
check("combos/option_box_let_else_pop_and_reinit", 9, 27, "saturating_sub", "st.count")
check("downgrade_through_call_1510", 12, 18, "id", "r2").wording("immutable reference", "mutable reference", 1)
check("field_write_in_arm_end_659", 11, 183, "mk", "o3.inner").wording("When c is true", "When c is false", 1)
check("mutAssignOp", 5, 10, "String::from", "y")
check("loop_break_destructure_init_1396", 13, 62, "make", "x")
x = check("known_bugs/1796_dead_loan_maybe_repoint", 4, 25, "String::new", "a")
x.wording("When c is true", "When c is false")
x.wording("When c is true, ", "")
check("intR12_chain_part_conditions", 4, 12, "String::new", "s").wording(" and stop is true", "")
check("intR12_chain_part_conditions", 5, 12, "String::new", "s").wording("go is false", "go is true")
summary()
