//! One arrow and one endpoint for each transfer. Determine each
//! drop's support before reading its dot, triangle, label or mask.
use super::*;

struct Transfer<'a> {
    row: usize,
    y: Px,
    from: Subject,
    to: Subject,
    fact: Fact,
    text: &'a str,
    sites: &'a [Site],
}

impl Reader<'_, '_> {
    fn transfer(&mut self, t: Transfer<'_>) -> Result<()> {
        let mut m = self.claim(
            "arrow",
            Some(t.from),
            (t.row, t.row),
            t.fact,
            t.text,
            t.sites,
        )?;
        m.tag.expect("data-rv-to", t.to.key(self.owner))?;
        m.tag.expect("data-rv-to-label", self.name(t.to)?)?;
        let param = t.from == Subject::Caller;
        m.tag.expect(
            "data-rv-event",
            if param { "init_ref_param" } else { "move" },
        )?;
        m.tag.finish()?;
        let [hit, line, head] = children(m.el)?;
        let y = t.y;
        let (path, tip, weight) = match (t.from, t.to) {
            (Subject::Caller, Subject::Slot(j)) => {
                let x = self.x[j];
                let east = x + 36;
                (
                    format!("{east},{} {east},{y} {},{y}", y - 10, x + 7),
                    x + 7,
                    if j == 0 { "2" } else { "4" },
                )
            }
            (Subject::Call(_), Subject::Slot(1)) => {
                let x = self.x[1];
                (format!("{},{y} {},{y}", x + 36, x + 9), x + 9, "4")
            }
            (Subject::Slot(1), Subject::Call(_)) => {
                let x = self.x[1];
                (format!("{},{y} {},{y}", x - 7, x - 36), x - 36, "4")
            }
            _ => bail!("transfer endpoints"),
        };
        leaf(
            hit,
            "polyline",
            &[("class", "hit"), ("stroke-width", "11"), ("points", &path)],
        )?;
        leaf(
            line,
            "polyline",
            &[
                ("class", "shaft arrow-shaft"),
                ("stroke-width", weight),
                ("points", &path),
            ],
        )?;
        let base = tip + 9;
        leaf(
            head,
            "polygon",
            &[
                ("class", "arrow-head"),
                (
                    "points",
                    &format!("{tip},{y} {base},{} {base},{}", y - 5, y + 5),
                ),
            ],
        )
    }

    fn change(&mut self, t: Transfer<'_>, slot: usize, drops: [bool; 2]) -> Result<()> {
        let mut m = self.claim(
            "dot",
            Some(Subject::Slot(slot)),
            (t.row, t.row),
            t.fact,
            t.text,
            t.sites,
        )?;
        let support = usize::from(drops[0]) + 2 * usize::from(drops[1]);
        let frequency = (support != 0).then_some(support == 3);
        if let Some(always) = frequency {
            m.tag
                .expect("data-rv-drop", if always { "true" } else { "may" })?;
        }
        m.tag.finish()?;
        let x = self.x[slot];
        ensure!(
            dot(m.el, x, frequency, false)? == t.y,
            "wrong endpoint date"
        );
        Ok(())
    }

