//! Negative controls. Corrupt only the candidate side, leaving the
//! independently read MIR and the positive test's verifier unchanged.
use super::*;
fn case(name: &str, view: View, mut run: impl FnMut(&mut BodyFacts, &Accesses, &Graph, &[Path]) + Send) {
    let mut reached = false;
    compile(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/facts/claims/fixtures.rs"), |tcx, f| {
        if f.func != name {
            return;
        }
        let b = &crate::portable::get_body_with_borrowck_facts(tcx, f.def_id.expect_local()).body;
        let mut candidate = crate::facts::table::tests::body(name, 1, &[], vec![]);
        candidate.def_id = f.def_id;
        candidate.cfgs = freeze(tcx, b);
        let g = traces::read(tcx, b, view);
        let paths = enumerate(&g).unwrap();
        reached = true;
        run(&mut candidate, &accesses(b), &g, &paths);
    });
    assert!(reached)
}

#[test]
#[should_panic(expected = "contradiction at")]
fn output_as_input() {
    case("phases", View::Runtime, |f, a, g, paths| {
        let at = loc(0, 1);
        let d = Domain { witness: MarkWitness::Point(Cut::AfterNormal(at)), ..point_at(f, at) };
        let broken = Domain { witness: MarkWitness::Point(Cut::Before(at)), ..d.clone() };
        let s = solve(f, &broken, &Assigned(a, Local::from_usize(1), vec![at]), Budget::default());
        marks::check(g, paths, &d, &s, &mut Stats::default(), 2);
    })
}
#[test]
#[should_panic(expected = "contradiction at")]
fn lost_imaginary() {
    case("imaginary", View::Borrowck, |f, _, g, paths| {
        let at = loc(2, 0);
        let cfg = f.cfgs[1].as_mut().unwrap();
        std::sync::Arc::get_mut(&mut cfg.0).unwrap().blocks[2].exits.retain(|(v, _)| *v != Imaginary);
        let d = Domain { view: g.view, ..point_at(f, at) };
        let s = solve(f, &d, &Hit(loc(3, 0), Phase::After), Budget::default());
        for p in paths {
            if let Some(i) = p.steps.iter().position(|x| x.0 == at) {
                verify(g, p, i, 0, &s, p.steps[i].1 == Imaginary);
            }
        }
    })
}
#[test]
#[should_panic(expected = "contradiction at")]
fn mixed_as_universal() {
    case("spin", View::Borrowck, |f, _, g, paths| {
        let at = loc(4, 2);
        let mut s =
            solve(f, &Domain { view: g.view, ..point_at(f, loc(0, 0)) }, &Hit(at, Phase::After), Budget::default());
        s.yes.append(&mut s.maybe);
        s.yes.append(&mut s.no);
        for p in paths {
            verify(g, p, 0, 0, &s, p.steps.iter().any(|x| x.0 == at));
        }
    })
}
#[test]
#[should_panic(expected = "complement")]
fn complement_as_prefix() {
    case("complement", View::Runtime, |f, a, g, paths| {
        // Both explicit cases reach the drop; test the common return
        // through a union of the two call sites.
        let d = point_at(f, loc(0, 0));
        let s = solve(f, &d, &Used(a, Local::from_usize(2)), Budget::default());
        let guards = [edge(0, 1, Case(0))];
        let prefix = s.can_name(&Predicate::State(fam3::P::Owns), &guards, false);
        operations::naming(&s, g, paths, &[loc(4, 2), loc(5, 2)], &guards, prefix, prefix);
    })
}
#[test]
#[should_panic(expected = "contradiction at")]
fn union_last_only() {
    case("nested", View::Runtime, |f, _, g, paths| {
        let d = point_at(f, loc(0, 0));
        let at = loc(2, 0);
        let mut src = point_at(f, at);
        src.witness = MarkWitness::Union(vec![src.witness, d.witness.clone()]);
        let mut s = solve(f, &src, &Hit(at, Phase::Inside), Budget::default());
        s.no.append(&mut s.yes);
        let r = s.rebase(f, &src, &d, &Predicate::Borrow(fam1::P::LastUse));
        for p in paths {
            verify(g, p, 0, 0, &r, p.steps.iter().any(|x| x.0 == at));
        }
    })
}
#[test]
#[should_panic(expected = "infeasible atom")]
fn lost_copy_class() {
    case("copied", View::Runtime, |f, _, g, paths| {
        let cfg = std::sync::Arc::get_mut(&mut f.cfgs[0].as_mut().unwrap().0).unwrap();
        cfg.tracked.remove(&Local::from_usize(2));
        let s = solve(f, &point_at(f, loc(5, 0)), &Hit(loc(1, 0), Phase::Before), Budget::default());
        let mut seen = vec![0; s.atoms.len()];
        for p in paths {
            if let Some(i) = p.steps.iter().position(|x| x.0 == loc(5, 0)) {
                seen[verify(g, p, i, 0, &s, false)] = 2;
            }
        }
        complete(&s, &seen, &mut Stats::default());
    })
}

