// The SVG cannot distinguish two releases of the same loan by their MIR
// successor. Inspect the actual placed events before they become column dots.
use super::*;
use rustc_hir::intravisit::Visitor;

struct CheckBoundaries {
  path: &'static str,
  body: &'static str,
  holder: &'static str,
  lender: &'static str,
  // Fact row, drawn row, exit block, normal successor block.
  edges: &'static [(usize, usize, usize, usize)],
  exit_only: Option<usize>,
}

fn visit_fixture<'tcx>(
  tcx: rustc_middle::ty::TyCtxt<'tcx>, path: &str, body: &str,
  prepare: impl FnOnce(&mut crate::facts::BodyFacts),
  verify: impl FnOnce(&mut ExprVisitor<'_, 'tcx>, &crate::facts::BodyFacts),
) {
  let mut facts = crate::facts::collect_crate(tcx, &|_| true);
  let fact = facts.bodies.iter_mut().find(|b| b.func == body).unwrap();
  prepare(fact);
  let id = fact.def_id.expect_local();
  let bwf = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, id);
  let hir = tcx.hir_body_owned_by(id);
  let source: BTreeMap<_, _> = std::fs::read_to_string(path).unwrap().lines()
    .enumerate().map(|(i, l)| (i + 1, l.to_owned())).collect();
  let mut annotated = source.iter().map(|(&i, l)| (i, vec![l.clone()])).collect();
  let mut lines = source.keys().map(|&i| (i, Vec::new())).collect();
  let (mut events, mut owners, mut next, skip) = (Vec::new(), Default::default(), 0, Default::default());
  let mut visitor = ExprVisitor::new(tcx, &bwf.body, hir, bwf, Some(fact), 1, &mut lines, &mut events,
    1, &source, &mut annotated, &mut owners, &mut next, false, &skip);
  visitor.visit_body(hir);
  visitor.emit_borrow_ends();
  verify(&mut visitor, fact);
}

impl rustc_driver::Callbacks for CheckBoundaries {
  fn config(&mut self, config: &mut rustc_interface::Config) {
    config.override_queries = Some(rustc_utils::mir::borrowck_facts::override_queries);
  }

  fn after_analysis<'tcx>(&mut self, _: &rustc_interface::interface::Compiler, tcx: rustc_middle::ty::TyCtxt<'tcx>)
    -> rustc_driver::Compilation {
    visit_fixture(tcx, self.path, self.body, |fact| {
      if let Some(row) = self.exit_only {
        // Rustc supplies the real edge in the arm that returns. Model an
        // explicit exit-route annotation for this event at the fact boundary.
        let edge = fact.rows.iter_mut().find(|r| r.line == row).unwrap().facts.iter_mut().find(|ev|
          matches!(&ev.fact, Fact::BorrowEnd { lender, .. } if lender == self.lender)).unwrap();
        edge.drop_route = crate::facts::DropRoute::ExitOnly;
      }
    }, |visitor, fact| self.verify(visitor, fact));
    rustc_driver::Compilation::Stop
  }
}

impl CheckBoundaries {
  fn verify(&self, visitor: &mut ExprVisitor<'_, '_>, fact: &crate::facts::BodyFacts) {
    let switches = visitor.branch_switches();
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    for &(fact_row, row, bb, successor) in self.edges {
      let edge = fact.rows.iter().find(|r| r.line == fact_row).unwrap().facts.iter().find(|e|
        matches!(&e.fact, Fact::BorrowEnd { holder, lender, .. } if lender == self.lender
          && (holder == self.holder || e.end_places.iter().any(|p| p.name == self.holder)))).unwrap();
      let Fact::BorrowEnd { loan, .. } = edge.fact else { unreachable!() };
      assert_eq!(edge.occurrence.at.block.index(), bb);
      assert_eq!(edge.occurrence.successor.unwrap().block.index(), successor);
      let (_, event, path) = slots.iter().find(|(line, e, _)| {
        let (from, to) = endpoints(e);
        *line == row && from.real_name() == self.holder && (to.real_name() == self.lender || to.name() == self.lender
          || matches!(to, ResourceTy::Caller) && edge.caller_slot.as_ref().is_some_and(|p| p.name == self.holder))
      }).unwrap();
      let event_id = event.get_id();
      let key = (loan, edge.occurrence);
      let ends = visitor.drawn_references.ends.get(&event_id).expect("placed release lost its MIR edge");
      assert_eq!(ends.iter().map(|e| e.key()).collect::<Vec<_>>(), [key]);
      if matches!(endpoints(event).0, ResourceTy::Index(..)) || edge.end_places.iter().any(|p| !p.projection.is_empty()) {
        assert_eq!(visitor.row_layout.arm_end_occurrences.get(&event_id), Some(&edge.occurrence));
      }
      assert!(visitor.drawn_ends(&switches).edges.contains(&key));
      // Put the recorded event on its sibling, then on the wrong row.
      // Its loan and instruction still match, but it no longer covers this edge.
      let mut sibling = path.clone();
      let sibling_case = sibling.last_mut().and_then(|(branch, arm)| {
        let (_, ExternalEvent::Branch { branches, .. }) =
          branch_at(visitor.preprocessed_events, *branch, &mut Vec::new())? else { return None };
        let other = (0..branches.len()).find(|other| *other != *arm)?;
        *arm = other;
        Some(())
      }).map(|()| (sibling.as_slice(), row));
      let events = visitor.preprocessed_events.clone();
      let line_map = visitor.event_line_map.clone();
      for (wrong_path, wrong_row) in sibling_case.into_iter().chain([(path.as_slice(), row + 1)]) {
        let remove = BTreeSet::from([event_id]);
        remove_from(visitor.preprocessed_events, visitor.event_line_map, &remove);
        insert(visitor.preprocessed_events, visitor.event_line_map, wrong_path, None, (wrong_row, event.clone()), false);
        assert!(!visitor.drawn_ends(&switches).edges.contains(&key));
        *visitor.preprocessed_events = events.clone();
        *visitor.event_line_map = line_map.clone();
      }
    }
  }
}

fn compile_fixture(path: &str, callbacks: &mut (impl rustc_driver::Callbacks + Send)) {
  let sysroot = std::process::Command::new("rustc").args(["--print", "sysroot"]).output().unwrap();
  assert!(sysroot.status.success());
  let sysroot = std::str::from_utf8(&sysroot.stdout).unwrap().trim();
  let args = ["rustc", path, "--crate-type=lib", "--edition=2024", "--sysroot", sysroot, "-Awarnings",
    "-Zidentify-regions", "-Zmir-opt-level=0", "-Zmaximal-hir-to-mir-coverage"];
  rustc_driver::run_compiler(&args.map(String::from), callbacks);
}

fn check(mut case: CheckBoundaries) {
  compile_fixture(case.path, &mut case);
}

fn check_body(
  path: &str, body: &str,
  verify: impl for<'tcx> Fn(&mut ExprVisitor<'_, 'tcx>, &crate::facts::BodyFacts) + Send,
) {
  struct Check<'a, F> { path: &'a str, body: &'a str, verify: F }
  impl<F> rustc_driver::Callbacks for Check<'_, F>
  where F: for<'tcx> Fn(&mut ExprVisitor<'_, 'tcx>, &crate::facts::BodyFacts) + Send {
    fn config(&mut self, config: &mut rustc_interface::Config) {
      config.override_queries = Some(rustc_utils::mir::borrowck_facts::override_queries);
    }

    fn after_analysis<'tcx>(&mut self, _: &rustc_interface::interface::Compiler, tcx: rustc_middle::ty::TyCtxt<'tcx>)
      -> rustc_driver::Compilation {
      visit_fixture(tcx, self.path, self.body, |_| {}, &self.verify);
      rustc_driver::Compilation::Stop
    }
  }
  compile_fixture(path, &mut Check { path, body, verify });
}

const REVIEW: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/normal_ends_review_1884.rs");

#[test]
fn sibling_boundaries_keep_the_original_slot_and_their_own_mir_edges_1884() {
  let cases = [
    // The true edge follows the last condition use. The other leg can
    // still read through r until the formatting call has returned.
    (concat!(env!("CARGO_MANIFEST_DIR"), "/tests/edition2024/if_let_chain_deref_write.rs"),
      "main", "r", "n", &[(bb(9, 3), bb(10, 0), 0), (bb(18, 4), bb(19, 0), 1)][..]),
    // The None edge skips the payload read; the Some edge ends the
    // incoming borrow only once it has read the i32 out of the field.
    (concat!(env!("CARGO_MANIFEST_DIR"), "/tests/field_read_through_ref.rs"),
      "T::num", "self", "caller", &[(bb(4, 1), bb(4, 2), 0), (bb(0, 2), bb(3, 0), 1)][..]),
    // Each match arm's formatting call has its own return successor.
    (concat!(env!("CARGO_MANIFEST_DIR"), "/tests/ended_borrow_join_legs_1370.rs"),
      "by_match", "s", "caller", &[(bb(7, 4), bb(8, 0), 0), (bb(10, 4), bb(11, 0), 1), (bb(13, 4), bb(14, 0), 2)][..]),
  ];
  for (fixture, body, holder, lender, occurrences) in cases {
    check_body(fixture, body, |visitor, _| {
      let mut slots = Vec::new();
      templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
      let mut placed: Vec<_> = slots.iter().filter_map(|(_, event, path)| {
        let (from, to) = endpoints(event);
        if from.real_name() != holder || if lender == "caller" {
          !matches!(to, ResourceTy::Caller)
        } else { to.real_name() != lender } { return None; }
        let ends = visitor.drawn_references.ends.get(&event.get_id()).map(Vec::as_slice).unwrap_or_default();
        let [end] = ends else { panic!("{body}: expected exactly one MIR edge per release, got {}", ends.len()); };
        assert!(end.release);
        let [(_, arm)] = path.as_slice() else { panic!("{body}: release must be inside its arm") };
        Some((end.fact.occurrence.at, end.fact.occurrence.successor.unwrap(), *arm))
      }).collect();
      placed.sort();
      let mut expected = occurrences.to_vec();
      expected.sort();
      assert_eq!(placed, expected, "{body}");
    });
  }
}

fn bb(block: usize, statement_index: usize) -> Location {
  Location { block: rustc_middle::mir::BasicBlock::from_usize(block), statement_index }
}

#[test]
fn independent_generations_end_on_opposite_sides_of_a_split_1884() {
  const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/geometry_1907/rv3_1907_1127_19_arrow_along_leg.rs");
  check_body(FIXTURE, "main", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let placed: BTreeSet<_> = slots.iter().filter_map(|(row, event, path)| {
      let (from, to) = endpoints(event);
      if from.real_name() != "r" || to.real_name() != "v" { return None; }
      let [end] = visitor.drawn_references.ends.get(&event.get_id()).map(Vec::as_slice).unwrap_or_default()
      else { return None };
      assert!(end.release);
      Some((*row, path.last().map(|&(_, arm)| arm), end.fact.occurrence.at, end.fact.occurrence.successor.unwrap()))
    }).collect();
    // The first reference is unused. Its store precedes the issuance
    // of m. The replacement's own unused value is installed in arm 0.
    assert_eq!(placed, BTreeSet::from([
      (5, None, bb(6, 1), bb(6, 2)),
      (8, Some(0), bb(15, 2), bb(15, 3)),
    ]));
  });
}

#[test]
fn stored_loan_releases_on_the_executed_leg_of_each_nested_test_1884() {
  const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/geometry_1907/rv3_1907_1127_41_arrow_along_leg.rs");
  check_body(FIXTURE, "main", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let placed: BTreeSet<_> = slots.iter().filter_map(|(_, event, path)| {
      let (from, to) = endpoints(event);
      if from.real_name() != "vr" || to.real_name() != "s" { return None; }
      let [end] = visitor.drawn_references.ends.get(&event.get_id()).map(Vec::as_slice).unwrap_or_default()
      else { return None };
      assert!(end.release);
      Some((path.iter().map(|&(_, arm)| arm).collect::<Vec<_>>(),
        end.fact.occurrence.at, end.fact.occurrence.successor.unwrap()))
    }).collect();
    // The first two edges bypass the final read. The last one is
    // the normal return of the call that uses the Vec of references.
    assert_eq!(placed, BTreeSet::from([
      (vec![0], bb(6, 0), bb(7, 0)),
      (vec![1, 0], bb(9, 0), bb(10, 0)),
      (vec![1, 1], bb(13, 4), bb(14, 0)),
    ]));
  });
}

