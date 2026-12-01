use super::*;
use crate::expr_visitor::ExprVisitor;
use crate::expr_visitor_utils::collect_pat_bindings;
use crate::svg_generator::data::{ApproxNote, ExternalEvent, ResourceAccessPoint, ResourceTy};
use rustc_hir::intravisit::Visitor;
use rustc_interface::interface::Compiler;
use rustc_middle::mir::{BasicBlock, Location, TerminatorKind};
use std::collections::{BTreeMap, HashSet};

// These occurrences need not have a separate SVG dot. Inspect the same
// borrowck query and visitor as the installed plugin, before layout.
fn with_body(name: &str, check: impl Fn(TyCtxt<'_>, &BodyFacts) + Send) {
    let fixture = match name {
        "exit_with_guard" => "diverging_field_holder_1884",
        "same_projection" => "edition2024/assignment_review_p4",
        _ => "scope_drop_review",
    };
    with_fixture_body(fixture, name, check);
}

fn with_fixture_body(fixture: &str, name: &str, check: impl Fn(TyCtxt<'_>, &BodyFacts) + Send) {
    struct Check<'a, F>(&'a str, F);
    impl<F: Fn(TyCtxt<'_>, &BodyFacts) + Send> rustc_driver::Callbacks for Check<'_, F> {
        fn config(&mut self, cfg: &mut rustc_interface::Config) {
            cfg.override_queries = Some(if self.0 == "folded" {
                |session, providers| {
                    rustc_utils::mir::borrowck_facts::override_queries(session, providers);
                    providers.queries.mir_promoted = |tcx, id| {
                        let (mir, promoted) = (rustc_interface::DEFAULT_QUERY_PROVIDERS.queries.mir_promoted)(tcx, id);
                        if tcx.def_path_str(id) != "folded" { return (mir, promoted); }
                        let mut body = mir.steal();
                        share_loop_drop(&mut body);
                        (tcx.alloc_steal_mir(body), promoted)
                    };
                }
            } else { rustc_utils::mir::borrowck_facts::override_queries });
        }
        fn after_analysis<'tcx>(&mut self, _: &Compiler, tcx: TyCtxt<'tcx>) -> rustc_driver::Compilation {
            let id = tcx.hir_body_owners().find(|id| tcx.def_path_str(*id) == self.0).unwrap();
            let bwf = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, id);
            (self.1)(tcx, &body::body_facts(tcx, bwf, self.0.into()));
            rustc_driver::Compilation::Stop
        }
    }
    let sysroot = std::process::Command::new("rustc").args(["--print", "sysroot"]).output().unwrap();
    let path = format!("{}/tests/{fixture}.rs", env!("CARGO_MANIFEST_DIR"));
    let args = ["rustc", &path, "--sysroot", std::str::from_utf8(&sysroot.stdout).unwrap().trim(),
        "--edition=2024", "--crate-type=lib", "-Awarnings", "-Zmir-opt-level=0", "-Zmaximal-hir-to-mir-coverage"].map(str::to_owned);
    rustc_driver::run_compiler(&args, &mut Check(name, check));
}

fn check_reference_join(func: &str, column: &str, expected_arms: usize) {
    with_fixture_body("reference_arm_privileges_1962", func, move |tcx, facts| {
        let bwf = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, facts.def_id.expect_local());
        let body = &bwf.body;
        let local = facts.bindings.columns[column][0];
        let mut joins = facts.joins.iter();
        let (branch, join) = joins.next().unwrap();
        assert!(joins.next().is_none());
        assert_eq!(join.incoming.len(), expected_arms);
        for edge in &join.incoming {
            let at = edge.from;
            let block = &body[at.block];
            if expected_arms == 1 {
                assert_eq!(at.successor_within_block(), join.at);
                assert!(matches!(&block.statements[at.statement_index].kind,
                    rustc_middle::mir::StatementKind::Assign(write) if write.0.as_local() == Some(local)));
            } else {
                assert_eq!(at, body.terminator_loc(at.block));
                assert!(matches!(block.terminator().kind,
                    TerminatorKind::Call { destination, target: Some(to), .. }
                        if destination.as_local() == Some(local) && to.start_location() == join.at));
            }
        }
        let arms: Vec<_> = facts.arm_boundaries[branch].values().filter_map(|arm| arm.join.as_ref()).collect();
        assert_eq!(arms.len(), expected_arms);
        for arm in arms {
            assert_eq!(arm.state.get(column), Some(&"own"), "{func} arm before initialization");
        }
    });
}

#[test]
fn issue_1962_let_else_join_follows_the_pattern_store() {
    check_reference_join("bind_on_success", "p", 1);
}

#[test]
fn issue_1962_call_join_follows_the_return_edge() {
    check_reference_join("call_result", "result", 2);
}

#[test]
fn issue_1966_switch_release_belongs_to_the_selected_entry() {
    with_fixture_body("else_if_condition_row_1380", "repro", |tcx, facts| {
        use super::legs::Boundary;
        let bwf = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, facts.def_id.expect_local());
        let slot = facts.bindings.columns["r"][0];
        let (from, to, loan) = facts.rows.iter().flat_map(|row| &row.facts).find_map(|event| {
            let Fact::BorrowEnd { loan, .. } = event.fact else { return None };
            let Occurrence { at, successor: Some(to), .. } = event.occurrence else { return None };
            let takes_switch = at == bwf.body.terminator_loc(at.block)
                && matches!(bwf.body[at.block].terminator().kind, TerminatorKind::SwitchInt { .. });
            (takes_switch && event.end_places.iter().any(|place| place.local == slot.index()))
                .then_some((at, to, loan))
        }).expect("rustc ends r's loan on the successor that skips look(r)");
        let selected = facts.entered(from, Some(to)).expect("a real switch successor enters the empty arm");
        let point = SegmentPoint::Edge { from, to };
        let route = facts.legs.arm(selected).expect("selected arm route");
        assert!(route.entries.contains(&point));
        let [sample] = facts.legs.samples.iter().filter(|sample| sample.output == point).collect::<Vec<_>>()[..]
            else { panic!("the release must have one approach on the selected leg") };
        assert_eq!(sample.boundary, Boundary::ArmEntry(selected));
        assert_eq!(sample.input, SegmentPoint::Before(from));
        assert!(sample.leg.contains(&selected));
        let state = |point| facts.segment_points.get(&point).or_else(|| facts.row_plan_points.get(&point)).unwrap();
        assert!(state(sample.input).holds["r"].contains(&loan));
        assert!(state(sample.output).holds.get("r").is_none_or(|loans| !loans.contains(&loan)));
    });
}

#[test]
fn issue_1966_break_cleanup_keeps_its_call_release() {
    with_fixture_body("while_let_binding_kinds", "main", |tcx, facts| {
        let bwf = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, facts.def_id.expect_local());
        let slot = facts.bindings.columns["a"][0];
        let points: Vec<_> = facts.scope_ends.for_place(slot, "a").iter()
            .filter_map(|end| facts.legs.cleanup_releases.get(&(slot, end.input()?))).collect();
        assert!(!points.is_empty());
        for &point in points {
            let SegmentPoint::Edge { from, to } = point else { panic!("expected a call return edge") };
            assert_eq!(from, bwf.body.terminator_loc(from.block));
            assert!(matches!(bwf.body[from.block].terminator().kind,
                TerminatorKind::Call { target: Some(target), .. } if target.start_location() == to));
            assert!(facts.rows.iter().flat_map(|row| &row.facts).any(|event|
                event.occurrence.at == from && event.occurrence.successor == Some(to)
                    && matches!(event.fact, Fact::BorrowEnd { .. })
                    && event.end_places.iter().any(|place| place.local == slot.index())));
        }
    });
}

#[test]
fn issue_1966_shared_storage_end_keeps_both_inputs() {
    with_fixture_body("for_copy_elems_1372", "main", |tcx, facts| {
        let bwf = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, facts.def_id.expect_local());
        let body = &bwf.body;
        let local = facts.bindings.columns["y"][0];
        let mut incoming = BTreeMap::new();
        for input in facts.legs.cleanup.values().flatten().filter(|input| input.place.local == local) {
            let at = input.effect.at;
            assert!(matches!(body[at.block].statements[at.statement_index].kind,
                rustc_middle::mir::StatementKind::StorageDead(slot) if slot == local));
            assert_eq!(input.effect.successor, Some(at.successor_within_block()));
            let SegmentPoint::Edge { from, to } = input.incoming else { panic!("expected a join edge") };
            assert_eq!(to.block, at.block);
            assert!(input.runs);
            assert_eq!(input.cells.locals.get("y"), Some(&Some(local)));
            assert_eq!(input.cells.state.get("y"), Some(&"own"));
            incoming.insert(from.block, to.block);
        }
        // Both the printing and the bypass arms leave the copied item
        // initialized at the common loop-iteration storage boundary.
        assert_eq!(incoming.iter().map(|(from, to)| (from.index(), to.index())).collect::<Vec<_>>(),
            [(15, 17), (16, 17)]);
    });
}

