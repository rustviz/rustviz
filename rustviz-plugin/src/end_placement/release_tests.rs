use super::*;
use crate::end_placement::boundary_tests::{compile_fixture, visit_fixture};
use crate::end_placement::{endpoints, templates_in};
use rustc_middle::ty::TyCtxt;

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fork_release_marks_1884.rs");

struct Check {
  fixture: &'static str,
  body: &'static str,
  verify: for<'tcx> fn(&mut ExprVisitor<'_, 'tcx>, &BodyFacts),
}

impl rustc_driver::Callbacks for Check {
  fn config(&mut self, config: &mut rustc_interface::Config) {
    config.override_queries = Some(crate::portable::override_queries);
  }

  fn after_analysis<'tcx>(&mut self, _: &rustc_interface::interface::Compiler, tcx: TyCtxt<'tcx>)
    -> rustc_driver::Compilation
  {
    visit_fixture(tcx, self.fixture, self.body, |_| {}, self.verify);
    rustc_driver::Compilation::Stop
  }
}

fn check(body: &'static str, verify: for<'tcx> fn(&mut ExprVisitor<'_, 'tcx>, &BodyFacts)) {
  compile_fixture(FIXTURE, &mut Check { fixture: FIXTURE, body, verify });
}

fn marks(visitor: &ExprVisitor<'_, '_>, edge: Occurrence) -> Vec<(usize, ExternalEvent, super::super::Path)> {
  let mut marks = Vec::new();
  templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut marks);
  marks.retain(|(_, event, _)| visitor.row_layout.arm_end_occurrences.get(&event.get_id()) == Some(&edge));
  marks
}

fn release_at<'a>(facts: &'a BodyFacts, row: usize, lender: &str) -> &'a crate::facts::Ev {
  facts.rows.iter().find(|r| r.line == row).unwrap().facts.iter()
    .find(|e| matches!(e.fact, Fact::BorrowEnd { lender: ref l, .. } if l == lender)).unwrap()
}

fn entry(facts: &BodyFacts, edge: Occurrence) -> crate::facts::SourceArm {
  facts.entered(edge.at, edge.successor).expect("the compiler edge enters the arm")
}

#[test]
fn leg_includes_both_release_columns() {
  check("switch_edge", |visitor, facts| {
    let edge = release_at(facts, 7, "x").occurrence;
    let source = entry(facts, edge);
    let branch = visitor.preprocessed_events.iter().find_map(|(_, e)| match e {
      ExternalEvent::Branch { branches, live_vars, .. } if branches.iter().any(|a| a.source == Some(source)) =>
        Some((branches, live_vars)),
      _ => None,
    }).unwrap();
    for column in ["r", "x"] {
      let local = *facts.bindings.locals.iter().find(|(_, name)| name.as_str() == column).unwrap().0;
      let rap = &visitor.raps.place(local, column).unwrap().rap;
      assert!(branch.1.contains(rap), "{column} needs a leg at the release");
    }
  });
}

#[test]
fn switch_edge_has_one_mark_at_entry_on_each_column() {
  check("switch_edge", |visitor, facts| {
    let edge = release_at(facts, 7, "x").occurrence;
    let arm = entry(facts, edge);
    assert_eq!(arm.index, 1);
    let releases = marks(visitor, edge);
    assert_eq!(releases.len(), 2, "two marks bound to the else edge");
    assert!(releases.iter().all(|(row, _, path)| *row == 9 && path.last().is_some_and(|(_, a)| *a == arm.index)));
    assert!(releases.iter().any(|(_, e, _)| matches!(e, ExternalEvent::RefDie { from, .. } if from.name() == "r")));
    assert!(releases.iter().any(|(_, e, _)| matches!(e, ExternalEvent::MutableDie { to, .. } if to.name() == "x")));
  });
}

