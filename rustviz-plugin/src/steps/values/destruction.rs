//! Elaboration is a property of a destruction site. The flag
//! values and the possible answers of its private tag test belong
//! to an arrival. Compute the first by joining, the others without
//! joining. A later written test always supplies fresh evidence.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

mod numbers;

#[derive(Clone)]
enum Tag {
    One(usize),
    Except(BTreeSet<usize>),
}

impl Tag {
    fn unknown() -> Self {
        Self::Except(BTreeSet::new())
    }
    fn allows(&self, case: usize) -> bool {
        match self {
            Self::One(n) => *n == case,
            Self::Except(no) => !no.contains(&case),
        }
    }
    fn after(t: &Turn) -> Check<Self> {
        fn variant(a: &Arm) -> Option<usize> {
            match a.label {
                Label::Case {
                    selector: Selector::Variant(n),
                    ..
                }
                | Label::Let {
                    selector: Selector::Variant(n),
                    ..
                } => Some(n),
                _ => None,
            }
        }
        Ok(
            match variant(t.fork.arms.get(t.arm).ok_or(Error::Choices)?) {
                Some(n) => Self::One(n),
                None => Self::Except(t.fork.arms.iter().filter_map(variant).collect()),
            },
        )
    }
}

struct Owner {
    receipt: Id,
    tag: Tag,
    // Bits at each tracked place. No operation on a variant
    // installs a field. The only reset is a fresh whole.
    init: BTreeSet<usize>,
    absent: BTreeSet<usize>,
    taken: BTreeSet<usize>,
}

#[derive(Default)]
struct SiteInfo {
    open: bool,
    init: BTreeSet<usize>,
    arrivals: Vec<(usize, Owner)>,
}

#[derive(Default)]
struct Plan {
    tracked: BTreeSet<usize>,
    sites: BTreeMap<Option<usize>, SiteInfo>,
}

impl Plan {
    fn arrive(&mut self, site: Option<usize>, way: usize, owner: Option<Owner>) {
        if self.tracked.is_empty() {
            return;
        }
        let data = self.sites.entry(site).or_default();
        if let Some(current) = owner {
            data.open |= !current.absent.is_empty();
            data.init.extend(&current.init);
            data.arrivals.push((way, current));
        } else {
            data.open = true;
        }
    }

    fn resolve(&self, members: &[Member], charges: &mut [BTreeMap<Id, Ladder>]) -> Check<()> {
        // The pin shares one whole Drop between all remaining
        // variants if even one has glue. Test that class once.
        let mut alternatives = BTreeMap::new();
        for (i, m) in members.iter().enumerate() {
            if m.transfer.is_none() {
                alternatives.insert(m.path[0], i);
            }
        }
        let leaves = members
            .iter()
            .enumerate()
            .filter(|(i, m)| m.drops() && members.leaf(*i))
            .map(|(i, m)| (i, m.path[0]))
            .collect::<Vec<_>>();
        let fallback = leaves
            .iter()
            .any(|&(_, n)| !self.tracked.contains(&alternatives[&n]));
        // An untracked leaf is paid under the shallow flag
        // of its enclosing open place. The downcast supplies a
        // list of fields but never takes over this flag from the
        // enum. For an untracked field of a tracked product the
        // nearest tracked ordinary ancestor supplies it instead.
        let mut debts = BTreeMap::<usize, Vec<(usize, usize)>>::new();
        for &(index, case) in &leaves {
            if !self.tracked.contains(&alternatives[&case]) {
                continue;
            }
            let mut holder = index;
            while !self.tracked.contains(&holder) {
                holder = members.parent_of(holder).ok_or(Error::Choices)?;
            }
            debts.entry(case).or_default().push((index, holder));
        }
        for site in self.sites.values().filter(|s| s.open) {
            for (way, owner) in &site.arrivals {
                let mut bill = Ladder::default();
                for (&case, d) in &alternatives {
                    if !owner.tag.allows(case) {
                        continue;
                    }
                    let payment = if !self.tracked.contains(d) && fallback {
                        Payment::Whole
                    } else {
                        Payment::Fields(
                            debts
                                .get(&case)
                                .into_iter()
                                .flatten()
                                .filter_map(|&(leaf, path)| {
                                    ((members[path].transfer.is_none()
                                        || site.init.contains(&path))
                                        && !owner.taken.contains(&leaf))
                                    .then_some(leaf)
                                })
                                .collect(),
                        )
                    };
                    bill.0.insert(case, payment);
                }
                if bill.0.is_empty() || charges[*way].insert(owner.receipt, bill).is_some() {
                    return Err(Error::Choices);
                }
            }
        }
        Ok(())
    }
}

