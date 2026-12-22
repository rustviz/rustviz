//! The guards no rule above has drawn. A failed guard can miss the next arm
//! altogether, because its pattern can't match any more, or lead to several
//! arms that still can. Ask the compiler's edges which arms those are.
use super::*;
use rustc_middle::mir::BasicBlock;

struct Failure<'a> {
    key: Key,
    /// What the chosen arm does with the value once the guard has passed.
    taken: Vec<&'a EffectId>,
    /// Whether the dot states something from before the test, and whether
    /// what it states is the guard's at all.
    before: bool,
    read: bool,
    /// The blocks that only a failed guard runs.
    blocks: &'a BTreeSet<BasicBlock>,
}

fn failure<'a>(b: &'a SingleBody, d: &'a SingleDot) -> Option<Failure<'a>> {
    let key = guard_split::arm(d)?;
    let blocks = &b.guard_false_blocks.get(&key)?.0;
    if !b.match_branches.contains(&key.0) {
        return None;
    }
    let cfg = &b.model.exec_order;
    let own = |at: &Location| b.guard_arm.get(at) == Some(&key);
    let failed = |to: BasicBlock| {
        blocks
            .iter()
            .any(|&f| f == to || cfg.block_dag_reaches(f, to))
    };
    let tested = |from: BasicBlock| {
        b.switch_terminators
            .iter()
            .any(|s| own(s) && (s.block == from || cfg.block_dag_reaches(from, s.block)))
    };
    let mut taken = Vec::new();
    let mut read = false;
    let mut before = false;
    for e in &d.identity.effects {
        let at = &e.occurrence;
        let after = at.successor.map_or(at.at.block, |s| s.block);
        if tested(after) {
            // (A reference that is done before the test has no line to
            // carry on, and a value the guard itself takes is gone on it.)
            if !matches!(e.role, Fx::Borrow | Fx::BorrowEnd | Fx::Copy) {
                return None;
            }
            before = true;
            read |= own(&at.at) && e.role != Fx::Copy;
        } else if e.role == Fx::BorrowEnd && own(&at.at) {
            before = true;
            read = true;
        } else if failed(after) {
            return None;
        } else {
            taken.push(e);
        }
    }
    // (A value whose parts the pattern takes has no read of its own. The
    // guard looks at one of the parts. A temporary is only ever matched.)
    let parent = taken.iter().any(|e| {
        let at = e.occurrence.at;
        e.role == Fx::Move
            && matches!(&e.slot, EffectSlot::Place(p) if b.model.ends.iter().any(|x| {
                own(&x.occurrence.at) && x.borrowed.as_ref().is_some_and(|q| q.local == p.local)
            }) || d.locals.iter().any(|l| b.temp_sources.contains_key(l)))
            && b.arm_entries.contains(&(key.0, key.1, at.block))
            && b.switch_terminators
                .iter()
                .any(|s| own(s) && cfg.dominates(*s, at))
    });
    Some(Failure {
        key,
        taken,
        before,
        read: read || parent,
        blocks,
    })
}

