//! Pins on the displayed event, including the path text outside claim spans.
//! Read the rendered attribute, independent of the sidecar's text copy.
use super::{Value, render};

fn tip(panel: &Value, n: usize) -> String {
    let doc = roxmltree::Document::parse(panel["timeline_panel"].as_str().unwrap()).unwrap();
    let html = doc
        .descendants()
        .filter_map(|node| node.attribute("data-tooltip-text"))
        .nth(n)
        .unwrap();
    let mut visible = String::new();
    let mut tag = false;
    for c in html.chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            _ if !tag => visible.push(c),
            _ => (),
        }
    }
    visible
}

fn check(src: &str, expected: &[(usize, &str)], absent: &[(usize, &str)]) -> Value {
    let panel = render(src, true, true, false);
    for &(i, words) in expected {
        let text = tip(&panel, i);
        assert!(text.contains(words), "#{i} missing {words:?} in {text:?}");
    }
    for &(i, words) in absent {
        let text = tip(&panel, i);
        assert!(
            !text.contains(words),
            "#{i} unexpected {words:?} in {text:?}"
        );
    }
    panel
}

#[test]
fn match_variants_preserve_case() {
    check(
        include_str!("cov3f/match_tokens.rs"),
        &[
            (9, "Start of the If arm"),
            (17, "This segment is for the Else arm"),
            (29, "End of the Else arm"),
        ],
        &[(9, "if branch"), (29, "else branch")],
    );
}

#[test]
fn coerced_push_argument() {
    check(
        include_str!("cov3f/pass_projection.rs"),
        &[
            (54, "A shared reference to field 0 of an element of a.0"),
            (54, "push may read it"),
        ],
        &[(54, "or write")],
    );
}

#[test]
fn projected_arguments() {
    check(
        include_str!(
            "../../../../rustviz-plugin/tests/known_bugs/projected_receiver_loans_1898.rs"
        ),
        &[
            (230, "A shared reference"),
            (230, "push may read it"),
            (230, "store this reference in v"),
        ],
        &[(230, "or write"), (230, "A mutable reference")],
    );
}

#[test]
fn projected_access() {
    check(
        include_str!(
            "../../../../rustviz-plugin/tests/known_bugs/projected_receiver_loans_1898.rs"
        ),
        &[
            (107, "Each entry is a shared reference"),
            (106, "Each entry is a shared reference"),
            (225, "use a.0 as a whole"),
            (248, "use b.0 as a whole"),
            (300, "use p.0 as a whole"),
            (336, "use pair.0 as a whole"),
        ],
        &[],
    );
}

#[test]
fn one_element_array() {
    check(
        include_str!(
            "../../../../rustviz-plugin/tests/known_bugs/projected_receiver_loans_1898.rs"
        ),
        &[
            (212, "array containing one tuple"),
            (236, "array containing one tuple"),
            (257, "array containing one tuple"),
            (281, "array containing one tuple"),
            (317, "array containing one tuple"),
        ],
        &[],
    );
}

#[test]
fn guard_overwrites_current_reference() {
    check(
        include_str!("../../../../rustviz-plugin/tests/match_guard_assigns_call_ref_1068.rs"),
        &[
            (290, "r refers to an element of v"),
            (290, "this borrow, which ends at r's last use here"),
            (301, "r refers to an element of v"),
            (301, "kept t and v borrowed"),
            (266, "tracked this loan through r"),
        ],
        &[
            (290, "r refers to v"),
            (301, "r can refer to t"),
            (266, "could refer to it"),
        ],
    );
}

#[test]
fn string_slice_targets() {
    check(
        include_str!("../../../../rustviz-plugin/tests/outlives_bound_1125.rs"),
        &[
            (98, "r1 refers to data within s1"),
            (101, "r1 refers to data within s1"),
            (124, "r3 refers to data within s3"),
            (129, "r3 refers to data within s3"),
        ],
        &[],
    );
}

#[test]
fn aliased_sources() {
    check(
        include_str!("../../../../rustviz-plugin/tests/branch_local_ref_value_1453.rs"),
        &[
            (699, "can refer to s1 or s2"),
            (711, "can refer to s1 or s2"),
            (751, "can refer to s1 or s2"),
        ],
        &[],
    );
}

#[test]
fn reservation_may_be_cancelled() {
    check(
        include_str!("../../../../rustviz-plugin/tests/fub3_reserved_end.rs"),
        &[
            (98, "If push runs, out is passed"),
            (99, "If push runs, out is passed"),
            (
                98,
                "If push runs, out's resource is no longer mutably borrowed. This borrow ends when push returns",
            ),
            (
                99,
                "If push runs, out's resource is no longer mutably borrowed. This borrow ends when push returns",
            ),
            (134, "If push runs at L25"),
        ],
        &[],
    );
}

