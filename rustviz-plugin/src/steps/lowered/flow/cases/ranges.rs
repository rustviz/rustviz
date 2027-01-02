//! In a match on a single scalar the decision can copy its
//! subject at several instructions. Recover the tests before
//! counting successors. Keep every real trail to each candidate
//! and the precise checking edges between them.
use super::*;
use crate::steps::history::{Limit, Probe, Trial};

#[derive(Default)]
pub(in crate::steps::lowered::flow) struct Groups {
    pub roots: BTreeMap<BasicBlock, Switch>,
    pub interior: BTreeSet<BasicBlock>,
    pub special: BTreeSet<BasicBlock>,
}

pub(in crate::steps) struct Series {
    /// Complete routes in candidate order, then failure order.
    runs: Vec<Run>,
    /// The comparison or literal switch itself. The mention and
    /// final unmatched-place check have their own instructions.
    pub reads: BTreeMap<BasicBlock, (mir::Location, Probe)>,
    pub exhausted: Option<BasicBlock>,
    /// Initial ordinary block in each successful continuation.
    pub bodies: Vec<BasicBlock>,
    pub bounds: BTreeMap<usize, Site>,
}

struct Run {
    arm: usize,
    edges: Vec<Edge>,
}

#[derive(Clone, Copy)]
pub(in crate::steps) struct Edge {
    pub block: BasicBlock,
    value: Option<u128>,
}

impl Edge {
    pub fn next(&self, targets: &SwitchTargets) -> Option<BasicBlock> {
        super::super::destination(self.value, targets)
    }
}

impl Series {
    pub fn route(&self, c: Choice) -> Option<(usize, Trial)> {
        if self.runs.len() != c.arity {
            return None;
        }
        let run = self.runs.get(c.arm)?;
        let tests = run
            .edges
            .iter()
            .map(|e| self.reads.get(&e.block).map(|(_, p)| p.clone()))
            .collect::<Option<_>>()?;
        Some((run.arm, Trial { choice: c, tests }))
    }

    pub fn tail(&self, c: Choice) -> Option<&[Edge]> {
        self.runs.get(c.arm)?.edges.get(1..)
    }
}

fn compared<'tcx>(block: &mir::BasicBlockData<'tcx>) -> Option<Place<'tcx>> {
    let S::Assign(a) = &block.statements.last()?.kind else {
        return None;
    };
    let Rvalue::BinaryOp(mir::BinOp::Lt | mir::BinOp::Le, args) = &a.1 else {
        return None;
    };
    match (&args.0, &args.1) {
        (Operand::Constant(_), Operand::Copy(p)) | (Operand::Copy(p), Operand::Constant(_)) => {
            Some(*p)
        }
        _ => None,
    }
}

pub(in crate::steps::lowered::flow) fn find<'tcx>(
    tcx: TyCtxt<'tcx>,
    file: &File,
    b: &Body<'tcx>,
    normal: &[usize],
    counts: &[usize],
    controls: &mut BTreeSet<mir::Location>,
) -> Check<Groups> {
    let mut groups = Groups::default();
    for &n in normal {
        let head = BasicBlock::from_usize(n);
        let block = &b[head];
        let T::SwitchInt { discr, targets } = &block.terminator().kind else {
            continue;
        };
        let (place, before) = match discr {
            Operand::Copy(p)
                if {
                    let next = &b[targets.otherwise()];
                    next.statements.len() == 1
                        && compared(next) == Some(*p)
                        && matches!(
                            next.terminator().kind,
                            T::SwitchInt {
                                discr: Operand::Move(_),
                                ..
                            }
                        )
                        && next.statements[0].source_info.span == next.terminator().source_info.span
                } =>
            {
                (*p, 1)
            }
            Operand::Move(_) => {
                let Some(p) = compared(block) else { continue };
                (p, 2)
            }
            _ => continue,
        };
        let Some(i) = block.statements.len().checked_sub(before) else {
            continue;
        };
        let mention = &block.statements[i];
        let S::PlaceMention(q) = &mention.kind else {
            continue;
        };
        let span = mention.source_info.span;
        let bad = (Branch, span);
        let ty = inspection(tcx, b, place).ok_or(bad)?;
        if span.from_expansion()
            || !matches!(ty.kind(), ty::Char | ty::Int(..) | ty::Uint(..))
            || (**q != place
                && !(q.as_local() == Some(place.local)
                    && matches!(place.projection.as_ref(), [mir::PlaceElem::Deref])))
            || !controls.insert(mir::Location {
                block: head,
                statement_index: i,
            })
        {
            return Err(bad);
        }
        let chain = Chain {
            tcx,
            file,
            b,
            head,
            span,
            place,
            mentioned: **q,
            ty,
            counts,
        };
        let switch = chain.scan(controls, &mut groups)?;
        groups.roots.insert(head, switch);
    }
    Ok(groups)
}

