"""Prove the specific lexical binding and a complete cut at its end."""
from observe_case import Body, Trial, base, only, pointer_targets, rb, replace, summary
from rv3_link_o_bindings import run
import sys


def check(program, owner, n, form, size=1):
    x = Trial(run, program, owner, n, expect=form + " storage ends on every normal path to the closing span")
    ids, hits, _ = x.claim
    assert len(ids) == size and len(hits) == 1
    b = x.b
    l = b.events[n]["place"]["local"]
    w = only(b.defs[l])
    t = hits[0][0]
    m = x.d.marks[t]
    key = m.binding
    row = m.line
    x.detach(0)
    x.reject([(x.d.marks, t, replace(m, role="call"))], "not dot")
    x.reject([(x.d.marks, t, replace(m, end=row + 1))], "extent")
    x.reject([(x.d.marks, t, replace(m, endpoints=(m.handle, m.handle)))], "two endpoints")
    x.wording("scope", "loop")
    x.reject([(x.d.hir, "definition", [r for r in x.d.hir["definition"] if r[:2] != (key.start, key.stop)])],
             "definition")
    x.reject([(x.d.tokens, m.handle, set(x.d.tokens[m.handle]) - {(key.start, key.stop)})], "token")
    x.reject([(x.d.declared, m.handle, [z for z in x.d.declared[m.handle] if z != key])], "declaration")
    others = [z for z in x.d.declared[m.handle] if z != key]
    if others:
        other = others[0]
        x.reject([(x.d.marks, t, replace(m, binding=other))], "same spelling on column")
        sites = x.d.bodies[other.body]["sites"]
        alt = next((s for s in sites.values() if s.get("ends_slot") == other.local), None)
        if alt:
            x.reject([(alt, "line", row)], "another declaration closes here")
    x.reject([(x.raw["vars"][l]["pattern"], "span", [0, 1])], "no pattern")
    x.reject([(x.raw["vars"][l], "user", False)], "no user slot")
    x.change(w, "place", dict(local=0, projection=[]))
    for i in ids:
        x.reject([(b.site(i), "ends_slot", 0)], "other storage")
        x.reject([(b.site(i), "span", [0, 1])], "other span")
        block = b.blocks[b.events[i]["at"][0]]
        x.reject([(block, "real", False)], "end unreachable")
    x.reject([(x.d.hir, "block", [])], "enclosing scope")
    x.reject([(x.d.hir, "test" if form == "if let" else "let", [])], "pattern in other scope")
    block = b.blocks[b.events[w]["at"][0]]
    x.reject([(block, "targets", [])], "uncovered exit")
    x.reject([(block, "targets", [[b.events[w]["at"][0], 0]])], "cycle before end")
    if size > 1:
        x.reject([(block, "targets", [[b.events[n]["at"][0], 0]])], "skip another close")
    return x


check("shared_column_scope_end", 3, 46, "let")
check("shared_column_let_new_binding", 6, 45, "let")
x = check("edition2024/shared_name_in_chain_969", 3, 29, "if let", 2)
x.reject([(x.b.blocks[5], "switch", [])], "unproved fork")
check("edition2024/shared_name_in_chain_969", 3, 30, "if let", 2)
check("edition2024/box_write_in_condition_1391", 3, 201, "if let", 2)
x = check("cond_holder_local_ref_1475", 3, 52, "if let")
x.wording("Some arm", "None arm")
x = check("shapes/cr_n18_nested_enum", 3, 65, "if let")
x.wording("then Ok", "then Err")

folder = base / sys.argv[1]
for program, owner, n in [("combos/closure_created_inside_let_chain_borrows_first_binding", 3, 40),
                          ("edition2024/progen_1906_2711_01_late_copy", 11, 170)]:
    d = rb.Drawing(folder, folder / (program + ".rs.z"))
    b = Body(d, d.bodies[owner], list(pointer_targets(d)))
    run(b)
    assert not b.reasons[n]
summary()
