//! However a holder came by a loan (one push, several, a loop, an arm),
//! rustc keeps the loan for as long as its region says. Repeat that very
//! computation with one more use of the holder, in place of looking for
//! the statement that stored the reference.
use super::*;

/// An action that ends a loan, and the origins the loan can flow to.
pub(super) struct Ended {
    pub token: BorrowIndex,
    pub at: Location,
    pub action: Action,
    pub row: usize,
    pub source: Named,
    pub origins: BTreeSet<u32>,
}

impl<'tcx> Compiler<'_, 'tcx> {
    /// What the statement at `at` does to a lender, as MIR has it: enough
    /// to say why, also inside a macro. The lender's own end counts too: its
    /// drop or, for a value without one, the end of its storage.
    pub(super) fn plain_action(&self, at: Location, lender: Local) -> Option<(Action, rustc_span::Span)> {
        let operand = |o: &Operand<'tcx>| match o {
            Operand::Move(p) if p.local == lender => Some(Action::Move),
            Operand::Copy(p) if p.local == lender => Some(Action::Read(None)),
            _ => None,
        };
        let block = &self.mir[at.block];
        let action = match block.statements.get(at.statement_index) {
            Some(s) => match &s.kind {
                StatementKind::StorageDead(l) if *l == lender => Action::ScopeEnd,
                StatementKind::Assign(both) => match &**both {
                    (to, _) if to.local == lender => Action::Assign(None),
                    (_, Rvalue::Ref(_, kind, from)) if from.local == lender => {
                        Action::Borrow { mutable: matches!(kind, BorrowKind::Mut { .. }) }
                    }
                    (_, Rvalue::RawPtr(_, from) | Rvalue::CopyForDeref(from) | Rvalue::Discriminant(from))
                        if from.local == lender => Action::Read(None),
                    (_, Rvalue::Use(o) | Rvalue::Cast(_, o, _) | Rvalue::UnaryOp(_, o) | Rvalue::Repeat(o, _)) => operand(o)?,
                    (_, Rvalue::BinaryOp(_, two)) => operand(&two.0).or_else(|| operand(&two.1))?,
                    (_, Rvalue::Aggregate(_, parts)) => parts.iter().find_map(operand)?,
                    _ => return None,
                },
                _ => return None,
            },
            None => match &block.terminator().kind {
                TerminatorKind::Drop { place, replace: false, .. } if place.local == lender => Action::ScopeEnd,
                TerminatorKind::Call { args, destination, .. } => args.iter().find_map(|a| operand(&a.node))
                    .or_else(|| (destination.local == lender).then_some(Action::Assign(None)))?,
                _ => return None,
            },
        };
        let span = self.mir.source_info(at).span.source_callsite();
        (!span.is_dummy()).then_some((action, span))
    }

    /// Every point from which the holder's present value reaches `used`.
    fn kept_until(&self, local: Local, used: Location) -> BTreeSet<Location> {
        let defs = self.definitions.get(&local);
        let mut seen = BTreeSet::from([used]);
        let mut todo = vec![used];
        while let Some(p) = todo.pop() {
            for &q in self.prev.get(&p).into_iter().flatten() {
                if defs.is_some_and(|d| d.contains(&q)) || self.uses.storage.contains(&(local, q)) {
                    continue;
                }
                if seen.insert(q) {
                    todo.push(q);
                }
            }
        }
        seen
    }

    /// A use of `local` at `used` makes it live from its definitions on.
    /// Its origins grow by those points, and so does the region of a loan
    /// that flows into them. rustc then finds the loan in scope at `end`
    /// if a path from its issue stays inside the region and kills nothing.
    pub(super) fn refuses(&self, local: Local, token: BorrowIndex, end: Location, used: Location) -> bool {
        let Some((&issue, loan)) = self.bwf.borrow_set.location_map().get_index(token.index()) else {
            return false;
        };
        let Some(region) = self.raw.regions.get(&loan.region().as_u32()) else {
            return false;
        };
        let added = self.kept_until(local, used);
        if !added.contains(&end) {
            return false;
        }
        let k = token.index() as u32;
        let mut seen = BTreeSet::new();
        let mut todo = self.next.get(&issue).cloned().unwrap_or_default();
        while let Some(p) = todo.pop() {
            if !(added.contains(&p) || region.contains(&loc(p))) || !seen.insert(p) {
                continue;
            }
            if p == end {
                return true;
            }
            if !self.raw.killed.contains(&(k, loc(p))) {
                todo.extend(self.next.get(&p).into_iter().flatten().copied());
            }
        }
        false
    }
}

