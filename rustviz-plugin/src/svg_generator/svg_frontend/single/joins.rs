//! Match the two sides of a turn before dropping the site's identity.
//! Jump pieces and ordinary strokes are queued separately on the trunk.
//! Inside an arm, sorting by height can interleave two different paths.
use super::*;
use layout::HollowEnds;

type Point = (f64, f64);

#[derive(Clone, Copy)]
struct Piece<'a> {
    index: usize,
    hash: u64,
    state: &'a State,
    start: Point,
    end: Point,
    rows: (usize, usize),
    sites: (Option<SiteId>, Option<SiteId>),
    jump: bool,
    connector: bool,
    kind: &'static str,
}

fn hollow(rap: &ResourceAccessPoint, state: &State) -> bool {
    matches!(determine_owner_line_styles(rap, state), OwnerLine::Hollow)
        && !layout::state_is_dashed(state)
}

fn join<'a>(
    pieces: impl Iterator<Item = Piece<'a>>,
    size: usize,
    arm: bool,
    dots: &[(u64, i64, i64, usize)],
) -> Vec<HollowEnds> {
    // Pair by exact centre, column and direction. Leave forks, merges,
    // dot-covered transitions and ordinary contiguous bevels alone.
    let mut ends = BTreeMap::new();
    let mut rails = vec![HollowEnds::default(); size];
    for piece in pieces {
        for p in [piece.start, piece.end] {
            ends.entry((piece.hash, p.0.to_bits(), p.1.to_bits()))
                .or_insert_with(Vec::new)
                .push(piece);
        }
    }
    for links in ends.values() {
        let [a, b] = links.as_slice() else { continue };
        let (a, b) = if a.end == b.start {
            (a, b)
        } else if b.end == a.start {
            (b, a)
        } else {
            continue;
        };
        if a.kind != b.kind || a.state != b.state || a.connector != b.connector {
            continue;
        }
        let same_span = a.sites == b.sites
            && a.rows == b.rows
            && a.jump == b.jump
            && matches!(a.sites, (Some(_), Some(_)));
        if a.connector {
            // A paint-only continuation has no sites or hover bevels.
            // Match the two sides inside this arm and display interval.
            if a.rows != b.rows {
                continue;
            }
        } else if arm {
            // Adjacent segments in the same run already have bevels.
            if a.index + 1 == b.index || !same_span {
                continue;
            }
        } else if !(same_span && a.jump || a.jump != b.jump && a.rows.1 == b.rows.0) {
            continue;
        }
        let (x, y) = a.end;
        if dots
            .iter()
            .any(|&(h, u, v, _)| h == a.hash && (x - u as f64).hypot(y - v as f64) < 3.5)
        {
            continue;
        }
        if let Some(offset) = layout::hollow_turn(a.start, a.end, b.end) {
            rails[a.index].end = Some(offset);
            rails[b.index].start = Some(offset);
        }
    }
    rails
}

pub(super) fn trunk(strokes: &[PendingStroke], dots: &[(u64, i64, i64, usize)]) -> Vec<HollowEnds> {
    if !crate::text_oracle::v2::enabled()
        || !strokes
            .iter()
            .any(|s| matches!(s,PendingStroke::Line(l) if l.is_jump))
    {
        return Vec::new();
    }
    let pieces = strokes.iter().enumerate().filter_map(|(index, s)| {
        let PendingStroke::Line(l) = s else {
            return None;
        };
        let v = &l.line;
        hollow(&l.rap, &l.state).then_some(Piece {
            index,
            hash: l.hash,
            state: &l.state,
            start: (v.x1, v.y1 as f64),
            end: (v.x2, v.y2 as f64),
            rows: l.display_rows,
            sites: l.sites,
            jump: l.is_jump,
            connector: false,
            kind: l.kind,
        })
    });
    join(pieces, strokes.len(), false, dots)
}

pub(super) fn arm(arm: &PendingArm, dots: &[(u64, i64, i64, usize)]) -> Vec<HollowEnds> {
    let connector = |s: &PendingArmSeg| s.seg.paint_only && s.seg.provenance.is_empty();
    if arm.decorative
        || !crate::text_oracle::v2::enabled()
        || !arm.segments.iter().any(|s| s.is_jump || connector(s))
    {
        return Vec::new();
    }
    let pieces = arm.segments.iter().enumerate().filter_map(|(index, s)| {
        let p = &s.seg;
        let connector = connector(s);
        ((!p.paint_only || connector) && hollow(&arm.rap, &p.state)).then_some(Piece {
            index,
            hash: arm.hash,
            state: &p.state,
            start: p.p1,
            end: p.p2,
            rows: p.rows,
            sites: s.sites,
            jump: s.is_jump,
            connector,
            kind: rv_attrs::BRANCH_LINE,
        })
    });
    join(pieces, arm.segments.len(), true, dots)
}
