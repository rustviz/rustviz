"""Direct let transfers with a typed or reassignable source."""
from dataclasses import replace

from observe_case import Trial, summary
from rv3_borrows import mut_required
from rv3_link_initializers import initializers


def moved(name, owner, index):
    x = Trial(initializers, name, owner, index, expect="named let move with source consequence")
    b = x.b
    i, n = x.claim[0]
    e = b.events[n]
    x.change(n, "ordinal", 7)
    x.change(n, "move_out", [])
    x.change(n, "type", "()")
    x.change(n, "copy_type", True)
    x.change(n, "place", dict(e["place"], projection=["deref"]))
    x.change(i, "op", "Cast")
    x.change(i, "type", "()")
    x.change(i, "place", e["place"])
    x.reject([(e["repr"], "glue", not e["repr"]["glue"])], "destructor")
    for key in ("initializer", "definition", "use"):
        x.reject([(x.d.hir, key, [])], key)
    source = x.d.marks[x.claim[1][2][0]]
    if mut_required(b, source, e["place"]):
        x.reject([(x.d.hir, "editable", [])], "cannot reassign")
    for j, (target, *spans) in enumerate(x.claim[1]):
        x.detach(j)
        m = x.d.marks[target]
        for key, change in [("role", "line"), ("end", m.line+1)]:
            x.reject([(x.d.marks, target, replace(m, **{key: change}))], key)
        if not j:
            x.reject([(x.d.marks, target, replace(m, symbols=m.symbols[::-1]))], "reverse names")
        for style, (start, size) in enumerate(spans):
            for pos in range(start, start+size):
                cue, text = b.by_target[target].words[style][pos]
                words = list(m.words)
                words[style] = words[style].replace(cue + text, "Another event.")
                x.reject([(x.d.marks, target, replace(m, words=words))], "clause " + str(style))
                if cue:
                    words = list(m.words)
                    words[style] = words[style].replace(cue + text, text)
                    x.reject([(x.d.marks, target, replace(m, words=words))], "dropped condition")
    return x


moved("assigned_again_value_841", 5, 5)
moved("mv_back", 3, 3)
moved("moved_ref_state", 3, 7)
moved("closure_moved_or_copied", 5, 6)
moved("borrow_end_nll", 8, 7)
moved("borrow_end_nll", 6, 17).wording("This H value", "This K value", 2)
moved("box_reboxed_after_deref_move_1145", 6, 18)
moved("combos/ed2024_closure_moves_one_field_outer_reinits_it", 6, 18)
moved("p4_array_branch", 3, 3).wording("This array", "This tuple", 2)
moved("aggregate_hold_end_1941", 26, 23).wording("This tuple", "This array", 2)
moved("closure_capture_arm_tail_1523", 3, 10)
moved("closure_capture_arm_tail_1523", 3, 14)
moved("shadow_rebind_chain", 3, 9).wording("s₂", "s", 0)
summary()
