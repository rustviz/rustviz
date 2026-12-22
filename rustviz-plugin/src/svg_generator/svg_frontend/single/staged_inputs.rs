//! Multiple exits can deliver different inputs to a single staged let.
//! The pending stem represents waiting for the binding. It must never
//! carry an earlier input through a second, incompatible receipt.
use super::*;

fn alternatives(rs: &RenderState<'_>, a: &SingleDot, b: &SingleDot) -> bool {
    if a.hash != b.hash
        || a.body != b.body
        || a.x != b.x
        || a.y >= b.y
        || a.dead
        || b.dead
        || a.locals != b.locals
        || a.at.is_empty()
        || b.at.is_empty()
    {
        return false;
    }
    let Some(body) = rs.bodies.iter().find(|c| c.function.body.index == a.body) else {
        return false;
    };
    let model = &body.model;
    let Some((place, _)) = model.column_place(
        rs.vd.column_places.get(&a.hash).map_or(&[], Vec::as_slice),
        rs.vd.synthetic_places.get(&a.hash),
    ) else {
        return false;
    };
    let bindings = |d: &SingleDot| {
        place
            .boundaries
            .iter()
            .filter_map(|p| (d.at.contains(&p.at?) && p.staged?.row > p.row).then_some(p.staged?))
            .collect::<BTreeSet<_>>()
    };
    let earlier = bindings(a);
    let later = bindings(b);
    let order = &model.exec_order;
    // (In one pass of a loop around them: the next one starts anew.)
    let disjoint = a.at.iter().all(|&x| {
        b.at.iter()
            .all(|&y| !order.acyclic_reaches(x, y) && !order.acyclic_reaches(y, x))
    });
    earlier.len() == 1
        && earlier == later
        && disjoint
        && earlier
            .first()
            .and_then(|s| s.at)
            .is_some_and(|join| a.at.iter().chain(&b.at).all(|&p| order.acyclic_reaches(p, join)))
}

pub(super) fn place(rs: &mut RenderState<'_>, arrows: &mut ModelArrows) {
    let dots = &rs.pending_dots;
    let staged = dots
        .iter()
        .enumerate()
        .filter(|(_, d)| d.events.contains(&"staged_init"))
        .collect::<Vec<_>>();
    let mut choices = vec![];
    for &(i, d) in &staged {
        if !staged.iter().any(|(_, a)| alternatives(rs, a, d)) {
            continue;
        }
        let mut ends = Vec::new();
        let mut supply = None;
        for (row, arrow) in &arrows.events {
            if *row != d.row {
                continue;
            }
            let (from, to) = arrow.endpoints();
            let key = (arrow.id(), d.hash);
            if !to.extract_rap().is_some_and(|r| *r.hash() == d.hash)
                || arrows.ends.get(&key).copied().unwrap_or(d.x) != d.x
                || arrows
                    .end_ys
                    .get(&key)
                    .copied()
                    .unwrap_or_else(|| get_y_axis_pos(*row))
                    != d.y
            {
                continue;
            }
            ends.push(key);
            if let Some(src) = from.extract_rap().filter(|r| !r.is_fn()) {
                supply = arrows
                    .ends
                    .get(&(key.0, *src.hash()))
                    .copied()
                    .or_else(|| rs.layout.get(src.hash()).map(|c| c.x_val));
            }
        }
        // A call icon lives just outside the shifted input. Keep
        // the full icon clear of adjacent columns and sloping arms.
        let room = |dir: i64| {
            let center = (d.x + dir * 49) as f64;
            let row = d.y as f64;
            rs.strokes
                .iter()
                .filter_map(|&((x, y), (u, v))| {
                    if y.min(v) > row + 12. || y.max(v) < row - 12. {
                        return None;
                    }
                    let min = x.min(u);
                    let max = x.max(u);
                    Some((center - center.clamp(min, max)).abs().min(18.) as i64)
                })
                .chain(
                    rs.layout
                        .values()
                        .filter(|c| c.is_ref)
                        .map(|c| (center - (c.x_val + 15) as f64).abs().min(18.) as i64),
                )
                .min()
                .unwrap_or(18)
        };
        let dir = if supply.is_some_and(|x| x > d.x)
            || supply.is_none() && !ends.is_empty() && room(1) > room(-1)
        {
            1
        } else {
            -1
        };
        let mut options = [d.x + 18 * dir, d.x - 18 * dir].into_iter();
        let Some(x) = options.find(|x| {
            *x >= 8
                && *x + 8 <= i64::from(rs.width)
                && dots.iter().enumerate().all(|(j, a)| {
                    i == j
                        || a.y < d.y - 11
                        || a.y > d.y + 20
                        || a.x < d.x.min(*x) - 10
                        || a.x > d.x.max(*x) + 10
                })
        }) else {
            continue;
        };
        choices.push((i, x, ends));
    }
    for (i, x, ends) in choices {
        let d = &mut rs.pending_dots[i];
        let base = std::mem::replace(&mut d.x, x);
        for key in ends {
            arrows.ends.insert(key, x);
        }
        if !rs.plan_only {
            let hollow = !rs.vd.timelines[&d.hash].resource_access_point.is_mut();
            d.staged_stem = Some((base, hollow));
        }
    }
}