fn trace(frame: &Frame<'_>, way: usize, plans: &mut [Plan]) -> Check<()> {
    let f = frame.f;
    let mut owners: BTreeMap<Slot, Owner> = BTreeMap::new();
    let mut produced: BTreeMap<Id, Tag> = BTreeMap::new();
    let choices = frame
        .turns
        .iter()
        .filter_map(|t| match t.input {
            Input::From(k) => Some((k, t)),
            _ => None,
        })
        .collect::<BTreeMap<_, _>>();
    for (id, e) in frame.events.iter().enumerate() {
        let tag = |input: &Input| match input {
            Input::From(k) => produced.get(k).cloned().unwrap_or_else(Tag::unknown),
            _ => Tag::unknown(),
        };
        match &e.action {
            Enter { slot }
            | Write {
                target: Place { slot, .. },
                ..
            } => {
                let mut value = Tag::unknown();
                if let Write { target, input, .. } = &e.action {
                    if target.token != f.bindings[*slot].token {
                        plans[*slot].arrive(Some(target.token.start), way, owners.remove(slot));
                    }
                    value = tag(input);
                }
                owners.insert(
                    *slot,
                    Owner {
                        receipt: id,
                        tag: value,
                        init: plans[*slot].tracked.clone(),
                        absent: BTreeSet::new(),
                        taken: BTreeSet::new(),
                    },
                );
            }
            Build {
                shape:
                    Shape {
                        constructor: Constructor::Variant { index, .. },
                        ..
                    },
                ..
            } => {
                produced.insert(id, Tag::One(*index));
            }
            Save { input, .. } => {
                produced.insert(id, tag(input));
            }
            Read {
                source,
                field,
                mode,
                ..
            } => {
                let slot = source.slot;
                let Some(owner) = owners.get_mut(&slot) else {
                    continue;
                };
                let members = f.bindings[slot].owned();
                if *mode == Mode::Discriminant {
                    owner.tag = Tag::after(choices.get(&id).ok_or(Error::Choices)?)?;
                    for &i in &plans[slot].tracked {
                        if !owner.tag.allows(members[i].path[0]) {
                            owner.init.remove(&i);
                            owner.absent.insert(i);
                        }
                    }
                } else if let Some(part) = field {
                    if *mode == Mode::Move && !plans[slot].tracked.is_empty() {
                        owner.tag = Tag::One(part.path[0]);
                        for i in members.subtree(Some(part.index)) {
                            owner.taken.insert(i);
                            if plans[slot].tracked.contains(&i) {
                                owner.init.remove(&i);
                                owner.absent.insert(i);
                            }
                        }
                    }
                } else {
                    produced.insert(id, owner.tag.clone());
                    if *mode == Mode::Move {
                        owners.remove(&slot);
                    }
                }
            }
            Borrow {
                source,
                field,
                access,
                ..
            } if access.kind != BorrowKind::Shared && !access.through => {
                let slot = source.slot;
                let Some(owner) = owners.get_mut(&slot) else {
                    continue;
                };
                if field.is_none() {
                    owner.tag = Tag::unknown();
                }
                // A possible mutation can re-enable initialization.
                // It never proves that an absent path is now present.
                let selected = field.as_ref().map(|p| p.index);
                for &i in &plans[slot].tracked {
                    if f.bindings[slot].members.contains_path(selected, i) {
                        owner.init.insert(i);
                    }
                }
            }
            _ => (),
        }
    }
    for &s in frame.closes.iter().flat_map(|c| &c.slots) {
        plans[s].arrive(None, way, owners.remove(&s));
    }
    Ok(())
}

pub(super) fn settle(f: &Function, frames: &mut [(Vec<Choice>, Frame<'_>)]) -> Check<()> {
    if !f.bindings.iter().any(|b| b.owned().sum()) {
        return Ok(());
    }
    let mut plans = f
        .bindings
        .iter()
        .map(|_| Plan::default())
        .collect::<Vec<_>>();
    // Only moves can create a downcast path in the drop forest.
    // A path ends before the first component without glue.
    for (_, frame) in &*frames {
        for e in &frame.events {
            let Some((p, m)) = e.action.field_change() else {
                continue;
            };
            let b = &f.bindings[p.slot];
            if !b.owned().sum() || !b.ty.needs_drop() {
                continue;
            }
            let mut at = Some(m.index);
            while let Some(i) = at {
                if b.members[i].transfer.is_none() || b.members[i].drops() {
                    plans[p.slot].tracked.insert(i);
                }
                at = b.members.parent_of(i);
            }
        }
    }
    let mut charges = frames.iter().map(|_| BTreeMap::new()).collect::<Vec<_>>();
    for (way, (_, frame)) in frames.iter().enumerate() {
        trace(frame, way, &mut plans)?
    }
    for (s, plan) in plans.iter().enumerate() {
        if !plan.tracked.is_empty() {
            plan.resolve(&f.bindings[s].members, &mut charges)?;
        }
    }
    for ((_, frame), tables) in frames.iter_mut().zip(charges) {
        // Only the chosen variant can have a balance after a move.
        // The edit cuts still have the unrefined checking bits.
        for (s, fields) in frame.fields.iter_mut().enumerate() {
            let members = f.bindings[s].owned();
            if members.sum() && matches!(frame.slots[s], State::Partial(_)) {
                let case = fields
                    .iter()
                    .position(|s| matches!(s, State::Moved(_)))
                    .ok_or(Error::Choices)?;
                for (m, state) in members.iter().zip(fields) {
                    if m.path[0] != members[case].path[0] {
                        *state = State::Empty;
                    }
                }
            }
        }
        numbers::finalize(frame, tables)?;
    }
    Ok(())
}
