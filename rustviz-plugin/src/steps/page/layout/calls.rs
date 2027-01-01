//! A run is a path of arrows. At most one is not between calls,
//! and that one, when present, fixes an end of the path. No event
//! loses its own caption or its order when signs meet.
use super::*;
use std::collections::BTreeSet;

// One sign on either side of the same clear shaft as for a diamond.
const STEP: usize = 2 * CALL_RADIUS + 24;

pub(super) struct Run {
    items: Vec<Moment>,
    // A second incoming arrow uses up the last free side of a sign.
    open: Option<Port>,
}

pub(super) struct Ink {
    pub dots: Vec<Dot>,
    pub signs: Vec<(usize, Sign)>,
    pub routes: Vec<Route>,
    pub extent: Option<(usize, usize)>,
}

fn pair(m: &Moment) -> bool {
    matches!(
        m.arrow.as_ref(),
        Some(Arrow {
            from: Port::Function(_),
            to: Port::Function(_),
            ..
        })
    )
}

// Only an ordinary operand or result. Construction payments,
// returns of loans and the last input of a joined loan stand alone.
fn step(m: &Moment) -> Option<(Id, &Arrow)> {
    let a = m.arrow.as_ref()?;
    let Fact::Event(id) = a.word.fact else {
        return None;
    };
    (a.returns.is_empty() && !m.construction()).then_some((id, a))
}

pub(super) fn runs(moments: Vec<Moment>, h: &History) -> Vec<Run> {
    let stops: BTreeSet<_> = h
        .gaps
        .iter()
        .map(|g| g.cut)
        .chain(h.closes.iter().map(|c| c.cut))
        .chain(h.shared.ends.iter().map(|end| end.after + 1))
        .collect();
    let mut result: Vec<Run> = vec![];
    for m in moments {
        if let Some(r) = result.last_mut() {
            if r.accepts(&m, &stops) {
                r.items.push(m);
                continue;
            }
        }
        let open = step(&m).and_then(|(_, a)| match (a.from, a.to) {
            (Port::Column(_) | Port::Function(_), p @ Port::Function(_)) => Some(p),
            _ => None,
        });
        result.push(Run {
            items: vec![m],
            open,
        });
    }
    result
}

impl Run {
    fn accepts(&mut self, next: &Moment, stops: &BTreeSet<Id>) -> bool {
        let Some(port) = self.open else { return false };
        let Some((id, a)) = step(next) else {
            return false;
        };
        let last = self.items.last().unwrap();
        if next.row != last.row
            || stops.contains(&id)
            || !step(last).is_some_and(|(k, _)| k + 1 == id)
        {
            return false;
        }
        // Continue from a result or bring two arguments into one
        // call, as in list.push(String::from("eggs")).
        if pair(next) && (a.from == port || a.to == port) {
            self.open = (a.from == port).then_some(a.to);
            return true;
        }
        // A free path can instead meet the consuming call's result
        // on the right of its destination. Never tie two columns
        // together by following a path across both arms.
        if pair(&self.items[0]) && a.from == port && matches!(a.to, Port::Column(_) | Port::Caller)
        {
            self.open = None;
            return true;
        }
        false
    }

    pub fn first(&self) -> &Moment {
        &self.items[0]
    }

    fn anchor(&self) -> Option<usize> {
        if !pair(self.first()) {
            Some(0)
        } else {
            let last = self.items.len() - 1;
            (!pair(&self.items[last])).then_some(last)
        }
    }

    // Separate maxima on the two arms. Each extra sign consumes
    // space only on its own side, even for a very long chain.
    pub fn reserve(&self, arms: &mut [usize], padding: &mut [(usize, usize)]) {
        let Some(i) = self.anchor() else { return };
        let Some(a) = self.items[i].arrow.as_ref() else {
            return;
        };
        use Port::*;
        let extra = STEP * (self.items.len() - 1);
        match (a.from, a.to) {
            (Column(s), p @ (Build(..) | Function(_)))
            | (p @ (Build(..) | Function(_)), Column(s)) => {
                arms[s] = arms[s].max(arm(p, a) + radius(p) + 4);
                let (left, right) = &mut padding[s];
                let side = if i == 0 { left } else { right };
                *side = (*side).max(extra);
            }
            _ => {}
        }
    }

    pub fn place(mut self, x: &[usize], edge: &mut usize) -> Ink {
        let anchor = self.anchor();
        let mut main = anchor
            .and_then(|i| self.items[i].arrow.take())
            .map(|a| Route::new(a, x, edge));
        let extra = STEP * (self.items.len() - 1);
        // A free path with a second input has two anonymous
        // suppliers. Walk it from the left, so they bracket the
        // receiver in argument order. A column fixes its own side.
        let forward = anchor.is_none() && self.items.len() > 1 && self.open.is_none();
        let mut at = match &main {
            Some(r) if anchor == Some(0) => r.end,
            Some(r) => {
                if r.arrow.to == Port::Caller {
                    *edge += extra;
                }
                r.start + extra
            }
            None if anchor.is_none() => {
                let room = CALL_RADIUS + 5;
                let first = *edge + room;
                *edge += 2 * room + extra + STEP;
                if forward {
                    first
                } else {
                    *edge - room
                }
            }
            None => 0,
        };
        let mut ink = Ink {
            dots: vec![],
            signs: vec![],
            routes: vec![],
            extent: None,
        };
        let mut prior = None;
        for (i, m) in self.items.into_iter().enumerate() {
            ink.dots.extend(m.dots);
            let route = if anchor == Some(i) {
                main.take()
            } else {
                let arrow = m.arrow.unwrap();
                let next = if forward { at + STEP } else { at - STEP };
                let (start, end) = if prior == Some((arrow.to, at)) {
                    (next, at)
                } else {
                    (at, next)
                };
                at = next;
                Some(Route { arrow, start, end })
            };
            for s in m.signs {
                let pos = match &route {
                    Some(r) if s.port == r.arrow.to => r.end,
                    Some(r) => r.start,
                    None => {
                        let room = radius(s.port) + 5;
                        *edge += 2 * room;
                        *edge - room
                    }
                };
                if prior != Some((s.port, pos)) {
                    ink.signs.push((pos, s));
                }
            }
            if let Some(r) = route {
                prior = Some((r.arrow.to, r.end));
                let (a, b) = r.extent();
                let (lo, hi) = ink.extent.get_or_insert((a, b));
                *lo = (*lo).min(a);
                *hi = (*hi).max(b);
                ink.routes.push(r);
            }
        }
        ink
    }
}
