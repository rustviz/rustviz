"""Break the two Ref assignments, their inferred regions and the selected call."""
from observe_case import Body, Trial, counts, pointer_targets, replace, summary
from rv3_link_o_reborrowends import exit_call, outcomes, pair, run
from rv3_placement import separate


class Refs(Trial):
    """Perturb an inferred end after inventory so the tested index stays fixed."""

    def fresh(self):
        self.d.departures = {}
        return Body(self.d, self.raw, list(pointer_targets(self.d)))

    def check(self, b, why):
        self.rule(b)
        separate(b)
        assert not b.reasons[self.index], (self.d.name, b.body, self.index, why, b.reasons[self.index])
        counts[why] += 1

    def change(self, n, prop, val):
        b = self.fresh()
        assert b.events[n][prop] != val
        b.events = list(b.events)
        b.events[n] = {**b.events[n], prop: val}
        self.check(b, prop)

    def inferred(self, issue):
        b = self.fresh()
        key = str(issue["region"])
        assert b.raw["inferred"][key]
        b.raw = dict(b.raw, inferred={**b.raw["inferred"], key: ""})
        self.check(b, "missing inferred region")


def probe(name, owner, n, i, change, raw=False):
    reason = ("raw pointer borrow starts and ends with its immediate reborrow" if raw else
              "shared borrow and its immediate reborrow end together on return")
    x = Refs(run, name, owner, n, expect=reason)
    b = x.b
    q, e = b.events[i], b.events[n]
    a, u, j = pair(b, i)
    c, end = exit_call(b, i, u, n)
    r = b.events[u]
    t = x.claim[1][0][0]
    m = b.by_target[t].m
    x.detach(0)
    for old, new in (change, ("and its immutable reborrow", "and an unrelated borrow"),
                     ("reborrow end ", "reborrow continue "), ("borrow of ", "borrow of another ")):
        x.wording(old, new, 0)
    for prop, val in (("end", m.end+1), ("endpoints", m.endpoints[::-1]), ("role", "title")):
        x.reject([(x.d.marks, t, replace(m, **{prop: val}))], prop)
    if m.lane:
        x.reject([(x.d.stroke_lanes, m.id, "other")], "wrong branch")
        x.reject([(x.d.marks, t, replace(m, lane=""))], "path removed")
        (case,) = outcomes(b, e["at"][0])
        x.reject([(b.blocks[case[2]], "checked_targets", [])], "unchecked branch")
        for style in (0, 1):
            words = list(m.words)
            words[style] = "On this path, " + words[style].split(", ", 1)[1]
            x.reject([(x.d.marks, t, replace(m, words=words))], "generic branch")
    for key in ("use", "definition", "address"):
        x.reject([(x.d.hir, key, [])], "no " + key)
    wrong = dict(local=0, projection=[])
    for idx in (i, u):
        x.change(idx, "kind", "Mut")
        x.change(idx, "region", 999999)
        x.change(idx, "store", wrong)
        x.change(idx, "place", wrong)
    for idx in (a, j):
        x.change(idx, "op", "Use")
        x.change(idx, "auto_ref", not b.events[idx]["auto_ref"])
    x.reject([(b.v[q["store"]["local"]], "immutable_ref", False)], "mutable intermediate")
    x.change(u, "loan", 999999)
    x.change(u, "place", dict(local=q["store"]["local"], projection=[]))
    x.change(u, "region", q["region"])
    x.inferred(r)
    x.change(end, "issue", q["at"])
    x.change(end, "region", 999999)
    for idx in (n, end):
        x.change(idx, "successor", [0, 0])
        x.change(idx, "imaginary", True)
        x.change(idx, "place", wrong)
    x.change(c.result, "callee", "other")
    x.change(c.result, "successor", [0, 0])
    x.reject([(c.block, "checked_targets", [])], "unchecked return")
    x.reject([(b.blocks[e["successor"][0]], "real", False)], "imaginary return")
    if c.written:
        x.reject([(x.d.hir, "application", [])], "missing written call")
    else:
        x.reject([(b.site(n), "macros", [])], "wrong expansion")
    if q["fields"]:
        x.change(i, "fields", ["other"])
        x.reject([(x.d.hir, "field", [])], "missing field")
    if raw:
        assert i in x.claim[0]
        x.inferred(q)
        x.reject([(b.v[q["place"]["local"]], "ty", "*const bool")], "wrong pointee")
        for style, old in enumerate(("starts here", "borrowed (immutable)")):
            words = list(m.words)
            words[style] = words[style].replace(old, "changed")
            x.reject([(x.d.marks, t, replace(m, words=words))], "missing initial borrow")
    else:
        x.reject([(b.raw["loans"][e["loan"]], "place", wrong)], "BorrowSet source")
        x.reject([(b.raw, "region_exits", [z for z in b.raw["region_exits"]
                                          if z != [e["successor"], e["loan"]]])], "missing first exit")
        x.reject([(b.raw["indexed"], str(q["region"]), "")], "missing indexed region")
        if q["place"]["projection"] == ["deref", "deref"]:
            x.reject([(b.v[q["place"]["local"]], "ty", "&mut i32")], "no Box")


fork = "edition2024/fork_edge_places_1884"
probe("field_reborrow_param_1538", 6, 61, 2, ("println!", "eprintln!"))
probe("reborrow_explicit_deref_into_call_1332", 14, 59, 6, ("r.name", "r.other"))
probe("two_field_borrow_through_ref_1080", 14, 42, 1, ("self.items", "self.other"))
probe("combos/reborrow_chain_through_nested_box_deref", 3, 32, 17, ("**bb", "*bb"))
probe("combos/reborrow_two_phase_disjoint_vec_push", 7, 25, 5, ("push_str", "push"))
probe("combos/reborrow_in_one_branch_restores_mut_after", 3, 20, 7, ("true", "false"))
probe(fork, 9, 42, 3, ("choose", "other"))
probe(fork, 9, 52, 3, ("else", "then"))
probe("same_dot_reborrow_1888", 6, 92, 38, ("else", "then"))
probe("reference_loan_holders_1862", 8, 29, 5, ("read", "other"))
probe("crfix2_rawptr_len", 3, 6, 5, ("*p", "p"), True)
probe("shapes/cr_p13_unsafe", 3, 13, 12, ("len", "get"), True)
summary()