#[test]
fn following_macro() {
    check(
        include_str!("../../../../rustviz-plugin/tests/known_bugs/call_slot_transfers_1898.rs"),
        &[
            (236, "If the later macro"),
            (246, "If the later macro"),
            (268, "If the later macro"),
            (299, "If the later macro"),
        ],
        &[],
    );
}

#[test]
fn nested_return_bypasses_binding() {
    check(
        include_str!("../../../../rustviz-plugin/tests/exit_return_in_let_if.rs"),
        &[(118, "holds the chosen arm's value")],
        &[(118, "each arm produces")],
    );
}

#[test]
fn guarded_loan_on_fallback() {
    check(
        include_str!("../../../../rustviz-plugin/tests/p4_note_review.rs"),
        &[
            (138, "On the _ path, if the guard x.is_empty() is false"),
            (171, "On the _ path, if the guard x.is_empty() is false"),
        ],
        &[],
    );
}

#[test]
fn alternative_static_slices() {
    check(
        include_str!("../../../../rustviz-plugin/tests/return_static_ref.rs"),
        &[
            (4, "On the If path"),
            (4, "PRIMES"),
            (4, "On the Else path"),
            (4, "ODDS"),
        ],
        &[],
    );
}

#[test]
fn path_before_a_join() {
    check(
        include_str!("../../../../rustviz-plugin/tests/rv3_1969_review.rs"),
        &[(269, "If the borrow at L51 was taken")],
        &[],
    );
}

#[test]
fn first_return_skips_copy() {
    check(
        include_str!("../../../../rustviz-plugin/tests/p4_arm_identity.rs"),
        &[(115, "If a is false: b's value is copied")],
        &[],
    );
}

#[test]
fn reborrow_through_slot() {
    check(
        include_str!("../../../../rustviz-plugin/tests/mut_borrow_of_ref_var_914.rs"),
        &[(73, "s gets a mutable reborrow through gm")],
        &[],
    );
}

#[test]
fn mixed_references_in_extend() {
    check(
        include_str!("../../../../rustviz-plugin/tests/rv3_issues/1732_extend_mixed_tuple.rs"),
        &[
            (22, "first reference is shared and the second is mutable"),
            (37, "first reference is shared and the second is mutable"),
        ],
        &[],
    );
}

#[test]
fn mixed_references_in_vector() {
    check(
        include_str!("../../../../rustviz-plugin/tests/known_bugs/1732_stored_loan_kinds.rs"),
        &[
            (168, "first reference is shared and the second is mutable"),
            (245, "first reference is shared and the second is mutable"),
        ],
        &[],
    );
}

#[test]
fn shared_permission() {
    check(
        include_str!("../../../../rustviz-plugin/tests/rv3_issues/1732_extend_mixed_tuple.rs"),
        &[(20, "can't assign to *r")],
        &[],
    );
}

#[test]
fn slot_is_shared() {
    check(
        include_str!("../../../../rustviz-plugin/tests/known_bugs/1823_shared_ref_of_mut_hedge.rs"),
        &[
            (234, "Each entry is a shared reference"),
            (234, "reference slot p24"),
        ],
        &[],
    );
}

#[test]
fn stored_access() {
    check(
        include_str!("../../../../rustviz-plugin/tests/known_bugs/1732_stored_loan_kinds.rs"),
        &[
            (216, "Each entry is a shared reference"),
            (200, "store takes a mutable reference to j"),
            (200, "entries are shared references"),
            (347, "q still holds its shared reference to t"),
        ],
        &[],
    );
}

#[test]
fn distinct_captures() {
    check(
        include_str!("../../../../rustviz-plugin/tests/closure_in_one_line_arm_1420.rs"),
        &[(84, "captures separate shared references")],
        &[],
    );
}

#[test]
fn conditional_take() {
    check(
        include_str!("../../../../rustviz-plugin/tests/edition2024/if_let_chain_else_borrows.rs"),
        &[
            (76, "take may already have written to y"),
            (79, "take may already have written to y"),
            (80, "take may already have written to y"),
        ],
        &[(76, "changed by take")],
    );
}

#[test]
fn copy_to_join() {
    check(
        include_str!("../../../../rustviz-plugin/tests/branch_local_ref_value_1453.rs"),
        &[(161, "the copy of r this arm supplies to y")],
        &[],
    );
}

