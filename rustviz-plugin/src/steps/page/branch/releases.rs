//! Between two operations each visit may owe a different sequence
//! of ends. Each complete payment is one node. Its predecessors
//! come from the visits that actually owe that payment.
use super::*;

impl Visit<'_> {
    pub(super) fn observe(&mut self, m: &Moment) {
        for d in &m.dots {
            if let Some(slots) = self.losses.remove(&d.payment()) {
                for s in slots {
                    self.strokes[s] = Some(Brush::Missing);
                }
            }
            self.strokes[d.slot] = d.after;
        }
    }

    fn next_end(&self) -> bool {
        matches!(self.steps.front(),Some(Next::Mark(m))
            if m.dots.first().is_some_and(|d|matches!(d.payment(),Fact::ReleaseAt(..))))
    }
}

use crate::steps::words::Remaining;

fn remainder(w: &mut Word) -> &mut Option<Remaining> {
    match &mut w.claim {
        Claim::Returned { still, .. }
        | Claim::Ends { still, .. }
        | Claim::Release { still, .. }
        | Claim::Away { still, .. } => still,
        _ => unreachable!("not a release"),
    }
}

struct End {
    payment: Moment,
    remaining: Option<Remaining>,
    after: Vec<(Ways, Vec<Brush>)>,
    ways: Ways,
    later: Vec<usize>,
    count: usize,
}

impl End {
    fn same(&self, m: &Moment) -> bool {
        let p = &self.payment;
        p.row == m.row
            && p.dots[0].words == m.dots[0].words
            && p.dots
                .iter()
                .map(|d| d.slot)
                .eq(m.dots.iter().map(|d| d.slot))
    }
    fn show(mut self, visits: &mut [&mut Visit<'_>], out: &mut Trail) {
        let m = &mut self.payment;
        for (s, changes) in self.after {
            let v = visits.iter_mut().find(|v| v.bit == s).unwrap();
            for (d, brush) in m.dots.iter().zip(changes) {
                v.strokes[d.slot] = Some(brush);
            }
        }
        // A dot spends a payment on its own support. The physical
        // strand crossing it belongs to every arrival, even those
        // on which this issue never existed.
        for d in &mut m.dots {
            out.widths.entry(d.slot).or_insert(1);
            d.after = visits
                .iter()
                .map(|v| v.strokes[d.slot].expect("end outside a lifetime"))
                .reduce(Brush::meet);
        }
        for w in m
            .dots
            .iter_mut()
            .flat_map(|d| &mut d.words)
            .chain(m.arrow.iter_mut().map(|a| &mut a.word))
        {
            *remainder(w) = self.remaining;
            if self.ways == out.ways {
                continue;
            }
            match &mut w.claim {
                Claim::Returned { on_way, .. }
                | Claim::Release { on_way, .. }
                | Claim::Ends { on_way, .. } => *on_way = true,
                Claim::Away { .. } => {}
                _ => unreachable!("not a release"),
            }
        }
        out.stages.push(Stage::Point(self.payment, self.ways));
    }
}

pub(super) fn pay(visits: &mut [&mut Visit<'_>], out: &mut Trail) {
    if !visits.iter().any(|v| v.next_end()) {
        return;
    }
    let mut by_fact = BTreeMap::<Fact, Vec<usize>>::new();
    let mut nodes = Vec::<End>::new();
    for v in &mut *visits {
        let mut last: Option<usize> = None;
        while v.next_end() {
            let Some(Next::Mark(mut m)) = v.steps.pop_front() else {
                unreachable!()
            };
            let key = m.dots[0].payment();
            let remaining = remainder(&mut m.dots[0].words[0]).take();
            let changes = m.dots.iter().map(|d| d.after.unwrap()).collect();
            let group = by_fact.entry(key).or_default();
            let n = group
                .iter()
                .copied()
                .find(|&i| nodes[i].same(&m))
                .unwrap_or_else(|| {
                    let i = nodes.len();
                    nodes.push(End {
                        payment: m,
                        remaining,
                        after: vec![],
                        ways: 0,
                        later: vec![],
                        count: 0,
                    });
                    group.push(i);
                    i
                });
            if let Some(i) = last {
                nodes[i].later.push(n);
                nodes[n].count += 1;
            }
            let node = &mut nodes[n];
            debug_assert_eq!(node.ways & v.bit, 0);
            qualifications::merge(&mut node.remaining, remaining);
            node.ways |= v.bit;
            node.after.push((v.bit, changes));
            last = Some(n);
        }
    }
    let mut ready = nodes
        .iter()
        .enumerate()
        .filter(|(_, e)| e.count == 0)
        .map(|(i, e)| (e.payment.row, i))
        .collect::<BTreeSet<_>>();
    let mut pending = nodes.into_iter().map(Some).collect::<Vec<_>>();
    while let Some((_, i)) = ready.pop_first() {
        let node = pending[i].take().unwrap();
        for &k in &node.later {
            let next = pending[k].as_mut().unwrap();
            next.count -= 1;
            if next.count == 0 {
                ready.insert((next.payment.row, k));
            }
        }
        node.show(visits, out);
    }
    debug_assert!(pending.iter().all(Option::is_none));
}

// The little common stem of 28 has room for precisely two direct
// tips and one call. All other ends take ordinary payment tracks.
pub(super) fn stem(paths: &Paths<History>) -> bool {
    if paths.len() != 2 {
        return false;
    }
    let mut common = None;
    for p in paths.iter() {
        let h = &p.value;
        let ([turn], [end]) = (&h.turns[..], &h.shared.ends[..]) else {
            return false;
        };
        if h.shared.references.len() != 1 {
            return false;
        }
        let Some(history::LastUse {
            by: history::Holder::Argument { operand, call },
            ..
        }) = end.last()
        else {
            return false;
        };
        let Action::Borrow { source, access, .. } = h.events[end.issue].action else {
            return false;
        };
        let Action::Read {
            source: holder,
            receipt,
            ..
        } = h.events[operand].action
        else {
            return false;
        };
        let Action::Call { path, ref args, .. } = h.events[call].action else {
            return false;
        };
        if args.as_slice() != [history::Input::From(operand)] {
            return false;
        }
        if access != history::Access::SHARED
            || source.slot >= holder.slot
            || !(turn.start..turn.end).contains(&end.issue)
            || end.issue >= receipt
            || turn.end > operand
            || !h
                .shared
                .references
                .get(&receipt)
                .is_some_and(|r| r.origin == history::Origin::Issue(end.issue))
        {
            return false;
        }
        let key = (holder, path);
        if *common.get_or_insert(key) != key {
            return false;
        }
    }
    true
}
