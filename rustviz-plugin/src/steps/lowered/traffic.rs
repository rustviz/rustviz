//! Bound reference work before enumerating walks. A local can carry
//! an issue only if some sequence of transfers takes it from the
//! destination of that borrow to this local. Ignore order, kills,
//! mutually exclusive arms and the callee's choice of lifetimes.
//! These relaxations can add pairs but cannot remove any.
use super::*;
use rustc_middle::mir::Local;

#[derive(Default)]
struct Node {
    users: Vec<Local>,
    issues: usize,
    branches: usize,
    defined: bool,
}

// The first definition is in the ordinary grid. Each further
// definition is another possible incoming branch, even if it
// introduces no loan.
fn define(
    body: &Body<'_>,
    nodes: &mut [Node],
    place: Place<'_>,
    inputs: impl IntoIterator<Item = Local>,
) {
    let pointer = |l: &Local| body.local_decls[*l].ty.is_ref();
    let Some(target) = place.as_local().filter(pointer) else {
        return;
    };
    let dst = &mut nodes[target.index()];
    if dst.defined {
        dst.branches = dst.branches.saturating_add(1);
    }
    dst.defined = true;
    for source in inputs.into_iter().filter(pointer) {
        nodes[source.index()].users.push(target);
    }
}

pub(super) fn widths(
    facts: &rustc_borrowck::consumers::BodyWithBorrowckFacts<'_>,
) -> (usize, usize) {
    let b = &facts.body;
    let mut nodes: Vec<Node> = b.local_decls.iter().map(|_| Node::default()).collect();
    let private = |l: Local| l.index() > b.arg_count && !b.local_decls[l].is_user_variable();
    for arg in b.args_iter() {
        nodes[arg.index()].defined = true;
    }
    for block in b.basic_blocks.iter() {
        for stmt in &block.statements {
            let S::Assign(a) = &stmt.kind else { continue };
            let source = match &a.1 {
                Rvalue::Use(o) => o.place().and_then(|p| p.as_local()),
                Rvalue::Ref(_, _, p) if p.is_indirect() => Some(p.local),
                _ => None,
            };
            define(b, &mut nodes, a.0, source);
        }
        if let T::Call {
            destination, args, ..
        } = &block.terminator().kind
        {
            define(
                b,
                &mut nodes,
                *destination,
                args.iter().filter_map(|a| a.node.place()?.as_local()),
            );
        }
    }
    for (l, d) in b.local_decls.iter_enumerated() {
        if l.index() > b.arg_count
            && d.is_user_variable()
            && matches!(d.ty.kind(),ty::Ref(_,_,m) if m.is_mut())
        {
            let n = &mut nodes[l.index()].branches;
            *n = n.saturating_add(1);
        }
    }
    for loan in facts.borrow_set.location_map().values() {
        let dst = loan.assigned_place().local;
        let p = loan.borrowed_place();
        let n = &mut nodes[dst.index()];
        n.issues = n.issues.saturating_add(1);
        // A reborrow from private storage into private storage adds
        // a mutable link with no user declaration to pay for it.
        if matches!(
            loan.kind(),
            mir::BorrowKind::Mut {
                kind: mir::MutBorrowKind::Default
            }
        ) && matches!(p.projection.as_ref(), [mir::ProjectionElem::Deref])
            && private(p.local)
            && private(dst)
        {
            n.branches = n.branches.saturating_add(1);
        }
    }
    let mut pairs = 0usize;
    let mut ancestry = 0usize;
    let mut seen = vec![None; nodes.len()];
    let mut pending = Vec::new();
    for (i, node) in nodes.iter().enumerate() {
        if node.issues == 0 && node.branches == 0 {
            continue;
        }
        pending.push(Local::from_usize(i));
        while let Some(l) = pending.pop() {
            if seen[l.index()].replace(i) == Some(i) {
                continue;
            }
            pairs = pairs.saturating_add(node.issues);
            ancestry = ancestry.saturating_add(node.branches);
            pending.extend(&nodes[l.index()].users);
        }
    }
    (pairs, ancestry)
}