    pub(super) fn events(&mut self) -> Result<()> {
        let [c, s] = self.labels;
        let p = self.program;
        let h = self.history;
        let at = |point| -> Result<Vec<_>> {
            let mut both = vec![];
            for arrival in [Arrival::Entry, Arrival::Again] {
                let port = h
                    .ports
                    .iter()
                    .find(|v| v.here.at == point && v.here.arrival == arrival)
                    .context("missing payment row")?;
                let [edge] = &port.outgoing[..] else {
                    bail!("ambiguous payment")
                };
                both.push((&port.here, &edge.step));
            }
            Ok(both)
        };
        let owner = p.names[1].token;
        let condition = p.names[0].token;
        for (j, site) in [condition, owner].into_iter().enumerate() {
            let text = if j == 0 {
                format!("{c} gets a copy from the caller.")
            } else {
                format!("The caller moves a String into {s}.")
            };
            let t = || Transfer {
                row: site.first,
                y: self.dates.args[j],
                from: Subject::Caller,
                to: Subject::Slot(j),
                fact: Fact::At(site.start),
                text: &text,
                sites: std::slice::from_ref(&site),
            };
            let (arrow, endpoint) = (t(), t());
            self.transfer(arrow)?;
            self.change(endpoint, j, [false; 2])?;
        }
        for (i, item) in p.syntax.actions.iter().enumerate() {
            let path = item.helper.start;
            let var = item.variable.start;
            let mut sites = vec![item.variable, item.helper];
            let mut drops = [false; 2];
            for (j, (visit, step)) in at(Point::Body(i))?.into_iter().enumerate() {
                match step {
                    Step::Store {
                        target,
                        result,
                        drop,
                    } => {
                        ensure!(
                            item.kind == Operation::Replace
                                && *target == var
                                && *result == path
                                && *drop
                                    == match visit.value {
                                        Holding::Own(v) => Some(v),
                                        _ => None,
                                    },
                            "unmatched replacement"
                        );
                        if let Some(old) = drop {
                            sites.push(self.source(*old)?);
                            drops[j] = true;
                        }
                    }
                    Step::Take {
                        source,
                        argument,
                        call,
                    } => {
                        ensure!(
                            item.kind == Operation::Take
                                && *source == var
                                && *call == path
                                && visit.value == Holding::Own(*argument),
                            "wrong call input"
                        );
                        sites.push(self.source(*argument)?);
                    }
                    _ => bail!("missing action"),
                }
            }
            let helper = self.helpers[&path].clone();
            let column = Subject::Slot(1);
            let func = Subject::Call(path);
            let (from, to, text, x) = if item.kind == Operation::Replace {
                let description = match drops {
                    [true,true] => format!("After {helper} returns, the old String in {s} is dropped. The new String moves into {s}."),
                    [true,false] => {
                        let Holding::Lost(loss) = at(Point::Body(i))?[1].0.value else {
                            bail!("expected absence on re-entry")
                        };
                        ensure!(loss.age == Age::Earlier, "wrong age at replacement");
                        let lost = self.source(loss)?;
                        let row = self.grid.visible(lost.first);
                        sites.extend([lost,p.syntax.keyword]);
                        format!("The old String is dropped here only in the first iteration. After that, {s} has already moved on L{row}. The String returned by {helper} moves into {s}.")
                    }
                    [false, false] => format!("The String returned by {helper} moves into {s}."),
                    _ => bail!("inconsistent support"),
                };
                (func, column, description, self.x[1] + 46)
            } else {
                (
                    column,
                    func,
                    format!("The String in {s} moves into {helper}."),
                    self.x[1] - 46,
                )
            };
            let (row, y) = self.dates.actions[i];
            let t = || Transfer {
                row,
                y,
                from,
                to,
                fact: Fact::At(var),
                text: &text,
                sites: &sites,
            };
            self.transfer(t())?;
            self.change(t(), 1, drops)?;
            let m = self.claim(
                "fn",
                Some(func),
                (row, row),
                Fact::Function(path),
                &format!("Call to {helper}."),
                &[item.helper],
            )?;
            m.tag.finish()?;
            let [hit, glyph] = children(m.el)?;
            leaf(
                hit,
                "rect",
                &[
                    ("x", &(x - 10).to_string()),
                    ("y", &(y - 13).to_string()),
                    ("width", "20"),
                    ("height", "26"),
                    ("fill", "transparent"),
                ],
            )?;
            let mut sign = Tag::open(glyph, "text")?;
            sign.expect("class", "fn-sign")?;
            sign.expect("text-anchor", "middle")?;
            sign.expect("x", x.to_string())?;
            sign.expect("y", (y + 6).to_string())?;
            sign.finish()?;
            ensure!(super::text(glyph)? == "ƒ", "wrong call glyph");
        }
        let close = end(p.syntax.outer);
        let mut links = vec![owner, close];
        let mut drops = [false; 2];
        for (i, (visit, step)) in at(Point::After)?.into_iter().enumerate() {
            let Step::Close {
                drop,
                order: [1, 0],
            } = step
            else {
                bail!("end order")
            };
            let source = match visit.value {
                Holding::Own(old) => {
                    ensure!(*drop == Some(old), "closing drop");
                    drops[i] = true;
                    old
                }
                Holding::Lost(loss) => {
                    ensure!(drop.is_none(), "double drop");
                    loss
                }
            };
            links.push(self.source(source)?);
        }
        let text = match drops {
            [true, true] => format!("{s} goes out of scope. Its String is dropped here."),
            [true, false] => {
                let Holding::Lost(loss) = at(Point::After)?[1].0.value else {
                    bail!("expected loss on leaving after the body")
                };
                let row = self.grid.visible(self.source(loss)?.first);
                links.push(p.syntax.keyword);
                format!("{s} goes out of scope. Its String is dropped here only if the loop has zero iterations. Otherwise {s} has moved on L{row}.")
            }
            _ => bail!("missing closing payment"),
        };
        for (slot, claim, sites, due) in [
            (1, text, links, drops),
            (
                0,
                format!("{c} goes out of scope after {s}. A bool has no destructor."),
                vec![condition, owner, close],
                [false; 2],
            ),
        ] {
            self.change(
                Transfer {
                    row: close.first,
                    y: self.dates.close[slot],
                    from: Subject::Slot(slot),
                    to: Subject::Caller,
                    fact: Fact::End(slot),
                    text: &claim,
                    sites: &sites,
                },
                slot,
                due,
            )?;
        }
        Ok(())
    }
}
