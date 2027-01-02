//! Account for every installation and take on each ordinary walk.
//! At an instruction, rustc sees the union over arriving prefixes.
//! On a successful incoming edge it sees just that edge's prefixes.
//! Keep all initialization indices until StorageDead, even across moves.
use super::{control::Cut, lowered, Body, Check, Error, History, Local, Machine, TyCtxt};
use crate::steps::history::{Action::*, Cause, Id, Mode};
use rustc_middle::mir::StatementKind;
use rustc_mir_dataflow::{
    impls::{
        EverInitializedPlaces, EverInitializedPlacesDomain as Prior, MaybeUninitializedPlaces,
    },
    move_paths::{InitLocation, MoveData, MovePathIndex},
    Analysis,
};
use std::collections::{BTreeMap, BTreeSet};

struct Point {
    // Number of completed operations on the first visit, for diagnostics.
    step: usize,
    ways: u64,
    missing: Vec<bool>,
    prior: Prior,
    // At least one paid suffix gets here from the header
    // without ending this binding's storage.
    survives: Vec<bool>,
}

pub(super) struct Census<'tcx> {
    data: MoveData<'tcx>,
    roots: Vec<MovePathIndex>,
    points: BTreeMap<Cut, Point>,
    header: Option<Prior>,
    next: u32,
}

struct Arrivals {
    ways: u64,
    bits: Vec<(bool, bool)>,
}
pub(super) struct Verified(BTreeMap<Cut, Arrivals>);

impl Verified {
    // Even when two prefixes have identical initialization bits,
    // neither can stand in for the other at a shared instruction.
    pub(super) fn ways(&self, cut: Cut) -> Check<u64> {
        self.0.get(&cut).map(|p| p.ways).ok_or(Error::Order)
    }

    pub(super) fn bits(&self, cut: Cut, slot: usize) -> Check<(bool, bool)> {
        self.0
            .get(&cut)
            .and_then(|a| a.bits.get(slot))
            .copied()
            .ok_or(Error::Order)
    }
}

impl<'tcx> Census<'tcx> {
    pub(super) fn new(
        tcx: TyCtxt<'tcx>,
        body: &Body<'tcx>,
        program: &lowered::Program,
    ) -> Check<Self> {
        let data = MoveData::gather_moves(body, tcx, |_| true);
        let mut roots = Vec::new();
        for var in &program.roots {
            let path = data
                .rev_lookup
                .find_local(Local::from_usize(var.local))
                .ok_or(Error::Binding)?;
            if data.move_paths[path].first_child.is_some() {
                return Err(Error::Binding);
            }
            roots.push(path);
        }
        Ok(Self {
            data,
            roots,
            points: BTreeMap::new(),
            header: None,
            next: 0,
        })
    }

    pub(super) fn visit(&mut self, m: &Machine<'_, 'tcx>, h: &History) -> Check<()> {
        self.visit_from(m, h, 0)
    }

