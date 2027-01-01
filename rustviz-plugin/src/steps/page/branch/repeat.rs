//! The same factorization as a choice, with different continuations.
//! The test includes arrivals from both the prologue and the body.
//! Only the skip continues below the loop.
use super::*;
use crate::steps::loops::Syntax;

pub(in crate::steps::page) struct Repeat {
    pub keyword: Site,
    pub brace: Site,
    pub row: usize,
    pub returning: Ways,
    pub start: Vec<Brush>,
    pub test: Trail,
    pub body: Trail,
    pub leave: Trail,
}

impl Fold {
    pub(super) fn repeated(
        &mut self,
        visits: &mut [Visit<'_>],
        f: &Function,
        file: &File,
        s: &Syntax,
    ) -> Trail {
        let (mut incoming, mut heads): (Vec<_>, Vec<_>) = visits
            .iter_mut()
            .partition(|v| v.h.piece.as_ref().unwrap().from.is_none());
        let mut root = self.trail(&mut incoming, f, file);
        let mut start = vec![Brush::Full; f.parameters];
        for v in &mut heads {
            let p = v.h.piece.as_ref().unwrap();
            let first = &p.cuts[0].gap;
            for (&slot, a) in first.active.iter().zip(&first.slots) {
                let ink = match a.state {
                    State::Full(_) if f.bindings[slot].mutable => Brush::Full,
                    State::Full(_) => Brush::Double,
                    _ => Brush::Missing,
                };
                v.strokes[slot] = Some(ink);
                start[slot] = start[slot].meet(ink);
            }
            // The two sentinels delimit the test, its selected arm
            // and the continuation. There is no common join.
            let boundary = v
                .steps
                .iter()
                .position(|n| matches!(n,Next::Open(t,_) if t.test==s.test))
                .unwrap();
            v.steps[boundary] = Next::Join;
            let last = v
                .steps
                .iter()
                .rposition(|n| matches!(n, Next::Join))
                .unwrap();
            debug_assert!(last > boundary);
            v.steps.remove(last);
        }
        let returning = heads
            .iter()
            .filter(|v| v.h.piece.as_ref().unwrap().back)
            .fold(0, |bits, v| bits | v.bit);
        let test = self.trail(&mut heads, f, file);
        let (mut enter, mut skip): (Vec<_>, Vec<_>) = heads
            .into_iter()
            .partition(|v| v.h.piece.as_ref().unwrap().to.is_some());
        let body = self.trail(&mut enter, f, file);
        let leave = self.trail(&mut skip, f, file);
        let brace = Site {
            first: s.body.last,
            start: s.body.end - 1,
            ..s.body
        };
        for strip in [&test, &body, &leave] {
            for (&slot, &width) in &strip.widths {
                let n = root.widths.entry(slot).or_default();
                *n = (*n).max(width);
            }
        }
        root.stages.push(Stage::Repeat(Box::new(Repeat {
            keyword: s.keyword,
            brace,
            row: s.test.last,
            start,
            test,
            body,
            leave,
            returning,
        })));
        root
    }
}

// Each cut carries the whole set of counterexamples for its spelling.
// The state above is still the conclusion over all its arrivals.
pub(super) fn qualify(
    file: &File,
    s: &Syntax,
    h: &History,
    k: usize,
    slot: Slot,
    name: &str,
    mut word: Word,
) -> Word {
    use crate::steps::{
        loops::{Demand, Leg},
        words::NextNeed,
    };
    let p = h.piece.as_ref().unwrap();
    let g = &h.gaps[k];
    let b = p
        .cuts
        .iter()
        .find(|b| b.gap.first <= g.first && g.last <= b.gap.last)
        .unwrap();
    let Some(witnesses) = b.failures.get(&slot) else {
        return word;
    };
    if let Claim::AtBreak(Line::Joined(Join::Unavailable { earlier, .. }, _), _) = &mut word.claim {
        *earlier = p.to.is_some()
            && p.from.is_some()
            && witnesses
                .iter()
                .all(|w| w.needed == Demand::Edit && w.route.contains(&Leg::Back));
        if *earlier {
            word = word.also(s.keyword);
        }
        return word;
    }
    let Some(w) = witnesses.iter().find(|w| w.lost == Demand::Edit) else {
        return word;
    };
    let later = w.route.contains(&Leg::Back);
    let need = match w.needed {
        Demand::Edit => NextNeed::SameMove,
        Demand::Written(byte) => {
            let t = s
                .actions
                .iter()
                .find(|a| a.variable.start == byte)
                .expect("next use");
            word = word.also(t.helper).also(t.variable);
            NextNeed::Call {
                function: describe::path(file, t.helper),
                line: t.variable.first,
                later,
            }
        }
    };
    if later {
        let brace = Site {
            first: s.body.last,
            start: s.body.end - 1,
            ..s.body
        };
        word = word.also(brace).also(s.keyword);
    }
    let Claim::AtBreak(state, allowed) = word.claim else {
        unreachable!()
    };
    word.claim = Claim::CannotMove {
        state: Box::new(state),
        allowed,
        name: name.into(),
        need,
    };
    word
}

// Between operations a faded line has an occupant, but offers no edit.
// A dot and a control boundary at the same row are different stops.
// At a Boolean test the read preserves the occupancy on both arms.
#[derive(Default)]
pub(super) struct Holdings(BTreeMap<(Slot, Option<Fact>), States>);

impl Holdings {
    pub(super) fn arrival(&mut self, h: &History) {
        let Some(p) = &h.piece else { return };
        if p.from.is_some() {
            let g = &p.cuts[0].gap;
            for (&s, a) in g.active.iter().zip(&g.slots) {
                self.0.entry((s, None)).or_default().add(h, a.state);
            }
        }
    }

    pub(super) fn after(&mut self, h: &History, d: &Dot, k: Id) {
        use history::Mode;
        let s = d.slot;
        let occupant = h.events[..=k]
            .iter()
            .enumerate()
            .rev()
            .find_map(|(id, e)| match e.action {
                Action::Read {
                    source,
                    mode: Mode::Move,
                    ..
                } if source.slot == s => Some(State::Moved(id)),
                Action::Enter { slot } if slot == s => Some(State::Full(id)),
                Action::Write { target, .. } if target.slot == s => Some(State::Full(id)),
                _ => None,
            })
            .expect("active argument");
        self.0
            .entry((s, Some(d.payment())))
            .or_default()
            .add(h, occupant);
    }

    pub(super) fn words(self, f: &Function) -> BTreeMap<(Slot, Option<Fact>), Word> {
        self.0
            .into_iter()
            .map(|(key, states)| {
                let s = key.0;
                let b = &f.bindings[s];
                let claim = if states.losses.is_empty() {
                    Claim::Occupant(b.label.clone(), b.ty.clone())
                } else {
                    Claim::PriorMove {
                        name: b.label.clone(),
                        lines: states.dates(),
                        possible: states.full,
                    }
                };
                let w = Word::new(Fact::State(s), claim, b.token);
                (key, states.losses.values().fold(w, |w, &t| w.also(t)))
            })
            .collect()
    }
}
