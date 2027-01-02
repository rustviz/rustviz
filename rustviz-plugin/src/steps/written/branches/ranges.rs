//! On integers and char every remaining refutation leads to
//! another test of the same place or the one failure continuation.
//! Keep that chain. Its order need not be written order.
use super::*;
use crate::steps::history::Probe;

#[derive(Clone, Copy)]
struct Interval(u128, u128);

impl Interval {
    fn meets(self, other: Self) -> bool {
        self.0 <= other.1 && other.0 <= self.1
    }

    fn remove(self, left: &mut Vec<Self>) -> bool {
        let mut used = false;
        let remaining = std::mem::take(left);
        for item in remaining {
            if !item.meets(self) {
                left.push(item);
                continue;
            }
            used = true;
            if item.0 < self.0 {
                left.push(Self(item.0, self.0 - 1));
            }
            if self.1 < item.1 {
                left.push(Self(self.1 + 1, item.1));
            }
        }
        used
    }
}

struct Domain {
    sign: u128,
    top: u128,
    uncovered: Vec<Interval>,
}

impl Domain {
    fn new<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>) -> Self {
        let bits = ty.primitive_size(tcx).bits();
        let top = if ty.is_char() {
            0x10ffff
        } else {
            u128::MAX >> (128 - bits)
        };
        let sign = if matches!(ty.kind(), ty::Int(_)) {
            1u128 << (bits - 1)
        } else {
            0
        };
        let uncovered = if ty.is_char() {
            vec![Interval(0, 0xd7ff), Interval(0xe000, top)]
        } else {
            vec![Interval(0, top)]
        };
        Self {
            top,
            sign,
            uncovered,
        }
    }
    fn interval(&self, selector: Selector) -> Option<Interval> {
        let top = self.top;
        let rank = |n| n ^ self.sign;
        // Keep the numeric gap in char for the compiler's interval
        // comparisons. Only the usefulness test excludes surrogates.
        let entire = match selector {
            Selector::Rest => Interval(0, top),
            Selector::Bits(n) => Interval(rank(n), rank(n)),
            Selector::Range {
                low,
                high,
                inclusive,
            } => {
                let start = low.map_or(0, |n| rank(n.0));
                let end = match high {
                    None => top,
                    Some(n) => rank(n.0).checked_sub(u128::from(!inclusive))?,
                };
                Interval(start, end)
            }
            _ => return None,
        };
        (entire.0 <= entire.1 && entire.1 <= top).then_some(entire)
    }
}

pub(super) fn scalar<'tcx>(
    tcx: TyCtxt<'tcx>,
    types: &ty::TypeckResults<'tcx>,
    ty: Ty<'tcx>,
    p: &hir::Pat<'tcx>,
) -> Option<Selector> {
    let read = |bound: &hir::PatExpr<'tcx>| {
        let hir::PatExprKind::Lit { lit, negated } = bound.kind else {
            return None;
        };
        bits(
            tcx,
            types.hir_owner.def_id,
            lit.node,
            ty,
            negated,
            bound.span,
        )
    };
    match p.kind {
        P::Wild | P::Binding(_, _, _, None) => Some(Selector::Rest),
        P::Expr(e) => Some(Selector::Bits(read(e)?)),
        P::Range(a, b, end) => {
            use crate::steps::history::Limit;
            let low = match a {
                Some(x) => Some(Limit(read(x)?)),
                None => None,
            };
            let high = match b {
                Some(x) => Some(Limit(read(x)?)),
                None => None,
            };
            let inclusive = end == hir::RangeEnd::Included;
            // THIR lowers just this finite singleton to equality.
            Some(match (low, high) {
                (Some(x), Some(y)) if inclusive && x == y => Selector::Bits(x.0),
                _ => Selector::Range {
                    low,
                    high,
                    inclusive,
                },
            })
        }
        _ => None,
    }
}

// The first covered candidate, when even a subset of unguarded
// literal patterns suffices to cover it. A guard proves nothing
// about coverage of later arms.
pub(in crate::steps) fn covered<'tcx>(
    tcx: TyCtxt<'tcx>,
    types: &ty::TypeckResults<'tcx>,
    subject: Ty<'tcx>,
    arms: &[hir::Arm<'tcx>],
) -> Option<Span> {
    let ty = subject.peel_refs();
    if arms.len() > MAX_LANES || !matches!(ty.kind(), ty::Int(..) | ty::Uint(..) | ty::Char) {
        return None;
    }
    let mut domain = Domain::new(tcx, ty);
    for a in arms.iter().filter(|a| a.guard.is_none()) {
        let mut p = a.pat;
        while let P::Ref(q, ..) | P::Binding(_, _, _, Some(q)) = p.kind {
            p = q;
        }
        if !matches!(p.kind, P::Wild | P::Binding(..)) && types.node_type_opt(p.hir_id) != Some(ty)
        {
            continue;
        }
        let Some(test) = scalar(tcx, types, ty, p).and_then(|s| domain.interval(s)) else {
            continue;
        };
        if !test.remove(&mut domain.uncovered) {
            return Some(a.pat.span);
        }
    }
    None
}