#[test]
#[should_panic(expected = "gap at")]
fn invented_skip() {
    case("nested", View::Runtime, |f, _, g, paths| {
        let s = solve(f, &point_at(f, loc(0, 0)), &Hit(loc(2, 0), Phase::After), Budget::default());
        let mut broken = s;
        for a in &mut broken.atoms {
            for guard in &mut a.guards {
                if *guard == edge(0, 2, Case(0)) {
                    *guard = Guard::Skipped { epoch: Epoch::Outside, at: loc(0, 2) }
                }
            }
        }
        for p in paths {
            verify(g, p, 0, 0, &broken, p.steps.iter().any(|s| s.0 == loc(2, 0)));
        }
    })
}
#[test]
#[should_panic(expected = "false prefix")]
fn equated_latches() {
    case("latch_name", View::Runtime, |_, _, g, paths| {
        let b =
            Guard::LatchExit { lp: LoopId(loc(1, 0).block), visit: Visit::Current, at: loc(3, 3), value: Otherwise };
        for p in paths {
            let hit = p.steps.iter().any(|s| s.0 == loc(4, 2));
            operations::check_name(g, p, 1, hit, &[b], true, false);
        }
    })
}
#[test]
#[should_panic(expected = "gap at")]
fn missing_second_unknown() {
    case("returns", View::Runtime, |f, _, g, paths| {
        let d = Domain {
            witness: MarkWitness::Union(vec![
                MarkWitness::Point(Cut::At(loc(0, 0))),
                MarkWitness::Point(Cut::At(loc(0, 1))),
            ]),
            ..point_at(f, loc(0, 0))
        };
        marks::check(g, paths, &d, &Support::default(), &mut Stats::default(), 5)
    })
}
#[test]
#[should_panic(expected = "arrow edge")]
fn result_at_call() {
    round3::model("results", |_, m| {
        let r = m.arrow_records.iter().find(|r| r.from_call.is_some()).unwrap();
        marks::arrow(r, &MarkWitness::Point(Cut::At(r.at.unwrap())));
    })
}
#[test]
#[should_panic(expected = "permission at shared cut")]
fn isolated_permission() {
    case("checker", View::Borrowck, |f, _, _, _| {
        let j = loc(3, 0);
        let d = Domain {
            view: View::Borrowck,
            witness: MarkWitness::Union(vec![MarkWitness::Edge(loc(2, 4), j), MarkWitness::Edge(loc(1, 1), j)]),
            ..point_at(f, j)
        };
        let s = solve(f, &d, &Hit(loc(2, 1), Phase::Before), Budget::default());
        let isolated = s.atoms.iter().enumerate().filter(|(_, a)| a.obs == 0).all(|(i, _)| s.yes.contains(&i));
        operations::shared_cut(isolated, false);
    })
}

#[test]
#[should_panic(expected = "contradiction at")]
fn span_through_reentry() {
    case("reentry", View::Runtime, |f, _, g, paths| {
        let start = loc(2, 0);
        let mut d = point_at(f, start);
        d.window = Window::Throughout;
        d.witness = MarkWitness::DrawnSpan {
            from: Cut::AfterNormal(start),
            to: vec![Cut::Before(loc(4, 3))],
            avoid: vec![],
            arms: vec![],
        };
        let mut s = solve(f, &d, &Hit(loc(6, 5), Phase::Inside), Budget::default());
        // Contaminate the direct A->B answer with the previous A->C->A.
        s.yes.append(&mut s.no);
        for p in paths {
            if let Some(i) = p.steps.iter().rposition(|x| x.0 == start) {
                if p.steps[i..].iter().any(|x| x.0 == loc(4, 3)) {
                    verify(g, p, i, 0, &s, false);
                }
            }
        }
    })
}

