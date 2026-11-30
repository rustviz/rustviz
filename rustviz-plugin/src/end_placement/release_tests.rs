use super::*;
use crate::end_placement::boundary_tests::{compile_fixture, visit_fixture};
use crate::end_placement::{endpoints, templates_in};
use rustc_middle::ty::TyCtxt;

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fork_release_marks_1884.rs");

struct Check {
  body: &'static str,
  verify: for<'tcx> fn(&mut ExprVisitor<'_, 'tcx>, &BodyFacts),
}

impl rustc_driver::Callbacks for Check {
  fn config(&mut self, config: &mut rustc_interface::Config) {
    config.override_queries = Some(rustc_utils::mir::borrowck_facts::override_queries);
  }

  fn after_analysis<'tcx>(&mut self, _: &rustc_interface::interface::Compiler, tcx: TyCtxt<'tcx>)
    -> rustc_driver::Compilation
  {
    visit_fixture(tcx, FIXTURE, self.body, |_| {}, self.verify);
    rustc_driver::Compilation::Stop
  }
}

fn check(body: &'static str, verify: for<'tcx> fn(&mut ExprVisitor<'_, 'tcx>, &BodyFacts)) {
  compile_fixture(FIXTURE, &mut Check { body, verify });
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
    assert!(!title.contains("borrow of") && !title.contains("If "), "{title}");
    for lender in ["x", "y"] {
      assert!(ends.iter().any(|(_, e, _)| matches!(
        e, ExternalEvent::MutableDie { from: ResourceTy::Anonymous, to, .. } if to.name() == lender
      )));
    }
  });
}

#[test]
fn reborrow_releases_the_reference_column() {
  check("reborrow", |visitor, facts| {
    for row in [51, 52] {
      let edge = release_at(facts, row, "*m").occurrence;
      let ends = marks(visitor, edge);
      assert!(ends.iter().any(|(_, e, _)| matches!(
        e, ExternalEvent::MutableDie { to: ResourceTy::Deref(rap), .. } if rap.name() == "m"
      )), "child ends on each edge of its reborrow of *m");
    }
  });
}
