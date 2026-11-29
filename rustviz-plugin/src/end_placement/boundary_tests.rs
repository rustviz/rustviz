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
        *line == row && from.real_name() == self.holder && (to.real_name() == self.lender
          || matches!(to, ResourceTy::Caller) && edge.caller_slot.as_ref().is_some_and(|p| p.name == self.holder))
      }).unwrap();
      let event_id = event.get_id();
      let key = (loan, edge.occurrence);
      let ends = visitor.drawn_references.ends.get(&event_id).expect("placed release lost its MIR edge");
      assert_eq!(ends.iter().map(|e| e.key()).collect::<Vec<_>>(), [key]);
      if matches!(endpoints(event).0, ResourceTy::Index(..)) || edge.end_places.iter().any(|p| !p.projection.is_empty()) {
        // A stale lender-only release need not represent a projected
        // holder end. Its ordering point must still be this exact edge.
        assert_eq!(visitor.row_layout.arm_end_occurrences.get(&event_id), Some(&edge.occurrence));
        continue;
      }
      assert!(visitor.drawn_ends(&switches).edges.contains(&key));
      // Put the recorded event on its sibling, then on the wrong row.
      // Its loan and instruction still match, but it no longer covers this edge.
      let mut sibling = path.clone();
      sibling.last_mut().unwrap().1 ^= 1;
      for (wrong_path, wrong_row) in [(sibling.as_slice(), row), (path.as_slice(), row + 1)] {
        let remove = BTreeSet::from([event_id]);
        remove_from(visitor.preprocessed_events, visitor.event_line_map, &remove);
        insert(visitor.preprocessed_events, visitor.event_line_map, wrong_path, None, (wrong_row, event.clone()), false);
        assert!(!visitor.drawn_ends(&switches).edges.contains(&key));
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
