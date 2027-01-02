//! An input is numbered at the instruction that actually consumes
//! it. In particular an array store precedes the final vector call.
use super::*;
use crate::steps::vectors::instructions::Arm;
use rustc_middle::mir::{CallSource, Location, Operand, Rvalue, StatementKind, TerminatorKind};

/// The compiler names a normal call by its path and an operator by
/// the span of the whole expression. Only the latter needs a lookup.
/// Both the earlier fill and the final use must use this same key.
/// take_call consumes the corresponding occurrence exactly once.
#[derive(Default)]
pub(super) struct Operators(pub(super) BTreeMap<(usize, usize), Site>);

impl Operators {
    pub(super) fn callee(
        &self,
        file: &File,
        span: Span,
        source: CallSource,
    ) -> Check<Option<Site>> {
        let expression = site(file, span)?;
        let op = self.0.get(&(expression.start, expression.end));
        match source {
            CallSource::OverloadedOperator => Ok(op.copied()),
            CallSource::Normal if op.is_none() => token(file, span, true).map(Some),
            _ => Err(Error::Operand),
        }
    }
}

pub(super) struct Argument {
    call: Site,
    index: usize,
    choice: Site,
    supply: Receipt,
    transfers: Vec<Transfer>,
}

pub(super) fn collect<'tcx>(
    file: &File,
    types: &rustc_middle::ty::TypeckResults<'tcx>,
    route: &Route<'tcx>,
    call: Site,
    args: impl IntoIterator<Item = &'tcx hir::Expr<'tcx>>,
    arguments: &mut Vec<Argument>,
) -> Check<()> {
    for (index, arg) in args.into_iter().enumerate() {
        if route.selected.contains_key(&arg.hir_id) {
            let mut supply = receipt(file, route, arg, false, None)?;
            let transfers = if types.expr_ty(arg).is_ref() {
                transfers(file, types, route, arg, None, &mut supply)?
            } else {
                Vec::new()
            };
            arguments.push(Argument {
                call,
                index,
                choice: site(file, arg.span)?,
                supply,
                transfers,
            });
        }
    }
    Ok(())
}

pub(super) fn stages<'tcx>(
    file: &File,
    b: &Body<'tcx>,
    program: &lowered::Program,
    slots: &[Option<Slot>],
    operators: &Operators,
    arguments: Vec<Argument>,
    stages: &mut BTreeMap<Local, Stage>,
) -> Check<()> {
    if arguments.is_empty() {
        return Ok(());
    }
    let mut by_call = BTreeMap::new();
    for a in arguments {
        if by_call.insert((a.call.start, a.index), a).is_some() {
            return Err(Error::Operand);
        }
    }
    let mut seen = HashSet::new();
    let mut take =
        |call: Site, index, consume: Location, op: &Operand<'tcx>, span: Option<Span>| {
            let Some(a) = by_call.remove(&(call.start, index)) else {
                return Ok(());
            };
            let Operand::Move(p) = op else {
                return Err(Error::Operand);
            };
            let src = p.as_local().ok_or(Error::Operand)?;
            // A MIR aggregate has no argument spans. Its operand's
            // private declaration must cover the whole choice.
            let span = span.unwrap_or(b.local_decls[src].source_info.span);
            if a.call != call
                || site(file, span)? != a.choice
                || slots[src.index()].is_some()
                || src == rustc_middle::mir::RETURN_PLACE
                || !seen.insert(a.choice.start)
            {
                return Err(Error::Operand);
            }
            let stage = Stage {
                receiver: Receiver::Argument { call, index },
                choice: a.choice,
                supply: a.supply,
                transfers: a.transfers,
                consume,
            };
            if stages.insert(src, stage).is_some() {
                return Err(Error::Operand);
            }
            Ok(())
        };
    for (block, data) in b.basic_blocks.iter_enumerated() {
        if data.is_cleanup {
            continue;
        }
        let TerminatorKind::Call {
            func: Operand::Constant(callee),
            call_source,
            args,
            ..
        } = &data.terminator().kind
        else {
            continue;
        };
        let loc = b.terminator_loc(block);
        let call = if let Some(v) = program.vectors.calls.get(&loc) {
            match v.arm {
                Arm::List { store, .. } => {
                    let StatementKind::Assign(pair) =
                        &b[store.block].statements[store.statement_index].kind
                    else {
                        return Err(Error::Operand);
                    };
                    let Rvalue::Aggregate(_, items) = &pair.1 else {
                        return Err(Error::Operand);
                    };
                    for (index, op) in items.iter().enumerate() {
                        take(v.path, index, store, op, None)?;
                    }
                    continue;
                }
                Arm::Repeat { .. } => v.path,
                Arm::Empty(_) => continue,
            }
        } else if program.invocation(loc).is_none() {
            let Some(path) = operators.callee(file, callee.span, *call_source)? else {
                continue;
            };
            path
        } else {
            continue;
        };
        for (index, arg) in args.iter().enumerate() {
            take(call, index, loc, &arg.node, Some(arg.span))?;
        }
    }
    Ok(())
}