#[test]
fn write_through_alias() {
    check(
        include_str!("../../../../rustviz-plugin/tests/copy_write_contract_1966.rs"),
        &[
            (96, "item points to other"),
            (96, "through item updates other"),
        ],
        &[],
    );
}

#[test]
fn separate_path_tests() {
    check(
        include_str!(
            "../../../../rustviz-plugin/tests/edition2024/progen_1968_6607_conditional_shared_end_before_move.rs"
        ),
        &[
            (83, "On the If path"),
            (83, "On the Else path of the later test"),
        ],
        &[(83, "On the If and Else paths")],
    );
}

#[test]
fn single_iteration() {
    check(
        include_str!("../../../../rustviz-plugin/tests/for_tuple_pattern_move.rs"),
        &[
            (44, "if the iterator runs out of items"),
            (45, "The body runs at most once"),
        ],
        &[],
    );
}

#[test]
fn single_pass_binding() {
    check(
        include_str!("../../../../rustviz-plugin/tests/edition2024/while_let_chain_two_sources.rs"),
        &[
            (25, "The body runs at most once"),
            (33, "If the loop test fails after binding b"),
        ],
        &[],
    );
}

#[test]
fn clone_shares_payload() {
    check(
        include_str!("../../../../rustviz-plugin/tests/book/c15_05_rc_strong_count.rs"),
        &[(7, "the payload isn't copied")],
        &[(7, "nothing is copied")],
    );
}

#[test]
fn lifetime_before_individual_paths() {
    let panel = render(
        include_str!("../../../../rustviz-plugin/tests/return_tail_tied_params.rs"),
        true,
        true,
        false,
    );
    let t = tip(&panel, 74);
    assert!(
        t.find("The signature ties").unwrap() < t.find("y stops using").unwrap(),
        "{t}"
    );
}
/// Dropping a companion should fail this contract even if the primary
/// assertion still passes. The independent driver tests each proposition.
#[test]
fn separate_relations_on_the_same_range() {
    for (case, source) in [
        ("alias", include_str!("cov3f/bundle_alias.rs")),
        ("loop", include_str!("cov3f/bundle_loop.rs")),
        ("branch", include_str!("cov3f/bundle_branch.rs")),
        ("call", include_str!("cov3f/bundle_call.rs")),
        ("closure", include_str!("cov3f/bundle_closure.rs")),
        ("swap", include_str!("cov3f/bundle_swap.rs")),
    ] {
        let panel = render(source, true, true, false);
        let records = panel["facts"]["text_claims"]["records"].as_array().unwrap();
        for expected in [
            &["borrow.issue", "borrow.target"][..],
            &["borrow.issue", "borrow.source"],
            &["borrow.issue", "borrow.receiver", "borrow.autoref"],
            &[
                "binding.lent",
                if case == "swap" {
                    "binding.restricted"
                } else {
                    "binding.sharer"
                },
            ],
            &[
                "binding.holds",
                "binding.read",
                "binding.referent",
                "binding.initial",
            ],
            &["binding.bracket", "binding.referent", "binding.initial"],
            &["borrow.origin", "borrow.restriction"],
            &["init.staged", "init.producer"],
            &["binding.drop", "binding.scope", "binding.flag"],
            &["borrow.issue", "format.implicit", "format.retained"],
            &["flow.passed", "format.implicit", "format.retained"],
        ] {
            assert!(
                records.iter().any(|r| {
                    let claims = r["claims"].as_array().unwrap();
                    claims.len() == expected.len()
                        && claims.iter().zip(expected).all(|(c, template)| {
                            c["template"] == *template
                                && c["subject"] == claims[0]["subject"]
                                && c["witness"] == claims[0]["witness"]
                                && (c["oracle"] == "pass"
                                    || case == "loop" && template.starts_with("format."))
                        })
                }),
                "{case} lacks {expected:?}"
            );
        }
    }
}

#[test]
fn interior_mutability_cannot_certify_read_only() {
    let panel = render(include_str!("cov3f/cell_access.rs"), true, true, false);
    let records = panel["facts"]["text_claims"]["records"].as_array().unwrap();
    let edge = records
        .iter()
        .find(|r| r["text"].as_str().unwrap().contains("borrowed by view"))
        .unwrap();
    assert!(!edge["text"].as_str().unwrap().contains("read-only"));
    assert_eq!(edge["claims"].as_array().unwrap().len(), 1);
}

