//! Separate approaches to an existing join. In a nested branch the
//! straight return and a break can reach the same dot almost parallel.
use super::*;

type Point = (f64, f64);

/// Keep both ends on their own ports. Where an empty vertical stretch
/// precedes a long bevel into the same join as a jump, bring that turn
/// near the join. The jump retains the outer track, the returning arm
/// reaches the dot diagonally. The arrow router sees the same pieces.
pub(super) fn separate(
    lanes: &mut BTreeMap<Leg, Vec<PendingArmSeg>>,
    strokes: &mut [(Point, Point)],
) {
    if !crate::text_oracle::v2::enabled() {
        return;
    }
    let jumps: Vec<_> = lanes
        .values()
        .flatten()
        .filter(|s| s.is_jump)
        .map(|s| (s.seg.p1, s.seg.p2))
        .filter(|(a, b)| a.0 != b.0 && a.1 < b.1)
        .collect();
    if jumps.is_empty() {
        return;
    }
    for pieces in lanes.values_mut() {
        for i in 0..pieces.len() {
            let last = &pieces[i];
            let (turn, end) = (last.seg.p1, last.seg.p2);
            let dx = end.0 - turn.0;
            let dy = end.1 - turn.1;
            if last.is_jump
                || dy <= 0.0
                || dx.abs() < 5.0 * dy
                || !jumps
                    .iter()
                    .any(|&(p, q)| q == end && p.1 == turn.1 && (turn.0 - p.0) * dx > 0.0)
            {
                continue;
            }
            let Some(k) = pieces.iter().position(|prev| {
                !prev.is_jump
                    && prev.sites == last.sites
                    && prev.seg.rows == last.seg.rows
                    && prev.seg.p2 == turn
                    && prev.seg.p1.0 == turn.0
                    && prev.seg.p1.1 + dy <= turn.1
            }) else {
                continue;
            };
            let start = pieces[k].seg.p1;
            let corner = (end.0 - dx.signum() * dy, turn.1);
            let Some(first) = strokes.iter().rposition(|p| *p == (start, turn)) else {
                continue;
            };
            let Some(second) = strokes.iter().rposition(|p| *p == (turn, end)) else {
                continue;
            };
            pieces[k].seg.p2 = corner;
            pieces[i].seg.p1 = corner;
            strokes[first].1 = corner;
            strokes[second].0 = corner;
        }
    }
}