    pub(super) fn visit_from(
        &mut self,
        m: &Machine<'_, 'tcx>,
        h: &History,
        first: usize,
    ) -> Check<()> {
        let Self {
            data,
            roots,
            points,
            header,
            next,
        } = self;
        let way = 1u64.checked_shl(*next).ok_or(Error::Choices)?;
        *next += 1;
        let b = m.body;
        let mut full: Vec<Option<Id>> = vec![None; roots.len()];
        let mut prior = Prior::new_empty(data.inits.len());
        let mut survives = if h.piece.as_ref().is_some_and(|p| p.from.is_some()) {
            vec![true; roots.len()]
        } else {
            vec![]
        };

        // Index by the successor cut. A destination of a call gets
        // its initialization on the successful edge. An unwind store
        // belongs to neither this path nor its installation inventory.
        let mut installs = BTreeMap::new();
        let mut takes = BTreeSet::new();
        let mut after = BTreeMap::new();
        for (i, &p) in m.path.iter().enumerate() {
            after.entry(p).or_insert_with(Vec::new).push(i + 1);
        }
        if m.outline.vars.len() != roots.len() {
            return Err(Error::Binding);
        }
        for (slot, var) in m.outline.vars.iter().enumerate() {
            let path = roots[slot];
            if data.rev_lookup.find_local(var.local) != Some(path) {
                return Err(Error::Binding);
            }
            for &index in &data.init_path_map[path] {
                let occurrences: &[usize] = match data.inits[index].location {
                    InitLocation::Argument(l) if l == var.local => &[0],
                    InitLocation::Argument(_) => return Err(Error::Binding),
                    InitLocation::Statement(loc) => after.get(&loc).map_or(&[], Vec::as_slice),
                };
                for &point in occurrences {
                    if installs.insert((point, slot), index).is_some() {
                        return Err(Error::Order);
                    }
                }
            }
            for &index in &data.path_map[path] {
                for &point in after.get(&data.moves[index].source).into_iter().flatten() {
                    if !takes.insert((point, slot)) {
                        return Err(Error::Order);
                    }
                }
            }
        }
        if m.points.len() != h.events.len() || !m.points.is_sorted() {
            return Err(Error::Order);
        }
        // Count the incoming header edge on each visit that
        // traverses it. Only one prefix per distinct arrival will be
        // chosen later. The last control instruction may still copy
        // the discriminant, paid at this terminal cut.
        let returning = if h.piece.as_ref().is_some_and(|p| p.to.is_some()) {
            Some(
                m.program
                    .iteration
                    .as_ref()
                    .ok_or(Error::Order)?
                    .header()
                    .start_location(),
            )
        } else {
            None
        };
        let mut events = h.events.iter().enumerate().peekable();
        for (step, loc) in m.path.iter().copied().chain(returning).enumerate() {
            let bad = |slot| Error::Initialization { step, slot };
            if let Some(&prev) = step.checked_sub(1).map(|i| &m.path[i]) {
                if let Some(s) = b[prev.block].statements.get(prev.statement_index) {
                    if let StatementKind::StorageDead(local) = s.kind {
                        if let Some(slot) = m.outline.named(local) {
                            if !takes.remove(&(step, slot)) {
                                return Err(bad(slot));
                            }
                            full[slot] = None;
                            if step > first && !survives.is_empty() {
                                survives[slot] = false;
                            }
                            for &k in &data.init_path_map[roots[slot]] {
                                prior.remove(k);
                            }
                        }
                    }
                }
            }
            while let Some((id, e)) = events.next_if(|&(id, _)| m.points[id] == step) {
                match e.action {
                    Enter { slot }
                    | Write {
                        target: super::Place { slot, .. },
                        ..
                    } => {
                        full[slot] = Some(id);
                        if !prior.insert(installs.remove(&(step, slot)).ok_or_else(|| bad(slot))?)
                            && h.piece.is_none()
                        {
                            return Err(bad(slot));
                        }
                    }
                    Borrow {
                        source,
                        receipt,
                        access,
                    } if source.slot >= roots.len() => {
                        // This root has no binding. The call must be
                        // its one installation. Even an otherwise
                        // unobserved move would separate its address
                        // from the value dropped after the call.
                        let failed = || bad(source.slot);
                        let start = m.points.get(receipt).copied().ok_or_else(failed)?;
                        if !access.direct_shared() || start == 0 || start >= step {
                            return Err(failed());
                        }
                        let made = m.path[start - 1];
                        let super::T::Call { destination, .. } = &b[made.block].terminator().kind
                        else {
                            return Err(failed());
                        };
                        let local = destination.as_local().ok_or_else(failed)?;
                        let path = data.rev_lookup.find_local(local).ok_or_else(failed)?;
                        let mut installed = data.init_path_map[path]
                            .iter()
                            .map(|&k| data.inits[k].location);
                        if m.outline.named(local).is_some()
                            || !matches!(installed.next(), Some(InitLocation::Statement(at)) if at == made)
                            || installed.next().is_some()
                            || data.path_map[path].iter().any(|&k| {
                                let loc = data.moves[k].source;
                                !matches!(b[loc.block].statements.get(loc.statement_index),
                                    Some(s) if matches!(s.kind, StatementKind::StorageDead(l) if l==local))
                            })
                        {
                            return Err(failed());
                        }
                    }
                    Read {
                        source,
                        receipt,
                        mode: Mode::Move,
                    } => {
                        if full[source.slot].take() != Some(receipt)
                            || !takes.remove(&(step, source.slot))
                        {
                            return Err(bad(source.slot));
                        }
                    }
                    Drop {
                        value,
                        cause: Cause::Exit(slot) | Cause::Replace(slot),
                    } => {
                        if full[slot].take() != Some(value) {
                            return Err(bad(slot));
                        }
                    }
                    Read {
                        source, receipt, ..
                    }
                    | Borrow {
                        source, receipt, ..
                    }
                    | Load {
                        source, receipt, ..
                    }
                    | Store {
                        target: source,
                        receipt,
                        ..
                    }
                    | DropThrough {
                        target: source,
                        receipt,
                    } => {
                        if full[source.slot] != Some(receipt) {
                            return Err(bad(source.slot));
                        }
                    }
                    Mention {
                        source, receipt, ..
                    } if full[source.slot] != receipt => return Err(bad(source.slot)),
                    Inspect { slot, receipt } if full[slot] != Some(receipt) => {
                        return Err(bad(slot))
                    }
                    Empty { slot }
                        if data.init_path_map[roots[slot]]
                            .iter()
                            .any(|&k| prior.contains(k)) =>
                    {
                        return Err(bad(slot))
                    }
                    _ => {}
                }
            }
            // A witness prefix reconstructs the incoming bits. Its
            // own occurrences already belong to other leaves.
            if step < first {
                continue;
            }
            // Every generation reaching the loop head is made on
            // the prelude or some returning edge. Carrying a bit
            // through another turn cannot generate a new one.
            if step == m.path.len() && returning.is_some() {
                header
                    .get_or_insert_with(|| Prior::new_empty(data.inits.len()))
                    .union(&prior);
            }
            // The same successor state contributes to an incoming edge
            // and to the possibly shared instruction just beyond it.
            let mut add = |cut| {
                let p = points.entry(cut).or_insert_with(|| Point {
                    step,
                    ways: 0,
                    missing: vec![false; roots.len()],
                    prior: Prior::new_empty(data.inits.len()),
                    survives: vec![],
                });
                p.ways |= way;
                for (missing, value) in p.missing.iter_mut().zip(&full) {
                    *missing |= value.is_none();
                }
                p.prior.union(&prior);
                if p.survives.is_empty() {
                    p.survives.clone_from(&survives);
                } else {
                    for (to, &from) in p.survives.iter_mut().zip(&survives) {
                        *to |= from;
                    }
                }
            };
            if loc.statement_index == 0 && step > first {
                add(Cut::incoming(m, step, loc)?);
            }
            if step < m.path.len() {
                add(Cut::before(loc));
            }
        }
        // There is no successor point of Return in the place
        // analysis. All and only the terminal parameter retirements
        // must remain. These neither take nor install a value.
        for slot in (0..b.arg_count).rev() {
            let var = &m.outline.vars[slot];
            if !b.return_ty().is_ref()
                && h.piece.as_ref().is_none_or(|p| p.to.is_none())
                && var.mutable
                && var.kind.is_mutable_reference()
            {
                let (id, e) = events.next().ok_or(Error::Ownership)?;
                if !matches!(e.action, Retire { slot: s } if s == slot)
                    || m.points[id] != m.path.len()
                {
                    return Err(Error::Ownership);
                }
            }
        }
        if !takes.is_empty() || !installs.is_empty() || events.next().is_some() {
            return Err(Error::Ownership);
        }
        Ok(())
    }

