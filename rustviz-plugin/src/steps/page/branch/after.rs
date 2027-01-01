//! A release can be owed on some visits while the statement
//! about what remains borrowed is read on *all* of them.
//! Intersect the still-open places at each such operation.
use super::*;
use crate::steps::words::{BorrowedPlace, NextValue};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum At {
    Arm(usize, usize),
    Inspect(Slot),
    Read(usize),
    Load(usize),
    Store(usize),
    Drop(usize),
    Write(usize),
    Return(usize),
    Tag(usize),
    Element(usize),
    Mention(usize),
    Retire(Slot),
}

impl At {
    fn turn(t: &history::Turn) -> Self {
        Self::Arm(t.fork.test.start, t.arm)
    }

    fn use_of(h: &History, k: Id) -> Option<Self> {
        use Action::*;
        Some(match h.events[k].action {
            Read { source, .. } => Self::Read(source.token.start),
            Load { source, .. } => Self::Load(source.token.start),
            Store { target, .. } => Self::Store(target.token.start),
            DropThrough { target, .. } => Self::Drop(target.token.start),
            Write { target, .. } => Self::Write(target.token.start),
            Inspect { slot, .. } => Self::Inspect(slot),
            Mention { source, .. } => Self::Mention(source.token.start),
            Retire { slot } => Self::Retire(slot),
            Compute {
                operator: history::Operator::CopyElement,
                site,
                ..
            } => Self::Element(site.end),
            InspectResult { call } => {
                let Call { path, .. } = h.events[call].action else {
                    unreachable!()
                };
                Self::Tag(path.start)
            }
            Complete { call } => {
                let Call { path, .. } = h.events[call].action else {
                    unreachable!()
                };
                Self::Return(path.start)
            }
            _ => return None,
        })
    }

    fn end(h: &History, e: &history::LoanEnd) -> Self {
        match e.point {
            history::End::Entry { turn, .. } => Self::turn(&h.turns[turn]),
            history::End::Use(u) => Self::use_of(h, u.after).expect("end at a visible operation"),
        }
    }
}

// The two counters distinguish a borrow of the binding itself
// from a borrow of the value reached through that binding.
#[derive(Default)]
pub(in crate::steps::page) struct After {
    active: BTreeMap<At, BTreeMap<Slot, [bool; 2]>>,
    writes: BTreeMap<(At, Slot), BTreeMap<Option<usize>, Option<Site>>>,
}

impl After {
    pub(super) fn new(paths: &Paths<History>) -> Self {
        let mut set = Self::default();
        for v in paths.iter() {
            set.following(&v.value);
        }
        if paths.len() == 1 {
            return set;
        }
        for v in paths.iter() {
            let h = &v.value;
            for end in &h.shared.ends {
                let owner = h.shared.loans[&end.issue].owner;
                set.active
                    .entry(At::end(h, end))
                    .or_default()
                    .insert(owner, [true; 2]);
            }
        }
        for v in paths.iter() {
            set.intersect(&v.value);
        }
        set
    }

    // The same receipt can have several possible next writes.
    // Gather every continuation paying the end at this operation.
    fn following(&mut self, h: &History) {
        let mut next = BTreeMap::new();
        let mut writes = h.events.iter().enumerate().rev().peekable();
        for end in h.shared.ends.iter().rev() {
            let when = end.at(&h.turns);
            while let Some((_, event)) = writes.next_if(|&(k, _)| (k, usize::MAX) > when) {
                if let Action::Write { target, .. } = event.action {
                    next.insert(target.slot, target.token);
                }
            }
            let mut note = |s| {
                let site: Option<Site> = next.get(&s).copied();
                self.writes
                    .entry((At::end(h, end), s))
                    .or_default()
                    .insert(site.map(|x| x.start), site);
            };
            match &end.point {
                history::End::Use(history::LastUse {
                    by: history::Holder::Named { slot, .. },
                    ..
                }) => note(*slot),
                history::End::Entry { departed, .. } => departed.iter().for_each(|x| note(x.slot)),
                _ => {}
            }
        }
    }

    pub(in crate::steps::page) fn next(
        &self,
        h: &History,
        end: &history::LoanEnd,
        slots: impl Iterator<Item = Slot>,
    ) -> (NextValue, Option<Site>) {
        let at = At::end(h, end);
        let mut count = 0;
        let mut site = None;
        for slot in slots {
            count += 1;
            let set = &self.writes[&(at, slot)];
            if set.len() != 1 {
                return (NextValue::Varies, None);
            }
            site = site.or(*set.values().next().unwrap());
        }
        match site {
            None => (NextValue::None, None),
            Some(token) if count == 1 => (NextValue::On(token.first), Some(token)),
            Some(_) => (NextValue::Varies, None),
        }
    }

    fn intersect(&mut self, h: &History) {
        let mut queries = Vec::new();
        for (k, _) in h.events.iter().enumerate() {
            if let Some(at) = At::use_of(h, k) {
                queries.push(((k, usize::MAX), at));
            }
        }
        for t in &h.turns {
            queries.push(((t.start, t.fork.test.end), At::turn(t)));
        }
        queries.sort_unstable();
        let mut active = BTreeMap::<Slot, [usize; 2]>::new();
        let mut starts = h.shared.loans.keys().peekable();
        let mut ends = h.shared.ends.iter().peekable();
        let key = |i: Id| {
            let Action::Borrow { source, access, .. } = h.events[i].action else {
                unreachable!()
            };
            (source.slot, usize::from(access.through))
        };
        for (date, at) in queries {
            let Some(places) = self.active.get_mut(&at) else {
                continue;
            };
            while let Some(&i) = starts.next_if(|&&k| (k, usize::MAX) <= date) {
                let (slot, p) = key(i);
                active.entry(slot).or_default()[p] += 1;
            }
            while let Some(end) = ends.next_if(|e| e.at(&h.turns) <= date) {
                let (slot, p) = key(end.issue);
                active.get_mut(&slot).unwrap()[p] -= 1;
            }
            for (slot, all) in places {
                let current = active.get(slot).copied().unwrap_or_default();
                for (status, n) in all.iter_mut().zip(current) {
                    *status &= n != 0;
                }
            }
        }
    }

    pub(in crate::steps::page) fn certain(
        &self,
        h: &History,
        e: &history::LoanEnd,
        owner: Slot,
        place: BorrowedPlace,
    ) -> bool {
        self.active.is_empty()
            || self.active[&At::end(h, e)][&owner][usize::from(place == BorrowedPlace::Referent)]
    }
}
