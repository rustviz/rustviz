//! Follow the same two labelled alternatives in both columns. A
//! surviving hit outline alone is insufficient to carry an edge.
use super::*;

const SHORT: &str = "font-size:12px";

impl Reader<'_, '_> {
    pub(super) fn ports(&mut self) -> Result<()> {
        let s = &self.program.syntax;
        let r = s.test.first;
        let last = s.body.last;
        let (y, read, test, back, after) = (
            self.dates.arrivals,
            self.dates.read,
            self.dates.test,
            self.dates.back,
            self.dates.after,
        );
        ensure!(
            read - y == 36 && test - read == 36 && back - test >= 36 && after - back == 36,
            "control order"
        );
        for slot in 0..2 {
            let x = self.x[slot];
            let column = Some(Subject::Slot(slot));
            let name = self.labels[slot];
            let title = format!("The first test receives {name} from the caller.");
            let mut entry = self.claim(
                "leg",
                column,
                (r, r),
                Fact::Way(s.keyword.start, 0),
                &title,
                &[self.program.names[slot].token, s.keyword],
            )?;
            entry.tag.expect("data-rv-ways", "1")?;
            entry.tag.finish()?;
            let [label] = children(entry.el)?;
            self.label(label, x - 10, y + 4, "Entry", SHORT, true)?;

            let mut again = self.claim(
                "leg",
                column,
                (r, r),
                Fact::Way(s.keyword.start, 1),
                "Control returns here after the body. Rust checks both outcomes again.",
                &[end(s.body), s.keyword],
            )?;
            again.tag.expect("data-rv-ways", "2")?;
            again.tag.finish()?;
            let [head, label] = children(again.el)?;
            chevron(head, x + 9, y, 7)?;
            self.label(label, x + 22, y + 4, "Again 1", SHORT, false)?;
            let check = self.claim(
                "test",
                column,
                (r, r),
                Fact::At(s.test.start),
                "Rust checks both outcomes at each test, even when the value stays the same.",
                &[s.keyword, s.test],
            )?;
            check.tag.finish()?;
            let [label] = children(check.el)?;
            self.label(label, x + 10, read + 4, "Test 1", SHORT, false)?;
            if slot == 0 {
                let m = self.claim(
                    "dot",
                    column,
                    (r, r),
                    Fact::At(s.test.start),
                    &format!("The loop reads {name}. Reading a bool leaves it available."),
                    &[s.test],
                )?;
                m.tag.finish()?;
                ensure!(dot(m.el, x, None, false)? == read, "test read");
            }
            let enter = self.claim(
                "enter",
                column,
                (r, r),
                Fact::At(s.keyword.start),
                "Enter the body.",
                &[s.keyword],
            )?;
            enter.tag.finish()?;
            let [label] = children(enter.el)?;
            self.label(label, x - 10, test + 4, "Body", SHORT, true)?;

            let leave = self.claim(
                "leave",
                column,
                (r, last),
                Fact::At(s.keyword.start),
                "This way leads past the loop. It also covers zero iterations.",
                &[s.keyword, end(s.body)],
            )?;
            leave.tag.finish()?;
            let [hit, rail, head, label] = children(leave.el)?;
            let right = x + 92;
            let path = format!(
                "{x},{test} {right},{test} {right},{after} {},{after}",
                x + 6
            );
            leaf(
                hit,
                "polyline",
                &[("class", "hit"), ("stroke-width", "11"), ("points", &path)],
            )?;
            leaf(
                rail,
                "polyline",
                &[
                    ("stroke", "var(--ink)"),
                    ("fill", "none"),
                    ("stroke-width", "2"),
                    ("points", &path),
                ],
            )?;
            chevron(head, x + 6, after, 8)?;
            self.label(label, x + 28, test - 6, "Leave", SHORT, false)?;

            let m = self.claim(
                "back",
                column,
                (last, last),
                Fact::At(s.body.end - 1),
                "Back to Again 1. This carries control. No value changes hands.",
                &[end(s.body), s.keyword],
            )?;
            m.tag.finish()?;
            let [ring, label] = children(m.el)?;
            leaf(
                ring,
                "circle",
                &[
                    ("cx", &x.to_string()),
                    ("cy", &back.to_string()),
                    ("r", "5"),
                    ("stroke", "var(--ink)"),
                    ("stroke-width", "2"),
                    ("fill", "var(--rv-bg)"),
                ],
            )?;
            self.label(label, x + 10, back + 4, "Back to 1", SHORT, false)?;
            let m = self.claim(
                "after",
                column,
                (last, last),
                Fact::At(s.body.end - 1),
                "Only Leave continues below the loop.",
                &[s.keyword, end(s.body)],
            )?;
            m.tag.finish()?;
            let [label] = children(m.el)?;
            self.label(label, x - 10, after + 4, "After", SHORT, true)?;

            let mut fork = self.next("fork")?;
            self.subject(&mut fork, Subject::Slot(slot))?;
            fork.tag.expect("pointer-events", "none")?;
            fork.tag.expect("stroke", "var(--ink)")?;
            fork.tag.expect("stroke-width", "2")?;
            fork.tag.expect("fill", "var(--rv-bg)")?;
            fork.tag.finish()?;
            for (ring, cy) in children::<3>(fork.el)?.into_iter().zip([y, test, after]) {
                leaf(
                    ring,
                    "circle",
                    &[("cx", &x.to_string()), ("cy", &cy.to_string()), ("r", "5")],
                )?;
            }
        }
        Ok(())
    }

