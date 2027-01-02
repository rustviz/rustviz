//! Read the part of a vertical between answers. Work from the
//! measured stops and each candidate source row, on a leg or on
//! a common column. The layout pass has no part in this calculation.
use super::*;
use captions::Sentence;
use std::ops::Range;

pub(super) enum Role<'a, Q> {
    Answer(&'a Q),
    Scope(Site, &'a Sentence),
    Link(bool),
}

#[derive(Clone, Copy)]
pub(super) struct Declaration<'a> {
    site: Site,
    word: &'a Sentence,
    first: Px,
    pub last: Px,
}

impl<'a> Declaration<'a> {
    // If the binding already has a line on entry to its final
    // row, the declaration adds two stops, one at each edge.
    pub fn at(grid: &Grid, edits: &Edits, col: &'a Column, start: Px) -> Option<Self> {
        let &(site, ref word) = col.scope.as_ref()?;
        let (first, last) = edits.phase(grid, site);
        (start < first).then_some(Self {
            site,
            word,
            first,
            last,
        })
    }
}

pub(super) fn settled(col: &Column, row: usize) -> bool {
    col.unsettled
        .iter()
        .all(|&(mark, change)| row <= mark || change < row)
}

// An answer may cut the interval short at either end. Only the
// stops tell us which row starts can justify the remaining ink.
pub(super) fn read<'a, Q: 'a>(
    grid: &Grid,
    stops: Range<Px>,
    part: Range<Px>,
    declaration: Option<Declaration<'a>>,
    ready: impl Fn(usize) -> bool,
    mut add: impl FnMut(Px, Px, Role<'a, Q>) -> Result<()>,
) -> Result<()> {
    ensure!(
        stops.start <= part.start && part.end <= stops.end && part.start <= part.end,
        "connection crosses a stop"
    );
    let extra = declaration
        .into_iter()
        .flat_map(|d| [d.first, d.last])
        .filter(|&y| stops.start < y && y < stops.end);
    let mut top = stops.start;
    for bottom in extra.chain([stops.end]) {
        let mut a = top.max(part.start);
        let b = bottom.min(part.end);
        let above = grid.row(top);
        top = bottom;
        if a >= b {
            continue;
        }
        if let Some(d) = declaration.filter(|d| b <= d.first) {
            add(a, b, Role::Scope(d.site, d.word))?;
            continue;
        }
        // Row i ends at its last track, clipped at the lower
        // stop. Skip rows lying entirely before this piece.
        let below = grid.row(bottom);
        let mut known = None;
        let mut start = a;
        for row in (above + 1).max(grid.row(a + 1))..=below {
            let clear = ready(row);
            if let Some(prior) = known.replace(clear) {
                if prior != clear {
                    add(start, a, Role::Link(prior))?;
                    start = a;
                }
            }
            if row == below || grid.last(row) >= b {
                break;
            }
            a = grid.last(row);
        }
        // With both stops on one row there is no witness.
        add(start, b, Role::Link(known.unwrap_or(false)))?;
    }
    Ok(())
}
