//! Which compiler points a mark of the drawing stands for (`domain`,
//! `endpoints`, `stroke`, `segment`): V2 asks its questions there.
//! Locations are those of the unoptimised borrowck MIR of `fixtures.rs`
//! (`-Zmir-opt-level=0 -Zdump-mir=nll`), site ids are local to a body.
//! Nothing here uses the claim solver.
use super::*;
use crate::facts::effects::EffectKind;
use crate::facts::draw_model::{sites::{EffectIx, FlowRole}, Arrow, MirEdge};
use rustc_middle::ty::TyCtxt;
use std::{path::PathBuf, sync::OnceLock};
use MarkWitness::*;

fn loc(bb: usize, i: usize) -> Location {
    Location { block: BasicBlock::from_usize(bb), statement_index: i }
}

/// Runs `check` on every body of the program, with its frozen graphs.
fn compile(path: PathBuf, check: impl FnMut(TyCtxt<'_>, &mut BodyFacts) + Send) {
    struct Check<F>(F);
    impl<F: FnMut(TyCtxt<'_>, &mut BodyFacts) + Send> rustc_driver::Callbacks for Check<F> {
        fn config(&mut self, c: &mut rustc_interface::Config) {
            c.override_queries = Some(crate::portable::override_queries)
        }
        fn after_analysis<'tcx>(
            &mut self,
            _: &rustc_interface::interface::Compiler,
            tcx: TyCtxt<'tcx>,
        ) -> rustc_driver::Compilation {
            let _session = crate::portable::SessionGuard;
            for id in crate::facts::body_owners(tcx, &|_| true) {
                let body = &crate::portable::get_body_with_borrowck_facts(tcx, id).body;
                let mut facts = crate::facts::table::tests::body(&tcx.def_path_str(id), 1, &[], vec![]);
                facts.def_id = id.to_def_id();
                facts.cfgs = freeze(tcx, body);
                self.0(tcx, &mut facts)
            }
            rustc_driver::Compilation::Stop
        }
    }
    static SYSROOT: OnceLock<String> = OnceLock::new();
    let sysroot = SYSROOT.get_or_init(|| {
        String::from_utf8(std::process::Command::new("rustc").args(["--print", "sysroot"]).output().unwrap().stdout)
            .unwrap()
    });
    let args = [
        "rustc",
        path.to_str().unwrap(),
        "--crate-name",
        "fixture",
        "--sysroot",
        sysroot.trim(),
        "--edition=2024",
        "--crate-type=lib",
        "-Awarnings",
        "-Zmir-opt-level=0",
        "-Zmaximal-hir-to-mir-coverage",
    ]
    .map(str::to_owned);
    rustc_driver::run_compiler(&args, &mut Check(check))
}

fn body_model<'tcx>(tcx: TyCtxt<'tcx>, f: &BodyFacts) -> BodyModel {
    use crate::facts::{
        body,
        table::{FunctionStart, StateTable},
        CrateFacts, VERSION,
    };
    let bwf = crate::portable::get_body_with_borrowck_facts(tcx, f.def_id.expect_local());
    let cache = crate::expr_visitor_utils::BindingNameCache::new();
    let facts = CrateFacts {
        version: VERSION,
        bodies: vec![body::body_facts(tcx, bwf, f.func.clone(), &cache)],
        errors: vec![],
    };
    let table = StateTable::from_facts(&facts);
    let start = FunctionStart { body: f.def_id, line: 1 };
    BodyModel::build(tcx, &bwf.body, bwf, &facts.bodies[0], &table, start, &[], &cache)
}

/// The function `name` of the program at `path`, from the plugin's folder.
fn model_in(path: &str, name: &str, mut check: impl FnMut(&mut BodyFacts, &mut BodyModel) + Send) {
    let mut found = false;
    compile(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path), |tcx, f| {
        if f.func == name {
            found = true;
            let mut m = body_model(tcx, f);
            check(f, &mut m)
        }
    });
    assert!(found, "no function {name} in {path}")
}
fn model(name: &str, check: impl FnMut(&mut BodyFacts, &mut BodyModel) + Send) {
    model_in("src/facts/claims/fixtures.rs", name, check)
}

