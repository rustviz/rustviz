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
    case("spin", View::Runtime, |f, _, g, paths| {
        let at = loc(4, 2);
        let mut s = solve(f, &point_at(f, loc(0, 0)), &Hit(at, Phase::After), Budget::default());
        s.yes.append(&mut s.maybe);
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
        let prefix = s.can_name(&guards, false);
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
        let r = s.rebase(f, &src, &d, PredKind::EventAtMark);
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
