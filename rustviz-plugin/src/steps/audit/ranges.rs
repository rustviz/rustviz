//! Rebuild the integral partitions from typed patterns, without
//! reading either test plan. Use offsets from the type minimum.
//! In particular the first signed key has rank zero.
use super::*;
use history::{Label, Limit, Probe, Selector};
use rustc_hir::{self as hir, ExprKind as E, PatKind as P};
use rustc_middle::ty::{self, Ty, TyCtxt, TypeckResults};

#[derive(Clone, Copy)]
struct Candidate {
    low: u128,
    high: u128,
    key: Selector,
}

struct Domain {
    base: u128,
    last: u128,
    character: bool,
}

fn inner<'tcx>(mut p: &'tcx hir::Pat<'tcx>) -> &'tcx hir::Pat<'tcx> {
    while let P::Binding(_, _, _, Some(q)) | P::Ref(q, ..) = p.kind {
        p = q;
    }
    p
}

impl Domain {
    fn new<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>) -> Option<Self> {
        if !matches!(ty.kind(), ty::Int(..) | ty::Uint(..) | ty::Char) {
            return None;
        }
        let (base, positive) = ty.numeric_min_and_max_as_bits(tcx)?;
        Some(Self {
            base,
            last: base | positive,
            character: ty.is_char(),
        })
    }

    fn literal(&self, e: &hir::PatExpr<'_>) -> Option<u128> {
        use rustc_ast::LitKind::*;
        let hir::PatExprKind::Lit { lit, negated } = e.kind else {
            return None;
        };
        let magnitude = match lit.node {
            Byte(b) => u128::from(b),
            Int(n, _) => n.0,
            Char(c) => u128::from(c),
            _ => return None,
        };
        let value = if negated {
            magnitude.wrapping_neg()
        } else {
            magnitude
        };
        Some(if self.character {
            value
        } else {
            value & self.last
        })
    }

    fn decode(&self, p: Option<&hir::Pat<'_>>) -> Option<Candidate> {
        let ordinal = |v: u128| {
            v.wrapping_add(self.base) & if self.character { u128::MAX } else { self.last }
        };
        let point = |n| Candidate {
            low: ordinal(n),
            high: ordinal(n),
            key: Selector::Bits(n),
        };
        let all = Candidate {
            low: 0,
            high: self.last,
            key: Selector::Rest,
        };
        let Some(p) = p else { return Some(all) };
        let c = match p.kind {
            P::Wild | P::Binding(_, _, _, None) => all,
            P::Expr(e) => point(self.literal(e)?),
            P::Range(a, b, end) => {
                let inclusive = end == hir::RangeEnd::Included;
                let mut c = all;
                let mut low = None;
                let mut high = None;
                if let Some(a) = a {
                    let v = self.literal(a)?;
                    c.low = ordinal(v);
                    low = Some(Limit(v));
                }
                if let Some(b) = b {
                    let v = self.literal(b)?;
                    c.high = ordinal(v).checked_sub(u128::from(!inclusive))?;
                    high = Some(Limit(v));
                }
                c.key = match low {
                    Some(n) if high == low && inclusive => Selector::Bits(n.0),
                    _ => Selector::Range {
                        low,
                        high,
                        inclusive,
                    },
                };
                c
            }
            _ => return None,
        };
        (c.low <= c.high && c.high <= self.last).then_some(c)
    }

    fn coverage(&self) -> Vec<(u128, u128)> {
        if self.character {
            vec![(0xd800, 0xdfff)]
        } else {
            vec![]
        }
    }
}

// Find an ordered cover by previous (possibly overlapping)
// intervals. The initial cover already excludes surrogates.
fn contained(earlier: &[(u128, u128)], c: Candidate) -> bool {
    let mut sought = c.low;
    for &(a, b) in earlier {
        if a > sought {
            return false;
        }
        if b >= c.high {
            return true;
        }
        if b >= sought {
            sought = b + 1;
        }
    }
    false
}

pub(super) fn covered<'tcx>(
    tcx: TyCtxt<'tcx>,
    types: &TypeckResults<'tcx>,
    subject: Ty<'tcx>,
    arms: &[hir::Arm<'tcx>],
) -> Option<usize> {
    if arms.len() > 8 {
        return None;
    }
    let t = subject.peel_refs();
    let domain = Domain::new(tcx, t)?;
    let mut witnessed = domain.coverage();
    for (i, a) in arms.iter().enumerate() {
        if a.guard.is_some() {
            continue;
        }
        let p = inner(a.pat);
        let Some(c) = domain.decode(Some(p)) else {
            continue;
        };
        if c.key != Selector::Rest && types.node_type_opt(p.hir_id) != Some(t) {
            continue;
        }
        if contained(&witnessed, c) {
            return Some(i);
        }
        witnessed.push((c.low, c.high));
        witnessed.sort_unstable();
    }
    None
}

