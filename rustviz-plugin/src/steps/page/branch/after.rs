//! A release can be owed on some visits while the statement
//! about what remains borrowed is read on *all* of them.
//! Intersect the still-open places at each such operation.
use super::*;
use crate::steps::words::BorrowedPlace;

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
pub(in crate::steps::page) struct After(BTreeMap<At, BTreeMap<Slot, [bool; 2]>>);

impl After {
    pub(super) fn new(paths: &Paths<History>) -> Self {
        let mut set = Self::default();
        if paths.len() == 1 {
            return set;
        }
        for v in paths.iter() {
            let h = &v.value;
            for end in &h.shared.ends {
                let owner = h.shared.loans[&end.issue].owner;
                set.0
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
            let Some(places) = self.0.get_mut(&at) else {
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
        self.0.is_empty()
            || self.0[&At::end(h, e)][&owner][usize::from(place == BorrowedPlace::Referent)]
    }
}
