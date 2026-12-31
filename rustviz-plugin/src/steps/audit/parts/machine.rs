//! Read ordinary uses, pointer definitions and closes from the
//! compiler. Never ask a stored receipt which field reached it.
use super::*;
use crate::steps::parts::Proof;
use anyhow::bail;
use listing::Listing;
use mir::{
    Local, Location, Operand, ProjectionElem as P, Rvalue, StatementKind as S, TerminatorKind as T,
};
use rustc_borrowck::consumers::{BodyWithBorrowckFacts as Facts, Borrows};
use rustc_mir_dataflow::{
    impls::{EverInitializedPlaces, MaybeUninitializedPlaces},
    move_paths::MoveData,
    Analysis,
};

pub(super) fn capacity(
    _tcx: TyCtxt<'_>,
    file: &Listing<'_>,
    facts: &Facts<'_>,
    f: &Function,
) -> Result<Decision> {
    use mir::visit::{PlaceContext, Visitor};
    struct Counts(Vec<usize>);
    impl<'tcx> Visitor<'tcx> for Counts {
        fn visit_local(&mut self, l: Local, _: PlaceContext, _: Location) {
            self.0[l.index()] = self.0[l.index()].saturating_add(1);
        }
    }
    if f.product.title.len() > 512 {
        return Ok(Decision::TooLarge {
            dimension: "type",
            measured: f.product.title.len(),
            limit: 512,
        });
    }
    let mut loads = BTreeMap::<usize, usize>::new();
    loads.insert(f.bindings[0].name.token.first, 1);
    for s in &f.statements {
        *loads.entry(s.row).or_default() += 1;
    }
    let (&line, &transfers) = loads
        .iter()
        .rev()
        .max_by_key(|(_, n)| **n)
        .context("empty load")?;
    if transfers > 16 {
        return Ok(Decision::Crowded {
            line,
            transfers,
            limit: 16,
        });
    }
    let b = &facts.body;
    let mut counts = Counts(vec![0; b.local_decls.len()]);
    let mut len = 0usize;
    for (bb, block) in b.basic_blocks.iter_enumerated() {
        for (statement_index, s) in block.statements.iter().enumerate() {
            counts.visit_statement(
                s,
                Location {
                    block: bb,
                    statement_index,
                },
            );
            len += 1;
        }
        counts.visit_terminator(block.terminator(), b.terminator_loc(bb));
        len += 1;
    }
    let range = file.at(b.span).context("function rows")?;
    let rows = range.last - range.first + 1;
    let grid = (b.local_decls.len() - 1).saturating_mul(rows.max(len));
    let peak = counts.0.into_iter().max().unwrap_or(0);
    let uses = peak.saturating_mul(len.max(peak));
    let raw = facts.input_facts.as_deref().context("input facts")?;
    let paths = raw
        .cfg_edge
        .len()
        .saturating_mul(raw.child_path.len().saturating_add(raw.path_is_var.len()))
        .saturating_add(raw.subset_base.len());
    let loans = facts
        .borrow_set
        .location_map()
        .len()
        .saturating_mul(facts.region_inference_context.constraint_sccs().num_sccs());
    let edits = f.breaks.iter().fold(1usize, |n, cut| {
        n.saturating_add((cut.last + 1 - cut.first).saturating_mul(4))
    });
    let places = f.bindings.len() + f.product.fields.len();
    let parts = edits
        .saturating_mul(places)
        .saturating_mul(len.saturating_add(f.bindings.len() + 1));
    for (dimension, measured, limit) in [
        ("grid", grid, 1_200_000),
        ("uses", uses, 1_200_000),
        ("paths", paths, 400_000_000),
        ("loans", loans, 1_200_000),
        ("parts", parts, 1_200_000),
    ] {
        if measured > limit {
            return Ok(Decision::TooLarge {
                dimension,
                measured,
                limit,
            });
        }
    }
    Ok(Decision::Inside)
}