enum Test {
    Values(Vec<usize>),
    Bounds(usize),
}

// At each test distribute only the longest decidable prefix.
// A later switch cannot cross the boundary of that prefix,
// even if the next key would fit in the same table.
fn split(mut pending: &[usize], keys: &[Selector], spans: &[Interval], tests: &mut Vec<Test>) {
    while let Some(&head) = pending.first() {
        let mut fallback = vec![];
        let mut values = vec![];
        let hit = |i: usize, j: usize| spans[i].meets(spans[j]);
        let range = matches!(keys[head], Selector::Range { .. });
        let mut n = 0;
        for &i in pending {
            if range {
                if i != head {
                    if hit(i, head) {
                        break;
                    }
                    fallback.push(i);
                }
            } else if matches!(keys[i], Selector::Bits(_)) {
                if fallback.iter().any(|&j| hit(i, j)) {
                    break;
                }
                values.push(i);
            } else {
                if values.iter().any(|&j| hit(i, j)) {
                    break;
                }
                fallback.push(i);
            }
            n += 1;
        }
        tests.push(if range {
            Test::Bounds(head)
        } else {
            Test::Values(values)
        });
        split(&fallback, keys, spans, tests);
        pending = &pending[n..];
    }
}

pub(super) fn plan<'tcx>(
    tcx: TyCtxt<'tcx>,
    ty: Ty<'tcx>,
    arms: &mut [Alternative],
    bad: (crate::steps::Reason, Span),
) -> Check<()> {
    // A flat table of distinct integer or char keys with a
    // fallback has no bound comparisons, including when written
    // with closed singleton syntax. Keep its existing size rule.
    if !arms.iter().any(|a| {
        matches!(
            a.label,
            Label::Case {
                selector: Selector::Range { .. },
                ..
            } | Label::Let {
                selector: Selector::Range { .. },
                ..
            }
        )
    }) {
        return if matches!(
            arms.last().map(|a| a.label),
            Some(
                Label::Skip
                    | Label::Else
                    | Label::Case {
                        selector: Selector::Rest,
                        ..
                    }
            )
        ) {
            Ok(())
        } else {
            Err(bad)
        };
    }
    if arms.len() > MAX_LANES {
        return Err((ArmLimit(arms.len()), bad.1));
    }
    let mut domain = Domain::new(tcx, ty);
    let mut keys = vec![];
    let mut spans = vec![];
    let mut rest = None;
    for (i, a) in arms.iter().enumerate() {
        let selector = match a.label {
            Label::Let { selector, .. } | Label::Case { selector, .. } => selector,
            Label::Skip | Label::Else => Selector::Rest,
            _ => return Err(bad),
        };
        if selector == Selector::Rest {
            rest = Some(i);
        }
        let entire = domain.interval(selector).ok_or(bad)?;
        if !entire.remove(&mut domain.uncovered) {
            return Err(bad);
        }
        spans.push(entire);
        keys.push(selector);
    }
    if !domain.uncovered.is_empty() {
        return Err(bad);
    }
    let ids: Vec<_> = (0..rest.unwrap_or(arms.len())).collect();
    let mut tests = vec![];
    split(&ids, &keys, &spans, &mut tests);

    // Only a failed test can stop after the first bound. Share
    // its longest prefix until the cost of the entire function
    // is known. A tested key has a unique arrival per prefix.
    let mut path = Vec::new();
    let stage = |test| Stage {
        test,
        optional: false,
    };
    for test in tests {
        match test {
            Test::Values(group) => {
                path.push(stage(Probe::Keys(group.clone())));
                for i in group {
                    arms[i].checks = path.clone();
                }
            }
            Test::Bounds(i) => {
                let Selector::Range { low, high, .. } = keys[i] else {
                    return Err(bad);
                };
                if low.is_some() {
                    path.push(stage(Probe::Low(i)));
                }
                if high.is_some() {
                    path.push(stage(Probe::High(i)));
                }
                arms[i].checks = path.clone();
                if low.is_some() && high.is_some() {
                    path.last_mut().ok_or(bad)?.optional = true;
                }
            }
        }
    }
    if let Some(i) = rest {
        arms[i].checks = path;
    }
    Ok(())
}
