"""The two call results and the normal write are distinct from the old drop."""
from rv3_link_o_returned_writes import proof


def returned_writes(b):
    for i in b.kind["DropSite"]:
        if b.rows[i]["rule"] or not (record := proof(b, i)):
            continue
        drops, writes, via, hits = record
        if any(b.rows[j]["rule"] for j in writes):
            continue
        remaining = [j for j in writes if not b.reasons[j]]
        if remaining:
            fixed = [j for j in writes if b.reasons[j]]
            b.record(remaining, hits, "move into the target of a returned reference",
                     via=[*drops, *via, *fixed], unbound="fn")
    from rv3_link_o_indirect_field import proof as indirect_field
    for i in b.kind["DropSite"]:
        if b.rows[i]["rule"] or not (record := indirect_field(b, i)):
            continue
        drops, writes, via, hits = record
        if not any(b.rows[j]["rule"] or b.reasons[j] for j in writes):
            b.record(writes, hits, "move into a field through an indirect return", via=drops + via)
