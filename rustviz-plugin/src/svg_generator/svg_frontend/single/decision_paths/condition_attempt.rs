//! `if let Some(x) = o && f(&v) { .. } else { .. }`: once `o` matched, the
//! place is on the first arm's lane. When `f(&v)` then turns out false,
//! the path goes over to the other arm. Draw that crossing.
use super::*;

/// The lane of `arm` of the branch in the dot's column.
fn lane(strokes: &[PendingStroke], key: BranchId, arm: usize, dot: &SingleDot) -> Option<usize> {
    strokes.iter().position(|p| {
        matches!(p, PendingStroke::Arm(a) if !a.decorative && a.hash == dot.hash
            && BranchId(a.branch as u32) == key && a.arm == arm)
    })
}

/// Whether everything the dot states has run when `test` is decided. (An
/// effect on an edge has to be on the one that leads to the test: a borrow
/// that ends on the way into the other arm is past it.)
fn before(b: &SingleBody, d: &SingleDot, test: Location) -> bool {
    let reaches = |at: Location| at == test || b.model.exec_order.acyclic_reaches(at, test);
    !d.at.is_empty()
        && d.at.iter().all(|&at| reaches(at))
        && d.identity.effects.iter().all(|e| reaches(e.occurrence.successor.unwrap_or(e.occurrence.at)))
}

/// The crossing from `d` on the lane `from` onto the lane `to`, below
/// what the other paths into that arm state on the same row.
fn crossing(d: &SingleDot, from: &PendingArm, to: &PendingArm, dots: &[SingleDot]) -> Option<Vec<PendingArmSeg>> {
    let own = |s: &&PendingArmSeg| !s.seg.paint_only && s.seg.p1.0 == s.seg.p2.0;
    let at = point(d);
    // Below the dot where there is room, so that an arrow into the dot
    // still has its way from the side.
    let next = dots.iter().filter(|p| p.hash == d.hash && p.x == d.x && p.y > d.y).map(|p| p.y as f64).fold(f64::MAX, f64::min);
    let lower = (at.0, at.1 + 22.);
    let below = from.segments.iter().filter(own).find(|s| s.seg.p1.0 == at.0 && s.seg.p1.1 < lower.1 && lower.1 + 20. <= s.seg.p2.1)
        .filter(|s| next >= lower.1 + 20. && !layout::state_is_dashed(&s.seg.state));
    let start = if below.is_some() { lower } else { at };
    let down = |s: &&PendingArmSeg| !s.seg.paint_only && s.seg.p1.0 == s.seg.p2.0 && s.seg.p1.0 != start.0;
    let end = start.1 + if below.is_some() { 16. } else { 24. };
    let onto = &to.segments.iter().filter(down).find(|s| s.seg.p1.1 <= end && end <= s.seg.p2.1)?.seg;
    let x = onto.p1.0;
    // Its own first operation is still ahead.
    if dots.iter().any(|p| p.hash == d.hash && p.x as f64 == x && p.y as f64 > at.1 && p.y as f64 <= end + 5.) {
        return None;
    }
    // What the place holds when the test fails: as on its own lane, or
    // (that arm has no code) as the other arm starts with it.
    let live = |s: &&PendingArmSeg| !layout::state_is_dashed(&s.seg.state);
    let state = below.or_else(|| from.segments.iter().filter(own).filter(live).find(|s| s.seg.p1 == at))
        .or_else(|| to.segments.iter().filter(down).find(live))
        .map_or_else(|| onto.state.clone(), |s| s.seg.state.clone());
    let mid = ((start.0 + x) / 2., (start.1 + end) / 2.);
    let rows = (d.row, d.row);
    Some(vec![ink(start, mid, state, rows), ink(mid, (x, end), onto.state.clone(), rows)])
}

pub(super) fn route(
    dots: &[SingleDot],
    strokes: &mut Vec<PendingStroke>,
    lines: &mut Vec<(Point, Point)>,
    bodies: &[SingleBody],
) {
    let mut found = Vec::new();
    for b in bodies {
        for &(key, arm, test) in &b.later_tests {
            // The last point of each column on another arm's lane before
            // this test.
            let mut last: BTreeMap<u64, (usize, usize)> = BTreeMap::new();
            for (i, d) in dots.iter().enumerate() {
                if d.dead || d.drop || d.exit_spur || d.body != b.function.body.index || !before(b, d, test) {
                    continue;
                }
                let on = strokes.iter().position(|p| {
                    matches!(p, PendingStroke::Arm(a) if !a.decorative && a.hash == d.hash
                        && BranchId(a.branch as u32) == key && a.arm != arm
                        && a.segments.iter().any(|s| !s.seg.paint_only && (s.seg.p1 == point(d) || s.seg.p2 == point(d))
                            && s.seg.p1.0 == s.seg.p2.0))
                });
                let Some(on) = on else { continue };
                if last.get(&d.hash).is_none_or(|&(j, _)| dots[j].y <= d.y) {
                    last.insert(d.hash, (i, on));
                }
            }
            for (i, on) in last.into_values() {
                let d = &dots[i];
                // A value moved out here isn't on the way any more.
                if d.identity.effects.iter().any(|e| e.role == Fx::Move) { continue; }
                let Some(to) = lane(strokes, key, arm, d) else { continue };
                let (PendingStroke::Arm(from), PendingStroke::Arm(to)) = (&strokes[on], &strokes[to]) else { continue };
                let Some(parts) = crossing(d, from, to, dots) else { continue };
                // (`short` drew it already.)
                let x = parts[1].seg.p2.0;
                if lines.iter().any(|(a, b)| *a == point(d) && a.0 != b.0 && b.0 == x) { continue; }
                found.push((i, from.rap.clone(), parts));
            }
        }
    }
    for (i, rap, parts) in found {
        // (One crossing for all the later tests past the same point.)
        if parts.iter().any(|p| lines.contains(&(p.seg.p1, p.seg.p2))) { continue; }
        append(&dots[i], rap, parts, strokes, lines);
    }
}
