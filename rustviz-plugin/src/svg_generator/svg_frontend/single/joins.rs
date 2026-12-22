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

// A connector can cross between the arm and the main column. Its
// occupied end carries the site it shares with the main stroke. Resolve
// both offsets before handing the two strokes to different painters.
pub(super) fn bridges(
    strokes: &[PendingStroke],
    trunk: &mut Vec<HollowEnds>,
    dots: &[(u64, i64, i64, usize)],
) -> BTreeMap<usize, Vec<(usize, HollowEnds)>> {
    let mut out = BTreeMap::new();
    if !crate::text_oracle::v2::enabled() {
        return out;
    }
    for (i, item) in strokes.iter().enumerate() {
        let PendingStroke::Arm(arm) = item else {
            continue;
        };
        for (part, s) in arm.segments.iter().enumerate() {
            if !s.seg.paint_only || !s.is_jump || !hollow(&arm.rap, &s.seg.state) {
                continue;
            }
            let inbound = match s.sites {
                (None, Some(_)) => true,
                (Some(_), None) => false,
                _ => continue,
            };
            let mut matches = strokes.iter().enumerate().filter_map(|(idx, x)| {
                let PendingStroke::Line(l) = x else {
                    return None;
                };
                if l.hash != arm.hash || l.is_jump || l.state != s.seg.state {
                    return None;
                }
                let (a, b) = ((l.line.x1, l.line.y1 as f64), (l.line.x2, l.line.y2 as f64));
                let corner = if inbound && s.sites.1 == l.sites.0 && s.seg.p2 == a {
                    layout::hollow_turn(s.seg.p1, a, b)
                } else if !inbound && s.sites.0 == l.sites.1 && s.seg.p1 == b {
                    layout::hollow_turn(a, b, s.seg.p2)
                } else {
                    None
                }?;
                Some((idx, corner))
            });
            let (Some((idx, m)), None) = (matches.next(), matches.next()) else {
                continue;
            };
            trunk.resize(strokes.len(), HollowEnds::default());
            let mut end = HollowEnds::default();
            if inbound {
                end.end = Some(m);
                trunk[idx].start = Some(m);
                // When the decision and the move share a row, the
                // branch starts at a free vertex above the dot. The
                // vertical and diagonal offsets meet on opposite sides.
                let (x, y) = s.seg.p1;
                let (dx, dy) = (s.seg.p2.0 - x, s.seg.p2.1 - y);
                if arm.decorative && dx > dy && dy > 0. {
                    if let Some((index, leg)) = arm.segments.iter().enumerate().find(|(_, a)| {
                        a.seg.paint_only
                            && a.seg.p1 == (x, y)
                            && a.seg.p2.0 == x
                            && a.seg.state == s.seg.state
                    }) {
                        let w = layout::BRANCH_HALF_W;
                        let h = w * (dx.hypot(dy) + dy) / dx;
                        if leg.seg.p2.1 - y > 2. * h {
                            end.start = Some((w, h));
                            out.entry(i).or_insert_with(Vec::new).push((
                                index,
                                HollowEnds {
                                    start: Some((-w, -h)),
                                    end: None,
                                },
                            ));
                        }
                    }
                }
                // A bypass may return diagonally to the next sample.
                let a = match &strokes[idx] {
                    PendingStroke::Line(l) => l,
                    _ => unreachable!(),
                };
                let u = (a.line.x1, a.line.y1 as f64);
                let v = (a.line.x2, a.line.y2 as f64);
                if let Some((j, PendingStroke::Line(b))) =
                    strokes.get(idx + 1).map(|x| (idx + 1, x))
                {
                    if a.hash == b.hash
                        && a.sites.1.is_some()
                        && (a.sites.1 == b.sites.0 || a.sites == b.sites)
                        && !b.is_jump
                        && a.state == b.state
                        && v == (b.line.x1, b.line.y1 as f64)
                    {
                        if let Some(turn) = layout::hollow_turn(u, v, (b.line.x2, b.line.y2 as f64))
                        {
                            trunk[idx].end = Some(turn);
                            trunk[j].start = Some(turn);
                        }
                    }
                }
            } else {
                end.start = Some(m);
                trunk[idx].end = Some(m);
            }
            out.entry(i).or_insert_with(Vec::new).push((part, end));
        }
        // An exit's stub can lead to the exit's own lane
        // (`skipped_moves`). The two meet at a corner with no dot.
        let [s] = arm.segments.as_slice() else {
            continue;
        };
        let corner = s.seg.p2;
        if !arm.decorative
            || s.seg.paint_only
            || s.is_jump
            || !hollow(&arm.rap, &s.seg.state)
            || dots.iter().any(|&(h, x, y, _)| h == arm.hash && (x as f64, y as f64) == corner)
        {
            continue;
        }
        let mut lanes = strokes.iter().enumerate().filter_map(|(idx, x)| match x {
            PendingStroke::Line(l)
                if l.hash == arm.hash
                    && !l.is_jump
                    && l.state == s.seg.state
                    && (l.line.x1, l.line.y1 as f64) == corner =>
            {
                Some((idx, layout::hollow_turn(s.seg.p1, corner, (l.line.x2, l.line.y2 as f64))?))
            }
            _ => None,
        });
        if let (Some((idx, m)), None) = (lanes.next(), lanes.next()) {
            trunk.resize(strokes.len(), HollowEnds::default());
            trunk[idx].start = Some(m);
            out.entry(i).or_insert_with(Vec::new).push((
                0,
                HollowEnds {
                    start: None,
                    end: Some(m),
                },
            ));
        }
    }
    out
}
