//! At a common operation a position can have several mutually
//! exclusive issuing sites. Pay it once, with one complete list of
//! links for each paying visit. Preserve the individual orders.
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
        matches!(self.steps.front(), Some(Next::End(..)))
    }
}

use crate::steps::words::Remaining;

struct Charge {
    bit: Ways,
    sites: Vec<Site>,
    after: Vec<Brush>,
    remaining: Option<Remaining>,
}

struct End {
    place: (after::At, Slot, history::Access),
    payment: Moment,
    charges: Vec<Charge>,
    ways: Ways,
    arrows: Ways,
    later: Vec<usize>,
    count: usize,
}

impl End {
    // The actual transfer and a pure lifetime end can have the
    // same explanation. Only the former has a sender. Whenever
    // there is a sender, its port, sign and dots must agree.
    fn same(&self, m: &Moment) -> bool {
        let p = &self.payment;
        let a = &p.dots[0].words[0];
        let b = &m.dots[0].words[0];
        p.row == m.row
            && a.claim == b.claim
            && a.pieces[0] == b.pieces[0]
            && match (&p.arrow, &m.arrow) {
                (Some(x), Some(y)) => {
                    (x.from, x.to) == (y.from, y.to)
                        && p.signs == m.signs
                        && p.dots
                            .iter()
                            .map(|d| d.slot)
                            .eq(m.dots.iter().map(|d| d.slot))
                }
                _ => true,
            }
    }

    // Each visible mark has exactly the links for *its own* visits.
    // A variable list has one anchor per bit, even for identical
    // contributions. One identity ties the whole payment together.
    fn word(&self, fact: Fact, ways: Ways, distinguish: bool) -> Word {
        let mut w = self.payment.dots[0].words[0].clone();
        w.fact = fact;
        let Claim::Release {
            still, issued, why, ..
        } = &mut w.claim
        else {
            unreachable!()
        };
        if matches!(fact, Fact::ReleaseOn(..)) {
            w.pieces.clear();
        }
        let mut first = true;
        for part in &self.charges {
            if ways & part.bit == 0 {
                continue;
            }
            if first {
                *still = part.remaining;
                first = false;
            } else {
                qualifications::merge(still, part.remaining);
            }
            if distinguish || matches!(why, EndCause::Reassigned(None)) {
                issued.push(part.sites[1].first);
            }
            if matches!(fact, Fact::ReleaseOn(..)) {
                w.pieces.extend_from_slice(&part.sites);
            }
        }
        issued.sort_unstable();
        issued.dedup();
        w
    }

    fn show(mut self, distinguish: bool, visits: &mut [&mut Visit<'_>], out: &mut Trail) {
        let first = &self.charges[0];
        let partial = self.arrows != 0 && self.arrows != self.ways;
        let issue = first.sites[1].start;
        let anchor = first.sites[0].start;
        let key = if partial || self.charges.iter().any(|c| c.sites != first.sites) {
            Fact::ReleaseOn(issue, anchor, first.bit)
        } else {
            Fact::ReleaseAt(issue, anchor)
        };
        let owner = self.word(key, self.ways, distinguish);
        let transfer = (self.arrows != 0).then(|| {
            if partial {
                self.word(key, self.arrows, distinguish)
            } else {
                owner.clone()
            }
        });
        let m = &mut self.payment;
        m.dots[0].words[0] = owner;
        if let Some(word) = transfer {
            m.arrow.as_mut().unwrap().word = word.clone();
            if let Some(sender) = m.dots.get_mut(1) {
                sender.words[0] = word;
            }
        }
        if partial {
            m.dots[0].paid = Some(self.ways);
        }

        // Each charge updates the owner first, and the other
        // column only on visits which have such an endpoint.
        for part in self.charges {
            let v = visits.iter_mut().find(|v| v.bit == part.bit).unwrap();
            for (d, brush) in m.dots.iter().zip(part.after) {
                v.strokes[d.slot] = Some(brush);
            }
        }
        // The strand crossing each dot belongs to every arrival.
        for d in &mut m.dots {
            out.widths.entry(d.slot).or_insert(1);
            d.after = visits
                .iter()
                .map(|v| v.strokes[d.slot].expect("end outside a lifetime"))
                .reduce(Brush::meet);
        }
        let support = if partial { self.arrows } else { self.ways };
        out.stages.push(Stage::Point(self.payment, support));
    }
}

pub(super) fn pay(visits: &mut [&mut Visit<'_>], out: &mut Trail) {
    if !visits.iter().any(|v| v.next_end()) {
        return;
    }
    let mut by_position = BTreeMap::<order::Class, Vec<usize>>::new();
    let mut nodes = Vec::<End>::new();
    let mut charges = BTreeMap::<_, usize>::new();
    for v in &mut *visits {
        let mut last: Option<usize> = None;
        while v.next_end() {
            let Some(Next::End(position, mut m)) = v.steps.pop_front() else {
                unreachable!()
            };
            let owner = &mut m.dots[0];
            let word = &mut owner.words[0];
            let Claim::Release {
                access,
                still,
                issued,
                ..
            } = &mut word.claim
            else {
                unreachable!()
            };
            let place = (position.date, owner.slot, *access);
            issued.clear();
            let arrow = m.arrow.is_some();
            let part = Charge {
                bit: v.bit,
                sites: word.pieces.clone(),
                remaining: still.take(),
                after: m.dots.iter().map(|d| d.after.unwrap()).collect(),
            };
            let group = by_position.entry(position).or_default();
            let n = if let Some(i) = group.iter().copied().find(|&i| nodes[i].same(&m)) {
                if arrow && nodes[i].payment.arrow.is_none() {
                    nodes[i].payment = m;
                }
                i
            } else {
                let i = nodes.len();
                *charges.entry(place).or_default() += 1;
                nodes.push(End {
                    place,
                    payment: m,
                    charges: vec![],
                    ways: 0,
                    arrows: 0,
                    later: vec![],
                    count: 0,
                });
                group.push(i);
                i
            };
            if let Some(i) = last {
                nodes[i].later.push(n);
                nodes[n].count += 1;
            }
            let node = &mut nodes[n];
            debug_assert_eq!(node.ways & v.bit, 0);
            node.ways |= v.bit;
            if arrow {
                node.arrows |= v.bit;
            }
            node.charges.push(part);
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
        let distinguish = charges[&node.place] > 1;
        node.show(distinguish, visits, out);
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
    let mut owners = BTreeSet::new();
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
        if !owners.insert(source.slot)
            || access != history::Access::SHARED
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