#[test]
#[should_panic(expected = "false prefix")]
fn unfinished_initial_visit() {
    case("truncated", View::Borrowck, |_, _, g, paths| {
        let guard =
            Guard::Edge { epoch: Epoch::In(LoopId(loc(1, 0).block), Visit::Current), at: loc(2, 2), value: Case(0) };
        for p in paths {
            if let Some(i) = p.steps.iter().position(|x| x.0 == loc(4, 0)) {
                let clean = !p.steps[..i].iter().any(|x| x.0 == loc(3, 0));
                operations::check_name(g, p, i, clean, &[guard], true, false);
            }
        }
    })
}
#[test]
#[should_panic(expected = "contradiction at")]
fn unqualified_release() {
    case("join", View::Runtime, |f, _, g, paths| {
        let at = loc(0, 6);
        let wrong = point_at(f, at);
        let target = point_at(f, loc(2, 0));
        let s = solve(f, &wrong, &Hit(at, Phase::Inside), Budget::default()).rebase(
            f,
            &wrong,
            &target,
            &Predicate::Borrow(fam1::P::LastUse),
        );
        for p in paths {
            if let Some(i) = p.steps.iter().position(|x| x.0 == loc(2, 0)) {
                verify(g, p, i, 0, &s, false);
            }
        }
    })
}
#[test]
#[should_panic(expected = "contradiction at")]
fn ignore_inner_unwind() {
    case("resets", View::Runtime, |f, _, g, paths| {
        let at = loc(6, 5);
        let src = point_at(f, at);
        let dst = point_at(f, loc(1, 0));
        let mut s = solve(f, &src, &Hit(at, Phase::Inside), Budget::default()).rebase(
            f,
            &src,
            &dst,
            &Predicate::Borrow(fam1::P::LastUse),
        );
        // Wrongly require x = 1 even on an unwind in the inner loop.
        s.yes.append(&mut s.maybe);
        let mut seen = vec![0; s.atoms.len()];
        for p in paths {
            let Some(i) = p.steps.iter().position(|x| x.0 == loc(1, 0)) else { continue };
            if !p.steps.iter().any(|x| x.0 == loc(3, 0)) {
                continue;
            }
            let yes = p.steps[i..].iter().any(|x| x.0 == at);
            seen[verify(g, p, i, 0, &s, yes)] |= if yes { 1 } else { 2 };
        }
        complete(&s, &seen, &mut Stats::default());
    })
}
#[test]
#[should_panic(expected = "infeasible atom")]
fn fourth_tag() {
    case("tag_tests", View::Runtime, |f, a, g, paths| {
        std::sync::Arc::get_mut(&mut f.cfgs[0].as_mut().unwrap().0).unwrap().tags.clear();
        let s =
            solve(f, &point_at(f, loc(10, 0)), &Assigned(a, Local::from_usize(0), vec![loc(7, 2)]), Budget::default());
        let mut seen = vec![0; s.atoms.len()];
        for p in paths {
            seen[verify(g, p, p.steps.len() - 1, 0, &s, false)] |= 2;
        }
        complete(&s, &seen, &mut Stats::default());
    })
}
#[test]
#[should_panic(expected = "contradiction at")]
fn dropped_via() {
    case("join", View::Runtime, |f, _, g, paths| {
        let j = loc(3, 0);
        let d = Domain { witness: MarkWitness::Point(Cut::Before(j)), ..point_at(f, j) };
        let mut s = solve(f, &d, &round4::Armed, Budget::default());
        s.no.append(&mut s.yes);
        for p in paths {
            let i = p.steps.iter().position(|x| x.0 == j).unwrap();
            verify(g, p, i, 0, &s, p.steps[i - 1].0 == loc(1, 2));
        }
    })
}
#[test]
#[should_panic(expected = "contradiction at")]
fn lost_assignment() {
    case("join", View::Borrowck, |f, a, g, paths| {
        // Remove one store only from the monitor's input. Run the same
        // solve-and-compare code used for every join in the corpus.
        let mut broken = Accesses::new();
        for (&at, e) in a {
            broken.insert(
                at,
                Access { write: e.write.filter(|_| at != loc(1, 0)), dead: e.dead, call: e.call, ..Access::default() },
            );
        }
        let d = Domain { view: g.view, ..point_at(f, loc(3, 0)) };
        let mut q = Query {
            local: Local::from_usize(2),
            seed: Some(loc(1, 0)),
            support: solve(f, &d, &Assigned(&broken, Local::from_usize(2), vec![loc(1, 0)]), Budget::default()),
            seen: vec![],
        };
        q.seen.resize(q.support.atoms.len(), 0);
        for p in paths {
            let i = p.steps.iter().position(|x| x.0 == loc(3, 0)).unwrap();
            let last = p.steps[..i].iter().rev().find(|x| g.actions[&x.0].write == Some(q.local));
            q.check(g, p, i, last.map(|x| x.0) == q.seed, &mut Stats::default());
        }
    })
}

