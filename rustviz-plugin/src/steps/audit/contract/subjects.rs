//! A discriminant test owes the whole anonymous enum. Recover its
//! column from the tested input on every visit, including the ones
//! on which one or more preceding calls have different suppliers.
use super::*;

#[derive(PartialEq, Eq)]
pub(in crate::steps::audit) struct Tested {
    pub(in crate::steps::audit) slot: Option<Slot>,
    pub(in crate::steps::audit) choice: Site,
    pub(in crate::steps::audit) split: bool,
    path: Site,
    call: String,
    kind: Kind,
    control: Site,
    pattern: Option<Site>,
}

pub(in crate::steps::audit) fn subjects(
    file: &File,
    grid: &Grid,
    m: &Member<'_>,
    first: Slot,
) -> Result<Vec<Tested>> {
    let mut expected = BTreeMap::new();
    for h in &m.visits {
        for t in &h.turns {
            let Input::From(i) = t.input else { continue };
            let Action::Call {
                path, ref result, ..
            } = h.events[i].action
            else {
                continue;
            };
            if scalar(result) {
                continue;
            }
            let fork = &t.fork;
            let choice = fork.extent;
            let (keyword, pattern) = match fork.arms[0].label {
                Label::Let {
                    pattern,
                    selector: Selector::Variant(_),
                } => ("if", Some(pattern)),
                Label::Case {
                    selector: Selector::Variant(_),
                    ..
                } => ("match", None),
                _ => bail!("variant test expected"),
            };
            ensure!(
                i + 2 == t.start
                    && matches!(result, Kind::Value(Ground::Whole(_)))
                    && h.events[i].row == end_row(file, fork.test, path.start)?
                    && fork.test.start <= path.start
                    && path.end <= fork.test.end,
                "wrong temporary in test"
            );
            let subject = Tested {
                slot: None,
                choice,
                split: pattern.is_some(),
                path,
                call: spelling(fragment(file, path).context("tested callee")?, m.f),
                kind: result.clone(),
                control: grid.control(file, choice.start, fork.test.start, keyword)?,
                pattern,
            };
            if let Some(prev) = expected.get(&choice.start) {
                ensure!(&subject == prev, "different tested values");
            } else {
                expected.insert(choice.start, subject);
            }
        }
    }
    let mut next = first;
    for t in expected.values_mut() {
        if drops(&t.kind) {
            t.slot = Some(next);
            next += 1;
        }
    }
    Ok(expected.into_values().collect())
}

impl Tested {
    fn keyword(&self) -> &'static str {
        if self.split {
            "if let"
        } else {
            "match"
        }
    }

    pub(super) fn column(&self, i: usize) -> Column {
        let mut label = format!("{} result", self.call);
        if i != 0 {
            label.push_str(&crate::steps::words::number(i + 1));
        }
        let title = Sentence::at(
            Fact::TestColumn(self.choice.start),
            Claim::TestColumn {
                call: self.call.clone(),
                keyword: self.keyword(),
            },
            self.path,
        )
        .to(Some(self.control));
        Column {
            kind: self.kind.clone(),
            label,
            title: vec![title],
            scope: None,
            unsettled: vec![],
            intervals: vec![],
            shadows: vec![],
            changes: vec![],
            full: Access::Waiting,
        }
    }

    pub(super) fn require(
        &self,
        c: &mut Contract,
        h: &Facts<'_>,
        file: &File,
        grid: &Grid,
        n: usize,
    ) -> Result<()> {
        let t = &h.turns[n];
        let Input::From(i) = t.input else {
            bail!("no input")
        };
        let row = h.events[i].row;
        let word = Sentence::event(
            i,
            Claim::Tested {
                call: self.call.clone(),
                ty: self.kind.clone(),
                keyword: self.keyword(),
            },
            self.path,
        )
        .to(Some(self.pattern.unwrap_or(self.control)));
        let Some(slot) = self.slot else {
            ensure!(
                !drops(&self.kind)
                    && c.free
                        .insert(
                            i,
                            FreeSign {
                                call: i,
                                row,
                                consumer: None,
                                word
                            }
                        )
                        .is_none(),
                "wrong temporary sign"
            );
            return Ok(());
        };
        let transfer = Transfer {
            row,
            from: Subject::Call(i),
            to: Subject::Slot(slot),
            moves: true,
            word: word.clone(),
            sign: vec![word.clone()],
        };
        ensure!(c.transfers.insert(i, transfer).is_none(), "reused test");
        let col = &mut c.columns[slot];
        ensure!(col.changes.is_empty(), "reused temporary");
        col.add(i, row, word, Access::Waiting);

        // An if let requires a private end in the selected alternative,
        // even with no written else. A match requires one common end.
        let (at, boundary, leg) = if self.split {
            ensure!(t.start < t.end && t.arm < 2, "missing private drop");
            let at = if t.arm == 0 {
                let drop = (t.start..t.end)
                    .find(|&k| {
                        matches!(
                            h.events[k].action,Action::Drop {value,..} if value == i
                        )
                    })
                    .context("surviving subject")?;
                ensure!(
                    h.events[drop + 1..t.end]
                        .iter()
                        .all(|e| matches!(e.action,Action::EndTemporary {value,..} if value < i)),
                    "late action in success block"
                );
                drop
            } else {
                t.start
            };
            (
                at,
                t.fork.arms[0].body.context("missing success block")?,
                Some(t.arm),
            )
        } else {
            let scope = h
                .closes
                .iter()
                .flat_map(|b| &b.statements)
                .find(|s| {
                    s.start == self.choice.start
                        && self.choice.end < s.end
                        && fragment(file, **s).is_some_and(|s| s.starts_with('('))
                })
                .copied()
                .unwrap_or(self.choice);
            (t.end, scope, None)
        };
        let event = h.events.get(at).context("missing temporary drop")?;
        ensure!(
            matches!(event.action,Action::Drop{value,cause:Cause::Test{turn,completed}} if
            value==i && n==turn && completed==boundary)
                && event.row == boundary.last,
            "wrong temporary end"
        );
        let last = match fragment(file, boundary)
            .context("temporary end")?
            .as_bytes()
            .last()
        {
            Some(b'}') => "}",
            Some(b';') if !self.split => ";",
            Some(b')') if !self.split => ")",
            _ => bail!("wrong end token"),
        };
        let mut end = Sentence::at(
            Fact::TestEnd(self.path.start, leg),
            Claim::TestEnd(self.call.clone()),
            self.path,
        )
        .to(Some(end_token(file, boundary, last)?));
        if leg == Some(1) {
            end = end.to(Some(arm_label(file, grid, &t.fork, t.arm)?.1));
        }
        col.close(at, event.row, vec![end], Some(at));
        Ok(())
    }
}
