//! Universal assumptions at definition and fresh regions at a call.
//! Early-bound regions occur in the item arguments. Late-bound
//! regions occur only after checking the call operands.
use super::*;
use rustc_hir::def_id::DefId;

// Outlives edges are instantiated at this one application. Start with
// the destination itself and repeatedly close under the declarations.
pub(in crate::steps) fn sources(bounds: &[[usize; 2]], destination: usize) -> BTreeSet<usize> {
    let mut set = BTreeSet::from([destination]);
    loop {
        let n = set.len();
        for &[longer, shorter] in bounds {
            if set.contains(&shorter) {
                set.insert(longer);
            }
        }
        if n == set.len() {
            return set;
        }
    }
}

const STATIC: usize = 0;

fn reference(t: ty::Ty<'_>, i: usize) -> Check<ty::Region<'_>> {
    match *t.kind() {
        ty::Ref(r, _, _) => Ok(r),
        _ => Err(bad(i, "reference formal")),
    }
}

fn constraints(
    predicates: ty::InstantiatedPredicates<'_>,
    i: usize,
    id: impl Fn(ty::Region<'_>) -> Check<usize>,
) -> Check<Vec<[usize; 2]>> {
    let mut arcs = BTreeSet::new();
    for p in predicates.predicates {
        let Some(ty::ClauseKind::RegionOutlives(ty::OutlivesPredicate(long, short))) =
            p.skip_norm_wip().kind().no_bound_vars()
        else {
            return Err(bad(i, "unexpected predicate"));
        };
        let (a, b) = (id(long)?, id(short)?);
        // The compiler constraint set discards reflexive edges.
        if a != b {
            arcs.insert([a, b]);
        }
    }
    Ok(arcs.into_iter().collect())
}

// For free and inherent functions with lifetime parameters only,
// UniversalRegionsBuilder numbers 'static first, then parent and
// item arguments in declaration order, then the regions of the
// binder, then the function body.
pub(super) struct Boundary {
    early: usize,
    pub(super) assumptions: Vec<[usize; 2]>,
}

impl Boundary {
    pub(super) fn read(tcx: TyCtxt<'_>, def: DefId, input: &PoloniusInput) -> Check<Self> {
        let early = tcx.generics_of(def).count();
        let sig = tcx.fn_sig(def).instantiate_identity().skip_norm_wip();
        let body = 1 + early + sig.bound_vars().len();
        if input
            .universal_region
            .iter()
            .map(|v| v.as_usize())
            .ne(0..=body)
        {
            return Err(bad(0, "universal inventory"));
        }
        let assumptions = constraints(tcx.predicates_of(def).instantiate_identity(tcx), 0, |r| {
            Self::universal(early, r)
        })?;
        let mut expected = BTreeSet::new();
        expected.extend((1..=body).map(|fr| [STATIC, fr]));
        expected.extend((0..body).map(|fr| [fr, body]));
        expected.extend(assumptions.iter().copied());
        // In &Vec<&T>, every inner reference must outlive the
        // enclosing reference. These are implied by well-formedness,
        // not extra where clauses to report in the declaration.
        for t in sig.skip_binder().inputs() {
            if let ty::Ref(outer, inside, _) = *t.kind() {
                for inner in inside.walk().filter_map(|a| a.as_region()) {
                    let from = Self::universal(early, inner)?;
                    let to = Self::universal(early, outer)?;
                    if from != to {
                        expected.insert([from, to]);
                    }
                }
            }
        }
        let actual = input
            .known_placeholder_subset
            .iter()
            .map(|(a, b)| [a.as_usize(), b.as_usize()])
            .collect::<BTreeSet<_>>();
        if actual != expected {
            return Err(bad(0, "universal outlives assumptions"));
        }
        Ok(Self { early, assumptions })
    }

    fn universal(early: usize, r: ty::Region<'_>) -> Check<usize> {
        match r.kind() {
            ty::ReStatic => Ok(STATIC),
            ty::ReEarlyParam(p) if (p.index as usize) < early => Ok(1 + p.index as usize),
            ty::ReBound(ty::BoundVarIndexKind::Bound(ty::INNERMOST), b) => {
                Ok(1 + early + b.var.as_usize())
            }
            _ => Err(bad(0, "universal region")),
        }
    }

    pub(super) fn bind(&self, t: ty::Ty<'_>, vid: usize) -> Check<()> {
        if Self::universal(self.early, reference(t, 0)?)? != vid {
            return Err(bad(0, "wrong signature universal"));
        }
        Ok(())
    }
}

#[derive(Debug, Serialize)]
pub(in crate::steps) struct Application {
    pub(in crate::steps) call: Id,
    #[serde(skip)]
    pub(in crate::steps) definition: DefId,
    pub(super) at: [usize; 2],
    early: Vec<usize>,
    /// Corresponding inferred and ascribed variables, in item order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    annotation: Vec<[usize; 2]>,
    pub(in crate::steps) outlives: Vec<[usize; 2]>,
    pub(in crate::steps) result: Option<usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(in crate::steps) stored: Vec<super::stored::Position>,
}

pub(super) struct Instance {
    pub(super) private: BTreeSet<usize>,
    late: BTreeMap<usize, usize>,
    pub(super) early: Vec<usize>,
    pub(super) annotation: Vec<[usize; 2]>,
    pub(super) outlives: Vec<[usize; 2]>,
}

pub(super) fn item_region(r: ty::Region<'_>, i: usize) -> Check<usize> {
    match r.kind() {
        ty::ReStatic => Ok(STATIC),
        ty::ReVar(v) => Ok(v.as_usize()),
        _ => Err(bad(i, "item region")),
    }
}

impl Instance {
    pub(super) fn new<'tcx>(
        tcx: TyCtxt<'tcx>,
        def: DefId,
        params: ty::GenericArgsRef<'tcx>,
        i: usize,
    ) -> Check<Self> {
        let mut private = BTreeSet::new();
        let mut early = vec![];
        let mut outlives = vec![];
        // External operations are the independently recognized closed
        // operations. They introduce no early-bound lifetime parameter.
        if def.is_local() && params.iter().all(|p| p.as_region().is_some()) {
            for arg in params.iter() {
                let r = arg.as_region().ok_or(bad(i, "not a lifetime argument"))?;
                let region = item_region(r, i)?;
                if region == STATIC || !private.insert(region) {
                    return Err(bad(i, "shared item argument"));
                }
                early.push(region);
            }
            outlives = constraints(tcx.predicates_of(def).instantiate(tcx, params), i, |r| {
                item_region(r, i)
            })?;
        }
        Ok(Self {
            private,
            early,
            annotation: vec![],
            late: BTreeMap::new(),
            outlives,
        })
    }

    pub(super) fn bind(&mut self, t: ty::Ty<'_>, vid: usize, i: usize) -> Check<()> {
        self.bind_region(reference(t, i)?, vid, i)
    }

    pub(super) fn bind_region(
        &mut self,
        lifetime: ty::Region<'_>,
        vid: usize,
        i: usize,
    ) -> Check<()> {
        if let ty::ReBound(ty::BoundVarIndexKind::Bound(ty::INNERMOST), r) = lifetime.kind() {
            let consistent = match self.late.insert(r.var.as_usize(), vid) {
                Some(old) => old == vid,
                None => self.private.insert(vid),
            };
            if !consistent {
                return Err(bad(i, "inconsistent signature instance"));
            }
        } else if item_region(lifetime, i)? != vid {
            return Err(bad(i, "wrong input region"));
        }
        Ok(())
    }

    pub(super) fn region(&self, t: ty::Ty<'_>, i: usize) -> Check<usize> {
        let r = reference(t, i)?;
        match r.kind() {
            ty::ReBound(ty::BoundVarIndexKind::Bound(ty::INNERMOST), r) => self
                .late
                .get(&r.var.as_usize())
                .copied()
                .ok_or(bad(i, "missing late region")),
            _ => item_region(r, i),
        }
    }

    pub(super) fn record(
        self,
        call: Id,
        loc: Location,
        definition: DefId,
        result: Option<usize>,
        stored: Vec<super::stored::Position>,
    ) -> Application {
        Application {
            call,
            definition,
            at: position(loc),
            early: self.early,
            annotation: self.annotation,
            outlives: self.outlives,
            result,
            stored,
        }
    }
}

#[test]
fn the_qualified_path_needs_all_three_layers_of_regions() {
    use crate::steps::{compiler_test::with_compiler, lowered};
    with_compiler("33/picker", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "choose")
            .unwrap();
        let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let inspect = |change: &dyn Fn(&mut PoloniusInput)| {
            let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
            let mut h = m.trace().unwrap();
            let mut input = m.facts.input_facts.as_deref().unwrap().clone();
            change(&mut input);
            prove(&m, &input, &mut h)
        };
        let proof = inspect(&|_| {}).unwrap();
        let app = &proof.instances[0];
        assert_eq!(app.annotation.len(), 2);
        let mut links = vec![];
        for (&actual, &[inferred, written]) in app.early.iter().zip(&app.annotation) {
            links.extend([
                [actual, inferred],
                [inferred, actual],
                [inferred, written],
                [written, inferred],
            ]);
        }
        let bound = [app.annotation[0][1], app.annotation[1][1]];
        links.push(bound);
        for link in links {
            // For a path-wide requirement, remove only one copy of
            // the edge. All other points still have the same reachability.
            let missing = inspect(&|raw| {
                let index = raw
                    .subset_base
                    .iter()
                    .rposition(|(a, b, _)| [a.as_usize(), b.as_usize()] == link)
                    .unwrap();
                raw.subset_base.swap_remove(index);
            });
            assert!(
                matches!(
                    missing,
                    Err(Error::Loan {
                        reason: "missing call constraint",
                        ..
                    })
                ),
                "{link:?}"
            );
        }
        // A redundant implication between the two call variables
        // would preserve both owners. It still has to be rejected.
        let shortcut = inspect(&|raw| {
            let (a, _, point) = *raw
                .subset_base
                .iter()
                .find(|(r, _, _)| r.as_usize() == app.early[0])
                .unwrap();
            let (b, _, _) = *raw
                .subset_base
                .iter()
                .find(|(r, _, _)| r.as_usize() == app.early[1])
                .unwrap();
            raw.subset_base.push((a, b, point));
        });
        assert!(matches!(
            shortcut,
            Err(Error::Loan {
                reason: "shared call instance",
                ..
            })
        ));
    });
}