#[test]
fn in_arm_end_precedes_later_same_row_lend() {
  check("same_row", |visitor, facts| {
    let edge = release_at(facts, 19, "x").occurrence;
    let releases = marks(visitor, edge);
    let (_, event, path) = releases.iter().find(|(_, e, _)| matches!(
      e, ExternalEvent::MutableDie { to, .. } if to.name() == "x"
    )).expect("the first call releases x");
    let events = events_at(visitor.preprocessed_events, path).unwrap();
    let release = events.iter().position(|(_, e)| e.get_id() == event.get_id()).unwrap();
    let lend = events.iter().position(|(row, e)| *row == 19 && matches!(
      e, ExternalEvent::MutableBorrow { from, to, .. } if from.name() == "y" && to.name() == "r"
    )).expect("the later store lends y on the same row");
    assert!(release < lend);
  });
}

#[test]
fn arm_loan_is_released_only_on_its_own_occurrence() {
  check("same_row", |visitor, facts| {
    let edge = release_at(facts, 19, "y");
    let Fact::BorrowEnd { loan, .. } = edge.fact else { unreachable!() };
    let mut events = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut events);
    let ends: Vec<_> = events.iter().filter(|(_, event, _)| visitor.end_loans.get(&event.get_id())
      .is_some_and(|loans| loans.contains(&loan))).collect();
    assert_eq!(ends.iter().filter(|(_, e, _)| visitor.row_layout.arm_end_occurrences.get(&e.get_id())
      == Some(&edge.occurrence)).count(), 2, "one holder and one lender at the release edge");
    assert!(ends.iter().all(|(row, e, path)| *row == 19 && path.last().is_some_and(|(_, arm)| *arm == 0)
      && visitor.row_layout.arm_end_occurrences.contains_key(&e.get_id())));
  });
}

#[test]
fn reaching_holder_gets_the_end_after_a_transfer() {
  check("handoff", |visitor, facts| {
    let edge = release_at(facts, 31, "x");
    assert!(edge.holder_proofs.iter().all(|p| p.slot.name == "next" && p.definition.is_some()));
    let ends = marks(visitor, edge.occurrence);
    assert_eq!(ends.len(), 2);
    assert!(ends.iter().any(|(_, e, _)| matches!(e, ExternalEvent::RefDie { from, .. } if from.name() == "next")));
    assert!(ends.iter().all(|(_, e, _)| endpoints(e).0.name() != "r"));
  });
}

#[test]
fn alternative_definitions_share_one_holder_mark() {
  check("alternatives", |visitor, facts| {
    let x = release_at(facts, 42, "x");
    let y = release_at(facts, 42, "y");
    assert_eq!(x.occurrence, y.occurrence);
    assert_ne!(x.holder_proofs[0].definition, y.holder_proofs[0].definition);
    let ends = marks(visitor, x.occurrence);
    assert_eq!(ends.len(), 3);
    let mut holders = ends.iter().filter(|(_, e, _)| matches!(e, ExternalEvent::RefDie { .. }));
    let (_, holder, _) = holders.next().expect("expected one holder mark");
    assert!(holders.next().is_none());
    let title = &visitor.row_layout.holder_handoff_titles[&holder.get_id()];
    assert!(!title.contains("borrow of"), "{title}");
    for lender in ["x", "y"] {
      let (_, arrow, _) = ends.iter().find(|(_, e, _)| matches!(
        e, ExternalEvent::MutableDie { to, .. } if to.name() == lender
      )).expect("one lender release for each argument history");
      let (from, _) = endpoints(arrow);
      assert_eq!(from.name(), "r");
      let title = &visitor.row_layout.fork_arrow_titles[&arrow.get_id()];
      let place = styled_name_html(lender);
      assert!(title.contains(&conditional_loan_end("r", &place, "mutable")), "{title}");
    }
  });
}

#[test]
fn deref_lender_releases_on_the_reference_column() {
  check("reborrow", |visitor, facts| {
    for row in [51, 52] {
      let edge = release_at(facts, row, "*m");
      let Fact::BorrowEnd { loan, .. } = edge.fact else { unreachable!() };
      let info = facts.loans.iter().find(|info| info.loan == loan).unwrap();
      let lender = visitor.release_lender(facts, info);
      assert!(matches!(lender, Some(ResourceTy::Deref(rap)) if rap.ref_local() == info.lender_local));
      assert!(visitor.release_owners.releases(loan), "the projected lender uses Releases");
      let releases = marks(visitor, edge.occurrence);
      assert_eq!(releases.iter().filter(|(_, e, _)| matches!(e,
        ExternalEvent::MutableDie { to: ResourceTy::Deref(rap), .. } if rap.name() == "m"
      )).count(), 1);
    }
  });
}

