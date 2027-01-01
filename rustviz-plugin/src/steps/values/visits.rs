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
                stop.first = self.events.len();
                stop.back = back;
                stop.turn = self.turns.len();
                stop.cuts.clear();
                self.cuts.clear();
                self.closes.clear();
            }
            let test = self.turns.len();
            let result = self.choose(e, completed, dest)?;
            if self.turns[test].arm != 0 {
                return Ok(result);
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

fn walk(f: &Function, seed: &Seed, prefix: &[usize]) -> Check<(Path<History>, Option<Arrival>)> {
    let mut frame = start(f, prefix);
    frame.visits = Some(Stops {
        remaining: seed.headers,
        from: None,
        first: 0,
        back: false,
        turn: 0,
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
    let (mut shared, _) = carriers::predict(f, &frame.events, &frame.closes)?;
    shared.forwarded = frame.forwarded;
    carriers::contents(f, &frame.events, &mut shared)?;
    let (bytes, cuts): (Vec<_>, Vec<_>) = stop.cuts.into_iter().unzip();
    let cuts = bytes
        .into_iter()
        .zip(answer(f, &frame.events, cuts, &shared))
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
            cuts,
        }),
        turns,
        gaps: answer(f, &frame.events, frame.cuts, &shared),
        exit: frame.slots,
        shared,
        events: frame.events,
        closes: frame.closes,
    };
    Ok((Path { via, value }, next))
}

#[derive(Default)]
struct Seed {
    headers: usize,
    prefix: Vec<usize>,
}

pub(super) fn evaluate(f: &Function) -> Check<Paths<History>> {
    let mut queue = VecDeque::from([Seed::default()]);
    let mut reached = BTreeMap::new();
    let mut trees = vec![];
    let mut words = vec![];
    while let Some(seed) = queue.pop_front() {
        let mut edges = vec![];
        let mut prefix = seed.prefix.clone();
        loop {
            if words.len() >= MAX_WAYS {
                return Err(Error::Choices);
            }
            let (path, next) = walk(f, &seed, &prefix)?;
            let mut choices = seed.prefix.clone();
            choices.extend(path.via.iter().map(|c| c.arm));
            edges.push(next.map(|key| {
                let id = reached.len() + 1;
                *reached.entry(key).or_insert_with(|| {
                    queue.push_back(Seed {
                        headers: seed.headers + 1,
                        prefix: choices.clone(),
                    });
                    id
                })
            }));
            let next = path.via.iter().rposition(|c| c.arm + 1 < c.arity);
            words.push(path);
            let Some(i) = next else { break };
            choices.truncate(seed.prefix.len() + i + 1);
            *choices.last_mut().unwrap() += 1;
            prefix = choices;
        }
        trees.push(edges);
    }
    let mut family = Paths::from_entries(trees, words).map_err(|()| Error::Choices)?;
    edits::resolve(&mut family)?;
    meet(&mut family);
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
                let syntax = f.iteration.as_ref().unwrap();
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
                    assert_eq!(p.cuts.len(), if yes { syntax.actions.len() + 1 } else { 1 });
                    assert_eq!(word.closes.last().unwrap().outer, !yes);
                    let current = &word.events[word.first()..];
                    let calls = current
                        .iter()
                        .filter(|e| matches!(e.action, Call { .. }))
                        .count();
                    assert_eq!(calls, if yes { syntax.actions.len() } else { 0 });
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