fn ordinary(b: &mir::Body<'_>) -> Result<Vec<Location>> {
    let mut bb = mir::START_BLOCK;
    let mut seen = BTreeSet::new();
    let mut visits = vec![];
    loop {
        ensure!(seen.insert(bb) && !b[bb].is_cleanup, "ordinary path");
        let end = b.terminator_loc(bb);
        visits.extend((0..=end.statement_index).map(|statement_index| Location {
            statement_index,
            ..end
        }));
        bb = match b[bb].terminator().kind {
            T::Goto { target } | T::Drop { target, .. } => target,
            T::Return => break,
            _ => bail!("unexpected successor"),
        }
    }
    ensure!(
        seen.len() == b.basic_blocks.iter().filter(|x| !x.is_cleanup).count(),
        "unvisited block"
    );
    Ok(visits)
}

fn declarations<'tcx>(
    tcx: TyCtxt<'tcx>,
    file: &Listing<'_>,
    b: &mir::Body<'tcx>,
    f: &Function,
) -> Result<Vec<Local>> {
    let mut vars = vec![];
    ensure!(
        b.arg_count == 1
            && b.local_decls.len() == f.bindings.len() + 1
            && b.var_debug_info.len() == f.bindings.len(),
        "local inventory"
    );
    let env = ty::TypingEnv::fully_monomorphized();
    for binding in &f.bindings {
        let info = b
            .var_debug_info
            .iter()
            .find(|v| file.debug_name(v.source_info.span) == Some(binding.name.token))
            .context("missing debug name")?;
        let mir::VarDebugInfoContents::Place(place) = info.value else {
            bail!("constant binding")
        };
        let l = place.as_local().context("non-root binding")?;
        let decl = &b.local_decls[l];
        ensure!(
            info.name.as_str() == binding.name.symbol
                && binding.mutable == decl.mutability.is_mut()
                && !vars.contains(&l)
                && l != mir::RETURN_PLACE,
            "debug identity"
        );
        let t = tcx.erase_and_anonymize_regions(decl.ty);
        ensure!(
            t.needs_drop(tcx, env) == (binding.ty != Type::Shared)
                && tcx.type_is_copy_modulo_regions(env, t) == (binding.ty == Type::Shared),
            "binding type properties"
        );
        match binding.ty {
            Type::Product(id) => {
                let adt = t.ty_adt_def().context("product type")?;
                ensure!(
                    l.index() == 1 && adt.did().is_local() && adt.did().index.as_u32() == id,
                    "wrong parameter definition"
                );
            }
            Type::String => ensure!(
                t.ty_adt_def().map(|a| a.did()) == tcx.lang_items().string(),
                "String local"
            ),
            Type::Shared => ensure!(
                matches!(*t.kind(),ty::Ref(_,q,mir::Mutability::Not) if q.ty_adt_def().map(|a|a.did())==tcx.lang_items().string()),
                "pointer type"
            ),
        }
        vars.push(l);
    }
    Ok(vars)
}

