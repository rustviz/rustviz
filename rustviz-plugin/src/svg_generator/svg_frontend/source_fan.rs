//! Keep arrows leaving one dot distinguishable after the tracks are chosen.
use super::*;

#[derive(Clone, Copy)]
struct Tail {
    key: ArrowKey,
    rise: f64,
    run: f64,
    room: f64,
}

impl Tail {
    fn angle(&self) -> f64 {
        self.rise.atan2(self.run).to_degrees()
    }
    fn distance(&self, angle: f64) -> i64 {
        let distance = self.rise / angle.to_radians().tan();
        if distance < 0.0 {
            return distance.round() as i64;
        }
        distance.round().clamp(3.0, self.room.max(3.0)) as i64
    }
}

/// Spread the first segments of a close group. Only change the
/// distance to the first bend. Keep lanes, arrowheads and targets.
pub(super) fn separate(
    dots: &mut DotLayer,
    drawn: &[Drawn],
    trial: impl FnOnce(&mut DotLayer) -> Probe,
) {
    let mut before = None;
    let mut at = BTreeMap::<_, Vec<Tail>>::new();
    for arrow in drawn {
        let Some(&((tx, _), (x, y), _)) = dots.lanes.ends.get(&arrow.key) else {
            continue;
        };
        let [(tail, bend), (start, next), ..] = arrow.pieces.as_slice() else {
            continue;
        };
        let center = (x as f64, y as f64);
        let dx = bend.0 - center.0;
        let dy = bend.1 - center.1;
        if (dist(center, *tail) - 5.25).abs() > 0.1
            || dy.abs() < 10.0
            || dx.abs() < 1.0
            || *bend != *start
            || (next.1 - bend.1).abs() > 0.01
            || (tx - x) as f64 * dx <= 0.0
        {
            continue;
        }
        let room = (next.0 - center.0).abs() - 4.0;
        at.entry((x, y, dx > 0.0, dy > 0.0))
            .or_default()
            .push(Tail {
                key: arrow.key,
                rise: dy.abs(),
                run: dx.abs(),
                room,
            });
    }
    for group in at.values_mut() {
        if group.len() < 2 {
            continue;
        }
        // For two rays 24 degrees apart the overlap of their
        // 5 px strips outside a radius of 10 is less than 1 px².
        // Existing clear pairs need no adjustment.
        group.sort_by(|a, b| a.angle().total_cmp(&b.angle()));
        if group
            .windows(2)
            .all(|w| w[1].angle() - w[0].angle() >= 24.0)
        {
            continue;
        }
        group.sort_by(|a, b| a.rise.total_cmp(&b.rise));
        // The shortest track goes outside. In a group of four
        // the deepest one turns back from just past the vertical.
        let angles: &[f64] = match group.len() {
            2 => &[35.0, 70.0],
            3 => &[28.0, 56.0, 84.0],
            4 => &[26.0, 52.0, 78.0, 107.0],
            _ => continue,
        };
        for (tail, &angle) in group.iter().zip(angles) {
            let d = tail.distance(angle);
            before.get_or_insert_with(|| dots.lanes.settings());
            dots.lanes.leg_dx.insert((tail.key, false), d);
        }
    }

    let Some(before) = before else { return };
    // Check the real routes, including hops and rails. Do not
    // introduce a new obstruction or trade one bad reading for another.
    let findings = arrow_findings(drawn, dots);
    let cost = arrow_cost(drawn, dots, &findings);
    let old = route_hits(drawn, dots, &findings);
    let (after, later, cost2) = trial(dots);
    if !cost2.no_worse(cost) || !route_hits(&after, dots, &later).is_subset(&old) {
        dots.lanes.set(before);
    }
}
