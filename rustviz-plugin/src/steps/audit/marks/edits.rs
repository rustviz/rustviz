//! Read the endpoints from the actual targets, before looking at
//! colour or prose. Require one common pair per insertion byte.
//! The ordinary stroke check will consume these same elements, their
//! complete paths, source ranges, evidence and words.
use super::*;

#[derive(Default)]
pub(super) struct Edits(BTreeMap<usize, (Px, Px)>);

impl Edits {
    pub(super) fn measure(&mut self, marks: &[Mark<'_>], col: &Column) -> Result<()> {
        let mut lines = marks.iter().filter(|m| m.kind == "line");
        for g in &col.intervals {
            let line = lines.next().context("missing interval")?;
            let Some(p) = g.inline else { continue };
            self.record(line, p)?;
        }
        ensure!(lines.next().is_none(), "extra interval");
        Ok(())
    }

    pub(super) fn record(&mut self, line: &Mark<'_>, p: usize) -> Result<()> {
        let points = line
            .el
            .first_element_child()
            .and_then(|hit| hit.attribute("points"))
            .context("missing statement target")?;
        let (start, end) = points.split_once(' ').context("no statement endpoints")?;
        let y = |point: &str| -> Result<Px> {
            Ok(point
                .split_once(',')
                .context("missing ordinate")?
                .1
                .parse()?)
        };
        let span = (y(start)?, y(end)?);
        ensure!(
            self.0.insert(p, span).is_none_or(|v| v == span),
            "columns disagree about an insertion"
        );
        Ok(())
    }

    pub(super) fn check(
        &self,
        grid: &mut Grid,
        geo: &Geometry,
        h: &Facts<'_>,
        omitted: &BTreeSet<Slot>,
    ) -> Result<()> {
        let mut last = 0;
        for g in &h.gaps {
            let Some(p) = g.inline else { continue };
            if !g.active.iter().any(|s| !omitted.contains(s)) {
                continue;
            }
            let (a, b) = self.bounds(p)?;
            ensure!(last <= a && a < b, "inline edits out of order");
            geo.divides(g.cut, p, a, b)?;
            // Even a statement with no marks separates two edits.
            for y in [a, b] {
                grid.use_track(g.first, y, 6, 6)?;
            }
            grid.inline.insert((a, b));
            last = b;
        }
        Ok(())
    }

    pub(super) fn bounds(&self, p: usize) -> Result<(Px, Px)> {
        self.0.get(&p).copied().context("missing inline edit")
    }

    // Intersect the physical row with the part after all earlier
    // edits and before any edit following this item's final token.
    pub(super) fn phase(&self, grid: &Grid, site: Site) -> (Px, Px) {
        let mut first = grid.first(site.last);
        let mut last = grid.last(site.last);
        if let Some((_, &(_, after))) = self.0.range(..site.end).next_back() {
            first = first.max(after);
        }
        if let Some((_, &(before, _))) = self.0.range(site.end..).next() {
            last = last.min(before);
        }
        (first, last)
    }
}

impl Mark<'_> {
    // The contract checked the token itself before grouping visits.
    // Link it after the explanation of this particular break.
    pub(super) fn answer(
        &mut self,
        grid: &Grid,
        first: usize,
        last: usize,
        inline: Option<usize>,
        word: &captions::Sentence,
        arm: Option<&captions::Sentence>,
    ) -> Result<()> {
        if let Some(end) = inline {
            ensure!(first == last, "edit not on its written row");
            self.dates(first, last)?;
            let link = Site {
                first,
                last,
                start: end - 1,
                end,
            };
            let answer = word.clone().to(Some(link));
            self.caption()?
                .verify(grid, std::iter::once(&answer).chain(arm))
        } else {
            self.dates(first - 1, last)?;
            self.caption()?.verify(grid, [word])
        }
    }
}
