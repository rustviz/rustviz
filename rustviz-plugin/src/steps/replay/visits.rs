//! Read a tree at a time. MIR chooses the leaves and the destinations.
//! Only compare with the source once the graph and all answers are closed.
use super::*;
use crate::steps::loops::compiler::Program as Cycle;
use crate::steps::paths::{Path, MAX_WAYS};

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Arrival {
    entry: usize,
    back: bool,
    // The occupying definition or unhealed take, plus every
    // installation during the current storage lifetime.
    locals: Vec<LocalState>,
}

#[derive(Default, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct LocalState {
    last: Option<(bool, mir::Location)>,
    initialized: BTreeSet<mir::Location>,
}

fn arrival(m: &Machine<'_, '_>, entry: usize, back: bool) -> Check<Arrival> {
    let mut locals = vec![LocalState::default(); m.named.len()];
    for (i, e) in m.events.iter().enumerate() {
        let (slot, full) = match e.action {
            Enter { slot } => (slot, true),
            Write { target, .. } => (target.slot, true),
            Empty { slot } => {
                locals[slot] = LocalState::default();
                continue;
            }
            Read {
                source,
                mode: Mode::Move,
                ..
            } => (source.slot, false),
            _ => continue,
        };
        let loc = match m.points[i] {
            0 => mir::Location::START,
            n => m.path[n - 1],
        };
        locals[slot].last = Some((full, loc));
        if full {
            locals[slot].initialized.insert(loc);
        }
    }
    Ok(Arrival {
        entry,
        back,
        locals,
    })
}

struct Reader<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    file: &'a File,
    def: LocalDefId,
    program: &'a lowered::Program,
    cycle: &'a Cycle,
    f: &'a Function,
    runtime: runtime::Runtime<'tcx>,
    census: places::Census<'tcx>,
}

impl<'a, 'tcx: 'a> Reader<'a, 'tcx> {
    // A witness selects earlier leaves, never event dates or suppliers.
    fn leaf(
        &mut self,
        witness: &[&Path<Vec<usize>>],
        path: &Path<Vec<usize>>,
        dest: Option<usize>,
    ) -> Check<(Proof, Option<Arrival>)> {
        let Self {
            tcx,
            file,
            def,
            program,
            cycle,
            f,
            runtime,
            census,
        } = self;
        let mut m = Machine::for_path(*tcx, file, *def, program, &[], runtime)?.bindings(f)?;
        m.begin();
        let mut choices = Vec::new();
        let mut kept = Vec::new();
        let mut next = Some(mir::START_BLOCK);
        let mut first = 0;
        let mut start = 0;
        for (i, word) in witness
            .iter()
            .copied()
            .chain(std::iter::once(path))
            .enumerate()
        {
            if i > 0 {
                m.outline = Outline::read(*tcx, file, *def, m.body, program, &word.via)?;
                m = m.bindings(f)?;
                m.visits.clear();
                m.turns.clear();
                m.dead.clear();
                m.last_store = None;
            }
            // Only the incoming tree includes the parameter events.
            if i > 0 {
                first = m.events.len();
            }
            start = m.path.len();
            choices.extend_from_slice(&word.via);
            let mut all = runtime.drops(m.body, program, &choices)?;
            for &bb in &kept {
                if all.pop_front() != Some(bb) {
                    return Err(Error::RuntimeDrop);
                }
            }
            kept.extend(all.iter().copied());
            m.retained = all;
            next = m.walk(next.ok_or(Error::RuntimePath)?)?;
            if !m.retained.is_empty()
                || !m.path[start..]
                    .iter()
                    .filter(|p| p.statement_index == 0)
                    .map(|p| p.block.index())
                    .eq(word.value.iter().copied())
            {
                return Err(Error::RuntimePath);
            }
        }
        let target = next.map(|bb| bb.index());
        if target != dest.map(|_| cycle.header().index()) {
            return Err(Error::Choices);
        }
        let successor = dest
            .map(|entry| arrival(&m, entry, !witness.is_empty()))
            .transpose()?;
        let piece = Piece {
            first,
            from: (!witness.is_empty()).then_some(cycle.syntax.keyword),
            back: witness.len() > 1,
            to: next.map(|_| cycle.syntax.keyword),
            cuts: vec![],
        };
        let mut h = m.finish(Some(piece))?;
        census.visit_from(&m, &h, start)?;
        let cuts = questions(&mut h, cycle, m.body, &m.path[start..])?;
        Ok((
            Proof {
                events: h.events.len(),
                gaps: h.gaps.len(),
                answers: h.gaps.iter().map(|g| g.slots.len()).sum(),
                drops: kept.iter().map(|b| b.index()).collect(),
                cuts,
                loans: Default::default(),
                observed: h,
                positions: m.parts,
                literal: m.literal,
            },
            successor,
        ))
    }
}

