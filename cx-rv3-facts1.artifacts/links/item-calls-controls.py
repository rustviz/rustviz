"""A repeated handle needs the actual item and its current use."""
from observe_case import Trial, only, replace, summary
from rv3_link_item_calls import item_calls, item, passage


def check(prog, i):
    trial = Trial(item_calls, prog, 4, i)
    b, d = trial.b, trial.d
    n, a, l, c = passage(b, i)
    point, edge = (d.marks[x[0]] for x in trial.claim[1])
    key = point.binding
    origin, test, store, read = item(b, n, key)
    for h, (pos, *bounds) in enumerate(trial.claim[1]):
        m = d.marks[pos]
        trial.detach(h)
        for attr, val in [("end", 999), ("line", 999), ("lane", "2.9"), ("role", "title"),
                          ("symbols", ("other", "")), ("endpoints", ("other", None))]:
            trial.reject([(d.marks, pos, replace(m, **{attr: val}))], attr)
        for style, (start, width) in enumerate(bounds):
            words = list(m.words)
            for cue, text in b.by_target[pos].words[style][start:start+width]:
                if cue:
                    words[style] = m.words[style].replace(cue, "On this path, ")
                    trial.reject([(d.marks, pos, replace(m, words=words))], "path " + str(style))
                words[style] = m.words[style].replace(text, "Another effect.")
                trial.reject([(d.marks, pos, replace(m, words=words))], "words " + str(style))
    other = next(v for (h, row), v in d.loop_declarations.items() if h == point.handle and v != key)
    trial.reject([(d.loop_declarations, (point.handle, key.line), other)], "other loop binding")
    trial.reject([(d.equivalent, (4, key.start, key.stop), [key, other])], "ambiguous")
    trial.reject([(d.marks, trial.claim[1][0][0], replace(point, binding=other))], "other loop dot")
    for k in ("use", "cycle", "definition", "application"):
        trial.reject([(d.hir, k, [])], "missing " + k)
        trial.reject([(d.hir, k, d.hir[k] * 2)], "duplicate " + k)
    name = point.handle
    trial.reject([(d.tokens, name, d.tokens[name] - {tuple(b.site(n)["span"])})], "operand token")
    trial.reject([(b.v[l]["pattern"], "lowering", [])], "pattern lowering")
    trial.reject([(b.v[l]["pattern"], "span", [0, 1])], "other pattern")
    trial.reject([(b.v[l]["source"], "span", [other.start, other.stop])], "other binder")
    trial.reject([(b.blocks[b.events[origin]["at"][0]], "lang", "")], "iterator protocol")
    trial.reject([(c.block, "callee", "other")], "callee")
    trial.reject([(c.block["arguments"][0], "span", [0, 1])], "argument span")
    fn = only(t for t in b.lines[edge.line] if t.m.role == "fn" and t.m.symbols == edge.symbols)
    trial.reject([(d.marks, fn.target, replace(fn.m, symbols=("x", "other")))], "function glyph")
    trial.reject([(d.tokens, fn.m.handle, set())], "function token")
    for q in (read, n, a):
        trial.change(q, "move_out", [])
        trial.change(q, "type", "u16")
        trial.change(q, "copy_type", True)
    trial.change(test, "input", None)
    trial.change(read, "place", dict(local=b.events[read]["place"]["local"], projection=[]))
    trial.change(store, "place", dict(local=other.local, projection=[]))
    trial.change(i, "unsize_slice", True)
    trial.change(a, "ordinal", 2)
    trial.change(n, "place", dict(local=other.local, projection=[]))
    trial.change(c.result, "arity", 2)
    if b.v[l]["ref"]:
        trial.reject([(b.v[l], "immutable_ref", True)], "mutability")
    if len(b.events[read]["place"]["projection"]) > 2:
        p = b.events[read]["place"]
        trial.change(read, "place", dict(local=p["local"], projection=p["projection"][:-1]+[dict(field=0)]))


for index in (38, 132, 182, 225):
    check("for_element_move_forms", index)
check("borrow_ends_from_facts_review", 64)
summary()