/// Whether the failed guard leads to arm `m` before it meets another guard.
fn leads(b: &SingleBody, f: &Failure, m: usize, lane: &[&SingleDot]) -> bool {
    if lane.iter().any(|t| ends_here(b, f, t)) {
        return true;
    }
    let branch = f.key.0;
    let mut todo: Vec<_> = b
        .arm_entries
        .iter()
        .filter(|e| (e.0, e.1) == (branch, m))
        .map(|e| e.2)
        .collect();
    // (An arm nothing tests for has no entry of its own. What its dots
    // state is on its path then.)
    if todo.is_empty() {
        todo = lane
            .iter()
            .flat_map(|t| &t.identity.effects)
            .map(|e| {
                let at = &e.occurrence;
                at.successor.map_or(at.at.block, |s| s.block)
            })
            .collect();
    }
    // (`_ => continue` can have neither. It is where a failure goes that
    // leads to no other arm.)
    let cfg = &b.model.exec_order;
    if todo.is_empty() {
        let known: BTreeSet<_> = b
            .arm_entries
            .iter()
            .filter(|e| e.0 == branch)
            .map(|e| e.1)
            .collect();
        return b
            .arm_labels
            .get(&branch)
            .is_some_and(|labels| (0..labels.len()).all(|a| a == m || known.contains(&a)))
            && f.blocks.iter().any(|&from| {
                !b.arm_entries
                    .iter()
                    .any(|e| e.0 == branch && (e.2 == from || cfg.block_dag_reaches(from, e.2)))
            });
    }
    let guarded: BTreeSet<_> = b
        .guard_arm
        .iter()
        .filter(|(_, k)| k.0 == branch && k.1 != f.key.1 && k.1 != m)
        .map(|(at, _)| at.block)
        .collect();
    let mut seen = BTreeSet::new();
    while let Some(block) = todo.pop() {
        if f.blocks.contains(&block) {
            return true;
        }
        if seen.insert(block) {
            todo.extend(
                cfg.preds(block)
                    .iter()
                    .filter(|&&p| !guarded.contains(&p) && cfg.block_dag_reaches(p, block)),
            );
        }
    }
    false
}

/// Whether the dot only states ends of this guard's own borrows.
fn ends_here(b: &SingleBody, f: &Failure, t: &SingleDot) -> bool {
    let all = &t.identity.effects;
    !all.is_empty()
        && all
            .iter()
            .all(|e| e.role == Fx::BorrowEnd && b.guard_arm.get(&e.occurrence.at) == Some(&f.key))
}

/// One arm the failed guard leads to.
struct Target {
    stroke: usize,
    end: usize,
    x: f64,
    /// The arm has a way in past the guard as well.
    bypassed: bool,
    /// The dot that ends the guard's borrow on this way.
    release: Option<usize>,
    /// Whether the arm has any dot at this height.
    dot: bool,
}

fn column(a: &PendingArm, x: f64, y: f64) -> Option<usize> {
    a.segments.iter().position(|s| {
        let q = &s.seg;
        !s.is_jump && q.p1.0 == x && q.p2.0 == x && q.p2.1 >= y
    })
}

/// Whether the approach up to `end` can start at this height instead: its
/// strokes follow each other and are vertical below it.
fn free(a: &PendingArm, end: usize, x: f64, y: f64, lines: &[(Point, Point)]) -> bool {
    let part = &a.segments[..=end];
    part.windows(2).all(|p| p[0].seg.p2 == p[1].seg.p1)
        && part.iter().all(|s| {
            let q = &s.seg;
            !s.is_jump
                && (q.p2.1 <= y || q.p1.0 == x && q.p2.0 == x)
                && lines.contains(&(q.p1, q.p2))
        })
}

/// Lanes strictly between the two points that run through this height.
fn crossed(strokes: &[PendingStroke], hash: u64, from: Point, x: f64) -> BTreeSet<i64> {
    let mut above = BTreeSet::new();
    let mut below = BTreeSet::new();
    for s in strokes {
        let PendingStroke::Arm(a) = s else { continue };
        if a.hash != hash {
            continue;
        }
        for s in &a.segments {
            let (p, q) = (s.seg.p1, s.seg.p2);
            if p.0 != q.0 || p.0 <= from.0 || x <= p.0 {
                continue;
            }
            let (top, end) = (p.1.min(q.1), p.1.max(q.1));
            if top < from.1 && from.1 <= end {
                above.insert(p.0 as i64);
            }
            if top <= from.1 && from.1 < end {
                below.insert(p.0 as i64);
            }
        }
    }
    above.intersection(&below).copied().collect()
}

const HOP: f64 = 9.;

/// A level line from `from` to `x`, with a small arc over a lane on its way.
fn level(from: Point, x: f64, over: Option<i64>, state: &State, row: usize) -> Vec<PendingArmSeg> {
    let mut at = vec![from];
    if let Some(mid) = over {
        const PARTS: usize = 8;
        at.extend((0..=PARTS).map(|i| {
            let turn = std::f64::consts::PI * i as f64 / PARTS as f64;
            (mid as f64 - HOP * turn.cos(), from.1 - HOP * turn.sin())
        }));
    }
    at.push((x, from.1));
    at.windows(2)
        .map(|p| ink(p[0], p[1], state.clone(), (row, row)))
        .collect()
}

