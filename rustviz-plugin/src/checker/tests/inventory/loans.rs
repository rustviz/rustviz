//! Read the borrow set, untracked references and edge losses without
//! consulting the product's list of releases or its holder proofs.
use super::*;
use rustc_borrowck::consumers::{BorrowIndex, Borrows};
use rustc_mir_dataflow::Analysis;

fn outer(t: Ty<'_>) -> Option<usize> {
    if let ty::Ref(r, _, _) = t.kind() {
        if let ty::ReVar(v) = r.kind() {
            return Some(v.index());
        }
    }
    None
}

pub(super) fn lifetimes<'tcx>(tcx: TyCtxt<'tcx>, raw: &BodyWithBorrowckFacts<'tcx>, t: &Table, e: &mut Expected) {
    let b = &raw.body;
    let mut facts = BTreeSet::new();
    let tracked = raw.borrow_set.location_map();
    for (i, (&at, data)) in tracked.iter().enumerate() {
        let r = &t.borrows[i];
        assert_eq!(r.made, at);
        assert!(r.tracked);
        assert!(facts.insert((
            0,
            at,
            operands::place(tcx, data.borrowed_place()),
            operands::place(tcx, data.assigned_place()),
            data.region().index(),
            matches!(data.kind(), mir::BorrowKind::Fake(_))
        )));
    }
    e.note("borrow_set", tracked.len());
    for arg in b.args_iter() {
        if let Some(region) = outer(b.local_decls[arg].ty) {
            assert!(facts.insert((
                1,
                mir::START_BLOCK.start_location(),
                PlaceId::root(arg),
                PlaceId::root(arg),
                region,
                false
            )));
            e.note("parameter_label", 1);
        }
    }
    for (block, data) in b.basic_blocks.iter_enumerated() {
        for (statement_index, stmt) in data.statements.iter().enumerate() {
            let Stmt::Assign(a) = &stmt.kind else {
                continue;
            };
            let at = Location { block, statement_index };
            let dst = operands::place(tcx, a.0);
            match &a.1 {
                Rvalue::Ref(r, k, src) if !tracked.contains_key(&at) => {
                    if let ty::ReVar(v) = r.kind() {
                        assert!(facts.insert((
                            2,
                            at,
                            operands::place(tcx, *src),
                            dst,
                            v.index(),
                            matches!(k, mir::BorrowKind::Fake(_))
                        )));
                        e.note("untracked_ref", 1);
                    }
                }
                Rvalue::Use(mir::Operand::Constant(_)) => {
                    if let Some(region) = outer(a.0.ty(b, tcx).ty) {
                        assert!(facts.insert((3, at, dst.clone(), dst, region, false)));
                        e.note("constant_label", 1);
                    }
                }
                _ => {}
            }
        }
    }
    for i in 0..facts.len() {
        e.expect(Issue(i));
    }
    for (i, r) in t.borrows.iter().enumerate() {
        let kind = match (r.source, r.tracked) {
            (Source::Reference, true) => 0,
            (Source::Parameter, false) => 1,
            (Source::Reference, false) => 2,
            (Source::Constant, false) => 3,
            _ => panic!("invalid source"),
        };
        assert_eq!(i, r.id);
        let key =
            (kind, r.made, t.vars[r.place].key.clone(), t.vars[r.into].key.clone(), r.region, r.how.is_none());
        assert!(facts.remove(&key), "unknown loan {key:?}");
    }
    assert!(facts.is_empty(), "unaccounted references {facts:?}");
    if t.borrows.is_empty() || raw.input_facts.is_none() {
        assert!(t.relations.ends.is_empty());
        return;
    }
    let input = raw.input_facts.as_deref().unwrap();
    let table = raw.location_table.as_ref().unwrap();
    let g = &t.graph;
    let mut issued = vec![BTreeSet::new(); g.nodes.len()];
    let mut labels = vec![];
    for r in &t.borrows {
        if let Some(n) = g.id(r.made) {
            issued[n].insert(r.id);
        }
        if !r.tracked {
            let p = if r.source == Source::Parameter { table.start_index(r.made) } else { table.mid_index(r.made) };
            labels.push((origins::Origin::from_usize(r.region), BorrowIndex::from_usize(r.id), p));
        }
    }

    // Fresh NLL cursor on rustc's graph. On a specific edge a tracked
    // loan must be both sent by its source and accepted at its target.
    let mut cursor = Borrows::new(tcx, b, &raw.region_inference_context, &raw.borrow_set)
        .iterate_to_fixpoint(tcx, b, None)
        .into_results_cursor(b);
    let mut before = Vec::new();
    let mut sent = Vec::new();
    let mut returned = BTreeSet::new();
    // Reuse only the solver of the raw Polonius origin facts. Join
    // origin membership to local use and drop liveness independently.
    let flow = origins::with_labels(input, &labels);
    let mut held = vec![BTreeSet::new(); g.nodes.len()];
    for (n, node) in g.nodes.iter().enumerate() {
        let at = node.at;
        cursor.seek_before_primary_effect(at);
        before.push(cursor.get().clone());
        cursor.seek_after_primary_effect(at);
        sent.push(cursor.get().clone());
        let point = table.start_index(at);
        let is_return = at == b.terminator_loc(at.block)
            && matches!(b[at.block].terminator().kind, Term::Return | Term::TailCall { .. });
        if let Some(map) = flow.origin_contains_loan_at.get(&point) {
            for (uses, locals) in [
                (&input.use_of_var_derefs_origin, flow.var_live_on_entry.get(&point)),
                (&input.drop_of_var_derefs_origin, flow.var_drop_live_on_entry.get(&point)),
            ] {
                let Some(live) = locals else { continue };
                for &(local, origin) in uses {
                    if !live.contains(&local) {
                        continue;
                    }
                    for loan in map.get(&origin).into_iter().flatten() {
                        let id = loan.index();
                        if t.borrows[id].how.is_none() || (id < tracked.len() && !before[n].contains(*loan)) {
                            continue;
                        }
                        held[n].insert(id);
                        if is_return && local == mir::RETURN_PLACE {
                            returned.insert(id);
                        }
                    }
                }
            }
        }
    }
    let mut losses = BTreeSet::new();
    for (n, node) in g.nodes.iter().enumerate() {
        let mut live = issued[n].clone();
        live.extend(held[n].iter().copied());
        live.extend(before[n].iter().map(|l| l.index()));
        if node.after.is_empty() {
            for &id in live.difference(&returned) {
                losses.insert((id, n, None));
            }
        }
        for &edge in &node.after {
            let dest = g.edges[edge].to;
            for &id in &live {
                let l = BorrowIndex::from_usize(id);
                let persists = if id < tracked.len() {
                    sent[n].contains(l) && before[dest].contains(l)
                } else {
                    held[dest].contains(&id)
                };
                if !persists {
                    assert!(losses.insert((id, n, Some(edge))));
                }
            }
        }
    }
    e.note("nll_end", losses.iter().filter(|p| p.0 < tracked.len()).count());
    e.note("label_end", losses.iter().filter(|p| p.0 >= tracked.len()).count());
    for i in 0..losses.len() {
        e.expect(End(i));
    }
    for r in &t.relations.ends {
        assert!(losses.remove(&(r.loan, r.at, r.edge)), "spurious end {r:?}");
    }
    assert!(losses.is_empty(), "lost releases {losses:?}");
}
