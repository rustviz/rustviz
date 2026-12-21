"""Opt in only when a visible caption actually bounds an unnamed borrow."""
from rv3_cut_early import early
from rv3_cut_outcomes import outcome
from rv3_cut_guards import guard
from rv3_cut_inputs import consistent, input_chain
from rv3_cut_text import receipt
from rv3_cut_results import comparison, discard, result


def record(b, proof, reason, **options):
    if proof:
        ids, hits, via = proof
        if consistent(b, via) and any(not b.rows[j]["rule"] and not b.reasons[j] for j in ids):
            b.record(ids, hits, reason, via=via, **options)


def run(b):
    if not any("borrow" in t.m.words[0] and ("temporary" in t.m.words[0]
               or "guard ends" in t.m.words[0] or "result" in t.m.words[0]
               or "tuples" in t.m.words[0]) for t in b.target):
        return
    for n in b.kind["GuardView"]:
        proof = guard(b, n)
        if proof:
            (_, i, *ends), hits, via = proof
            record(b, ((i, *ends), hits, (n, *via)), "borrow of matched projection until both guard exits")
    for i in b.kind["Borrow"]:
        if b.events[i]["loan"] is None:
            continue
        v = input_chain(b, i)
        if v:
            record(b, receipt(b, v), "loan of temporary through exact call return")
            record(b, result(b, v), "borrowed argument of this exact result arrow")
        else:
            record(b, discard(b, i), "reference discarded by wildcard at its NLL exit")
            record(b, outcome(b, i), "temporary loan across a method and the tested result")
        record(b, early(b, i, v), "borrow of constructed temporary before later drop")
    for j in b.kind["CallResult"]:
        record(b, comparison(b, j), "both tuples borrowed for the returned comparison", unbound="arrow")
    from rv3_cut_pairs import pairs
    for maker, ids, hits, via in pairs(b):
        if consistent(b, via) and any(not b.rows[j]["rule"] and not b.reasons[j] for j in ids):
            b.record(ids, hits, "two temporary inputs identified by their distinct consumer roles",
                     via=via, temporary_inputs=maker)
