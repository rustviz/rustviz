//! Run drop elaboration on tagged and plain clones. Walk G and R
//! together, carrying the actual compiler flags across the back edge.
//! The same candidate can be owed on one visit and dead on another.
use super::*;

struct Elaborated<'tcx> {
    body: Body<'tcx>,
    labels: BTreeMap<usize, BasicBlock>,
    original_locals: usize,
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
struct Pair {
    g: Location,
    r: Location,
    full: bool,
    flags: BTreeMap<Local, bool>,
}

fn start(block: BasicBlock) -> Location {
    Location {
        block,
        statement_index: 0,
    }
}

impl<'tcx> Elaborated<'tcx> {
    fn new(tcx: TyCtxt<'tcx>, b: &Body<'tcx>) -> Result<Self> {
        let mut plain = b.clone();
        let mut body = b.clone();
        let mut labels = BTreeMap::new();
        for (bb, block) in b
            .basic_blocks
            .iter_enumerated()
            .filter(|(_, d)| !d.is_cleanup)
        {
            let t = block.terminator();
            if !matches!(
                t.kind,
                T::Drop { .. } | T::SwitchInt { .. } | T::Call { .. }
            ) {
                continue;
            }
            let parent = t.source_info.scope;
            let mut scope = b.source_scopes[parent].clone();
            scope.parent_scope = Some(parent);
            let tag = body.source_scopes.push(scope);
            body.basic_blocks.as_mut_preserves_cfg()[bb]
                .terminator_mut()
                .source_info
                .scope = tag;
            labels.insert(tag.index(), bb);
        }
        rustc_mir_transform::run_analysis_to_runtime_passes(tcx, &mut plain);
        rustc_mir_transform::run_analysis_to_runtime_passes(tcx, &mut body);
        ensure!(
            plain.basic_blocks.len() == body.basic_blocks.len()
                && plain.local_decls.len() == body.local_decls.len(),
            "labels changed runtime shape"
        );
        for (a, z) in plain.local_decls.iter().zip(&body.local_decls) {
            ensure!(
                a.ty == z.ty && a.mutability == z.mutability,
                "labels changed runtime local"
            );
        }
        for (a, z) in plain.basic_blocks.iter().zip(body.basic_blocks.iter()) {
            ensure!(
                a.is_cleanup == z.is_cleanup
                    && a.terminator().kind == z.terminator().kind
                    && a.statements
                        .iter()
                        .map(|s| &s.kind)
                        .eq(z.statements.iter().map(|s| &s.kind)),
                "labels changed runtime instructions"
            );
        }
        Ok(Self {
            body,
            labels,
            original_locals: b.local_decls.len(),
        })
    }

