//! A call can have both a written condition and one supplied by expansion.
use super::*;
use rustviz_words::{Case, Event, Fact, Passage};

const FIXTURE: &str = "rare/operands_in_macros";

fn check_calls(body: &'static str, calls: &'static [(&str, &str, bool)]) {
    in_body(FIXTURE, body, move |t| {
        let pic = crate::drawing::project(t).draw(t).unwrap();
        for &(name, method, possible) in calls {
            let column = pic.columns.iter().find(|c| c.slot == var(t, name)).unwrap();
            let mut checked = 0;
            for mark in &column.dots {
                for r in &mark.causes {
                    let Some(sign) = &r.sign else { continue };
                    let Fact::Event { what: Event::Transfer(Passage::Lend { .. }), when, may } = &r.data else {
                        continue;
                    };
                    checked += 1;
                    assert_eq!(sign.name, method, "{body}/{name}");
                    assert!(sign.token.is_some() && r.piece.is_some());
                    assert_eq!(*when, None);
                    assert_eq!(may.possible(), possible, "{body}/{name}: {r:?}");
                    if let Some(fork) = may.witness() {
                        assert_ne!(fork.along[0], fork.along[1]);
                        assert!(fork.source[0] < fork.source[1]);
                        assert!(!fork.entering);
                        for target in fork.along {
                            assert!(t.source.forks.incoming[target].contains(&fork.at));
                        }
                    }
                    let claim = mark.text().words();
                    assert!(claim.contains(method), "{claim}");
                    assert_eq!(claim.contains(" may "), possible, "{claim}");
                }
            }
            assert_eq!(checked, 1, "{body}/{name}");
        }
    });
}

#[test]
fn the_right_operand_of_an_assertion_has_its_own_condition() {
    check_calls("selected", &[
        ("a", "is_empty", false), ("b", "is_empty", false),
        ("c", "is_empty", true), ("d", "is_empty", true), ("e", "len", true),
    ]);
}

#[test]
fn a_hidden_test_only_gates_the_operands_it_encloses() {
    check_calls("independent", &[
        ("a", "is_empty", true), ("b", "is_empty", false),
        ("c", "is_empty", true), ("d", "is_empty", true), ("e", "len", true),
    ]);
    check_calls("arguments", &[
        ("a", "is_empty", false), ("b", "is_empty", false), ("c", "len", true),
        ("d", "len", false), ("e", "len", false),
    ]);
}

#[test]
fn testing_the_result_does_not_reopen_the_selected_arm() {
    for name in ["nested", "split"] {
        check_calls(name, &[("x", "is_empty", false)]);
    }
}

#[test]
fn assignment_after_several_questions_is_certain_given_success() {
    in_body(FIXTURE, "add", |t| {
        let pic = crate::drawing::project(t).draw(t).unwrap();
        let col = pic.columns.iter().find(|c| c.slot == var(t, "value")).unwrap();
        let mut assigned = 0;
        for dot in &col.dots {
            for r in &dot.causes {
                let Fact::Event { what: Event::Store(_), when, may } = &r.data else { continue };
                assert_eq!(*when, Some(Case::Success));
                assert!(!may.possible());
                let lane = t.source.lane_arm(&r.arms, r.at).unwrap();
                assert_eq!(t.source.arms[lane].lane, *when);
                assigned += 1;
            }
        }
        assert_eq!(assigned, 1);
    });
}
