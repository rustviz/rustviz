//! A lifetime inside a whole operand can be the first lifetime of
//! the result. Read the actual type at this call, before erasure.
//! The origin of the outer argument pointer is a different question.
use super::{bad, Check};
use rustc_middle::{
    mir,
    ty::{self, TyCtxt},
};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub(in crate::steps) struct Position {
    pub(in crate::steps) argument: usize,
    pub(in crate::steps) cell: usize,
    pub(super) actual: usize,
    pub(super) formal: usize,
    #[serde(skip)]
    pub(in crate::steps) span: rustc_span::Span,
}

pub(super) fn positions<'tcx>(
    tcx: TyCtxt<'tcx>,
    body: &mir::Body<'tcx>,
    sig: ty::FnSig<'tcx>,
    args: &[rustc_span::Spanned<mir::Operand<'tcx>>],
    at: usize,
) -> Check<Vec<Position>> {
    let mut found = vec![];
    let ty::Ref(r, _, _) = *sig.output().kind() else {
        return Ok(found);
    };
    let ty::ReVar(result) = r.kind() else {
        return Ok(found);
    };
    for (argument, formal) in sig.inputs().iter().enumerate() {
        let start = usize::from(formal.is_ref());
        for (cell, origin) in formal
            .walk()
            .filter_map(|a| a.as_region())
            .enumerate()
            .skip(start)
        {
            if origin != r {
                continue;
            }
            let arg = args.get(argument).ok_or(bad(at, "missing whole operand"))?;
            let actual = arg
                .node
                .ty(&body.local_decls, tcx)
                .walk()
                .filter_map(|a| a.as_region())
                .nth(cell)
                .ok_or(bad(at, "no region in whole operand"))?;
            found.push(Position {
                argument,
                cell,
                actual: super::instance::item_region(actual, at)?,
                formal: result.as_usize(),
                span: arg.span,
            });
        }
    }
    Ok(found)
}

use std::collections::{BTreeMap, BTreeSet};

pub(super) fn results<'a>(
    w: &super::Walk<'_, '_>,
    opened: &BTreeMap<mir::Local, BTreeSet<usize>>,
    reach: impl Fn(usize) -> Check<&'a BTreeSet<usize>>,
) -> Check<crate::steps::history::Results> {
    let mut found = BTreeMap::new();
    for app in &w.evidence.instances {
        let Some(output) = app.result else { continue };
        let needed = super::instance::sources(&app.outlives, output);
        let always = super::instance::sources(&app.outlives, 0);
        let mut indices = BTreeSet::<usize>::new();
        for p in &app.stored {
            indices.extend(reach(p.actual)?);
        }
        // A later application can take an address already opened
        // by a previous call or by copying a reference from a list.
        for f in w.evidence.formals.iter().filter(|f| f.call == app.call) {
            if needed.contains(&f.region) && !always.contains(&f.region) {
                if let Some(issues) = f
                    .local()
                    .and_then(|l| opened.get(&mir::Local::from_usize(l)))
                {
                    indices.extend(issues);
                }
            }
        }
        let issues = indices
            .iter()
            .filter_map(|i| w.issued.get(i).copied())
            .collect::<BTreeSet<_>>();
        if !issues.is_empty() {
            found.insert(app.call, issues.into_iter().collect());
        }
    }
    Ok(found)
}

#[test]
fn an_input_inside_an_option_needs_its_own_edge_at_the_call() {
    use super::{prove, Machine, PoloniusInput};
    use crate::steps::{compiler_test::with_compiler, lowered};
    with_compiler("84/from_an_option", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "one_or_the_other")
            .unwrap();
        let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let check = |change: &dyn Fn(&mut PoloniusInput)| {
            let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
            let mut h = m.trace().unwrap();
            let mut input = m.facts.input_facts.as_deref().unwrap().clone();
            change(&mut input);
            prove(&m, &input, &mut h)
        };
        let evidence = check(&|_| {}).unwrap();
        let positions = evidence
            .instances
            .iter()
            .flat_map(|app| &app.stored)
            .collect::<Vec<_>>();
        let [p] = positions.as_slice() else { panic!() };
        assert_eq!((p.argument, p.cell), (0, 0));
        let altered = check(&|input| {
            let edge = input
                .subset_base
                .iter_mut()
                .find(|(a, b, _)| (a.as_usize(), b.as_usize()) == (p.actual, p.formal))
                .unwrap();
            let earlier = input.cfg_edge[0].0;
            assert_ne!(edge.2, earlier);
            edge.2 = earlier;
        });
        assert!(altered.is_err());
    });
}
