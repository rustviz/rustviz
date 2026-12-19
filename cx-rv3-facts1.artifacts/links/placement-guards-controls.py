"""Reject a missing pattern lane and place the numbered drop pair."""
from observe_case import Trial, counts, only, replace, summary
from rv3_destruction import single_runtime
from rv3_end_origins import chain_binding
from rv3_link_numbered import entries, pattern
from rv3_placement import locations


def ledger(b):
    b.prove()


def numbered(f, o, arg, site, run, close):
    # The opt-in API checks placement only. No drop link is created.
    x = Trial(ledger, f, o, arg, expect="incoming value at a numbered parameter")
    b = x.b
    slot = pattern(b, arg)
    target = b.by_target[close]
    m = target.m
    assert {h for h, _ in entries(b, arg, slot)} == {m.handle}
    assert single_runtime(b, site) == run
    points = [(close, [0, 1], [0, 1])]
    pair = (site, run)

    def place(ids=pair, cites=points, via=(arg,), **opts):
        return locations(b, ids, cites, via=via, parameter_drop=arg, **opts)

    hit = place()
    assert hit and hit["anchors"][0]["connection"] == "numbered parameter drop"
    assert hit["anchors"][0]["bindings"] == [(o, b.events[arg]["place"]["local"])]
    assert not locations(b, pair, points, via=[arg])
    assert not locations(b, pair, points, via=[site], parameter_drop=site)
    assert not place(pair[::-1]) and not place((site,)) and not place((arg, run))
    assert not place(cites=points * 2) and not place(via=())
    assert not place(numbered=arg) and not place(signature=arg)
    counts["numbered placement"] += 9
    for attr, bad in (("hit", None), ("role", "arrow"), ("lane", "9876.1"),
                      ("handle", None), ("column", "(parameter 99)"),
                      ("endpoints", (None, None)), ("line", m.line + 1)):
        try:
            target.m = replace(m, **{attr: bad})
            assert not place()
            counts["numbered " + attr] += 1
        finally:
            target.m = m
    for obj, key, val in [(b.d.axes, m.handle, -100), (b.d.hir, "parameter", []),
                          (b.events[run], "guard", True), (b.events[site], "tracked", False),
                          (b.events[run], "place", dict(local=0, projection=[]))]:
        old = obj[key]
        assert old != val
        try:
            obj[key] = val
            assert not place()
            counts["numbered origin"] += 1
        finally:
            obj[key] = old
    print("parameter placement", f, o, arg, site, run, close)


def entry(f, n, stroke, chain, kind):
    x = Trial(ledger, f, 3, n, expect="loan ends in pattern binding")
    target = x.claim[1][0][0]
    m = x.d.marks[target]
    assert bool(chain_binding(x.b, n)) == chain and m.lane == x.d.stroke_lanes[m.id] == stroke
    for lane in ("", "99999.0"):
        x.reject([(x.d.marks, target, replace(m, lane=lane))], "wrong lane at binding")
    x.wording("Some arm", "None arm", 0)
    x.wording(kind + " borrow", "other borrow", 0)


entry("edition2024/progen_1906_1127_06_borrow_kind_mismatch", 22, "6.0", True, "mutable")
entry("geometry_1907/rv3_1907_1127_04_arrow_along_leg", 13, "17.0", False, "immutable")
entry("rv3_issues/1592_match_arm_binding_repoint", 25, "23.0", False, "immutable")
numbered("folded_join_1966", 3, 0, 2, 3, 160)
numbered("param_ref_value_column", 3, 1, 34, 41, 46)
numbered("unbound_param_drop_1243", 6, 1, 7, 13, 22)
numbered("unbound_param_drop_1243", 7, 2, 4, 6, 24)
summary()