#[test]
fn issue_1966_irrefutable_if_let_keeps_its_selected_join_input() {
    with_fixture_body("dead_else_1873", "deferred", |_, facts| {
        let (branch, join) = facts.joins.iter().next().unwrap();
        assert_eq!(join.incoming.iter().filter(|edge| edge.runs).map(|edge| edge.arm)
            .collect::<Vec<_>>(), [Some(0)]);
        let bounds = &facts.arm_boundaries[branch][&0];
        assert!(bounds.join_runs);
        assert_eq!(bounds.join.as_ref().unwrap().state["value"], "own");
    });
}

#[test]
fn issue_1966_join_inputs_follow_guards_nested_arms_and_break_cleanup() {
    for (name, expected) in [
        ("guarded_match", &[&[0, 1][..]][..]),
        ("let_else_store", &[&[1][..]][..]),
        ("nested_join", &[&[0, 1][..], &[0, 1]][..]),
        ("loop_in_arm", &[&[0, 1][..]][..]),
    ] {
        with_fixture_body("arm_join_boundaries_1966", name, move |_, facts| {
            let arms: Vec<_> = facts.joins.iter().map(|(branch, join)| {
                let mut arms: Vec<_> = join.incoming.iter().filter(|edge| edge.runs).map(|edge| {
                    let arm = edge.arm.expect("each executable input has a selected arm");
                    let bounds = &facts.arm_boundaries[branch][&arm];
                    assert!(bounds.join_runs);
                    assert_eq!(bounds.join.as_ref().unwrap().state["saved"], "own", "{name}, arm {arm}");
                    arm
                }).collect();
                arms.sort_unstable();
                arms.dedup();
                arms
            }).collect();
            assert_eq!(arms, expected, "{name}");
        });
    }
}

#[test]
fn scope_review_ordinary_unwind_drops_live_argument() {
    with_body("unwind", |tcx, facts| {
        let bwf = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, facts.def_id.expect_local());
        let call = bwf.body.basic_blocks.iter().find(|bb| matches!(&bb.terminator().kind,
            TerminatorKind::Call { func, .. } if func.place().is_some())).unwrap().terminator();
        let site = call.source_info.span.source_callsite();
        assert!(facts.scope_ends.at_exit(site).any(|(_, n, e)| n == "text" && e.effect == ScopeDrop::Whole));
    });
}

#[test]
fn scope_review_process_exit_skips_cleanup() {
    with_body("exit_with_guard", |tcx, facts| {
        let bwf = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, facts.def_id.expect_local());
        let call = bwf.body.basic_blocks.iter().find(|bb| matches!(bb.terminator().kind,
            TerminatorKind::Call { target: None, .. })).unwrap().terminator();
        assert!(!facts.scope_ends.at_exit(call.source_info.span.source_callsite()).any(|(_, n, _)| n == "text" || n == "guard"));
    });
}

#[test]
fn scope_review_return_ends_plain_argument_storage() {
    with_body("early", |tcx, facts| {
        let text = |span| tcx.sess.source_map().span_to_snippet(span).unwrap();
        let local = facts.bindings.columns["plain"][0];
        assert!(facts.scope_ends.for_place(local, "plain").iter().any(|e|
            e.site.is_some_and(|site| text(site) == "return") && e.has_value && e.effect == ScopeDrop::Storage));
    });
}

#[test]
fn scope_review_merged_effect_is_independent_of_operand_order() {
    with_body("early", |_, facts| {
        let local = facts.bindings.columns["plain"][0];
        let mut whole = facts.scope_ends.for_place(local, "plain")[0].clone();
        whole.site = None;
        whole.effect = ScopeDrop::Whole;
        whole.flag = false;
        let mut tested = whole.clone();
        tested.flag = true;
        let mut empty = tested.clone();
        empty.effect = ScopeDrop::Empty;
        for inputs in [[&whole, &tested, &empty], [&whole, &empty, &tested], [&empty, &whole, &tested],
            [&empty, &tested, &whole], [&tested, &whole, &empty], [&tested, &empty, &whole]] {
            assert_eq!(ScopeEnd::across(&inputs).unwrap().effect, ScopeDrop::ByPath);
        }
    });
}

fn with_visitor(name: &str, check: impl Fn(&ExprVisitor<'_, '_>) + Send) {
    with_fixture_visitor("scope_drop_review", name, move |visitor| check(visitor));
}