pub(super) fn verify<'tcx>(
    tcx: TyCtxt<'tcx>,
    file: &Listing<'_>,
    facts: &Facts<'tcx>,
    f: &Function,
    roots: &[usize],
    proof: &Proof,
) -> Result<History> {
    let b = &facts.body;
    let vars = declarations(tcx, file, b, f)?;
    ensure!(
        vars.iter().map(|l| l.index()).eq(roots.iter().copied()),
        "wrong local indices"
    );
    let slot = |l: Local| vars.iter().position(|&v| v == l).context("unnamed operand");
    let path = ordinary(b)?;
    let table = facts.location_table.as_ref().context("location table")?;
    let raw = facts.input_facts.as_deref().context("borrow facts")?;
    let mut receipts: Vec<Receipt> = vec![];
    let mut uses = vec![vec![]; vars.len()];
    let mut written = vec![];
    let mut inspections = BTreeMap::new();
    let mut first = vec![];
    let mut close_order = vec![];
    let mut issues = BTreeMap::new();
    let mut loans = BTreeMap::<usize, Loan>::new();
    let mut mention = None;
    let mut moved = BTreeMap::new();
    for &loc in &path {
        let Some(s) = b[loc.block].statements.get(loc.statement_index) else {
            continue;
        };
        match &s.kind {
            S::PlaceMention(base) => {
                ensure!(
                    base.as_local() == Some(vars[0]) && mention.replace(loc).is_none(),
                    "pattern scrutinee"
                );
            }
            S::StorageLive(l) => {
                ensure!(slot(*l)? == first.len() + 1, "storage sequence");
                first.push(mention.unwrap_or(loc));
            }
            S::StorageDead(l) => close_order.push(slot(*l)?),
            S::FakeRead(x) => {
                let l = x.1.as_local().context("inspection")?;
                let id = slot(l)?;
                ensure!(
                    matches!(x.0, mir::FakeReadCause::ForLet(None))
                        && !f.statements[id - 1].pattern
                        && inspections.insert(loc, id).is_none()
                        && raw.var_used_at.contains(&(l, table.mid_index(loc))),
                    "let inspection"
                );
            }
            S::Assign(a) if a.0.local == mir::RETURN_PLACE => {
                ensure!(
                    matches!(&a.1,Rvalue::Use(Operand::Constant(x)) if x.const_.ty().is_unit()),
                    "implicit result"
                );
                first.push(loc);
            }
            S::Assign(a) => {
                let dest = a.0.as_local().context("whole destination")?;
                let id = slot(dest)?;
                let source = f.statements.get(receipts.len()).context("extra transfer")?;
                ensure!(
                    id == receipts.len() + 1 && source.pattern == mention.take().is_some(),
                    "let order or pattern"
                );
                let (mode, place) = match a.1 {
                    Rvalue::Use(Operand::Move(p)) => (Mode::Move, p),
                    Rvalue::Use(Operand::Copy(p)) => (Mode::Copy, p),
                    Rvalue::Ref(_, mir::BorrowKind::Shared, p) => (Mode::Borrow, p),
                    _ => bail!("assignment"),
                };
                ensure!(
                    mode == source.mode
                        && raw
                            .var_used_at
                            .contains(&(place.local, table.mid_index(loc))),
                    "mode or missing demand"
                );
                let (from, field, issue) = match place.projection.as_ref() {
                    [P::Field(k, t)] => {
                        let ty::Adt(adt, args) = *b.local_decls[vars[0]].ty.kind() else {
                            bail!("parameter")
                        };
                        let member = &adt.non_enum_variant().fields[*k];
                        ensure!(
                            vars[0] == place.local
                                && member.ty(tcx, args) == *t
                                && member.name.as_str() == f.product.fields[k.index()].symbol,
                            "wrong projected place"
                        );
                        let key = k.index();
                        let issue = if mode == Mode::Borrow {
                            let (idx, _, loan) = facts
                                .borrow_set
                                .location_map()
                                .get_full(&loc)
                                .context("issue")?;
                            ensure!(
                                loan.borrowed_place() == place
                                    && loan.assigned_place() == a.0
                                    && loan.kind() == mir::BorrowKind::Shared
                                    && raw
                                        .loan_issued_at
                                        .iter()
                                        .any(|&(r, j, p)| j.as_usize() == idx
                                            && r.as_usize() == loan.region().as_usize()
                                            && p == table.mid_index(loc)),
                                "issue evidence"
                            );
                            issues.insert(idx, id);
                            loans.insert(
                                id,
                                Loan {
                                    field: key,
                                    holders: vec![id],
                                    last: 0,
                                    loss: None,
                                },
                            );
                            Some(id)
                        } else {
                            ensure!(
                                mode == Mode::Move && moved.insert(key, id).is_none(),
                                "String moved twice"
                            );
                            None
                        };
                        (Place::Field(key), key, issue)
                    }
                    [] => {
                        let src = slot(place.local)?;
                        ensure!(mode == Mode::Copy && src > 0 && src < id, "copy source");
                        let issue = receipts[src - 1].issue.context("copy without loan")?;
                        uses[src].push(id);
                        let loan = loans.get_mut(&issue).context("unknown issue")?;
                        loan.holders.push(id);
                        (Place::Root(src), loan.field, Some(issue))
                    }
                    _ => bail!("unrecognized projection"),
                };
                ensure!(from == source.from, "wrong field or holder");
                written.push(loc);
                receipts.push(Receipt {
                    into: id,
                    from,
                    field,
                    mode,
                    issue,
                });
            }
            _ => bail!("unexpected statement"),
        }
    }
    close_order.push(0);
    ensure!(
        close_order.iter().copied().eq((0..vars.len()).rev())
            && first.len() == vars.len()
            && receipts.len() == f.statements.len()
            && issues.len() == facts.borrow_set.location_map().len()
            && inspections.len() == f.statements.iter().filter(|s| !s.pattern).count(),
        "incomplete operation list"
    );

    // Scan solved loan sets at every transition, retaining the exact
    // holder inspected on the last live edge. Invalidation is a
    // separate relation, and includes loans with no remaining uses.
    let mut flow = Borrows::new(tcx, b, &facts.region_inference_context, &facts.borrow_set)
        .iterate_to_fixpoint(tcx, b, None)
        .into_results_cursor(b);
    let mut previous = BTreeSet::new();
    let mut prior = None;
    let mut active = BTreeMap::new();
    for &loc in &path {
        flow.seek_before_primary_effect(loc);
        let current: BTreeSet<_> = flow.get().iter().map(|k| issues[&k.as_usize()]).collect();
        for key in previous.difference(&current) {
            let end = prior
                .and_then(|l| inspections.get(&l))
                .context("end without inspection")?;
            let loan = loans.get_mut(key).context("release")?;
            ensure!(
                loan.holders.last() == Some(end) && loan.last == 0,
                "wrong final holder"
            );
            loan.last = *end;
        }
        active.insert(loc, current);
        flow.seek_after_primary_effect(loc);
        previous = flow.get().iter().map(|k| issues[&k.as_usize()]).collect();
        prior = Some(loc);
    }
    for (&idx, &issue) in &issues {
        let loan = loans.get_mut(&issue).context("lost loan")?;
        ensure!(loan.last > 0, "no end");
        let conflict = written.iter().enumerate().skip(issue).find(|&(_, loc)| {
            raw.loan_invalidated_at
                .iter()
                .any(|&(point, k)| k.as_usize() == idx && point == table.start_index(*loc))
        });
        loan.loss = conflict.map(|(i, _)| i + 1);
        ensure!(
            loan.loss == moved.get(&loan.field).copied(),
            "wrong first loss"
        );
    }
    let coords = |l: Location| [l.block.index(), l.statement_index];
    ensure!(proof.issues.len() == issues.len(), "number of issues");
    for (&s, key) in loans.keys().zip(&proof.issues) {
        let loc = written[s - 1];
        let (idx, _, data) = facts
            .borrow_set
            .location_map()
            .get_full(&loc)
            .context("actual issue")?;
        let (&end, _) = inspections
            .iter()
            .find(|(_, held)| **held == loans[&s].last)
            .context("final inspection")?;
        ensure!(
            key.slot == s
                && key.index == idx
                && key.region == data.region().as_usize()
                && key.reserve == coords(data.reserve_location())
                && key.end == coords(end),
            "issue or end location"
        );
    }
    let owners: Vec<_> = (0..f.product.fields.len())
        .map(|k| moved.get(&k).copied().map_or(Place::Field(k), Place::Root))
        .collect();

    let data = MoveData::gather_moves(b, tcx, |_| true);
    let mut uninit = MaybeUninitializedPlaces::new(tcx, b, &data)
        .iterate_to_fixpoint(tcx, b, None)
        .into_results_cursor(b);
    let mut ever = EverInitializedPlaces::new(b, &data)
        .iterate_to_fixpoint(tcx, b, None)
        .into_results_cursor(b);
    let root = data.rev_lookup.find_local(vars[0]).context("input path")?;
    let mut gaps = vec![];
    for &cut in &f.breaks {
        let loc = first[cut.after];
        uninit.seek_before_primary_effect(loc);
        ever.seek_before_primary_effect(loc);
        ensure!(
            !uninit.get().contains(root)
                && data.init_path_map[root]
                    .iter()
                    .any(|&i| ever.get().contains(i)),
            "parent missing"
        );
        let mut absent = BTreeSet::new();
        for (index, mp) in data.move_paths[root].children(&data.move_paths) {
            let [P::Field(k, _)] = mp.place.projection.as_ref() else {
                bail!("unrecognized child")
            };
            if uninit.get().contains(index) {
                absent.insert(k.index());
            }
        }
        for (&k, &s) in &moved {
            ensure!(absent.contains(&k)==(s<=cut.after) && data.loc_map[written[s-1]].iter().any(|&mv|{
                matches!(data.move_paths[data.moves[mv].path].place.projection.as_ref(),[P::Field(i,_)] if i.index()==k)
            }),"loss witness");
        }
        gaps.push(
            questions::Cut {
                at: cut,
                receipts: &receipts,
                loans: &loans,
                uses: &uses,
                active: &active[&loc],
                absent: &absent,
                mutable: b.local_decls[vars[0]].mutability.is_mut(),
                fields: owners.len(),
            }
            .check()?,
        );
    }
    let closes = destruction(tcx, b, &vars, &owners, close_order, proof)?;
    Ok(History {
        receipts,
        loans,
        owners,
        gaps,
        closes,
    })
}