// Round five. Mutate one candidate, preserving the original paths.
#[test]
#[should_panic(expected = "permission at shared cut")]
fn erased_route() {
    case("checker", View::Borrowck, |f, _, g, paths| {
        let j = loc(3, 0);
        let k = loc(3, 1);
        let d = Domain {
            view: g.view,
            witness: MarkWitness::Route {
                from: SegmentPoint::After(loc(2, 1)),
                avoid: BTreeSet::new(),
                at: Cut::OnEdge(j, k),
            },
            ..point_at(f, k)
        };
        let mut s = solve(f, &d, &Hit(loc(2, 1), Phase::Before), Budget::default());
        // Count the shared incoming edge as a complete cut.
        s.origin.as_mut().unwrap().1.witness = MarkWitness::Edge(j, k);
        let expected =
            paths.iter().filter(|p| p.steps.iter().any(|x| x.0 == k)).all(|p| p.steps.iter().any(|x| x.0 == loc(2, 1)));
        operations::shared_cut(s.checker_asserts(0, &Predicate::State(fam3::P::Permitted)), expected);
    })
}

#[test]
#[should_panic(expected = "contradiction at")]
fn span_as_point() {
    case("join", View::Runtime, |f, _, g, paths| {
        let start = loc(0, 6);
        let d = Domain {
            window: Window::Throughout,
            witness: MarkWitness::LaneSpan {
                from: Cut::At(start),
                to: Cut::Before(loc(3, 0)),
                avoid: vec![Cut::Before(loc(2, 0))],
            },
            ..point_at(f, start)
        };
        let mut s = solve(f, &d, &Hit(loc(1, 0), Phase::Inside), Budget::default());
        let point = point_at(f, start);
        s.origin.as_mut().unwrap().1 = point.clone();
        let r = s.rebase(f, &point, &point_at(f, loc(2, 0)), &Predicate::Borrow(fam1::P::LastUse));
        for p in paths {
            if let Some(i) = p.steps.iter().position(|x| x.0 == loc(2, 0)) {
                verify(g, p, i, 0, &r, false);
            }
        }
    })
}

#[test]
#[should_panic(expected = "infeasible atom")]
fn lost_destination_type() {
    case("excluded_copy", View::Runtime, |f, _, _, _| {
        std::sync::Arc::get_mut(&mut f.cfgs[0].as_mut().unwrap().0).unwrap().tags.clear();
        let s = solve(f, &point_at(f, loc(7, 0)), &Hit(loc(7, 0), Phase::Inside), Budget::default());
        complete(&s, &vec![0; s.atoms.len()], &mut Stats::default());
    })
}

#[test]
#[should_panic(expected = "contradiction at")]
fn premature_restart() {
    case("again", View::Runtime, |f, _, g, paths| {
        let call = loc(2, 3);
        let d = Domain {
            window: Window::Throughout,
            witness: MarkWitness::Span { from: vec![Cut::AfterNormal(call)], to: vec![Cut::At(call)] },
            ..point_at(f, call)
        };
        let mut s = solve(f, &d, &round5::Instruction(call), Budget::default());
        s.no.append(&mut s.maybe);
        for p in paths {
            let Some(i) = p.steps.iter().position(|x| x.0 == call) else { continue };
            if p.steps[i].1 == Unwind {
                continue; // no AfterNormal observation to mutate
            }
            let (lo, hi) = marks::interval(g, p, i, Cut::AfterNormal(call), None, &[Cut::At(call)], &[]).unwrap();
            verify(g, p, i, 0, &s, p.steps[lo..hi].iter().any(|x| x.0 == call));
        }
    })
}