fn with_fixture_visitor(fixture: &str, name: &str, check: impl Fn(&mut ExprVisitor<'_, '_>) + Send) {
    with_fixture_body(fixture, name, move |tcx, facts| {
        let local = facts.def_id.expect_local();
        let bwf = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, local);
        let hir = tcx.hir_body_owned_by(local);
        let src = std::fs::read_to_string(format!("{}/tests/{fixture}.rs", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let lines: BTreeMap<_, _> = src.lines().enumerate().map(|(i, line)| (i + 1, line.to_owned())).collect();
        let mut annotations = lines.iter().map(|(&i, s)| (i, vec![s.clone()])).collect();
        let mut line_events = lines.keys().map(|&i| (i, Vec::new())).collect();
        let (mut events, mut ids, mut next, skip) = (Vec::new(), Default::default(), 0, HashSet::new());
        let mut visitor = ExprVisitor::new(tcx, &bwf.body, hir, bwf, Some(facts), facts.first_line,
            &mut line_events, &mut events, 1, &lines, &mut annotations, &mut ids, &mut next, false, &skip);
        visitor.facts = Some(facts);
        visitor.visit_body(hir);
        check(&mut visitor);
    });
}

fn check_straight_owner_end(fixture: &str, name: &str, column: &'static str,
    effect: ScopeDrop, explicit: bool, ordinary: bool, initialized: bool,
) {
    with_fixture_visitor(fixture, name, move |v| {
        let rap = v.raps.get(column).unwrap().rap.clone();
        let (_, ExternalEvent::GoOutOfScope { id, exit_site, early: None, .. }) =
            v.scope_event(rap, v.facts.unwrap().last_line, None).unwrap() else { panic!("expected a scope mark") };
        let end = &v.row_layout.scope_ends[&id];
        assert_eq!(exit_site.is_some(), explicit);
        assert_eq!(end.effect, effect);
        // Each counterexample satisfies the old initialization guard.
        assert!(end.has_value);
        assert!(!end.payload_moved && !end.payload_maybe);
        assert_eq!(end.normal_effect().is_some(), ordinary);
        assert_eq!(end.definitely_initialized, initialized);
        assert_eq!(end.is_exact_initialized_normal(), ordinary && initialized);
    });
}

#[test]
fn straight_owner_end_excludes_an_explicit_return() {
    check_straight_owner_end("p4_scope_and_private_field", "explicit_exit", "x", ScopeDrop::Storage, true, false, true);
}

#[test]
fn straight_owner_end_excludes_a_closing_brace_summary() {
    check_straight_owner_end("inner_block_before_all_exit_1139", "panics", "c", ScopeDrop::ExitStorage, false, false, true);
}

#[test]
fn straight_owner_end_requires_initialization_on_every_path() {
    check_straight_owner_end("p4_scope_and_private_field", "conditional_value", "resource", ScopeDrop::Conditional, false, true, false);
    check_straight_owner_end("p4_scope_and_private_field", "normal_end", "x", ScopeDrop::Storage, false, true, true);
}

#[test]
fn straight_display_move_uses_the_call_operand() {
    with_fixture_visitor("straight_display_windows_1966", "owner_window", |v| {
        crate::event_order::order_body(v, v.facts.unwrap());
        let local = v.raps["text"].rap.scope_local().unwrap();
        let receipt = v.preprocessed_events.iter().find_map(|(_, event)| match event {
            ExternalEvent::Bind { to: ResourceTy::Value(to), id, .. }
            | ExternalEvent::Move { to: ResourceTy::Value(to), id, .. } if to.scope_local() == Some(local) => Some(id),
            _ => None,
        }).unwrap();
        let point = v.row_layout.direct_receipts[receipt];
        let SegmentPoint::After(at) = point else { panic!("ownership starts after the receipt") };
        assert_eq!(at, v.mir_body.terminator_loc(at.block));
        assert!(matches!(v.mir_body[at.block].terminator().kind,
            TerminatorKind::Call { destination, target: Some(_), .. } if destination.as_local() == Some(local)));
        assert_eq!(v.facts.unwrap().segment_points[&point].state["text"], "own");
        let id = v.preprocessed_events.iter().find_map(|(_, event)| match event {
            ExternalEvent::Move { from: ResourceTy::Value(from), id, .. } if from.scope_local() == Some(local) => Some(id),
            _ => None,
        }).unwrap();
        let &(source, point) = v.row_layout.direct_moves.get(id).expect("the move mark identifies its operand");
        assert_eq!(source, local);
        let SegmentPoint::After(at) = point else { panic!("the window ends at the move") };
        use rustc_middle::mir::{Operand, Rvalue, StatementKind};
        let block = &v.mir_body[at.block];
        let StatementKind::Assign(write) = &block.statements[at.statement_index].kind else {
            panic!("the call operand is staged by moving the binding");
        };
        assert!(matches!(write.1, Rvalue::Use(Operand::Move(place)) if place.as_local() == Some(local)));
        assert!(matches!(&block.terminator().kind, TerminatorKind::Call { args, .. }
            if matches!(args[0].node, Operand::Move(place) if place == write.0)));
        assert_eq!(v.facts.unwrap().segment_points[&point].state["text"], "moved");
    });
}

#[test]
fn straight_display_reference_end_names_the_definition() {
    with_fixture_visitor("straight_display_windows_1966", "reference_window", |v| {
        v.emit_borrow_ends();
        crate::event_order::order_body(v, v.facts.unwrap());
        let local = v.raps["r"].rap.ref_local().unwrap();
        let events = v.preprocessed_events.iter().map(|(_, event)| event);
        let receipt = events.clone().find_map(|event| match event {
            ExternalEvent::StaticBorrow { to: ResourceTy::Value(to), id, .. } if to.ref_local() == Some(local) => Some(id),
            _ => None,
        }).unwrap();
        let end = events.clone().find_map(|event| match event {
            ExternalEvent::StaticDie { from: ResourceTy::Value(from), id, .. } if from.ref_local() == Some(local) => Some(id),
            _ => None,
        }).unwrap();
        let boundary = v.row_layout.direct_reference_ends.get(end).expect("the release identifies its generation");
        assert_eq!(boundary.slot.local, local);
        assert!(boundary.slot.projection.is_empty());
        assert_eq!(boundary.definitions.len(), 1);
        let at = boundary.definitions.first().unwrap().at;
        assert_eq!(v.row_layout.direct_receipts[receipt], SegmentPoint::After(at));
        assert!(matches!(&v.mir_body[at.block].statements[at.statement_index].kind,
            rustc_middle::mir::StatementKind::Assign(write)
                if write.0.as_local() == Some(local) && matches!(write.1, rustc_middle::mir::Rvalue::Ref(..))));
        assert!(v.facts.unwrap().rows.iter().flat_map(|row| &row.facts).any(|fact|
            matches!(fact.fact, crate::facts::Fact::BorrowEnd { .. }) && fact.occurrence == boundary.end));
    });
}

fn release_events(events: &[(usize, ExternalEvent)], row: usize, out: &mut Vec<ExternalEvent>) {
    for (line, event) in events {
        match event {
            ExternalEvent::Branch { branches, .. } => {
                for arm in branches {
                    release_events(&arm.e_data, row, out);
                }
            }
            ExternalEvent::StaticDie { .. } | ExternalEvent::MutableDie { .. } | ExternalEvent::RefDie { .. }
                if *line == row => out.push(event.clone()),
            _ => {}
        }
    }
}

#[test]
fn sibling_release_marks_follow_their_own_call_returns() {
    with_fixture_visitor("labeled_block_move_in_arm_1531", "local", |v| {
        v.emit_borrow_ends();
        let m = v.raps["m"].rap.ref_local().unwrap();
        let s = v.raps["s"].rap.owner_local().unwrap();
        let body = v.mir_body;
        let store = Location { block: BasicBlock::from_usize(1), statement_index: 2 };
        for (row, block) in [(8, 4), (11, 6)] {
            let mut ends = Vec::new();
            release_events(v.preprocessed_events, row, &mut ends);
            let lender = ends.iter().find_map(|event| match event {
                ExternalEvent::MutableDie { from: ResourceTy::Value(from), to: ResourceTy::Value(to), id, .. }
                    if from.ref_local() == Some(m) && to.owner_local() == Some(s) => Some(*id),
                _ => None,
            }).expect("the lender has a mark on the return row");
            let occurrence = v.row_layout.arm_end_occurrences.get(&lender).expect("the return has its own MIR edge");
            assert_eq!(occurrence.at, body.terminator_loc(BasicBlock::from_usize(block)));
            assert!(matches!(body[occurrence.at.block].terminator().kind, TerminatorKind::Call { target: Some(to), .. }
                if occurrence.successor == Some(to.start_location())));
            let holder = ends.iter().find_map(|event| match event {
                ExternalEvent::RefDie { from: ResourceTy::Value(from), id, .. } if from.ref_local() == Some(m) =>
                    v.row_layout.direct_reference_ends.get(id),
                _ => None,
            }).expect("the holder has a separate mark");
            assert_eq!(holder.end, *occurrence);
            assert_eq!(holder.definitions.iter().map(|definition| definition.at).collect::<Vec<_>>(), [store]);
        }
    });
}

#[test]
fn alternative_reaching_definitions_share_one_holder_mark() {
    with_fixture_visitor("repoint_ref_cond_call_loan_1557", "in_if", |v| {
        v.emit_borrow_ends();
        let local = v.raps["r2"].rap.ref_local().unwrap();
        let mut events = Vec::new();
        release_events(v.preprocessed_events, 30, &mut events);
        let mut holders = events.iter().filter_map(|event| match event {
            ExternalEvent::RefDie { from: ResourceTy::Value(from), to: ResourceTy::Anonymous, id, .. }
                if from.ref_local() == Some(local) => v.row_layout.direct_reference_ends.get(id),
            _ => None,
        });
        let holder = holders.next().expect("the selected switch edge ends the old value");
        assert!(holders.next().is_none());
        assert_eq!(holder.slot.local, local);
        assert!(holder.slot.projection.is_empty());
        let body = v.mir_body;
        assert_eq!(holder.end.at, body.terminator_loc(BasicBlock::from_usize(9)));
        assert_eq!(holder.end.successor, Some(BasicBlock::from_usize(10).start_location()));
        assert_eq!(holder.definitions.iter().map(|definition| (definition.at.block.index(), definition.at.statement_index))
            .collect::<Vec<_>>(), [(5, 2), (7, 0)]);
    });
}

fn with_fixture_layout(
    fixture: &str, name: &str, column: &str,
    check: impl Fn(crate::svg_generator::data::VisualizationData, u64) + Send,
) {
    use crate::facts::table::{FunctionStart, StateTable};
    use crate::svg_generator::{data::VisualizationData, svg_frontend::svg_generation::render_svg};

    let src = std::fs::read_to_string(format!("{}/tests/{fixture}.rs", env!("CARGO_MANIFEST_DIR"))).unwrap();
    with_fixture_visitor(fixture, name, move |v| {
        v.emit_borrow_ends();
        v.mark_temp_moves(0);
        let facts = v.facts.unwrap();
        let start = FunctionStart { body: facts.def_id, line: facts.first_line };
        #[expect(clippy::disallowed_methods, reason = "the fixture only uses these column hashes as map keys")]
        let columns: Vec<_> = v.raps.values().map(|data| *data.rap.hash()).collect();
        let hash = *v.raps[column].rap.hash();
        let table = StateTable::from_facts(&CrateFacts {
            version: VERSION, bodies: vec![body::body_facts(v.tcx, v.bwf, name.into())], errors: Vec::new(),
        });
        let mut row_layout = std::mem::take(&mut v.row_layout);
        v.record_assignment_order(&mut row_layout.assignment_order);
        let mut vd = VisualizationData {
            fn_start_lines: columns.iter().map(|&h| (h, start.line)).collect(),
            fn_source_lines: columns.into_iter().map(|h| (h, start)).collect(),
            state_table: table,
            row_layout,
            preprocess_external_events: std::mem::take(v.preprocessed_events),
            event_line_map: std::mem::take(v.event_line_map),
            ..Default::default()
        };
        render_svg(&src, &src, &mut vd, &HashSet::new());
        check(vd, hash);
    });
}

fn with_display_windows(
    name: &str, column: &str,
    check: impl Fn(&[(usize, usize, crate::svg_generator::data::State)], &[(usize, crate::svg_generator::data::Event)]) + Send,
) {
    with_fixture_layout("straight_display_windows_1966", name, column, move |vd, hash| {
        let timeline = &vd.timelines[&hash];
        use crate::svg_generator::data::{Event, State};
        use crate::svg_generator::svg_frontend::row_plan;
        let plan = row_plan::plan(&vd, timeline);
        let (plan, history) = timeline.history.iter().find_map(|(_, event)| {
            let Event::Branch { branch_history, id, .. } = event else { return None };
            let (index, arm) = branch_history.iter().enumerate().find(|(_, arm)| !arm.e_data.is_empty())?;
            Some((plan.arms.get(&(*id, index))?, arm.e_data.as_slice()))
        }).unwrap_or((&plan, timeline.history.as_slice()));
        let mut windows = Vec::new();
        let mut end = 1;
        for interval in &plan.intervals {
            let (from, to) = (interval.from.row, interval.to.row);
            if end < from { windows.push((end, from, State::OutOfScope)); }
            let state = plan.cell(interval.cell).state();
            match windows.last_mut() {
                Some((_, end, previous)) if *end == from && *previous == state
                    && interval.from.kind == row_plan::BoundaryKind::Continuation => *end = to,
                _ => windows.push((from, to, state)),
            }
            end = to;
        }
        windows.push((end, timeline.history.last().map_or(end, |(row, _)| end.max(*row)), State::OutOfScope));
        check(&windows, history);
    });
}

#[test]
fn issue_1966_synthetic_parameter_has_its_abi_projection() {
    use super::table::Init;
    use rustc_middle::mir::Location;
    with_fixture_layout("straight_display_windows_1966", "projected_parameter_window", "(parameter)", |vd, hash| {
        let place = &vd.row_layout.synthetic_places[&hash];
        assert_eq!(place.local.index(), 1, "the caller's tuple is the first MIR argument");
        assert_eq!(place.projection, [EndProjection::Field(0)]);
        let cell = vd.state_table.synthetic_point_cell(vd.fn_source_lines[&hash], place,
            SegmentPoint::Before(Location::START)).expect("the parameter field is initialized on entry");
        assert_eq!(cell.init, Init::Own);
    });
}

#[test]
fn issue_1966_synthetic_extended_field_has_its_own_loan() {
    use super::table::Init;
    with_fixture_layout("straight_display_windows_1966", "projected_extended_window", "(temporary).1", |vd, hash| {
        let place = &vd.row_layout.synthetic_places[&hash];
        assert_eq!(place.projection, [EndProjection::Field(1)]);
    });
    with_fixture_body("straight_display_windows_1966", "projected_extended_window", |_, facts| {
        let local = facts.temps.iter().find(|temp| temp.extended).expect("the tuple temporary").local;
        let place = TransientPlace { local, projection: vec![EndProjection::Field(1)] };
        let sibling = TransientPlace { local, projection: vec![EndProjection::Field(0)] };
        let loan = facts.loans.iter().find(|loan| loan.lender_local == Some(local))
            .expect("borrow of the second field");
        let cells = &facts.segment_points[&SegmentPoint::After(loan.issue.unwrap())].synthetic;
        let read = |key| cells.get(key).expect("field boundary");
        assert_eq!(read(&place).init, Init::Own);
        assert!(read(&place).lent.iter().any(|lent| lent.loan == loan.loan && lent.kind == "shared"));
        assert_eq!(read(&sibling).init, Init::Own);
        assert!(read(&sibling).lent.is_empty());
    });
}

#[test]
fn issue_1966_synthetic_cleanup_keeps_each_incoming_edge() {
    use super::table::{FunctionStart, Init, StateTable};
    with_fixture_body("straight_display_windows_1966", "shared_temporary_cleanup", |tcx, facts| {
        let bwf = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, facts.def_id.expect_local());
        let body = &bwf.body;
        let check = |facts: &BodyFacts, table: &StateTable| {
            let function = FunctionStart { body: facts.def_id, line: facts.first_line };
            let mut checked = 0;
            for (bb, block) in body.basic_blocks.iter_enumerated() {
                let TerminatorKind::Drop { place, .. } = block.terminator().kind else { continue };
                if block.is_cleanup || !facts.temporary(place.local).is_some_and(|temp| temp.conditional) { continue; }
                let drop = body.terminator_loc(bb);
                let key = TransientPlace::new(tcx, place);
                let cell = |point| table.synthetic_point_cell(function, &key, point).expect("cleanup boundary");
                assert!(facts.joins.keys().any(|&join|
                    table.synthetic_join_maybe_assigned(facts.def_id, join, &key)),
                    "the conditional joins a creation edge and an untouched edge");
                let inputs = table.synthetic_cleanup_inputs(function, &key, drop).expect("shared cleanup inputs");
                let field = TransientPlace { local: place.local, projection: vec![EndProjection::Field(0)] };
                let field_inputs = table.synthetic_cleanup_inputs(function, &field, drop)
                    .expect("the shared drop also ends the projected guard");
                assert_eq!(inputs.len(), 2);
                assert_eq!(field_inputs.len(), 2);
                assert_eq!(cell(SegmentPoint::Before(drop)).init, Init::Maybe);
                assert!(!cell(SegmentPoint::After(drop)).init.has_value());
                for (&point, leg) in inputs {
                    let incoming = cell(point);
                    let projected = &field_inputs[&point];
                    assert_eq!(projected.remainder.value, leg.remainder.value);
                    assert_eq!(projected.before.init, leg.before.init);
                    assert!(!projected.after.init.has_value());
                    assert!(!leg.after.init.has_value());
                    match leg.remainder.value {
                        TempValue::Whole => {
                            assert_eq!(incoming.init, Init::Own);
                            assert!(!incoming.holds.is_empty(), "the guard keeps its borrow through cleanup");
                            assert_eq!(leg.before.init, Init::Own);
                            assert!(!leg.before.holds.is_empty(), "the destructor uses this guard's borrow");
                        }
                        TempValue::Empty => {
                            assert_eq!(incoming.init, Init::Unassigned);
                            assert!(incoming.holds.is_empty());
                            assert_eq!(leg.before.init, Init::Unassigned);
                            assert!(leg.before.holds.is_empty());
                        }
                        other => panic!("the edge identifies a whole or absent guard, got {other:?}"),
                    }
                }
                assert!(inputs.values().any(|leg| leg.remainder.value == TempValue::Whole));
                assert!(inputs.values().any(|leg| leg.remainder.value == TempValue::Empty));
                checked += 1;
            }
            assert_eq!(checked, 2);
        };
        let rebuilt = body::body_facts(tcx, bwf, "shared_temporary_cleanup".to_owned());
        let table = StateTable::from_facts(&CrateFacts { version: VERSION, bodies: vec![rebuilt], errors: Vec::new() });
        check(facts, &table);
    });
}

