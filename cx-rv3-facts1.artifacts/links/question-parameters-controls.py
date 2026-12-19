"""The operand comes first. Any subsequent use of the output rules out this reading."""
from observe_case import Trial, only, replace, summary
from rv3_link_question_parameters import question_parameters, statement


def check(name, owner, k, put):
    t = Trial(question_parameters, name, owner, put)
    b, d = t.b, t.d
    c, i, n, yes, no, test, out, fail, via = statement(b, k)
    events, refs, _ = t.claim
    assert tuple(out[2:]) == events and events[-1] == put and not set(via) & set(events)
    pos = only(set(h[0] for h in refs))
    m = d.marks[pos]
    assert len(refs) == 4 and all(h[1:] == ([j, 1], [j, 1]) for j, h in enumerate(refs))
    t.detach(0)
    t.reject([(d.marks, pos, replace(m, role="call"))], "role")
    t.reject([(d.marks, pos, replace(m, end=999))], "end")
    t.reject([(d.marks, pos, replace(m, symbols=("other", "")))], "symbols")
    for style, seq in enumerate(b.by_target[pos].words):
        def deny(text, why):
            words = list(m.words)
            words[style] = text
            t.reject([(d.marks, pos, replace(m, words=words))], why + " " + str(style))
        for cue, text in seq:
            if cue:
                deny(m.words[style].replace(cue, "On this path, "), "path")
            deny(m.words[style].replace(text, "Another effect."), "caption")
        clauses = [cue+text for cue, text in seq]
        for j in range(3):
            swapped = list(clauses)
            swapped[j:j+2] = reversed(swapped[j:j+2])
            deny(" ".join(swapped), "order")
        deny(" ".join(clauses + clauses[2:3]), "duplicate")
    key = m.binding
    token = key.start, key.stop
    t.reject([(d.tokens, m.handle, d.tokens[m.handle] - {token})], "definition token")
    for kind in ("use", "question", "definition", "stmt"):
        t.reject([(d.hir, kind, [])], kind)
    t.change(n, "ordinal", 1)
    t.change(n, "copy_type", False)
    t.change(n, "type", "T")
    t.change(i, "op", "Cast")
    t.change(c.args[1], "ordinal", 2)
    t.change(c.args[1], "move_out", [])
    t.change(k, "callee", "other")
    t.reject([(c.block, "lang", "Other")], "TryBranch")
    t.reject([(c.block, "arguments", [])], "arguments")
    t.reject([(b.blocks[b.events[test[0]]["at"][0]], "switch", [])], "switch")
    for j in (yes[1], no[1]):
        t.change(j, "fields", ["1"])
        t.change(j, "type", "Other")
        t.change(j, "place", dict(local=b.events[k]["place"]["local"], projection=[]))
    t.change(fail[-2], "move_out", [])
    t.change(fail[-1], "type", "Other")
    t.change(fail[-1], "callee", "different")
    t.change(out[2], "ordinal", 2)
    t.change(out[2], "copy_type", False)
    t.change(out[2], "type", "T")
    t.change(put, "unsize_slice", True)
    t.change(put, "op", "Cast")
    t.change(put, "type", "Other")
    # A real, subsequent use of this slot would need separate evidence.
    scratch = b.events[put]["place"]
    old = b.events[out[2]]
    extra = dict(old, place=scratch, at=[old["at"][0], old["at"][1]+1])
    t.reject([(t.raw, "events", t.raw["events"]+[extra])], "used output")


for case in [
    ("box_zst_drop_1608", 9, 16, 22),
    ("checked_only_join_1929", 6, 23, 29),
    ("drop_exit_sites_1904", 14, 19, 25),
    ("drop_exit_sites_1904", 14, 46, 52),
    ("known_bugs/1736_try_call_arguments", 5, 97, 103),
    ("known_bugs/1736_try_call_arguments", 7, 41, 49),
    ("p4_conditional_joins", 12, 13, 19),
    ("p4_join_review", 15, 9, 15),
    ("p4_join_review", 15, 28, 34),
    ("p4_join_review", 16, 33, 39),
]:
    check(*case)
summary()
