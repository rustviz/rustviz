//! Refinements to the runtime CFG used for initialization and drops.

use std::collections::BTreeMap;

use rustc_middle::mir::{AggregateKind, BasicBlock, Body, Location, Operand, Place, ProjectionElem, Rvalue, StatementKind, TerminatorKind};
use rustc_middle::ty::{TyCtxt, TyKind, TypingEnv};
use rustc_mir_dataflow::move_paths::MoveData;

/// Check whether every incoming path supplies None or an already moved
/// value. The distinction matters even though neither path has a payload
/// to drop.
pub(super) fn previous_option<'tcx>(
    tcx: TyCtxt<'tcx>,
    body: &Body<'tcx>,
    at: Location,
    place: Place<'tcx>,
    reachable: &std::collections::BTreeSet<BasicBlock>,
    moves: &MoveData<'tcx>,
) -> Option<super::schema::PreviousOption> {
    let Some(local) = place.as_local() else { return None };
    let TyKind::Adt(def, _) = *body.local_decls[local].ty.kind() else { return None };
    if !tcx.is_lang_item(def.did(), rustc_hir::LangItem::Option) {
        return None;
    }
    let Some(none) = def.variants().iter_enumerated().find_map(|(index, variant)|
        tcx.is_lang_item(variant.def_id, rustc_hir::LangItem::OptionNone).then_some(index))
    else { return None };
    if body.basic_blocks.iter().flat_map(|block| &block.statements).any(|stmt|
        matches!(&stmt.kind, StatementKind::Assign(a) if matches!(a.1,
            Rvalue::RawPtr(_, p) | Rvalue::Ref(_, rustc_middle::mir::BorrowKind::Mut { .. }, p)
                if p.local == local && !p.is_indirect())))
    {
        return None;
    }
    let tag = def.discriminant_for_variant(tcx, none).val;
    let moves_value = |at: Location| moves.loc_map[at].iter()
        .any(|&out| moves.move_paths[moves.moves[out].path].place == place);
    let mut work = vec![(at, None)];
    let mut fuel = 128;
    let mut saw_none = false;
    let mut saw_move = false;
    while let Some((at, successor)) = work.pop() {
        if fuel == 0 { return None; }
        fuel -= 1;
        let block = &body[at.block];
        if successor.is_some() && matches!(&block.terminator().kind,
            TerminatorKind::Call { destination, .. } if *destination == place)
        {
            return None;
        }
        if successor.is_some() && moves_value(at) {
            saw_move = true;
            continue;
        }
        let decision = successor.and_then(|successor| match &block.terminator().kind {
            TerminatorKind::Drop { place: dropped, .. } if *dropped == place => Some(Err(())),
            TerminatorKind::SwitchInt { discr, targets } => {
                let discr = discr.place()?;
                let is_tag = block.statements.iter().enumerate().rev().find_map(|(index, stmt)| match &stmt.kind {
                    StatementKind::Assign(a) if a.0 == discr =>
                        Some(matches!(a.1, Rvalue::Discriminant(p) if p == place)
                            && !block.statements[index + 1..].iter().enumerate().any(|(offset, stmt)| {
                                moves_value(Location { statement_index: index + 1 + offset, ..at })
                                    || match &stmt.kind {
                                        StatementKind::Assign(a) => a.0.local == local,
                                        StatementKind::SetDiscriminant { place, .. } => place.local == local,
                                        StatementKind::StorageLive(l) | StatementKind::StorageDead(l) => *l == local,
                                        _ => false,
                                    }
                            })),
                    _ => None,
                }) == Some(true);
                if !is_tag { return None; }
                let selected = def.discriminants(tcx).filter(|(_, d)| targets.target_for_value(d.val) == successor)
                    .map(|(_, d)| d.val).collect::<Vec<_>>();
                (selected.as_slice() == [tag]).then_some(Ok(()))
            }
            _ => None,
        });
        match decision {
            Some(Ok(())) => { saw_none = true; continue; },
            Some(Err(())) => return None,
            None => {}
        }
        enum Previous { None, Moved, Unknown }
        let none_if = |none| if none { Previous::None } else { Previous::Unknown };
        let initialized = block.statements[..at.statement_index].iter().enumerate().rev().find_map(|(statement_index, st)| match &st.kind {
            StatementKind::Assign(a) if a.0 == place =>
                Some(none_if(super::body::assigned_none(tcx, body, Location { statement_index, ..at }, place, &a.1))),
            StatementKind::StorageLive(l) | StatementKind::StorageDead(l) if *l == local => Some(Previous::Unknown),
            StatementKind::SetDiscriminant { place: p, variant_index } if **p == place =>
                Some(none_if(*variant_index == none)),
            _ if moves_value(Location { statement_index, ..at }) => Some(Previous::Moved),
            _ => None,
        });
        match initialized {
            Some(Previous::None) => { saw_none = true; continue; },
            Some(Previous::Moved) => { saw_move = true; continue; },
            Some(Previous::Unknown) => return None,
            None => {}
        }
        let size = work.len();
        work.extend(body.basic_blocks.predecessors()[at.block].iter()
            .filter(|pred| reachable.contains(pred) && !body[**pred].is_cleanup)
            .map(|&pred| (body.terminator_loc(pred), Some(at.block))));
        if work.len() == size { return None; }
    }
    use super::schema::PreviousOption;
    saw_none.then_some(if saw_move { PreviousOption::NoneOrMoved } else { PreviousOption::NoneOnAllPaths })
}

