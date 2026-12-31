//! Compare every tracked bit, including the parent's own bit. A
//! projected move clears only that field. A scheduled root Drop
//! makes the entire tracked subtree missing in the checking graph.
use super::*;
use rustc_mir_dataflow::{
    impls::{EverInitializedPlaces, MaybeUninitializedPlaces},
    move_paths::{InitKind, InitLocation, MoveData},
    Analysis,
};

pub(super) fn check<'tcx>(
    tcx: TyCtxt<'tcx>,
    b: &Body<'tcx>,
    p: &Program,
    e: &loans::Evidence,
) -> Result<(Vec<Place>, Vec<Gap>)> {
    let moves = MoveData::gather_moves(b, tcx, |_| true);
    let mut u = MaybeUninitializedPlaces::new(tcx, b, &moves)
        .iterate_to_fixpoint(tcx, b, None)
        .into_results_cursor(b);
    let mut prior = EverInitializedPlaces::new(b, &moves)
        .iterate_to_fixpoint(tcx, b, None)
        .into_results_cursor(b);
    let len = b.local_decls.len();
    let fields = p.input.product.fields.len();
    let mut owners: Vec<_> = (0..fields).map(Place::Field).collect();
    let mut here = vec![false; len];
    here[1] = true;
    let mut ever = here.clone();
    let mut gaps = vec![];
    let mut cuts = p.input.breaks.iter().peekable();

    let root = moves
        .rev_lookup
        .find_local(Local::from_usize(1))
        .context("owner path")?;
    let mut paths = vec![root; fields];
    for (i, path) in moves.move_paths.iter_enumerated() {
        if !path.place.projection.is_empty() {
            let field = projection(tcx, b, path.place)?;
            ensure!(
                paths[field] == root && path.parent == Some(root),
                "duplicate or unrelated child"
            );
            paths[field] = i;
        } else {
            ensure!(
                moves.init_path_map[i].len() == 1,
                "one initialization per root"
            );
        }
    }
    for init in moves.inits.iter() {
        ensure!(init.kind == InitKind::Deep, "shallow initialization");
        let dst = moves.move_paths[init.path].place;
        match init.location {
            InitLocation::Argument(l) => {
                ensure!(l.index() == 1 && dst.as_local() == Some(l), "argument")
            }
            InitLocation::Statement(loc) => ensure!(
                matches!(&b[loc.block].statements[loc.statement_index].kind,
                S::Assign(a) if a.0==dst),
                "unmatched initialization"
            ),
        }
    }
    for (step, &loc) in p.path.iter().enumerate() {
        for after in [false, true] {
            if after {
                u.seek_after_primary_effect(loc);
                prior.seek_after_primary_effect(loc);
                let mut moved = None;
                if let Some(s) = b[loc.block].statements.get(loc.statement_index) {
                    match &s.kind {
                        S::Assign(a) => {
                            if let Rvalue::Use(Operand::Move(src)) = a.1 {
                                let k = projection(tcx, b, src)?;
                                let slot = p.slot(a.0.local)?;
                                ensure!(
                                    owners[k] == Place::Field(k) && paths[k] != root,
                                    "take of missing field"
                                );
                                owners[k] = Place::Root(slot);
                                moved = Some(src);
                            }
                            let l = a.0.local.index();
                            ensure!(!ever[l], "second installation");
                            here[l] = true;
                            ever[l] = true;
                        }
                        S::StorageDead(l) => {
                            here[l.index()] = false;
                            ever[l.index()] = false;
                            moved = Some(mir::Place::from(*l));
                        }
                        _ => {}
                    }
                } else if let T::Drop { place, .. } = b[loc.block].terminator().kind {
                    here[place.local.index()] = false;
                }
                ensure!(
                    moves.loc_map[loc]
                        .iter()
                        .map(|&m| moves.move_paths[moves.moves[m].path].place)
                        .eq(moved),
                    "move evidence at {loc:?}"
                );
            } else {
                u.seek_before_primary_effect(loc);
                prior.seek_before_primary_effect(loc);
            }
            for (i, path) in moves.move_paths.iter_enumerated() {
                let l = path.place.local.index();
                let present = here[l]
                    && match path.place.projection.as_ref() {
                        [] => true,
                        [ProjectionElem::Field(k, _)] => {
                            owners[k.index()] == Place::Field(k.index())
                        }
                        _ => bail!("path depth"),
                    };
                ensure!(
                    u.get().contains(i) != present,
                    "missing bit for {:?} at {loc:?}",
                    path.place
                );
                for &idx in &moves.init_path_map[i] {
                    ensure!(
                        prior.get().contains(idx) == ever[l],
                        "prior init at {loc:?}"
                    );
                }
            }
            if !after {
                while let Some(&at) = cuts.next_if(|g| p.cuts[g.after] == step) {
                    let mut answers = vec![];
                    for place in std::iter::once(Place::Root(0))
                        .chain((0..fields).map(Place::Field))
                        .chain((1..=at.after).map(Place::Root))
                    {
                        let corresponds = |k| place == Place::Root(0) || place == Place::Field(k);
                        let mut losses = vec![];
                        let mut keepers = vec![];
                        let mut demand = None;
                        let fixed;
                        match place {
                            Place::Root(slot) if slot > 0 => {
                                fixed = true;
                                if let Some(index) = e.receipts[slot - 1].issue {
                                    losses.extend(e.loans[&index].loss.filter(|&s| s <= at.after));
                                }
                            }
                            _ => {
                                fixed = !b.local_decls[Local::from_usize(1)].mutability.is_mut();
                                for k in (0..fields).filter(|&k| corresponds(k)) {
                                    if u.get().contains(paths[k]) {
                                        let Place::Root(taker) = owners[k] else {
                                            bail!("missing loss")
                                        };
                                        losses.push(taker);
                                    }
                                    for &issue in &e.live[&at.after] {
                                        let loan = &e.loans[&issue];
                                        if loan.field != k {
                                            continue;
                                        }
                                        let n = keepers.len();
                                        for &holder in
                                            loan.holders.iter().filter(|&&h| h <= at.after)
                                        {
                                            if let Some(use_) = e.receipts[at.after..]
                                                .iter()
                                                .find(|r| r.from == Place::Root(holder))
                                            {
                                                keepers.push(Keeper {
                                                    issue,
                                                    holder,
                                                    next: use_.into,
                                                });
                                            }
                                        }
                                        ensure!(
                                            n < keepers.len(),
                                            "live issue without a current keeper"
                                        );
                                    }
                                }
                                demand = e.receipts[at.after..]
                                    .iter()
                                    .find(|r| matches!(r.from,Place::Field(k) if corresponds(k)))
                                    .map(|r| r.into);
                            }
                        }
                        let read = losses.is_empty();
                        let assign = !fixed && keepers.is_empty();
                        answers.push(Answer {
                            place,
                            read,
                            assign,
                            mutable: assign && read,
                            take: read && keepers.is_empty() && demand.is_none(),
                            losses,
                            keepers,
                            demand,
                        });
                    }
                    gaps.push(Gap { at, answers });
                }
            }
        }
    }
    ensure!(cuts.next().is_none(), "unmapped gap");
    Ok((owners, gaps))
}