#[test]
fn copied_reference_keeps_the_owners_loan_until_the_copy_finishes_1884() {
  const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/downgrade_ends_1414.rs");
  check_body(FIXTURE, "as_mut_in_one_arm", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let placed: BTreeSet<_> = slots.iter().filter_map(|(_, event, path)| {
      let (from, to) = endpoints(event);
      if !matches!(from.real_name().as_str(), "q" | "q2") || to.real_name() != "o" { return None; }
      let [end] = visitor.drawn_references.ends.get(&event.get_id()).map(Vec::as_slice).unwrap_or_default()
      else { return None };
      let [(_, arm)] = path.as_slice() else { return None };
      Some((from.real_name(), *arm, end.release, end.fact.occurrence.at, end.fact.occurrence.successor.unwrap()))
    }).collect();
    // The copy on the second arm takes over the shared loan. The
    // mutable borrow on the first arm needs the loan to end on entry.
    assert_eq!(placed, BTreeSet::from([
      ("q".to_owned(), 0, true, bb(4, 7), bb(5, 0)),
      ("q".to_owned(), 1, false, bb(9, 2), bb(9, 3)),
      ("q2".to_owned(), 1, true, bb(11, 4), bb(12, 0)),
    ]));
  });
}

#[test]
fn ending_a_shared_reference_leaves_the_other_shared_loan_live_1884() {
  const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/known_bugs/1581_nested_shared_ends.rs");
  check_body(FIXTURE, "run", |visitor, facts| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let placed: BTreeSet<_> = slots.iter().filter_map(|(_, event, path)| {
      if !matches!(event, ExternalEvent::RefDie { from, .. } if from.real_name() == "r2") { return None; }
      let [end] = visitor.drawn_references.ends.get(&event.get_id()).map(Vec::as_slice).unwrap_or_default()
      else { return None };
      if !end.release { return None; }
      assert!(matches!(facts.shared_after_release[&end.key()].as_slice(), [remaining] if remaining.name == "r"));
      Some((path.iter().map(|&(_, arm)| arm).collect::<Vec<_>>(),
        end.fact.occurrence.at, end.fact.occurrence.successor.unwrap()))
    }).collect();
    // One branch calls len through r2 and the others skip it. The shared
    // loan through r still prevents a write until the later print.
    assert_eq!(placed, BTreeSet::from([
      (vec![0], bb(1, 10), bb(2, 0)),
      (vec![1, 0], bb(3, 2), bb(4, 0)),
      (vec![1, 1], bb(5, 3), bb(6, 0)),
    ]));
  });
}

#[test]
fn arm_local_call_generation_releases_at_its_field_store_1884() {
  const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/edition2024/rv3_1974_field_call_return.rs");
  check_body(FIXTURE, "demo", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let placed: Vec<_> = slots.iter().filter_map(|(_, event, path)| {
      let (from, to) = endpoints(event);
      if from.real_name() != "h.r" || to.real_name() != "p" { return None; }
      let [end] = visitor.drawn_references.ends.get(&event.get_id()).map(Vec::as_slice).unwrap_or_default()
      else { return None };
      assert!(end.release);
      let [(_, 1)] = path.as_slice() else { return None };
      let occurrence = end.fact.occurrence;
      (visitor.row_layout.arm_end_occurrences.get(&event.get_id()) == Some(&occurrence))
        .then_some((occurrence.at, occurrence.successor.unwrap()))
    }).collect();
    // The MIR store installs the unused reference in h.r. Only this
    // arm borrows p for the store, and p is usable immediately after it.
    assert_eq!(placed, [(bb(14, 2), bb(14, 3))]);
  });
}

#[test]
fn write_before_a_converging_replacement_has_a_compiler_proof() {
  check_body(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/edition2024/nested_write_before_repoint_1884.rs"),
    "converging", |visitor, facts| {
      // In NLL MIR the mutable receiver is evaluated on this statement.
      // The following call and both sides of the next test reach one store.
      let body = &visitor.bwf.body;
      let block = rustc_middle::mir::BasicBlock::from_usize(3);
      let span = body.source_info(body.terminator_loc(block)).span;
      let owner = facts.bindings.columns["s"][0];
      let proof = visitor.dead_loan_at_write(owner, span, 27).unwrap();
      assert_eq!(proof.location, Location { block, statement_index: 2 });
      assert_eq!(proof.repoint, Some((33, false)));
      assert!(proof.proved_explanation);
    });
}

#[test]
fn writes_on_the_same_lender_keep_each_loans_release_edges() {
  check_body(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/dead_loan_call_write_1452.rs"), "main",
    |visitor, facts| {
      let mut slots = Vec::new();
      templates_in(visitor.preprocessed_events, &mut Vec::new(), Some(&visitor.end_loans), &mut slots);
      // Each mutable write bypasses the loan of its own reference. The
      // sibling still reads that reference and releases it at the call.
      for (holder, loan, edges) in [
        ("r8", 0, [(1, 12, 2), (6, 4, 7)]),
        ("r9", 4, [(11, 14, 12), (16, 4, 17)]),
        ("ra", 7, [(20, 0, 21), (24, 4, 25)]),
        ("rb", 10, [(26, 9, 27), (34, 4, 35)]),
      ] {
        for (block, statement, successor) in edges {
          let release = facts.rows.iter().flat_map(|row| &row.facts).find(|e| {
            matches!(e.fact, Fact::BorrowEnd { loan: id, .. } if id == loan)
              && e.occurrence.at.block.index() == block && e.occurrence.at.statement_index == statement
              && e.occurrence.successor.is_some_and(|next| next.block.index() == successor)
          }).expect("rustc's ending edge");
          let drawn = slots.iter().filter(|(_, event, path)| {
            !path.is_empty() && endpoints(event).0.real_name() == holder && endpoints(event).1.real_name() == "s8"
              && visitor.drawn_references.ends.get(&event.get_id()).is_some_and(|ends| {
                matches!(ends.as_slice(), [end] if end.loan == loan && std::ptr::eq(end.fact, release))
              })
          }).count();
          assert_eq!(drawn, 1, "{holder} at {:?}", release.occurrence);
        }
      }
    });
}

#[test]
fn nested_condition_call_and_its_two_bypasses_keep_distinct_edges() {
  check_body(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/else_if_condition_row_1380.rs"), "in_arm", |visitor, facts| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), Some(&visitor.end_loans), &mut slots);
    // The NLL MIR releases r on the false edge of c, on the true
    // edge of a, and on the normal return from look before its test.
    for (bb, instruction, successor, arms) in [(0, 9, 9, &[1][..]), (1, 2, 2, &[0, 0][..]), (3, 3, 4, &[0, 1][..])] {
      let edge = facts.rows.iter().flat_map(|row| &row.facts).find(|ev| {
        matches!(&ev.fact, Fact::BorrowEnd { lender, holder, .. } if lender == "e" && holder == "r")
          && ev.occurrence.at.block.index() == bb && ev.occurrence.at.statement_index == instruction
          && ev.occurrence.successor.is_some_and(|to| to.block.index() == successor)
      }).unwrap();
      let mut releases = slots.iter().filter(|(_, event, _)| visitor.drawn_references.ends.get(&event.get_id())
        .is_some_and(|ends| ends.iter().any(|end| std::ptr::eq(end.fact, edge))));
      let (_, _, path) = releases.next().expect("the compiler edge needs a release in its branch");
      assert!(releases.next().is_none());
      assert!(path.iter().map(|(_, arm)| arm).eq(arms));
    }
  });
}

#[test]
fn joined_argument_releases_are_bound_to_the_call_return_1884() {
  check_body(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/joined_call_histories_1884.rs"), "inside_arm", |visitor, facts| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), Some(&visitor.end_loans), &mut slots);
    let body = &visitor.bwf.body;
    let at = rustc_middle::mir::Location { block: rustc_middle::mir::BasicBlock::from_usize(8), statement_index: 2 };
    let rustc_middle::mir::TerminatorKind::Call { target: Some(target), .. } = body[at.block].terminator().kind
      else { panic!("the two breaks supply the same call") };
    for (holder, lender) in [("ra", "a"), ("rb", "b")] {
      let (loan, edge) = facts.rows.iter().flat_map(|r| &r.facts).find_map(|e| {
        let Fact::BorrowEnd { lender: name, loan, .. } = &e.fact else { return None };
        (name == lender && e.occurrence.at == at && e.occurrence.successor == Some(target.start_location()))
          .then_some((*loan, e))
      }).expect("rustc ends the selected lender's loan on the call return");
      let (_, event, _) = slots.iter().find(|(row, event, _)| {
        let (from, to) = endpoints(event);
        *row == 39 && from.real_name() == holder && to.real_name() == lender
      }).expect("the return is drawn on the call boundary");
      let ends = visitor.drawn_references.ends.get(&event.get_id()).expect("joined return lost its MIR edge");
      assert_eq!(ends.iter().map(|end| end.key()).collect::<Vec<_>>(), [(loan, edge.occurrence)]);
    }
  });
}

#[test]
fn failed_pattern_ends_cover_only_their_own_row_and_successor() {
  // The failed let-else uses p on either branch. Success uses x on a third edge.
  check(CheckBoundaries {
    path: concat!(env!("CARGO_MANIFEST_DIR"), "/tests/rv3_let_else_nested_ends.rs"),
    body: "example", holder: "p", lender: "v", edges: &[(5, 5, 6, 7), (9, 9, 13, 14)], exit_only: None,
  });
}

#[test]
fn split_nested_ends_keep_their_own_row_and_successor() {
  // The nested if either prints x or goes directly into its empty else.
  check(CheckBoundaries {
    path: concat!(env!("CARGO_MANIFEST_DIR"), "/tests/match_binding_end_in_nested_arm_1513.rs"),
    body: "binding_else", holder: "x", lender: "t", edges: &[(20, 20, 8, 9), (19, 21, 5, 10)], exit_only: None,
  });
}

#[test]
fn prior_receiver_loan_ends_on_each_slice_arm_1884() {
  // The empty slice goes straight to the join. The nonempty arm stores
  // another reference in vr before the original loan of s2 can end.
  check(CheckBoundaries {
    path: concat!(env!("CARGO_MANIFEST_DIR"), "/tests/arm_local_lender_outer_holder_1498.rs"),
    body: "let_in_slice_arm", holder: "vr", lender: "s2", edges: &[(53, 53, 8, 11), (56, 56, 13, 14)],
    exit_only: None,
  });
}

#[test]
fn caller_loan_has_a_bypass_and_a_reborrow_return_1884() {
  check(CheckBoundaries {
    path: concat!(env!("CARGO_MANIFEST_DIR"), "/tests/book/c6_11_enum_method.rs"),
    body: "Message::call", holder: "self", lender: "*self", edges: &[(9, 9, 2, 4), (10, 10, 8, 9)],
    exit_only: None,
  });
}

#[test]
fn caller_end_uses_the_incoming_slot_without_a_child_1884() {
  check_body(REVIEW, "caller_passes_the_incoming_reference", |visitor, facts| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let ends: Vec<_> = slots.iter().filter(|(_, event, _)| {
      let (from, to) = endpoints(event);
      from.real_name() == "value" && matches!(to, ResourceTy::Caller)
    }).collect();
    assert_eq!(ends.len(), 2);
    for (_, event, path) in ends {
      let [end] = visitor.drawn_references.ends[&event.get_id()].as_slice() else { panic!("expected one incoming-slot end") };
      let (ResourceTy::Value(holder), _) = endpoints(event) else { unreachable!() };
      assert!(end.fact.caller_slot.as_ref().is_some_and(|place| ExprVisitor::end_slot_matches(facts, place, holder)));
      let [(branch, arm)] = path.as_slice() else { panic!("expected a release on its own arm") };
      let (_, ExternalEvent::Branch { branches, .. }) =
        branch_at(visitor.preprocessed_events, *branch, &mut Vec::new()).unwrap() else { unreachable!() };
      assert!(branches[*arm].source.is_some());
    }
  });
}