#[test]
fn projection_payload_and_destruction_have_their_own_checks() {
    for (case, source) in [
        ("alias", include_str!("cov3f/leaf_alias.rs")),
        ("loop", include_str!("cov3f/leaf_loop.rs")),
        ("branch", include_str!("cov3f/leaf_branch.rs")),
        ("call", include_str!("cov3f/leaf_call.rs")),
        ("closure", include_str!("cov3f/leaf_closure.rs")),
        ("replace", include_str!("cov3f/leaf_replace.rs")),
    ] {
        let panel = render(source, true, true, false);
        let records = panel["facts"]["text_claims"]["records"].as_array().unwrap();
        for expected in [
            "borrow.projection",
            "borrow.method",
            "borrow.duration",
            "transfer.payload",
            "binding.contents",
            "binding.member",
            "binding.destruction",
        ] {
            assert!(
                records.iter().any(|r| {
                    let claims = r["claims"].as_array().unwrap();
                    claims.len() > 1
                        && claims.iter().skip(1).any(|c| c["template"] == expected)
                        && claims.iter().all(|c| {
                            c["witness"] == claims[0]["witness"]
                                && c["subject"] == claims[0]["subject"]
                                && c["oracle"] == "pass"
                        })
                }),
                "{case} lacks a complete check for {expected}"
            );
        }
    }
}

#[test]
fn initial_borrow_before_reference_move() {
    let panel = render(
        include_str!("../../../../rustviz-plugin/tests/rv3_issues/1764_moved_mut_ref_holder.rs"),
        true,
        true,
        false,
    );
    let t = tip(&panel, 20);
    assert!(
        t.starts_with("p's resource is mutably borrowed by r"),
        "{t}"
    );
}

#[test]
fn each_branch_source_and_permission_has_evidence() {
    for (case, source) in [
        ("alias", include_str!("cov3f/join_alias.rs")),
        ("loop", include_str!("cov3f/join_loop.rs")),
        ("branch", include_str!("cov3f/join_branch.rs")),
        ("call", include_str!("cov3f/join_call.rs")),
        ("closure", include_str!("cov3f/join_closure.rs")),
        ("swap", include_str!("cov3f/join_swap.rs")),
    ] {
        let panel = render(source, true, true, false);
        let records = panel["facts"]["text_claims"]["records"].as_array().unwrap();
        // These are individual captions, even when several are on
        // one dot. Their indices select different MIR operands.
        for caption in [
            "Copy from 55 to element 0 of mixed.",
            "Copy from 91 to element 2 of mixed.",
            "Copy from 37 to field 1 of pair.",
            "Copy from 65 to the Some payload of opt.",
        ] {
            assert!(
                records.iter().any(|r| {
                    let claims = r["claims"].as_array().unwrap();
                    r["text"] == caption
                        && claims.len() == 1
                        && claims[0]["template"] == "binding.install"
                        && claims[0]["oracle"] == "pass"
                }),
                "{case} lacks {caption}"
            );
        }
        let elements = records
            .iter()
            .find(|r| {
                r["text"]
                    .as_str()
                    .unwrap()
                    .starts_with("Copy from 1 to element 0 of digits")
            })
            .unwrap();
        let installs = elements["claims"].as_array().unwrap();
        assert_eq!(installs.len(), 3);
        assert!(
            installs
                .iter()
                .all(|c| c["template"] == "binding.install" && c["oracle"] == "pass")
        );
        if case == "alias" {
            let replacement = records
                .iter()
                .find(|r| {
                    r["text"]
                        .as_str()
                        .unwrap()
                        .starts_with("saved acquires ownership of a new resource")
                })
                .unwrap();
            let pair = replacement["claims"].as_array().unwrap();
            assert_eq!(pair.len(), 2);
            assert_ne!(pair[0]["witness"], pair[1]["witness"]);
            assert!(pair.iter().all(|c| c["oracle"] == "pass"));
        }
        for expected in [
            &["init.staged", "init.producer", "init.source"][..],
            &["init.staged", "init.producer", "init.source", "init.second"],
            &["binding.holds", "binding.read"],
            &["binding.join", "binding.assignment"],
            &["borrow.end", "borrow.source", "borrow.release"],
            &["flow.access", "transfer.write"],
            &["flow.returned", "transfer.result"],
        ] {
            assert!(
                records.iter().any(|r| {
                    let claims = r["claims"].as_array().unwrap();
                    claims.len() == expected.len()
                        && claims.iter().zip(expected).all(|(c, template)| {
                            c["template"] == *template && c["oracle"] == "pass"
                        })
                }),
                "{case} lacks {expected:?}"
            );
        }
    }
}
