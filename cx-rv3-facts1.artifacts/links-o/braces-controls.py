"""One ordinary brace, separate receipts for all the return histories."""
from observe_case import Trial, replace, summary
from rv3_departures import routes
from rv3_link_branch_ends import decision
from rv3_link_o_braces import run, writer
from rv3_paths import outcomes


def probe(name, body, n, j, other_word, ordinary_word="scope"):
    x = Trial(run, name, body, n)
    b = x.b
    assert x.claim[0] == (n,) and len(x.claim[1]) == 2
    e, f = b.events[n], b.events[j]
    v = e["place"]["local"]
    wrong = dict(local=0, projection=[])
    x.wording(ordinary_word, "elsewhere", 0)
    x.wording(other_word, "another path", 1)
    for pos in {ref[0] for ref in x.claim[1]}:
        ix = next(k for k, hit in enumerate(x.claim[1]) if hit[0] == pos)
        x.detach(ix)
        m = b.d.marks[pos]
        for attr, val in (("endpoints", m.endpoints[::-1]), ("role", "line"), ("end", m.end+1)):
            x.reject([(b.d.marks, pos, replace(m, **{attr: val}))], attr)
        for style in (0, 1):
            for text in ("", m.words[style] + " " + m.words[style]):
                words = list(m.words)
                words[style] = text
                x.reject([(b.d.marks, pos, replace(m, words=words))], "missing or repeated")
    for site in (n, j):
        x.reject([(b.site(site), "ends_slot", 0)], "wrong closing slot")
        x.reject([(b.site(site), "span", [0, 1])], "not this brace")
        x.reject([(b.blocks[b.events[site]["at"][0]], "real", False)], "unreachable")
        x.change(site, "place", wrong)
        x.change(site, "place", dict(local=v, projection=["deref"]))
    x.reject([(b.v[v], "guard_ref", True)], "not a user reference")
    for group in ("body", "definition", "binding"):
        x.reject([(b.d.hir, group, [])], "lost " + group)
    for case in outcomes(b, e["at"][0]):
        k, dest = case[2:4]
        read, assign = decision(b, k, dest)[1]
        x.change(read, "ordinal", 2)
        x.change(read, "copy_type", False)
        x.change(assign, "place", wrong)
        x.reject([(b.blocks[k], "checked_targets", [])], "wrong branch")
    for dep in routes(b.d, b.raw).origins(f["at"]):
        put = writer(b, dep)
        x.change(put, "place", dict(local=v, projection=[]))
        x.reject([(b.site(put), "callsite", [0, 1])], "different exit")
        if dep.residual:
            x.reject([(b.d.hir, "question", [])], "lost question")
            x.reject([(b.blocks[dep.write[0]], "lang", "Other")], "not FromResidual")
            x.change(put, "callee", "another conversion")
        else:
            x.reject([(b.d.hir, "leave", [])], "lost return")


attempt = "known_bugs/1699_try_projected_place"
probe("ctor_payload_copy_866", 15, 104, 49, "None")
probe("edition2024/progen_1906_1127_01_copied_parameter", 6, 481, 487, "L20")
probe("edition2024/progen_1906_2711_39_invalid_state", 3, 72, 73, "L3")
probe("edition2024/rv3_1969_00108", 9, 263, 272, "L21")
probe("exit_maybe_init_1436", 4, 69, 70, "d is true", "d is false")
probe("maybe_init_join_1293", 4, 36, 37, "x is true", "x is false")
probe("maybe_moved_returned_1037", 8, 52, 53, "iterator ends", "x is false")
probe(attempt, 6, 44, 50, "without initializing")
probe(attempt, 6, 46, 52, "L19")
probe(attempt, 14, 61, 72, "L78", "two ? operations succeed")
summary()