#[test]
fn joined_vec_keeps_both_lenders_on_their_release_edges_1884() {
  for lender in ["a", "b"] {
    check(CheckBoundaries {
      path: concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fork_joined_vec_1884.rs"),
      body: "joined", holder: "v", lender, edges: &[(5, 7, 11, 14), (6, 6, 12, 13)],
      exit_only: None,
    });
  }
}

#[test]
fn stored_call_result_identifies_the_selected_loan_1884() {
  check_body(REVIEW, "same_lender", |visitor, facts| {
    let calls = &facts.call_relationships.calls;
    let first = calls.iter().find(|call| call.return_lender.is_some()).unwrap();
    let rustc_middle::mir::TerminatorKind::Call { args, .. } =
      &visitor.mir_body[first.location.block].terminator().kind else { unreachable!() };
    let issue = |arg| {
      use rustc_middle::mir::ProjectionElem;
      let body = visitor.mir_body;
      let (at, borrowed) = crate::facts::call_wording::operand_borrow(body, first.location, arg).unwrap();
      if borrowed.projection.as_slice() == [ProjectionElem::Deref] {
        crate::facts::call_wording::operand_borrow(body, at, borrowed.local.into()).unwrap().0
      } else {
        at
      }
    };
    let issues: Vec<_> = args.iter().map(|arg| issue(arg.node.place().unwrap())).collect();
    assert_ne!(issues[0], issues[1]);
    let receiver = calls.iter().find_map(|call| call.holders.as_ref()?.receiver.as_ref()).unwrap();
    let candidates: BTreeSet<_> = receiver.loans.iter().map(|loan| loan.loan).collect();
    let definite: BTreeSet<_> = receiver.loans.iter().filter(|loan| loan.definite_source)
      .map(|loan| facts.loans.iter().find(|info| info.loan == loan.loan).unwrap().issue.unwrap())
      .collect();
    assert_eq!(candidates.len(), 2, "both loans constrain the result lifetime");
    assert_eq!(definite, BTreeSet::from([issues[0]]), "callee returns its first operand");
  });
}

#[test]
fn sibling_receiver_fields_are_distinct_slots_1884() {
  check_body(REVIEW, "sibling_slots", |visitor, facts| {
    let mut receivers = facts.call_relationships.calls.iter()
      .filter_map(|call| Some(&call.holders.as_ref()?.receiver.as_ref()?.place));
    let first = receivers.next().unwrap();
    let second = receivers.next().unwrap();
    assert!(receivers.next().is_none());
    assert_ne!(first.local, second.local);
    assert_eq!(first.projection, second.projection);
    let rap = |place: &crate::facts::EndPlace| &visitor.raps
      .place(rustc_middle::mir::Local::from_usize(place.local), &place.name).unwrap().rap;
    assert_eq!(rap(first), rap(second), "the sibling fields share a drawing column");
    assert!(ExprVisitor::end_slot_matches(facts, first, rap(first)));
    assert!(ExprVisitor::end_slot_matches(facts, second, rap(second)));
    assert!(!ExprVisitor::end_slot_matches(facts, first, rap(second)));
    assert!(!ExprVisitor::end_slot_matches(facts, second, rap(first)));
  });
}

#[test]
fn copied_reference_release_has_its_own_occurrence_1884() {
  check_body(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/reborrow_copy_in_match_arm_1527.rs"), "mutable", |visitor, facts| {
    let edge = facts.rows.iter().flat_map(|row| &row.facts).find(|e|
      matches!(e.fact, Fact::BorrowEnd { .. }) && e.transfer_paths.iter().any(|path|
        matches!(path.as_slice(), [from, to] if from.place.name == "r" && to.place.name == "_r2"))).unwrap();
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let mut copy_ends = slots.iter().filter(|(_, event, _)| {
      let (from, to) = endpoints(event);
      from.real_name() == "_r2" && to.real_name() == "m"
    });
    let (_, event, _) = copy_ends.next().unwrap();
    assert!(copy_ends.next().is_none());
    assert_eq!(visitor.row_layout.arm_end_occurrences.get(&event.get_id()), Some(&edge.occurrence));
    let ends = &visitor.drawn_references.ends[&event.get_id()];
    assert_eq!(ends.len(), 1);
    assert_eq!(ends[0].fact.occurrence, edge.occurrence);
  });
}

#[test]
fn same_reference_local_can_reborrow_distinct_parent_loans_1884() {
  check_body(REVIEW, "distinct_parents", |_, facts| {
    let children: Vec<_> = facts.loans.iter().filter(|loan| loan.kind == "shared" && loan.source == "borrow"
      && loan.through.as_deref() == Some("handle")).collect();
    let [left, right] = children.as_slice() else { panic!("expected two reborrows through handle") };
    assert_eq!(left.lender_local, right.lender_local);
    let parent = |id| facts.definite_reborrow_sources[&id];
    assert_ne!(parent(left.loan), parent(right.loan));
    assert_eq!(ExprVisitor::common_reborrow_parent(facts, &[left.loan]), Some(parent(left.loan)));
    assert_eq!(ExprVisitor::common_reborrow_parent(facts, &[left.loan, right.loan]), None);
  });
}

#[test]
fn nested_receiver_release_checks_both_normal_edges_1884() {
  check_body(REVIEW, "nested_receivers", |visitor, facts| {
    let loan = facts.loans.iter().find(|loan| loan.lender == "s" && loan.kind == "shared").unwrap().loan;
    let ends: Vec<_> = visitor.reference_effects.ends(loan).filter(|end| end.release).collect();
    let [push, read] = ends.as_slice() else { panic!("expected the push and read return edges") };
    assert_eq!((push.row, read.row), (19, 23));
    assert!(!visitor.unique_normal_release(loan, push.fact.occurrence));
    assert!(!visitor.unique_normal_release(loan, read.fact.occurrence));
  });
}

#[test]
fn nested_reference_releases_keep_their_normal_successors_1884() {
  const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/outer_ref_end_in_nested_if.rs");
  check_body(FIXTURE, "main", |visitor, facts| {
    let loan = facts.loans.iter().find(|loan| loan.lender == "s" && loan.source == "borrow").unwrap().loan;
    let releases: BTreeSet<_> = visitor.reference_effects.ends(loan)
      .filter(|end| end.release && end.fact.drop_route == crate::facts::DropRoute::Normal)
      .map(|end| end.key()).collect();
    assert_eq!(releases.len(), 3);
    let switches = visitor.branch_switches();
    let mut templates = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut templates);
    let placed: Vec<_> = templates.iter().filter(|(_, event, _)| {
      let (from, to) = endpoints(event);
      from.real_name() == "r" && to.real_name() == "s"
    }).collect();
    assert_eq!(placed.len(), releases.len());
    let mut recorded = BTreeSet::new();
    for (_, event, path) in placed {
      let [end] = visitor.drawn_references.ends.get(&event.get_id()).map(Vec::as_slice).unwrap_or_default()
      else { panic!("each release must retain its own MIR occurrence") };
      let Fact::BorrowEnd { to_line, .. } = end.fact.fact else { unreachable!() };
      let (site, _) = visitor.normal_fork_site(facts, &switches, end.row, end.fact, to_line);
      assert!(!path.is_empty());
      assert_eq!(*path, site.path);
      assert!(recorded.insert(end.key()));
    }
    assert_eq!(recorded, releases);
  });
}

#[test]
fn copied_reference_stops_on_both_sibling_edges_1884() {
  const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/aggregate_hold_end_1941.rs");
  check_body(FIXTURE, "branch_stops", |visitor, facts| {
    let loan = facts.loans.iter().find(|loan| loan.lender == "a" && loan.kind == "shared").unwrap().loan;
    let mut templates = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut templates);
    let mut placed: Vec<_> = templates.into_iter().filter_map(|(row, event, path)| {
      if !matches!(&event, ExternalEvent::RefDie { from, .. } if from.real_name() == "r") {
        return None;
      }
      let [end] = visitor.drawn_references.ends.get(&event.get_id()).map(Vec::as_slice).unwrap_or_default()
      else { return None };
      assert!(!end.release);
      assert_eq!(end.loan, loan);
      assert!(matches!(end.fact.continuing_places.as_slice(), [p] if p.name == "keep"));
      let [(_, arm)] = path.as_slice() else { panic!("the holder stops inside the branch") };
      assert_eq!(row, end.row);
      Some((row, *arm))
    }).collect();
    placed.sort_unstable();
    assert_eq!(placed, [(141, 0), (143, 1)]);
  });
}

#[test]
fn nested_receiver_releases_keep_the_move_and_bypasses_on_their_own_edges_1884() {
  const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/geometry_1907/rv3_1907_1127_36_arrow_along_leg.rs");
  check_body(FIXTURE, "main", |visitor, facts| {
    let mut ends = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut ends);
    let switches = visitor.branch_switches();
    for lender in ["s", "s2"] {
      let loan = facts.loans.iter().find(|loan| loan.lender == lender && loan.holders.iter().any(|h| h == "vr")).unwrap().loan;
      let boundaries: BTreeMap<_, _> = visitor.reference_effects.ends(loan)
        .filter(|e| e.release && e.fact.drop_route == crate::facts::DropRoute::Normal)
        .map(|e| (e.fact.occurrence, e)).collect();
      assert_eq!(boundaries.len(), if lender == "s" { 4 } else { 2 });
      let placed: Vec<_> = ends.iter().filter_map(|(_, end, path)| {
        let (from, to) = endpoints(end);
        (from.real_name() == "vr" && to.real_name() == lender).then(|| {
          let occurrence = visitor.row_layout.arm_end_occurrences[&end.get_id()];
          let boundary = boundaries[&occurrence];
          let Fact::BorrowEnd { to_line, .. } = boundary.fact.fact else { unreachable!() };
          let (site, _) = visitor.normal_fork_site(facts, &switches, boundary.row, boundary.fact, to_line);
          assert!(!path.is_empty());
          assert_eq!(*path, site.path);
          occurrence
        })
      }).collect();
      assert_eq!(placed.len(), boundaries.len());
      assert_eq!(placed.into_iter().collect::<BTreeSet<_>>(), boundaries.into_keys().collect());
    }
  });
}

#[test]
fn copied_holders_switch_who_releases_the_loan_1884() {
  const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/edition2024/normal_fork_ends_1884.rs");
  check_body(FIXTURE, "copied", |visitor, facts| {
    let loan = facts.loans.iter().find(|l| l.kind == "shared" && l.lender == "*s" && l.source == "borrow").unwrap().loan;
    let switches = visitor.branch_switches();
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let boundaries: Vec<_> = visitor.reference_effects.ends(loan).filter(|end| end.release
      || facts.entered(end.fact.location, end.fact.occurrence.successor).is_some()).collect();
    assert_eq!(boundaries.len(), 4);
    for boundary in boundaries {
      let next = match boundary.fact.fact {
        Fact::BorrowEnd { to_line, .. } | Fact::HoldEnd { to_line, .. } => to_line,
        _ => unreachable!(),
      };
      let (site, _) = visitor.normal_fork_site(facts, &switches, boundary.row, boundary.fact, next);
      let [place] = boundary.fact.end_places.as_slice() else { panic!("expected one ending slot") };
      let expected = slots.iter().filter(|(row, event, path)| {
        *row == boundary.row && *path == site.path && endpoints(event).0.real_name() == place.name
          && matches!(event, ExternalEvent::RefDie { .. }) != boundary.release
          && visitor.drawn_references.ends.get(&event.get_id()).is_some_and(|ends|
            ends.iter().any(|e| e.key() == boundary.key() && e.release == boundary.release))
      }).count();
      assert_eq!(expected, 1, "missing or repeated boundary for {}", place.name);
    }
  });
}