fn connect(
    i: usize,
    b: &SingleBody,
    dots: &mut [SingleDot],
    strokes: &mut Vec<PendingStroke>,
    lines: &mut Vec<(Point, Point)>,
    arrows: &mut ModelArrows,
) -> Option<()> {
    let d = &dots[i];
    let f = failure(b, d)?;
    let (branch, first) = f.key;
    let (l, pos) = [false, true]
        .into_iter()
        .find_map(|r| find_lane(strokes, f.key, d, false, r))?;
    let PendingStroke::Arm(left) = &strokes[l] else {
        return None;
    };
    // (An earlier guard can have moved the start of this arm's lane.)
    let fork = strokes
        .iter()
        .filter_map(|s| match s {
            PendingStroke::Arm(a)
                if !a.decorative && a.hash == d.hash && BranchId(a.branch as u32) == branch =>
            {
                Some(a.segments.first()?.seg.p1)
            }
            _ => None,
        })
        .min_by(|p, q| p.1.total_cmp(&q.1))?;
    let (x, y) = point(d);
    // Another rule has drawn it already, or another row of the same guard:
    // it fails once, after all it reads.
    let rows = dots
        .iter()
        .filter(|t| {
            !t.dead
                && t.body == d.body
                && t.hash == d.hash
                && guard_split::arm(t) == Some(f.key)
                && t.identity
                    .effects
                    .iter()
                    .any(|e| b.guard_arm.get(&e.occurrence.at) == Some(&f.key))
        })
        .map(|t| t.y as f64)
        .fold((y, y), |(a, b), t| (a.min(t), b.max(t)));
    let drawn = strokes.iter().any(|s| {
        let PendingStroke::Arm(a) = s else {
            return false;
        };
        a.hash == d.hash
            && (a.decorative || BranchId(a.branch as u32) == branch && a.arm > first)
            && a.segments.iter().any(|s| {
                let (p, q) = (s.seg.p1, s.seg.p2);
                p != fork && p.0 == x && q.0 > x + 8. && p.1 >= rows.0 - 13. && p.1 < rows.1 + 60.
            })
    });
    if drawn {
        return None;
    }
    let issued = d
        .events
        .iter()
        .any(|e| ["static_lend", "mutable_lend"].contains(e));
    let takes = f
        .taken
        .iter()
        .any(|e| matches!(e.role, Fx::Move | Fx::Copy));
    // (The guard may only read what was borrowed before the match, `best`
    // in `match &shortest { Some(best) if best.len() > 3 => ..`. That
    // borrow still ends when it fails.)
    if !f.read
        && !dots.iter().any(|t| {
            !t.dead
                && t.body == d.body
                && t.hash == d.hash
                && t.row == d.row
                && guard_split::arm(t).is_some_and(|k| k.0 == branch && k.1 > first)
                && ends_here(b, &f, t)
        })
    {
        return None;
    }
    // (Arrows that stay on this dot take the height beside it.)
    let out = leaving(d, arrows);
    // (`route` says where the guard's own dot is.)
    // (The end of the guard's borrow can have a row of its own, `n > 1` on
    // the line above the arm's `=>`. The line belongs there.)
    let earlier = dots
        .iter()
        .filter(|t| {
            !t.dead
                && t.body == d.body
                && t.hash == d.hash
                && t.y < d.y
                && guard_split::arm(t).is_some_and(|k| k.0 == branch && k.1 > first)
                && ends_here(b, &f, t)
        })
        .map(|t| t.y)
        .max();
    // (Unless the guard still reads the value below it.)
    let reads_below = |end: i64| {
        dots.iter().any(|t| {
            !t.dead
                && t.body == d.body
                && t.hash == d.hash
                && t.y > end
                && guard_split::arm(t) == Some(f.key)
                && t.identity.effects.iter().any(|e| {
                    e.role == Fx::Borrow && b.guard_arm.get(&e.occurrence.at) == Some(&f.key)
                })
        })
    };
    if earlier.is_some_and(reads_below) {
        return None;
    }
    let row_y = earlier.unwrap_or(d.y);
    // (Some moves have an arrow that can't leave from a lower disk.)
    let mut ids = BTreeSet::new();
    for e in &f.taken {
        if matches!(e.role, Fx::Move | Fx::Copy) {
            ids.extend(transfer(b, d, arrows, e));
        }
    }
    let stuck = takes && ids.is_empty() && out > 0;
    let covers = |at: f64| {
        left.segments[..=pos].iter().any(|s| {
            let q = &s.seg;
            q.p1.0 == x && q.p2.0 == x && q.p1.1 <= at && at <= q.p2.1
        })
    };
    let above = earlier.is_some()
        || !takes && (!f.before || out > 0 && covers(y - 12.))
        || stuck
        || takes && !issued && !on_axis(dots, strokes, d);
    let from = match earlier {
        Some(y) => (x, y as f64),
        None if above => (x, y - 12.),
        None => (x, y),
    };
    if above && !covers(from.1) {
        return None;
    }

    let mut targets: Vec<Target> = Vec::new();
    for (stroke, s) in strokes.iter().enumerate() {
        let PendingStroke::Arm(a) = s else { continue };
        if a.decorative
            || a.hash != d.hash
            || a.rap.is_ref() != left.rap.is_ref()
            || BranchId(a.branch as u32) != branch
            || a.arm <= first
            || a.segments.first().is_none_or(|s| s.seg.p1 != fork)
        {
            continue;
        }
        let lane: Vec<_> = dots
            .iter()
            .filter(|t| {
                !t.dead
                    && t.body == d.body
                    && t.hash == d.hash
                    && guard_split::arm(t) == Some((branch, a.arm))
            })
            .collect();
        if !leads(b, &f, a.arm, &lane) {
            continue;
        }
        let ax = a
            .segments
            .iter()
            .find(|s| s.seg.p1.0 == s.seg.p2.0)?
            .seg
            .p1
            .0;
        let bypassed = b
            .guard_bypassed_arms
            .get(&f.key)
            .is_some_and(|m| m.contains(&a.arm));
        let here = one(dots.iter().enumerate().filter(|(_, t)| {
            !t.dead
                && t.body == d.body
                && t.hash == d.hash
                && (t.row == d.row || earlier.is_some())
                && guard_split::arm(t) == Some((branch, a.arm))
                && (t.y - row_y).abs() < 13
        }));
        if here.is_some_and(|(_, t)| t.y != row_y || t.exit_spur || t.drop) {
            return None;
        }
        // (A dot that also ends the borrow of another guard stays where the
        // ways into its arm meet.)
        let release = here.filter(|(_, t)| ends_here(b, &f, t)).map(|(k, _)| k);
        targets.push(Target {
            stroke,
            end: column(a, ax, from.1)?,
            x: ax,
            bypassed,
            release,
            dot: here.is_some(),
        });
    }
    targets.sort_by(|a, b| a.x.total_cmp(&b.x));
    // (The end of a borrow has its place on the way into one arm.)
    let split = targets.len() > 1;
    if targets.is_empty()
        || targets[0].x - x < 36.
        || split && targets.iter().any(|t| t.release.is_some())
    {
        return None;
    }
    let mut hops = Vec::new();
    let mut start = from;
    for t in &targets {
        let mut over = crossed(strokes, d.hash, start, t.x).into_iter();
        let hop = over.next();
        if over.next().is_some()
            || hop.is_some_and(|m| (m as f64) - start.0 < HOP + 6. || t.x - (m as f64) < HOP + 6.)
        {
            return None;
        }
        let PendingStroke::Arm(right) = &strokes[t.stroke] else {
            return None;
        };
        let covers = right.segments.iter().any(|s| {
            let q = &s.seg;
            q.p1.0 == t.x && q.p2.0 == t.x && q.p1.1 <= from.1 && from.1 <= q.p2.1
        });
        if !(if t.bypassed {
            covers
        } else {
            free(right, t.end, t.x, from.1, lines)
        }) {
            return None;
        }
        hops.push(hop);
        start = (t.x, from.1);
    }
    if hops.iter().flatten().count() > 1 {
        return None;
    }

    // Everything is known to fit. The arrows of the arm start at a disk below.
    let shared = targets.iter().any(|t| t.release.is_some());
    let full = State::FullPrivilege { s: LineState::Full };
    let held = if shared { loan() } else { full.clone() };
    let (rap, row, hash) = (left.rap.clone(), d.row, d.hash);
    let mut port = None;
    if takes && !above {
        let tail = (d.x, d.y + 12);
        // (A value whose parts are moved can have no arrow of its own.)
        if !ids.is_empty() {
            if dots
                .iter()
                .any(|p| (tail.0 - p.x).abs() < 12 && (tail.1 - p.y).abs() < 12)
            {
                return None;
            }
            port = Some((ids, tail, lower_port(d, left, pos, &held, lines)?));
        }
    }
    let d = dots[i].clone();
    if let Some((ids, tail, (piece, next))) = port {
        if let (Some(line), PendingStroke::Arm(left)) = (next, &mut strokes[l]) {
            let q = &mut left.segments[pos + 1].seg;
            q.p1.1 = tail.1 as f64;
            lines[line].0 = q.p1;
        }
        if let Some(piece) = piece {
            append(&d, rap.clone(), vec![piece], strokes, lines);
        }
        for id in ids {
            arrows.end_ys.insert((id, hash), tail.1);
        }
        dots[i].exit_spur = true;
        dots[i].exit_junction = Some(tail);
    }
    let mut start = from;
    for (t, hop) in targets.iter().zip(hops) {
        if t.bypassed {
            // The end of the borrow belongs to the failed guard, not to
            // the other way into this arm.
            if let Some(k) = t.release {
                let free = hop.map_or(start.0, |m| m as f64 + HOP);
                let mid = ((free + t.x) / 2.).round();
                let mut parts = level(start, mid, hop, &held, row);
                parts.push(ink((mid, from.1), (t.x, from.1), full.clone(), (row, row)));
                append(&d, rap.clone(), parts, strokes, lines);
                (dots[k].x, dots[k].y) = (mid as i64, from.1 as i64);
            } else {
                append(
                    &d,
                    rap.clone(),
                    level(start, t.x, hop, &held, row),
                    strokes,
                    lines,
                );
            }
        } else if let PendingStroke::Arm(right) = &mut strokes[t.stroke] {
            let to = (
                t.x,
                if t.release.is_some() {
                    row_y as f64
                } else {
                    from.1 + 30.
                },
            );
            let line = |s: &PendingArmSeg| (s.seg.p1, s.seg.p2);
            let part = guard_carry::corner(right, t.end, start, to, lines);
            let mut parts: Vec<_> = part.into_iter().collect();
            if let Some(m) = hop {
                // The level part keeps its strokes on both sides of the arc.
                let state = right.segments[0].seg.state.clone();
                let stop = if to.1 == start.1 { t.x - 2.5 } else { t.x };
                if parts.is_empty() {
                    let above: Vec<_> = (0..=t.end)
                        .filter(|&k| {
                            right.segments[k].seg.p1.1 == from.1
                                && right.segments[k].seg.p2.1 == from.1
                        })
                        .collect();
                    let left_of = m as f64 - HOP;
                    let right_of = m as f64 + HOP;
                    let n = above.len();
                    let cut = if n == 1 { 1 } else { n - 1 };
                    let mut prev = start;
                    for (at, &k) in above.iter().enumerate() {
                        let old = line(&right.segments[k]);
                        let (p, q) = if n == 1 || at >= cut {
                            ((right_of, from.1), (stop, from.1))
                        } else {
                            let share = (at + 1) as f64 / cut as f64;
                            (prev, (start.0 + share * (left_of - start.0), from.1))
                        };
                        (right.segments[k].seg.p1, right.segments[k].seg.p2) = (p, q);
                        if let Some(l) = lines.iter_mut().find(|l| **l == old) {
                            *l = (p, q);
                        }
                        prev = q;
                    }
                    if n == 1 {
                        parts.push(ink(start, (left_of, from.1), state.clone(), (row, row)));
                    }
                    parts.extend(
                        level((left_of, from.1), right_of, Some(m), &state, row)
                            .into_iter()
                            .filter(|s| s.seg.p1 != s.seg.p2),
                    );
                } else {
                    parts = level(start, stop, hop, &state, row);
                }
            }
            if !parts.is_empty() {
                append(&d, rap.clone(), parts, strokes, lines);
            }
        }
        start = (t.x, from.1);
    }
    Some(())
}