/// A mark at `p`, on the place of the body's first mark.
fn point(m: &mut BodyModel, p: SegmentPoint) -> SiteId {
    let s = m.sites.sites[0].clone();
    m.sites.site(s.place, SiteOrigin::Point { point: p, why: "test" }, s.route, 1, None, None, vec![])
}
fn arriving(m: &mut BodyModel, from: SegmentPoint, to: SegmentPoint) -> MarkRef {
    let from = point(m, from);
    let site = point(m, to);
    let incoming = m.sites.edge(from, site, FlowRole::Sequence, false);
    MarkRef::Arrival { site, incoming }
}
/// A mark of an effect at `at` that takes the edge to `to`.
fn effect_at(m: &mut BodyModel, at: Location, to: Location, role: EffectKind) -> SiteId {
    let e = &mut m.effect_ids[0].0;
    e.occurrence.at = at;
    e.occurrence.successor = Some(to);
    e.occurrence.exit = None;
    e.role = role;
    let s = m.sites.sites[0].clone();
    m.sites.site(s.place, SiteOrigin::Effect { sample: 0, effect: EffectIx(0) }, s.route, 1, None, None, vec![])
}
/// From where a line leaves `from` to where it reaches `to`.
fn endpoint_span(m: &BodyModel, from: SiteId, to: SiteId) -> MarkWitness {
    Span { from: vec![boundary(m, from, true).unwrap()], to: vec![boundary(m, to, false).unwrap()] }
}

#[test]
fn parameter_stroke() {
    model("takes", |_, m| {
        let run = &m.places.values().flat_map(|p| p.plan.lanes.values()).next().unwrap().spans[0];
        let (from, to) = (run.sites.from.unwrap(), run.sites.to.unwrap());
        assert!(matches!(m.sites.get(from).origin, SiteOrigin::Structural { what: "fn_entry", .. }));
        assert_eq!(
            witness(m, MarkRef::Stroke { lane: LaneId(0), from, to }).1,
            DrawnSpan { from: Cut::Before(loc(0, 0)), to: vec![Cut::Before(loc(2, 3))], avoid: vec![], arms: vec![] }
        );
    });
}

#[test]
fn function_end_stroke() {
    model("takes", |_, m| {
        let run = &m.places.values().flat_map(|p| p.plan.lanes.values()).next().unwrap().spans[0];
        let (from, to) = (run.sites.from.unwrap(), run.sites.to.unwrap());
        // Substitute the structural end carrier for the real drop site.
        m.sites.sites[to.0 as usize].origin = SiteOrigin::Structural { what: "fn_exit", effect: None };
        assert_eq!(
            witness(m, MarkRef::Stroke { lane: LaneId(0), from, to }).1,
            DrawnSpan { from: Cut::Before(loc(0, 0)), to: vec![Cut::Before(loc(3, 0))], avoid: vec![], arms: vec![] }
        );
    });
}

#[test]
fn post_join_stroke() {
    model("after_join", |_, m| {
        // The two arms both jump to bb5. Exercise the arrival carrier of
        // the input cell there, even when the planner coalesces the run.
        let l = m.places.values().flat_map(|p| p.plan.lanes.values()).next().unwrap();
        let src = m.sites.get(l.spans[0].sites.from.unwrap());
        let (place, route, row) = (src.place, src.route, src.preferred_row as usize);
        let point = m.sites.site(
            place,
            SiteOrigin::Point { point: SegmentPoint::Before(loc(5, 0)), why: "join" },
            route,
            row,
            None,
            None,
            vec![],
        );
        let from = m.sites.derived(place, "arrival", Some(point), route, row);
        let run = &mut m.places.values_mut().flat_map(|p| p.plan.lanes.values_mut()).next().unwrap().spans[0];
        run.sites.from = Some(from);
        let to = run.sites.to.unwrap();
        assert_eq!(
            witness(m, MarkRef::Stroke { lane: LaneId(0), from, to }).1,
            DrawnSpan { from: Cut::Before(loc(5, 0)), to: vec![Cut::Before(loc(7, 3))], avoid: vec![], arms: vec![] }
        );
    });
}