    pub(super) fn table(&mut self) -> Result<()> {
        let s = &self.program.syntax;
        let row = s.test.first;
        let width = self.table.iter().sum::<Px>();
        let left = self.x[1] + 112;
        let owner = self.labels[1];
        let ys = [self.dates.arrivals, self.dates.read, self.dates.test];
        for (i, y) in ys.into_iter().enumerate() {
            let (mark, values) = if i == 0 {
                let m = self.claim("summary",None,(row,row),Fact::At(s.keyword.start),
                    "Select Entry or Again to follow the old values. The edit answers must work for both.",
                    &[s.keyword,s.test])?;
                (
                    m,
                    [
                        format!("{owner} at test 1"),
                        "Body → Back".into(),
                        "Leave".into(),
                    ],
                )
            } else {
                let (from, word, about) = if i == 1 {
                    (Arrival::Entry, "Entry", "Entry comes from the caller.")
                } else {
                    (
                        Arrival::Again,
                        "Again",
                        "Again comes from the end of the body.",
                    )
                };
                let h = self.history;
                let port = |point, arrival| {
                    h.ports
                        .iter()
                        .find(|p| p.here.at == point && p.here.arrival == arrival)
                        .context("missing row")
                };
                let header = port(Point::Test, from)?;
                let mut links = vec![s.keyword];
                let desc = match header.here.value {
                    Holding::Own(o) => {
                        let site = self.source(o)?;
                        links.push(site);
                        if o.age == Age::Argument {
                            "caller".to_owned()
                        } else {
                            format!("set L{}", self.grid.visible(site.first))
                        }
                    }
                    Holding::Lost(o) => {
                        let site = self.source(o)?;
                        links.push(site);
                        format!("moved L{}", self.grid.visible(site.first))
                    }
                };
                let [yes, no] = &header.outgoing[..] else {
                    bail!("missing header outcome")
                };
                ensure!(
                    yes.step == Step::Enter { read: s.test.start }
                        && no.step == Step::Leave { read: s.test.start },
                    "dispatch"
                );
                let mut next = yes.next.as_ref();
                let mut list = vec![];
                for n in 0..=s.actions.len() {
                    let at = port(Point::Body(n), from)?;
                    ensure!(next == Some(&at.here), "mixed arrival in body");
                    let [e] = &at.outgoing[..] else {
                        bail!("ambiguous body")
                    };
                    next = e.next.as_ref();
                    if n == s.actions.len() {
                        ensure!(
                            e.step == Step::Back
                                && next == Some(&port(Point::Test, Arrival::Again)?.here),
                            "back destination"
                        );
                    } else {
                        links.push(s.actions[n].variable);
                        match e.step {
                            Step::Store { drop, .. } => {
                                if drop.is_some() {
                                    list.push("drop");
                                }
                                list.push("set");
                            }
                            Step::Take { .. } => list.push("move"),
                            _ => bail!("unexpected action"),
                        }
                    }
                }
                let close = port(Point::After, from)?;
                ensure!(
                    no.next.as_ref() == Some(&close.here),
                    "mixed arrival on Leave"
                );
                let [edge] = &close.outgoing[..] else {
                    bail!("closing continuation")
                };
                let Step::Close {
                    drop,
                    order: [1, 0],
                } = edge.step
                else {
                    bail!("closure order")
                };
                ensure!(edge.next.is_none(), "continuation after close");
                links.push(end(s.outer));
                let mut mark = self.claim("leg",None,(row,row),Fact::Way(s.keyword.start,i-1),
                    &format!("{about} The middle column follows the body. Leave shows whether a String is dropped at function close."),&links)?;
                mark.tag.expect("data-rv-ways", i.to_string())?;
                let body = if list.is_empty() {
                    "empty".into()
                } else {
                    list.join(", ")
                };
                let exit = if drop.is_some() { "drop" } else { "no drop" };
                (mark, [format!("{word} · {desc}"), body, exit.into()])
            };
            mark.tag.finish()?;
            // Adjacent edit boxes extend 12.5 px about a midpoint at
            // least 27 px away. Keep the entire selectable row clear.
            let [rect, one, two, three] = children(mark.el)?;
            leaf(
                rect,
                "rect",
                &[
                    ("x", &left.to_string()),
                    ("y", &(y - 13).to_string()),
                    ("width", &(width - 4).to_string()),
                    ("height", "26"),
                    ("rx", "4"),
                    ("fill", "var(--rv-code)"),
                    ("fill-opacity", if i == 0 { "0.10" } else { "0.04" }),
                ],
            )?;
            let style = if i == 0 {
                "font-size:12px;font-weight:bold"
            } else {
                "font-size:12px;font-weight:normal"
            };
            let mut x = left + 8;
            for ((label, value), w) in [one, two, three].into_iter().zip(values).zip(self.table) {
                ensure!(8 * value.width() as Px + 12 <= w, "table text does not fit");
                self.label(label, x, y + 4, &value, style, false)?;
                x += w;
            }
        }
        Ok(())
    }
}

fn chevron(head: Element<'_>, x: Px, y: Px, width: Px) -> Result<()> {
    let u = x + width;
    leaf(
        head,
        "polyline",
        &[
            ("fill", "none"),
            ("stroke", "var(--ink)"),
            ("stroke-width", "2"),
            ("points", &format!("{u},{} {x},{y} {u},{}", y - 5, y + 5)),
        ],
    )
}
