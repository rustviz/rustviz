"""A Deref receipt must name the right input and endpoint on the right path."""
from observe_case import Trial, only, replace, summary
from rv3_link_issuance import starts
from rv3_link_str_inputs import argument, call, conversion, issued, sole, str_inputs


def read(b):
    starts(b)
    str_inputs(b)


def empty(t, i):
    e = t.b.events[i]
    regions = t.raw["inferred" if e["loan"] is None else "indexed"]
    t.reject([(regions, str(e["region"]), "{}")], "reference unavailable")


def check(f, o, n):
    t = Trial(read, f, o, n)
    b = t.b
    for x, (target, *bounds) in enumerate(t.claim[1]):
        m = b.d.marks[target]
        if x == 0 or not any(hit[0] == target for hit in t.claim[1][:x]):
            t.detach(x)
            for key, val in (("role", "title"), ("symbols", ("other", "")), ("end", m.end + 1)):
                t.reject([(b.d.marks, target, replace(m, **{key: val}))], key)
        for style, (start, size) in enumerate(bounds):
            for pos in range(start, start + size):
                cue, text = b.by_target[target].words[style][pos]
                words = list(m.words)
                words[style] = words[style].replace(cue + text, "Other event.")
                t.reject([(b.d.marks, target, replace(m, words=words))], "sentence " + str(style))
    c = call(b, n)
    j = c.args[1]
    d = b.definition(j)
    i = issued(b, d)
    t.reject([(b.d.hir, "use", [])], "input use")
    t.reject([(c.block, "call_source", "Normal")], "overload")
    t.reject([(c.block, "method", False)], "receiver")
    t.reject([(b.site(n), "callsite", [0, 2])], "callsite")
    t.change(n, "callee", "std::ops::DerefMut::deref_mut")
    t.change(n, "type", "&String")
    t.change(n, "successor", [0, 0])
    t.change(j, "ordinal", 0)
    t.change(j, "move_out", [])
    t.change(j, "copy_type", False)
    t.change(j, "type", "&str")
    t.change(d, "op", "Use")
    t.change(d, "type", "&str")
    t.change(i, "kind", "Mut { kind: Default }")
    empty(t, i)
    q = conversion(b, n)
    if not q:
        h = only(b.defs[b.events[i]["place"]["local"]])
        u = issued(b, h)
        t.change(h, "auto_ref", True)
        t.change(u, "fields", ["other"])
        empty(t, u)
        t.change(u, "kind", "Mut { kind: Default }")
        t.change(i, "place", dict(local=b.events[i]["place"]["local"], projection=[]))
        t.reject([(b.d.hir, "address", [])], "address")
        t.reject([(b.d.hir, "field", [])], "field")
    else:
        m = b.d.marks[t.claim[1][0][0]]
        t.reject([(b.d.tokens, m.handle, b.d.tokens[m.handle] - {tuple(b.site(i)["span"])})], "use token")
        if arg := argument(b, q):
            target, slot, name, (u, h, move) = arg
            t.reject([(b.d.hir, "argument", [])], "argument")
            t.change(move, "ordinal", 0)
            t.change(move, "move_out", [])
            t.change(target.result, "callee", "other")
            dest = only(v for v in b.d.bodies.values() if v["name"] == target.block["callee"])
            t.reject([(dest["vars"][slot], "ty", "&String")], "parameter type")
            t.reject([(dest["vars"][slot], "names", [])], "parameter name")
        else:
            u = sole(b, n)
            h = only(b.peers(b.events[u]["at"], "Assignment"))
            t.reject([(b.d.hir, "tail", [])], "tail")
            t.reject([(b.v[0], "ty", "&String")], "return type")
            t.change(u, "store", dict(local=1, projection=[]))
        t.change(u, "place", dict(local=b.events[n]["place"]["local"], projection=[]))
        t.change(h, "auto_ref", False)
    return t


check("fn_ret_ref_arg_lists", 6, 20).wording("other.len() > 1", "other.len() < 1", 0)
check("fn_ret_ref_arg_lists", 6, 30)
check("inherent_method_receivers", 22, 7)
check("return_reborrow_tail_784", 10, 16).wording("c is true", "c is false", 0)
check("return_reborrow_tail_784", 12, 18)
check("rtfix1_rt13_mut_self_returning_shared_ref", 7, 15)
check("shapes/v13_s29_method_returns_field_ref", 7, 7)
check("rv3_review_value_results", 5, 5)
check("nfix1_returned_signature_region", 19, 19)
f = "struct_from_call_unread_field_1355"
check(f, 15, 10).wording("c in two", "d in two", 0)
check(f, 15, 29).wording("d in two", "c in two", 1)
check(f, 15, 98)
check(f, 16, 10)
check(f, 17, 10)
summary()
