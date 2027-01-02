//! A complete choice tree ends at the next header or at Return.
//! A representative prefix is replayed to recover genuine operands.
//! It is not part of the new work paid by a leaf.
use super::*;
use crate::steps::paths::MAX_WAYS;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

mod edits;

pub(super) struct Stops {
    remaining: usize,
    from: Option<Site>,
    first: usize,
    back: bool,
    turn: usize,
    to: Option<Site>,
    prior: Vec<Close>,
    departure: Option<Departure>,
    pub(super) cuts: Vec<(usize, Cut)>,
}

impl Frame<'_> {
    pub(super) fn repeating(
        &mut self,
        keyword: Site,
        e: &Expr,
        completed: Site,
        dest: Delivery,
    ) -> Check<Option<Pending>> {
        let mut back = false;
        loop {
            let stop = self.visits.as_mut().ok_or(Error::Choices)?;
            if stop.remaining == 0 {
                stop.to = Some(keyword);
                return Err(Error::Header);
            }
            stop.remaining -= 1;
            if stop.remaining == 0 {
                stop.from = Some(keyword);
                stop.departure = None;
                stop.first = self.events.len();
                stop.back = back;
                stop.turn = self.turns.len();
                stop.cuts.clear();
                self.cuts.clear();
                stop.prior = std::mem::take(&mut self.closes);
            }
            if let Form::Block(block) = &e.form {
                self.scope(
                    block,
                    &Kind::UNIT,
                    Delivery::direct(Destination::Operand),
                    false,
                )?;
            } else {
                let test = self.turns.len();
                let result = self.choose(e, completed, dest)?;
                if self.turns[test].arm != 0 {
                    return Ok(result);
                }
            }
            if let Some(d) = self.departing.take() {
                if d.target != keyword {
                    return Err(Error::Choices);
                }
                self.visits.as_mut().ok_or(Error::Choices)?.departure = Some(d);
                let s = self.f.iteration.as_ref().ok_or(Error::Choices)?;
                if s.continues.contains(&d.site) {
                    back = true;
                    continue;
                }
                if !s.breaks.contains(&d.site) {
                    return Err(Error::Choices);
                }
                return self.deliver(
                    Pending {
                        input: Input::Constant,
                        row: None,
                        arm_value: None,
                    },
                    dest,
                    &Kind::UNIT,
                    None,
                );
            }
            back = true;
        }
    }
}

