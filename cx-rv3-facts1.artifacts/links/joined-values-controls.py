"""Nested branches, labeled fallthrough and breaks reaching one store."""
from observe_case import Trial, only, replace, summary
from rv3_link_joined_values import joined_values, routes
from rv3_calls import call
from rv3_paths import outcomes
from rv3_transfers import using
from rv3_writes import written


def check(prog, o, i):
    trial = Trial(joined_values, prog, o, i)
    b, d = trial.b, trial.d
    j = using(b, i)
    stage = b.events[j]["place"]["local"]
    edit = written(b, i)
    starts = b.defs[stage]
    for h, (pos, *bounds) in enumerate(trial.claim[1]):
        m = d.marks[pos]
        trial.detach(h)
        for key, val in [("end", 9999), ("role", "title"), ("symbols", ("other", "")),
                         ("endpoints", ("absent", None)), ("handle", "absent")]:
            trial.reject([(d.marks, pos, replace(m, **{key: val}))], key)
        for style, (start, size) in enumerate(bounds):
            words = list(m.words)
            for cue, text in b.by_target[pos].words[style][start:start+size]:
                if cue:
                    words[style] = m.words[style].replace(cue, "On this path, ")
                    trial.reject([(d.marks, pos, replace(m, words=words))], "path " + str(style))
                words[style] = m.words[style].replace(text, "Some other value.")
                trial.reject([(d.marks, pos, replace(m, words=words))], "words " + str(style))
    trial.change(i, "type", "T")
    trial.change(i, "place", dict(local=stage, projection=[]))
    trial.change(j, "copy_type", True)
    trial.change(j, "move_out", [])
    trial.change(j, "place", dict(local=stage, projection=[dict(field=0)]))
    trial.reject([(b.v[stage]["source"], "span", [0, 1])], "scratch span")
    for key in ["leg", "use"]:
        trial.reject([(d.hir, key, [])], key)
        trial.reject([(d.hir, key, d.hir[key] * 2)], "duplicate " + key)
    drops = b.placements[only(b.reasons[i])]["via"]
    trial.change(drops[0], "replace", False)
    trial.change(drops[0], "normal", [0, 0])
    trial.change(drops[0], "glue", False)
    if len(drops) > 1:
        run = only(r for r in b.raw["runtime"] if r["runtime"] == b.events[drops[1]]["runtime"])
        trial.reject([(run, "cleanup", True)], "runtime cleanup")
    else:
        trial.change(drops[0], "absent", [])
    if prog.startswith("loop"):
        for key in ("cycle", "jump", "break"):
            trial.reject([(d.hir, key, [])], key)
        changed = [(*s[:6], -1, s[-1]) if s[4] == o and edit[10] < s[0] < edit[11] else s
                   for s in d.hir["jump"]]
        trial.reject([(d.hir, "jump", changed)], "target loop")
    elif prog.startswith("labeled"):
        for key in ("jump", "break", "block", "label", "tail"):
            trial.reject([(d.hir, key, [])], key)
    else:
        trial.reject([(d.hir, "tail", [])], "tail")
    tests = set()
    for q, _ in routes(b, edit, starts):
        trial.change(q, "type", "Other")
        trial.change(q, "place", dict(local=stage, projection=[dict(field=0)]))
        tests.update(x[2] for x in outcomes(b, b.events[q]["at"][0]))
        r = b.events[q]
        if r["k"] == "CallResult":
            c = call(b, q)
            trial.reject([(d.hir, "application", [])], "application")
            trial.reject([(c.block, "callee", "other")], "callee")
            trial.change(q, "successor", [0, 0])
            if r["arity"]:
                trial.reject([(c.block["arguments"][0], "span", [0, 1])], "argument")
        else:
            read = using(b, q)
            trial.change(read, "copy_type", True)
            trial.change(read, "move_out", [])
            handle = only(t.m.handle for t in b.participants[b.events[read]["place"]["local"]]
                          if t.m.role == "dot" and t.m.line == b.rows[read]["line"])
            trial.reject([(d.tokens, handle, d.tokens[handle] - {tuple(b.site(read)["span"])})], "source token")
    for k in tests:
        block = b.blocks[k]
        read = using(b, only(b.defs[block["tested"]["local"]]))
        trial.change(read, "copy_type", False)
        trial.change(read, "type", "u8")
        trial.reject([(block, "tested", None)], "missing test")


for args in [
        ("arm_value_after_early_exit_1501", 5, 16),
        ("labeled_block_value_1134", 5, 13),
        ("loop_break_reassign_drop", 5, 61),
        ("loop_break_several_receivers", 4, 58),
        ("nested_arm_store_1966", 4, 24),
        ("one_line_nested_fork_1278", 8, 61)]:
    check(*args)
summary()
