"""Probe the iterator as a compiler value and as a physical column."""
from dataclasses import replace
import sys

from observe_case import Body, Trial, only, summary


def trial(name, owner, n, text, wrong, position, *, moving=False):
    x = Trial(Body.prove, name, owner, n)
    b, d = x.b, x.d
    ids, refs, why = x.claim
    assert why.startswith("move into this loop" if moving else "iterator drop on ")
    h = b.by_target[refs[2 if moving else 0][0]].m.handle
    o, it, ends, entry, hits = d.joined_iterators[h]
    assert owner == o
    for pos, (target, *_) in enumerate(refs):
        m = d.marks[target]
        x.detach(pos)
        x.reject([(d.marks, target, replace(m, role="title"))], "wrong role")
        x.reject([(d.marks, target, replace(m, end=m.line+1))], "extra row")
        x.reject([(d.marks, target, replace(m, endpoints=("wrong", h)))], "endpoint mismatch")
    x.wording(text, wrong, position)
    x.wording("loop", "closure", 2 if moving else 0)
    # Removing the only break dot must not allow the remaining brace
    # to stand for both paths in the earlier whole-drop reader.
    for row, hit in hits.items():
        dot = d.marks[hit[0]]
        for attr, new in (("role", "title"), ("hit", None), ("words", ["Gone.", "Gone."])):
            x.reject([(d.marks, hit[0], replace(dot, **{attr: new}))], "missing exit " + attr)
    x.reject([(d.hir, "cycle", [])], "missing written loop")
    x.reject([(d.hir, "jump", [])], "missing exhaustion")
    into, moved, w, bor, ref, res, receiver, arg, next_call = it.via
    x.reject([(b.blocks[b.events[into]["at"][0]], "lang", "IteratorNext")], "wrong IntoIterator")
    x.reject([(b.blocks[b.events[next_call]["at"][0]], "lang", "IntoIterator")], "wrong next")
    x.change(into, "callee", "std::other::into_iter")
    x.change(next_call, "callee", "std::other::next")
    x.change(moved, "move_out", [])
    x.change(w, "op", "Cast")
    x.change(bor, "kind", "Shared")
    x.change(ref, "auto_ref", False)
    x.change(res, "store", b.events[bor]["store"])
    x.change(receiver, "op", "Use")
    x.change(arg, "ordinal", 2)
    x.reject([(b.site(next_call), "lowering", [])], "unrelated next")
    loan = only(q for q in x.raw["loans"] if q["loan"] == b.events[res]["loan"])
    x.reject([(loan, "activate", [0, 0])], "activation elsewhere")
    if moving:
        src, write, passage = ids
        m = d.marks[refs[0][0]]
        x.wording("for loop", "function", 0)
        x.wording("moved", "remains", 1)
        x.change(src, "move_out", [])
        x.change(src, "copy_type", True)
        x.change(write, "type", "()")
        x.change(passage, "move_out", [])
        x.change(passage, "ordinal", 2)
        x.reject([(d.hir, "use", [])], "missing written use")
        x.reject([(d.tokens, m.endpoints[0], set())], "missing code token")
    else:
        drop, runtime = ids
        x.wording("iterator", "temporary", 1)
        x.change(drop, "drop_live", False)
        x.change(drop, "initialized", [])
        x.change(drop, "replace", True)
        graph = only(r for r in b.raw["runtime_graph"] if r["bb"] == b.events[runtime]["runtime"][0])
        x.reject([(graph, "op", "other")], "no retained destructor")
        rt, paths = ends[drop]
        assert rt == runtime
        for exit in paths.values():
            if exit.kind == "exhaustion":
                x.change(exit.witness, "unit", False)
                x.reject([(b.site(exit.witness), "lowering", [])], "no lowered exit")
            elif exit.kind == "break" and exit.witness != drop:
                x.change(exit.witness, "constant", False)
                x.reject([(b.site(exit.witness), "span", [1, 2])], "wrong break")
            elif exit.kind == "residual":
                x.reject([(d.hir, "question", [])], "not a written question")
                x.reject([(d.hir, "lowered", [])], "absent lowered arm")
            elif exit.kind == "return":
                x.reject([(d.hir, "leave", [])], "no early return")
    return x


trial("for_break_drops", 3, 6, "from it", "from w", 0, moving=True)
trial("for_break_drops", 3, 95, "copy.is_empty()", "w.is_empty()", 1)
trial("breakless_loop_return_1041", 8, 39, "is false", "is true", 1)
trial("breakless_loop_return_1041", 8, 62, "x > 0", "x < 0", 2)
trial("for_head_temp_in_arm_1535", 3, 13, "c is true", "c is false", 1, moving=True)
trial("exit_if_let_local_break", 3, 60, "matching Some", "matching None", 2)
same = trial("for_iterator_break_outer", 3, 53, "from row", "from rows", 0, moving=True)
source = same.claim[1][0][0]
arrow = same.d.marks[source]
other = only(h for h, (o, it, *rest) in same.d.joined_iterators.items()
             if o == 3 and h != arrow.endpoints[1])
same.reject([(same.d.marks, source, replace(arrow, endpoints=(arrow.endpoints[0], other)))],
            "actual outer column")
trial("for_iterator_break_outer", 3, 138, "L4", "L3", 1)
trial("for_iterator_break_outer", 3, 147, 's == "a"', 's == "b"', 1)
if "--prior" in sys.argv:
    trial("for_iterator_continue_outer", 4, 120, "On this path", "After the loop", 1)
else:
    it = trial("for_iterator_continue_outer", 4, 120, 'In the if s == "x" branch', "After the loop", 1)
    it.wording('s == "x"', 's == "y"', 1)
trial("try_block_drops_1656", 6, 100, "from nested_iter", "from next", 0, moving=True)
trial("try_block_drops_1656", 6, 157, "On this path", "After the loop", 1)
trial("vfix1_closure_question_owned", 4, 113, "? fails", "? succeeds", 1)
summary()