struct Chain<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    file: &'a File,
    b: &'a Body<'tcx>,
    head: BasicBlock,
    span: Span,
    place: Place<'tcx>,
    mentioned: Place<'tcx>,
    ty: Ty<'tcx>,
    counts: &'a [usize],
}

struct Candidate {
    entry: BasicBlock,
    selector: Selector,
    bounds: Option<Site>,
}

enum Test {
    Low(BasicBlock),
    High(BasicBlock),
    Keys(Vec<BasicBlock>),
}

struct Bound {
    low: bool,
    limit: Limit,
    inclusive: bool,
    success: BasicBlock,
    failure: BasicBlock,
    span: Span,
}

impl Chain<'_, '_> {
    fn bound(&self, bb: BasicBlock, controls: &mut BTreeSet<mir::Location>) -> Check<Bound> {
        let block = &self.b[bb];
        let t = block.terminator();
        let span = t.source_info.span;
        let bad = (Branch, span);
        let T::SwitchInt {
            discr: Operand::Move(dest),
            targets,
        } = &t.kind
        else {
            return Err(bad);
        };
        let Some((0, failure, success)) = targets.as_static_if() else {
            return Err(bad);
        };
        let local = dest.as_local().ok_or(bad)?;
        let d = &self.b.local_decls[local];
        let pos = block.statements.len().checked_sub(1).ok_or(bad)?;
        let stmt = &block.statements[pos];
        let S::Assign(a) = &stmt.kind else {
            return Err(bad);
        };
        if d.is_user_variable()
            || local.index() <= self.b.arg_count
            || !d.ty.is_bool()
            || self.counts[local.index()] != 2
            || d.source_info.span != span
            || stmt.source_info.span != span
            || a.0 != *dest
            || (bb != self.head && pos != 0)
            || compared(block) != Some(self.place)
            || !controls.insert(mir::Location {
                block: bb,
                statement_index: pos,
            })
        {
            return Err(bad);
        }
        let Rvalue::BinaryOp(op, args) = &a.1 else {
            return Err(bad);
        };
        let (low, c) = match (&args.0, &args.1) {
            (Operand::Constant(c), _) if *op == mir::BinOp::Le => (true, c),
            (_, Operand::Constant(c)) => (false, c),
            _ => return Err(bad),
        };
        if c.const_.ty() != self.ty {
            return Err(bad);
        }
        let limit = Limit(
            c.const_
                .try_to_bits(self.ty.primitive_size(self.tcx))
                .ok_or(bad)?,
        );
        Ok(Bound {
            low,
            limit,
            inclusive: *op == mir::BinOp::Le,
            success,
            failure,
            span,
        })
    }