#[test]
fn caller_lender_has_only_a_holder_mark_on_each_edge() {
  check("caller_lender", |visitor, facts| {
    let info = facts.loans.iter().find(|loan| loan.source == crate::facts::schema::LoanSource::Caller).unwrap();
    assert!(visitor.release_owners.releases(info.loan), "the caller loan uses Releases");
    let ends: Vec<_> = visitor.reference_effects.ends(info.loan).filter(|end| end.release).collect();
    assert_eq!(ends.len(), 2, "the skipped arm and the call return each end the loan");
    for end in ends {
      let releases = marks(visitor, end.fact.occurrence);
      let [(_, mark, path)] = releases.as_slice() else { panic!("expected just the holder mark"); };
      assert!(matches!(mark, ExternalEvent::MutableDie { from, to: ResourceTy::Caller, .. } if from.name() == "m"));
      assert!(!path.is_empty());
    }
  });
}

#[test]
fn field_lender_releases_only_the_borrowed_field() {
  check("field_lender", |visitor, facts| {
    let info = facts.loans.iter().find(|loan| loan.direct_holders.iter().any(|slot| loan.place_wording(slot) == Some("child"))).unwrap();
    assert!(visitor.release_owners.releases(info.loan), "the field lender uses Releases");
    let ends: Vec<_> = visitor.reference_effects.ends(info.loan).filter(|end| end.release).collect();
    assert_eq!(ends.len(), 2);
    for end in ends {
      let releases = marks(visitor, end.fact.occurrence);
      let (_, mark, _) = releases.iter().find(|(_, e, _)| matches!(e,
        ExternalEvent::MutableDie { to: ResourceTy::Deref(rap), .. } if rap.name() == "m"
      )).expect("the projected lender releases on the reference column");
      let title = &visitor.row_layout.fork_arrow_titles[&mark.get_id()];
      assert!(title.contains(".left"), "{title}");
    }
  });
}

#[test]
fn stored_call_tags_the_outer_holder_return() {
  let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/arm_local_lender_outer_holder_1498.rs");
  compile_fixture(fixture, &mut Check { fixture, body: "match_binding", verify: |visitor, facts| {
    let (call, loan) = facts.call_relationships.calls.iter().find_map(|call| {
      let receiver = call.holders.as_ref()?.receiver.as_ref()?;
      let [operand] = receiver.loans.as_slice() else { return None; };
      receiver.stored_arguments.contains(&operand.argument).then_some((call, operand.loan))
    }).expect("the normal push takes a reference derived from the pattern binding");
    assert!(visitor.reference_effects.ends(loan).any(|end| end.release && end.fact.occurrence.at == call.location));
    let mut events = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut events);
    assert!(events.iter().any(|(_, event, path)| {
      let (from, to) = endpoints(event);
      from.name() == "vr" && to.name() == "x2" && !path.is_empty()
        && visitor.end_loans.get(&event.get_id()).is_some_and(|loans| loans == &[loan])
    }));
  } });
}

#[test]
fn holder_end_names_continuing_copies_and_leaves_the_lender_alone() {
  check("shared_copies", |visitor, facts| {
    let edge = facts.rows.iter().flat_map(|row| &row.facts).find(|fact|
      matches!(&fact.fact, Fact::HoldEnd { holder, .. } if holder == "r")
        && facts.entered(fact.occurrence.at, fact.occurrence.successor).is_some()
    ).expect("the selected edge stops counting r and both copies remain in use");
    let ends = marks(visitor, edge.occurrence);
    let [(_, event, _)] = ends.as_slice() else { panic!("expected one holder mark on the edge"); };
    assert!(matches!(event, ExternalEvent::RefDie { from, .. } if from.name() == "r"));
    let first = styled_name_html("first");
    let second = styled_name_html("second");
    let title = &visitor.row_layout.holder_handoff_titles[&event.get_id()];
    assert!(title.contains(&format!("{first} and {second} still keep the borrow live.")), "{title}");
    assert!(!title.contains("borrow ends"), "{title}");
  });
}