#[test]
#[should_panic(expected = "false prefix")]
fn lost_later_no() {
    case("label_loop", View::Runtime, |_, _, g, paths| {
        let guard = Guard::EnteredBackedge(LoopId(loc(1, 0).block));
        for p in paths {
            for (i, _) in p.steps.iter().enumerate().filter(|(_, x)| x.0 == loc(2, 1)) {
                if let Some(out) = p.steps[i..].iter().find(|x| x.0 == loc(4, 0)) {
                    operations::check_name(g, p, i, out.1 == Otherwise, &[guard], true, false);
                }
            }
        }
    })
}

#[test]
#[should_panic(expected = "missing mixed witnesses")]
fn abstract_cycle_as_negative() {
    case("counted", View::Runtime, |f, a, g, paths| {
        // Require the drawn stop. A header unwind cannot witness this
        // segment, and the post-loop read follows every real stop.
        let d = Domain {
            window: Window::Throughout,
            witness: MarkWitness::DrawnSpan {
                from: Cut::At(loc(0, 2)),
                to: vec![Cut::Before(loc(4, 0))],
                avoid: vec![],
                arms: vec![],
            },
            ..point_at(f, loc(0, 2))
        };
        let mut s = solve(f, &d, &Used(a, Local::from_usize(1)), Budget::default());
        s.maybe.append(&mut s.yes);
        let mut seen = vec![0; s.atoms.len()];
        for p in paths {
            if let Some(i) = p.steps.iter().position(|x| x.0 == loc(4, 0)) {
                let hit = p.steps[i..].iter().any(|x| g.actions[&x.0].reads.contains(&Local::from_usize(1)));
                seen[verify(g, p, 2, 0, &s, hit)] |= if hit { 1 } else { 2 };
            }
        }
        complete(&s, &seen, &mut Stats::default());
    })
}

#[test]
#[should_panic(expected = "contradiction at")]
fn ignore_counted_unwind() {
    case("counted", View::Runtime, |f, a, g, paths| {
        let mut s = solve(f, &point_at(f, loc(0, 2)), &Used(a, Local::from_usize(1)), Budget::default());
        // Wrongly require the post-loop read on a header unwind.
        s.yes.append(&mut s.maybe);
        let mut seen = vec![0; s.atoms.len()];
        for p in paths.iter().filter(|p| p.cycle.is_none()) {
            let hit = p.steps[3..].iter().any(|x| g.actions[&x.0].reads.contains(&Local::from_usize(1)));
            seen[verify(g, p, 2, 0, &s, hit)] |= if hit { 1 } else { 2 };
        }
        complete(&s, &seen, &mut Stats::default());
    })
}

#[test]
#[should_panic(expected = "sliced contradiction")]
fn inverted_definite() {
    case("join", View::Borrowck, |_, _, g, _| {
        prefixes(g, loc(3, 0), Local::from_usize(2), loc(1, 0), &[edge(0, 6, Case(0))], Some(true));
    })
}

// Probe the otherwise arm directly. Sampling a read in a reachable
// block would not notice a fabricated path into this block.
fn wildcard(name: &str, projection: bool) {
    case(name, View::Runtime, |f, _, _, paths| {
        let target = loc(1, 0);
        assert!(!paths.is_empty());
        assert!(paths.iter().all(|p| p.steps.iter().all(|s| s.0 != target)));
        let graph = std::sync::Arc::get_mut(&mut f.cfgs[0].as_mut().unwrap().0).unwrap();
        if projection {
            let values = graph.projected.iter_mut().find(|set| set.len() == 256).unwrap();
            *values = (0..=256).collect();
        } else {
            assert!(!graph.bounds.is_empty());
            graph.bounds.clear();
        }
        let d = point_at(f, target);
        let s = solve(f, &d, &Hit(target, Phase::Inside), Budget::default());
        complete(&s, &vec![0; s.atoms.len()], &mut Stats::default());
    })
}

#[test]
#[should_panic(expected = "infeasible atom")]
fn widened_projection() {
    wildcard("field_byte", true)
}

#[test]
#[should_panic(expected = "infeasible atom")]
fn erased_signed_ranges() {
    wildcard("signed_ranges", false)
}
