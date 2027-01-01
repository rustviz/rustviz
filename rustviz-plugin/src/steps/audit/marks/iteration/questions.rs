//! The stroke answers only the short borrows. Read the proposed
//! move and assignment separately, on exactly the same newline.
use super::*;

impl<'doc> Reader<'_, 'doc> {
    fn connector(&mut self, slot: usize, from: Px, to: Px) -> Result<()> {
        ensure!(from <= to, "rail crosses another control interval");
        if from == to {
            return Ok(());
        }
        let d = &self.dates;
        let (word, site) = if to == d.test {
            ensure!(from == d.arrivals, "wrong loop test connection");
            (
                "Rust checks a path into the body and a path out of the loop.",
                self.program.syntax.keyword,
            )
        } else {
            (
                "RustViz offers no edit on this part of the line.",
                self.program.names[slot].token,
            )
        };
        let mut stops = if slot == 0 {
            vec![d.read]
        } else {
            d.actions.iter().map(|&(_, y)| y).collect()
        };
        stops.retain(|&at| from < at && at < to);
        stops.push(to);
        let x = self.x[slot];
        let mut y = from;
        for stop in stops {
            ensure!(stop - y >= 36, "overlapping control hits");
            let mut m = self.claim(
                "between",
                Some(Subject::Slot(slot)),
                (self.grid.row(y), self.grid.row(stop)),
                Fact::At(site.start),
                word,
                &[site],
            )?;
            m.tag.expect("opacity", "0.42")?;
            segment(
                m.el,
                m.tag,
                Some([(x, y + 9), (x, stop - 9)]),
                (x, y),
                (x, stop),
                Access::Control,
                true,
            )?;
            y = stop;
        }
        Ok(())
    }

    fn refusal(&self, q: &Question) -> Result<(String, Vec<Site>)> {
        let s = &self.program.syntax;
        let name = self.labels[1];
        let mut losses = BTreeSet::new();
        let mut present = false;
        for case in &q.cases {
            match case.visit.value {
                Holding::Own(_) => present = true,
                Holding::Lost(loss) => {
                    losses.insert(loss);
                }
            }
        }
        if let Some(&loss) = losses.first() {
            ensure!(
                losses.len() == 1
                    && q.failures
                        .iter()
                        .all(|f| f.lost == Demand::Written(loss.site) && f.needed == Demand::Edit),
                "missing input and failure disagree"
            );
            let site = self.source(loss)?;
            let date = site.first;
            let mut links = vec![site];
            let tense = if present { "may have moved" } else { "moved" };
            let mut where_ = "";
            if q.at == Point::After {
                where_ = " in the loop";
                links.push(s.keyword);
            } else if loss.age == Age::Earlier {
                ensure!(
                    q.failures.iter().all(|f| f.route.contains(&Leg::Back)),
                    "no earlier iteration"
                );
                where_ = " in an earlier iteration";
                links.push(s.keyword);
            }
            return Ok((
                format!("{name} {tense} on L{date}{where_}. You can't read, borrow or move {name} here."),
                links,
            ));
        }
        ensure!(q.failures.len() == 1, "unsupported refusal");
        let why = q.failures.first().context("missing reason")?;
        ensure!(why.lost == Demand::Edit, "wrong origin");
        let later = why.route.contains(&Leg::Back);
        if later {
            ensure!(
                why.route == [Leg::Back, Leg::Enter] && why.when == Arrival::Again,
                "not the next iteration"
            );
        }
        if why.needed == Demand::Edit {
            ensure!(
                later && why.when == Arrival::Again && matches!(q.at, Point::Body(_)),
                "no return to the insertion"
            );
            return Ok((format!("You can't move {name} here. Rust checks a path back to this move in the next iteration with no new value for {name}."),
                vec![self.program.names[1].token,end(s.body),s.keyword]));
        }
        let t = s
            .actions
            .iter()
            .find(|item| {
                Demand::Written(item.variable.start) == why.needed && item.kind == Operation::Take
            })
            .context("missing later input")?;
        let callee = &self.helpers[&t.helper.start];
        let number = t.variable.first;
        if later {
            Ok((format!("You can't move {name} here. Rust checks a path where {callee}({name}) on L{number} needs it in the next iteration."),
                vec![t.helper,t.variable,end(s.body),s.keyword]))
        } else {
            Ok((
                format!("Moving {name} here would break {callee}({name}) on L{number}."),
                vec![t.helper, t.variable],
            ))
        }
    }

    fn permission(
        &mut self,
        q: &Question,
        n: Newline,
        slot: usize,
    ) -> Result<(Mark<'doc>, Access)> {
        let (name, token) = (self.labels[slot], self.program.names[slot].token);
        let shared = q.cases.iter().all(|c| c.slots[slot].read);
        let exclusive = q.cases.iter().all(|c| c.slots[slot].exclusive);
        let mut claims = vec![];
        let access = if slot == 0 {
            ensure!(
                shared
                    && !exclusive
                    && q.cases
                        .iter()
                        .all(|c| !c.slots[0].assign && c.slots[0].take.is_none()),
                "invalid bool answers"
            );
            claims.push((format!("You can read or copy {name}. {name} isn't mut, so you can't borrow it mutably or assign to it."),vec![token]));
            Access::Read
        } else {
            let take = q.cases.iter().all(|c| c.slots[1].take == Some(true));
            ensure!(
                q.cases.iter().all(|c| c.slots[1].assign)
                    && shared == exclusive
                    && take == q.failures.is_empty()
                    && (!take || shared),
                "invalid String answers"
            );
            if take {
                claims.push((
                    format!(
                        "You can read {name}, borrow it mutably, move it or assign to it here."
                    ),
                    vec![token],
                ));
            } else {
                if shared {
                    claims.push((
                        format!("You can read {name} here or borrow it mutably."),
                        vec![token],
                    ));
                }
                claims.push(self.refusal(q)?);
                claims.push((format!("You can assign to {name} here."), vec![token]));
            }
            if shared {
                Access::ReadWrite
            } else {
                Access::None
            }
        };
        let mut mark = self.next("line")?;
        self.subject(&mut mark, Subject::Slot(slot))?;
        mark.dates(n.row - 1, n.row)?;
        mark.caption()?.linked(
            self.grid,
            Fact::Gap(n.byte, slot),
            claims
                .iter()
                .map(|(text, sites)| (text.as_str(), sites.as_slice())),
        )?;
        mark.tag.expect("data-rv-gap", n.byte.to_string())?;
        Ok((mark, access))
    }

    pub(super) fn questions(&mut self) -> Result<()> {
        let h = self.history;
        for slot in 0..2 {
            let x = self.x[slot];
            let mut cursor = [self.dates.args[slot], self.dates.test, self.dates.after];
            for &n in &h.newlines {
                let Boundary::Gap(point) = n.at else { continue };
                let q = h
                    .questions
                    .iter()
                    .find(|q| q.at == point)
                    .context("missing question")?;
                let k = match point {
                    Point::Before => 0,
                    Point::Body(_) => 1,
                    Point::After => 2,
                    _ => bail!("question on the route back"),
                };
                let (top, bottom) = (self.grid.last(n.row - 1), self.grid.first(n.row));
                ensure!(bottom - top >= 54, "overlapping hits");
                self.connector(slot, cursor[k], top)?;
                cursor[k] = bottom;
                let (m, access) = self.permission(q, n, slot)?;
                segment(
                    m.el,
                    m.tag,
                    Some([(x, top + 9), (x, bottom - 9)]),
                    (x, top),
                    (x, bottom),
                    access,
                    true,
                )?;
            }
            self.connector(slot, cursor[0], self.dates.arrivals)?;
            self.connector(slot, self.dates.arrivals, self.dates.test)?;
            self.connector(slot, cursor[1], self.dates.back)?;
            self.connector(slot, cursor[2], self.dates.close[slot])?;
        }
        Ok(())
    }
}
