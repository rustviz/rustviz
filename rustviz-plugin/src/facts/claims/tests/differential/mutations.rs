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