fn check_owner_arm_join(name: &str, arm: usize, expected: crate::facts::table::Init) {
    use crate::svg_generator::data::Event;

    with_fixture_layout("arm_join_boundaries_1966", name, "value", move |vd, hash| {
        let timeline = &vd.timelines[&hash];
        let event = timeline.history.iter().map(|(_, event)| event)
            .find(|event| matches!(event, Event::Branch { .. })).expect("a fork on the owner's column");
        let Event::Branch { branch_history, .. } = event else { unreachable!() };
        let cell = vd.state_table.executable_arm_join_cell(vd.fn_source_lines[&hash],
            branch_history[arm].source.unwrap(), &timeline.resource_access_point).unwrap();
        assert_eq!(cell.init, expected);
        assert!(cell.lent.is_empty());
    });
}

#[test]
fn owner_arm_join_follows_its_guard_cleanup_1966() {
    // The guard's Drop runs while the String is mutably borrowed. At the
    // join the owner is whole and can be used to append to that String.
    check_owner_arm_join("owner_after_arm_cleanup", 1, crate::facts::table::Init::Own);
}

#[test]
fn owner_arm_join_has_no_value_after_its_move_1966() {
    // The argument of drop consumes this String only on the first arm.
    check_owner_arm_join("owner_moved_before_join", 0, crate::facts::table::Init::Moved);
}

#[test]
fn arm_with_a_nonreturning_call_has_a_terminal_boundary_1966() {
    use crate::facts::schema::SegmentPoint;
    use rustc_middle::mir::UnwindAction;

    with_fixture_body("unwind_paths_1884", "payload", |tcx, facts| {
        let body = &rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(
            tcx, facts.def_id.expect_local(),
        ).body;
        let calls: Vec<_> = body.basic_blocks.iter_enumerated().filter_map(|(block, data)| {
            matches!(data.terminator().kind, TerminatorKind::Call {
                target: None, unwind: UnwindAction::Cleanup(_), ..
            }).then(|| body.terminator_loc(block))
        }).collect();
        let [call] = calls.as_slice() else { panic!("expected one call with only an unwind successor") };
        assert!(facts.legs.terminals.iter().any(|(_, leg, point)| {
            !leg.is_empty() && *point == SegmentPoint::Before(*call)
        }));
    });
}

