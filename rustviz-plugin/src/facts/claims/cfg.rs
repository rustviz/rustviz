//! Freeze borrowck locations and scalar transfer functions before tcx expires.
use super::*;
use rustc_middle::{
    mir::{
        self,
        visit::{NonMutatingUseContext as Read, PlaceContext, Visitor},
        Operand, Rvalue, StatementKind as St, TerminatorKind as Term,
    },
    ty::TyCtxt,
};
use std::{collections::BTreeMap, sync::Arc};
use BranchValue::*;

/// Cheap to retain with support for later partition intersections.
#[derive(Clone, Debug)]
pub struct Cfg(pub(super) Arc<Graph>);
#[derive(Debug)]
pub(super) struct Graph {
    pub blocks: Vec<Block>,
    pub loops: BTreeMap<LoopId, BTreeSet<BasicBlock>>,
    pub tracked: BTreeSet<Local>,
    pub runtime: bool,
    pub tags: BTreeMap<Local, Arc<[u128]>>,
    pub booleans: BTreeSet<Local>,
}
#[derive(Debug)]
pub(super) struct Block {
    pub steps: Arc<[Effect]>,
    pub exits: Vec<(BranchValue, BasicBlock)>,
    pub returns: bool,
    pub switch: Option<Input>,
    pub cases: Vec<u128>,
    /// Switch dependencies still observable at entry, before a kill.
    pub live: BTreeSet<Local>,
}
#[derive(Clone, Copy, Debug)]
pub(super) enum Input {
    Scalar(Local),
    Tag(Local),
    Literal(u128),
}
#[derive(Debug, Default)]
pub(super) struct Effect {
    pub kill: Vec<Local>,
    pub assign: Option<(Local, Input)>,
}
impl<'tcx> Visitor<'tcx> for Effect {
    fn visit_place(&mut self, p: &mir::Place<'tcx>, cx: PlaceContext, at: Location) {
        if matches!(cx, PlaceContext::MutatingUse(_) | PlaceContext::NonMutatingUse(Read::Move)) {
            self.kill.push(p.local)
        }
        self.super_place(p, cx, at)
    }
}
fn input(op: &Operand<'_>) -> Option<Input> {
    match op {
        Operand::Constant(c) => {
            // An enum constant's scalar representation may be a niche.
            // Only an explicit variant construction gives us its tag.
            let ty = c.const_.ty();
            if !(ty.is_integral() || ty.is_bool() || ty.is_char()) {
                return None;
            }
            let i = c.const_.try_to_scalar_int()?;
            Some(Input::Literal(i.to_bits(i.size())))
        }
        _ => op.place()?.as_local().map(Input::Scalar),
    }
}
/// The switch operand and its whole-local copy/discriminant sources form a
/// finite typed universe. No bit reinterpretation, casts or arithmetic.
pub(in crate::facts) fn freeze<'tcx>(tcx: TyCtxt<'tcx>, body: &mir::Body<'tcx>) -> [Option<Cfg>; 4] {
    let mut excluded = BTreeSet::new();
    let mut tracked = BTreeSet::new();
    let mut blocks = [vec![], vec![]];
    for (bb, data) in body.basic_blocks.iter_enumerated() {
        let mut steps = vec![];
        for (statement_index, st) in data.statements.iter().enumerate() {
            let mut effect = Effect::default();
            effect.visit_statement(st, Location { block: bb, statement_index });
            match &st.kind {
                St::StorageDead(l) | St::StorageLive(l) => effect.kill.push(*l),
                St::Assign(a) => {
                    let val = match &a.1 {
                        Rvalue::Ref(_, mir::BorrowKind::Mut { .. }, p) | Rvalue::RawPtr(_, p) => {
                            excluded.insert(p.local);
                            None
                        }
                        Rvalue::Discriminant(p) => p.as_local().map(Input::Tag),
                        Rvalue::Use(op) => input(op),
                        Rvalue::Aggregate(k, _) => match **k {
                            mir::AggregateKind::Adt(id, v, ..) if tcx.adt_def(id).is_enum() => {
                                Some(Input::Literal(tcx.adt_def(id).discriminant_for_variant(tcx, v).val))
                            }
                            _ => None,
                        },
                        _ => None,
                    };
                    effect.assign = a.0.as_local().zip(val);
                }
                _ => {}
            }
            steps.push(effect)
        }
        let term = data.terminator();
        let mut effect = Effect::default();
        effect.visit_terminator(term, body.terminator_loc(bb));
        steps.push(effect);
        let steps: Arc<[Effect]> = steps.into();
        let mut switch = None;
        let edges: Vec<_> = match &term.kind {
            Term::SwitchInt { discr, targets } => {
                switch = input(discr);
                if let Some(Input::Scalar(l)) = switch {
                    tracked.insert(l);
                }
                targets.iter().map(|(v, b)| (Case(v), b)).chain([(Otherwise, targets.otherwise())]).collect()
            }
            Term::FalseEdge { real_target, imaginary_target } => {
                vec![(Real, *real_target), (Imaginary, *imaginary_target)]
            }
            _ => term
                .successors()
                .enumerate()
                .map(|(i, b)| {
                    let value = match term.kind {
                        Term::Drop { drop: Some(d), .. } | Term::Yield { drop: Some(d), .. } if d == b => CoroutineDrop,
                        _ if body[b].is_cleanup && !data.is_cleanup => Unwind,
                        Term::InlineAsm { ref targets, .. } if targets.len() > 1 => Asm(i as u32),
                        _ => Normal,
                    };
                    (value, b)
                })
                .collect(),
        };
        for (i, graph) in blocks.iter_mut().enumerate() {
            let exits = edges
                .iter()
                .copied()
                .filter(|&(v, b)| {
                    i == 1 || (v != Imaginary && !body[b].is_cleanup && !super::super::rows::is_unreachable(body, b))
                })
                .collect();
            let cases = edges.iter().filter_map(|(v, _)| if let Case(x) = v { Some(*x) } else { None }).collect();
            graph.push(Block {
                returns: matches!(term.kind, Term::Return),
                steps: steps.clone(),
                exits,
                switch,
                cases,
                live: BTreeSet::new(),
            });
        }
    }
    loop {
        let n = tracked.len();
        for step in blocks[0].iter().flat_map(|b| b.steps.iter()) {
            if let Some((dst, Input::Tag(src) | Input::Scalar(src))) = step.assign {
                if tracked.contains(&dst) {
                    tracked.insert(src);
                }
            }
        }
        if n == tracked.len() {
            break;
        }
    }
    tracked.retain(|l| !excluded.contains(l));
    let [mut runtime, borrowck] = blocks;
    // Compute backwards through copies as well as around loops. The
    // switch reads its operand before a move kills it.
    loop {
        let mut changed = false;
        for i in (0..runtime.len()).rev() {
            let b = &runtime[i];
            let mut live: BTreeSet<_> =
                b.exits.iter().flat_map(|(_, t)| runtime[t.index()].live.iter().copied()).collect();
            for (j, e) in b.steps.iter().enumerate().rev() {
                let source = e.assign.and_then(|(dst, v)| live.contains(&dst).then_some(v));
                for k in &e.kill {
                    live.remove(k);
                }
                let input = if j + 1 == b.steps.len() { b.switch } else { source };
                if let Some(Input::Scalar(l) | Input::Tag(l)) = input {
                    if tracked.contains(&l) {
                        live.insert(l);
                    }
                }
            }
            if live != b.live {
                runtime[i].live = live;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let graph = |blocks: Vec<Block>, tracked: BTreeSet<Local>, runtime| {
        Some(Cfg(Arc::new(Graph {
            loops: natural_loops(&blocks),
            blocks,
            tags: tracked
                .iter()
                .filter_map(|&l| {
                    let def = body.local_decls[l].ty.ty_adt_def().filter(|d| d.is_enum())?;
                    Some((l, def.discriminants(tcx).map(|(_, d)| d.val).collect()))
                })
                .collect(),
            tracked,
            runtime,
            booleans: body.local_decls.iter_enumerated().filter_map(|(l, d)| d.ty.is_bool().then_some(l)).collect(),
        })))
    };
    [graph(runtime, tracked, true), graph(borrowck, BTreeSet::new(), false), None, None]
}
/// Reverse closure from DFS backedges. With a second entry this reaches
/// START_BLOCK without passing the header, so we cannot assign visits.
fn natural_loops(blocks: &[Block]) -> BTreeMap<LoopId, BTreeSet<BasicBlock>> {
    let mut preds = vec![vec![]; blocks.len()];
    let mut state = vec![0; blocks.len()];
    let mut stack = vec![(mir::START_BLOCK, false)];
    let mut back = vec![];
    while let Some((b, leave)) = stack.pop() {
        if leave {
            state[b.index()] = 2;
            continue;
        }
        if state[b.index()] != 0 {
            continue;
        }
        state[b.index()] = 1;
        stack.push((b, true));
        for &(_, t) in &blocks[b.index()].exits {
            preds[t.index()].push(b);
            if state[t.index()] == 1 {
                back.push((b, t))
            } else if state[t.index()] == 0 {
                stack.push((t, false))
            }
        }
    }
    let mut loops = BTreeMap::new();
    for (tail, h) in back {
        let set = loops.entry(LoopId(h)).or_insert_with(|| BTreeSet::from([h]));
        let mut work = vec![tail];
        while let Some(b) = work.pop() {
            if set.insert(b) {
                work.extend(preds[b.index()].iter().copied())
            }
        }
    }
    loops
}
impl Graph {
    pub fn reducible(&self) -> bool {
        self.loops.iter().all(|(lp, members)| lp.0 == mir::START_BLOCK || !members.contains(&mir::START_BLOCK))
    }
    pub fn inner(&self, b: BasicBlock) -> Option<LoopId> {
        self.loops.iter().filter(|(_, s)| s.contains(&b)).min_by_key(|(_, s)| s.len()).map(|(l, _)| *l)
    }
    pub fn block(&self, l: Location) -> &Block {
        &self.blocks[l.block.index()]
    }
    pub fn valid(&self, l: Location) -> bool {
        self.blocks.get(l.block.index()).is_some_and(|b| l.statement_index < b.steps.len())
    }
    pub fn edges(&self, l: Location) -> impl Iterator<Item = (BranchValue, Location)> + '_ {
        let b = self.block(l);
        let next = l.successor_within_block();
        (next.statement_index < b.steps.len()).then_some((Normal, next)).into_iter().chain(
            b.exits
                .iter()
                .filter(move |_| next.statement_index == b.steps.len())
                .map(|&(v, b)| (v, b.start_location())),
        )
    }
}

impl Cfg {
    /// Locations in the original borrowck body, including intra-block edges.
    pub fn successors(&self, at: Location) -> impl Iterator<Item = (BranchValue, Location)> + '_ {
        self.0.edges(at)
    }
    /// Innermost natural loop in this view.
    pub fn loop_at(&self, at: Location) -> Option<LoopId> {
        self.0.inner(at.block)
    }
}