    /// Compare *each* init bit, including superseded assignments.
    /// Only after equality can the edit question use "any prior init".
    pub(super) fn verify(self, tcx: TyCtxt<'tcx>, body: &Body<'tcx>) -> Check<Verified> {
        let Self {
            data,
            roots,
            points,
            header,
            ..
        } = self;
        let mut uninit = MaybeUninitializedPlaces::new(tcx, body, &data)
            .iterate_to_fixpoint(tcx, body, None)
            .into_results_cursor(body);
        let mut ever = EverInitializedPlaces::new(body, &data)
            .iterate_to_fixpoint(tcx, body, None)
            .into_results_cursor(body);
        let mut verified = BTreeMap::new();
        for (cut, p) in points {
            cut.seek(body, &mut uninit)?;
            cut.seek(body, &mut ever)?;
            let mut bits = Vec::with_capacity(roots.len());
            for (slot, &root) in roots.iter().enumerate() {
                let missing = uninit.get().contains(root);
                // Add any incoming bit that could have travelled
                // along a represented suffix without a StorageDead.
                let incoming = header
                    .as_ref()
                    .filter(|_| p.survives.get(slot) == Some(&true));
                if missing != p.missing[slot]
                    || data.init_path_map[root].iter().any(|&k| {
                        (p.prior.contains(k) || incoming.is_some_and(|h| h.contains(k)))
                            != ever.get().contains(k)
                    })
                {
                    return Err(Error::Initialization { step: p.step, slot });
                }
                let seen = data.init_path_map[root]
                    .iter()
                    .any(|&k| ever.get().contains(k));
                bits.push((missing, seen));
            }
            verified.insert(cut, Arrivals { bits, ways: p.ways });
        }
        Ok(Verified(verified))
    }
}

