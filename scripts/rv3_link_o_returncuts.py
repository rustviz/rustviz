"""Return reborrows and their storage cuts, separate from the earlier Ref."""
from rv3_link_closure_returns import read


def run(b):
    if r := read(b):
        o = r.output
        if r.events[0] != o.issue and not b.reasons[o.issue] and not b.rows[o.issue]["rule"]:
            b.record([o.issue], [r.citation], "reborrow into the closure return slot",
                     via=r.supports(o.issue), returned_capture=r.key)
        if o.cut is not None and not b.reasons[o.cut] and not b.rows[o.cut]["rule"]:
            b.record([o.cut], [r.citation], "return reborrow tracking through a captured temporary",
                     via=r.supports(o.cut), returned_capture=r.key)
    if b.raw["kind"] not in ("Fn", "AssocFn") or not b.v[0]["ref"]:
        return
    from rv3_link_return_evidence import outputs
    from rv3_link_return_sources import ordinary, choice
    for o in outputs(b):
        if o.cut is None or b.reasons[o.cut] or b.rows[o.cut]["rule"]:
            continue
        if found := ordinary(b, o) or choice(b, o):
            hits, via = found
            b.record([o.cut], hits, "local tracking cut on a returned reference",
                     via=list(dict.fromkeys(via)))
            continue
        from rv3_link_return_results import indexes, unwrap
        if found := indexes(b, o) or unwrap(b, o):
            hits, via, placement = found
            b.record([o.cut], hits, "local tracking cut on a returned result",
                     via=list(dict.fromkeys(via)), **placement)