// The key retains simultaneous facts. A date in the witness is
// projected to its installing or moving token, never to a line number.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Arrival {
    header: usize,
    back: bool,
    slots: Vec<Binding>,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Binding {
    slot: Slot,
    value: Option<Occupant>,
    installed: BTreeSet<usize>,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Occupant {
    Full(usize),
    Moved(usize),
}

fn arrival(frame: &Frame<'_>, at: Site, back: bool) -> Check<Arrival> {
    let mut installed = vec![BTreeSet::new(); frame.slots.len()];
    for event in &frame.events {
        match event.action {
            Enter { slot } => {
                installed[slot].insert(frame.f.bindings[slot].token.start);
            }
            Empty { slot } => installed[slot].clear(),
            Write { target, .. } => {
                installed[target.slot].insert(target.token.start);
                installed[target.slot].extend(event.arm_value.map(|s| s.start));
            }
            _ => (),
        }
    }
    let mut slots = vec![];
    for &slot in &frame.active {
        let value = match frame.slots[slot] {
            State::Empty => None,
            State::Full(k) => Some(Occupant::Full(match frame.events[k].action {
                Enter { .. } => frame.f.bindings[slot].token.start,
                Write { target, .. } => target.token.start,
                _ => return Err(Error::MissingReceipt(slot)),
            })),
            State::Moved(k) => {
                let Read {
                    source,
                    mode: Mode::Move,
                    ..
                } = frame.events[k].action
                else {
                    return Err(Error::Choices);
                };
                Some(Occupant::Moved(source.token.start))
            }
        };
        slots.push(Binding {
            slot,
            value,
            installed: std::mem::take(&mut installed[slot]),
        });
    }
    Ok(Arrival {
        header: at.start,
        back,
        slots,
    })
}

fn walk(
    f: &Function,
    seed: &Seed,
    prefix: &[usize],
) -> Check<(Path<History>, Option<Arrival>, carriers::Hits)> {
    let mut frame = start(f, prefix);
    frame.visits = Some(Stops {
        remaining: seed.headers,
        from: None,
        first: 0,
        back: false,
        turn: 0,
        prior: vec![],
        departure: None,
        to: None,
        cuts: vec![],
    });
    match frame.scope(
        &f.body,
        &f.result,
        Delivery::direct(Destination::Caller),
        true,
    ) {
        Ok(_) | Err(Error::Header) => (),
        Err(e) => return Err(e),
    }
    let stop = frame.visits.take().ok_or(Error::Choices)?;
    if stop.remaining != 0 || stop.turn != seed.prefix.len() {
        return Err(Error::Choices);
    }
    let next = stop
        .to
        .map(|at| arrival(&frame, at, stop.from == Some(at)))
        .transpose()?;
    let turns = frame.turns.split_off(stop.turn);
    let via = turns
        .iter()
        .map(|t| Choice {
            test: t.fork.test,
            arm: t.arm,
            arity: t.fork.arms.len(),
        })
        .collect();
    let mut storage = stop.prior;
    let paid = storage.len();
    storage.append(&mut frame.closes);
    let (mut shared, hits) = carriers::predict(f, &frame.events, &storage)?;
    frame.closes = storage.split_off(paid);
    shared.forwarded = frame.forwarded;
    carriers::contents(f, &frame.events, &mut shared)?;
    let (bytes, cuts): (Vec<_>, Vec<_>) = stop.cuts.into_iter().unzip();
    let cuts = bytes
        .into_iter()
        .zip(answer(f, &frame.events, cuts, &shared, stop.first))
        .map(|(before, gap)| Boundary {
            before,
            gap,
            failures: BTreeMap::new(),
        })
        .collect();
    let value = History {
        piece: Some(Piece {
            first: stop.first,
            from: stop.from,
            back: stop.back,
            to: stop.to,
            departure: stop.departure,
            earlier: seed.earlier.clone(),
            cuts,
        }),
        turns,
        gaps: answer(f, &frame.events, frame.cuts, &shared, stop.first),
        exit: frame.slots,
        shared,
        events: frame.events,
        closes: frame.closes,
    };
    Ok((Path { via, value }, next, hits))
}

#[derive(Default)]
struct Seed {
    earlier: Vec<StorageEnd>,
    parent: Option<usize>,
    headers: usize,
    prefix: Vec<usize>,
    incoming: BTreeSet<Id>,
}
impl Seed {
    fn child(&self, row: &Path<History>, index: usize) -> Self {
        let mut prefix = self.prefix.clone();
        prefix.extend(row.via.iter().map(|c| c.arm));
        let h = &row.value;
        let mut earlier = self.earlier.clone();
        for c in &h.closes {
            let token = h.closing_token(c.block);
            for &slot in &c.slots {
                earlier.push(StorageEnd {
                    slot,
                    cut: c.cut,
                    token,
                });
            }
        }
        Self {
            earlier,
            parent: Some(index),
            headers: self.headers + 1,
            prefix,
            incoming: row.value.shared.suspended.keys().copied().collect(),
        }
    }
}

struct Tree {
    rows: Vec<Path<History>>,
    exits: Vec<Option<Arrival>>,
    hits: Vec<carriers::Hits>,
}

fn tree(f: &Function, seed: &Seed) -> Check<Tree> {
    let mut rows = Vec::new();
    let mut exits = Vec::new();
    let mut hits = Vec::new();
    let mut prefix = seed.prefix.clone();
    loop {
        if rows.len() >= MAX_WAYS {
            return Err(Error::Choices);
        }
        let (path, dest, obstacles) = walk(f, seed, &prefix)?;
        hits.push(obstacles);
        exits.push(dest);
        let next = path.via.iter().rposition(|c| c.arm + 1 < c.arity);
        if let Some(i) = next {
            prefix.clone_from(&seed.prefix);
            prefix.extend(path.via[..i].iter().map(|c| c.arm));
            prefix.push(path.via[i].arm + 1);
        }
        rows.push(path);
        if next.is_none() {
            return Ok(Tree { rows, exits, hits });
        }
    }
}

pub(super) fn evaluate(f: &Function) -> Check<Paths<History>> {
    use super::choices::iteration::Profile;
    use crate::steps::loops::suppliers::Key;
    let root = Seed::default();
    let initial = tree(f, &root)?;
    let mut profile = Profile::default();
    // The real test and each body operand occur in these two
    // complete trees. Every later arrival selects the same syntax.
    let head = tree(f, &root.child(&initial.rows[0], 0))?;
    for row in initial.rows.iter().chain(&head.rows) {
        profile.observe(f, &row.value)?;
    }
    let mut queue = VecDeque::from([(root, Some(initial))]);
    let mut reached = BTreeMap::new();
    let mut trees = vec![];
    let mut words = vec![];
    while let Some((seed, tree_at_entry)) = queue.pop_front() {
        let mut edges = vec![];
        let mut t = match tree_at_entry {
            Some(t) => t,
            None => tree(f, &seed)?,
        };
        if words.len() + t.rows.len() > MAX_WAYS {
            return Err(Error::Visits);
        }
        profile.tree(f, &mut t.rows, &seed.incoming, t.hits, seed.parent)?;
        for (path, to) in t.rows.into_iter().zip(t.exits) {
            let dest = if let Some(arrival) = to {
                let suppliers = Key::of(f, &path.value).ok_or(Error::Carrier)?;
                let id = reached.len() + 1;
                Some(*reached.entry((arrival, suppliers)).or_insert_with(|| {
                    queue.push_back((seed.child(&path, words.len()), None));
                    id
                }))
            } else {
                None
            };
            edges.push(dest);
            words.push(path);
        }
        trees.push(edges);
    }
    let mut family = Paths::from_entries(trees, words).map_err(|()| Error::Choices)?;
    edits::resolve(f, &mut family)?;
    meet(&mut family);
    profile.edits(&mut family)?;
    Ok(family)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::steps::{compiler_test::with_compiler, read};

    #[test]
    fn tests_and_payments_in_the_common_history() {
        with_compiler("69/while_examples", |tcx, mut file| {
            let records = read(tcx, &mut file);
            let mut loops = 0;
            for record in records.iter().skip(2) {
                let f = record.written.as_ref().ok().unwrap();
                let n = match record.name.as_str() {
                    "empty_body" => 0,
                    "replace_once" => 1,
                    _ => 2,
                };
                let family = super::super::evaluate(f).unwrap();
                loops += 1;
                let edges: Vec<_> = family.entries().map(|(_, to)| to.to_vec()).collect();
                assert_eq!(
                    edges,
                    [vec![Some(1)], vec![Some(2), None], vec![Some(2), None]]
                );
                let h: Vec<_> = family.iter().map(|p| &p.value).collect();
                assert_eq!(h[0].first(), 0);
                assert_eq!(h[0].events.len(), f.parameters);
                assert!(h[0].closes.is_empty());
                for i in [1, 2, 3, 4] {
                    let word = h[i];
                    let p = word.piece.as_ref().unwrap();
                    assert_eq!(word.first(), h[if i < 3 { 0 } else { 1 }].events.len());
                    assert_eq!(p.back, i >= 3);
                    assert_eq!(word.turns.len(), 1);
                    let yes = i % 2 == 1;
                    assert_eq!(word.turns[0].arm, usize::from(!yes));
                    assert_eq!(p.to.is_some(), yes);
                    assert_eq!(p.cuts.len(), if yes { n + 1 } else { 1 });
                    assert_eq!(word.closes.last().unwrap().outer, !yes);
                    let current = &word.events[word.first()..];
                    let calls = current
                        .iter()
                        .filter(|e| matches!(e.action, Call { .. }))
                        .count();
                    assert_eq!(calls, if yes { n } else { 0 });
                    if record.name == "replace_then_take" {
                        assert_eq!(
                            current
                                .iter()
                                .filter(|e| matches!(e.action, Drop { .. }))
                                .count(),
                            usize::from(i < 3)
                        );
                    }
                }
                let expected = match record.name.as_str() {
                    "replace_then_take" => "yltll",
                    "take_then_replace" => "ttlty",
                    "empty_body" => "yry",
                    "replace_once" => "yyyy",
                    "replace_twice" => "yyyyy",
                    _ => unreachable!(),
                };
                for (cuts, demand) in h[..3]
                    .iter()
                    .flat_map(|w| &w.piece.as_ref().unwrap().cuts)
                    .zip(expected.bytes())
                {
                    let a = &cuts.gap.slots[1];
                    assert!(a.assign);
                    assert_eq!(a.read, demand != b'l');
                    assert_eq!(a.take, Some(demand == b'y'));
                    assert_eq!(cuts.failures.is_empty(), demand == b'y');
                }
            }
            assert_eq!(loops, 5);
        })
    }
}

#[cfg(test)]
#[test]
fn the_next_call_sees_the_new_supplier() {
    use crate::steps::{compiler_test::with_compiler, read};
    with_compiler("86/borrow_in_while", |tcx, mut file| {
        let records = read(tcx, &mut file);
        for r in records.iter().skip(3) {
            let f = r.written.as_ref().ok().unwrap();
            let paths = evaluate(f).unwrap_or_else(|why| panic!("{} {why:?}", r.name));
            let mut seen = vec![];
            for path in paths.iter() {
                let h = &path.value;
                let paid = h.first()..h.events.len();
                for e in &h.shared.ends {
                    if let Some(u) = e.last() {
                        assert!(paid.contains(&u.after))
                    }
                }
                for k in paid {
                    if let Read { receipt, .. } = h.events[k].action {
                        if let Some(s) = h.shared.referent(receipt) {
                            seen.push(f.bindings[s].name.as_str());
                        }
                    }
                }
            }
            match r.name.as_str() {
                "read_in_the_next_iteration" | "read_after_the_loop" => {
                    assert_eq!(seen, ["a", "b"]);
                    let (entry, _) = paths.entries().next().unwrap();
                    assert_eq!(entry[0].value.shared.suspended.len(), 1);
                    for (round, _) in paths.entries().skip(1) {
                        let next = &round[0].value.shared.suspended;
                        assert_eq!(next.len(), 1);
                        assert_eq!(round[1].value.shared.ends.len(), 1);
                        assert!(round[1].value.shared.suspended.is_empty());
                    }
                }
                "shift_three_books" => {
                    let labels: Vec<_> = paths
                        .entries()
                        .skip(1)
                        .map(|(round, _)| {
                            let h = &round[0].value;
                            h.events[h.first()..]
                                .iter()
                                .find_map(|e| match e.action {
                                    Read { receipt, .. } => {
                                        h.shared.referent(receipt).map(|s| &*f.bindings[s].name)
                                    }
                                    _ => None,
                                })
                                .unwrap()
                        })
                        .collect();
                    assert!(labels.starts_with(&["a", "b", "c", "d"]), "{labels:?}");
                }
                _ => (),
            }
        }
    });
}

// Source side. Only the owner of a particular receipt can have
// ended its storage. A second instance of this declaration may
// already be in scope again.
impl History {
    pub(in crate::steps) fn closing_token(&self, block: Site) -> Site {
        if let Some(d) = self.piece.as_ref().and_then(|p| p.departure) {
            if d.target.start < block.start
                && block.start <= d.site.start
                && d.site.end <= block.end
            {
                return d.site;
            }
        }
        Site {
            first: block.last,
            start: block.end - 1,
            ..block
        }
    }

    pub(in crate::steps) fn ended_at(&self, slot: Slot, issue: Id) -> Option<Site> {
        if let Some(p) = &self.piece {
            if issue < p.first {
                return p
                    .earlier
                    .iter()
                    .find(|e| e.slot == slot && e.cut > issue)
                    .map(|e| e.token);
            }
        }
        self.closes
            .iter()
            .find(|c| c.cut > issue && c.slots.contains(&slot))
            .map(|c| self.closing_token(c.block))
    }

    pub(in crate::steps) fn earlier_loss(&self, loss: Loss, receipt: Id) -> bool {
        if let Loss::Close(_) = loss {
            receipt < self.first()
        } else {
            loss.before(self.first())
        }
    }
}