#[test]
fn a_borrow_cannot_reinitialize_the_receipt() {
    use super::super::{compiler_test::with_compiler, lowered};
    use crate::steps::written::Place;
    with_compiler("16/change", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "greeting")
            .unwrap();
        let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
        let mut h = m.trace().unwrap();
        let check = |h: &History| {
            let mut census = Census::new(tcx, m.body, &chain)?;
            census.visit(&m, h)?;
            census.verify(tcx, m.body)
        };
        check(&h).unwrap();
        let Borrow {
            source: Place { slot, token },
            ..
        } = h.events[2].action
        else {
            panic!()
        };
        h.events[2].action = Write {
            target: Place { slot, token },
            rhs: token,
            input: super::Input::Constant,
        };
        assert!(matches!(
            check(&h),
            Err(Error::Initialization { slot: 0, .. })
        ));
    })
}

#[test]
fn a_shared_instruction_needs_each_installation_and_each_edge_keeps_its_own_state() {
    use super::{runtime::Runtime, BasicBlock, T};
    use crate::steps::compiler_test::with_compiler;
    with_compiler("22/messages", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "start")
            .unwrap();
        let program = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
        let b = &facts.body;
        let elaboration = Runtime::new(tcx, b).unwrap();
        assert_eq!(program.normal.len(), 6);
        let slot = program.roots.iter().position(|v| v.name == "s").unwrap();
        for edit in ["neither", "missing installation", "edge only"] {
            let mut census = Census::new(tcx, b, &program).unwrap();
            for path in program.normal.iter() {
                Machine::for_path(tcx, &file, def, &program, &path.via, &elaboration)
                    .unwrap()
                    .visit(&path.value, &mut census)
                    .unwrap();
            }
            let at = census
                .points
                .iter()
                .find_map(|(&cut, p)| {
                    // Three ways to fill s and then a possible replacement.
                    // One of the original installations alone would still
                    // suffice to prove that s has been filled.
                    if !matches!(cut, Cut::Before { .. }) || p.missing[slot] {
                        return None;
                    }
                    let installed = census.data.init_path_map[census.roots[slot]]
                        .iter()
                        .filter(|&&k| p.prior.contains(k))
                        .collect::<Vec<_>>();
                    (installed.len() == 4).then(|| (cut, *installed[0]))
                })
                .unwrap();
            match edit {
                "neither" => {
                    assert_eq!(
                        census.verify(tcx, b).unwrap().bits(at.0, slot).unwrap(),
                        (false, true)
                    );
                    continue;
                }
                "missing installation" => {
                    assert!(census.points.get_mut(&at.0).unwrap().prior.remove(at.1))
                }
                _ => {
                    let point = census
                        .points
                        .iter_mut()
                        .find_map(|(cut, p)| match *cut {
                            Cut::Edge { from, .. }
                                if matches!(
                                    b[BasicBlock::from_usize(from)].terminator().kind,
                                    T::Call { .. }
                                ) =>
                            {
                                Some(p)
                            }
                            _ => None,
                        })
                        .unwrap();
                    point.missing[slot] = !point.missing[slot];
                }
            }
            assert!(
                matches!(census.verify(tcx,b), Err(Error::Initialization {slot:s,..}) if s==slot),
                "{edit}"
            );
        }
    });
}

