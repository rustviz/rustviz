"""An outer capture and the inner loan need separate compiler identities."""
import sys

from observe_case import Body, Trial, base, only, pointer_targets, rb, replace, summary
from rv3_borrows import loan_key
from rv3_link_captured import environment
from rv3_link_o_captureloans import argument, field_use, invoke, run, stage


def check(program, owner, n, expected):
    x = Trial(run, program, owner, n, expect=expected)
    b = x.b
    i = only(h for h in b.kind["Borrow"] if loan_key(b.events[h]) == loan_key(b.events[n]))
    q = b.events[i]
    f = only(f for f in environment(b) if f.place == q["place"])
    outer = f.parent
    a = stage(b, i, f)
    use, called = field_use(b, f, i)
    indices, cites, _ = x.claim
    assert indices == (n,) and called == (expected in (callee, returns))
    assert len(cites) == 1 + (n != i)
    pos = only({t for t, *_ in cites})
    m = b.by_target[pos].m
    x.detach(0)
    x.wording("Inside the closure", "Outside the closure", 0)
    x.wording("the captured " + m.column, "the captured other", 0)
    x.wording("immutable" if q["kind"] == "Shared" else "mutable", "other", 0)
    for attr, val in (("role", "call"), ("end", 999), ("endpoints", m.endpoints[::-1])):
        x.reject([(x.d.marks, pos, replace(m, **{attr: val}))], attr)
    if m.lane:
        x.reject([(x.d.marks, pos, replace(m, lane=""))], "lost creation lane")
    key = f.binding
    x.reject([(x.d.declared, m.handle, [])], "axis declaration")
    for span in (use, (key.start, key.stop)):
        x.reject([(x.d.tokens, m.handle, x.d.tokens[m.handle] - {span})], "capture token")
    for tag in ("definition", "binding", "use", "closure", "application" if called else "address"):
        x.reject([(x.d.hir, tag, [])], tag)
        x.reject([(x.d.hir, tag, x.d.hir[tag] * 2)], "ambiguous " + tag)
    x.reject([(x.d.by_definition, (outer.body, key.start, key.stop), None)], "other declaration")
    debug = only(v for v in b.v[1]["names"] if v["place"] == f.place)
    x.reject([(debug, "name", "other")], "debug name")
    x.reject([(debug["source"], "span", [0, 1])], "debug location")
    x.reject([(debug["place"], "projection", [dict(field=123)])], "debug field")
    x.reject([(b.v[1], "ty", "&Other")], "environment type")
    x.reject([(b.v[1], "arg", False)], "environment input")

    def raw(j):
        return only(e for e in outer.raw["events"] if e == outer.events[j])

    agg = raw(f.creation)["aggregate"]
    x.reject([(agg, "owner", 99999)], "different constructor")
    x.reject([(agg, "arity", agg["arity"] + 1)], "other environment size")
    x.reject([(raw(f.operand), "ordinal", 87)], "capture ordinal")
    x.reject([(raw(f.operand), "type", "u8")], "capture type")
    if f.by_ref:
        w = outer.definition(f.operand)
        x.reject([(raw(w), "op", "Use")], "constructor borrow")
    else:
        x.reject([(raw(f.operand), "place", dict(local=0, projection=[]))], "moved capture")
    x.change(i, "place", dict(local=1, projection=[dict(field=98)]))
    x.change(i, "fields", ["other"])
    x.change(i, "store", dict(local=1, projection=[]))
    if q["loan"] is None:
        # Inventory derives the endpoints from this table. A mutated
        # region must still be present for that independent reader.
        raw_q = only(r for r in b.raw["events"] if r == q)
        x.reject([(b.raw, "inferred", {**b.raw["inferred"], "99999": ""}),
                  (raw_q, "region", 99999)], "other inferred region")
    else:
        x.change(i, "region", 99999)
    x.change(a, "op", "Use")
    x.change(a, "type", "&Other")
    x.reject([(b.blocks[q["at"][0]], "real", False)], "unreachable issue")
    x.reject([(b.site(i), "macros", ["m!"])], "issue origin")
    if q["loan"] is None:
        x.reject([(b.raw["inferred"], str(q["region"]), "")], "missing inferred region")
    else:
        x.reject([(b.raw["loans"][q["loan"]], "place", q["store"])], "wrong index")
        x.reject([(b.raw["indexed"], str(q["region"]), "")], "missing indexed region")
    if not q["store"]["local"]:
        x.reject([(b.blocks[0], "targets", [[0, 0]])], "different result graph")
    if called or n != i:
        c, steps = (invoke if called else argument)(b, i, a)
        x.change(c.result, "callee", "other")
        if called:
            x.change(c.result, "callable", "FnOnce")
            x.change(steps[0], "move_out", [])
            x.change(steps[0], "ordinal", 0)
        else:
            x.change(steps[0], "place", dict(local=0, projection=[]))
            x.change(steps[1], "op", "Use")
            x.reject([(x.d.hir, "application", [])], "missing call")
            if b.events[steps[0]]["k"] == "Reservation":
                number = b.events[steps[0]]["loan"]
                x.reject([(b.raw["loans"][number], "activate", None)], "no activation")
    if n != i:
        x.wording("ends", "starts", 1)
        if q["loan"] is None:
            target = b.events[n]["successor"]
            x.reject([(c.block, "targets", [u for u in c.block["targets"] if u != target])], "imaginary")
            x.reject([(c.block, "checked_targets", [u for u in c.block["checked_targets"] if u != target])],
                     "missing checked edge")
            table, region = b.raw["inferred"], str(q["region"])
            longer = table[region] + f" bb{target[0]}[{target[1]}]"
            x.reject([(table, region, longer)], "live after return")
        else:
            x.change(n, "imaginary", True)
            x.change(n, "place", q["store"])
            x.change(n, "successor", [0, 0])
        x.change(c.result, "successor", [0, 0])


address = "address of a captured variable"
callee = "borrow of a captured callable"
ends = "captured address ends on return"
returns = "return of a captured callable"
check("alias_d_capture", 9, 1, address)
check("known_bugs/1689_kept_field_loans", 46, 1, address)
check("rv3_issues/1659_map_ignoring_closure_b", 4, 2, address)
check("unwind_paths_1884", 10, 3, address)
check("match_with_closure_arms", 5, 2, ends)
check("approx_closure_body_133", 5, 2, ends)
check("bkfix3_review", 28, 9, ends)
check("combos/closure_in_loop_uses_mem_replace_to_stay_fnmut", 5, 13, ends)
check("approx_closure_body_133", 6, 1, callee)
check("closure_value_not_resource", 11, 2, callee)
check("approx_closure_body_133", 7, 3, returns)
check("closure_value_not_resource", 11, 8, returns)

folder = base / sys.argv[1]
for program, owner, n in (("p4_arm_identity", 12, 1), ("edition2024/rv3_1954_short_circuit", 4, 1),
                          ("rv3_call_relationships", 20, 2), ("closure_arg_move_captures", 12, 1)):
    d = rb.Drawing(folder, folder / (program + ".rs.z"))
    b = Body(d, d.bodies[owner], list(pointer_targets(d)))
    run(b)
    assert not b.reasons[n]
summary()