#[test]
fn post_loop_stroke() {
    let mut found = false;
    compile(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/branch_holder_1435.rs"), |tcx, f| {
        if f.func != "loop_breaks" {
            return;
        }
        let m = body_model(tcx, f);
        for (i, l) in m.places.values().flat_map(|p| p.plan.lanes.values()).enumerate() {
            for run in &l.spans {
                let (Some(from), Some(to)) = (run.sites.from, run.sites.to) else { continue };
                let SiteOrigin::Derived { rule: "resumed", of: Some(src) } = m.sites.get(from).origin else { continue };
                eprintln!("source {:?} dest {:?}", m.sites.get(src).origin, m.sites.get(to).origin);
                let w = witness(&m, MarkRef::Stroke { lane: LaneId(i as u32), from, to }).1;
                assert!(
                    matches!(w,DrawnSpan{from:Cut::OnEdge(a,b),ref to,..} if (a,b)==(loc(6,0),loc(6,1)) && to == &[Cut::Before(loc(6,5))]),
                    "{w:?}"
                );
                found = true;
            }
        }
    });
    assert!(found);
}

#[test]
fn derived_sides_and_join() {
    model("results", |_, m| {
        let s = m.sites.get(SiteId(111)).clone();
        let id = m.sites.derived(s.place, "fill", Some(s.id), s.route, 1);
        let at = loc(0, 3);
        assert_eq!(witness(m, MarkRef::DotInput(id)).1, Point(Cut::Before(at)));
        assert_eq!(witness(m, MarkRef::DotOutput(id)).1, Point(Cut::AfterNormal(at)));
        let other = m.sites.site(
            s.place,
            SiteOrigin::Point { point: SegmentPoint::Before(loc(1, 4)), why: "other" },
            s.route,
            1,
            None,
            None,
            vec![],
        );
        let join = m.sites.derived(s.place, "join", Some(other), s.route, 1);
        m.sites.edge(id, join, FlowRole::Derived, false);
        assert_eq!(
            witness(m, MarkRef::DotInput(join)).1,
            Union(vec![Point(Cut::Before(at)), Point(Cut::Before(loc(1, 4)))])
        );
    });
}

#[test]
fn no_short_path_end() {
    model("results", |_, m| {
        let s = m.sites.get(SiteId(111)).clone();
        let id = m.sites.derived(s.place, "path_end", Some(s.id), s.route, 1);
        assert_eq!(witness(m, MarkRef::DotInput(id)).1, Union(vec![]));
    });
}

#[test]
fn no_unregistered_exit() {
    model("takes", |_, m| {
        let s = m.sites.sites[0].clone();
        let id = m.sites.site(
            s.place,
            SiteOrigin::Structural { what: "fn_exit", effect: None },
            s.route,
            usize::MAX,
            None,
            None,
            vec![],
        );
        assert_eq!(witness(m, MarkRef::DotInput(id)).1, Union(vec![]));
    });
}

#[test]
fn self_entry_samples_abi() {
    model("takes", |_, m| {
        let run = &mut m.places.values_mut().flat_map(|p| p.plan.lanes.values_mut()).next().unwrap().spans[0];
        let from = run.sites.from.unwrap();
        run.sites.to = Some(from);
        assert_eq!(witness(m, MarkRef::Stroke { lane: LaneId(0), from, to: from }).1, Point(Cut::Before(loc(0, 0))));
    });
}

#[test]
fn derived_is_not_source() {
    model("join", |_, m| {
        let s = m.sites.sites.iter().find(|s| matches!(s.origin, SiteOrigin::Mir { .. })).unwrap().clone();
        let d = m.sites.derived(s.place, "path_end", Some(s.id), s.route, s.preferred_row as usize + 1);
        for mark in [MarkRef::DotEffect(d), MarkRef::Stroke { lane: LaneId(0), from: s.id, to: d }] {
            assert_eq!(witness(m, mark).1, Union(vec![]));
        }
    })
}

