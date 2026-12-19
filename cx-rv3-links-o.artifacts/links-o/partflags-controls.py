"""Check the entire flagged destruction, including each independently necessary dot."""
from observe_case import Trial, only, replace, summary
from rv3_link_o_partflags import run
from rv3_link_o_replaced import writer
from rv3_words import clauses


def check(program, owner, site, *, runtime=None):
    x = Trial(run, program, owner, site if runtime is None else runtime)
    b = x.b
    l = b.events[site]["place"]["local"]
    runs = list(x.claim[0][1:])
    ns, hits, _ = x.claim
    assert ns == (site, *runs) and len(hits) == 1 + len(runs)
    assert all(b.reasons[n] == b.reasons[site] for n in ns)
    e = b.events[site]
    done = set()
    for j, (pos, a, z) in enumerate(hits):
        m = b.by_target[pos].m
        if pos not in done:
            x.detach(j)
            for attr, value in (("role", "call"), ("endpoints", m.endpoints[::-1]), ("end", m.end + 1)):
                x.reject([(x.d.marks, pos, replace(m, **{attr: value}))], attr)
            done.add(pos)
        for style, (k, length) in enumerate((a, z)):
            clauses0 = list(clauses(m.words[style]))
            for h in range(k, k + length):
                for replacement in ([], ["On this path, " + clauses0[h]],
                                    [clauses0[h].replace(m.column, "unrelated")]):
                    words = list(m.words)
                    words[style] = " ".join([*clauses0[:h], *replacement, *clauses0[h+1:]])
                    x.reject([(x.d.marks, pos, replace(m, words=words))], "one clause " + str(style))
    for tag in ("definition", "binding"):
        x.reject([(b.d.hir, tag, [])], tag)
    for prop in ("drop_live", "tracked", "glue", "glue_paths", "initialized", "absent", "arrivals", "normal"):
        x.change(site, prop, [] if isinstance(e[prop], list) else False)
    x.reject([(b.blocks[e["at"][0]], "real", False)], "unreachable site")
    x.reject([(b.blocks[e["at"][0]], "cleanup", True)], "cleanup site")
    x.reject([(b.site(site), "macros", ["other"])], "origin")
    x.reject([(b.v[l], "needs_drop", False)], "no glue")
    x.reject([(b.v[l], "guard_ref", True)], "guard binding")
    if e["replace"]:
        w = writer(b, site)
        assert w is not None
        x.change(w, "place", dict(local=0, projection=[]))
        x.change(site, "replace", False)
    graph = {r["bb"]: r for r in b.raw["runtime_graph"]}
    for j in runs:
        q = b.events[j]
        node = graph[q["runtime"][0]]
        raw = only(r for r in b.raw["runtime"] if r["runtime"] == q["runtime"])
        for prop, val in (("fields", ["another"]), ("place", e["place"]), ("glue", False)):
            x.reject([(raw, prop, val)], "runtime " + prop)
        x.reject([(node, "op", "goto")], "missing destructor")
        x.reject([(node, "targets", [])], "no successor")
        x.reject([(node, "cleanup", True)], "cleanup block")
        x.reject([(node, "at", [999, 0])], "different site")
        if b.v[l]["ty"].startswith("["):
            x.reject([(raw, "type", "Other")], "element type")
            first = q["place"]["projection"][0]
            if "constant_index" in first:
                idx = first["constant_index"]
                for key, val in (("from_end", True), ("min_length", 999), ("offset", 999)):
                    x.reject([(idx, key, val)], "wrong " + key)
            else:
                x.reject([(first["subslice"], "to", 999)], "array range")
        if q["fields"] and not b.v[l]["ty"].startswith("["):
            m = b.by_target[hits[0][0]].m
            x.reject([(b.d.members, m.binding, {})], "no field names")
        guard = raw["guard"]
        if guard:
            x.reject([(raw, "guard", None)], "lost guard")
            switch = graph[guard["switch"]]
            x.reject([(switch, "op", "drop")], "no flag test")
            x.reject([(switch, "targets", [guard["on"]])], "no bypass")
            x.reject([(switch, "flag", None)], "different switch")
            x.reject([(guard, "off", guard["on"])], "bad bypass")
            x.reject([(guard, "on", guard["off"])], "wrong drop")
            x.reject([(guard, "flag", 0), (switch["flag"], "local", 0)], "user local as flag")
            x.reject([(node, "targets", [guard["switch"]])], "cycle")
            arrivals = [item for v in e["arrivals"] for item in v["parts"]
                        if item["place"] == q["place"] and item["init"]]
            x.reject([(item, "init", False) for item in arrivals], "never initialized")


check("slice_elem_moves_1285", 6, 116)
check("slice_patterns_all_elems_1302", 7, 106, runtime=118)
check("slice_patterns_all_elems_1302", 8, 111)
check("d2_projected_drop_outcomes", 16, 29, runtime=41)
check("edition2024/assignment_replacements_p4", 15, 48)
check("combos/guard_with_slice_pattern_array_move", 3, 53)
check("combos/slice_pat_range_at_bind_with_move", 3, 37, runtime=41)
check("rv3_table_titles_1848", 25, 77)
check("rv3_facts_review_1833", 34, 32, runtime=43)
check("known_bugs/1595_struct_arm_parts_moved", 21, 13, runtime=18)
summary()