    fn term(&self, loc: Location) -> Option<&mir::Terminator<'tcx>> {
        (loc == self.body.terminator_loc(loc.block)).then(|| self.body[loc.block].terminator())
    }

    fn label(&self, loc: Location) -> Option<BasicBlock> {
        let scope = self.term(loc)?.source_info.scope;
        self.labels.get(&scope.index()).copied()
    }

    // Skip only explicit flag writes and Gotos. Do not skip a test
    // because it happens to have the same two successors this time.
    fn advance(&self, pair: &mut Pair) -> Result<()> {
        let mut seen = BTreeSet::new();
        loop {
            let loc = pair.r;
            let block = &self.body[loc.block];
            ensure!(
                !block.is_cleanup && seen.insert(loc),
                "silent R cycle or cleanup"
            );
            if let Some(stmt) = block.statements.get(loc.statement_index) {
                let S::Assign(a) = &stmt.kind else {
                    return Ok(());
                };
                let local = a.0.as_local().context("flag projection")?;
                if local.index() < self.original_locals {
                    return Ok(());
                }
                let Rvalue::Use(Operand::Constant(c)) = &a.1 else {
                    bail!("flag write")
                };
                ensure!(
                    self.body.local_decls[local].ty.is_bool(),
                    "private runtime slot"
                );
                pair.flags
                    .insert(local, c.const_.try_to_bool().context("flag value")?);
                pair.r = loc.successor_within_block();
            } else if let T::Goto { target } = block.terminator().kind {
                pair.r = start(target);
            } else {
                return Ok(());
            }
        }
    }

    fn pay(&self, pair: &mut Pair, place: mir::Place<'tcx>, owed: bool) -> Result<()> {
        let tag = pair.g.block;
        if self.label(pair.r) == Some(tag) {
            if let T::SwitchInt { discr, targets } = &self.body[pair.r.block].terminator().kind {
                let Operand::Copy(p) = discr else {
                    bail!("drop flag operand")
                };
                let flag = p.as_local().context("drop flag place")?;
                let enabled = *pair.flags.get(&flag).context("unwritten flag")?;
                ensure!(enabled == owed, "flag disagrees with occupancy at {tag:?}");
                let Some((0, skip, keep)) = targets.as_static_if() else {
                    bail!("flag test")
                };
                let kept = self.body[keep].terminator();
                ensure!(
                    self.labels.get(&kept.source_info.scope.index()) == Some(&tag)
                        && matches!(kept.kind, T::Drop {place:q,..} if q == place),
                    "flag guards another drop"
                );
                pair.r = start(if enabled { keep } else { skip });
                self.advance(pair)?;
            }
        }
        let present = self.label(pair.r) == Some(tag);
        ensure!(present == owed, "wrong retained drop at {tag:?}");
        if present {
            let T::Drop {
                place: actual,
                target,
                ..
            } = self.body[pair.r.block].terminator().kind
            else {
                bail!("missing destruction")
            };
            ensure!(actual == place, "wrong retained place");
            pair.r = start(target);
        }
        Ok(())
    }

    fn compare(&self, b: &Body<'tcx>, plan: &Schedule) -> Result<usize> {
        let owner = Local::from_usize(2);
        let mut seen = BTreeSet::new();
        let mut reached = BTreeSet::new();
        let mut work = vec![Pair {
            g: Location::START,
            r: Location::START,
            full: true,
            flags: BTreeMap::new(),
        }];
        while let Some(mut pair) = work.pop() {
            if !seen.insert(pair.clone()) {
                continue;
            }
            self.advance(&mut pair)?;
            let g = pair.g;
            let block = &b[g.block];
            if let Some(stmt) = block.statements.get(g.statement_index) {
                let other = self.body[pair.r.block]
                    .statements
                    .get(pair.r.statement_index)
                    .with_context(|| format!("R expected statement for {g:?}"))?;
                ensure!(
                    stmt.kind == other.kind && stmt.source_info.span == other.source_info.span,
                    "changed instruction between G {g:?} and R {:?}",
                    pair.r
                );
                if plan.moves.contains_key(&g) {
                    ensure!(pair.full, "move from empty slot");
                    pair.full = false;
                }
                if plan.stores.contains_key(&g) {
                    ensure!(!pair.full, "unpaid replacement");
                    pair.full = true;
                }
                pair.g = g.successor_within_block();
                pair.r = pair.r.successor_within_block();
                work.push(pair);
                continue;
            }
            let matched = || -> Result<&T<'tcx>> {
                ensure!(self.label(pair.r) == Some(g.block), "lost label at {g:?}");
                Ok(&self.term(pair.r).context("expected terminator")?.kind)
            };
            match &block.terminator().kind {
                T::Goto { target }
                | T::FalseUnwind {
                    real_target: target,
                    ..
                } => pair.g = start(*target),
                T::Call {
                    func,
                    args,
                    destination,
                    target: Some(target),
                    ..
                } => {
                    let T::Call {
                        func: f,
                        args: a,
                        destination: d,
                        target: Some(t),
                        ..
                    } = matched()?
                    else {
                        bail!("missing call")
                    };
                    ensure!(f == func && d == destination && a == args, "changed call");
                    pair.g = start(*target);
                    pair.r = start(*t);
                }
                T::SwitchInt { discr, targets } => {
                    let T::SwitchInt {
                        discr: v,
                        targets: cases,
                    } = matched()?
                    else {
                        bail!("test")
                    };
                    ensure!(
                        v == discr && targets.all_values() == cases.all_values(),
                        "test labels"
                    );
                    for (&left, &right) in targets.all_targets().iter().zip(cases.all_targets()) {
                        work.push(Pair {
                            g: start(left),
                            r: start(right),
                            ..pair.clone()
                        });
                    }
                    continue;
                }
                T::Drop { place, target, .. } => {
                    ensure!(plan.drops.contains(&g.block), "unidentified candidate");
                    reached.insert(g.block);
                    // All scratch drops are after their unique move in
                    // the checked skeleton. Only s may still be full.
                    let named = place.as_local() == Some(owner);
                    let owed = named && pair.full;
                    self.pay(&mut pair, *place, owed)?;
                    if named {
                        pair.full = false;
                    }
                    pair.g = start(*target);
                }
                T::Return => {
                    ensure!(
                        !pair.full && matches!(self.term(pair.r).map(|t| &t.kind), Some(T::Return)),
                        "extra work on Leave"
                    );
                    continue;
                }
                _ => bail!("unexpected ordinary terminator"),
            }
            work.push(pair);
        }
        ensure!(reached == plan.drops, "unvisited destruction");
        Ok(seen.len())
    }
}

pub(super) fn verify<'tcx>(tcx: TyCtxt<'tcx>, b: &Body<'tcx>, plan: &Schedule) -> Result<usize> {
    Elaborated::new(tcx, b)?.compare(b, plan)
}

#[test]
fn a_flag_must_be_cleared_for_the_next_visit() {
    use crate::steps::compiler_test::with_compiler;
    with_compiler("50/while_examples", |tcx| {
        let file = File::select(tcx, None).unwrap();
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "replace_then_take")
            .unwrap();
        let p = read(tcx, &file, def).unwrap();
        let b = &get_body_with_borrowck_facts(tcx, def).body;
        let mut r = Elaborated::new(tcx, b).unwrap();
        r.compare(b, &p.schedule).unwrap();
        let mut removed = false;
        for block in r.body.basic_blocks.as_mut_preserves_cfg().iter_mut() {
            if block.is_cleanup {
                continue;
            }
            block.statements.retain(|s| {
                if let S::Assign(a) = &s.kind {
                    if a.0.local.index() >= r.original_locals &&
                        matches!(&a.1, Rvalue::Use(Operand::Constant(k)) if k.const_.try_to_bool() == Some(false)) {
                        removed = true;
                        return false;
                    }
                }
                true
            });
        }
        assert!(removed);
        let err = r.compare(b, &p.schedule).unwrap_err();
        assert!(err.to_string().contains("flag disagrees"), "{err}");
    });
}
