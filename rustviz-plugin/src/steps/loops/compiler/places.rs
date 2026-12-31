//! Solve G, including false unwinds and cleanup, from the instruction
//! operands. Compare each phase with the pin's own dataflow cursors.
use super::*;
use rustc_mir_dataflow::{
    impls::{EverInitializedPlaces, MaybeUninitializedPlaces},
    move_paths::{InitIndex, InitKind, InitLocation, MoveData},
    Analysis,
};

#[derive(Clone, Default, Debug, PartialEq, Eq)]
struct Bits {
    missing: BTreeSet<Local>,
    prior: BTreeSet<usize>,
}

impl Bits {
    fn join(&mut self, other: &Self) {
        self.missing.extend(&other.missing);
        self.prior.extend(&other.prior);
    }
}

#[derive(Default)]
struct Change {
    moved: Option<Local>,
    store: Option<(Local, InitIndex)>,
    returned: Option<(Local, InitIndex)>,
    dead: Option<Local>,
    drop: Option<Local>,
}

fn effect(b: &Body<'_>, data: &MoveData<'_>, loc: Location) -> Result<Change> {
    let mut c = Change::default();
    let mut write = None;
    let mut call = false;
    let block = &b[loc.block];
    if let Some(stmt) = block.statements.get(loc.statement_index) {
        match &stmt.kind {
            S::Assign(a) => {
                write = a.0.as_local();
                if let Rvalue::Use(Operand::Move(p)) = a.1 {
                    c.moved = p.as_local();
                }
            }
            S::StorageDead(l) => {
                c.dead = Some(*l);
                c.moved = Some(*l);
            }
            S::StorageLive(_) => (),
            _ => bail!("unaccounted statement"),
        }
    } else {
        match &block.terminator().kind {
            T::Call {
                args, destination, ..
            } => {
                call = true;
                write = destination.as_local();
                if let [arg] = &**args {
                    let Operand::Move(p) = arg.node else {
                        bail!("non-move")
                    };
                    c.moved = p.as_local();
                }
            }
            T::SwitchInt {
                discr: Operand::Move(p),
                ..
            } => c.moved = p.as_local(),
            T::Drop { place, .. } => c.drop = place.as_local(),
            _ => (),
        }
    }
    let moves = &data.loc_map[loc];
    ensure!(
        moves.len() == usize::from(c.moved.is_some()),
        "move count at {loc:?}"
    );
    if let Some(l) = c.moved {
        let m = &data.moves[moves[0]];
        ensure!(
            m.source == loc && data.rev_lookup.find_local(l) == Some(m.path),
            "move path at {loc:?}"
        );
    }
    let writes = &data.init_loc_map[loc];
    ensure!(
        writes.len() == usize::from(write.is_some()),
        "write count at {loc:?}"
    );
    if let Some(l) = write {
        let i = writes[0];
        let init = &data.inits[i];
        ensure!(
            init.location == InitLocation::Statement(loc)
                && data.rev_lookup.find_local(l) == Some(init.path)
                && init.kind
                    == if call {
                        InitKind::NonPanicPathOnly
                    } else {
                        InitKind::Deep
                    },
            "init path at {loc:?}"
        );
        if call {
            c.returned = Some((l, i));
        } else {
            c.store = Some((l, i));
        }
    }
    Ok(c)
}