/// How many arrows to other columns leave from this very dot.
pub(super) fn leaving(d: &SingleDot, arrows: &ModelArrows) -> usize {
    arrows
        .events
        .iter()
        .filter(|(row, e)| {
            let (from, to) = e.endpoints();
            let own = |r: &ResourceTy| r.extract_rap().is_some_and(|r| *r.hash() == d.hash);
            *row == d.row
                && own(from)
                && to.extract_rap().is_some_and(|r| !r.is_fn())
                && arrows.ends.get(&(e.id(), d.hash)) == Some(&d.x)
        })
        .count()
}

pub(super) fn route(
    dots: &mut [SingleDot],
    strokes: &mut Vec<PendingStroke>,
    lines: &mut Vec<(Point, Point)>,
    bodies: &[SingleBody],
    arrows: &mut ModelArrows,
) {
    // (From the right, as in guard_carry, and from the last row up.)
    let mut order: Vec<_> = (0..dots.len())
        .filter(|&i| !dots[i].dead && !dots[i].exit_spur && !dots[i].drop)
        .collect();
    order.sort_by_key(|&i| std::cmp::Reverse((dots[i].x, dots[i].y)));
    for i in order {
        let body = bodies
            .iter()
            .find(|b| b.function.body.index == dots[i].body && !b.guard_false_blocks.is_empty());
        if let Some(b) = body {
            connect(i, b, dots, strokes, lines, arrows);
        }
    }
    for i in 0..dots.len() {
        argument(i, dots, strokes, bodies, arrows);
    }
}