fn questions(
    h: &mut History,
    cycle: &Cycle,
    b: &Body<'_>,
    steps: &[mir::Location],
) -> Check<Vec<control::Cut>> {
    let piece = h.piece.as_mut().ok_or(Error::Order)?;
    let mut locations = Vec::new();
    for bound in &mut piece.cuts {
        let loc = cycle.cut(bound.before).ok_or(Error::Source)?;
        if !steps.contains(&loc) {
            return Err(Error::Order);
        }
        let failed = cycle.failures(b, loc).map_err(|_| Error::Ownership)?;
        for (&slot, a) in bound.gap.active.iter().zip(&mut bound.gap.slots) {
            if let Some(take) = &mut a.take {
                if !*take && failed.is_empty() {
                    return Err(Error::Order);
                }
                if !failed.is_empty() {
                    *take = false;
                    bound
                        .failures
                        .insert(slot, failed.iter().cloned().collect());
                }
            }
        }
        locations.push(control::Cut::before(loc));
    }
    h.gaps
        .iter_mut()
        .map(|gap| {
            let i = piece
                .cuts
                .iter()
                .position(|b| b.gap.first <= gap.first && b.gap.last >= gap.last)
                .ok_or(Error::Scope)?;
            let bound = &piece.cuts[i];
            if gap.active != bound.gap.active || gap.cut != bound.gap.cut {
                return Err(Error::Scope);
            }
            for (a, v) in gap.slots.iter_mut().zip(&bound.gap.slots) {
                a.take = v.take;
            }
            Ok(locations[i])
        })
        .collect()
}

pub(super) fn check(
    tcx: TyCtxt<'_>,
    file: &File,
    def: LocalDefId,
    f: &Function,
    program: &lowered::Program,
    cycle: &Cycle,
) -> Check<Paths<Proof>> {
    if !f.iteration.as_ref().is_some_and(|s| cycle.agrees(f, s)) {
        return Err(Error::Binding);
    }
    let b = &rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def).body;
    let mut reader = Reader {
        tcx,
        file,
        def,
        f,
        program,
        cycle,
        runtime: runtime::Runtime::new(tcx, b)?,
        census: places::Census::new(tcx, b, program)?,
    };
    let code: Vec<_> = program.normal.entries().collect();
    let mut work = VecDeque::from([(0, Vec::new())]);
    let mut states = BTreeMap::new();
    let mut trees = vec![];
    let mut paths = vec![];
    while let Some((entry, prefix)) = work.pop_front() {
        let &(tree, exits) = code.get(entry).ok_or(Error::Choices)?;
        let mut row = vec![];
        for (path, &to) in tree.iter().zip(exits) {
            if paths.len() >= MAX_WAYS {
                return Err(Error::Choices);
            }
            let (value, arrival) = reader.leaf(&prefix, path, to)?;
            let dest = arrival.map(|key| {
                let id = states.len() + 1;
                let entry = key.entry;
                *states.entry(key).or_insert_with(|| {
                    let mut next = prefix.clone();
                    next.push(path);
                    work.push_back((entry, next));
                    id
                })
            });
            row.push(dest);
            paths.push(Path {
                via: path.via.clone(),
                value,
            });
        }
        trees.push(row);
    }
    let mut proofs = Paths::from_entries(trees, paths).map_err(|_| Error::Choices)?;
    let verified = reader.census.verify(tcx, b)?;
    control::join(&verified, program, &mut proofs)?;
    Ok(proofs)
}

#[cfg(test)]
#[test]
fn replay_each_way_to_the_test() {
    use crate::steps::{compiler_test::with_compiler, read, values};
    with_compiler("69/while_examples", |tcx, mut file| {
        let records = read(tcx, &mut file);
        for r in records.iter().skip(2) {
            let f = r.written.as_ref().ok().unwrap();
            let prog = lowered::read(tcx, &file, r.def).unwrap();
            let expected = values::evaluate(f).unwrap();
            let proofs = super::check(tcx, &file, r.def, f, &expected, &prog)
                .unwrap_or_else(|e| panic!("{} {e:?}", r.name));
            assert_eq!(proofs.len(), 5);
        }
    });
}