#[test]
fn segment_boundaries() {
    model("join", |_, m| {
        let s = m.sites.sites[0].clone();
        let from = m.sites.site(
            s.place,
            SiteOrigin::Control { branch: None, role: "fork", point: Some(SegmentPoint::Before(loc(0, 6))) },
            s.route,
            1,
            None,
            None,
            vec![],
        );
        let to = m.sites.site(
            s.place,
            SiteOrigin::Point { point: SegmentPoint::After(loc(3, 2)), why: "test" },
            s.route,
            2,
            None,
            None,
            vec![],
        );
        assert_eq!(
            endpoint_span(m, from, to),
            Span { from: vec![Cut::Before(loc(0, 6))], to: vec![Cut::AfterNormal(loc(3, 2))] }
        );
    })
}

#[test]
fn release_edge() {
    model("checker", |_, m| {
        let r = &mut m.arrow_records[0];
        r.arrow = Arrow::Release { holder: None, lender: None, loan: 0, row: 1 };
        r.at = Some(loc(0, 3));
        r.edge = Some(MirEdge { from: loc(0, 3), to: loc(1, 0) });
        assert_eq!(witness(m, MarkRef::Arrow(ArrowId(0))).1, Edge(loc(0, 3), loc(1, 0)));
    })
}

#[test]
fn call_dots() {
    model("results", |_, m| {
        let i = 0;
        let o = &mut m.effect_ids[i].0.occurrence;
        o.at = loc(1, 5);
        o.exit = None;
        o.successor = Some(loc(2, 0));
        let o = o.clone();
        let s = m.sites.sites[0].clone();
        let id = m.sites.site(
            s.place,
            SiteOrigin::Effect { sample: 0, effect: EffectIx(i as u32) },
            s.route,
            1,
            None,
            None,
            vec![],
        );
        assert_eq!(witness(m, MarkRef::DotInput(id)).1, Point(Cut::Before(o.at)));
        assert_eq!(witness(m, MarkRef::DotEffect(id)).1, Point(Cut::At(o.at)));
        assert_eq!(witness(m, MarkRef::DotOutput(id)).1, Edge(o.at, o.successor.unwrap()));
    })
}

#[test]
fn after_dots() {
    model("join", |_, m| {
        let l = loc(1, 0);
        let id = point(m, SegmentPoint::After(l));
        for mark in [MarkRef::DotInput(id), MarkRef::DotEffect(id), MarkRef::DotOutput(id)] {
            assert_eq!(witness(m, mark).1, Point(Cut::AfterNormal(l)));
        }
    })
}

#[test]
fn mir_stroke_and_within() {
    model("latch_name", |_, m| {
        let e = m
            .sites
            .edges
            .iter()
            .find(|e| {
                e.role == FlowRole::Within
                    && matches!(m.sites.get(e.to).origin, SiteOrigin::Mir { point: SegmentPoint::After(_), .. })
            })
            .unwrap();
        let SiteOrigin::Mir { point: SegmentPoint::After(l), .. } = m.sites.get(e.to).origin else { unreachable!() };
        assert_eq!(witness(m, MarkRef::Arrival { site: e.to, incoming: e.id }).1, Point(Cut::AfterNormal(l)));
    })
}

#[test]
fn mir_sides() {
    model("join", |_, m| {
        let (from, l) = m
            .sites
            .sites
            .iter()
            .find_map(|s| match s.origin {
                SiteOrigin::Mir { point: SegmentPoint::Before(l), .. } => Some((s.id, l)),
                _ => None,
            })
            .unwrap();
        let (to, r) = m
            .sites
            .sites
            .iter()
            .find_map(|s| match s.origin {
                SiteOrigin::Mir { point: SegmentPoint::After(l), .. } => Some((s.id, l)),
                _ => None,
            })
            .unwrap();
        assert_eq!(endpoint_span(m, from, to), Span { from: vec![Cut::Before(l)], to: vec![Cut::AfterNormal(r)] });
    })
}