#[test]
fn joined_reference_releases_both_definitions_before_its_overwrite_1884() {
  const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/repoint_ref_cond_call_loan_1557.rs");
  check_body(FIXTURE, "main", |visitor, _| {
    let store = visitor.reference_effects.stores.values().find(|s| matches!(&s.fact.fact,
      Fact::Repoint { holder, definitions, .. } if holder == "r" && definitions.len() == 2)).unwrap();
    let old = store.incoming.unwrap();
    assert_eq!(old.len(), 2);
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let releases: Vec<_> = slots.iter().filter(|(row, event, _)| *row < store.row
      && endpoints(event).0.real_name() == "r"
      && visitor.drawn_references.ends.get(&event.get_id()).is_some_and(|ends| {
        let Some(first) = ends.first() else { return false };
        let edge = first.fact.occurrence;
        edge.successor.is_some_and(|successor| crate::event_order::edge_dominates_use(
          &visitor.mir_body.basic_blocks, edge.at, successor, store.fact.occurrence.at))
          && ends.iter().all(|e| e.release && e.fact.occurrence == edge)
          && ends.iter().map(|e| e.loan).collect::<BTreeSet<_>>() == old.iter().copied().collect()
      })).collect();
    assert_eq!(releases.len(), 1);
    assert!(!releases[0].2.is_empty());
  });
}

#[test]
fn moved_field_releases_through_the_holder_on_each_path_1884() {
  for (holder, edges) in [
    ("other.r", &[(95, 98, 2, 7)][..]), ("hold.r", &[(97, 97, 5, 6)][..]),
  ] {
    check(CheckBoundaries {
      path: concat!(env!("CARGO_MANIFEST_DIR"), "/tests/borrow_struct_moved_holder.rs"),
      body: "in_branch", holder, lender: "w", edges, exit_only: None,
    });
  }
}

#[test]
fn iterator_exhaustion_uses_the_caller_slot_on_its_own_edge_1884() {
  const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/loop_exhaustion_paths_1864.rs");
  for (body, close, occurrence) in [("sibling", 25, (7, 9)), ("two_breaks", 42, (5, 7))] {
    check_body(FIXTURE, body, move |visitor, facts| {
      let loan = facts.loans.iter().find(|loan| loan.source == "caller" && loan.lender == "*xs").unwrap().loan;
      let mut slots = Vec::new();
      templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
      let (_, end, path) = slots.iter().find(|(row, event, _)| *row == close
        && endpoints(event).0.real_name() == "xs"
        && crate::expr_visitor::exhaustion_at(event, *row).next().is_some()).unwrap();
      assert_eq!(path.is_empty(), body == "two_breaks");
      let [edge] = visitor.drawn_references.ends[&end.get_id()].as_slice() else { panic!("expected only the exhaustion edge") };
      assert_eq!(edge.loan, loan);
      assert_eq!((edge.fact.occurrence.at.block.index(), edge.fact.occurrence.successor.unwrap().block.index()), occurrence);
      assert_eq!(edge.fact.caller_slot.as_ref().unwrap().name, "xs");
    });
  }
}

#[test]
fn stored_caller_argument_and_older_receiver_loan_use_the_return_edge_1884() {
  check_body(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/stored_caller_argument_1884.rs"), "store", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    for (lender, row, at, successor) in [("r", 6, 6, 7), ("s", 5, 4, 5), ("s", 6, 6, 7)] {
      let (_, release, path) = slots.iter().find(|(line, event, _)| {
        let (from, to) = endpoints(event);
        *line == row && from.real_name() == "vr" && to.real_name() == lender
      }).expect("receiver release on this leg");
      assert!(!path.is_empty());
      let edge = visitor.row_layout.arm_end_occurrences.get(&release.get_id()).expect("exact receiver release edge");
      assert_eq!((edge.at.block.index(), edge.successor.unwrap().block.index()), (at, successor));
    }
  });
}

#[test]
fn projected_jump_keeps_the_projected_slot_on_both_edges_1884() {
  check(CheckBoundaries {
    path: REVIEW, body: "projected_jump", holder: "slot.reference", lender: "text",
    edges: &[(71, 71, 1, 2), (72, 72, 3, 4)], exit_only: None,
  });
}

#[test]
fn fallthrough_jump_keeps_the_destination_of_the_move_1884() {
  check(CheckBoundaries {
    path: REVIEW, body: "transferred_jump", holder: "slot.reference", lender: "text",
    edges: &[(80, 80, 1, 2)], exit_only: None,
  });
  check(CheckBoundaries {
    path: REVIEW, body: "transferred_jump", holder: "shifted", lender: "text",
    edges: &[(82, 82, 3, 4)], exit_only: None,
  });
}

#[test]
fn same_row_jump_keeps_the_call_return_outside_the_break_1884() {
  check_body(REVIEW, "same_row_projected_jump", |visitor, facts| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let releases: Vec<_> = slots.iter().filter(|(_, event, _)| {
      let (holder, lender) = endpoints(event);
      holder.real_name() == "slot.reference" && lender.real_name() == "text"
    }).collect();
    assert_eq!(releases.len(), 2);
    for (_, event, path) in releases {
      let [end] = visitor.drawn_references.ends[&event.get_id()].as_slice() else { panic!("expected one release edge") };
      if let Some(entered) = facts.entered(end.fact.location, end.fact.occurrence.successor) {
        let [(branch, arm)] = path.as_slice() else { panic!("break release must be in its arm") };
        let (_, ExternalEvent::Branch { branches, .. }) =
          branch_at(visitor.preprocessed_events, *branch, &mut Vec::new()).unwrap() else { unreachable!() };
        assert_eq!(branches[*arm].source, Some(entered));
      } else {
        assert!(path.is_empty(), "the fall-through release is outside the conditional");
        assert!(matches!(visitor.mir_body[end.fact.location.block].terminator().kind,
          rustc_middle::mir::TerminatorKind::Call { target: Some(target), .. }
            if end.fact.occurrence.successor == Some(target.start_location())));
      }
    }
  });
}

#[test]
fn stored_caller_reference_keeps_its_sibling_release_1884() {
  check_body(REVIEW, "stored_on_both_arms", |visitor, _| {
    assert!(visitor.row_layout.stored_caller_releases.is_empty(),
      "a template cannot account for both receiver releases at the first arm's push");
  });
}

#[test]
fn direct_bypass_ends_on_the_switch_successor_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fork_reassign_after_bypass_1884.rs");
  check_body(PATH, "main", |visitor, facts| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let (_, event, path) = slots.iter().find(|(row, event, _)| {
      let (holder, lender) = endpoints(event);
      *row == 8 && holder.real_name() == "r" && lender.real_name() == "text"
    }).unwrap();
    let [(branch, arm)] = path.as_slice() else { panic!("the bypass release belongs in its own arm") };
    let (_, ExternalEvent::Branch { branches, .. }) =
      branch_at(visitor.preprocessed_events, *branch, &mut Vec::new()).unwrap() else { unreachable!() };
    let [end] = visitor.drawn_references.ends[&event.get_id()].as_slice() else { panic!("expected one release edge") };
    assert_eq!(visitor.branch_switches()[branch], [end.fact.location]);
    assert_eq!(facts.entered(end.fact.location, end.fact.occurrence.successor), branches[*arm].source);
    assert_eq!(branches[*arm].e_data[0].1.get_id(), event.get_id());
  });
}

#[test]
fn an_arm_local_mutable_generation_releases_at_its_only_call_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fork_reassign_after_bypass_1884.rs");
  // The then arm stores the borrow of next in r, then reborrows it for
  // push. The else arm uses the earlier loan of text from the same slot.
  check_body(PATH, "main", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let mut releases = slots.iter().filter(|(_, event, _)| {
      let (from, to) = endpoints(event);
      from.real_name() == "r" && to.real_name() == "next"
    });
    let (row, event, path) = releases.next().expect("one release for the installed generation");
    assert_eq!(*row, 10);
    assert!(releases.next().is_none());
    assert!(matches!(path.as_slice(), [(_, 0)]));
    let edge = visitor.row_layout.arm_end_occurrences.get(&event.get_id()).expect("placed at the call return");
    assert_eq!((edge.at.block.index(), edge.at.statement_index), (8, 14));
    assert_eq!(edge.successor.unwrap().block.index(), 9);
  });
}

#[test]
fn a_condition_generation_releases_in_its_body_and_through_the_alternative_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/edition2024/chain_assigns_ref_603.rs");
  check_condition_generation(PATH, "s", [(8, 4, 9), (13, 4, 14)]);
}

#[test]
fn a_condition_call_result_keeps_its_release_through_the_alternative_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/edition2024/chain_assigns_call_ref_1068.rs");
  check_condition_generation(PATH, "v", [(13, 4, 14), (18, 4, 19)]);
}

fn check_condition_generation(path: &str, lender: &str, expected: [(usize, usize, usize); 2]) {
  check_body(path, "main", |visitor, _| {
    let mut releases = Vec::new();
    let mut paths = vec![(&*visitor.preprocessed_events, Vec::new())];
    while let Some((events, path)) = paths.pop() {
      for (_, event) in events {
        match event {
          ExternalEvent::Branch { branches, .. } => paths.extend(branches.iter().enumerate().map(|(arm, data)| {
            let mut path = path.clone();
            path.push(arm);
            (&data.e_data, path)
          })),
          ExternalEvent::StaticDie { from, to, .. }
            if from.real_name() == "r" && to.real_name() == lender =>
            releases.push((path.clone(), event.get_id(), false)),
          ExternalEvent::OrAltBorrow { ro, into, end: true, .. }
            if ro.name() == lender && into.name() == "r" =>
            releases.push((path.clone(), event.get_id(), true)),
          _ => {}
        }
      }
    }
    releases.sort();
    let [(then_path, then, false), (else_path, other, true)] = releases.as_slice()
    else { panic!("the joined release must retain the existing alternative: {releases:?}") };
    assert_eq!(then_path, &[0]);
    assert_eq!(else_path, &[1]);
    // The first test can skip the store into r. Either generation can
    // reach the else call, but the then call always uses the new value.
    for (event, (at, stmt, successor)) in [*then, *other].into_iter().zip(expected) {
      let edge = visitor.row_layout.arm_end_occurrences.get(&event).expect("the generation's call-return edge");
      assert_eq!((edge.at.block.index(), edge.at.statement_index), (at, stmt));
      assert_eq!(edge.successor.unwrap().block.index(), successor);
    }
  });
}

#[test]
fn copied_generations_stop_at_their_own_call_returns_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/rv3_issues/1847_join_copied_both_ways.rs");
  check_body(PATH, "copied_both_ways", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    for (holder, row, bb, successor, stop) in [
      ("a5", 7, 3, 4, true), ("b5", 7, 4, 5, false), ("a5", 8, 2, 6, false),
    ] {
      let (_, end, path) = slots.iter().find(|(l, e, _)| {
        let (from, to) = endpoints(e);
        *l == row && from.real_name() == holder && to.real_name() == "s5"
      }).expect("mark for each incoming generation");
      assert!(!path.is_empty());
      assert_eq!(matches!(end, ExternalEvent::RefDie { .. }), stop);
      let occurrence = visitor.row_layout.arm_end_occurrences.get(&end.get_id()).expect("MIR edge");
      assert_eq!((occurrence.at.block.index(), occurrence.successor.unwrap().block.index()), (bb, successor));
    }
  });
}

#[test]
fn split_field_ends_keep_their_own_row_and_successor_6607() {
  for exit_only in [None, Some(11)] {
    check(CheckBoundaries {
      path: concat!(env!("CARGO_MANIFEST_DIR"), "/tests/edition2024/progen_6607_field_release_with_return.rs"),
      body: "run", holder: "h.r", lender: "s", edges: &[(9, 9, 3, 4), (11, 11, 8, 9), (14, 14, 12, 13)],
      exit_only,
    });
  }
}

#[test]
fn replacement_field_generation_releases_on_its_only_arm_1884() {
  check(CheckBoundaries {
    path: concat!(env!("CARGO_MANIFEST_DIR"), "/tests/edition2024/progen_6607_field_release_with_return.rs"),
    body: "run", holder: "h.r", lender: "t", edges: &[(9, 9, 3, 4)],
    exit_only: None,
  });
}

#[test]
fn projected_copy_keeps_the_fields_bypass_and_copy_edges_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/edition2024/progen_1968_6607_projected_copy_release.rs");
  for (holder, edges) in [
    ("h.r", &[(15, 17, 7, 9)][..]),
    ("r", &[(16, 16, 8, 8)][..]),
  ] {
    check(CheckBoundaries { path: PATH, body: "main", holder, lender: "s2", edges, exit_only: None });
  }
}

