//! A second interpreter of the borrowck body. No frozen effects,
//! solver loop map, constant transfer or monitor access extraction.
use super::*;
use mir::{
    visit::{MutatingUseContext as M, NonMutatingUseContext as N},
    Operand, Rvalue,
};

#[derive(Default)]
pub(super) struct Action {
    pub reads: BTreeSet<Local>,
    pub write: Option<Local>,
    pub dead: Option<Local>,
    pub address: Option<Local>,
    kills: BTreeSet<Local>,
    set: Option<Value>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Value {
    Bits(u128),
    Source(Local),
}

impl<'tcx> Visitor<'tcx> for Action {
    fn visit_place(&mut self, p: &mir::Place<'tcx>, c: PlaceContext, _: Location) {
        use PlaceContext::*;
        if matches!(c, MutatingUse(_) | NonMutatingUse(N::Move)) {
            self.kills.insert(p.local);
        }
        if c.is_use()
            && (!p.projection.is_empty() || !matches!(c, MutatingUse(M::Store | M::Call | M::AsmOutput | M::Drop)))
        {
            self.reads.insert(p.local);
        }
        for proj in p.projection {
            if let mir::ProjectionElem::Index(index) = proj {
                self.reads.insert(index);
            }
        }
    }
    fn visit_local(&mut self, l: Local, c: PlaceContext, _: Location) {
        if c.is_use() {
            self.reads.insert(l);
        }
    }
}
fn operand(op: &Operand<'_>) -> Option<Value> {
    match op {
        Operand::Constant(k) if k.const_.ty().is_bool() || k.const_.ty().is_char() || k.const_.ty().is_integral() => {
            let i = k.const_.try_to_scalar_int()?;
            Some(Value::Bits(i.to_bits(i.size())))
        }
        _ => op.place()?.as_local().map(Value::Source),
    }
}
pub(super) struct Block {
    pub len: usize,
    pub exits: Vec<(BranchValue, BasicBlock)>,
    test: Option<Value>,
    cases: Vec<u128>,
}
pub(super) struct Graph {
    pub blocks: Vec<Block>,
    pub loops: BTreeMap<LoopId, BTreeSet<BasicBlock>>,
    pub actions: BTreeMap<Location, Action>,
    excluded: BTreeSet<Local>,
    bools: BTreeSet<Local>,
    pub view: View,
}
fn dead(body: &mir::Body<'_>, mut bb: BasicBlock) -> bool {
    for _ in 0..=8 {
        if body[bb].statements.iter().any(|s| {
            !matches!(
                s.kind,
                St::Nop | St::StorageLive(_) | St::StorageDead(_) | St::FakeRead(..) | St::PlaceMention(..)
            )
        }) {
            return false;
        }
        match body[bb].terminator().kind {
            Term::Unreachable => return true,
            Term::Goto { target } | Term::FalseEdge { real_target: target, .. } => bb = target,
            _ => return false,
        }
    }
    false
}
pub(super) fn read<'tcx>(tcx: TyCtxt<'tcx>, body: &mir::Body<'tcx>, view: View) -> Graph {
    let mut actions = BTreeMap::new();
    let mut excluded = BTreeSet::new();
    let mut blocks = vec![];
    for (bb, b) in body.basic_blocks.iter_enumerated() {
        for (i, s) in b.statements.iter().enumerate() {
            let at = loc(bb.index(), i);
            let mut a = Action::default();
            match &s.kind {
                St::StorageLive(l) | St::StorageDead(l) => a.dead = Some(*l),
                St::SetDiscriminant { place, .. } => {
                    a.dead = place.as_local();
                    a.kills.insert(place.local);
                }
                St::Assign(pair) => {
                    a.visit_statement(s, at);
                    a.write = pair.0.as_local();
                    a.set = match &pair.1 {
                        Rvalue::Ref(_, kind, p) => {
                            a.address = p.as_local();
                            if matches!(kind, mir::BorrowKind::Mut { .. }) {
                                excluded.insert(p.local);
                            }
                            None
                        }
                        Rvalue::RawPtr(_, p) => {
                            excluded.insert(p.local);
                            None
                        }
                        Rvalue::Use(op) => operand(op),
                        Rvalue::Aggregate(kind, _) => {
                            if let mir::AggregateKind::Adt(id, v, ..) = **kind {
                                let def = tcx.adt_def(id);
                                def.is_enum().then(|| Value::Bits(def.discriminant_for_variant(tcx, v).val))
                            } else {
                                None
                            }
                        }
                        Rvalue::Discriminant(p) => p.as_local().map(Value::Source),
                        _ => None,
                    };
                }
                St::Intrinsic(_) => a.visit_statement(s, at),
                _ => {}
            }
            actions.insert(at, a);
        }
        let at = body.terminator_loc(bb);
        let term = b.terminator();
        let mut a = Action::default();
        a.visit_terminator(term, at);
        if let Term::Call { destination, .. } = term.kind {
            a.write = destination.as_local();
        }
        actions.insert(at, a);
        let mut block = Block { len: at.statement_index + 1, exits: vec![], cases: vec![], test: None };
        if let Term::SwitchInt { discr, targets } = &term.kind {
            block.test = operand(discr);
            block.cases = targets.iter().map(|(i, _)| i).collect();
        }
        for (i, to) in term.successors().enumerate() {
            let v = match &term.kind {
                Term::SwitchInt { .. } => block.cases.get(i).copied().map_or(Otherwise, Case),
                Term::FalseEdge { .. } => {
                    if i == 0 {
                        Real
                    } else {
                        Imaginary
                    }
                }
                Term::Yield { resume, .. } if to != *resume => CoroutineDrop,
                Term::Drop { target, unwind, .. }
                    if to != *target && !matches!(unwind,mir::UnwindAction::Cleanup(u) if *u==to) =>
                {
                    CoroutineDrop
                }
                _ if body[to].is_cleanup && !b.is_cleanup => Unwind,
                _ => Normal,
            };
            if view == View::Borrowck || !(v == Imaginary || body[to].is_cleanup || dead(body, to)) {
                block.exits.push((v, to));
            }
        }
        blocks.push(block);
    }
    // DFS ancestry identifies headers. Find members using reverse reachability.
    let mut loops = BTreeMap::new();
    let mut prev = vec![vec![]; blocks.len()];
    let mut seen = BTreeSet::new();
    let mut stack = vec![(mir::START_BLOCK, vec![])];
    while let Some((bb, mut ancestors)) = stack.pop() {
        if !seen.insert(bb) {
            continue;
        }
        ancestors.push(bb);
        for &(_, to) in &blocks[bb.index()].exits {
            prev[to.index()].push(bb);
            if ancestors.contains(&to) {
                loops.entry(LoopId(to)).or_insert_with(BTreeSet::new).insert(bb);
            } else {
                stack.push((to, ancestors.clone()));
            }
        }
    }
    for (h, m) in &mut loops {
        let mut todo: Vec<_> = m.iter().copied().collect();
        *m = BTreeSet::from([h.0]);
        while let Some(b) = todo.pop() {
            if m.insert(b) {
                todo.extend(&prev[b.index()]);
            }
        }
    }
    let bools = body.local_decls.iter_enumerated().filter_map(|(l, d)| d.ty.is_bool().then_some(l)).collect();
    Graph { blocks, loops, actions, excluded, bools, view }
}

