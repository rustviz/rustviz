"""Withhold both cuts when the success and cancellation accounts disagree."""
from dataclasses import replace

from observe_case import Trial, summary
from rv3_link_cancel import fallible_calls, reservation, split


def exercise(name, owner, i, event):
    x = Trial(fallible_calls, name, owner, event)
    b = x.b
    phase = reservation(b, i)
    question, cancel, via, read = split(b, phase)
    _, store, active, used = phase.cuts()
    assert all(b.reasons[j] for j in phase.cuts())
    assert not any(b.reasons[n] for n in b.kind["Borrow"] + b.kind["LoanEnd"])
    x.change(i, "kind", "Mut { kind: Default }")
    x.change(i, "region", 99999)
    x.change(store, "auto_ref", False)
    x.change(store, "op", "Use")
    x.change(active, "place", dict(local=0, projection=[]))
    x.change(used, "ordinal", 0)
    x.change(used, "move_out", [])
    x.change(used, "copy_type", True)
    x.change(phase.invoke.result, "callee", "other")
    x.change(cancel, "imaginary", True)
    x.change(cancel, "successor", b.events[phase.end]["successor"])
    x.change(phase.end, "successor", b.events[cancel]["successor"])
    x.change(via[0], "callee", "other::branch")
    x.change(via[1], "move_out", [])
    x.change(via[3], "op", "Call")
    x.change(via[4], "op", "Use")
    switch = b.blocks[b.events[via[3]]["at"][0]]
    x.reject([(switch, "invalid", [])], "third way out")
    x.reject([(switch, "targets", switch["targets"][1:])], "missing successor")
    x.reject([(x.raw, "region_exits", [])], "missing exits")
    first = b.events[i]
    x.reject([(x.raw["loans"][first["loan"]], "activate", first["at"])], "activation point")
    x.reject([(x.raw, "region_exits", x.raw["region_exits"] + [[switch["end"], first["loan"]]])],
             "exit at switch")
    x.reject([(x.d.hir, "question", [])], "operator")
    x.reject([(x.d.hir, "question", x.d.hir["question"] + [question])], "other operator")
    x.reject([(x.d.hir, "argument", [])], "no call input")
    x.reject([(x.d.hir, "use", [])], "use token")
    if b.owner != b.body:
        x.reject([(x.d.hir, "definition", [])], "closure definition")
    if read:
        x.change(read[0], "kind", "Fake")
        x.change(via[-2], "imaginary", True)
        x.change(via[-3], "copy_type", False)
    seen = set()
    for j, (target, *spans) in enumerate(x.claim[1]):
        m = x.d.marks[target]
        if target not in seen:
            seen.add(target)
            x.detach(j)
            for key, value in [("end", m.line+1), ("role", "line"), ("endpoints", (None, None))]:
                x.reject([(x.d.marks, target, replace(m, **{key: value}))], key)
            if m.lane:
                wrong = m.lane[:-1] + str(1 - int(m.lane[-1]))
                x.reject([(x.d.marks, target, replace(m, lane=wrong))], "other arm of ?")
                x.reject([(x.d.hir, "lowered", [])], "missing lowered arms")
        for style, (start, size) in enumerate(spans):
            for pos in range(start, start+size):
                cue, text = b.by_target[target].words[style][pos]
                words = list(m.words)
                words[style] = words[style].replace(cue + text, "Unrelated event.")
                x.reject([(x.d.marks, target, replace(m, words=words))], f"clause {style}")
                if cue:
                    words = list(m.words)
                    words[style] = words[style].replace(cue + text, "When ? fails, " + text)
                    x.reject([(x.d.marks, target, replace(m, words=words))], f"condition {style}")
    return x


q = exercise("fub3_reserved_end", 3, 7, 7)
q.wording("When ? succeeds", "When ? takes the early exit")
exercise("fub3_reserved_end", 3, 48, 1)
exercise("fub3_reserved_end", 4, 27, 57)
exercise("vfix1_closure_two_questions", 4, 8, 9)
exercise("vfix1_closure_two_questions", 4, 49, 49)
exercise("vfix1_closure_question_in_map", 4, 57, 1)
exercise("rv3_issues/1760_try_in_push_str_arg", 3, 3, 27)
exercise("known_bugs/1715_nested_downgrade", 7, 4, 0)
exercise("try_reassign_1151", 12, 2, 2)
exercise("call_arg_before_try_1195", 10, 32, 33)
exercise("combos/try_op_inside_two_phase_method_arg_cancels_reservation", 3, 3, 49)
summary()
