//! `if let Some(x) = o && f(&v) { .. } else { .. }`: once `o` matched, the
//! place is on the first arm's lane. When `f(&v)` then turns out false,
//! the path goes over to the other arm. Draw that crossing. It carries what
//! the place is on that very path: moved, if `o` itself went into `x`.
use super::*;
use crate::facts::draw_model::EffectSlot;

/// The lane of `arm` of the branch in the column `hash`.
fn lane(strokes: &[PendingStroke], key: BranchId, arm: usize, hash: u64) -> Option<usize> {
    strokes.iter().position(|p| {
        matches!(p, PendingStroke::Arm(a) if !a.decorative && a.hash == hash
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

/// The same for a dot that also ends a path which leaves the function
/// before `test` is decided (`a && b(&s)? && c`): the path to the test goes
/// past that mark.
fn left_before(b: &SingleBody, d: &SingleDot, test: Location) -> bool {
    let order = &b.model.exec_order;
    let apart = |at: Location| !order.acyclic_reaches(at, test) && !order.acyclic_reaches(test, at);
    let exits = |e: &&EffectId| e.occurrence.exit.is_some_and(apart);
    // (A borrow that ends on the way out goes with that path.)
    let gone = |e: &&EffectId| exits(e) || e.occurrence.successor.is_some_and(apart);
    d.events.iter().any(|e| matches!(*e, "exit_path_drop" | "exit_path_scope_end"))
        && d.identity.effects.iter().any(|e| exits(&e))
        && d.identity.effects.iter().filter(|e| !gone(e))
            .all(|e| order.acyclic_reaches(e.occurrence.successor.unwrap_or(e.occurrence.at), test))
}

/// What a mark on the lane the failed `test` leads to has to do with it.
#[derive(PartialEq)]
enum Mark {
    /// Something ends on the way out of this very test: the path runs into
    /// the mark.
    Own,
    /// It states only the ways out of other tests: the path joins below it.
    Others,
    /// Code past the condition.
    Past,
}

fn mark(b: &SingleBody, d: &SingleDot, test: Location) -> Mark {
    let effects = &d.identity.effects;
    if effects.iter().any(|e| e.occurrence.at == test && e.occurrence.successor.is_some()) {
        return Mark::Own;
    }
    let order = &b.model.exec_order;
    // (A still later test of the same condition isn't on the way either.)
    let later = |at: Location| b.later_tests.iter().any(|t| t.2 == at && b.later_tests.iter().any(|u| u.2 == test && (u.0, u.1) == (t.0, t.1)));
    let other = |e: &EffectId| e.occurrence.successor.is_some_and(|to| !order.acyclic_reaches(to, test)
        && (later(e.occurrence.at) || !order.acyclic_reaches(test, e.occurrence.at)));
    if !effects.is_empty() && effects.iter().all(other) { Mark::Others } else { Mark::Past }
}

/// Whether the place is moved out at `d` on the way to `test`, and has no
/// new value by then.
fn moved(b: &SingleBody, d: &SingleDot, test: Location) -> bool {
    let order = &b.model.exec_order;
    let reaches = |from: Location, to: Location| from == to || order.acyclic_reaches(from, to);
    let effects = &d.identity.effects;
    let stored = |from: Location| effects.iter().any(|e| {
        let at = e.occurrence.at;
        e.role == Fx::Init && at != from && reaches(from, at) && reaches(at, test)
            && matches!(&e.slot, EffectSlot::Place(p) if p.projection.is_empty())
    });
    effects.iter().any(|e| e.role == Fx::Move && reaches(e.occurrence.at, test) && !stored(e.occurrence.at))
}

/// Whether the column `whole` is a value that the column of `d` is a part of.
fn holds(b: &SingleBody, whole: u64, d: &SingleDot, dots: &[SingleDot]) -> bool {
    let typed = |d: &SingleDot| b.model.places.typed(&d.var, &d.locals);
    whole != d.hash && dots.iter().find(|w| w.hash == whole && w.body == d.body).and_then(typed).zip(typed(d))
        .is_some_and(|(whole, part)| part.iter().all(|p| whole.iter().any(|w| w != p && w.contains(p))))
}

/// Whether every part of the value `whole` with a column of its own has been
/// moved out when `test` is decided. Its line is dashed then too.
fn spent(b: &SingleBody, whole: u64, test: Location, dots: &[SingleDot]) -> bool {
    let parts: BTreeSet<u64> = dots.iter().filter(|d| holds(b, whole, d, dots)).map(|d| d.hash).collect();
    // (A part with parts of its own has gone when they have.)
    let mut ends = parts.iter().filter(|&&p| !dots.iter().any(|d| parts.contains(&d.hash) && holds(b, p, d, dots))).peekable();
    ends.peek().is_some() && ends.all(|&p| {
        dots.iter().filter(|d| d.hash == p && !d.dead && d.body == b.function.body.index && before(b, d, test))
            .max_by_key(|d| d.y).is_some_and(|d| moved(b, d, test))
    })
}

/// The crossing from the height of `d` on the lane `from` onto the lane
/// `to`, below what the other paths into that arm state. (`from` is the
/// dot's own lane, or that of the value whose field it is.)
fn crossing(b: &SingleBody, d: &SingleDot, test: Location, from: &PendingArm, to: &PendingArm, dots: &[SingleDot]) -> Option<Vec<PendingArmSeg>> {
    let own = |s: &&PendingArmSeg| !s.seg.paint_only && s.seg.p1.0 == s.seg.p2.0;
    let whole = from.hash != d.hash;
    let at = if whole { (from.segments.iter().find(own)?.seg.p1.0, point(d).1) } else { point(d) };
    let gone = if whole { spent(b, from.hash, test, dots) } else { moved(b, d, test) };
    let down = |s: &&PendingArmSeg| own(s) && s.seg.p1.0 != at.0;
    let x = to.segments.iter().find(down)?.seg.p1.0;
    let ahead: Vec<(f64, Mark)> = dots.iter().filter(|p| p.hash == from.hash && p.x as f64 == x && p.y as f64 >= at.1)
        .map(|p| (p.y as f64, mark(b, p, test))).collect();
    let past = ahead.iter().filter(|m| m.1 == Mark::Past).map(|m| m.0).fold(f64::MAX, f64::min);
    let target = ahead.iter().filter(|m| m.1 == Mark::Own && m.0 < past).map(|m| m.0).fold(f64::MAX, f64::min);
    // Below the dot where there is room, so that an arrow into the dot
    // still has its way from the side.
    let next = dots.iter().filter(|p| p.hash == from.hash && p.x as f64 == at.0 && p.y > d.y).map(|p| p.y as f64).fold(f64::MAX, f64::min);
    let lower = (at.0, at.1 + 22.);
    let below = from.segments.iter().filter(own).find(|s| s.seg.p1.0 == at.0 && s.seg.p1.1 < lower.1 && lower.1 + 20. <= s.seg.p2.1)
        .filter(|s| next >= lower.1 + 20. && target >= lower.1 && (gone || whole || !layout::state_is_dashed(&s.seg.state)));
    let start = if below.is_some() { lower } else { at };
    let mut joins_below = false;
    let mut end = (x, start.1 + if below.is_some() { 16. } else { 24. });
    if target < f64::MAX {
        end.1 = target;
    } else {
        for m in ahead.iter().filter(|m| m.1 == Mark::Others && m.0 > start.1 && m.0 < past) {
            if m.0 + 16. > end.1 { (end.1, joins_below) = (m.0 + 16., true); }
        }
        // Its own first operation is just ahead: into that dot, where there
        // is room for a line.
        if past <= end.1 + 5. && past > at.1 {
            if past < start.1 + 12. { return None; }
            end.1 = past;
        }
    }
    // (Any piece of the lane, also one that `fork_paths` cut off it.)
    let onto = match to.segments.iter().filter(|s| s.seg.p1.0 == x && s.seg.p2.0 == x).find(|s| s.seg.p1.1 <= end.1 && end.1 <= s.seg.p2.1) {
        Some(s) => &s.seg,
        None => {
            // No room before the arms meet: straight to where they do.
            let last = &to.segments.iter().filter(|s| !s.seg.paint_only && s.seg.p1.0 == x && s.seg.p2.0 != x).last()?.seg;
            if last.p1.1 > end.1 || last.p2.1 <= start.1 { return None; }
            end = last.p2;
            last
        }
    };
    // What the place holds when the test fails: as on its own lane, or
    // (that arm has no code) as the other arm starts with it.
    let live = |s: &&PendingArmSeg| !layout::state_is_dashed(&s.seg.state);
    let state = if gone {
        State::FullPrivilege { s: LineState::Uninit }
    } else {
        below.or_else(|| from.segments.iter().filter(own).filter(live).find(|s| s.seg.p1 == at))
            .or_else(|| from.segments.iter().filter(own).filter(live).find(|s| d.at.is_empty() && s.seg.p1.1 <= at.1 && at.1 <= s.seg.p2.1))
            .or_else(|| to.segments.iter().filter(down).find(live))
            .map_or_else(|| onto.state.clone(), |s| s.seg.state.clone())
    };
    let mid = ((start.0 + end.0) / 2., (start.1 + end.1) / 2.);
    let rows = (d.row, d.row);
    let arrives = if joins_below || gone { state.clone() } else { onto.state.clone() };
    Some(vec![ink(start, mid, state, rows), ink(mid, end, arrives, rows)])
}

/// The join on the lane of the dot `i` that closes the last lane beside it
/// with a point of the place before `test`. (Only where the lane goes on
/// usable, as the crossing is drawn.)
fn nested_join(b: &SingleBody, i: usize, test: Location, on: &PendingStroke, dots: &[SingleDot]) -> Option<usize> {
    let d = &dots[i];
    let PendingStroke::Arm(lane) = on else { return None };
    let ran = dots.iter().filter(|p| p.hash == d.hash && !p.dead && !p.exit_spur && p.body == d.body && p.x != d.x && p.y > d.y && before(b, p, test))
        .map(|p| p.y).max()?;
    let (j, join) = dots.iter().enumerate().filter(|(_, p)| p.hash == d.hash && p.x == d.x && p.y >= ran && p.events.contains(&"branch_join"))
        .min_by_key(|(_, p)| p.y)?;
    lane.segments.iter().any(|s| s.seg.p1 == point(join) && s.seg.p1.0 == s.seg.p2.0 && !layout::state_is_dashed(&s.seg.state)).then_some(j)
}

pub(super) fn route(
    dots: &[SingleDot],
    strokes: &mut Vec<PendingStroke>,
    lines: &mut Vec<(Point, Point)>,
    bodies: &[SingleBody],
    display: &BTreeMap<ModelRow, SvgRow>,
) {
    let mut found = Vec::new();
    for b in bodies {
        for &(key, arm, test) in &b.later_tests {
            // The last point of each column on another arm's lane before
            // this test.
            let mut last: BTreeMap<u64, (usize, usize)> = BTreeMap::new();
            let on = |d: &SingleDot| strokes.iter().position(|p| {
                matches!(p, PendingStroke::Arm(a) if !a.decorative && a.hash == d.hash
                    && BranchId(a.branch as u32) == key && a.arm != arm
                    && a.segments.iter().any(|s| !s.seg.paint_only && (s.seg.p1 == point(d) || s.seg.p2 == point(d))
                        // (Nothing is drawn below a move of the whole value.)
                        && (s.seg.p1.0 == s.seg.p2.0 || s.seg.p2 == point(d) && moved(b, d, test))))
            });
            let mut keep = |i: usize, on: usize| {
                let d: &SingleDot = &dots[i];
                if last.get(&d.hash).is_none_or(|&(j, _)| dots[j].y <= d.y) {
                    last.insert(d.hash, (i, on));
                }
            };
            for (i, d) in dots.iter().enumerate() {
                if d.dead || d.drop || d.exit_spur || d.body != b.function.body.index || !before(b, d, test) {
                    continue;
                }
                if let Some(on) = on(d) { keep(i, on); }
            }
            // A `?` in the condition leaves from the lane before the test.
            // The path that doesn't leave goes past its mark.
            for (i, d) in dots.iter().enumerate() {
                if d.dead || d.exit_spur || d.body != b.function.body.index || !left_before(b, d, test) {
                    continue;
                }
                if let Some(on) = on(d) { keep(i, on); }
            }
            // (An `if` inside the condition ran on lanes of its own below
            // that point: the path goes on from where they meet.)
            for (i, on) in last.values_mut() {
                if let Some(j) = nested_join(b, *i, test, &strokes[*on], dots) { *i = j; }
            }
            let marked: BTreeSet<u64> = last.keys().copied().collect();
            for (i, on) in last.into_values() {
                let d = &dots[i];
                // (What a guard only borrowed: `guard_attempt`.)
                if b.guard_arm.contains_key(&test) && !moved(b, d, test) { continue; }
                let PendingStroke::Arm(own) = &strokes[on] else { continue };
                // A value a part was moved out of goes the same way.
                let wholes = strokes.iter().enumerate().filter(|(_, p)| {
                    matches!(p, PendingStroke::Arm(a) if !a.decorative && BranchId(a.branch as u32) == key && a.arm == own.arm
                        && !marked.contains(&a.hash) && moved(b, d, test) && holds(b, a.hash, d, dots))
                }).map(|(i, _)| i);
                for on in std::iter::once(on).chain(wholes) {
                    let PendingStroke::Arm(from) = &strokes[on] else { continue };
                    let Some(PendingStroke::Arm(to)) = lane(strokes, key, arm, from.hash).map(|i| &strokes[i]) else { continue };
                    let Some(parts) = crossing(b, d, test, from, to, dots) else { continue };
                    // (`short` drew it already.)
                    let x = parts[1].seg.p2.0;
                    if from.hash == d.hash && lines.iter().any(|(a, b)| *a == point(d) && a.0 != b.0 && b.0 == x) { continue; }
                    found.push((i, (from.hash, from.owner_key, from.is_member), from.rap.clone(), parts));
                }
            }
            // A value with no mark of its own there: from the row of the last
            // test, where the fork is above it.
            let Some(y) = b.last_test_rows.get(&(key, arm)).filter(|t| t.1 == test)
                .and_then(|t| display.get(&ModelRow(t.0))).map(|&SvgRow(row)| (row, get_y_axis_pos(row))) else { continue };
            for p in strokes.iter() {
                let PendingStroke::Arm(from) = p else { continue };
                if from.decorative || BranchId(from.branch as u32) != key || from.arm == arm || Some(&from.arm) != b.model.test_sides.get(&test) || marked.contains(&from.hash) { continue; }
                let Some(top) = from.segments.iter().filter(|s| !s.seg.paint_only && s.seg.p1.0 == s.seg.p2.0).min_by(|a, b| a.seg.p1.1.total_cmp(&b.seg.p1.1)) else { continue };
                let Some(i) = dots.iter().position(|d| d.hash == from.hash && d.body == b.function.body.index && !d.dead) else { continue };
                let Some(PendingStroke::Arm(to)) = lane(strokes, key, arm, from.hash).map(|i| &strokes[i]) else { continue };
                let mut d = dots[i].clone();
                (d.x, d.y, d.row) = (top.seg.p1.0 as i64, y.1.max(top.seg.p1.1 as i64), y.0);
                (d.identity.effects, d.at, d.events) = Default::default();
                // (What the test does where it holds, a move into its pattern,
                // is behind it: the other path leaves above that mark.)
                if dots.iter().any(|o| !o.dead && o.body == d.body && o.hash == d.hash && (o.x, o.y) == (d.x, d.y)) { d.y -= 10; }
                let Some(parts) = crossing(b, &d, test, from, to, dots) else { continue };
                found.push((i, (from.hash, from.owner_key, from.is_member), from.rap.clone(), parts));
            }
        }
    }
    // One crossing for all the later tests past the same point. A struct can
    // lose its parts one test at a time: moved, if the last of them finds it so.
    found.sort_by_key(|(.., parts)| !layout::state_is_dashed(&parts[0].seg.state));
    for (i, column, rap, parts) in found {
        if parts.iter().any(|p| lines.contains(&(p.seg.p1, p.seg.p2))) { continue; }
        append(&dots[i], rap, parts, strokes, lines);
        if let Some(PendingStroke::Arm(a)) = strokes.last_mut() { (a.hash, a.owner_key, a.is_member) = column; }
    }
}
