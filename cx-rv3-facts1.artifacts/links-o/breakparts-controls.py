"""A jump carries one field and destroys exactly the listed others."""
from observe_case import Trial, only, replace, summary
from rv3_link_o_breakparts import run
from rv3_words import clauses


def check(program, owner, site, n):
    x = Trial(run, program, owner, n, expect="remaining destructors at a field-valued break")
    b = x.b
    indices, hits, _ = x.claim
    pos, *spans = only(hits)
    e = b.events[site]
    l = e["place"]["local"]
    assert indices[0] == site and all(b.reasons[j] == b.reasons[site] for j in indices)
    end = only(b.peers(e["normal"], "ScopeEnd", e["place"]))
    move = only(j for j in b.users[l] if b.events[j]["k"] == "Move" and b.events[j]["place"] in e["absent"])
    w = only(b.peers(b.events[move]["at"], "Assignment"))
    m = b.by_target[pos].m
    x.detach(0)
    for attr, v in (("role", "arrow"), ("endpoints", m.endpoints[::-1]), ("end", m.line + 1)):
        x.reject([(x.d.marks, pos, replace(m, **{attr: v}))], attr)
    for style, (j, size) in enumerate(spans):
        assert size == 2
        src = list(clauses(m.words[style]))
        for new in ([], [src[j]], [src[j + 1]], src[j:j + size][::-1], src[j:j + size] * 2,
                    [src[j], "On this path, " + src[j + 1]]):
            words = list(m.words)
            words[style] = " ".join(src[:j] + new + src[j + size:])
            x.reject([(x.d.marks, pos, replace(m, words=words))], "drop then move " + str(style))
    cue = next(u for u, _ in reversed(b.by_target[pos].words[0][:spans[0][0] + 1]) if u)
    x.wording(cue, "When another test holds, ", 0)
    x.wording("Rust drops", "Rust keeps", 0)
    x.wording("was moved out", "was borrowed", 0)
    h = x.d.hir
    jp = only(j for j in h["jump"] if j[2] == m.line)
    for attr in ("jump", "field", "use"):
        x.reject([(h, attr, [])], "no " + attr)
        x.reject([(h, attr, h[attr] * 2)], "ambiguous " + attr)
    x.reject([(h, "jump", [jp[:-1] + ("continue",)])], "wrong departure")
    x.reject([(h, "jump", [jp[:4] + (999,) + jp[5:]])], "another owner")
    if program == "block_break_local_1288":
        for attr in ("initializer", "block", "label", "break"):
            x.reject([(h, attr, [])], attr)
    else:
        x.reject([(h, "exits", [])], "no exit")
        x.reject([(h, "cycle", [])], "no loop")
        x.reject([(h, "jump", [jp[:6] + (999, "break")])], "wrong loop")
    x.change(move, "move_out", [])
    x.change(move, "copy_type", True)
    x.change(move, "ordinal", 3)
    x.change(move, "fields", ["other"])
    x.change(move, "place", b.events[indices[1]]["place"])
    x.change(move, "type", "Other")
    x.change(w, "op", "Other")
    if program == "break_field_out_1280" and owner == 18:
        x.change(16, "constant", True)
        x.change(17, "ordinal", 1)
        x.change(17, "move_out", [])
        x.reject([(h, "product_expr", [])], "tuple result")
        x.reject([(h, "member_expr", [])], "tuple position")
    for j in (move, site, end):
        x.reject([(b.site(j), "macros", ["macro!"])], "macro site")
        x.reject([(b.site(j), "callsite", [0, 1])], "remapped site")
    for attr in ("initialized", "absent", "arrivals", "glue_paths", "normal"):
        x.change(site, attr, [])
    for attr in ("glue", "tracked", "drop_live"):
        x.change(site, attr, False)
    x.change(site, "replace", True)
    x.reject([(e["arrivals"][0], "whole", True)], "whole input")
    x.reject([(e["arrivals"][0], "parts", [])], "no field state")
    x.reject([(b.site(end), "ends_slot", 0)], "different storage")
    x.reject([(b.blocks[e["at"][0]], "real", False)], "imaginary")
    for j in indices[1:]:
        r = b.events[j]
        retained = only(o for o in b.raw["runtime"] if o["runtime"] == r["runtime"])
        node = only(o for o in b.raw["runtime_graph"] if o["bb"] == r["runtime"][0])
        x.reject([(node, "op", "goto")], "skipped Drop")
        x.reject([(node, "targets", [])], "broken chain")
        x.reject([(node, "cleanup", True)], "unwind")
        for key, val in (("glue", False), ("place", b.events[move]["place"]), ("fields", ["other"]),
                         ("guard", {"flag": 499}), ("variant_gate", {"variant": 1})):
            x.reject([(retained, key, val)], "retained " + key)


check("block_break_local_1288", 7, 13, 13)
check("block_break_local_1288", 8, 13, 26)
check("break_field_out_1280", 12, 13, 13)
check("break_field_out_1280", 14, 13, 24)
check("break_field_out_1280", 15, 19, 33)
check("break_field_out_1280", 15, 19, 35)
check("break_field_out_1280", 16, 13, 13)
check("break_field_out_1280", 18, 28, 40)
check("break_field_out_1280", 19, 13, 20)
check("early_return_field_1141", 19, 32, 32)
summary()
