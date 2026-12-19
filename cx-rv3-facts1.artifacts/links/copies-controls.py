"""Separate the Copy, an unnamed store, and a later use or merge."""
from dataclasses import replace

from observe_case import Trial, only, summary
from rv3_link_copies import copies
from rv3_observe import READS, LEND


def inspect(f, o, index):
    x = Trial(copies, f, o, index)
    b = x.b
    n = x.claim[0][0]
    read = b.events[n]
    p = read["place"]
    l = p["local"]
    i = only(b.peers(read["at"], "Assignment"))
    w = b.events[i]
    to = w["place"]["local"]
    target = x.claim[1][0][0]
    m = x.d.marks[target]
    x.detach(0)
    for edit in (dict(role="title"), dict(end=m.line + 1), dict(endpoints=(None, None))):
        x.reject([(x.d.marks, target, replace(m, **edit))], next(iter(edit)))
    # One source copy, selected uniquely in both styles.
    for style in (0, 1):
        words = list(m.words)
        words[style] += " " + words[style]
        x.reject([(x.d.marks, target, replace(m, words=words))], "duplicate words")
        words = list(m.words)
        old = "copies the" if style == 0 else "opy from"
        words[style] = words[style].replace(old, "moves the" if style == 0 else "ut from")
        assert words != list(m.words)
        x.reject([(x.d.marks, target, replace(m, words=words))], "wrong action")
    x.reject([(x.d.hir, "use", [])], "missing use")
    x.reject([(x.d.hir, "use", x.d.hir["use"] * 2)], "nonunique source use")
    x.reject([(b.site(i), "callsite", [0, 1])], "wrong callsite")
    x.reject([(b.v[l], "guard_ref", True)], "guard proxy")
    x.reject([(b.v[l], "copy_type", False)], "noncopy binding")
    x.reject([(b.v[to], "user", True)], "visible store")
    x.reject([(b.v[to], "ty", "wrong")], "scratch type")
    x.reject([(b.v[to], "copy_type", False)], "noncopy temporary")
    x.change(n, "move_out", [0])
    x.change(n, "op", "Cast")
    x.change(n, "ordinal", 1)
    x.change(n, "copy_type", False)
    x.change(n, "type", "wrong")
    x.change(n, "place", dict(local=l, projection=["deref"]))
    x.change(i, "place", p)
    x.change(i, "type", "wrong")
    x.change(i, "constant", True)
    x.change(i, "op", "Cast")
    # Additional evidence for the temporary. A changed origin or
    # missing consumer blocks its store while the source remains a Copy.
    if index == i:
        x.reject([(b.v[to]["source"], "span", [0, 1])], "different temporary")
        later = [j for j in b.users[to] if b.events[j]["k"] in READS | LEND]
        assert later and all(j not in x.claim[0] for j in later)
        edits = [(only(e for e in x.raw["events"] if e == b.events[j]), "place", p) for j in later]
        x.reject(edits, "lost temporary readers")
    return x


inspect("adapter_loops_on_mut_1066", 9, 50).wording("each pass", "every exit")
inspect("index_assign_through_ref", 3, 38)
inspect("p4_indexed_holders", 6, 29)
inspect("cast_let_binding", 3, 28).wording("is false", "is true")
inspect("constructor_articles_1950", 4, 15).wording("one.", "two.")
inspect("combos/closure_coerces_to_fn_ptr_only_when_capturing_nothing", 5, 2)
guard = inspect("arm_join_boundaries_1966", 12, 12)
guard.wording("Some arm", "None arm")
guard.reject([(guard.d.hir, "guard", [])], "removed guard")
inspect("edition2024/scrutinee_temp_split_chain_1386", 5, 6).wording("Ok arm", "Err arm")
inspect("combos/btree_prune_one_child_drop_flag", 16, 22).wording("Split arm", "Empty arm")
inspect("loop_break_destructure_init_1396", 12, 17).wording("is false", "is true")
inspect("arm_binding_value_1327", 7, 27).wording("None arm", "Some arm")
merge = inspect("aggregate_operand_loans_1657", 31, 19)
merge.wording("flag is true", "flag is false")
assert merge.claim[0] == (19,) and not merge.b.reasons[18]
inspect("assign_branch_keeps_ref_1430", 3, 48).wording("else branch", "then branch")
summary()
