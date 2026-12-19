"""A single source copy cannot stand in for paired delivery receipts."""
from dataclasses import replace

from observe_case import Trial, summary
from rv3_link_copies import copies
from rv3_link_elements import vector_inputs
from rv3_link_replacements import whole_replacements
from rv3_members import members
from rv3_products import products


def deliveries(b):
    products(b)
    members(b)
    whole_replacements(b)
    vector_inputs(b)
    copies(b)


def verify(name, owner, n):
    x = Trial(deliveries, name, owner, n)
    ids, refs, reason = x.claim
    assert reason in {
        "named product slot with identified copy input",
        "payload of a replacement variant",
        "aggregate argument with every supplied slot",
        "named copy into vector element",
        "staged assignment with identified copy input",
    }
    for pos, (t, *spans) in enumerate(refs):
        x.detach(pos)
        m = x.d.marks[t]
        for style, (first, count) in enumerate(spans):
            assert count == 1
            clause = x.b.by_target[t].words[style][first][1]
            words = list(m.words)
            assert clause in words[style]
            words[style] = words[style].replace(clause, "Unrelated receipt.")
            x.reject([(x.d.marks, t, replace(m, words=words))], "wording " + str(style))
    x.change(n, "place", dict(local=0, projection=[]))


for case in [
    ("basic_match", 9, 11),
    ("basic_match3", 17, 27),
    ("basic_match4", 17, 11),
    ("constructor_provenance_st2", 9, 69),
    ("constructor_provenance_st2", 9, 71),
    ("copy_sources_and_returns", 14, 28),
    ("ctor_payload_copy_866", 15, 2),
    ("ctor_payload_copy_866", 15, 7),
    ("downgraded_ref_into_holder_1570", 8, 7),
    ("inline_exit_nested_body", 3, 7),
    ("known_bugs/1732_stored_loan_kinds", 8, 13),
    ("known_bugs/1732_stored_loan_kinds", 10, 12),
    ("known_bugs/1823_shared_ref_of_mut_hedge", 10, 90),
    ("p4_join_review", 6, 30),
    ("p4_join_review", 6, 32),
    ("reassign_same_loan_1497_1517", 3, 4),
    ("reassign_same_loan_1497_1517", 4, 14),
    ("rv3_facts_review_1854", 41, 6),
    ("rv3_facts_untracked_loans", 13, 211),
    ("rv3_issues/1663_holder_in_holder_mut_loan", 3, 8),
    ("rv3_issues/1732_extend_mixed_tuple", 3, 13),
    ("rv3_issues/1732_ref_to_one_of_two_holders", 5, 16),
    ("self_assign_1021", 9, 6),
    ("tuple_elem_holder_1454", 3, 206),
    ("unwind_paths_1884", 8, 4),
    ("vec_element_evaluation_1682", 3, 152),
]:
    verify(*case)
summary()