#[test]
fn match_reborrow_ends_on_the_bypass_and_before_the_replacement_drop_1884() {
  check(CheckBoundaries {
    path: concat!(env!("CARGO_MANIFEST_DIR"), "/tests/write_after_reborrow_1516.rs"),
    body: "in_branches", holder: "r2", lender: "*m",
    edges: &[(38, 38, 13, 14), (39, 39, 12, 15)],
    exit_only: None,
  });
}

#[test]
fn a_generation_issued_in_an_arm_releases_at_its_own_call_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/join_dot_fallback_1612.rs");
  check_body(PATH, "returns", |visitor, facts| {
    let loan = facts.loans.iter().find(|l| l.lender == "t" && l.direct_holders.iter().any(|h| h == "v"))
      .expect("reference assigned to v in the nested arm");
    let [end] = visitor.reference_effects.ends(loan.loan).filter(|end| end.release).collect::<Vec<_>>()[..] else {
      panic!("v's loan of t releases only on the return from println");
    };
    assert_eq!(end.fact.occurrence.at.block.index(), 8);
    assert_eq!(end.fact.occurrence.successor.unwrap().block.index(), 9);
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), Some(&visitor.end_loans), &mut slots);
    let releases: Vec<_> = slots.iter().filter(|(_, event, _)| {
      let (from, to) = endpoints(event);
      from.real_name() == "v" && to.real_name() == "t"
        && visitor.end_loans[&event.get_id()] == [loan.loan]
    }).collect();
    let [(_, event, path)] = releases.as_slice() else {
      panic!("draw the release of t once on the path that borrows it");
    };
    assert!(matches!(path.as_slice(), [(_, 1), (_, 0)]));
    assert_eq!(visitor.row_layout.arm_end_occurrences.get(&event.get_id()), Some(&end.fact.occurrence));
  });
}

#[test]
fn joined_field_reborrow_keeps_its_parent_releases_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/rv3_1935_field_alternatives.rs");
  check_body(PATH, "run", |visitor, facts| {
    let loan = facts.loans.iter().find(|l| l.lender == "s" && l.kind == "shared").unwrap().loan;
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), Some(&visitor.end_loans), &mut slots);
    // The failed pattern uses h.n and the successful pattern bypasses
    // that use. The reborrow in h.r is what can keep the loan of s live.
    let mut arms = BTreeSet::new();
    for (row, at, successor) in [(10, (4, 5), (4, 6)), (12, (9, 0), (10, 0))] {
      let (event, path) = slots.iter().find_map(|(line, event, path)| {
        let (from, to) = endpoints(event);
        (*line == row && from.real_name() == "h.r" && to.real_name() == "s")
          .then_some((event, path))
      }).expect("field release on the pattern's leg");
      let [(_, arm)] = path.as_slice() else { panic!("field release must be inside the pattern fork") };
      assert!(arms.insert(*arm));
      let [end] = visitor.drawn_references.ends[&event.get_id()].as_slice() else {
        panic!("each leg must record its own parent release");
      };
      let point = |loc: Location| (loc.block.index(), loc.statement_index);
      assert!(end.release);
      assert_eq!(end.loan, loan);
      assert_eq!(point(end.fact.location), at);
      assert_eq!(end.fact.occurrence.successor.map(point), Some(successor));
    }
  });
}

#[test]
fn write_without_replacement_keeps_the_preceding_release_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/dead_loan_note_row_1443.rs");
  for (body, holder, lender, row) in [
    ("else_if_shared_then_mut_in_nested_if", "r8", "s8", 34),
    ("rows_inserted_in_same_fn", "r9", "s9", 50),
  ] {
    check_body(PATH, body, |visitor, facts| {
      let loan = facts.loans.iter().find(|l| l.lender == lender && l.kind == "shared" &&
        l.direct_holders.iter().any(|h| h == holder)).unwrap().loan;
      let mut slots = Vec::new();
      templates_in(visitor.preprocessed_events, &mut Vec::new(), Some(&visitor.end_loans), &mut slots);
      let (release, path) = slots.iter().find_map(|(line, event, path)| {
        let (from, to) = endpoints(event);
        (*line == row && from.real_name() == holder && to.real_name() == lender).then_some((event, path))
      }).expect("loan ends before the write");
      let edge = visitor.row_layout.arm_end_occurrences.get(&release.get_id()).expect("exact release edge");
      assert!(visitor.reference_effects.ends(loan).any(|end| end.release && end.fact.occurrence == *edge));
      assert!(facts.entered(edge.at, edge.successor).is_some());
      let arm = events_at(visitor.preprocessed_events, path).unwrap();
      let release_index = arm.iter().position(|(_, e)| e.get_id() == release.get_id()).unwrap();
      let write_index = arm.iter().position(|(line, e)| *line == row &&
        matches!(e, ExternalEvent::MutableBorrow { from, .. } if from.real_name() == lender)).unwrap();
      assert!(release_index < write_index, "the release precedes the mutable borrow");
      assert!(arm.iter().any(|(line, e)| *line == row &&
        matches!(e, ExternalEvent::DeadLoanNote { borrower, repoint: None, .. } if borrower == holder)));
    });
  }
}

#[test]
fn failed_chain_leg_keeps_each_incoming_release_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/edition2024/chain_multiline_split_1291.rs");
  check_body(PATH, "three_lines", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), Some(&visitor.end_loans), &mut slots);
    let ends = slots.iter().find_map(|(_, event, path)| {
      if path.is_empty() || endpoints(event).0.real_name() != "q" { return None; }
      let ends = visitor.drawn_references.ends.get(&event.get_id())?;
      (ends.len() == 2).then_some(ends)
    }).expect("the failed leg records both bypasses of bump(q)");
    let edges = ends.iter().map(|end| {
      assert!(end.release);
      let edge = end.fact.occurrence;
      (edge.at.block.index(), edge.at.statement_index, edge.successor.unwrap().block.index())
    }).collect::<BTreeSet<_>>();
    // Failure at the pattern or at bump(r) skips bump(q). The remaining
    // failure is after bump(q), so its release is recorded on the call.
    assert_eq!(edges, BTreeSet::from([(0, 15, 13), (3, 0, 11)]));
  });
}

#[test]
fn pattern_reborrow_keeps_its_caller_loan_to_the_call_return_1884() {
  check(CheckBoundaries {
    path: concat!(env!("CARGO_MANIFEST_DIR"), "/tests/match_mut_ref_param_reborrow.rs"),
    body: "bump", holder: "o", lender: "*o", edges: &[(6, 6, 4, 5)], exit_only: None,
  });
}

#[test]
fn each_caller_write_releases_after_its_store_1884() {
  check_body(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/field_write_through_ref_branch.rs"), "both",
    |visitor, _| {
      let mut slots = Vec::new();
      templates_in(visitor.preprocessed_events, &mut Vec::new(), Some(&visitor.end_loans), &mut slots);
      let mut arms = BTreeSet::new();
      for (row, block) in [(32, 3), (34, 8)] {
        let (_, release, path) = slots.iter().find(|(line, event, _)| {
          let (from, to) = endpoints(event);
          *line == row && from.real_name() == "s" && matches!(to, ResourceTy::Caller)
        }).expect("the write's own arm releases the caller loan");
        let [(_, arm)] = path.as_slice() else { panic!("the release must be inside the fork") };
        assert!(arms.insert(*arm));
        let [end] = visitor.drawn_references.ends[&release.get_id()].as_slice() else {
          panic!("the release must record the write's outgoing edge");
        };
        assert!(end.release);
        assert_eq!(visitor.row_layout.arm_end_occurrences.get(&release.get_id()), Some(&end.fact.occurrence));
        let at = end.fact.occurrence.at;
        assert_eq!((at.block.index(), at.statement_index), (block, 0));
        assert_eq!(end.fact.occurrence.successor, Some(at.successor_within_block()));
      }
    });
}

#[test]
fn opaque_call_restriction_releases_on_both_proven_legs_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/p4_owner_segments_review.rs");
  check_body(PATH, "shared_restriction_without_a_runtime_referent", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), Some(&visitor.end_loans), &mut slots);
    let mut arms = BTreeSet::new();
    for (row, block, successor) in [(94, 5, 6), (95, 2, 7)] {
      let (_, release, path) = slots.iter().find(|(line, event, _)| {
        let (from, to) = endpoints(event);
        *line == row && from.real_name() == "r" && to.real_name() == "held"
      }).expect("the restriction ends on this leg");
      let [(_, arm)] = path.as_slice() else { panic!("the release must be inside the fork") };
      assert!(arms.insert(*arm));
      let edge = visitor.row_layout.arm_end_occurrences.get(&release.get_id()).expect("exact release edge");
      assert_eq!(edge.at.block.index(), block);
      assert_eq!(edge.successor.unwrap().block.index(), successor);
    }
  });
}

#[test]
fn parent_reborrow_releases_at_its_childs_last_use_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/same_dot_reborrow_1888.rs");
  check_body(PATH, "sibling", |visitor, facts| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), Some(&visitor.end_loans), &mut slots);
    let (_, release, path) = slots.iter().find(|(line, event, _)| {
      let (from, to) = endpoints(event);
      *line == 10 && from.real_name() == "m" && to.real_name() == "r"
    }).expect("m releases its loan after the final use of h.view");
    assert!(!path.is_empty());
    let [end] = visitor.drawn_references.ends[&release.get_id()].as_slice() else {
      panic!("m's release must keep the call-return edge");
    };
    assert!(end.release);
    let edge = end.fact.occurrence;
    assert_eq!((edge.at.block.index(), edge.at.statement_index), (5, 4));
    assert_eq!(edge.successor.unwrap().block.index(), 6);
    let child = facts.loans.iter().find(|loan| loan.direct_holders.iter().any(|name| name == "h.view")
      && loan.source == "borrow").unwrap();
    assert!(visitor.reference_effects.ends(child.loan).any(|end| end.release && end.fact.occurrence == edge));
  });
}

#[test]
fn shared_reborrow_of_a_caller_slot_releases_on_each_nested_leg_1884() {
  check(CheckBoundaries {
    path: concat!(env!("CARGO_MANIFEST_DIR"), "/tests/edition2024/normal_fork_ends_1884.rs"),
    body: "nested", holder: "r", lender: "*s", edges: &[(19, 21, 1, 4), (20, 20, 2, 3), (23, 23, 6, 7)],
    exit_only: None,
  });
}

#[test]
fn a_caller_reference_releases_after_each_sibling_call_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/ended_borrow_join_legs_1370.rs");
  check_body(PATH, "if_else", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let mut releases = Vec::new();
    for (row, event, path) in slots {
      let (from, to) = endpoints(&event);
      if from.real_name() != "s" || !matches!(to, ResourceTy::Caller) { continue; }
      let [(_, arm)] = path.as_slice() else { panic!("release outside the fork") };
      let [end] = visitor.drawn_references.ends.get(&event.get_id()).map(Vec::as_slice).unwrap_or_default()
      else { panic!("the caller release needs its own MIR edge") };
      let edge = end.fact.occurrence;
      assert!(end.release && end.fact.drop_route == crate::facts::DropRoute::Normal);
      releases.push((*arm, row, edge.at.block.index(), edge.at.statement_index, edge.successor.unwrap().block.index()));
    }
    // Each call reborrows the caller's reference. Its normal return is
    // the last use of that reference on the corresponding arm.
    releases.sort_unstable();
    assert_eq!(releases, [(0, 18, 1, 3, 2), (1, 20, 3, 3, 4)]);
  });
}

#[test]
fn a_caller_reference_releases_when_a_condition_call_is_skipped_or_returns_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/edition2024/chain_last_use_borrow_end_1279.rs");
  check_body(PATH, "chain_param", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let mut releases = Vec::new();
    for (_, event, path) in slots {
      let (from, to) = endpoints(&event);
      if from.real_name() != "r1" || !matches!(to, ResourceTy::Caller) { continue; }
      let [(_, arm)] = path.as_slice() else { panic!("release outside the fork") };
      let [end] = visitor.drawn_references.ends.get(&event.get_id()).map(Vec::as_slice).unwrap_or_default()
      else { panic!("the condition needs both actual release edges") };
      let edge = end.fact.occurrence;
      assert!(end.release && end.fact.drop_route == crate::facts::DropRoute::Normal);
      releases.push((*arm, edge.at.block.index(), edge.at.statement_index, edge.successor.unwrap().block.index()));
    }
    // None skips bump entirely. Some calls bump before its result is
    // tested, so even a later false result reaches the else arm released.
    assert_eq!(releases, [(0, 2, 5, 3), (1, 0, 2, 9)]);
  });
}