/// The first call to `next` on a freshly constructed nonempty integer
/// range (`a..b`, `a..=b`, constant bounds) returns Some. Give that call its own path. Its original block and
/// switch still serve subsequent iterations, which can return None.
pub(super) fn enter_nonempty_ranges<'tcx>(tcx: TyCtxt<'tcx>, env: TypingEnv<'tcx>, body: &mut Body<'tcx>) -> BTreeMap<BasicBlock, Vec<BasicBlock>> {
    let entries: Vec<_> = body.basic_blocks.iter_enumerated()
        .filter_map(|(bb, _)| range_entry(tcx, env, body, bb))
        .collect();
    let mut copies = BTreeMap::<_, Vec<_>>::new();
    for RangeEntry { entry, head, next, test, some, .. } in entries {
        let blocks = body.basic_blocks_mut();
        let Some(head) = head else {
            blocks[test].terminator_mut().kind = TerminatorKind::Goto { target: some };
            continue;
        };
        let mut first_test = blocks[test].clone();
        first_test.terminator_mut().kind = TerminatorKind::Goto { target: some };
        let first_test = blocks.push(first_test);
        let mut first_next = blocks[next].clone();
        let TerminatorKind::Call { target, .. } = &mut first_next.terminator_mut().kind else { continue };
        *target = Some(first_test);
        let first_next = blocks.push(first_next);
        let mut first_head = blocks[head].clone();
        first_head.terminator_mut().kind = TerminatorKind::Goto { target: first_next };
        let first_head = blocks.push(first_head);
        blocks[entry].terminator_mut().kind = TerminatorKind::Goto { target: first_head };
        for (original, copy) in [(head, first_head), (next, first_next), (test, first_test)] {
            copies.entry(original).or_default().push(copy);
        }
    }
    copies
}

struct RangeEntry {
    entry: BasicBlock,
    head: Option<BasicBlock>,
    next: BasicBlock,
    test: BasicBlock,
    some: BasicBlock,
    iterator: rustc_middle::mir::Local,
    bounds: Option<std::ops::Range<u128>>,
}