// Keep rows in written order here. Test indices in the
// history use the rank of the selector among its siblings.
pub(super) struct Matrix {
    keys: Vec<Selector>,
    rank: Vec<usize>,
    rows: Vec<std::ops::Range<usize>>,
    units: Vec<Vec<usize>>,
    weights: Vec<usize>,
    pub counts: Vec<usize>,
}

fn tag<'tcx>(
    types: &TypeckResults<'tcx>,
    def: ty::AdtDef<'tcx>,
    pat: Option<&hir::Pat<'tcx>>,
) -> Option<Candidate> {
    use rustc_hir::def::Res;
    let key = match pat.map(|p| p.kind) {
        None | Some(P::Wild | P::Binding(_, _, _, None)) => Selector::Rest,
        _ => {
            let p = pat?;
            let (q, id) = match p.kind {
                P::Expr(e) => {
                    let hir::PatExprKind::Path(ref q) = e.kind else {
                        return None;
                    };
                    (q, e.hir_id)
                }
                P::TupleStruct(ref q, ..) | P::Struct(ref q, ..) => (q, p.hir_id),
                _ => return None,
            };
            let Res::Def(_, id) = types.qpath_res(q, id) else {
                return None;
            };
            Selector::Variant(
                def.variants()
                    .iter()
                    .position(|v| v.def_id == id || v.ctor_def_id() == Some(id))?,
            )
        }
    };
    let (low, high) = match key {
        Selector::Variant(i) => (i as u128, i as u128),
        _ => (0, def.variants().len().checked_sub(1)? as u128),
    };
    Some(Candidate { low, high, key })
}

pub(super) fn read<'tcx>(
    tcx: TyCtxt<'tcx>,
    types: &TypeckResults<'tcx>,
    expr: &hir::Expr<'tcx>,
) -> Option<Matrix> {
    let (operand, pats) = match expr.kind {
        E::If(test, ..) => {
            let E::Let(l) = test.kind else { return None };
            (l.init, vec![Some(inner(l.pat)), None])
        }
        E::Match(value, arms, hir::MatchSource::Normal) if (2..=8).contains(&arms.len()) => {
            (value, arms.iter().map(|a| Some(inner(a.pat))).collect())
        }
        _ => return None,
    };
    if !pats
        .iter()
        .flatten()
        .any(|p| matches!(p.kind, P::Range(..) | P::Or(_)))
    {
        return None;
    }
    let ty = types.expr_ty(operand).peel_refs();
    let domain = Domain::new(tcx, ty);
    let mut prior = domain.as_ref().map_or_else(Vec::new, Domain::coverage);
    let decode = |p| {
        if let Some(d) = &domain {
            d.decode(p)
        } else if let ty::Adt(def, _) = *ty.kind() {
            if def.is_enum() {
                tag(types, def, p)
            } else {
                None
            }
        } else {
            None
        }
    };
    let mut rows = vec![];
    let mut slices = vec![];
    let mut rank = vec![];
    for pat in pats {
        let begin = rows.len();
        let mut next = vec![pat];
        while let Some(part) = next.pop() {
            let p = part.map(inner);
            if let Some(node) = p {
                if let P::Or(branches) = node.kind {
                    if !node.walk_short(|q| !matches!(q.kind, P::Binding(..))) || branches.len() > 8
                    {
                        return None;
                    }
                    next.extend(branches.iter().rev().map(Some));
                    continue;
                }
            }
            let row = decode(p)?;
            if rows.len() == 8
                || row.key != Selector::Rest && types.node_type_opt(p?.hir_id) != Some(ty)
                || contained(&prior, row)
            {
                return None;
            }
            prior.push((row.low, row.high));
            prior.sort_unstable();
            rows.push(row);
        }
        let group = &rows[begin..];
        for c in group {
            rank.push(begin + group.iter().filter(|d| d.key < c.key).count())
        }
        slices.push(begin..rows.len());
    }
    if !contained(&prior, decode(None)?) {
        return None;
    }
    let keys: Vec<_> = rows.iter().map(|c| c.key).collect();
    // A pending segment ends at the earliest conflict. In the
    // prefix before it collect *all* keys decided by this table.
    // Process the undecided prefix even before inspecting the
    // head of the suffix. There can be no more than eight rows.
    let mut segments = vec![(0..keys.len()).collect::<Vec<_>>()];
    let mut weights = vec![0; keys.len()];
    let mut weight = 1;
    let mut units = Vec::new();
    while let Some(segment) = segments.pop() {
        let Some(&i) = segment.first() else { continue };
        let member = |j| {
            i == j
                || matches!(
                    (keys[i], keys[j]),
                    (Selector::Bits(_), Selector::Bits(_))
                        | (Selector::Variant(_), Selector::Variant(_))
                )
        };
        let conflicts = |a: usize, b: usize| {
            member(a) != member(b) && rows[a].low <= rows[b].high && rows[b].low <= rows[a].high
        };
        let n = (1..segment.len())
            .find(|&k| segment[..k].iter().any(|&a| conflicts(a, segment[k])))
            .unwrap_or(segment.len());
        let (here, later): (Vec<usize>, _) = segment[..n].iter().copied().partition(|&j| member(j));
        segments.push(segment[n..].to_vec());
        segments.push(later);
        for &j in &here {
            weights[j] = weight;
        }
        if matches!(
            keys[i],
            Selector::Range {
                low: Some(_),
                high: Some(_),
                ..
            }
        ) {
            weight *= 2;
        }
        units.push(here);
    }
    let counts = slices
        .iter()
        .map(|g| weights[g.clone()].iter().sum())
        .collect();
    Some(Matrix {
        keys,
        rank,
        rows: slices,
        units,
        weights,
        counts,
    })
}