#[test]
fn owner_passive_arm_connects_its_own_boundaries_1966() {
    use crate::svg_generator::data::{Event, LineState, State};

    with_fixture_layout("arm_join_boundaries_1966", "owner_with_passive_arm", "value", |vd, hash| {
        let history = &vd.timelines[&hash].history;
        let fork = history.iter().position(|(_, event)| matches!(event, Event::Branch { .. })).unwrap();
        let receipt = &history[fork - 1].1;
        assert!(matches!(receipt, Event::Acquire { .. }));
        let Event::Branch { branch_history, .. } = &history[fork].1
            else { unreachable!() };
        assert!(branch_history[1].e_data.is_empty());
        let mut vd = vd;
        vd.populate_arm_boundaries();
        let timeline = &vd.timelines[&hash];
        let Event::Branch { branch_history, id, .. } = &timeline.history[fork].1
            else { unreachable!() };
        let arm = &branch_history[1];
        let full = State::FullPrivilege { s: LineState::Full };
        assert_eq!(arm.entry_state, Some(full.clone()));
        let plan = crate::svg_generator::svg_frontend::row_plan::plan(&vd, timeline);
        let arm_plan = &plan.arms[&(*id, 1)];
        assert!(arm_plan.intervals.iter().any(|interval| arm_plan.cell(interval.cell).state() == full));
    });
}

fn check_owner_after_breaks(name: &str, expected: crate::svg_generator::data::State) {
    use crate::svg_generator::data::Event;

    with_fixture_layout("break_join_boundaries_1966", name, "text", move |vd, hash| {
        let Event::Branch { id, branch_history, .. } = vd.timelines[&hash].history
            .iter().find_map(|(_, event)| matches!(event, Event::Branch { .. }).then_some(event)).unwrap()
            else { unreachable!() };
        let rap = &vd.timelines[&hash].resource_access_point;
        assert_eq!(vd.display_loop_exit_state(rap, *id, branch_history), expected);
    });
}

#[test]
fn iterator_exhaustion_preserves_the_hidden_storage_input_1884() {
    for (fixture, function, last_next) in [
        ("exit_loop_body_all_exit", "f", false),
        ("loop_exhaustion_paths_1864", "two_breaks", true),
    ] {
        with_fixture_body(fixture, function, move |tcx, facts| {
            let [iterator] = facts.iterators.as_slice() else { panic!("one lowered iterator") };
            let mut loops = facts.loops.values();
            let [release] = loops.next().unwrap().exhaustion_releases.as_slice() else { panic!("one None release") };
            assert!(loops.next().is_none());
            let body = &rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, facts.def_id.expect_local()).body;
            let to = release.edge.successor.unwrap();
            assert!(super::iterator_exhaustion(tcx, body, to).is_some());
            assert_eq!(release.storage.local, iterator.storage);
            assert_ne!(release.storage.local, facts.bindings.columns["xs"][0]);
            if last_next {
                use rustc_middle::mir::{Rvalue, StatementKind};
                assert_eq!(release.input_at.block, iterator.next.block);
                assert!(release.input_at.statement_index < iterator.next.statement_index);
                let statement = &body[release.input_at.block].statements[release.input_at.statement_index];
                assert!(matches!(&statement.kind, StatementKind::Assign(write)
                    if matches!(write.1, Rvalue::Ref(_, _, place) if place.as_local() == Some(iterator.storage))));
            } else {
                assert_eq!(release.input_at, release.edge.at);
            }
            assert!(release.before.holds.contains(&release.loan));
            assert!(!release.after.holds.contains(&release.loan));
        });
    }
}

#[test]
fn owner_continuation_follows_its_break_cleanup_1966() {
    use crate::svg_generator::data::{LineState, State};
    check_owner_after_breaks("owner_after_break_cleanup", State::FullPrivilege { s: LineState::Full });
}

#[test]
fn owner_continuation_cannot_read_after_a_break_moves_it_1966() {
    use crate::svg_generator::data::{ResourceTy, State};
    check_owner_after_breaks("owner_moved_before_break_join",
        State::ResourceMoved { move_at_line: 0, move_to: ResourceTy::Anonymous, dropped_by_hand: false });
}

fn check_owner_break_join(name: &str, span_tail: crate::svg_generator::data::State, expected: Option<(bool, Vec<usize>)>) {
    use crate::svg_generator::data::Event;
    use crate::svg_generator::svg_frontend::timeline_panel::break_join_dot;

    with_fixture_layout("break_join_boundaries_1966", name, "text", move |vd, hash| {
        let timeline = &vd.timelines[&hash];
        let mut event = timeline.history.iter().find_map(|(_, event)| {
            matches!(event, Event::Branch { .. }).then(|| event.clone())
        }).expect("a fork on the owner's column");
        let Event::Branch { branch_history, .. } = &mut event else { unreachable!() };
        assert_eq!(branch_history.len(), 2);
        // Replace the display spans with the opposite availability so
        // only the compiler edges can give the dot the correct state.
        for arm in branch_history {
            arm.exit_state = Some(span_tail.clone());
        }
        assert_eq!(break_join_dot(&vd, &timeline.resource_access_point, &event), expected);
    });
}

#[test]
fn owner_break_join_follows_cleanup_1966() {
    // Both breaks retain the String. The guard releases its borrow after
    // running Drop, before the continuation appends 'c'.
    check_owner_break_join("owner_after_break_cleanup", crate::svg_generator::data::State::OutOfScope, Some((false, vec![0, 1])));
}

#[test]
fn owner_break_join_tracks_which_break_moved_the_value_1966() {
    use crate::svg_generator::data::{LineState, State};
    check_owner_break_join("owner_moved_before_break_join", State::FullPrivilege { s: LineState::Full }, None);
}

#[test]
fn owner_break_join_does_not_combine_distinct_targets_1966() {
    use crate::svg_generator::data::Event;

    with_fixture_layout("break_join_boundaries_1966", "owner_at_two_break_targets", "text", |vd, hash| {
        let timeline = &vd.timelines[&hash];
        let (id, arms) = timeline.history.iter().find_map(|(_, event)| match event {
            Event::Branch { id, branch_history, .. } => Some((*id, branch_history)),
            _ => None,
        }).expect("a fork on the owner's column");
        let target = vd.row_layout.branch_loop_targets[&id];
        let function = vd.fn_source_lines[&hash];
        let (outer_jump, outer_target) = arms[0].break_jump.unwrap();
        let (inner_jump, inner_target) = arms[1].break_jump.unwrap();
        assert_eq!(target, inner_target);
        assert_ne!(target, outer_target);
        let on_break = |target, jump| vd.state_table.whole_owner_on_break(function, target,
            jump, &timeline.resource_access_point);
        assert_eq!(on_break(target, outer_jump), None);
        assert_eq!(on_break(target, inner_jump), Some(true));
        assert_eq!(on_break(outer_target, outer_jump), Some(true));
    });
}

#[test]
fn straight_display_keeps_two_owner_generations_on_a_stacked_row() {
    use crate::svg_generator::data::{Event, LineState, State};

    with_display_windows("successive_owner_windows", "text", |windows, history| {
        // MIR moves the first string into consume and stores the new
        // call result into text before the second move on the next row.
        let moves: Vec<_> = history.iter().filter_map(|(row, event)|
            matches!(event, Event::Move { .. }).then_some(*row)).collect();
        let [first_move, second_move] = moves[..] else { panic!("{moves:?}") };
        assert!(windows.iter().any(|&(_, end, ref state)| end == first_move
            && matches!(state, State::FullPrivilege { s: LineState::Full })), "{windows:?}");
        assert!(windows.iter().any(|&(start, end, ref state)| start == first_move && end == second_move
            && matches!(state, State::FullPrivilege { s: LineState::Full })), "{windows:?}");
    });
}

#[test]
fn straight_display_keeps_two_reference_generations() {
    use crate::svg_generator::data::{LineState, State};

    with_display_windows("successive_reference_windows", "r", |windows, _| {
        let [(first_start, first_end), (second_start, second_end)]: [_; 2] = windows.iter()
            .filter_map(|(start, end, state)| matches!(state, State::PartialPrivilege { s: LineState::Full })
                .then_some((*start, *end))).collect::<Vec<_>>().try_into().unwrap();
        assert!(first_start < first_end && first_end < second_start && second_start < second_end);
    });
}

#[test]
fn straight_display_restores_the_lender_after_each_exact_loan() {
    use crate::svg_generator::data::{LineState, State};

    with_display_windows("lender_windows", "value", |windows, _| {
        assert!(matches!(windows, [(_, _, State::OutOfScope),
            (_, _, State::FullPrivilege { s: LineState::Full }),
            (_, _, State::PartialPrivilege { s: LineState::Full }),
            (_, _, State::FullPrivilege { s: LineState::Full }),
            (_, _, State::RevokedPrivilege { .. }),
            (_, _, State::FullPrivilege { s: LineState::Full }),
            (_, _, State::OutOfScope)]));
        assert!(windows[1..6].iter().all(|(start, end, _)| start < end));
    });
}