fn range_entry<'tcx>(
    tcx: TyCtxt<'tcx>, env: TypingEnv<'tcx>, body: &Body<'tcx>, construct: BasicBlock,
) -> Option<RangeEntry> {
    let lang = tcx.lang_items();
    let data = &body.basic_blocks[construct];
    let TerminatorKind::Call { func, args, destination, target: Some(entry), .. } = &data.terminator().kind else { return None };
    if Some(func.const_fn_def()?.0) != lang.into_iter_fn() { return None; }
    if body.basic_blocks.predecessors()[*entry].as_slice() != [construct] { return None; }
    let [arg] = &**args else { return None };
    let range = arg.node.place()?;
    let (start, end, inclusive) = match data.statements.last().map(|s| &s.kind) {
        // `a..b`: a `Range` built just before the call.
        Some(StatementKind::Assign(built)) if built.0 == range => {
            let Rvalue::Aggregate(kind, bounds) = &built.1 else { return None };
            let AggregateKind::Adt(def, _, _, None, None) = **kind else { return None };
            if Some(def) != lang.range_struct() { return None; }
            let [Operand::Constant(start), Operand::Constant(end)] = bounds.raw.as_slice() else { return None };
            (start, end, false)
        }
        // `a..=b`: `RangeInclusive::new(a, b)` returning into this block.
        _ if !data.statements.iter().any(|s| matches!(&s.kind, StatementKind::Assign(a) if a.0.local == range.local)) => {
            let [pred] = body.basic_blocks.predecessors()[construct].as_slice() else { return None };
            let TerminatorKind::Call { func, args, destination, target: Some(target), .. } = &body.basic_blocks[*pred].terminator().kind
                else { return None };
            if *target != construct || *destination != range
                || Some(func.const_fn_def()?.0) != lang.range_inclusive_new_method() { return None; }
            let [start, end] = &**args else { return None };
            let (Operand::Constant(start), Operand::Constant(end)) = (&start.node, &end.node) else { return None };
            (start, end, true)
        }
        _ => return None,
    };
    if start.const_.ty() != end.const_.ty() { return None; }
    let lo = start.const_.try_eval_bits(tcx, env)?;
    let hi = end.const_.try_eval_bits(tcx, env)?;
    let below = |a: std::cmp::Ordering| if inclusive { a.is_le() } else { a.is_lt() };
    let nonempty = match start.const_.ty().kind() {
        TyKind::Int(_) => {
            let size = tcx.layout_of(env.as_query_input(start.const_.ty())).ok()?.size;
            below(size.sign_extend(lo).cmp(&size.sign_extend(hi)))
        }
        TyKind::Uint(_) => below(lo.cmp(&hi)),
        _ => false,
    };
    if !nonempty { return None; }

    let data = &body.basic_blocks[*entry];
    let mut iterators = data.statements.iter().filter_map(|statement| match &statement.kind {
        StatementKind::Assign(iterator) if matches!(&iterator.1, Rvalue::Use(Operand::Move(from)) if from == destination) => Some(iterator.0),
        _ => None,
    });
    let iterator = iterators.next()?;
    if iterators.next().is_some() { return None; }
    let (head, next) = match data.terminator().kind {
        TerminatorKind::Goto { target: head } => {
            let data = &body.basic_blocks[head];
            match data.terminator().kind {
                TerminatorKind::Goto { target: next } | TerminatorKind::FalseUnwind { real_target: next, .. } if data.statements.is_empty() => (Some(head), next),
                TerminatorKind::Call { .. } if body.basic_blocks.predecessors()[head].as_slice() == [*entry] => (None, head),
                _ => return None,
            }
        }
        // If every iteration exits, MIR may merge the entry and first
        // next call. This block has only the IntoIterator predecessor.
        TerminatorKind::Call { .. } => (None, *entry),
        _ => return None,
    };
    let data = &body.basic_blocks[next];
    let TerminatorKind::Call { func, args, destination, target: Some(test), .. } = &data.terminator().kind else { return None };
    if Some(func.const_fn_def()?.0) != lang.next_fn()
        || body.basic_blocks.predecessors()[*test].as_slice() != [next] { return None; }
    let [arg] = &**args else { return None };
    let [.., directly, reborrow] = data.statements.as_slice() else { return None };
    let (StatementKind::Assign(directly), StatementKind::Assign(reborrow)) = (&directly.kind, &reborrow.kind) else { return None };
    if !matches!(&directly.1, Rvalue::Ref(_, _, from) if *from == iterator)
        || !matches!(&reborrow.1, Rvalue::Ref(_, _, from)
            if from.local == directly.0.as_local()? && from.projection.as_slice() == [ProjectionElem::Deref])
        || arg.node.place()? != reborrow.0
    {
        return None;
    }

    let data = &body.basic_blocks[*test];
    let TerminatorKind::SwitchInt { discr, targets } = &data.terminator().kind else { return None };
    let StatementKind::Assign(tag) = &data.statements.last()?.kind else { return None };
    if discr.place()? != tag.0 || !matches!(&tag.1, Rvalue::Discriminant(from) if from == destination) { return None; }
    let ty = destination.ty(&body.local_decls, tcx).ty;
    let TyKind::Adt(adt, _) = ty.kind() else { return None };
    let some = lang.option_some_variant()?;
    let (variant, _) = adt.variants().iter_enumerated().find(|(_, v)| v.def_id == some)?;
    let some = targets.target_for_value(adt.discriminant_for_variant(tcx, variant).val);
    // For bounded enumeration only. Decline negative-to-positive
    // wraparound and inclusive overflow, preserving the entry proof.
    let bounds = hi.checked_add(u128::from(inclusive))
        .filter(|&end| lo < end && end - lo <= 64).map(|end| lo..end);
    Some(RangeEntry { entry: *entry, head, next, test: *test, some, iterator: iterator.as_local()?, bounds })
}

