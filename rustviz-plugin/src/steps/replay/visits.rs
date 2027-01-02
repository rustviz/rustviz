//! Read a tree at a time. MIR chooses the leaves and the destinations.
//! Only compare with the source once the graph and all answers are closed.
use super::*;
use crate::steps::loops::compiler::Program as Cycle;
use crate::steps::paths::{Path, MAX_WAYS};
mod edits;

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
    last: Option<(bool, usize)>,
    initialized: BTreeSet<usize>,
}

fn arrival(m: &Machine<'_, '_>, entry: usize, back: bool) -> Check<Arrival> {
    let mut locals = vec![LocalState::default(); m.named.len()];
    for e in &m.events {
        // MIR can store to the same written place in both arms.
        // The checked operands carry the destination token. Keep
        // distinct actual suppliers separately until overwritten.
        let (slot, full, loc) = match e.action {
            Enter { slot } => (slot, true, m.outline.vars[slot].token.start),
            Write { target, .. } => (target.slot, true, target.token.start),
            Empty { slot } => {
                locals[slot] = LocalState::default();
                continue;
            }
            Read {
                source,
                mode: Mode::Move,
                ..
            } => (source.slot, false, source.token.start),
            _ => continue,
        };
        locals[slot].last = Some((full, loc));
        if full {
            locals[slot].initialized.insert(loc);
            // The EverInitializedPlaces check still owes the init
            // bit for each producing arm even after a later store.
            locals[slot]
                .initialized
                .extend(e.arm_value.map(|s| s.start));
        }
    }
    for (v, state) in m.outline.vars.iter().zip(&mut locals) {
        if v.scope != m.outline.block {
            *state = LocalState::default();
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
        earlier: &[StorageEnd],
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
        let first_path = witness.first().copied().unwrap_or(path);
        let mut m =
            Machine::for_path(*tcx, file, *def, program, &first_path.via, runtime)?.bindings(f)?;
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
                m.outline = Outline::read(*tcx, file, *def, m.body, program, &word.via, true)?;
                m = m.bindings(f)?;
                m.visits.clear();
                m.departure = None;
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
            let mut all = runtime.drops(m.body, program, &choices, i)?;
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
            departure: m.departure,
            earlier: earlier.to_vec(),
            cuts: vec![],
        };
        let mut h = m.finish(Some(piece))?;
        census.visit_from(&m, &h, start)?;
        let loans = loans::check(&m, &mut h)?;
        // Concatenate the static lists in the order actually
        // traversed. A repeated block owes its definitions again.
        let mut definitions = vec![];
        for leaf in witness.iter().copied().chain(std::iter::once(path)) {
            let (index, _) = program
                .normal
                .iter()
                .enumerate()
                .find(|(_, p)| std::ptr::eq(*p, leaf))
                .ok_or(Error::Choices)?;
            let static_word = program
                .definitions
                .iter()
                .nth(index)
                .ok_or(Error::Choices)?;
            if static_word.via != leaf.via {
                return Err(Error::Choices);
            }
            definitions.extend_from_slice(&static_word.value);
        }
        compare(
            "loop reference definitions",
            &definitions,
            &loans.definitions,
        )?;
        let (cuts, boundaries) = questions(&h, &m, start, &loans)?;
        Ok((
            Proof {
                events: h.events.len(),
                gaps: h.gaps.len(),
                answers: h.gaps.iter().map(|g| g.slots.len()).sum(),
                drops: kept.iter().map(|b| b.index()).collect(),
                cuts,
                boundaries,
                loans,
                observed: h,
                index: m.tcx.lang_items().index_trait().and_then(|trait_id| {
                    m.tcx
                        .associated_items(trait_id)
                        .in_definition_order()
                        .map(|i| i.def_id)
                        .find(|&d| m.tcx.item_name(d).as_str() == "index")
                }),
                str_trim: m
                    .tcx
                    .get_diagnostic_item(rustc_span::Symbol::intern("str_trim")),
                string_view: m
                    .tcx
                    .get_diagnostic_item(rustc_span::Symbol::intern("string_as_str")),
                positions: m.parts,
                literal: m.literal,
            },
            successor,
        ))
    }
}