#[test]
fn a_shared_reborrow_through_a_shared_reference_ends_on_both_legs_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/shared_reborrow_end_in_arm_then_fn_1532.rs");
  check_body(PATH, "run", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let mut releases = Vec::new();
    for (_, event, path) in slots {
      let (from, to) = endpoints(&event);
      if from.real_name() != "r2" || to.real_name() != "r" { continue; }
      let [(_, arm)] = path.as_slice() else { panic!("release outside the fork") };
      let edge = visitor.row_layout.arm_end_occurrences.get(&event.get_id()).expect("the reborrow's ending edge");
      releases.push((*arm, edge.at.block.index(), edge.at.statement_index, edge.successor.unwrap().block.index()));
    }
    // MIR reborrows the referent of r. The conditional skips the only
    // use of r2 on its true edge and returns from _print on the false leg.
    assert_eq!(releases, [(0, 0, 5, 1), (1, 4, 4, 5)]);
  });
}

#[test]
fn the_unmoved_caller_slot_releases_on_each_bypass_of_a_move_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/arm_local_ref_caller_end_1502.rs");
  check_body(PATH, "tuple_arms", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let mut releases = Vec::new();
    for (_, event, path) in slots {
      if endpoints(&event).0.real_name() != "m" { continue; }
      let [(_, arm)] = path.as_slice() else { panic!("release outside the match") };
      let edge = visitor.row_layout.arm_end_occurrences.get(&event.get_id()).expect("the caller slot's release");
      releases.push((*arm, edge.at.block.index(), edge.at.statement_index, edge.successor.unwrap().block.index()));
    }
    // Only the middle arm moves the value into m2. The FakeRead after
    // that move ends its use in m2. The other arms end the loan in m.
    assert_eq!(releases, [(0, 2, 0, 7), (2, 3, 1, 5)]);
  });
}

#[test]
fn releasing_one_shared_loan_keeps_the_sibling_loan_live_1884() {
  check_body(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/edition2024/overlapping_shared_fork_1884.rs"), "nested", |visitor, facts| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), Some(&visitor.end_loans), &mut slots);
    // On the two successors of the inner test, exactly one of the
    // references remains in use. The lender stays shared up to that call.
    for (holder, continuing, successor) in [("q", "r", 3), ("r", "q", 5)] {
      let edge = facts.rows.iter().flat_map(|row| &row.facts).find(|ev| {
        matches!(&ev.fact, Fact::BorrowEnd { holder: ended, lender, .. } if ended == holder && lender == "s")
          && ev.location.block.index() == 2 && ev.occurrence.successor.is_some_and(|to| to.block.index() == successor)
      }).unwrap();
      let event = slots.iter().find_map(|(_, event, path)| {
        let ExternalEvent::StaticDie { from, to, still_borrowed_by, .. } = event else { return None };
        (from.real_name() == holder && to.real_name() == "s" && path.len() == 2
          && visitor.drawn_references.ends.get(&event.get_id()).is_some_and(|ends|
            matches!(ends.as_slice(), [end] if end.release && end.fact.occurrence == edge.occurrence)))
            .then_some(still_borrowed_by)
      }).expect("the bypass release belongs to the inner successor");
      assert_eq!(event, &[continuing]);
    }
  });
}

#[test]
fn each_sibling_release_keeps_the_other_loan_only_where_it_is_used_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/edition2024/two_ends_one_line_still_borrowed_1440.rs");
  check_body(PATH, "other_arm_end_while_shared", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let mut releases = Vec::new();
    for (_, event, path) in slots {
      let ExternalEvent::StaticDie { from, to, still_borrowed_by, .. } = &event else { continue };
      if to.real_name() != "s5" { continue; }
      let [(_, arm)] = path.as_slice() else { panic!("release outside the fork") };
      let [end] = visitor.drawn_references.ends.get(&event.get_id()).map(Vec::as_slice).unwrap_or_default()
      else { panic!("the release needs its own MIR edge") };
      assert!(end.release && end.fact.drop_route == crate::facts::DropRoute::Normal);
      let edge = end.fact.occurrence;
      releases.push((*arm, edge.at.block.index(), edge.successor.unwrap().block.index(),
        from.real_name(), still_borrowed_by.join(", ")));
    }
    // The condition skips one reference's use. On that successor the
    // other reference still borrows s5 until its formatting call returns.
    assert_eq!(releases, [
      (0, 1, 2, "r5".to_owned(), "x5".to_owned()),
      (0, 4, 5, "x5".to_owned(), String::new()),
      (1, 1, 6, "x5".to_owned(), "r5".to_owned()),
      (1, 8, 9, "r5".to_owned(), String::new()),
    ]);
  });
}

#[test]
fn an_unused_reborrow_releases_its_parent_after_the_binding_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/geometry_1907/rv3_1907_1127_19_arrow_along_leg.rs");
  check_body(PATH, "main", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let releases: BTreeSet<_> = slots.iter().filter_map(|(_, event, path)| {
      let (holder, lender) = endpoints(event);
      if holder.real_name() != "m" || lender.real_name() != "v" { return None; }
      let [end] = visitor.drawn_references.ends.get(&event.get_id())?.as_slice() else { return None };
      end.release.then_some((end.fact.occurrence.at, end.fact.occurrence.successor.unwrap(), path.len()))
    }).collect();
    // Two switch edges skip the reborrow. Its taken path keeps the
    // parent through the FakeRead of the new local.
    assert_eq!(releases, BTreeSet::from([
      (bb(11, 2), bb(12, 0), 1), (bb(17, 2), bb(19, 0), 2), (bb(18, 3), bb(18, 4), 2),
    ]));
  });
}

#[test]
fn a_moved_reference_releases_from_its_destination_slot_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/edition2024/progen_1906_2711_38_event_on_dead_column.rs");
  check_body(PATH, "run", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let releases: BTreeSet<_> = slots.iter().filter_map(|(_, event, path)| {
      let (holder, lender) = endpoints(event);
      if lender.real_name() != "o" { return None; }
      let [end] = visitor.drawn_references.ends.get(&event.get_id())?.as_slice() else { return None };
      end.release.then_some((holder.real_name(), end.fact.occurrence.at, end.fact.occurrence.successor.unwrap(), path.len()))
    }).collect();
    // The move into m3 precedes the FakeRead that ends this loan. The two
    // other paths bypass the move and end the same loan in m2.
    assert_eq!(releases, BTreeSet::from([
      ("m2".to_owned(), bb(3, 6), bb(10, 0), 1), ("m2".to_owned(), bb(5, 6), bb(8, 0), 2),
      ("m3".to_owned(), bb(7, 4), bb(7, 5), 2),
    ]));
  });
}

#[test]
fn a_moved_caller_reference_releases_in_its_own_slot_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/geometry_1907/rv3_1907_2711_06_arrow_along_leg.rs");
  check_body(PATH, "run", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let releases: Vec<_> = slots.iter().filter_map(|(row, event, path)| {
      let (from, to) = endpoints(event);
      if from.real_name() != "m2" || !matches!(to, ResourceTy::Caller) { return None; }
      let [end] = visitor.drawn_references.ends.get(&event.get_id())?.as_slice() else { return None };
      let [(_, arm)] = path.as_slice() else { return None };
      end.release.then(|| (*arm, *row, end.fact.occurrence.at, end.fact.occurrence.successor.unwrap()))
    }).collect();
    // MIR moves the caller's reference into m2. The Some path uses
    // it to make r2 and releases after the binding's FakeRead. The
    // other successor of the discriminant skips the reborrow.
    assert_eq!(releases, [(0, 15, bb(7, 4), bb(7, 5)), (1, 17, bb(5, 5), bb(8, 0))]);
  });
}

#[test]
fn a_moved_caller_reference_releases_on_an_exit_and_its_continuation_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/geometry_1907/rv3_1907_2711_15_arrow_along_leg.rs");
  check_body(PATH, "run", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let releases: BTreeSet<_> = slots.iter().filter_map(|(row, event, path)| {
      let (from, to) = endpoints(event);
      if from.real_name() != "m3" || !matches!(to, ResourceTy::Caller) { return None; }
      let [end] = visitor.drawn_references.ends.get(&event.get_id())?.as_slice() else { return None };
      (end.release && visitor.row_layout.arm_end_occurrences.get(&event.get_id()) == Some(&end.fact.occurrence))
        .then(|| (*row, end.fact.occurrence.at, end.fact.occurrence.successor.unwrap(),
          path.iter().map(|&(_, arm)| arm).collect::<Vec<_>>()))
    }).collect();
    // One path skips using the alias, two paths finish with their own direct
    // reborrow, and the early return skips the final shared reborrow.
    assert_eq!(releases, BTreeSet::from([
      (8, bb(0, 6), bb(1, 0), vec![0]),
      (12, bb(24, 2), bb(24, 3), vec![1, 0]),
      (20, bb(36, 2), bb(37, 0), vec![1, 1, 2, 0]),
      (23, bb(40, 3), bb(40, 4), vec![1, 1]),
    ]));
  });
}

#[test]
fn a_new_generation_ends_where_its_arm_finishes_using_it_1884() {
  let cases = [
    (concat!(env!("CARGO_MANIFEST_DIR"), "/tests/edition2024/progen_1906_1127_01_copied_parameter.rs"),
      "run", "r2", "v", bb(43, 4), bb(44, 0), &[0][..]),
    (concat!(env!("CARGO_MANIFEST_DIR"), "/tests/same_dot_reborrow_1888.rs"),
      "sibling", "r", "b", bb(1, 10), bb(2, 0), &[0][..]),
    (concat!(env!("CARGO_MANIFEST_DIR"), "/tests/known_bugs/1578_match_scrutinee_ref_repointed.rs"),
      "downgraded", "r", "o", bb(11, 2), bb(11, 3), &[0][..]),
    (concat!(env!("CARGO_MANIFEST_DIR"), "/tests/edition2024/rv3_1974_nested_bypass.rs"),
      "main", "h.r", "p", bb(68, 10), bb(68, 11), &[1, 0][..]),
  ];
  for (fixture, body, holder, lender, at, next, arms) in cases {
    check_body(fixture, body, |visitor, _| {
      let mut slots = Vec::new();
      templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
      let releases: Vec<_> = slots.iter().filter_map(|(_, event, path)| {
        let (from, to) = endpoints(event);
        if from.real_name() != holder || to.real_name() != lender { return None; }
        let [end] = visitor.drawn_references.ends.get(&event.get_id())?.as_slice() else { return None };
        (end.release && visitor.row_layout.arm_end_occurrences.get(&event.get_id()) == Some(&end.fact.occurrence))
          .then(|| (end.fact.occurrence.at, end.fact.occurrence.successor.unwrap(),
            path.iter().map(|(_, arm)| *arm).collect::<Vec<_>>()))
      }).collect();
      // `last().unwrap()` installs r2's new generation only on the taken
      // path. The other fixture instead reborrows *b in that path's store
      // into r. Their releases follow the last call using the new value.
      // The match-arm store is unused. The field store's restriction
      // lasts through the aggregate's other field read in the same arm.
      assert_eq!(releases, [(at, next, arms.to_vec())], "{body}");
    });
  }
}

#[test]
fn a_joined_shared_copy_stops_on_the_sibling_call_edge_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/edition2024/progen_1906_edge_holders.rs");
  check_body(PATH, "run", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let marks: BTreeSet<_> = slots.iter().filter_map(|(_, event, path)| {
      let name = endpoints(event).0.real_name();
      if name != "copy" && name != "last" { return None; }
      let ends = visitor.drawn_references.ends.get(&event.get_id())?;
      let [(_, arm)] = path.as_slice() else { return None };
      let edge = *visitor.row_layout.arm_end_occurrences.get(&event.get_id())?;
      assert!(ends.iter().all(|end| end.fact.occurrence == edge));
      Some((name, *arm, matches!(event, ExternalEvent::RefDie { .. }), edge.at, edge.successor.unwrap()))
    }).collect();
    // The two calls borrow different slots. Each switch edge bypasses
    // the other slot's last use. The earlier `?` can bypass both calls.
    assert_eq!(marks, BTreeSet::from([
      ("copy".to_owned(), 0, true, bb(7, 9), bb(10, 0)),
      ("last".to_owned(), 0, false, bb(10, 3), bb(12, 0)),
      ("last".to_owned(), 1, true, bb(7, 9), bb(11, 0)),
      ("copy".to_owned(), 1, false, bb(11, 3), bb(13, 0)),
    ]));
  });
}

