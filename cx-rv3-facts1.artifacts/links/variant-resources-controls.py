"""Verify every component, distinguishing variant, assignment and drop edge."""
from observe_case import Trial, only, replace, summary
from rv3_link_variant_resources import variant_resources
from rv3_transfers import using


def check(prog, owner, pin, put, stage):
    trial = Trial(variant_resources, prog, owner, pin)
    b, d = trial.b, trial.d
    ids, hits, _ = trial.claim
    support = b.placements[only(b.reasons[pin])]["via"]
    for h, (pos, *bounds) in enumerate(hits):
        trial.detach(h)
        m = d.marks[pos]
        for key, val in [("end", 9999), ("role", "title"), ("symbols", ("other", "")),
                         ("handle", "absent"), ("endpoints", ("absent", None))]:
            trial.reject([(d.marks, pos, replace(m, **{key: val}))], key)
        for style, (start, size) in enumerate(bounds):
            seq = b.by_target[pos].words[style]
            words = list(m.words)
            for cue, text in seq[start:start+size]:
                if cue:
                    words[style] = m.words[style].replace(cue, "On this path, ")
                    trial.reject([(d.marks, pos, replace(m, words=words))], "path " + str(style))
                words[style] = m.words[style].replace(text, "Another value.")
                trial.reject([(d.marks, pos, replace(m, words=words))], "words " + str(style))
        for style in range(2):
            words = list(m.words)
            words[style] = "On this path, " + words[style]
            trial.reject([(d.marks, pos, replace(m, words=words))], "path " + str(style))
    for key in ("use", "product_expr", "member_expr"):
        trial.reject([(d.hir, key, [])], key)
    read = using(b, stage)
    source = d.marks[hits[0][0]].handle
    trial.reject([(d.tokens, source, d.tokens[source] - {tuple(b.site(read)["span"])})], "source token")
    for i in set([*ids, *support]):
        e = b.events[i]
        if e["k"] == "DropSite":
            trial.change(i, "replace", False)
            trial.change(i, "normal", [0, 0])
            continue
        if e["k"] == "RuntimeDrop":
            run = only(z for z in b.raw["runtime"] if z["runtime"] == e["runtime"])
            trial.reject([(run, "cleanup", True)], "runtime cleanup")
            continue
        trial.change(i, "type", "T")
        trial.change(i, "place", dict(e["place"], projection=[dict(field=3)]))
        if e["k"] == "Move":
            trial.change(i, "move_out", [])
            trial.change(i, "copy_type", True)
            trial.change(i, "ordinal", 4)
        if shape := e.get("aggregate"):
            trial.change(i, "aggregate", dict(shape, arity=4))
            if shape["kind"] in ("enum", "struct"):
                for prop, val in [("fields", ["other"]), ("name", "Other"), ("variant", 3), ("destructor", True)]:
                    trial.change(i, "aggregate", dict(shape, **{prop: val}))
            if shape.get("name") == "Some":
                for key in ["application", "argument"]:
                    trial.reject([(d.hir, key, [])], key)
            if shape.get("name") == "Write":
                test = next(x for x in b.kind["Assignment"] if b.events[x].get("variants"))
                table = b.events[test]["variants"]
                trial.change(test, "variants", [dict(table[0], index=4), *table[1:]])
            if shape["constants"]:
                trial.change(i, "aggregate", dict(shape, constants=[1]))
    if b.events[put]["op"] == "Use":
        trial.reject([(d.hir, "operation", [])], "assignment")
    else:
        trial.reject([(d.hir, "initializer", [])], "initializer")


a = "struct_literal_moves_1143"
b = "struct_literal_moves_1173"
for case in [(a, 23, 7, 6, 1), (a, 33, 59, 59, 50), (a, 34, 10, 9, 1),
             (b, 12, 64, 69, 63), (b, 12, 110, 114, 109)]:
    check(*case)
summary()