/// Is this successor selected at most once in the entire body? Follow
/// the Some payload through copies to a comparison with an integer
/// literal. Require a single straight-line path from Some to the test,
/// an unexposed iterator, and no path back to its construction.
pub(super) fn single_range_arm<'tcx>(
    tcx: TyCtxt<'tcx>, body: &Body<'tcx>, switch: BasicBlock, target: BasicBlock,
) -> Option<bool> {
    use rustc_middle::mir::{BinOp, Local};
    let TerminatorKind::SwitchInt { discr, targets } = &body[switch].terminator().kind else { return None };
    let cmp = discr.place()?.as_local()?;
    let StatementKind::Assign(test) = &body[switch].statements.last()?.kind else { return None };
    if test.0.as_local()? != cmp { return None; }
    let Rvalue::BinaryOp(op, pair) = &test.1 else { return None };
    let (operand, Operand::Constant(c)) = &**pair else { return None };
    let value = c.const_.try_to_scalar_int()?;
    let sign = if c.const_.ty().is_signed() { 1 << (value.size().bits() - 1) } else { 0 };
    let rhs = value.to_bits(value.size()) ^ sign;
    let mut input = operand.place()?.as_local()?;
    let preds = body.basic_blocks.predecessors();
    let mut bb = switch;
    let mut seen = std::collections::BTreeSet::new();
    let mut chain = vec![];
    let (item, some) = 'trace: loop {
        if !seen.insert(bb) { return None; }
        for st in body[bb].statements.iter().rev() {
            let StatementKind::Assign(a) = &st.kind else { continue };
            if a.0.local != input { continue; }
            let Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) = a.1 else { return None };
            chain.push(input);
            if matches!(p.projection.as_slice(), [ProjectionElem::Downcast(..), ProjectionElem::Field(f, _)] if f.index() == 0) {
                break 'trace (p.local, bb);
            }
            input = p.as_local()?;
        }
        let [prev] = preds[bb].as_slice() else { return None };
        bb = *prev;
    };
    let mut tags = preds[some].iter().filter(|&&p| !matches!(body[p].terminator().kind,
        TerminatorKind::FalseEdge { real_target, .. } if real_target != some));
    let tag = tags.next()?;
    if tags.next().is_some() { return None; }
    let (construct, range) = body.basic_blocks.indices().find_map(|bb| {
        let r = range_entry(tcx, body.typing_env(tcx), body, bb)?;
        (r.some == some && r.test == *tag).then_some((bb, r))
    })?;
    if !matches!(body[range.next].terminator().kind, TerminatorKind::Call { destination, .. }
        if destination.as_local() == Some(item)) { return None; }
    let head = range.head?;
    if preds[range.next].as_slice() != [head] || !body.basic_blocks.dominators().dominates(range.entry, head) { return None; }
    let mut work: Vec<_> = preds[construct].to_vec();
    seen.clear();
    while let Some(p) = work.pop() {
        if p == construct { return None; }
        if seen.insert(p) { work.extend(&preds[p]); }
    }
    // A second definition or a mutable escape could change the
    // iteration value. Only the receiver of next may borrow the range.
    let protected = |l: Local| chain.contains(&l) || l == item || l == range.iterator;
    for (block, data) in body.basic_blocks.iter_enumerated() {
        for (i, st) in data.statements.iter().enumerate() {
            if let StatementKind::Assign(a) = &st.kind {
                if let Rvalue::Ref(_, _, p) | Rvalue::RawPtr(_, p) = a.1 {
                    if protected(p.local) && !(p.local == range.iterator && block == range.next && i + 2 == data.statements.len()) {
                        return None;
                    }
                }
                if a.0.local == range.iterator && block != range.entry || a.0.local == item { return None; }
            }
        }
        if matches!(data.terminator().kind, TerminatorKind::Call { destination, .. }
            if protected(destination.local) && block != range.next) { return None; }
    }
    let mut hits = 0;
    for n in range.bounds? {
        let selected = match op {
            BinOp::Eq => n ^ sign == rhs,
            BinOp::Gt => n ^ sign > rhs,
            _ => return None,
        };
        hits += usize::from(targets.target_for_value(u128::from(selected)) == target);
    }
    Some(hits == 1)
}