#[test]
fn ground_calls_and_permanent_inputs_still_need_their_edges() {
    use crate::steps::{compiler_test::with_compiler, lowered};
    for (case, name) in [
        ("35/ground_bounds", "pair"),
        ("35/ground_bounds", "plain"),
        ("35/ground_bounds", "also"),
        ("35/static_bounds", "uses"),
    ] {
        with_compiler(case, move |tcx, file| {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == name)
                .unwrap();
            let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let inspect = |alter: &dyn Fn(&mut PoloniusInput)| {
                let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
                let mut h = m.trace().unwrap();
                let mut input = m.facts.input_facts.as_deref().unwrap().clone();
                alter(&mut input);
                prove(&m, &input, &mut h)
            };
            let proof = inspect(&|_| {}).unwrap();
            if name == "pair" {
                assert_eq!(proof.assumptions, [[1, 2]]);
                assert!(matches!(
                    inspect(&|raw| {
                        raw.known_placeholder_subset
                            .retain(|(a, b)| [a.as_usize(), b.as_usize()] != [1, 2]);
                    }),
                    Err(Error::Loan {
                        reason: "universal outlives assumptions",
                        ..
                    })
                ));
                return;
            }
            let mut missing = 0;
            let mut implicit = 0;
            for app in proof.instances {
                let &[bound] = app.outlives.as_slice() else {
                    unreachable!()
                };
                // Transport a qualified bound to the path annotation.
                let mut edge = bound;
                for (i, &[_, written]) in app.annotation.iter().enumerate() {
                    for v in &mut edge {
                        if *v == app.early[i] {
                            *v = written;
                        }
                    }
                }
                if bound[0] == STATIC && !app.annotation.is_empty() {
                    implicit += 1;
                    // This tautology is absent. Adding an incidence we
                    // did not expect must also be detected.
                    assert!(matches!(
                        inspect(&|raw| {
                            let zero = raw.universal_region[0];
                            let target = raw
                                .subset_base
                                .iter()
                                .find(|(_, r, _)| r.as_usize() == edge[1])
                                .unwrap()
                                .1;
                            raw.subset_base.push((zero, target, raw.cfg_edge[0].0));
                        }),
                        Err(Error::Loan {
                            reason: "shared call instance",
                            ..
                        })
                    ));
                } else {
                    missing += 1;
                    assert!(matches!(
                        inspect(&|raw| {
                            let n = raw
                                .subset_base
                                .iter()
                                .rposition(|(a, b, _)| [a.as_usize(), b.as_usize()] == edge)
                                .unwrap();
                            raw.subset_base.remove(n);
                        }),
                        Err(Error::Loan {
                            reason: "missing call constraint",
                            ..
                        })
                    ));
                }
            }
            assert_eq!(
                (missing, implicit),
                match name {
                    "plain" => (2, 0),
                    "also" => (1, 0),
                    "uses" => (2, 2),
                    _ => unreachable!(),
                }
            );
        });
    }
}
