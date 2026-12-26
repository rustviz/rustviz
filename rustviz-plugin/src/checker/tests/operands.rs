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
                    // These are explicit method calls. Whether the
                    // outer expansion evaluates the argument is a
                    // separate question from reaching this call.
                    let [a,b]=sign.token.map(|p|[p.0,p.1]).unwrap();
                    let piece=r.piece.unwrap();
                    assert!(piece.0<=a && a<b && b<=piece.1,"{body}/{name}");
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
        ("c", "is_empty", false), ("d", "is_empty", false), ("e", "len", false),
    ]);
}

#[test]
fn a_written_call_stays_definite_inside_a_macro_argument() {
    check_calls("independent", &[
        ("a", "is_empty", false), ("b", "is_empty", false),
        ("c", "is_empty", false), ("d", "is_empty", false), ("e", "len", false),
    ]);
    check_calls("arguments", &[
        ("a", "is_empty", false), ("b", "is_empty", false), ("c", "len", false),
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

#[test]
fn repeat_array_routes_to_destination() {
    use crate::drawing::{End, What};
    with("crfix2_repeat_array_slot", |t| {
        let pic = crate::drawing::project(t).draw(t).unwrap();
        let s = pic.columns.iter().position(|c| c.slot == var(t, "s")).unwrap();
        let arr = pic.columns.iter().position(|c| c.slot == var(t, "arr")).unwrap();
        assert!(pic.arrows.iter().any(|a| matches!(a.from, End::Dot(c, _) if c == s)
            && matches!(a.to, End::Dot(c, _) if c == arr)
            && matches!(a.what, What::Lend { mutable: false })));
        // Overwriting arr[0] = &t must not end s's borrow held by arr[1] and arr[2].
        let s_loans: Vec<_> = t.borrows.iter().filter(|b| b.place == var(t, "s")).map(|b| b.id).collect();
        assert_eq!(s_loans.len(), 1);
        assert!(t.relations.ends.iter().filter(|e| e.loan == s_loans[0])
            .all(|e| t.graph.nodes[e.at].row == 8));
    });
    in_body("staged_residual_drop_1911", "repeat_array", |t| {
        let pic = crate::drawing::project(t).draw(t).unwrap();
        let rep = pic.columns.iter().position(|c| c.slot == var(t, "repeated")).unwrap();
        assert!(pic.arrows.iter().any(|a| matches!(a.from, End::Dot(c, _) if c == rep)
            && matches!(a.what, What::Move)));
    });
    with("learner/lets_else_mut_row", |t| {
        let pic = crate::drawing::project(t).draw(t).unwrap();
        let dead = pic.columns.iter().position(|c| c.slot == var(t, "dead")).unwrap();
        let board = pic.columns.iter().position(|c| c.slot == var(t, "board")).unwrap();
        assert!(pic.arrows.iter().any(|a| matches!(a.from, End::Dot(c, _) if c == dead)
            && matches!(a.to, End::Dot(c, _) if c == board)
            && matches!(a.what, What::Copy)));
    });
}

#[test]
fn projected_hidden_temp_store_routes_to_call() {
    use crate::drawing::{End, What};
    with("vec_macro_moves", |t| {
        let pic = crate::drawing::project(t).draw(t).unwrap();
        for name in ["s", "t", "w", "m"] {
            let col = pic.columns.iter().position(|c| c.slot == var(t, name)).unwrap();
            let arrow = pic.arrows.iter().find(|a| matches!(a.from, End::Dot(c, _) if c == col)
                && matches!(a.to, End::Call(_))
                && matches!(a.what, What::Move));
            assert!(arrow.is_some(), "missing move arrow to vec! for {name}");
            let text = arrow.unwrap().mark.text().words();
            assert!(text.contains("vec!"), "{name}: {text}");
        }
    });
    in_body("vec_macro_moves", "wrap", |t| {
        let pic = crate::drawing::project(t).draw(t).unwrap();
        let q = pic.columns.iter().position(|c| c.slot == var(t, "q")).unwrap();
        assert!(pic.arrows.iter().any(|a| matches!(a.from, End::Dot(c, _) if c == q)
            && matches!(a.to, End::Call(_))
            && matches!(a.what, What::Move)));
    });
    with("assign_branch_holder_1455", |t| {
        let pic = crate::drawing::project(t).draw(t).unwrap();
        let r = pic.columns.iter().position(|c| c.slot == var(t, "r")).unwrap();
        let b = pic.columns.iter().position(|c| c.slot == var(t, "b")).unwrap();
        for (name, col) in [("r", r), ("b", b)] {
            let has = pic.columns[col].dots.iter().any(|d| d.causes.iter().any(|c|
                c.sign.as_ref().is_some_and(|s| s.name == "vec!")));
            assert!(has, "missing vec! borrow sign for {name}");
        }
    });
    // Captured bindings live at projections of the hidden closure environment `_1`,
    // so stores into them must stop at the visible capture rather than routing through `_1`.
    in_body("learner/threads_scope_two_readers", "main::{closure#0}::{closure#1}", |t| {
        let pic = crate::drawing::project(t).draw(t).unwrap();
        let n = pic.columns.iter().position(|c| c.slot == var(t, "n")).unwrap();
        let best = pic.columns.iter().position(|c| c.slot == var(t, "best")).unwrap();
        assert!(pic.arrows.iter().any(|a| matches!(a.from, End::Dot(c, _) if c == n)
            && matches!(a.to, End::Dot(c, _) if c == best)
            && matches!(a.what, What::Copy)));
    });
}

#[test]
fn multi_reader_hidden_temp_fans_out_to_all_destinations() {
    use crate::drawing::{End, What};
    with("learner/slices_pattern_ends_smallest", |t| {
        let pic = crate::drawing::project(t).draw(t).unwrap();
        let names = pic.columns.iter().position(|c| c.slot == var(t, "names")).unwrap();
        let expected = "names is borrowed mutably by first and last.";
        let lender_dot = pic.columns[names].dots.iter()
            .find(|d| d.text().words() == expected)
            .expect("lender dot should tell the single loan once with both holders");
        assert!(lender_dot.text().duplicate_loan_starts().is_empty());
        for target in ["first", "last"] {
            let dst = pic.columns.iter().position(|c| c.slot == var(t, target)).unwrap();
            let arrow = pic.arrows.iter().find(|a| matches!(a.from, End::Dot(c, _) if c == names)
                && matches!(a.to, End::Dot(c, _) if c == dst)
                && matches!(a.what, What::Lend { mutable: true }))
                .unwrap_or_else(|| panic!("missing borrow arrow names->{target}"));
            assert_eq!(arrow.mark.text().words(), expected);
            assert!(pic.columns[dst].dots.iter().any(|d| d.text().words() == expected),
                "holder dot {target} should tell the same single loan");
        }
    });
    with("book/c5_12_dbg_macro", |t| {
        let pic = crate::drawing::project(t).draw(t).unwrap();
        let rect1 = pic.columns.iter().position(|c| c.slot == var(t, "rect1")).unwrap();
        assert!(pic.columns[rect1].dots.iter().any(|d| d.causes.iter().any(|c|
            c.sign.as_ref().is_some_and(|s| s.name == "dbg!"))));
    });
    with("macro_dbg", |t| {
        let pic = crate::drawing::project(t).draw(t).unwrap();
        let b = pic.columns.iter().position(|c| c.slot == var(t, "b")).unwrap();
        let r = pic.columns.iter().position(|c| c.slot == var(t, "r")).unwrap();
        let expected = "b is borrowed immutably by dbg! and r.";
        assert!(pic.columns[b].dots.iter().any(|d| d.text().words() == expected));
        let arrow = pic.arrows.iter().find(|a| matches!(a.from, End::Dot(c, _) if c == b)
            && matches!(a.to, End::Dot(c, _) if c == r)
            && matches!(a.what, What::Lend { mutable: false }))
            .expect("missing borrow arrow b->r");
        assert_eq!(arrow.mark.text().words(), expected);
        assert!(pic.columns[r].dots.iter().any(|d| d.text().words() == expected));
    });
    // Mutually exclusive match arms do not co-occur on one execution path, so
    // the match head must not claim all arms' mutable borrows simultaneously.
    in_body("learner/box_tree_insert", "Tree::insert", |t| {
        let pic = crate::drawing::project(t).draw(t).unwrap();
        let borrow_arrows = pic.arrows.iter().filter(|a|
            matches!(a.what, What::Lend { mutable: true })
                && matches!(a.to, End::Dot(..))
                && t.graph.nodes[a.at].row == 12
        ).count();
        assert_eq!(borrow_arrows, 0, "mutually exclusive arms must not fan out unconditionally");
    });
}