#[test]
fn a_caller_slot_finishes_with_its_arm_local_reborrow_1884() {
  let cases = [
    (concat!(env!("CARGO_MANIFEST_DIR"), "/tests/same_dot_reborrow_1888.rs"), "sibling", "b",
      [(0, bb(1, 10), bb(2, 0)), (1, bb(0, 8), bb(3, 0))]),
    (concat!(env!("CARGO_MANIFEST_DIR"), "/tests/edition2024/progen_1967_6607_let_chain_projected_release.rs"), "run", "m",
      [(0, bb(7, 6), bb(7, 7)), (1, bb(11, 5), bb(11, 6))]),
  ];
  for (fixture, body, holder, expected) in cases {
    check_body(fixture, body, |visitor, _| {
      let mut slots = Vec::new();
      templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
      let releases: Vec<_> = slots.iter().filter_map(|(_, event, path)| {
        let (from, to) = endpoints(event);
        if from.real_name() != holder || !matches!(to, ResourceTy::Caller) { return None; }
        let [(_, arm)] = path.as_slice() else { return None; };
        let [end] = visitor.drawn_references.ends.get(&event.get_id())?.as_slice() else { return None; };
        (end.release && visitor.row_layout.arm_end_occurrences.get(&event.get_id()) == Some(&end.fact.occurrence))
          .then_some((*arm, end.fact.occurrence.at, end.fact.occurrence.successor.unwrap()))
      }).collect();
      // For b, clear ends both loans. The sibling skips every use of b.
      // For m, the temporary carrying the shared reborrow lasts through
      // each aggregate binding's FakeRead, after r3's own stop.
      assert_eq!(releases, expected, "{body}");
    });
  }
}

#[test]
fn a_residual_exit_does_not_end_a_reference_on_the_continuing_leg_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/edition2024/progen_1906_2711_45_oracle_usable.rs");
  check_body(PATH, "run", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let releases: BTreeSet<_> = slots.iter().filter_map(|(_, event, path)| {
      let (from, to) = endpoints(event);
      if from.real_name() != "r" || to.real_name() != "p.b" { return None; }
      let [(_, arm)] = path.as_slice() else { return None };
      let [end] = visitor.drawn_references.ends.get(&event.get_id())?.as_slice() else { return None };
      (end.release && visitor.row_layout.arm_end_occurrences.get(&event.get_id()) == Some(&end.fact.occurrence))
        .then_some((*arm, end.fact.occurrence.at, end.fact.occurrence.successor.unwrap()))
    }).collect();
    // The first test can end r on entry to its empty arm. In the else
    // arm only the normal return from len_opt(r) is on the continuing
    // timeline. The earlier ? takes its residual straight out of run.
    assert_eq!(releases, BTreeSet::from([(0, bb(4, 0), bb(5, 0)), (1, bb(12, 12), bb(15, 0))]));
  });
}

#[test]
fn a_call_result_and_its_bypass_release_from_different_slots_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/box_holds_mut_ref_1282.rs");
  check_body(PATH, "in_arm", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let releases: BTreeSet<_> = slots.iter().filter_map(|(_, event, path)| {
      let (from, to) = endpoints(event);
      if to.real_name() != "s7" { return None; }
      let [(_, arm)] = path.as_slice() else { return None };
      let [end] = visitor.drawn_references.ends.get(&event.get_id())?.as_slice() else { return None };
      (end.release && visitor.row_layout.arm_end_occurrences.get(&event.get_id()) == Some(&end.fact.occurrence))
        .then_some((from.real_name(), *arm, end.fact.occurrence.at, end.fact.occurrence.successor.unwrap()))
    }).collect();
    // The false switch edge bypasses the move into Box::new. The loan
    // stays with the boxed reference through the call to push.
    assert!(releases.contains(&("r7".to_owned(), 1, bb(1, 7), bb(6, 0))), "{releases:?}");
    assert!(releases.contains(&("k7".to_owned(), 0, bb(3, 5), bb(4, 0))), "{releases:?}");
  });
}

#[test]
fn a_consuming_call_moves_the_release_to_its_result_reference_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/mut_ref_moved_into_result_1128.rs");
  check_body(PATH, "nested_and_branch", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let releases: BTreeSet<_> = slots.iter().filter_map(|(_, event, path)| {
      let (from, to) = endpoints(event);
      if to.real_name() != "s" { return None; }
      let [(_, arm)] = path.as_slice() else { return None; };
      let [end] = visitor.drawn_references.ends.get(&event.get_id())?.as_slice() else { return None; };
      (end.release && visitor.row_layout.arm_end_occurrences.get(&event.get_id()) == Some(&end.fact.occurrence))
        .then_some((from.real_name(), *arm, end.fact.occurrence.at, end.fact.occurrence.successor.unwrap()))
    }).collect();
    // The false edge skips the move into id. On the taken edge, push
    // reborrows through the result k8, and the loan ends on its return.
    assert_eq!(releases, BTreeSet::from([
      ("r8".to_owned(), 1, bb(4, 8), bb(8, 0)),
      ("k8".to_owned(), 0, bb(6, 5), bb(7, 0)),
    ]));
  });
}

#[test]
fn the_owned_box_pointee_releases_on_each_nested_leg_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/geometry_1907/rv3_1907_1127_18_arrow_along_leg.rs");
  check_body(PATH, "main", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let releases: BTreeSet<_> = slots.iter().filter_map(|(_, event, path)| {
      let (from, to) = endpoints(event);
      if from.real_name() != "r" || to.real_name() != "b" || path.is_empty() { return None; }
      let [end] = visitor.drawn_references.ends.get(&event.get_id())?.as_slice() else { return None; };
      (end.release && visitor.row_layout.arm_end_occurrences.get(&event.get_id()) == Some(&end.fact.occurrence))
        .then_some((end.fact.occurrence.at, end.fact.occurrence.successor.unwrap(), path.len()))
    }).collect();
    // The box's sibling arm mutably reborrows its pointee. Its other
    // arm's shared borrow ends after the last condition call on each path.
    assert_eq!(releases, BTreeSet::from([
      (bb(9, 2), bb(22, 0), 1), (bb(11, 0), bb(12, 0), 2), (bb(13, 4), bb(14, 0), 2),
    ]));
  });
}

#[test]
fn an_unnamed_operand_keeps_the_loan_after_its_source_slot_stops_1884() {
  let cases = [
    (concat!(env!("CARGO_MANIFEST_DIR"), "/tests/edition2024/progen_1967_6607_let_chain_projected_release.rs"),
      "run", "r3", [(bb(7, 3), bb(7, 4), 0), (bb(11, 2), bb(11, 3), 1)]),
    (concat!(env!("CARGO_MANIFEST_DIR"), "/tests/known_bugs/1677_drop_holder_rhs.rs"),
      "no_destructor", "new", [(bb(7, 3), bb(7, 4), 0), (bb(5, 1), bb(5, 2), 1)]),
  ];
  for (fixture, body, holder, expected) in cases {
    check_body(fixture, body, |visitor, _| {
      let mut slots = Vec::new();
      templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
      let stops: Vec<_> = slots.iter().filter_map(|(_, event, path)| {
        if endpoints(event).0.real_name() != holder || !matches!(event, ExternalEvent::RefDie { .. }) { return None; }
        let [(_, arm)] = path.as_slice() else { return None };
        let [end] = visitor.drawn_references.ends.get(&event.get_id())?.as_slice() else { return None };
        (!end.release && visitor.row_layout.arm_end_occurrences.get(&event.get_id()) == Some(&end.fact.occurrence))
          .then_some((end.fact.occurrence.at, end.fact.occurrence.successor.unwrap(), *arm))
      }).collect();
      // The last direct use on each arm is a reborrow into a temporary.
      // Its aggregate takes the temporary after the source slot stops.
      assert_eq!(stops, expected, "{body}");
    });
  }
}

#[test]
fn an_unused_field_store_releases_each_input_loan_on_its_own_arm_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/edition2024/progen_1968_6607_field_release_on_sibling_leg.rs");
  check_body(PATH, "main", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let releases: BTreeSet<_> = slots.iter().filter_map(|(_, event, path)| {
      if endpoints(event).0.real_name() != "h.r" { return None; }
      let [end] = visitor.drawn_references.ends.get(&event.get_id())?.as_slice() else { return None };
      let [(_, arm)] = path.as_slice() else { return None; };
      (end.release && end.fact.occurrence.at == bb(5, 3)
        && visitor.row_layout.arm_end_occurrences.get(&event.get_id()) == Some(&end.fact.occurrence)).then_some((
        endpoints(event).1.real_name(), end.fact.occurrence.successor.unwrap(), *arm,
      ))
    }).collect();
    // Both call inputs contribute restrictions reaching the unused field.
    // They release immediately after the field assignment on the first leg.
    assert_eq!(releases, BTreeSet::from([
      ("s".to_owned(), bb(5, 4), 0), ("s2".to_owned(), bb(5, 4), 0),
    ]));
  });
}

#[test]
fn a_closures_capture_releases_on_the_bypass_and_after_the_call_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/loan_returned_in_one_arm_1417.rs");
  check_body(PATH, "mut_closure_called_in_then", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let releases: BTreeSet<_> = slots.iter().filter_map(|(_, event, path)| {
      let (holder, lender) = endpoints(event);
      if holder.real_name() != "c" || lender.real_name() != "b" { return None; }
      let [end] = visitor.drawn_references.ends.get(&event.get_id())?.as_slice() else { return None };
      let [(_, arm)] = path.as_slice() else { return None; };
      end.release.then_some((end.fact.occurrence.at, end.fact.occurrence.successor.unwrap(), *arm))
    }).collect();
    // The else edge skips the call. Only the other leg uses the capture
    // through the normal return of FnMut::call_mut.
    assert_eq!(releases, BTreeSet::from([(bb(1, 12), bb(4, 0), 1), (bb(2, 5), bb(3, 0), 0)]));
  });
}

#[test]
fn a_guarded_closure_capture_releases_on_each_selected_edge_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/rv3_1954_inline_calls.rs");
  // The initial discriminant can skip the guard altogether. Otherwise
  // each guard call keeps the capture through its own normal return,
  // before the guard result chooses the match body.
  let cases: &[(&str, &[(Location, Location, &[usize])])] = &[
    ("mutable_guard", &[(bb(0, 11), bb(1, 0), &[1]), (bb(3, 10), bb(4, 0), &[0])]),
    ("either_guard", &[(bb(1, 9), bb(2, 0), &[1]), (bb(5, 4), bb(6, 0), &[0, 0]),
      (bb(7, 4), bb(8, 0), &[0, 1])]),
  ];
  for &(body, expected) in cases {
    check_body(PATH, body, move |visitor, _| {
      let mut slots = Vec::new();
      templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
      let mut releases = Vec::new();
      for (_, event, path) in slots {
        let (holder, lender) = endpoints(&event);
        if matches!(event, ExternalEvent::RefDie { .. }) || holder.real_name() != "f" || lender.real_name() != "calls" {
          continue;
        }
        let id = event.get_id();
        let occurrence = visitor.row_layout.arm_end_occurrences.get(&id).expect("selected capture release edge");
        let [end] = visitor.drawn_references.ends[&id].as_slice() else { panic!("one release per occurrence") };
        assert!(end.release);
        assert_eq!(end.fact.occurrence, *occurrence);
        releases.push((occurrence.at, occurrence.successor.unwrap(), path.iter().map(|&(_, arm)| arm).collect::<Vec<_>>()));
      }
      releases.sort();
      assert_eq!(releases, expected.iter().map(|&(at, to, path)| (at, to, path.to_vec())).collect::<Vec<_>>());
    });
  }
}