#[test]
fn straight_display_connects_a_temporary_to_its_drop() {
    use crate::svg_generator::data::{Event, LineState, State};

    with_display_windows("temporary_window", "(temporary)", |windows, history| {
        // The return place of String::new is borrowed on the same row.
        // Its destructor runs after see returns and ends the borrow.
        let created = history.iter().find_map(|(row, event)| matches!(event, Event::Acquire { .. }).then_some(*row)).unwrap();
        let call = history.iter().find_map(|(row, event)| matches!(event, Event::StaticReacquire { .. }).then_some(*row)).unwrap();
        let dropped = history.iter().find_map(|(row, event)| matches!(event, Event::OwnerGoOutOfScope { .. }).then_some(*row)).unwrap();
        assert!(windows.iter().any(|&(start, end, ref state)| (start, end) == (created, call)
            && matches!(state, State::PartialPrivilege { s: LineState::Full })), "{windows:?}");
        assert!(windows.iter().any(|&(start, end, ref state)| (start, end) == (call, dropped)
            && matches!(state, State::FullPrivilege { s: LineState::Full })), "{windows:?}");
    });
}

#[test]
fn straight_display_follows_the_success_edge_to_the_temporary_drop() {
    use crate::svg_generator::data::{Event, LineState, State};

    with_display_windows("conditional_temporary_window", "(temporary 2)", |windows, history| {
        let [(created, Event::Acquire { .. }), (lent, Event::StaticLend { .. }),
            (released, Event::StaticReacquire { .. }), (dropped, Event::OwnerGoOutOfScope { .. })] = history
            else { panic!("expected creation, loan, release and scope marks on the continuing path") };
        assert!(created <= lent && lent < released && released < dropped);
        // Only Some reaches see. Its field remains borrowed up to the
        // call and the containing temporary is dropped after the return.
        assert!(windows.iter().any(|&(start, end, ref state)| lent <= &start && &end == released
            && matches!(state, State::PartialPrivilege { s: LineState::Full })), "{windows:?}");
        assert!(windows.iter().any(|&(start, end, ref state)| (&start, &end) == (released, dropped)
            && matches!(state, State::FullPrivilege { s: LineState::Full })), "{released}..{dropped}: {windows:?}");
    });
    with_display_windows("conditional_temporary_window", "kept", |windows, history| {
        let call = history.iter().find_map(|(row, event)| matches!(event, Event::StaticDie { .. }).then_some(*row)).unwrap();
        assert!(windows.iter().any(|&(start, end, ref state)| start < end && end == call
            && matches!(state, State::PartialPrivilege { s: LineState::Full })), "{windows:?}");
    });
}

#[test]
fn straight_display_keeps_the_remainder_until_the_temporary_drop() {
    use crate::svg_generator::data::{LineState, State};
    use crate::svg_generator::svg_frontend::{row_plan, rv_attrs};

    with_fixture_layout("straight_display_windows_1966", "partial_temporary_window", "(temporary)", |vd, hash| {
        // MIR calls consume with field 0 and drops the remainder of the
        // tuple afterwards. The call arrow can add a display row.
        let plan = row_plan::plan(&vd, &vd.timelines[&hash]);
        let source = |row| rv_attrs::line_of(row, &vd.row_lines).unwrap();
        let owned: Vec<_> = plan.intervals.iter().filter_map(|interval| {
            matches!(plan.cell(interval.cell).state(), State::FullPrivilege { s: LineState::Full })
                .then(|| (source(interval.from.row), source(interval.to.row)))
        }).collect();
        assert_eq!(owned, [(104, 105), (105, 106)]);
    });
}

#[test]
fn straight_display_links_each_chained_reference_holder() {
    for column in ["a", "b", "c"] {
        with_display_windows("chained_reference_windows", column, check_shared_window);
    }
}

#[test]
fn straight_display_links_the_copied_reference_field() {
    with_display_windows("projected_copy_windows", "h.r", check_shared_window);
}

#[test]
fn straight_display_links_a_projected_copy_on_one_arm() {
    use crate::svg_generator::data::Event;
    with_display_windows("projected_copy_arm_windows", "copy.r", |windows, history| {
        check_reference_window(windows, history, |event| matches!(event, Event::Copy { .. }));
    });
}

#[test]
fn straight_display_links_both_reference_fields_across_an_aggregate_move() {
    use crate::svg_generator::data::Event;

    with_display_windows("projected_aggregate_move_windows", "first.r", |windows, history| {
        let received = history.iter().find_map(|(row, event)| matches!(event, Event::StaticBorrow { .. }).then_some(*row)).unwrap();
        let transferred = history.iter().find_map(|(row, event)| matches!(event, Event::Move { .. }).then_some(*row)).unwrap();
        // The Move operand transfers the whole Holder. Its reference
        // field can be drawn live only before that transfer.
        check_live_reference_span(windows, received, transferred);
    });
    with_display_windows("projected_aggregate_move_windows", "second.r", |windows, history| {
        check_reference_window(windows, history, |event| matches!(event, Event::Acquire { .. }));
    });
}

#[test]
fn straight_display_ends_a_projected_copy_at_the_aggregate_call() {
    use crate::svg_generator::data::Event;

    with_display_windows("projected_copy_into_call_windows", "copy.r", |windows, history| {
        check_reference_window(windows, history, |event| matches!(event, Event::Copy { .. }));
    });
}

fn check_shared_window(
    windows: &[(usize, usize, crate::svg_generator::data::State)],
    history: &[(usize, crate::svg_generator::data::Event)],
) {
    use crate::svg_generator::data::Event;
    check_reference_window(windows, history, |event| matches!(event, Event::StaticBorrow { .. }));
}

fn check_reference_window(
    windows: &[(usize, usize, crate::svg_generator::data::State)],
    history: &[(usize, crate::svg_generator::data::Event)],
    receives: impl Fn(&crate::svg_generator::data::Event) -> bool,
) {
    use crate::svg_generator::data::Event;

    let received = history.iter().find_map(|(row, event)| receives(event).then_some(*row)).unwrap();
    let ended = history.iter().find_map(|(row, event)| matches!(event, Event::StaticDie { .. }).then_some(*row)).unwrap();
    check_live_reference_span(windows, received, ended);
}

fn check_live_reference_span(windows: &[(usize, usize, crate::svg_generator::data::State)], received: usize, ended: usize) {
    use crate::svg_generator::data::{LineState, State};

    // Compiler loan liveness can span additional events (e.g., taking
    // another shared reference to the slot). The live pieces must meet.
    let live: Vec<_> = windows.iter().filter_map(|(start, end, state)|
        matches!(state, State::PartialPrivilege { s: LineState::Full }).then_some((*start, *end))).collect();
    assert!(received < ended && live.first().is_some_and(|span| span.0 == received)
        && live.last().is_some_and(|span| span.1 == ended)
        && live.windows(2).all(|pair| pair[0].1 == pair[1].0), "{received}..{ended}: {windows:?}");
}

#[test]
fn lifetime_extended_scope_mark_matches_its_temporary_drop() {
    with_fixture_visitor("extended_temporary", "main", |v| {
        v.emit_borrow_ends();
        v.mark_temp_moves(0);
        let rap = &v.raps.get("(temporary)").unwrap().rap;
        let local = rap.owner_local().unwrap();
        let temporary = v.facts.unwrap().temporary(local).unwrap();
        let (end, value) = temporary.root_ends[&None].first_key_value().unwrap();
        assert!(end.exit.is_none());
        assert!(matches!(v.mir_body[end.at.block].terminator().kind,
            TerminatorKind::Drop { place, .. } if place.as_local() == Some(local)));
        let id = v.preprocessed_events.iter().find_map(|(_, event)| match event {
            ExternalEvent::GoOutOfScope { ro, id, .. } if ro == rap => Some(id),
            _ => None,
        }).unwrap();
        assert_eq!(*value, TempValue::Whole);
        assert_eq!(v.row_layout.temp_scope_ends.get(id), Some(&TempValue::Whole));
    });
}

#[test]
fn lifetime_extended_field_scope_marks_use_the_whole_temporary_drop() {
    with_fixture_visitor("extended_temp_projection_1165", "main", |v| {
        v.emit_borrow_ends();
        v.mark_temp_moves(0);
        let mut fields = 0;
        for (_, event) in v.preprocessed_events.iter() {
            let ExternalEvent::GoOutOfScope { ro, id, .. } = event else { continue };
            if !ro.is_member() || ro.never_drops() { continue; }
            let root = v.raps.values().find(|rd| *rd.rap.hash() == ro.get_owner()).unwrap();
            let Some(temp) = root.rap.owner_local().and_then(|local| v.facts.unwrap().temporary(local)) else {
                continue;
            };
            let mut ends = temp.root_ends[&None].iter();
            let (end, value) = ends.next().unwrap();
            assert!(ends.next().is_none());
            assert!(end.exit.is_none());
            assert!(matches!(v.mir_body[end.at.block].terminator().kind,
                TerminatorKind::Drop { place, .. } if place.as_local() == Some(temp.local)));
            assert_eq!(*value, TempValue::Whole);
            assert_eq!(v.row_layout.temp_scope_ends.get(id), Some(&TempValue::Whole), "{}", ro.name());
            fields += 1;
        }
        assert_eq!(fields, 3);
    });
}