    fn scan(&self, controls: &mut BTreeSet<mir::Location>, groups: &mut Groups) -> Check<Switch> {
        let b = self.b;
        let at = b[self.head].terminator().source_info.span;
        let bad = (Branch, at);
        let predicate = at.hi() < self.span.lo();
        let mut nodes = BTreeMap::new();
        let mut order = vec![];
        let mut starts = BTreeMap::new();
        let mut bb = self.head;
        // Only the fallback of each group can lead to a later group.
        // The upper comparison on success of a lower has the same
        // span and the very same failure continuation.
        loop {
            let block = &b[bb];
            let t = block.terminator();
            let span = t.source_info.span;
            if starts.len() > MAX_WAYS {
                return Err(bad);
            }
            match &t.kind {
                T::SwitchInt {
                    discr: Operand::Copy(p),
                    targets,
                } if bb == self.head || block.statements.is_empty() => {
                    if *p != self.place
                        || !(span.lo() < self.span.lo() && span.hi() == self.span.hi())
                        || targets.all_targets().len() > MAX_WAYS + 1
                    {
                        return Err(bad);
                    }
                    let mut keys = BTreeSet::new();
                    let mut entries = vec![];
                    for (key, entry) in targets.iter() {
                        let first = if entries.is_empty() { bb } else { entry };
                        if !keys.insert(key)
                            || starts
                                .insert(
                                    first,
                                    Candidate {
                                        entry,
                                        selector: Selector::Bits(key),
                                        bounds: None,
                                    },
                                )
                                .is_some()
                        {
                            return Err(bad);
                        }
                        entries.push(entry);
                    }
                    if entries.is_empty() {
                        return Err(bad);
                    }
                    order.push(bb);
                    nodes.insert(bb, Test::Keys(entries));
                    bb = targets.otherwise();
                }
                T::SwitchInt {
                    discr: Operand::Move(_),
                    ..
                } if bb == self.head
                    || block.statements.len() == 1 && compared(block) == Some(self.place) =>
                {
                    order.push(bb);
                    let a = self.bound(bb, controls)?;
                    if predicate && (bb != self.head || a.span.hi() >= self.span.lo())
                        || !predicate && a.span.lo() < self.span.hi()
                    {
                        return Err(bad);
                    }
                    let mut entry = a.success;
                    let mut high = (!a.low).then_some(a.limit);
                    let mut inclusive = a.inclusive;
                    if a.low
                        && b[entry].terminator().source_info.span == a.span
                        && matches!(b[entry].terminator().kind, T::SwitchInt { .. })
                    {
                        let upper = self.bound(entry, controls)?;
                        if upper.low || upper.failure != a.failure {
                            return Err(bad);
                        }
                        inclusive = upper.inclusive;
                        high = Some(upper.limit);
                        entry = upper.success;
                        order.push(a.success);
                        nodes.insert(a.success, Test::High(entry));
                    }
                    nodes.insert(
                        bb,
                        if a.low {
                            Test::Low(entry)
                        } else {
                            Test::High(entry)
                        },
                    );
                    let selector = Selector::Range {
                        low: a.low.then_some(a.limit),
                        high,
                        inclusive,
                    };
                    if starts
                        .insert(
                            bb,
                            Candidate {
                                entry,
                                selector,
                                bounds: Some(self.file.written(a.span)?),
                            },
                        )
                        .is_some()
                    {
                        return Err(bad);
                    }
                    bb = a.failure;
                }
                _ => break,
            }
        }

        let exhausted = if matches!(b[bb].terminator().kind, T::Unreachable) {
            let [s] = &b[bb].statements[..] else {
                return Err(bad);
            };
            if !matches!(&s.kind,S::FakeRead(pair) if matches!(pair.0,mir::FakeReadCause::ForMatchedPlace(None)) && pair.1==self.mentioned)
                || s.source_info.span != self.span
                || b[bb].terminator().source_info.span != self.span
                || !groups.special.insert(bb)
                || !controls.insert(bb.start_location())
            {
                return Err(bad);
            }
            Some(bb)
        } else {
            if starts
                .insert(
                    bb,
                    Candidate {
                        entry: bb,
                        selector: Selector::Rest,
                        bounds: None,
                    },
                )
                .is_some()
            {
                return Err(bad);
            }
            None
        };
        if !(2..=MAX_WAYS).contains(&starts.len())
            || (predicate && (starts.len() != 2 || exhausted.is_some()))
        {
            return Err(bad);
        }

        // Account for *all* predecessors, including the two different
        // rejections of a closed interval and the imaginary edge.
        let mut arrivals = BTreeMap::<_, Vec<_>>::new();
        for &from in nodes.keys() {
            if from != self.head && !groups.interior.insert(from) {
                return Err(bad);
            }
            for p in b[from].terminator().successors() {
                arrivals.entry(p).or_default().push(from);
            }
        }
        let mut labels = vec![];
        let mut bounds = BTreeMap::new();
        let mut bodies = vec![];
        let mut arms = BTreeMap::new();
        let mut next = self.head;
        while !starts.is_empty() {
            let c = starts.remove(&next).ok_or(bad)?;
            let i = labels.len();
            if arms.insert(c.entry, i).is_some() || nodes.contains_key(&c.entry) {
                return Err(bad);
            }
            if let Some(site) = c.bounds {
                bounds.insert(i, site);
            }
            let prefix = if starts.is_empty() {
                bodies.push(c.entry);
                None
            } else {
                let t = b[c.entry].terminator();
                let T::FalseEdge {
                    imaginary_target,
                    real_target,
                } = t.kind
                else {
                    return Err(bad);
                };
                if !b[c.entry].statements.is_empty() || !groups.special.insert(c.entry) {
                    return Err(bad);
                }
                bodies.push(real_target);
                next = imaginary_target;
                arrivals.entry(next).or_default().push(c.entry);
                Some(self.file.written(t.source_info.span)?)
            };
            labels.push((prefix, c.selector));
        }
        for (dest, mut incoming) in arrivals {
            let mut actual = b.basic_blocks.predecessors()[dest].to_vec();
            actual.sort_unstable();
            incoming.sort_unstable();
            if actual != incoming {
                return Err(bad);
            }
        }
        let mut reads = BTreeMap::new();
        for (&n, test) in &nodes {
            let mut location = b.terminator_loc(n);
            let probe = match test {
                Test::Low(target) | Test::High(target) => {
                    location.statement_index -= 1;
                    let i = *arms.get(target).ok_or(bad)?;
                    if matches!(test, Test::Low(_)) {
                        Probe::Low(i)
                    } else {
                        Probe::High(i)
                    }
                }
                Test::Keys(keys) => Probe::Keys(
                    keys.iter()
                        .map(|k| arms.get(k).copied().ok_or(bad))
                        .collect::<Check<_>>()?,
                ),
            };
            reads.insert(n, (location, probe));
        }

        // Enumerate from the actual switches. A second edge to a
        // common continuation pays for another visit. Even at an
        // excluded choice, charge the paths before duplicating work.
        if order.len() != nodes.len() {
            return Err(bad);
        }
        let mut costs = BTreeMap::<_, usize>::new();
        for &from in order.iter().rev() {
            let mut n = 0usize;
            for dest in b[from].terminator().successors() {
                if Some(dest) != exhausted {
                    n = n.saturating_add(if arms.contains_key(&dest) {
                        1
                    } else {
                        *costs.get(&dest).ok_or(bad)?
                    });
                }
            }
            costs.insert(from, n);
        }
        let count = costs[&self.head];
        if count > MAX_WAYS {
            return Err((
                Budget {
                    ways: count,
                    dimension: "ways",
                    measured: count,
                    limit: MAX_WAYS,
                },
                at,
            ));
        }
        let mut runs = Vec::with_capacity(count);
        let mut pending = vec![(self.head, vec![])];
        while let Some((n, path)) = pending.pop() {
            if let Some(&arm) = arms.get(&n) {
                runs.push(Run { arm, edges: path });
                continue;
            }
            let T::SwitchInt { targets, .. } = &b[n].terminator().kind else {
                return Err(bad);
            };
            let branches = targets
                .iter()
                .map(|(v, t)| (Some(v), t))
                .chain(std::iter::once((None, targets.otherwise())))
                .collect::<Vec<_>>();
            for (value, target) in branches.into_iter().rev() {
                if Some(target) == exhausted {
                    continue;
                }
                let mut edges = path.clone();
                edges.push(Edge { block: n, value });
                pending.push((target, edges));
            }
        }
        runs.sort_by_key(|r| r.arm);
        if runs.len() != count || (0..labels.len()).any(|i| !runs.iter().any(|r| r.arm == i)) {
            return Err(bad);
        }
        let cases = runs.iter().map(|r| r.edges[0].value).collect();
        Ok(Switch {
            test: self.file.written(self.span)?,
            join: mir::START_BLOCK,
            cases,
            series: Some(Box::new(Series {
                runs,
                reads,
                bodies,
                bounds,
                exhausted,
            })),
            matching: Some(Match {
                span: self.span,
                tagged: false,
                through: matches!(self.place.projection.as_ref(), [mir::PlaceElem::Deref])
                    .then_some(Inspection {
                        pointer: self.place.local,
                        explicit: self.mentioned == self.place,
                    }),
                boolean: false,
                predicate: if predicate { labels[0].0 } else { None },
                labels,
            }),
        })
    }
}