#[test]
fn a_match_arm_releases_a_capture_on_its_real_mir_edge_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/loan_returned_in_one_arm_1417.rs");
  check_body(PATH, "closure_called_in_match_arm", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let mut releases = Vec::new();
    for (_, event, path) in slots {
      let (from, to) = endpoints(&event);
      if from.real_name() != "c" || to.real_name() != "b" || matches!(event, ExternalEvent::RefDie { .. }) {
        continue;
      }
      let id = event.get_id();
      let [end] = visitor.drawn_references.ends[&id].as_slice() else { panic!("one release per arm") };
      assert!(end.release);
      let [(_, arm)] = path.as_slice() else { panic!("release on a match leg") };
      assert_eq!(visitor.row_layout.arm_end_occurrences.get(&id), Some(&end.fact.occurrence));
      releases.push((end.fact.occurrence.at, end.fact.occurrence.successor.unwrap(), *arm));
    }
    releases.sort();
    // The real successor of the false edge skips c(); the imaginary successor
    // can still reach it. The other arm releases on the return from c().
    assert_eq!(releases, [(bb(3, 5), bb(9, 0), 1), (bb(4, 0), bb(5, 0), 0)]);
  });
}

#[test]
fn a_slice_binding_stops_at_the_copy_and_the_copy_releases_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/loan_returned_in_one_arm_1417.rs");
  check_body(PATH, "rest_of_a_slice_pattern", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let mut ends = Vec::new();
    for (_, event, path) in slots {
      let (from, to) = endpoints(&event);
      if !matches!(from.real_name().as_str(), "x" | "_r") || to.real_name() != "v" { continue; }
      let id = event.get_id();
      let [end] = visitor.drawn_references.ends[&id].as_slice() else { panic!("one boundary per mark") };
      assert_eq!(visitor.row_layout.arm_end_occurrences.get(&id), Some(&end.fact.occurrence));
      assert_eq!(matches!(event, ExternalEvent::RefDie { .. }), !end.release);
      let (_, arm) = path.last().expect("the inner if has its own releases");
      ends.push((end.fact.occurrence.at, end.fact.occurrence.successor.unwrap(), end.release, *arm));
    }
    ends.sort();
    // The outer pattern's failure never binds x. After the nested test,
    // only the false leg copies x, then releases the loan through _r.
    assert_eq!(ends, [
      (bb(12, 2), bb(13, 0), true, 0),
      (bb(14, 2), bb(14, 3), false, 1),
      (bb(14, 3), bb(14, 4), true, 1),
    ]);
  });
}

#[test]
fn a_repointed_reference_releases_its_two_restrictions_at_one_loop_exit_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/edition2024/progen_1968_6607_repointed_copy_hold_end.rs");
  check_body(PATH, "main", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let marks: Vec<_> = slots.iter().filter(|(_, event, _)| {
      let (holder, lender) = endpoints(event);
      holder.real_name() == "r" && lender.real_name() == "b"
    }).collect();
    let [(row, event, path)] = marks.as_slice() else { panic!("one mark on the loop's exit") };
    let id = event.get_id();
    let [(_, arm)] = path.as_slice() else { panic!("release on the leg containing the loop") };
    assert_eq!((*row, *arm), (26, 1));
    let occurrence = visitor.row_layout.arm_end_occurrences[&id];
    // The rejecting condition edge runs no body instructions. On the other
    // edge r can feed another iteration, even after r3 stops holding its copy.
    assert_eq!((occurrence.at, occurrence.successor), (bb(10, 4), Some(bb(17, 0))));
    let ends = &visitor.drawn_references.ends[&id];
    assert_eq!(ends.len(), 2);
    assert!(ends.iter().all(|end| end.release && end.fact.occurrence == occurrence));
  });
}

#[test]
fn a_loan_used_in_a_loop_releases_at_exhaustion_and_on_the_bypass_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/downgraded_ref_unused_end_1571.rs");
  check_body(PATH, "copy_in_loop", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let releases: BTreeSet<_> = slots.iter().filter_map(|(row, event, path)| {
      let (holder, lender) = endpoints(event);
      if holder.real_name() != "r0" || lender.real_name() != "s" { return None; }
      let [end] = visitor.drawn_references.ends[&event.get_id()].as_slice() else {
        panic!("one release per occurrence");
      };
      assert!(end.release);
      assert_eq!(visitor.row_layout.arm_end_occurrences[&event.get_id()], end.fact.occurrence);
      let [(_, arm)] = path.as_slice() else { panic!("release on the enclosing conditional's arm") };
      Some((end.fact.occurrence.at, end.fact.occurrence.successor.unwrap(), *arm, *row))
    }).collect();
    // The conditional can bypass the loop. In the loop, the None
    // successor skips the copy in the body and releases before cleanup.
    assert_eq!(releases, BTreeSet::from([
      (bb(2, 0), bb(14, 0), 1, 28), (bb(9, 0), bb(11, 0), 0, 27),
    ]));
  });
}

#[test]
fn releasing_a_field_loan_keeps_the_loan_used_by_formatting_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/holder_field_last_used_in_arm_1496.rs");
  check_body(PATH, "main", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let releases: BTreeSet<_> = slots.iter().filter_map(|(_, event, path)| {
      let ExternalEvent::StaticDie { from, to, still_borrowed_by, .. } = event else { return None };
      if from.real_name() != "h.r" || to.real_name() != "s" { return None; }
      let [end] = visitor.drawn_references.ends.get(&event.get_id())?.as_slice() else { return None };
      let [(_, arm)] = path.as_slice() else { return None; };
      end.release.then_some((end.fact.occurrence.at, end.fact.occurrence.successor.unwrap(),
        *arm, still_borrowed_by.clone()))
    }).collect();
    // The read of h.n ends the field's shared restriction. The formatting
    // arguments still contain a borrow of the separate reference r.
    // The other leg skips both uses and releases both loans on entry.
    assert_eq!(releases, BTreeSet::from([
      (bb(2, 2), bb(8, 0), 1, Vec::new()), (bb(3, 8), bb(3, 9), 0, vec!["r".to_owned()]),
    ]));
  });
}

#[test]
fn a_shared_field_and_its_copy_release_only_on_their_own_legs_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/edition2024/fork_edge_places_1884.rs");
  check_body(PATH, "partial", |visitor, _| {
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), None, &mut slots);
    let marks: BTreeSet<_> = slots.iter().filter_map(|(_, event, path)| {
      let (holder, lender) = endpoints(event);
      if lender.name() != "*s" || !["h.r", "q"].contains(&holder.real_name().as_str()) { return None; }
      let [(_, arm)] = path.as_slice() else { return None; };
      let ends = visitor.drawn_references.ends.get(&event.get_id())?;
      let [first, second] = ends.as_slice() else { return None; };
      assert_eq!(first.fact.occurrence, second.fact.occurrence);
      assert_eq!(first.release, second.release);
      let occurrence = first.fact.occurrence;
      Some((*arm, holder.real_name(), first.release, occurrence.at, occurrence.successor.unwrap()))
    }).collect();
    // The copy of h.r is read on the first leg. Only the field is
    // used on the other leg, so each bypass stops the unused copy.
    assert_eq!(marks, BTreeSet::from([
      (0, "h.r".to_owned(), false, bb(3, 5), bb(4, 0)),
      (0, "q".to_owned(), true, bb(4, 3), bb(5, 0)),
      (1, "q".to_owned(), false, bb(3, 5), bb(6, 0)),
      (1, "h.r".to_owned(), true, bb(6, 3), bb(7, 0)),
    ]));
  });
}

#[test]
fn holder_only_end_keeps_the_unique_immutable_loan_kind_6607() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/rv3_issues/1627_closure_unique_capture_of_mut_ref.rs");
  struct Check;
  impl rustc_driver::Callbacks for Check {
    fn config(&mut self, config: &mut rustc_interface::Config) {
      config.override_queries = Some(rustc_utils::mir::borrowck_facts::override_queries);
    }

    fn after_analysis<'tcx>(&mut self, _: &rustc_interface::interface::Compiler, tcx: rustc_middle::ty::TyCtxt<'tcx>)
      -> rustc_driver::Compilation {
      visit_fixture(tcx, PATH, "main", |_| {}, |visitor, facts| {
        let loan = facts.loans.iter().find(|loan| loan.kind == "unique").unwrap();
        let end = visitor.reference_effects.ends(loan.loan).find(|end| end.release).unwrap();
        let holder = visitor.preprocessed_events.iter().find_map(|(_, event)| match event {
          ExternalEvent::MutableDie { from, to, .. } if from.name() == "f" && to.name() == "r" => Some(from.clone()),
          _ => None,
        }).expect("closure's capture ended");
        // Exercise a holder-only mark at the compiler's actual capture end.
        let id = *visitor.unique_id;
        *visitor.unique_id += 1;
        visitor.preprocessed_events.push((end.row, ExternalEvent::RefDie {
          slot: id, id, from: holder, to: ResourceTy::Anonymous, num_curr_borrowers: 0,
        }));
        visitor.drawn_references.ends.insert(id, vec![end]);
        let body = visitor.body_facts.unwrap();
        crate::event_order::order_body(visitor, body);
        assert_eq!(visitor.row_layout.holder_end_mutability.get(&id), Some(&false));
        let title = &visitor.row_layout.holder_handoff_titles[&id];
        assert!(title.contains("unique immutable borrow ends"), "{title}");
      });
      rustc_driver::Compilation::Stop
    }
  }
  compile_fixture(PATH, &mut Check);
}

#[test]
fn a_guarded_match_releases_a_reborrow_on_its_executable_arms_1884() {
  const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/edition2024/progen_1968_6607_guarded_match_reborrow_release.rs");
  check_body(PATH, "run", |visitor, facts| {
    let child = facts.loans.iter().find(|loan| loan.direct_holders.iter().any(|h| h == "m2"))
      .expect("MIR reborrow stored in m2");
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), Some(&visitor.end_loans), &mut slots);
    for (from_block, to_block, arm) in [
      (11, 12, &[0, 0][..]),
      (9, 15, &[0, 1][..]),
      (4, 8, &[0, 2][..]),
      (3, 21, &[1][..]),
    ] {
      let boundary = visitor.reference_effects.ends(child.loan).find(|end| end.release
        && end.fact.occurrence.at.block.index() == from_block
        && end.fact.occurrence.successor.is_some_and(|loc| loc.block.index() == to_block))
        .expect("MIR records the release on this executable successor");
      let mut releases = slots.iter().filter(|(_, event, _)| {
        let (from, _) = endpoints(event);
        from.real_name() == "m2" && visitor.end_loans[&event.get_id()] == [child.loan]
          && visitor.row_layout.arm_end_occurrences.get(&event.get_id()) == Some(&boundary.fact.occurrence)
      });
      let (_, _, path) = releases.next().expect("the drawing must record this release");
      assert!(releases.next().is_none());
      assert!(path.iter().map(|&(_, arm)| arm).eq(arm.iter().copied()), "{path:?}");
    }
  });
}

#[test]
fn a_generation_passed_through_a_loop_join_releases_on_its_call_edge_1884() {
  check_body("tests/joined_call_histories_1884.rs", "same_holder", |visitor, facts| {
    // Only the final break installs b's loan in ra. All breaks pass
    // through the same take call, but only one passes this generation.
    let edge = facts.rows.iter().flat_map(|row| &row.facts).find(|event| {
      matches!(&event.fact, Fact::BorrowEnd { lender, .. } if lender == "b")
    }).expect("the compiler records the release of b");
    assert_eq!(edge.occurrence.at.block.index(), 9);
    assert_eq!(edge.occurrence.successor.unwrap().block.index(), 10);
    let mut slots = Vec::new();
    templates_in(visitor.preprocessed_events, &mut Vec::new(), Some(&visitor.end_loans), &mut slots);
    let (_, event, path) = slots.iter().find(|(_, event, _)| {
      let (from, to) = endpoints(event);
      from.real_name() == "ra" && to.real_name() == "b"
    }).expect("the rendered return of b");
    assert!(matches!(path.as_slice(), [(_, 0)]), "{path:?}");
    assert_eq!(visitor.row_layout.arm_end_occurrences.get(&event.get_id()), Some(&edge.occurrence));
  });
}