#[test]
fn sibling_bypass() {
    model("skip_arm", |_, m| {
        let s = m.sites.sites.iter().find(|s| m.sites.places[s.place.0 as usize].locals.contains(&2)).unwrap().clone();
        let mut sample =
            |p| m.sites.site(s.place, SiteOrigin::Point { point: p, why: "test" }, s.route, 1, None, None, vec![]);
        let from = sample(SegmentPoint::After(loc(0, 1)));
        let site = sample(SegmentPoint::Before(loc(3, 0)));
        let mark = MarkRef::Arrival { site, incoming: m.sites.edge(from, site, FlowRole::Sequence, false) };
        assert_eq!(witness(m, mark).1, Edge(loc(2, 1), loc(3, 0)));
    })
}

#[test]
fn imaginary_arrival() {
    model("imaginary", |f, m| {
        let mark = arriving(m, SegmentPoint::Before(loc(2, 0)), SegmentPoint::Before(loc(3, 0)));
        let d = domain(f, m, mark, View::Borrowck, Window::At);
        assert_eq!(d.witness, Edge(loc(2, 0), loc(3, 0)));
    })
}

#[test]
fn into_call() {
    model("calls", |_, m| {
        let at = loc(2, 4);
        let from = point(m, SegmentPoint::Before(at));
        let site = effect_at(m, at, loc(3, 0), EffectKind::Move);
        let incoming = m.sites.edge(from, site, FlowRole::Within, true);
        assert_eq!(witness(m, MarkRef::Arrival { site, incoming }).1, Point(Cut::At(at)));
    })
}

#[test]
fn release_arrival() {
    model("release", |_, m| {
        let edge = m
            .sites
            .edges
            .iter()
            .find(|e| {
                let SiteOrigin::Effect { effect, .. } = m.sites.get(e.to).origin else {
                    return false;
                };
                let id = &m.effect_ids[effect.0 as usize].0;
                e.role == FlowRole::Within
                    && id.role == EffectKind::BorrowEnd
                    && id.occurrence.successor == Some(loc(3, 0))
            })
            .unwrap();
        let mark = MarkRef::Arrival { site: edge.to, incoming: edge.id };
        assert_eq!(witness(m, mark).1, Edge(loc(0, 5), loc(3, 0)));
    });
}

#[test]
fn structural_break() {
    model("break_release", |_, m| {
        // Preserve the break edge from NLL. Exercise the alternative
        // structural carrier of this same occurrence, including HoldEnd.
        let (site, effect, incoming) = m
            .sites
            .edges
            .iter()
            .find_map(|e| {
                let SiteOrigin::Effect { effect, .. } = m.sites.get(e.to).origin else {
                    return None;
                };
                let key = &m.effect_ids[effect.0 as usize].0;
                (e.role == FlowRole::Within
                    && key.role == EffectKind::BorrowEnd
                    && key.occurrence.at == loc(2, 3)
                    && key.occurrence.successor == Some(loc(3, 0)))
                .then_some((e.to, effect, e.id))
            })
            .unwrap();
        let edge = Edge(loc(2, 3), loc(3, 0));
        assert_eq!(witness(m, MarkRef::DotEffect(site)).1, edge);
        m.sites.sites[site.0 as usize].origin = SiteOrigin::Structural { what: "break_jump", effect: Some(effect) };
        for kind in [EffectKind::BorrowEnd, EffectKind::HoldEnd] {
            m.effect_ids[effect.0 as usize].0.role = kind;
            assert_eq!(witness(m, MarkRef::Arrival { site, incoming }).1, edge);
            assert_eq!(witness(m, MarkRef::DotInput(site)).1, edge);
        }
    })
}