pub(super) fn verify<'tcx>(
    tcx: TyCtxt<'tcx>,
    b: &Body<'tcx>,
    program: &Program,
    ports: &[Port],
) -> Result<usize> {
    let data = MoveData::gather_moves(b, tcx, |_| true);
    let mut roots = BTreeMap::new();
    let mut entry = Bits::default();
    for l in b.local_decls.indices() {
        let path = data.rev_lookup.find_local(l).context("no root")?;
        ensure!(
            data.move_paths[path].first_child.is_none(),
            "unexpected component"
        );
        roots.insert(l, path);
        if !b.args_iter().any(|a| a == l) {
            entry.missing.insert(l);
        }
    }
    for (i, init) in data.inits.iter_enumerated() {
        if let InitLocation::Argument(l) = init.location {
            ensure!(
                b.args_iter().any(|a| a == l) && roots[&l] == init.path,
                "wrong argument"
            );
            entry.prior.insert(i.index());
        }
    }
    ensure!(entry.prior.len() == b.arg_count, "argument initializations");
    let mut changes = BTreeMap::new();
    for (bb, block) in b.basic_blocks.iter_enumerated() {
        for i in 0..=block.statements.len() {
            let loc = Location {
                block: bb,
                statement_index: i,
            };
            changes.insert(loc, effect(b, &data, loc)?);
        }
    }
    let mut before = BTreeMap::<Location, Bits>::new();
    let mut after = BTreeMap::new();
    let mut edges = BTreeMap::new();
    let mut pending = VecDeque::from([(Location::START, entry)]);
    while let Some((loc, mut bits)) = pending.pop_front() {
        if let Some(old) = before.get(&loc) {
            bits.join(old);
            if *old == bits {
                continue;
            }
        }
        before.insert(loc, bits.clone());
        let c = &changes[&loc];
        bits.missing.extend(c.moved);
        bits.missing.extend(c.drop);
        if let Some(l) = c.dead {
            for k in &data.init_path_map[roots[&l]] {
                bits.prior.remove(&k.index());
            }
        }
        if let Some((l, k)) = c.store {
            bits.missing.remove(&l);
            bits.prior.insert(k.index());
        }
        after.insert(loc, bits.clone());
        if loc != b.terminator_loc(loc.block) {
            pending.push_back((loc.successor_within_block(), bits));
            continue;
        }
        let term = b[loc.block].terminator();
        for target in term.successors() {
            let mut out = bits.clone();
            if let Some((l, k)) = c.returned {
                if matches!(term.kind,T::Call {target:Some(n),..} if n == target) {
                    out.missing.remove(&l);
                    out.prior.insert(k.index());
                }
            }
            edges.insert((loc.block, target), out.clone());
            pending.push_back((
                Location {
                    block: target,
                    statement_index: 0,
                },
                out,
            ));
        }
    }
    ensure!(before.len() == changes.len(), "unreached G location");
    let mut uninit = MaybeUninitializedPlaces::new(tcx, b, &data)
        .iterate_to_fixpoint(tcx, b, None)
        .into_results_cursor(b);
    let mut ever = EverInitializedPlaces::new(b, &data)
        .iterate_to_fixpoint(tcx, b, None)
        .into_results_cursor(b);
    for (loc, first) in &before {
        let mut phases = vec![(None, first), (None, &after[loc])];
        if *loc == b.terminator_loc(loc.block) {
            for to in b[loc.block].terminator().successors() {
                phases.push((Some(to), &edges[&(loc.block, to)]));
            }
        }
        for (i, (edge, want)) in phases.into_iter().enumerate() {
            if i == 0 {
                uninit.seek_before_primary_effect(*loc);
                ever.seek_before_primary_effect(*loc);
            } else {
                uninit.seek_after_primary_effect(*loc);
                ever.seek_after_primary_effect(*loc);
                if let T::Call {
                    target: Some(t),
                    destination,
                    ..
                } = b[loc.block].terminator().kind
                {
                    if edge == Some(t) {
                        let place = || mir::CallReturnPlaces::Call(destination);
                        uninit.apply_custom_effect(|a, state| {
                            a.apply_call_return_effect(state, loc.block, place())
                        });
                        ever.apply_custom_effect(|a, state| {
                            a.apply_call_return_effect(state, loc.block, place())
                        });
                    }
                }
            }
            ensure!(
                roots
                    .iter()
                    .all(|(l, &path)| uninit.get().contains(path) == want.missing.contains(l))
                    && data
                        .inits
                        .indices()
                        .all(|k| ever.get().contains(k) == want.prior.contains(&k.index())),
                "initialization at {loc:?}, phase {i}"
            );
        }
    }
    // Projection from the finer ordinary rows must give exactly the
    // two named-root analyses at each cut. Cleanup cannot reach one.
    let s = Local::from_usize(2);
    let c = Local::from_usize(1);
    for (loc, p) in &program.schedule.cuts {
        let visits: Vec<_> = ports
            .iter()
            .filter(|v| v.here.at == *p)
            .map(|v| &v.here)
            .collect();
        let bits = &before[loc];
        ensure!(
            !visits.is_empty()
                && !bits.missing.contains(&c)
                && bits.missing.contains(&s)
                    == visits.iter().any(|v| matches!(v.value, Holding::Lost(_))),
            "occupancy at {p:?}"
        );
        let mut writes = BTreeSet::new();
        for &k in &data.init_path_map[roots[&s]] {
            if !bits.prior.contains(&k.index()) {
                continue;
            }
            writes.insert(match data.inits[k].location {
                InitLocation::Argument(_) => program.names[1].token.start,
                InitLocation::Statement(site) => {
                    let &i = program
                        .schedule
                        .stores
                        .get(&site)
                        .context("cleanup reaches ordinary gap")?;
                    program.syntax.actions[i].variable.start
                }
            });
        }
        ensure!(
            writes
                == visits
                    .iter()
                    .flat_map(|v| v.installed.iter().copied())
                    .collect(),
            "prior installations at {p:?}"
        );
    }
    Ok(before.len())
}