/// Every `match` and `if` the program writes itself around one point, and
/// whether it has rows for a second arm.
struct Forks {
    around: rustc_span::Span,
    found: Vec<(rustc_span::Span, &'static str, bool)>,
}

impl<'v> rustc_hir::intravisit::Visitor<'v> for Forks {
    fn visit_expr(&mut self, e: &'v rustc_hir::Expr<'v>) {
        let word = match e.kind {
            rustc_hir::ExprKind::Match(_, _, rustc_hir::MatchSource::Normal) => Some(("match", true)),
            rustc_hir::ExprKind::If(_, _, other) => Some(("if", other.is_some())),
            _ => None,
        };
        if let Some((word, arms)) = word.filter(|_| !e.span.from_expansion() && e.span.contains(self.around)) {
            self.found.push((e.span, word, arms));
        }
        rustc_hir::intravisit::walk_expr(self, e);
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    /// The outermost `match` or `if` that holds `end` in one arm and has
    /// another path past it that `run` takes too: its last row. (A line
    /// inside one arm has a run of its own.) That path matters if it has
    /// rows beside the line, down to its end in `hi`, or for the words
    /// about a line below them.
    fn rejoined(&self, end: &Ended, run: &BTreeSet<Location>, hi: usize) -> Option<(usize, &'static str)> {
        use crate::row_space::RowOf;
        let around = self.mir.source_info(end.at).span.source_callsite();
        let mut forks = Forks { around, found: Vec::new() };
        let def = self.mir.source.def_id().as_local()?;
        rustc_hir::intravisit::Visitor::visit_expr(&mut forks, self.tcx.hir_body_owned_by(def).value);
        forks.found.into_iter().find_map(|(whole, word, arms)| {
            let extent = |span| Some((self.rows.get(&self.tcx.row_of(span).0)?.0, self.rows.get(&self.tcx.end_row_of(span).0)?.0));
            let (_, last) = extent(whole)?;
            let inside = self.reachable.iter().copied().filter(|&at| {
                let span = self.mir.source_info(at).span.source_callsite();
                !self.mir[at.block].is_cleanup && !span.is_dummy() && whole.contains(span)
            }).collect::<BTreeSet<_>>();
            let walk = |edges: &BTreeMap<Location, Vec<Location>>| {
                let mut seen = BTreeSet::from([end.at]);
                let mut todo = vec![end.at];
                while let Some(p) = todo.pop() {
                    todo.extend(edges.get(&p).into_iter().flatten().copied()
                        .filter(|q| inside.contains(q)).filter(|&q| seen.insert(q)));
                }
                seen
            };
            let (after, before) = (walk(&self.next), walk(&self.prev));
            let beside = inside.iter().filter(|p| run.contains(p) && !after.contains(p) && !before.contains(p))
                .filter_map(|&p| extent(self.mir.source_info(p).span.source_callsite())).collect::<BTreeSet<_>>();
            if beside.is_empty() {
                return None;
            }
            let rows = arms && beside.iter().any(|&(first, last)| first <= hi && last > end.row);
            (rows || last < hi && matches!(end.action, Action::ScopeEnd)).then_some((last, word))
        })
    }

    /// Whether a path from the body's entry to one of `points` misses `at`.
    fn avoids(&self, at: Location, points: &BTreeSet<Location>) -> bool {
        self.finds(vec![Location::START], BTreeSet::from([at]), |p| points.contains(p))
    }

    /// Whether the holder can get a new value after `at`.
    fn reaches(&self, at: Location, defs: &[Location]) -> bool {
        self.finds(self.next.get(&at).cloned().unwrap_or_default(), BTreeSet::new(), |p| defs.contains(p))
    }

    fn finds(&self, mut todo: Vec<Location>, mut seen: BTreeSet<Location>, wanted: impl Fn(&Location) -> bool) -> bool {
        while let Some(p) = todo.pop() {
            if seen.insert(p) {
                if wanted(&p) {
                    return true;
                }
                todo.extend(self.next.get(&p).into_iter().flatten().copied());
            }
        }
        false
    }
}

impl<'tcx> State<'_, 'tcx> {
    /// Whether rustc takes one more use of the reference in `local` at `at`,
    /// as far as loans go that have ended: a longer life of the reference
    /// must not bring back a loan at the point that invalidates it.
    pub(in super::super) fn outlives_its_loans(&self, c: &Compiler<'_, 'tcx>, local: Local, at: Location) -> Option<bool> {
        let input = c.bwf.input_facts.as_ref()?;
        let table = c.bwf.location_table.as_ref()?;
        let mut origins = self.use_origins.as_ref()?.get(local.index())?.iter().copied().collect::<BTreeSet<_>>();
        loop {
            let before = origins.len();
            origins.extend(input.subset_base.iter()
                .filter(|(_, to, _)| origins.contains(&to.as_u32())).map(|(from, _, _)| from.as_u32()).collect::<Vec<_>>());
            if origins.len() == before {
                break;
            }
        }
        for &(point, token) in &input.loan_invalidated_at {
            let (&issue, loan) = c.bwf.borrow_set.location_map().get_index(token.index())?;
            let end = table.to_location(point);
            if origins.contains(&loan.region().as_u32()) && end != issue && c.refuses(local, token, end, at) {
                return Some(false);
            }
        }
        Some(true)
    }

