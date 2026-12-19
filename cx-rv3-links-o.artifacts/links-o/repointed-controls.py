"""Two separate slot versions, accesses and use endings are indispensable."""
from observe_case import Trial, only, replace, summary
from repointed_cases import chronological
from rv3_link_o_repointed import run, version
from rv3_link_branch_ends import decision
from rv3_paths import outcomes
from rv3_words import clauses
from rv3_writes import written


def check(program, owner, first, second):
    x = Trial(run, program, owner, first)
    b = x.b
    ns, hits, _ = x.claim
    assert ns == (first, second) and len(hits) == 2 and b.reasons[first] == b.reasons[second]
    pos = only({t for t, *_ in hits})
    m = b.by_target[pos].m
    l = m.binding.local
    x.detach(0)
    x.wording("current reference", "original reference", 1)
    x.wording("direct use", "indirect use", 0)
    for prop, value in (("endpoints", m.endpoints[::-1]), ("end", m.end + 1), ("role", "call")):
        x.reject([(b.d.marks, pos, replace(m, **{prop: value}))], prop)
    for style in (0, 1):
        seq = list(clauses(m.words[style]))
        a, z = [hit[style+1][0] for hit in hits]
        for k, other in ((a, z), (z, a)):
            for words in ([], [seq[other]], [seq[k], seq[k]], ["On this path, " + seq[k]]):
                values = list(m.words)
                values[style] = " ".join([*seq[:k], *words, *seq[k+1:]])
                x.reject([(b.d.marks, pos, replace(m, words=values))], "single use " + str(style))
        seq[a], seq[z] = seq[z], seq[a]
        values = list(m.words)
        values[style] = " ".join(seq)
        x.reject([(b.d.marks, pos, replace(m, words=values))], "order " + str(style))
    x.reject([(b.d.declared, m.handle, [])], "declaration")
    x.reject([(b.v[l], "arg", True)], "parameter")
    x.reject([(b.v[l], "ref", False)], "not reference")
    x.reject([(b.v[l], "guard_ref", True)], "guard")
    for key in ("binding", "definition"):
        x.reject([(b.d.hir, key, [])], key)
    versions = []
    for n in ns:
        w, sent, j, dest = version(b, n, l)
        versions.append(w)
        op = b.events[j]
        span = tuple(b.site(n)["span"])
        x.change(n, "also_defines", True)
        x.change(n, "place", dict(local=l, projection=["deref"]))
        x.change(w, "op", "Other")
        x.change(w, "type", "&Other")
        x.change(w, "place", dict(local=0, projection=[]))
        if b.events[w]["op"] == "Use":
            x.change(sent, "ordinal", 2)
            x.change(sent, "type", "&Other")
        else:
            x.change(sent, "kind", "Other")
        x.change(j, "place", dict(local=0, projection=[]))
        if op["k"] == "Copy":
            x.change(j, "copy_type", False)
            x.change(j, "ordinal", 1)
        else:
            x.change(j, "kind", "Other")
            x.change(dest, "op", "Use")
            x.change(dest, "type", "&Other")
        x.reject([(b.site(n), "macros", ["other"])], "origin")
        x.reject([(b.d.tokens, m.handle, set(b.d.tokens[m.handle]) - {span})], "use token")
        x.reject([(b.d.hir, "use", [v for v in b.d.hir["use"] if v[:2] != span])], "resolved use")
        x.reject([(b.blocks[b.events[n]["at"][0]], "real", False)], "unreachable")
    assert versions[0] != versions[1]
    edit = written(b, versions[1])
    x.reject([(b.d.hir, "operation", [h for h in b.d.hir["operation"] if h != edit])], "no assignment")
    x.reject([(b.d.hir, "operation", [*b.d.hir["operation"], edit])], "ambiguous assignment")
    start = b.events[first]["at"][0]
    if start != b.events[versions[1]]["at"][0]:
        block = b.blocks[start]
        x.reject([(block, "targets", [*block["targets"], [start, 0]])], "second normal edge")
    for case in outcomes(b, start):
        _, (read, _) = decision(b, *case[2:4])
        x.change(read, "ordinal", 1)


check("fork_release_marks_1884", 6, 16, 32)
check("join_dot_fallback_1612", 5, 17, 31)
if chronological():
    check("nrfix2_twophase_repoint", 7, 127, 138)
check("repoint_review", 7, 31, 56)
check("repoint_review", 23, 29, 47)
check("repoint_between_identical_calls_1668", 3, 8, 25)
check("repoint_occurrences", 4, 27, 50)
check("repoint_review", 6, 47, 66)
check("repoint_review", 9, 26, 70)
check("rv3_issues/1668_repoint_read_oneline", 3, 53, 70)
check("rv3_issues/1742_copy_chain_over_four_c", 3, 9, 32)
check("rv3_issues/1847_join_copied_both_ways", 3, 17, 31)
summary()