impl Matrix {
    fn check(&self, t: &history::Turn) -> Result<()> {
        ensure!(
            t.fork.arms.len() == self.rows.len(),
            "different arm grouping"
        );
        for (a, rows) in t.fork.arms.iter().zip(&self.rows) {
            let label = match a.label {
                Label::Let { selector, .. } | Label::Case { selector, .. } => selector,
                Label::Else | Label::Skip => Selector::Rest,
                _ => bail!("wrong scalar test"),
            };
            if rows.len() == 1 {
                ensure!(
                    label == self.keys[rows.start] && a.options.is_empty(),
                    "different comparison bound"
                );
            } else {
                ensure!(
                    label == Selector::Or && a.options.len() == rows.len(),
                    "wrong number of options"
                );
                for i in rows.clone() {
                    ensure!(
                        a.options[self.rank[i] - rows.start] == self.keys[i],
                        "different option"
                    );
                }
            }
        }
        let compared = self
            .keys
            .iter()
            .any(|k| matches!(k, Selector::Range { .. }));
        if !compared && self.keys.len() == self.rows.len() {
            ensure!(t.trial.is_none(), "singleton comparison");
            return Ok(());
        }
        let trial = t.trial.as_ref().context("missing test edges")?;
        let rows = self.rows.get(t.arm).context("wrong selected arm")?;
        ensure!(
            trial.member.is_some() == (rows.len() > 1),
            "wrong member label"
        );
        let answer = rows
            .clone()
            .find(|&i| self.rank[i] - rows.start == trial.member.unwrap_or(0))
            .context("unknown option")?;
        let mut ordinal = self
            .rank
            .iter()
            .enumerate()
            .filter(|(_, n)| **n < self.rank[answer])
            .map(|(i, _)| self.weights[i])
            .sum::<usize>();
        let mut weight = self.weights[answer];
        let mut tests = trial.tests.iter();
        if !compared {
            ensure!(tests.next() == Some(&Probe::Table), "wrong table");
        } else {
            for group in &self.units {
                let first = group[0];
                let i = self.rank[first];
                let chosen = group.contains(&answer);
                match self.keys[first] {
                    Selector::Bits(_) => ensure!(
                        matches!(tests.next(),Some(Probe::Keys(k)) if k.iter().copied().eq(group.iter().map(|&p|self.rank[p]))),
                        "different key group"
                    ),
                    Selector::Range { low, high, .. } => {
                        if low.is_some() {
                            ensure!(tests.next() == Some(&Probe::Low(i)), "missing lower bound");
                        }
                        if high.is_some() {
                            if low.is_some() && !chosen {
                                weight /= 2;
                                if tests.as_slice().first() != Some(&Probe::High(i)) {
                                    continue;
                                }
                                ordinal += weight;
                            }
                            ensure!(tests.next() == Some(&Probe::High(i)), "missing upper bound");
                        }
                    }
                    Selector::Rest => ensure!(chosen, "skipped fallback"),
                    _ => bail!("non-integral pattern"),
                }
                if chosen {
                    break;
                }
            }
        }
        ensure!(
            weight == 1
                && tests.next().is_none()
                && ordinal == trial.choice.arm
                && trial.choice.arity == self.counts.iter().sum::<usize>(),
            "wrong comparison sequence"
        );
        Ok(())
    }
}

pub(super) fn verify<'tcx>(
    tcx: TyCtxt<'tcx>,
    types: &TypeckResults<'tcx>,
    expr: &hir::Expr<'tcx>,
    t: &history::Turn,
) -> Result<()> {
    match read(tcx, types, expr) {
        Some(matrix) => matrix.check(t)?,
        None => {
            let range = |p| matches!(inner(p).kind, P::Range(..) | P::Or(_));
            let missing = match expr.kind {
                E::If(test, ..) => matches!(test.kind,E::Let(l) if range(l.pat)),
                E::Match(_, arms, ..) => arms.iter().any(|a| range(a.pat)),
                _ => false,
            };
            ensure!(
                !missing
                    && t.trial.is_none()
                    && t.fork.arms.iter().all(|a| a.options.is_empty())
                    && t.fork.arms.iter().all(|a| !matches!(
                        a.label,
                        Label::Let {
                            selector: Selector::Range { .. } | Selector::Or,
                            ..
                        } | Label::Case {
                            selector: Selector::Range { .. } | Selector::Or,
                            ..
                        }
                    )),
                "unwitnessed range"
            );
        }
    }
    Ok(())
}