    /// The points at which `run` crosses the gap below `row`. The end of a
    /// block or of a pass has no statement of its own on the next row.
    pub(in super::super) fn gap(
        c: &Compiler<'_, 'tcx>,
        cuts: &BTreeMap<usize, BTreeSet<Location>>,
        run: &BTreeSet<Location>,
        row: usize,
    ) -> BTreeSet<Location> {
        let mut gap = cuts.get(&row).into_iter().flatten().copied()
            .filter(|at| run.contains(at)).collect::<BTreeSet<_>>();
        if gap.is_empty() {
            gap = Self::closing_cuts(c, c.rows, run, row);
        }
        if gap.is_empty() {
            gap = Self::spanning(c, row).into_iter().filter(|at| run.contains(at)).collect();
        }
        gap
    }

    /// Lines the named shapes above leave whole. Every point at which the
    /// line passes a gap from the action's row on has to refuse the use.
    pub(super) fn refused_lines(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        proofs: &mut [Proven],
        nodes: &[roxmltree::Node<'_, '_>],
        candidates: &[(usize, Local)],
        mut ends: Vec<Ended>,
    ) {
        if ends.is_empty() {
            return;
        }
        ends.sort_by_key(|e| (e.row, e.at));
        let cuts = Self::visible_cuts(c, c.rows);
        let mut answers = BTreeMap::new();
        for &(index, local) in candidates {
            let p = &proofs[index];
            if p.execution.holder_conflict.is_some() || c.shadowed.contains(&local) {
                continue;
            }
            let Some(node) = nodes.get(p.node) else { continue };
            let line = |key| node.attribute(key)?.parse::<usize>().ok();
            let (Some(lo), Some(hi)) = (line("data-rv-line"), line("data-rv-line-end")) else {
                continue;
            };
            let Some((mut run, _)) = Self::sampling_points(c, &p.domain.witness) else { continue };
            // "`v` owns its Vec here." is proved at one point. Outside of an
            // arm every way through the body has to agree in its place.
            if matches!(p.fact(), Fact::Caption { .. }) {
                // A jump goes beside code its path does not run.
                if node.attribute("data-rv-leg").is_some_and(|leg| !leg.is_empty()) || node.attribute("data-rv-jump").is_some() {
                    continue;
                }
                run = c.reachable.iter().copied().filter(|at| !c.mir[at.block].is_cleanup).collect();
            }
            // Beside another arm the place is still free, and one line
            // passes both: it may change only where the arms have met.
            let found = ends.iter().enumerate().filter_map(|(i, end)| {
                let held = self.use_origins.as_ref()
                    .is_some_and(|all| all[local.index()].iter().any(|o| end.origins.contains(o)));
                if !held || end.row >= hi {
                    return None;
                }
                let past = c.rejoined(end, &run, hi);
                let from = past.map_or(end.row, |(row, _)| row).max(lo);
                let gaps = (from..hi).flat_map(|row| Self::gap(c, &cuts, &run, row)).collect::<BTreeSet<_>>();
                (!gaps.is_empty() && gaps.iter().all(|&at| *answers.entry((local, i, at))
                    .or_insert_with(|| c.refuses(local, end.token, end.at, at))))
                    .then(|| (from, i, end, past, gaps))
            }).min_by_key(|&(from, i, ..)| (from, i));
            let Some((from, _, end, past, gaps)) = found else { continue };
            let Some((&issue, loan)) = c.bwf.borrow_set.location_map().get_index(end.token.index()) else {
                continue;
            };
            let conflict = Conflict {
                at: end.at,
                source: end.source.clone(),
                alternative: None,
                conditional: false,
                short_name: None,
                reassigned: c.definitions.get(&local).is_some_and(|defs| c.reaches(end.at, defs)),
                mutable: matches!(loan.kind(), BorrowKind::Mut { .. }),
                closure: matches!(c.mir.local_decls[local].ty.kind(), ty::Closure(..)),
                action: end.action.clone(),
                row: end.row,
                past,
                maybe: c.avoids(issue, &gaps),
            };
            let p = &mut proofs[index];
            p.evidence.push_str(&format!(
                "; a use of {local:?} in any gap from L{} on extends bw{} from {issue:?} over {:?}",
                from, end.token.index(), end.at
            ));
            p.execution.holder_conflict = Some(Box::new(conflict));
        }
    }
}
