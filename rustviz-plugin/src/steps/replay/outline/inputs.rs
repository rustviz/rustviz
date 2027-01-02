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
pub(super) struct Operators(pub(super) BTreeMap<Site, Site>);

impl Operators {
    pub(super) fn callee(
        &self,
        file: &File,
        span: Span,
        source: CallSource,
    ) -> Check<Option<Site>> {
        let expression = site(file, span)?;
        let op = self.0.get(&expression);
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
    extent: Site,
    supply: Receipt,
}

pub(super) fn collect<'tcx>(
    file: &File,
    types: &rustc_middle::ty::TypeckResults<'tcx>,
    route: &Route<'tcx>,
    call: Site,
    args: impl IntoIterator<Item = &'tcx hir::Expr<'tcx>>,
    arguments: &mut Vec<Argument>,
) -> Check<()> {
    selected(
        file,
        types,
        route,
        call,
        args.into_iter().enumerate(),
        arguments,
    )
}

/// A generated address consumes a chosen value at its Ref. The
/// tuple moves the address afterwards. Use the same labelled input
/// as for an ordinary call, with the consumer at the first use.
pub(super) fn printed<'tcx>(
    file: &File,
    types: &rustc_middle::ty::TypeckResults<'tcx>,
    route: &Route<'tcx>,
    op: &crate::steps::formatting::instructions::Expansion,
    expression: &'tcx hir::Expr<'tcx>,
    arguments: &mut Vec<Argument>,
) -> Check<()> {
    #[derive(Default)]
    struct Roots<'tcx>(Vec<&'tcx hir::Expr<'tcx>>);
    impl<'tcx> Visitor<'tcx> for Roots<'tcx> {
        fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
            self.0.push(e);
        }
    }
    let mut roots = Roots::default();
    crate::steps::expansion::visit_written_inputs(expression, &mut roots);
    let args = op.addresses.iter().enumerate().flat_map(|(i, address)| {
        roots
            .0
            .iter()
            .copied()
            .filter(move |e| file.exact(address.token, e.span))
            .map(move |arg| (i, arg))
    });
    selected(file, types, route, op.path, args, arguments)
}

fn selected<'tcx>(
    file: &File,
    types: &rustc_middle::ty::TypeckResults<'tcx>,
    route: &Route<'tcx>,
    call: Site,
    args: impl Iterator<Item = (usize, &'tcx hir::Expr<'tcx>)>,
    arguments: &mut Vec<Argument>,
) -> Check<()> {
    for (index, arg) in args {
        if route.selected.contains_key(&arg.hir_id)
            || (matches!(arg.kind, E::Block(_, None))
                && !arg.span.from_expansion()
                && !types.expr_ty(arg).is_unit())
        {
            let supply = receipt(file, types, route, arg, Destination::Value)?;
            if supply.choice.is_none() {
                continue;
            }
            arguments.push(Argument {
                call,
                index,
                extent: site(file, arg.span)?,
                supply,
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
        if by_call.insert((a.call, a.index), a).is_some() {
            return Err(Error::Operand);
        }
    }
    let mut seen = HashSet::new();
    let mut take =
        |call: Site, index, consume: Location, source: Option<Local>, span: Option<Span>| {
            let Some(a) = by_call.remove(&(call, index)) else {
                return Ok(());
            };
            let src = source.ok_or(Error::Operand)?;
            // A MIR aggregate has no argument spans. Its operand's
            // private declaration must cover the whole choice.
            let span = span.unwrap_or(b.local_decls[src].source_info.span);
            if a.call != call
                || site(file, span)? != a.extent
                || slots[src.index()].is_some()
                || src == rustc_middle::mir::RETURN_PLACE
                || !seen.insert(a.extent)
            {
                return Err(Error::Operand);
            }
            let stage = Stage {
                receiver: Receiver::Argument { call, index },
                choice: a.supply.choice.ok_or(Error::Operand)?,
                supply: a.supply,
                consume,
            };
            if stages.insert(src, stage).is_some() {
                return Err(Error::Operand);
            }
            Ok(())
        };
    for op in &program.formats.calls {
        for (index, address) in op.addresses.iter().enumerate() {
            if let Some(place) = program.formats.temporaries.get(&address.source) {
                take(op.path, index, place.borrow, Some(address.source), None)?;
            }
        }
    }
    let moved = |op: &Operand<'tcx>| match op {
        Operand::Move(p) => p.as_local(),
        _ => None,
    };
    for (block, data) in b.basic_blocks.iter_enumerated() {
        if data.is_cleanup {
            continue;
        }
        let TerminatorKind::Call {
            func: Operand::Constant(callee),
            call_source,
            args,
            target: Some(_),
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
                        take(v.path, index, store, moved(op), None)?;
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
            take(call, index, loc, moved(&arg.node), Some(arg.span))?;
        }
    }
    Ok(())
}
