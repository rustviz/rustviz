//! Read one incoming stem, the central body and two directed side
//! arrows. The incoming edge fixes the arrival in *both* columns.
use super::*;

impl Reader<'_, '_> {
    pub(super) fn ports(&mut self) -> Result<()> {
        let s = &self.program.syntax;
        let d = &self.dates;
        ensure!(
            d.read - d.arrivals >= 36
                && d.test - d.read == 36
                && d.back - d.test >= 36
                && d.after - d.back == 36,
            "control order"
        );
        let read = d.read;
        let mark = self.claim(
            "dot",
            Some(Subject::Slot(0)),
            (s.test.first, s.test.first),
            Fact::At(s.test.start),
            &format!(
                "The loop reads {}. Reading a bool leaves it available.",
                self.labels[0]
            ),
            &[s.test],
        )?;
        mark.tag.finish()?;
        ensure!(
            dot(mark.el, self.x[0], None, false, false)? == read,
            "test read"
        );
        for slot in 0..2 {
            self.side(slot, Leg::Back)?;
            self.side(slot, Leg::Leave)?;
        }
        self.follow()
    }

    fn side(&mut self, slot: Slot, direction: Leg) -> Result<()> {
        let s = &self.program.syntax;
        let d = &self.dates;
        let x = self.x[slot];
        let (kind, from, to, sign, title, links) = match direction {
            Leg::Back => (
                "back",
                d.back,
                d.arrivals,
                -1,
                "The end of the body leads back to the test. Rust checks both outcomes again.",
                [end(s.body), s.keyword],
            ),
            Leg::Leave => (
                "leave",
                d.test,
                d.after,
                1,
                "This path leaves the loop. It also covers zero iterations.",
                [s.keyword, end(s.body)],
            ),
            _ => bail!("no such side"),
        };
        ensure!((to - from) * sign > 0, "wrong route direction");
        let mark = self.claim(
            kind,
            Some(Subject::Slot(slot)),
            (s.keyword.first, s.body.last),
            Fact::At(links[0].start),
            title,
            &links,
        )?;
        mark.tag.finish()?;
        let [hit, rail, head, start, finish] = children(mark.el)?;
        let outer = x + sign * 76;
        let tip = x + sign * 6;
        let path = format!("{x},{from} {outer},{from} {outer},{to} {tip},{to}");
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
        let base = tip + 9 * sign;
        leaf(
            head,
            "polyline",
            &[
                ("fill", "none"),
                ("stroke", "var(--ink)"),
                ("stroke-width", "2"),
                (
                    "points",
                    &format!("{base},{} {tip},{to} {base},{}", to - 6, to + 6),
                ),
            ],
        )?;
        for (ring, y) in [(start, from), (finish, to)] {
            leaf(
                ring,
                "circle",
                &[
                    ("cx", &x.to_string()),
                    ("cy", &y.to_string()),
                    ("r", "5"),
                    ("stroke", "var(--ink)"),
                    ("stroke-width", "2"),
                    ("fill", "var(--rv-bg)"),
                ],
            )?;
        }
        Ok(())
    }

    // There is one way to traverse the ink after each labelled
    // choice. Match it to all the corresponding compiler transitions.
    fn follow(&self) -> Result<()> {
        let s = &self.program.syntax;
        let port = |at, arrival| {
            self.history
                .ports
                .iter()
                .find(|p| p.here.at == at && p.here.arrival == arrival)
                .context("missing arrival")
        };
        let [first] = &port(Point::Before, Arrival::Entry)?.outgoing[..] else {
            bail!("ambiguous entry")
        };
        ensure!(
            first.step == Step::Entry
                && first.next.as_ref() == Some(&port(Point::Test, Arrival::Entry)?.here),
            "entry does not reach the test"
        );
        for arrival in [Arrival::Entry, Arrival::Again] {
            let [enter, leave] = &port(Point::Test, arrival)?.outgoing[..] else {
                bail!("missing dispatch")
            };
            ensure!(
                enter.step == Step::Enter { read: s.test.start }
                    && leave.step == Step::Leave { read: s.test.start },
                "test not read on both edges"
            );
            let mut next = enter.next.as_ref();
            for n in 0..=s.actions.len() {
                let at = port(Point::Body(n), arrival)?;
                ensure!(next == Some(&at.here), "mixed arrival in the body");
                let [edge] = &at.outgoing[..] else {
                    bail!("ambiguous body")
                };
                next = edge.next.as_ref();
                if n == s.actions.len() {
                    ensure!(
                        edge.step == Step::Back
                            && next == Some(&port(Point::Test, Arrival::Again)?.here),
                        "wrong return"
                    );
                }
            }
            let after = port(Point::After, arrival)?;
            ensure!(leave.next.as_ref() == Some(&after.here), "wrong exit");
            let [close] = &after.outgoing[..] else {
                bail!("ambiguous close")
            };
            ensure!(
                close.next.is_none() && matches!(close.step, Step::Close { order: [1, 0], .. }),
                "continuation past close"
            );
        }
        Ok(())
    }
}