/// A copy passed to a call of the guard has no end of its own on the matched
/// value's column. It leaves from the guard's dot, never from the empty axis
/// between the arms.
fn argument(
    i: usize,
    dots: &[SingleDot],
    strokes: &[PendingStroke],
    bodies: &[SingleBody],
    arrows: &mut ModelArrows,
) -> Option<()> {
    let d = &dots[i];
    if d.dead {
        return None;
    }
    let key = guard_split::arm(d)?;
    let b = bodies.iter().find(|b| b.function.body.index == d.body)?;
    let mut ends = Vec::new();
    for (row, event) in &arrows.events {
        let GivenArrow::Copy { from, id, .. } = event else {
            continue;
        };
        if *row != d.row
            || from.extract_rap().is_none_or(|r| *r.hash() != d.hash)
            || arrows.ends.contains_key(&(*id, d.hash))
        {
            continue;
        }
        let Some(inst) = arrows.instances.get(id) else {
            continue;
        };
        if inst.body == d.body
            && !inst.records.is_empty()
            && inst.records.iter().all(|&r| {
                b.model.arrow_records[r]
                    .effect
                    .as_ref()
                    .is_some_and(|e| b.guard_arm.get(&e.occurrence.at) == Some(&key))
            })
        {
            ends.push(*id);
        }
    }
    let issued = d.events.contains(&"static_lend");
    let y = if issued || d.exit_spur || on_axis(dots, strokes, d) {
        d.y
    } else {
        d.y - 12
    };
    for id in ends {
        arrows.ends.insert((id, d.hash), d.x);
        arrows.end_ys.insert((id, d.hash), y);
    }
    Some(())
}