#[test]
fn earlier_assignments_still_count_but_a_closed_local_does_not() {
    use crate::steps::{compiler_test::with_compiler, read, values};
    with_compiler("122/new_assignments", |tcx, mut file| {
        let records = read(tcx, &mut file);
        for r in records.iter().skip(3) {
            let f = r.written.as_ref().ok().unwrap();
            let program = r.lowered.as_ref().ok().unwrap();
            let count = match r.name.as_str() {
                "choose_a_book" => 35,
                "keep_the_last_book" => 7,
                "check_the_next_ticket" => 31,
                _ => panic!("{}", r.name),
            };
            let expected = values::evaluate(f).unwrap();
            assert_eq!(expected.len(), count, "{}", r.name);
            let proofs = super::check(tcx, &file, r.def, f, &expected, program).unwrap();
            assert_eq!(proofs.len(), count);
            if r.name != "keep_the_last_book" {
                continue;
            }
            let b =
                &rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, r.def).body;
            for name in ["book", "cover"] {
                let (_, mut census) = super::visits::enumerate(
                    tcx,
                    &file,
                    r.def,
                    f,
                    program,
                    program.iteration.as_ref().unwrap(),
                )
                .unwrap();
                let slot = program.roots.iter().position(|v| v.name == name).unwrap();
                let inits = &census.data.init_path_map[census.roots[slot]];
                let header = census.header.as_mut().unwrap();
                if name == "book" {
                    // On an unwind the cleanup block also installs
                    // the replacement. Only ordinary edges reach us.
                    assert_eq!(inits.iter().filter(|&&k| header.contains(k)).count(), 4);
                    for &k in inits {
                        let cleanup = matches!(census.data.inits[k].location,
                            InitLocation::Statement(loc) if b[loc.block].is_cleanup);
                        assert_ne!(cleanup, header.contains(k));
                    }
                    // One arm supplies the representative returning
                    // path. The other leaves a bit but no receipt.
                    let lost = inits
                        .iter()
                        .find(|&&k| {
                            header.contains(k)
                                && census.points.values().any(|p| {
                                    p.survives.get(slot) == Some(&true)
                                        && !p.prior.contains(k)
                                        && inits.iter().filter(|&&i| p.prior.contains(i)).count()
                                            == 3
                                })
                        })
                        .unwrap();
                    assert!(header.remove(*lost));
                } else {
                    assert_eq!(inits.len(), 1);
                    assert!(header.insert(inits[0]));
                }
                assert!(
                    matches!(census.verify(tcx, b), Err(Error::Initialization { slot:s, .. }) if slot == s),
                    "{name}"
                );
            }
        }
    });
}
