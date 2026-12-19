"""An exact None edge, a continuing loan and its later Some-leg exit."""
from observe_case import Trial, replace, summary
from rv3_link_o_options import pair, run, split
from static_cases import runtime_rejected

WHY = "Option failure and continuing loan ends on opposite legs"


def check(name, owner, n):
    a = Trial(run, "edition2024/" + name, owner, n, expect=WHY)
    b = a.b
    marks = a.d.marks
    e = b.events[n]
    at = e["at"]
    test, case, via = split(b, n)
    i, store, later = pair(b, n, case)
    q = b.events[i]
    block = b.blocks[at[0]]
    a.change(n, "successor", [case[3], 0])
    a.change(n, "place", dict(local=0, projection=[]))
    a.change(later, "successor", e["successor"])
    a.change(later, "place", dict(local=0, projection=[]))
    a.change(i, "region", 999999)
    a.change(i, "store", dict(local=0, projection=[]))
    a.change(store, "op", "Use")
    a.change(store, "type", "i32")
    a.reject([(b.raw["loans"][q["loan"]], "at", at)], "wrong issue")
    for k in (n, later):
        cut = [b.events[k]["successor"], q["loan"]]
        a.reject([(b.raw, "region_exits", [c for c in b.raw["region_exits"] if c != cut])], "remove exit")
    a.reject([(block, "checked_targets", [e["successor"]])], "one checked successor")
    a.reject([(block, "tested", dict(local=0, projection=[]))], "other tested local")
    a.reject([(block, "switch", [["0", case[3]]])], "wrong cases")
    r, w, *steps = via
    a.change(r, "op", "Call")
    a.change(r, "copy_type", False)
    a.change(w, "op", "Use")
    a.change(w, "variants", [b.events[w]["variants"][0]])
    a.change(w, "input", dict(local=0, projection=[]))
    hir = b.d.hir
    a.reject([(hir, "test", [t for t in hir["test"] if t != test])], "different condition")
    if steps:
        source, bound = steps
        a.change(source, "place", b.events[w]["input"])
        a.change(bound, "place", dict(local=0, projection=[]))
        span = tuple(b.site(source)["span"])
        a.reject([(hir, "definition", [d for d in hir["definition"] if d[:2] != span])], "wrong Some binder")
    else:
        a.reject([(hir, "use", [u for u in hir["use"] if u[:2] != test[10:12]])], "wrong scrutinee")
    for k in [0, 1]:
        a.detach(k)
        pos = a.claim[1][k][0]
        m = marks[pos]
        for attr, val in (("role", "arrow"), ("end", m.line + 1),
                          ("endpoints", (m.handle, m.handle)), ("lane", ""),
                          ("lane", marks[a.claim[1][1-k][0]].lane)):
            a.reject([(marks, pos, replace(m, **{attr: val}))], attr)
    a.wording("ends for None", "ends for Some", 0)
    a.wording("continues for Some", "continues for None", 0)
    a.wording("borrow of", "borrow from", 1)
    a.wording("Some", "None", 1)
    a.wording("borrow of", "borrow of another ", 0)
    pos = a.claim[1][0][0]
    m = marks[pos]
    for style in (0, 1):
        words = list(m.words)
        words[style] += " " + words[style]
        a.reject([(marks, pos, replace(m, words=words))], "extra None exit")
        words = list(m.words)
        words[style] = "On this path, " + words[style]
        a.reject([(marks, pos, replace(m, words=words))], "vague heading")
        if len(a.claim[0]) == 4:
            words = list(m.words)
            words[style] = words[style].split(". ")[0] + "."
            a.reject([(marks, pos, replace(m, words=words))], "only one of two exits")
    return a


x = check("chain_block_moves_ref_1262", 4, 7)
x.wording("created for r", "created for x")
x.wording("take", "other", 1)
x = check("progen_1906_2711_01_event_on_dead_column", 3, 11)
x.wording("flag is true and", "flag is false and", 1)
x = check("normal_fork_ends_1884", 8, 8)
x.wording("of *s", "of s")
x = check("let_chain_use_before_end_1424", 3, 41)
x.change(42, "place", dict(local=0, projection=[]))
x.wording("is_empty", "other", 1)
x = check("chain_last_use_borrow_end_1279", 8, 18)
x.wording("go is false", "go is true", 1)
x = check("chain_last_use_borrow_end_1279", 6, 6)
x.wording("created for r3", "created for r2", 1)
# The checked None edge survives in the compiler ledger even for a
# known Some constructor. Prove its later end independently as before.
x = Trial(run, "edition2024/whole_value_moved_by_chain_953", 4, 161,
          expect="loan end on Some after a reaching Some constructor")
assert x.b.reasons[148]
x.detach(0)
x.wording("When Rust matches Some", "When Rust matches None", 0)
x.wording("created for r ", "created for z ", 0)
x.wording("take", "other", 0)
x.change(1, "aggregate", dict(x.b.events[1]["aggregate"], variant=0, name="None"))
x.change(146, "input", dict(local=0, projection=[]))
x.change(147, "op", "Call")
x.change(161, "successor", [59, 0])
x.reject([(x.d.hir, "application", [h for h in x.d.hir["application"]
                                 if h[:2] != tuple(x.b.site(1)["span"])])], "missing constructor")
x = Trial(run, "edition2024/rv3_1935_11", 3, 21,
          expect="loan end on Some after a reaching Some constructor")
assert x.b.reasons[8]
x.detach(0)
x.wording("When Rust matches Some", "When Rust matches None", 0)
x.wording("len", "other", 0)
x.change(1, "aggregate", dict(x.b.events[1]["aggregate"], variant=0, name="None"))
x.change(6, "input", dict(local=0, projection=[]))

for name, owner, n in (("whole_value_moved_by_chain_953", 4, 148), ("rv3_1935_11", 3, 8)):
    x = Trial(run, "edition2024/" + name, owner, n,
              expect="loan ends on checked None edge with a separate Some receipt")
    x.detach(0)
    x.wording("for None", "for Some")
    x.wording("continues for Some", "continues for None")
    runtime_rejected(x, "ends for None and continues for Some", "ends because the None arm runs")
    _, case, _ = split(x.b, n)
    i, a, later = pair(x.b, n, case)
    x.change(a, "op", "Use")
    x.change(n, "successor", [case[3], 0])
    x.change(later, "successor", x.b.events[n]["successor"])
    x.change(case[4], "input", dict(local=0, projection=[]))
    x.change(1, "aggregate", dict(x.b.events[1]["aggregate"], variant=0, name="None"))
summary()