#[test]
fn lifetime_extended_let_else_scope_mark_uses_agreeing_drops() {
    with_fixture_visitor("let_else_temp_fork_1481", "ref_binding", |v| {
        v.emit_borrow_ends();
        v.mark_temp_moves(0);
        let mut ends_proved = 0;
        for (_, event) in v.preprocessed_events.iter() {
            let ExternalEvent::GoOutOfScope { ro, id, early: None, exit_site: None } = event else { continue };
            let Some(temp) = ro.owner_local().filter(|_| ro.is_temporary())
                .and_then(|local| v.facts.unwrap().temporary(local)) else { continue };
            let drops = &temp.root_ends[&None];
            assert_eq!(drops.len(), 2);
            for (end, value) in drops {
                assert!(matches!(v.mir_body[end.at.block].terminator().kind,
                    TerminatorKind::Drop { place, .. } if place.as_local() == Some(temp.local)));
                assert_eq!(*value, TempValue::Whole);
            }
            assert_eq!(v.row_layout.temp_scope_ends.get(id), Some(&TempValue::Whole));
            ends_proved += 1;
        }
        assert_eq!(ends_proved, 1);
    });
}

#[test]
fn projected_shared_holder_end_uses_its_mir_slot() {
    with_fixture_visitor("copied_ref_field_end_1568", "param_in_loop", |v| {
        v.emit_borrow_ends();
        crate::event_order::order_body(v, v.facts.unwrap());
        let (local, point) = v.preprocessed_events.iter().find_map(|(_, event)| {
            let ExternalEvent::StaticDie { from, id, .. } = event else { return None };
            (from.extract_rap()?.name() == "k.r").then(|| v.row_layout.projected_reference_ends.get(id)).flatten()
        }).copied().expect("the compiler carries and releases k.r's installed shared reference");
        let state = &v.facts.unwrap().segment_points[&point];
        assert_eq!(state.locals["k.r"], Some(local));
        assert_eq!(state.state["k.r"], "own");
        assert!(state.lent.get("k.r").is_none_or(Vec::is_empty));
    });
}

#[test]
fn a_breakless_loop_scope_mark_reads_the_backedge() {
    with_fixture_visitor("loop_runs_on_1057", "onlybr", |v| {
        v.emit_borrow_ends();
        let id = v.preprocessed_events.iter().find_map(|(_, event)| match event {
            ExternalEvent::GoOutOfScope { ro, id, early: Some(early), .. }
                if ro.name() == "g" && early.runs_on.is_some() => Some(id),
            _ => None,
        }).unwrap();
        assert!(v.row_layout.loop_scope_owns.contains(id));
    });
}

#[test]
fn a_process_exit_mark_reads_the_terminal_call_input() {
    use super::schema::SegmentPoint;
    with_fixture_visitor("process_exit_no_drops_1172", "body_level", |v| {
        let (id, local) = v.preprocessed_events.iter().find_map(|(_, event)| match event {
            ExternalEvent::GoOutOfScope { ro, id, early: Some(early), .. }
                if ro.name() == "u" && early.process_exit.is_some() => Some((id, ro.owner_local()?)),
            _ => None,
        }).unwrap();
        let SegmentPoint::Before(at) = v.row_layout.terminal_scope_points[id] else { panic!("expected the call input") };
        assert_eq!(v.mir_body.terminator_loc(at.block), at);
        assert!(matches!(v.mir_body[at.block].terminator().kind, TerminatorKind::Call { target: None, .. }));
        let state = &v.facts.unwrap().segment_points[&SegmentPoint::Before(at)];
        assert_eq!(state.locals["u"], Some(local));
        assert_eq!(state.state["u"], "own");
    });
}

#[test]
fn scope_review_each_box_binding_declares_only_its_own_fields() {
    with_visitor("siblings", |v| {
        let mut seen = Vec::new();
        for local in &v.raps.bindings.columns["p"] {
            let id = v.raps.bindings.declarations.iter().find(|(_, l)| *l == local).unwrap().0;
            let rustc_hir::Node::Pat(pat) = v.tcx.hir_node(*id) else { panic!("expected binding") };
            let mut declared = HashSet::new();
            collect_pat_bindings(pat, &v.tcx, &v.raps, &mut declared);
            assert!(declared.iter().all(|r| r.scope_local() == Some(*local)), "{declared:?}");
            assert!(declared.iter().any(|r| r.name() == "p.take"));
            seen.extend(declared.iter().filter(|r| r.name() == "p.first" || r.name() == "p.second").map(|r| r.name().clone()));
        }
        seen.sort();
        assert_eq!(seen, ["p.first", "p.second"]);
    });
}

#[test]
fn scope_review_return_orders_fields_by_declaration() {
    fn ends(events: &[(usize, ExternalEvent)], ordered: &mut Vec<(usize, String)>) {
        for (_, e) in events {
            match e {
                ExternalEvent::GoOutOfScope { ro, exit_site: Some(_), id, .. } if ro.name() == "p.z" || ro.name() == "p.a" =>
                    ordered.push((*id, ro.name().clone())),
                ExternalEvent::Branch { branches, .. } => {
                    for b in branches { ends(&b.e_data, ordered); }
                }
                _ => {}
            }
        }
    }
    with_visitor("early", |v| {
        let mut ordered = Vec::new();
        ends(v.preprocessed_events, &mut ordered);
        ordered.sort();
        assert_eq!(ordered.into_iter().map(|(_, n)| n).collect::<Vec<_>>(), ["p.z", "p.a"]);
    });
}

// This rustc version duplicates the identical destruction suffix after a
// continue. Coalesce the two Drops *before borrow checking*, so rustc itself
// recomputes move paths, loans and elaborated drop flags for the shared CFG.
fn share_loop_drop(body: &mut rustc_middle::mir::Body<'_>) {
    use rustc_middle::mir::{BasicBlockData, Operand, Rvalue, StatementKind, VarDebugInfoContents};
    let s = body.var_debug_info.iter().find(|v| v.name.as_str() == "s").unwrap();
    let VarDebugInfoContents::Place(s) = s.value else { panic!("s is a binding") };
    let moved = body.basic_blocks.iter_enumerated().find(|(_, b)| b.statements.iter().any(|st|
        matches!(&st.kind, StatementKind::Assign(a) if matches!(a.1, Rvalue::Use(Operand::Move(p)) if p == s)))).unwrap().0;
    let drops: Vec<_> = body.basic_blocks.iter_enumerated().filter(|(_, b)| !b.is_cleanup
        && matches!(b.terminator().kind, TerminatorKind::Drop { place, .. } if place == s)).map(|(bb, _)| bb).collect();
    assert_eq!(drops.len(), 2);
    let normal = *drops.iter().find(|bb| !body.basic_blocks.dominators().dominates(moved, **bb)).unwrap();
    let term = body[normal].terminator().clone();
    let blocks = body.basic_blocks_mut();
    let shared = blocks.push(BasicBlockData::new(Some(term), false));
    for bb in drops { blocks[bb].terminator_mut().kind = TerminatorKind::Goto { target: shared }; }
}

#[test]
fn scope_review_folded_continue_is_excluded_from_the_ordinary_drop() {
    with_body("folded", |tcx, facts| {
        let s = facts.bindings.columns["s"][0];
        let ends = facts.scope_ends.for_place(s, "s");
        let early = ends.iter().find(|e| e.site.is_some_and(|span|
            tcx.sess.source_map().span_to_snippet(span).is_ok_and(|text| text == "continue"))).unwrap();
        assert_eq!(early.effect, ScopeDrop::Empty);
        let ordinary = ends.iter().find(|e| e.site.is_none()).unwrap();
        assert_eq!(ordinary.effect, ScopeDrop::Whole);
        // The shared MIR switch still runs on each edge. Only its result
        // is fixed: the ordinary exit supplies true, the continue false.
        assert!(ordinary.flag, "the ordinary exit tests the shared drop flag");
        assert!(early.flag, "the continue tests the shared drop flag");
    });
}

#[test]
fn scope_review_returning_helper_does_not_make_process_exit_unwind() {
    with_body("forwarded_exit", |_, facts| {
        let local = facts.bindings.columns["text"][0];
        assert!(facts.scope_ends.for_place(local, "text").is_empty());
    });
}