#[test]
fn straight_repoint_releases_the_old_lender_at_the_call_edge() {
  for body in ["straight_repoint", "loop_body_repoint"] {
    check(body, |visitor, facts| {
      let (row, edge) = facts.rows.iter().flat_map(|row| row.facts.iter().map(move |fact| (row.line, fact)))
        .find(|(_, fact)| matches!(&fact.fact, Fact::BorrowEnd { lender, holder, .. } if lender == "x" && holder == "r"))
        .expect("r's last use of its original loan is the call before the store");
      let (at, successor) = (edge.occurrence.at, edge.occurrence.successor.unwrap());
      assert!(matches!(&visitor.mir_body[at.block].terminator().kind,
        TerminatorKind::Call { target: Some(target), .. } if target.start_location() == successor));
      let ends = marks(visitor, edge.occurrence);
      assert_eq!(ends.iter().filter(|(line, event, _)| *line == row && matches!(event,
        ExternalEvent::MutableDie { to, .. } if to.name() == "x")).count(), 1);
    });
  }
}

#[test]
fn replacement_drop_releases_the_lender_on_each_destructor_edge() {
  let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/rv3_issues/1778_drop_holder_moved_in_rhs.rs");
  compile_fixture(fixture, &mut Check { fixture, body: "main", verify: |visitor, facts| {
    let loans = facts.reassign_drop_loans.values().flatten().copied().collect::<BTreeSet<_>>();
    let ends = facts.rows.iter().flat_map(|row| &row.facts).filter(|fact|
      matches!(&fact.fact, Fact::BorrowEnd { loan, lender, .. } if lender == "b" && loans.contains(loan))
    ).collect::<Vec<_>>();
    assert_eq!(ends.len(), 2, "explicit drop and replacement drop");
    for end in ends {
      let releases = marks(visitor, end.occurrence);
      let [(_, mark, _)] = releases.as_slice() else { panic!("expected one occurrence-bound lender mark"); };
      assert!(matches!(mark, ExternalEvent::StaticDie { from: ResourceTy::Anonymous, to, .. } if to.name() == "b"));
      let title = &visitor.row_layout.dropped_field_loans[&mark.get_id()];
      assert_eq!(title.field, "h.0");
      assert_eq!(title.replacement.is_some(), matches!(
        visitor.mir_body[end.occurrence.at.block].terminator().kind, TerminatorKind::Drop { .. }));
    }
  } });
}

#[test]
fn projected_copy_end_identifies_the_newly_installed_holder() {
  let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/edition2024/progen_1968_6607_projected_copy_release.rs");
  compile_fixture(fixture, &mut Check { fixture, body: "main", verify: |visitor, facts| {
    let fact = facts.rows.iter().flat_map(|row| &row.facts).find(|fact|
      matches!(&fact.fact, Fact::BorrowEnd { lender, .. } if lender == "s2")
      && fact.end_places.len() == 2
    ).expect("the projection and its new local copy share the loan-end occurrence");
    let Fact::BorrowEnd { loan, .. } = fact.fact else { unreachable!() };
    let boundary = visitor.reference_effects.ends(loan).find(|end| end.fact.occurrence == fact.occurrence).unwrap();
    let candidates = visitor.release_holders(facts, boundary);
    let installed: Vec<_> = candidates.values().filter(|(evidence, _)| *evidence == HolderEvidence::Installed).collect();
    let [(_, holder)] = installed.as_slice() else { panic!("exactly one slot receives the loan"); };
    assert_eq!(holder.name(), "r");
    // The projected holder `h.r` qualifies as an outer holder (#1884 r48).
    assert!(visitor.release_owners.releases(loan));
  } });
}

fn outer_class(visitor: &ExprVisitor<'_, '_>, loan: usize) -> Option<super::super::owner::OuterLender> {
  match visitor.release_owners.get(loan) {
    super::super::Owner::Releases(ReleaseClass::OuterReference(lender)) => Some(lender),
    _ => None,
  }
}