// Interpret the whole path, retaining even locals with no future tests.
#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct Env(BTreeMap<Local, Value>);
impl Env {
    pub fn block(&self, g: &Graph, bb: BasicBlock, branch: BranchValue) -> Option<Self> {
        if g.view == View::Borrowck {
            return Some(Self::default());
        }
        let mut env = self.0.clone();
        let b = &g.blocks[bb.index()];
        for i in 0..b.len {
            let a = &g.actions[&loc(bb.index(), i)];
            let resolve = |v| match v {
                Value::Source(k) if g.excluded.contains(&k) => None,
                Value::Source(k) if matches!(env.get(&k), Some(Value::Bits(_))) => Some(env[&k]),
                _ => Some(v),
            };
            let set = a.set.and_then(resolve);
            if i + 1 == b.len {
                match b.test.and_then(resolve) {
                    Some(Value::Bits(n)) => {
                        if branch != if b.cases.contains(&n) { Case(n) } else { Otherwise } {
                            return None;
                        }
                    }
                    Some(Value::Source(k)) => {
                        let value = match branch {
                            Case(n) => Some(n),
                            Otherwise if g.bools.contains(&k) && b.cases.len() == 1 => Some(1 - b.cases[0]),
                            _ => None,
                        };
                        if let Some(n) = value {
                            if let Some(Value::Source(src)) = env.insert(k, Value::Bits(n)) {
                                env.insert(src, Value::Bits(n));
                            }
                        }
                    }
                    _ => {}
                }
            }
            for dead in a.kills.iter().copied().chain(a.dead) {
                env.remove(&dead);
                env.retain(|_, v| *v != Value::Source(dead));
            }
            if let (Some(k), Some(v)) = (a.write, set) {
                if !g.excluded.contains(&k) && !matches!(v,Value::Source(src) if a.kills.contains(&src)) {
                    env.insert(k, v);
                }
            }
        }
        Some(Self(env))
    }
}