#[test]
fn note_review_distinguishes_deref_coercion_from_the_written_borrow() {
    with_fixture_body("p4_note_review", "coercion", |tcx, facts| {
        use rustc_middle::mir::{Location, Rvalue, StatementKind};
        let owner = facts.def_id.expect_local();
        let body = &rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, owner).body;
        let spelling = super::borrow_spelling::BorrowSpelling::collect(tcx, owner);
        let s = facts.bindings.columns["s"][0];
        let mut written = Vec::new();
        for (block, data) in body.basic_blocks.iter_enumerated() {
            for (statement_index, st) in data.statements.iter().enumerate() {
                let StatementKind::Assign(assignment) = &st.kind else { continue };
                let Rvalue::Ref(_, _, place) = assignment.1 else { continue };
                let at = Location { block, statement_index };
                written.push((place.as_local() == Some(s), spelling.is_written(tcx, body, at)));
            }
        }
        // Rustc creates &String, reborrows it for Deref::deref, and
        // reborrows the returned &str for take, all at the span of &s.
        assert_eq!(written, [(true, true), (false, false), (false, false)]);
    });
}

#[test]
fn note_review_match_ergonomics_inserts_a_field_borrow() {
    with_fixture_body("p4_note_anchors", "borrow_spelling", |tcx, facts| {
        use rustc_middle::mir::{Location, Rvalue, StatementKind};
        let owner = facts.def_id.expect_local();
        let body = &rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, owner).body;
        let spelling = super::borrow_spelling::BorrowSpelling::collect(tcx, owner);
        let inferred = facts.bindings.columns["inferred"][0];
        let mut checked = 0;
        for (block, data) in body.basic_blocks.iter_enumerated() {
            for (statement_index, st) in data.statements.iter().enumerate() {
                let StatementKind::Assign(assignment) = &st.kind else { continue };
                if assignment.0.as_local() == Some(inferred) && matches!(assignment.1, Rvalue::Ref(..)) {
                    assert!(!spelling.is_written(tcx, body, Location { block, statement_index }));
                    checked += 1;
                }
            }
        }
        assert_eq!(checked, 1);
    });
}

#[test]
fn note_review_nested_for_uses_its_own_iterator_binding() {
    with_fixture_visitor("p4_note_review", "nested_iter", |visitor| {
        visitor.collect_approx_notes(visitor.tcx.hir_body_owned_by(visitor.mir_body.source.def_id().expect_local()));
        let heads: Vec<_> = visitor.approx_notes.iter().filter_map(|note| {
            let ApproxNote::Loop { head_cols, .. } = note else { return None };
            Some(head_cols.as_slice())
        }).collect();
        let group = *visitor.raps.get("group").unwrap().rap.hash();
        let item = *visitor.raps.get("item").unwrap().rap.hash();
        // The successful next of outer binds group, the successful
        // next of group binds item. Layout can mask a mixed head list.
        assert_eq!(heads, [&[group][..], &[item][..]]);
    });
}

#[test]
fn note_review_guard_ignores_a_deref_event_with_the_same_receiver_span() {
    with_fixture_visitor("p4_note_review", "guarded", |visitor| {
        let (line, mut deref_event) = visitor.preprocessed_events.iter().find(|(_, ev)| {
            matches!(ev, ExternalEvent::PassByStaticReference { to, .. } if to.name() == "borrow_mut")
        }).cloned().unwrap();
        let at = visitor.mir_body.basic_blocks.iter().find_map(|bb| {
            let term = bb.terminator();
            let TerminatorKind::Call { func, args, .. } = &term.kind else { return None };
            let (def, _) = func.const_fn_def()?;
            (visitor.tcx.trait_of_assoc(def) == visitor.tcx.lang_items().deref_trait())
                .then(|| (def, args.first().unwrap().span))
        }).unwrap();
        let ExternalEvent::PassByStaticReference { id, to: ResourceTy::Value(ResourceAccessPoint::Function(callee)), .. } = &mut deref_event else {
            unreachable!()
        };
        let guard_id = *id;
        // Picture the real compiler-inserted Deref alongside the guard
        // call. Both use the same source receiver, but only one locks.
        *id = *visitor.unique_id;
        visitor.event_spans.insert(*id, at.1);
        callee.name = visitor.tcx.item_name(at.0).to_string();
        visitor.preprocessed_events.push((line, deref_event));
        visitor.collect_approx_notes(visitor.tcx.hir_body_owned_by(visitor.mir_body.source.def_id().expect_local()));
        let ids: Vec<_> = visitor.approx_notes.iter().filter_map(|note| {
            let ApproxNote::Operation { id, .. } = note else { return None };
            Some(*id)
        }).collect();
        assert_eq!(ids, [guard_id]);
    });
}

fn check_extended_temporary_fallback(body: &str, temporary: &'static str) {
    with_fixture_visitor("p4_note_review", body, move |visitor| {
        // Exercise the fallback with compiler facts intact and
        // without the mapping to the pictured temporary.
        visitor.branch_temp_names.clear();
        visitor.collect_approx_notes(visitor.tcx.hir_body_owned_by(visitor.mir_body.source.def_id().expect_local()));
        let notes: Vec<_> = visitor.approx_notes.iter().filter_map(|note| {
            let ApproxNote::SourceRow { hash, event: crate::svg_generator::data::NoteEvent::ScopeEnd, text, .. } = note else {
                return None;
            };
            Some((*hash, text))
        }).collect();
        let holder = *visitor.raps.get("r").unwrap().rap.hash();
        assert_eq!(notes.len(), 1, "{body}: {notes:?}");
        let (hash, text) = notes[0];
        assert_eq!(hash, holder);
        assert!(text.contains(temporary) && text.contains("the temporary it borrows is dropped here"), "{text}");
        assert!(!text.contains("holds a reference to it"), "{text}");
        assert!(text.contains("The original binding of") && text.contains("to the end of this block"), "{text}");
    });
}

#[test]
fn note_review_extended_temporary_survives_the_binding_being_reassigned() {
    check_extended_temporary_fallback("reassigned", "extended");
}

#[test]
fn note_review_destructured_binding_gets_the_temporary_fallback() {
    check_extended_temporary_fallback("destructured", "tuple");
}

#[test]
fn assignment_review_a_place_is_never_its_own_child() {
    with_body("same_projection", |tcx, facts| {
        let bwf = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, facts.def_id.expect_local());
        let write = facts.writes.values().flatten()
            .find(|write| write.runs && write.dest.as_ref().is_some_and(|column| column.name == "record.member"))
            .expect("store to record.member");
        let drop = write.replacing.as_ref().expect("store replaces the old member");
        let TerminatorKind::Drop { place, .. } = bwf.body[write.drop_at.unwrap().block].terminator().kind
            else { panic!("replacement must follow a MIR drop"); };
        let rustc_middle::mir::StatementKind::Assign(assign) =
            &bwf.body[write.at.block].statements[write.at.statement_index].kind
            else { panic!("replacement must be a MIR store"); };
        assert_ne!(place, assign.0, "rustc gives the drop and store different region variables");
        assert!(super::places::same_place(place, assign.0));
        assert!(drop.fields.is_empty(), "the enum has no pictured child to drop: {:?}", drop.fields);
    });
}

/// #1966 round 62: a reference slot that rustc's own liveness reads later
/// is live in the facts, whether or not it carries a local loan. `s` holds
/// a `&'static str` (no local loan) and is read by `show(s)` on the next
/// row; `q` is lent by `&q` into `nested` until its last use.
#[test]
fn reference_liveness_follows_rustc_liveness() {
    use rustc_mir_dataflow::{impls::MaybeLiveLocals, Analysis};
    with_fixture_body("static_basic", "main", |tcx, facts| {
        let bwf = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, facts.def_id.expect_local());
        let body = &bwf.body;
        let slot = facts.bindings.columns["s"][0];
        // rustc: `s` is live right after `let s = GREETING` assigns it.
        let mut live = MaybeLiveLocals.iterate_to_fixpoint(tcx, body, None).into_results_cursor(body);
        let store = body.basic_blocks.iter_enumerated().flat_map(|(block, data)| data.statements.iter().enumerate()
            .filter_map(move |(statement_index, st)| matches!(&st.kind, rustc_middle::mir::StatementKind::Assign(a)
                if a.0.local == slot && a.0.projection.is_empty()).then_some(Location { block, statement_index })))
            .next().expect("let s");
        // Backward analysis: "before the primary effect" is program order's after.
        live.seek_before_primary_effect(store);
        assert!(live.get().contains(slot), "rustc reads s after its store");
        let row = facts.rows.iter().find(|row| row.line == 12).expect("the let row");
        assert!(row.after.live_references.contains("s"), "s is live after `let s = GREETING`");
        assert!(row.after.holds.get("s").is_none_or(|loans| loans.is_empty()), "s carries no local loan");
    });
    with_fixture_body("known_bugs/1732_stored_loan_kinds", "slots", |_, facts| {
        let row = facts.rows.iter().find(|row| row.line == 70).expect("the push row");
        assert!(row.after.live_references.contains("q"), "q stays live while `&q` is held");
    });
}