#[test]
fn field_holder_releases_on_the_field_column() {
  // Rustc accepts `s.push` on the else leg: `h.r` is not used again, so
  // the loan ends on the switch edge. On the then leg it ends after `read`.
  check("field_holder", |visitor, facts| {
    let info = facts.loans.iter().find(|loan| loan.direct_holders.iter().any(|slot| loan.place_wording(slot) == Some("h.r"))).unwrap();
    assert_eq!(outer_class(visitor, info.loan), Some(super::super::owner::OuterLender::Local));
    let ends: Vec<_> = visitor.reference_effects.ends(info.loan).filter(|end| end.release).collect();
    assert_eq!(ends.len(), 2, "the else edge and read's return each end the loan");
    for end in ends {
      let releases = marks(visitor, end.fact.occurrence);
      assert_eq!(releases.iter().filter(|(_, e, _)| matches!(e,
        ExternalEvent::RefDie { from: ResourceTy::Value(rap), .. } if rap.name() == "h.r")).count(), 1);
      assert_eq!(releases.iter().filter(|(_, e, _)| matches!(e,
        ExternalEvent::StaticDie { to, .. } if to.name() == "s")).count(), 1);
    }
  });
}

#[test]
fn stored_receiver_holds_the_pushed_reference() {
  // `vr.push(x2.as_str())` stores the reference in `vr`; the loan of `x2`
  // ends on push's normal return, where `vr` stops carrying it.
  let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/arm_local_lender_outer_holder_1498.rs");
  compile_fixture(fixture, &mut Check { fixture, body: "match_binding", verify: |visitor, facts| {
    let call = facts.call_relationships.calls.iter().find(|call|
      call.holders.as_ref().is_some_and(|holders| holders.receiver.is_some())).unwrap();
    let loan = call.holders.as_ref().unwrap().receiver.as_ref().unwrap().loans[0].loan;
    assert_eq!(outer_class(visitor, loan), Some(super::super::owner::OuterLender::Local));
    let end = visitor.reference_effects.ends(loan).find(|end| end.release && end.fact.occurrence.at == call.location).unwrap();
    let releases = marks(visitor, end.fact.occurrence);
    assert!(releases.iter().any(|(_, e, _)| matches!(e, ExternalEvent::RefDie { from, .. } if from.name() == "vr")), "{releases:?}");
    assert!(releases.iter().any(|(_, e, _)| matches!(e, ExternalEvent::StaticDie { to, .. } if to.name() == "x2")), "{releases:?}");
  } });
}

#[test]
fn extended_temporary_lends_from_its_column() {
  // `let r = &String::from("b");` extends the temporary to the end of `g`.
  // The loan ends where `r` is last used on each leg, on the temporary's column.
  let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/let_temp_dropped_at_panic.rs");
  compile_fixture(fixture, &mut Check { fixture, body: "g", verify: |visitor, facts| {
    let info = facts.loans.iter().find(|loan| loan.direct_holders.iter().any(|slot| loan.place_wording(slot) == Some("r"))).unwrap();
    assert_eq!(outer_class(visitor, info.loan), Some(super::super::owner::OuterLender::Temporary));
    let lender = visitor.release_lender(facts, info).expect("the temporary has a column");
    assert!(lender.name().starts_with("(temporary"), "{}", lender.name());
    let end = visitor.reference_effects.ends(info.loan).find(|end| end.release).unwrap();
    let releases = marks(visitor, end.fact.occurrence);
    assert!(releases.iter().any(|(_, e, _)| matches!(e, ExternalEvent::StaticDie { to, .. } if *to == lender)), "{releases:?}");
  } });
}

