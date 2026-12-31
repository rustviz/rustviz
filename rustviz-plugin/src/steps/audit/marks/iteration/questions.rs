//! The stroke answers only the short borrows. Read the proposed
//! move and assignment separately, on exactly the same newline.
use super::*;

impl Reader<'_, '_> {
    fn connector(&mut self, slot: usize, from: Px, to: Px) -> Result<()> {
        ensure!(from <= to, "rail crosses another control interval");
        if from == to {
            return Ok(());
        }
        let mut rail = self.next("connector")?;
        rail.tag.expect("pointer-events", "none")?;
        self.subject(&mut rail, Subject::Slot(slot))?;
        stroke(rail, self.x[slot], from, to, Access::Control)
    }

    fn refusal(&self, q: &Question, moving: bool) -> Result<(String, Vec<Site>)> {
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
            let date = self.grid.visible(site.first);
            let mut links = vec![site];
            let tense = if present { "may have moved" } else { "moved" };
            let mut where_ = "";
            if q.at == Point::After {
                where_ = " in the loop";
                links.push(s.keyword);
            } else if loss.age == Age::Earlier {
                ensure!(
                    q.failures.iter().all(|f| f.route.contains(&Leg::Back)),
                    "no earlier trip"
                );
                where_ = " in an earlier iteration";
                links.push(s.keyword);
            }
            let action = if moving { "move" } else { "use" };
            return Ok((
                format!("{name} {tense} on L{date}{where_}, so you can't {action} {name} here."),
                links,
            ));
        }
        ensure!(moving && q.failures.len() == 1, "unsupported refusal");
        let why = q.failures.first().context("missing reason")?;
        ensure!(why.lost == Demand::Edit, "wrong origin");
        let later = why.route.contains(&Leg::Back);
        if why.needed == Demand::Edit {
            ensure!(
                later && why.when == Arrival::Again && matches!(q.at, Point::Body(_)),
                "no return to the insertion"
            );
            return Ok((format!("You can't move {name} here. Rust checks a path back to this move in a later iteration with no new value for {name}."),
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
        let number = self.grid.visible(t.variable.first);
        if later {
            Ok((format!("A later iteration can use {name} in {callee} on L{number}. You can't move {name} here."),
                vec![t.helper,t.variable,end(s.body),s.keyword]))
        } else {
            Ok((
                format!("Moving {name} here would break {callee}({name}) on L{number}."),
                vec![t.helper, t.variable],
            ))
        }
    }

    fn cells(&mut self, q: &Question, n: Newline, y: Px) -> Result<()> {
        let name = self.labels[1];
        let token = self.program.names[1].token;
        let width = self.table.iter().sum::<Px>() / 2;
        for (i, (kind, verb)) in [("move", "Move"), ("assign", "Assign")]
            .into_iter()
            .enumerate()
        {
            let allowed = q.cases.iter().all(|c| {
                if i == 0 {
                    c.slots[1].take == Some(true)
                } else {
                    c.slots[1].assign
                }
            });
            let (sentence, sites) = if i == 1 {
                ensure!(allowed, "mutable parameter");
                (format!("You can assign to {name} here."), vec![token])
            } else if allowed {
                ensure!(q.failures.is_empty(), "lost cause");
                (format!("You can move {name} here."), vec![token])
            } else {
                self.refusal(q, true)?
            };
            let mut cell = self.claim(
                kind,
                Some(Subject::Slot(1)),
                (n.row - 1, n.row),
                Fact::Gap(n.byte, 1),
                &sentence,
                &sites,
            )?;
            cell.tag.expect("data-rv-gap", n.byte.to_string())?;
            cell.tag.finish()?;
            let [rect, title, value] = children(cell.el)?;
            let left = self.x[1] + 112 + width * i as Px;
            ensure!(
                width >= 16 * name.width() as Px + 112,
                "edit text collision"
            );
            leaf(
                rect,
                "rect",
                &[
                    ("x", &(left + 2).to_string()),
                    ("y", &(y - 12).to_string()),
                    ("width", &(width - 8).to_string()),
                    ("height", "24"),
                    ("rx", "5"),
                    ("fill", "var(--rv-bg)"),
                    (
                        "stroke",
                        if allowed {
                            "var(--rv-struct-stroke)"
                        } else {
                            "var(--rv-code)"
                        },
                    ),
                ],
            )?;
            self.label(
                title,
                left + 12,
                y + 4,
                &format!("{verb} {name}"),
                "font-size:12px",
                false,
            )?;
            self.label(
                value,
                left + width - 16,
                y + 4,
                if allowed { "Yes" } else { "No" },
                "font-size:12px;font-weight:bold",
                true,
            )?;
        }
        Ok(())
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
                let shared = q.cases.iter().all(|c| c.slots[slot].read);
                let exclusive = q.cases.iter().all(|c| c.slots[slot].exclusive);
                let name = self.labels[slot];
                let token = self.program.names[slot].token;
                let (claim,sites,access) = match (slot,shared,exclusive) {
                    (0,true,false) if q.cases.iter().all(|c| !c.slots[0].assign && c.slots[0].take.is_none())
                        => (format!("You can read or copy {name}. {name} isn't mut, so you can't borrow it mutably or assign to it."),vec![token],Access::Read),
                    (1,true,true) => (format!("You can read {name} here or borrow it mutably."),vec![token],Access::ReadWrite),
                    (1,false,false) => {
                        let (text,sites) = self.refusal(q,false)?;
                        (text,sites,Access::None)
                    }
                    _ => bail!("unaccounted permissions"),
                };
                let mut m = self.claim(
                    "line",
                    Some(Subject::Slot(slot)),
                    (n.row - 1, n.row),
                    Fact::Gap(n.byte, slot),
                    &claim,
                    &sites,
                )?;
                m.tag.expect("data-rv-gap", n.byte.to_string())?;
                segment(
                    m.el,
                    m.tag,
                    Some([(x, top + 9), (x, bottom - 9)]),
                    (x, top),
                    (x, bottom),
                    access,
                )?;
                if slot == 1 {
                    self.cells(q, n, (top + bottom) / 2)?;
                }
            }
            self.connector(slot, cursor[0], self.dates.arrivals)?;
            self.connector(slot, self.dates.arrivals, self.dates.test)?;
            self.connector(slot, cursor[1], self.dates.back)?;
            self.connector(slot, cursor[2], self.dates.close[slot])?;
        }
        Ok(())
    }
}
