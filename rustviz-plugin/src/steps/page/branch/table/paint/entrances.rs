//! One incoming state for each arm. In an ordinary independent
//! choice every arm sees the same meet. A test settled by an
//! earlier operand can select a proper subset of those arrivals.
use super::*;

impl Page<'_, '_> {
    fn on(&self, mask: Ways, slot: Slot) -> Option<Brush> {
        self.strokes
            .iter()
            .enumerate()
            .filter_map(|(v, state)| {
                if mask & (1 << v) != 0 {
                    state[slot]
                } else {
                    None
                }
            })
            .reduce(Brush::meet)
    }

    pub(super) fn choice(
        &mut self,
        file: &File,
        out: &mut Trail,
        span: position::Span,
    ) -> Result<()> {
        let t = self.table;
        let switch = &t.structure.forks[&span];
        let fork = t.fork(switch.split)?.clone();
        let visits = switch
            .entrances
            .iter()
            .map(|&d| t.crossing(d))
            .collect::<Vec<_>>();
        let mut incoming = vec![BTreeMap::new(); visits.len()];
        let mut prior = BTreeSet::new();
        for slot in 0..self.strokes[0].len() {
            let before = visits
                .iter()
                .map(|&on| self.on(on, slot))
                .collect::<Vec<_>>();
            if before.iter().all(Option::is_some) {
                prior.insert(slot);
                if before.iter().any(|b| *b != before[0]) {
                    for (leg, brush) in incoming.iter_mut().zip(before) {
                        leg.insert(slot, brush.unwrap());
                    }
                }
            } else {
                ensure!(
                    before.iter().all(Option::is_none),
                    "partial scope before fork"
                );
            }
        }

        let mut arms = Vec::new();
        let mut split = BTreeSet::new();
        for (i, initial) in incoming.into_iter().enumerate() {
            let mut arm = self.trail(&t.structure.arms[&(span, i)], visits[i], file)?;
            arm.incoming = initial;
            for (&s, &width) in &arm.widths {
                let before = if let Some(b) = self.f.bindings.get(s) {
                    b.token.start < fork.extent.start
                } else {
                    prior.contains(&s)
                        || t.labels
                            .columns
                            .get(s - self.f.bindings.len())
                            .is_some_and(|p| p.choice.start <= fork.extent.start)
                };
                if before {
                    split.insert(s);
                } else {
                    out.widths.insert(s, width);
                }
            }
            arms.push(arm);
        }
        // A non-inline question has no moment of its own. Its
        // support still needs a visible place in the picture.
        let inside = (switch.split + 1, 0)..(switch.joined, 0);
        if matches!(fork.arms[0].label, history::Label::Right(_))
            && arms.iter().all(|arm| arm.stages.is_empty())
            && t.questions.0.range(inside).next().is_none()
        {
            return Ok(());
        }
        for (i, arm) in arms.iter().enumerate() {
            split.extend(arm.incoming.keys().copied());
            self.body_rows(file, &fork.arms[i], arm.ways);
            let (claim, token) = entrance(file, &fork, i);
            self.legs.insert(
                arm.ways,
                Arm {
                    word: Word::new(Fact::Way(fork.test.start, i), claim, token),
                    body: fork.arms[i].body,
                },
            );
        }
        for &s in &split {
            let sum = arms
                .iter()
                .map(|a| a.widths.get(&s).copied().unwrap_or(1))
                .sum();
            let width = out.widths.entry(s).or_default();
            *width = (*width).max(sum);
        }
        let bare = split
            .iter()
            .all(|&s| prior.contains(&s) && self.on(out.ways, s).is_none());
        out.stages.push(Stage::Split {
            fork,
            bare,
            slots: split.into_iter().collect(),
            arms,
        });
        Ok(())
    }
}