#[test]
fn model_witnesses() {
    model_in("tests/rv3_issues/1695_mut_read_then_oneline_if.rs", "run", |f, m| {
        let find = |at| {
            m.sites
                .sites
                .iter()
                .find(|s| matches!(s.origin, SiteOrigin::Mir { point: SegmentPoint::Before(l), .. } if l == at))
                .unwrap()
                .id
        };
        let first = find(loc(1, 6));
        let second = find(loc(5, 2));
        for (mark, cut) in [
            (MarkRef::DotInput(first), Cut::Before(loc(1, 6))),
            (MarkRef::DotEffect(first), Cut::At(loc(1, 6))),
            (MarkRef::DotOutput(second), Cut::Before(loc(5, 2))),
        ] {
            assert_eq!(witness(m, mark).1, Point(cut));
        }
        let no_lane = MarkRef::Stroke { lane: LaneId(u32::MAX), from: first, to: second };
        let departure = MarkRef::Departure { site: first, outgoing: EdgeId(0) };
        for mark in [no_lane, MarkRef::JoinSummary(first), departure] {
            assert_eq!(witness(m, mark).1, Union(vec![]), "{mark:?} has no known place");
        }
        assert_eq!(
            endpoint_span(m, first, second),
            Span { from: vec![Cut::Before(loc(1, 6))], to: vec![Cut::Before(loc(5, 2))] }
        );
        let i = m.arrow_records.iter().position(|r| r.at.is_some()).unwrap();
        assert_eq!(witness(m, MarkRef::Arrow(ArrowId(i as u32))).1, Edge(loc(0, 1), loc(1, 0)));
        // An arrival that names an edge names one of the runtime graph.
        let cfg = f.cfgs[0].as_ref().unwrap();
        let edges: Vec<_> = m
            .sites
            .edges
            .iter()
            .filter_map(|e| match witness(m, MarkRef::Arrival { site: e.to, incoming: e.id }).1 {
                Edge(a, b) => Some((a, b)),
                _ => None,
            })
            .collect();
        assert!(!edges.is_empty());
        for (a, b) in edges {
            assert!(cfg.0.edges(a).any(|(_, to)| to == b), "{a:?} -> {b:?}");
        }
    })
}
/// A join's dot stands at the first point after the arms meet.
#[test]
fn join_dots() {
    for (path, name, dots) in [
        // The early return's end comes before the join, for the same place.
        ("arm_value_after_early_exit_1501", "first", vec![(545, loc(4, 1)), (546, loc(7, 0))]),
        ("arm_ref_binding_passed_on_1327", "pick", vec![(57, loc(5, 0))]),
        ("or_pattern_join_review", "three", vec![(620, loc(6, 4))]),
        ("call_arg_branch_value_1174", "wrap", vec![(240, loc(6, 0))]),
        ("branch_holder_1435", "nested", vec![(349, loc(8, 0))]),
    ] {
        model_in(&format!("tests/{path}.rs"), name, |_, m| {
            for &(id, at) in &dots {
                assert_eq!(witness(m, MarkRef::DotEffect(SiteId(id))).1, Point(Cut::At(at)), "{name}");
            }
            if name == "three" {
                // One arrival per pattern of `A | B | C`.
                for (id, bb) in [(575, 5), (597, 4), (619, 1)] {
                    assert_eq!(witness(m, MarkRef::DotEffect(SiteId(id))).1, Edge(loc(bb, 4), loc(6, 0)));
                }
            }
        })
    }
}
#[test]
fn false_arm() {
    model_in("tests/incoming_leg_through_later_join_1966.rs", "conditional_drop", |_, m| {
        assert_eq!(witness(m, MarkRef::DotOutput(SiteId(111))).1, Edge(loc(0, 2), loc(2, 0)));
        let mark = MarkRef::Stroke { lane: LaneId(11), from: SiteId(111), to: SiteId(170) };
        let leg = lanes(m).nth(11).unwrap().spans[0].leg.clone();
        let piece = segment(m, SiteId(116), SiteId(170), leg);
        assert!(matches!(stroke(m, mark, View::Runtime, Some(&piece)), Some(DrawnSpan { from: Cut::Before(l), to, .. })
            if l == loc(2, 1) && to == [Cut::OnEdge(l, loc(5, 0))]));
    })
}
#[test]
fn join_arrival() {
    // Both arms go to bb3[0]. The one that ran bb1[0] comes from bb1[2].
    model("join", |_, m| {
        let mark = arriving(m, SegmentPoint::After(loc(1, 0)), SegmentPoint::Before(loc(3, 0)));
        assert_eq!(witness(m, mark).1, Edge(loc(1, 2), loc(3, 0)));
    })
}
/// Past the join every path uses the same edges, so the arrival has to
/// remember the arm it comes from.
#[test]
fn arrival_past_the_join() {
    let from = SegmentPoint::After(loc(1, 0));
    for (to, cut) in [
        (SegmentPoint::Before(loc(3, 2)), Cut::Before(loc(3, 2))),
        (SegmentPoint::Edge { from: loc(3, 0), to: loc(3, 1) }, Cut::OnEdge(loc(3, 0), loc(3, 1))),
    ] {
        model("join", |_, m| {
            let mark = arriving(m, from, to);
            let w = witness(m, mark).1;
            assert!(matches!(&w, Route { from: f, at, .. } if *f == from && *at == cut), "{w:?}");
        })
    }
}
/// bb6[5] assigns `_1` in each pass of the loop: a line back to it comes
/// from the pass before.
#[test]
fn arrival_from_the_pass_before() {
    model("resets", |_, m| {
        let l = loc(6, 5);
        let s = m.sites.sites.iter().find(|s| m.sites.places[s.place.0 as usize].locals.contains(&1)).unwrap().clone();
        let mut at =
            |point| m.sites.site(s.place, SiteOrigin::Point { point, why: "test" }, s.route, 1, None, None, vec![]);
        let from = at(SegmentPoint::After(l));
        let site = at(SegmentPoint::Before(l));
        let incoming = m.sites.edge(from, site, FlowRole::Sequence, false);
        let w = witness(m, MarkRef::Arrival { site, incoming }).1;
        assert!(matches!(&w, Route { from: SegmentPoint::After(a), at: Cut::Before(b), .. } if (*a, *b) == (l, l)), "{w:?}");
    })
}
#[test]
fn result_edge() {
    model("results", |f, m| {
        // A call's result arrives on its normal edge, an argument at the call.
        let at = loc(0, 3);
        let i = m.arrow_records.iter().position(|r| r.at == Some(at) && r.from_call.is_some()).unwrap();
        let d = domain(f, m, MarkRef::Arrow(ArrowId(i as u32)), View::Borrowck, Window::At);
        assert_eq!(d.witness, Edge(at, loc(1, 0)));
        let arg = m.arrow_records.iter().position(|r| r.consumer == Some(loc(1, 5))).unwrap();
        assert_eq!(witness(m, MarkRef::Arrow(ArrowId(arg as u32))).1, Point(Cut::At(loc(1, 5))));
    })
}
#[test]
fn from_call() {
    // `_1 = String::from(..)` ends bb0 and returns to bb1[0].
    model("calls", |_, m| {
        let from = point(m, SegmentPoint::Edge { from: loc(0, 1), to: loc(1, 0) });
        let to = point(m, SegmentPoint::Before(loc(2, 3)));
        let result = effect_at(m, loc(0, 1), loc(1, 0), EffectKind::Init);
        for from in [from, result] {
            assert_eq!(
                endpoint_span(m, from, to),
                Span { from: vec![Cut::OnEdge(loc(0, 1), loc(1, 0))], to: vec![Cut::Before(loc(2, 3))] }
            );
        }
    })
}
#[test]
fn normal_init() {
    model("results", |f, m| {
        let site = SiteId(111);
        for mark in [MarkRef::DotEffect(site), MarkRef::Arrival { site, incoming: EdgeId(103) }] {
            assert_eq!(domain(f, m, mark, View::Borrowck, Window::At).witness, Point(Cut::AfterNormal(loc(0, 3))));
        }
        assert_eq!(witness(m, MarkRef::DotEffect(SiteId(116))).1, Point(Cut::At(loc(1, 4))));
    })
}
#[test]
fn release_only_on_its_edge() {
    // The switch bb0[6] frees the borrow on the way to bb1 only.
    model("join", |_, m| {
        let id = effect_at(m, loc(0, 6), loc(1, 0), EffectKind::BorrowEnd);
        for mark in [MarkRef::DotInput(id), MarkRef::DotEffect(id), MarkRef::DotOutput(id)] {
            assert_eq!(witness(m, mark).1, Edge(loc(0, 6), loc(1, 0)));
        }
    })
}
#[test]
fn release_inputs() {
    model("release", |_, m| {
        let switch = loc(0, 5);
        for (id, from, to) in [
            (82, switch, loc(3, 0)),
            (134, switch, loc(3, 0)),
            (77, loc(1, 1), loc(1, 2)),
            (129, loc(1, 1), loc(1, 2)),
        ] {
            let site = SiteId(id);
            assert_eq!(witness(m, MarkRef::DotInput(site)).1, Edge(from, to));
            assert_eq!(boundary(m, site, false), Some(Cut::OnEdge(from, to)));
        }
    })
}
#[test]
fn source_ties() {
    model("release", |f, m| {
        let cfg = f.cfgs[0].as_ref().unwrap();
        let src = SiteId(67);
        assert_eq!(super::point(m, src), Some(SegmentPoint::After(loc(0, 5))));
        // The false exit releases immediately. On the true exit the
        // next use is still reached, but the later join is past both ends.
        assert!(arrival(m, cfg, src, Cut::Before(loc(3, 1))).is_none());
        assert_eq!(arrival(m, cfg, src, Cut::Before(loc(1, 1))), Some(Edge(loc(1, 0), loc(1, 1))));
        assert_eq!(witness(m, MarkRef::Arrival { site: SiteId(95), incoming: EdgeId(86) }).1, Union(vec![]));
        // A source on the incoming edge precedes an effect at its destination.
        let s = m.sites.get(src).clone();
        let point = SegmentPoint::Edge { from: loc(1, 0), to: loc(1, 1) };
        let edge =
            m.sites.site(s.place, SiteOrigin::Point { point, why: "tie" }, s.route, 1, None, None, vec![]);
        assert!(arrival(m, cfg, edge, Cut::Before(loc(1, 2))).is_none());
    })
}
#[test]
fn one_arrival_per_arm() {
    model("nested", |_, m| {
        // a is read before the switch, with no writes in either arm.
        let s = m.sites.sites.iter().find(|s| m.sites.places[s.place.0 as usize].locals.contains(&1)).unwrap().clone();
        let mut sample =
            |p| m.sites.site(s.place, SiteOrigin::Point { point: p, why: "test" }, s.route, 1, None, None, vec![]);
        let from = sample(SegmentPoint::Before(loc(0, 2)));
        let site = sample(SegmentPoint::Before(loc(6, 0)));
        let mark = MarkRef::Arrival { site, incoming: m.sites.edge(from, site, FlowRole::Sequence, false) };
        assert_eq!(witness(m, mark).1, Union(vec![Edge(loc(4, 1), loc(6, 0)), Edge(loc(5, 1), loc(6, 0))]));
    })
}
#[test]
fn join_stroke() {
    model("checker", |f, m| {
        let from = SiteId(130);
        let at = loc(3, 0);
        assert_eq!(witness(m, MarkRef::DotOutput(from)).1, Union(vec![Edge(loc(1, 1), at), Edge(loc(2, 4), at)]));
        assert_eq!(boundary(m, from, true), Some(Cut::Before(at)));
        // The line that starts at the join exists for both views.
        let mark = MarkRef::Stroke { lane: LaneId(1), from, to: SiteId(101) };
        for view in [View::Runtime, View::Borrowck] {
            assert_ne!(domain(f, m, mark, view, Window::Throughout).witness, Union(vec![]));
        }
    })
}
#[test]
fn a_stroke_needs_its_lane() {
    model("join", |f, m| {
        let (lane, from, to) = lanes(m)
            .enumerate()
            .find_map(|(i, l)| {
                l.spans.iter().find_map(|s| {
                    let (a, b) = (s.sites.from?, s.sites.to?);
                    super::point(m, a)?;
                    super::point(m, b)?;
                    Some((LaneId(i as u32), a, b))
                })
            })
            .unwrap();
        let mark = MarkRef::Stroke { lane, from, to };
        let d = domain(f, m, mark, View::Runtime, Window::Throughout);
        assert!(matches!(d.witness, DrawnSpan { .. }));
        assert_eq!(d.window, Window::Throughout);
        let other = MarkRef::Stroke { lane: LaneId(u32::MAX), from, to };
        assert_eq!(domain(f, m, other, View::Runtime, Window::Throughout).witness, Union(vec![]));
    })
}