#[test]
fn box_payload_lender_releases_the_box_column() {
  // The closure captures `*b` by shared reference. Calling it in the else
  // arm is the loan's last use; the then arm ends it on entry.
  let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/loan_returned_in_one_arm_1417.rs");
  compile_fixture(fixture, &mut Check { fixture, body: "closure_called_in_else", verify: |visitor, facts| {
    let info = facts.loans.iter().find(|loan| loan.direct_holders.iter().any(|slot| loan.place_wording(slot) == Some("c"))
      || loan.holders.iter().any(|slot| loan.place_wording(slot) == Some("c"))).unwrap();
    assert_eq!(outer_class(visitor, info.loan), Some(super::super::owner::OuterLender::Projected));
    assert!(matches!(visitor.release_lender(facts, info), Some(ResourceTy::Value(rap)) if rap.name() == "b"));
    for end in visitor.reference_effects.ends(info.loan).filter(|end| end.release) {
      let releases = marks(visitor, end.fact.occurrence);
      assert_eq!(releases.iter().filter(|(_, e, _)| matches!(e, ExternalEvent::StaticDie { to, .. } if to.name() == "b")).count(), 1,
        "{releases:?}");
    }
  } });
}

fn fixture_check(path: &'static str, body: &'static str, verify: for<'tcx> fn(&mut ExprVisitor<'_, 'tcx>, &BodyFacts)) {
  compile_fixture(path, &mut Check { fixture: path, body, verify });
}

#[test]
fn call_result_reference_is_an_outer_holder() {
  // `let x2 = first(&s);` holds s's loan through first's result; borrowck
  // ends it at the else arm's print and at the then arm's start (rustc
  // rejects `downgrade(&mut s)` before x2's last use on the else path).
  fixture_check(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/downgrade_ends_1414.rs"), "in_arm", |visitor, facts| {
    let info = facts.loans.iter().find(|loan| loan.lender == "s" && loan.kind == crate::facts::schema::FactBorrowKind::Shared).unwrap();
    assert!(outer_class(visitor, info.loan).is_some(), "x2 holds the loan by the holds dataflow");
  });
}

#[test]
fn untracked_reborrow_field_is_an_outer_holder() {
  // `h = Holder { r: q }` copies q's reference into h.r through an untracked
  // shared reborrow `&*q`; h.r's place still holds s's loan at each end.
  fixture_check(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/rv3_1935_field_alternatives.rs"), "run", |visitor, facts| {
    let info = facts.loans.iter().find(|loan| loan.lender == "s" && loan.source == crate::facts::schema::LoanSource::Borrow).unwrap();
    assert!(outer_class(visitor, info.loan).is_some());
    assert!(visitor.reference_effects.ends(info.loan).filter(|end| end.release)
      .any(|end| end.fact.end_places.iter().any(|place| place.name == "h.r")), "h.r is named at an end");
  });
}

#[test]
fn copied_caller_loan_gives_back_to_the_parameter() {
  // `let m = s; let o = Some(m); if let Some(x) = o { return x.len(); }`:
  // x holds a copy of the parameter's reference; its last use gives the
  // borrow back to s's column, which the walk drew lending to x.
  fixture_check(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/rv3_facts_review_1854.rs"), "pattern_copy", |visitor, facts| {
    let info = facts.loans.iter().find(|loan| loan.source == crate::facts::schema::LoanSource::Caller).unwrap();
    assert_eq!(outer_class(visitor, info.loan), Some(super::super::owner::OuterLender::Caller));
    let back = visitor.reference_effects.ends(info.loan).filter(|end| end.release).any(|end|
      marks(visitor, end.fact.occurrence).iter().any(|(_, e, _)| matches!(e,
        ExternalEvent::StaticDie { from: ResourceTy::Value(from), to: ResourceTy::Deref(to), .. }
          if from.name() == "x" && to.name() == "s")));
    assert!(back, "x gives s's caller loan back to s");
  });
}

#[test]
fn call_result_on_a_let_chain_failure_side_is_an_outer_holder() {
  // x5 holds v5's loan through Index's result; its release on the
  // let-chain's failure side now has a drawn route (#1966 r49).
  fixture_check(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/edition2024/let_chain_use_before_end_1424.rs"), "chain_in_else_if",
    |visitor, facts| {
      let info = facts.loans.iter().find(|loan| loan.lender.starts_with("v5") && loan.holders.iter().any(|h| loan.place_wording(h) == Some("x5"))).unwrap();
      assert!(outer_class(visitor, info.loan).is_some());
    });
}