// Retain the original transfer on a close in its unwinding
// interval. A completed block immediately before that interval can
// have the same cut. Its extent stops short of the transfer.
pub(super) fn storage_end(h: &History, c: &Close) -> Site {
    let b = c.block;
    let jump = h.piece.as_ref().and_then(|p| p.departure).filter(|d| {
        (d.first..=d.end).contains(&c.cut)
            && d.target.start < b.start
            && b.start < d.site.start
            && b.end >= d.site.end
    });
    jump.map_or(
        Site {
            first: b.last,
            start: b.end - 1,
            ..b
        },
        |d| d.site,
    )
}

fn questions(
    h: &History,
    m: &Machine<'_, '_>,
    start: usize,
    loans: &loans::Evidence,
) -> Check<(Vec<control::Cut>, Vec<control::Cut>)> {
    let piece = h.piece.as_ref().ok_or(Error::Order)?;
    let mut locations = Vec::new();
    for b in &piece.cuts {
        let bracket = m.bound(&b.gap, &h.events, &h.turns, loans, start, Some(b.before))?;
        locations.push(bracket.point(m, bracket.first)?);
    }
    let cuts = h
        .gaps
        .iter()
        .map(|gap| {
            let i = piece
                .cuts
                .iter()
                .position(|b| match gap.inline {
                    Some(end) => b.gap.inline == Some(end),
                    None => b.gap.first <= gap.first && b.gap.last >= gap.last,
                })
                .ok_or(Error::Scope)?;
            let b = &piece.cuts[i];
            if gap.active != b.gap.active || gap.cut != b.gap.cut {
                return Err(Error::Scope);
            }
            Ok(locations[i])
        })
        .collect::<Check<_>>()?;
    Ok((cuts, locations))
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
    let mut work = VecDeque::from([(0, Vec::new(), Vec::new())]);
    let mut states = BTreeMap::new();
    let mut trees = vec![];
    let mut paths = vec![];
    while let Some((entry, prefix, earlier)) = work.pop_front() {
        let &(tree, exits) = code.get(entry).ok_or(Error::Choices)?;
        let mut row = vec![];
        for (path, &to) in tree.iter().zip(exits) {
            if paths.len() >= MAX_WAYS {
                return Err(Error::Visits);
            }
            let (value, arrival) = reader.leaf(&prefix, &earlier, path, to)?;
            let dest = arrival
                .map(|key| -> Check<_> {
                    let id = states.len() + 1;
                    let entry = key.entry;
                    let roles = crate::steps::loops::suppliers::Key::of(f, &value.observed)
                        .ok_or(Error::Ownership)?;
                    Ok(*states.entry((key, roles)).or_insert_with(|| {
                        let mut next = prefix.clone();
                        next.push(path);
                        let mut paid = earlier.clone();
                        let h = &value.observed;
                        for c in &h.closes {
                            let token = storage_end(h, c);
                            paid.extend(c.slots.iter().map(|&slot| StorageEnd {
                                slot,
                                cut: c.cut,
                                token,
                            }));
                        }
                        work.push_back((entry, next, paid));
                        id
                    }))
                })
                .transpose()?;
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
    let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
    loans::coverage(tcx, facts, &mut proofs)?;
    edits::check(b, program, &mut proofs)?;
    control::join(&verified, program, &mut proofs)?;
    loans::edits::check(facts, program, &mut proofs)?;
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

#[cfg(test)]
#[test]
fn compiler_and_source_pay_the_same_operations() {
    use crate::steps::{compiler_test::with_compiler, read, values};
    for fixture in [
        "86/borrow_in_while",
        "86/borrow_across_iterations",
        "86/choices_in_while",
        "86/borrow_a_local",
        "86/borrow_again",
    ] {
        with_compiler(fixture, |tcx, mut file| {
            let records = read(tcx, &mut file);
            let mut failures = Vec::new();
            for r in records.iter().skip(3) {
                let (Ok(f), Ok(p)) = (&r.written, &r.lowered) else {
                    failures.push(format!(
                        "{} written {:?} lowered {:?}",
                        r.name,
                        r.written.as_ref().err().map(|e| (e.reason, e.site)),
                        r.lowered.as_ref().err().map(|e| (e.reason, e.site))
                    ));
                    continue;
                };
                let expected = match values::evaluate(f) {
                    Ok(h) => h,
                    Err(e) => {
                        failures.push(format!("{} source {e:?}", r.name));
                        continue;
                    }
                };
                let proofs = match check(tcx, &file, r.def, f, p, p.iteration.as_ref().unwrap()) {
                    Ok(h) => h,
                    Err(e) => {
                        failures.push(format!("{} compiler {e:?}", r.name));
                        continue;
                    }
                };
                let Some(pairs) = expected.pair(&proofs) else {
                    failures.push(format!(
                        "{} tree {} vs {}",
                        r.name,
                        expected.len(),
                        proofs.len()
                    ));
                    continue;
                };
                for (index, (a, b)) in pairs.enumerate() {
                    let b = &b.observed;
                    for (u, v) in a
                        .piece
                        .iter()
                        .flat_map(|p| &p.cuts)
                        .zip(b.piece.iter().flat_map(|p| &p.cuts))
                    {
                        if u.failures != v.failures {
                            failures.push(format!(
                                "{} at {} {:?} vs {:?}",
                                r.name, u.before, u.failures, v.failures
                            ));
                            break;
                        }
                    }
                    for result in [
                        compare("events", &a.events, &b.events),
                        compare("turns", &a.turns, &b.turns),
                        compare("closes", &a.closes, &b.closes),
                        compare("loan ends", &a.shared.ends, &b.shared.ends),
                        compare("debts", &[&a.shared.suspended], &[&b.shared.suspended]),
                        compare("shared", &[&a.shared], &[&b.shared]),
                        compare("breaks", &a.gaps, &b.gaps),
                        super::agree(a, b),
                    ] {
                        if let Err(e) = result {
                            failures.push(format!("{} visit {index} {e:?}", r.name));
                            break;
                        }
                    }
                }
            }
            assert!(failures.is_empty(), "{}", failures.join("\n"));
        });
    }
}

#[cfg(test)]
#[test]
fn a_local_is_dropped_once_per_visit_to_its_block() {
    use crate::steps::{audit, compiler_test::with_compiler, evidence, page, read, Trace};
    with_compiler("86/borrow_a_local", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let good = draft();
        assert!(good.inventory.iter().all(|entry| entry.drawn));
        audit::publish(tcx, &file, &records, good).unwrap();
        for (name, counts) in [
            ("print_a_local", [0, 1, 0, 2, 1]),
            ("read_at_the_test", [0, 1, 1, 2, 2]),
        ] {
            let r = records.iter().find(|r| r.name == name).unwrap();
            let proofs = r.proof.as_ref().unwrap().as_ref().unwrap();
            assert!(proofs.iter().map(|p| p.value.drops.len()).eq(counts));
            let block = proofs.iter().nth(1).unwrap().value.drops[0];
            for proof in proofs.iter() {
                assert!(proof.value.drops.iter().all(|&d| d == block));
            }
        }
        // The two marks have the same words but sit on different
        // edges. Either must still describe the end of its own book.
        let end = "book goes out of scope. The String it owns is dropped here.";
        for line in [9, 80] {
            let mut page = draft();
            let xml = roxmltree::Document::parse(&page.timeline_panel).unwrap();
            let line = line.to_string();
            let dot = xml
                .descendants()
                .find(|e| {
                    e.attribute("data-rv-kind") == Some("dot")
                        && e.attribute("data-rv-line") == Some(&line)
                        && e.attribute("data-tooltip-text") == Some(end)
                })
                .unwrap();
            let range = dot
                .attribute_node("data-tooltip-text")
                .unwrap()
                .range_value();
            page.timeline_panel
                .replace_range(range, "book goes out of scope.");
            audit::publish(tcx, &file, &records, page).unwrap_err();
        }
        let page = draft();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records
            .iter_mut()
            .find(|r| r.name == "read_at_the_test")
            .unwrap();
        let second = r
            .proof
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .values_mut()
            .nth(3)
            .unwrap();
        assert!(second.drops.pop().is_some());
        let error = audit::publish(tcx, &file, &records, page).unwrap_err();
        assert!(
            format!("{error:#}").contains("checking the loop in read_at_the_test"),
            "{error:#}"
        );
    });
}