// Plain lowering, without the replay's tags or its expansion lists.
// Interpret an intact Drop using the field table of the dropped type.
fn destruction<'tcx>(
    tcx: TyCtxt<'tcx>,
    original: &mir::Body<'tcx>,
    vars: &[Local],
    owners: &[Place],
    order: Vec<Slot>,
    proof: &Proof,
) -> Result<Vec<Close>> {
    let mut scheduled = BTreeMap::new();
    for loc in ordinary(original)? {
        if loc == original.terminator_loc(loc.block) {
            if let T::Drop { place, .. } = original[loc.block].terminator().kind {
                let l = place.as_local().context("scheduled root")?;
                ensure!(
                    scheduled.insert(l, loc.block.index()).is_none(),
                    "repeated candidate"
                );
            }
        }
    }
    let mut reported = proof.drops.iter();
    let mut runtime = original.clone();
    rustc_mir_transform::run_analysis_to_runtime_passes(tcx, &mut runtime);
    let mut actual = vec![];
    for loc in ordinary(&runtime)? {
        if loc != runtime.terminator_loc(loc.block) {
            continue;
        }
        if let T::Drop { place, .. } = runtime[loc.block].terminator().kind {
            let slot = vars
                .iter()
                .position(|&l| l == place.local)
                .context("unknown physical drop")?;
            let printed = reported.next().context("missing physical drop")?;
            ensure!(
                scheduled.get(&place.local) == Some(&printed.candidate),
                "wrong candidate for drop"
            );
            let mut fields = vec![];
            let root = match (slot, place.projection.as_ref()) {
                (0, []) => {
                    let ty::Adt(def, args) = *runtime.local_decls[place.local].ty.kind() else {
                        bail!("whole glue")
                    };
                    for (k, f) in def.non_enum_variant().fields.iter_enumerated() {
                        let env = ty::TypingEnv::fully_monomorphized();
                        if f.ty(tcx, args).needs_drop(tcx, env) {
                            actual.push(Place::Field(k.index()));
                            fields.push(k.index());
                        }
                    }
                    Place::Root(0)
                }
                (0, [P::Field(k, _)]) => {
                    fields.push(k.index());
                    actual.push(Place::Field(k.index()));
                    Place::Field(k.index())
                }
                (_, []) => {
                    let here = Place::Root(slot);
                    fields.push(
                        owners
                            .iter()
                            .position(|p| *p == here)
                            .context("local origin")?,
                    );
                    actual.push(here);
                    here
                }
                _ => bail!("unexpected projected drop"),
            };
            ensure!(
                printed.place == root && printed.fields == fields,
                "wrong physical expansion"
            );
        }
    }
    ensure!(reported.next().is_none(), "invented destruction");
    let mut closes = vec![];
    let mut remaining = actual.into_iter();
    for slot in order {
        let mut drops = vec![];
        for (field, &place) in owners.iter().enumerate() {
            if place == Place::Root(slot) || (slot == 0 && place == Place::Field(field)) {
                ensure!(
                    remaining.next() == Some(place),
                    "missing, reordered or wrong physical drop"
                );
                drops.push(Destruction { place, field });
            }
        }
        closes.push(Close { slot, drops });
    }
    ensure!(remaining.next().is_none(), "extra destruction");
    Ok(closes)
}
