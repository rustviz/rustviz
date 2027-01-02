//! The compiler path of a for expression. HIR identifies the outer
//! temporary, the binder and the target. The actual item, switch
//! cases, receiver loans and exhaustion come from borrow-check MIR.
use super::*;
use mir::{Local, Location, Place, ProjectionElem as P};
use rustc_hir::{
    self as hir, ExprKind as E, LangItem as L, MatchSource::ForLoopDesugar as Generated,
};
use rustc_middle::ty::{self, Ty};
use rustc_span::{DesugaringKind, Span, SyntaxContext};

mod private;

pub(in crate::steps) struct Parts<'t> {
    pub head: &'t hir::Expr<'t>,
    pub header: &'t hir::Expr<'t>,
    pub item: &'t hir::Pat<'t>,
    pub body: &'t hir::Expr<'t>,
    exit: &'t hir::Expr<'t>,
}

// Follow just the generated parentage. All expressions contributed
// by the program go to the ordinary syntax visitor.
pub(in crate::steps) fn parts<'t>(e: &hir::Expr<'t>) -> Option<Parts<'t>> {
    let E::DropTemps(setup) = e.kind else {
        return None;
    };
    let E::Match(call, [it], Generated) = setup.kind else {
        return None;
    };
    let E::Call(_, [head]) = call.kind else {
        return None;
    };
    let E::Loop(frame, _, hir::LoopSource::ForLoop, _) = it.body.kind else {
        return None;
    };
    let [stmt] = frame.stmts else { return None };
    let hir::StmtKind::Expr(choice) = stmt.kind else {
        return None;
    };
    let E::Match(_, [empty, full], Generated) = choice.kind else {
        return None;
    };
    let hir::PatKind::Struct(_, [field], _) = full.pat.kind else {
        return None;
    };
    if frame.expr.is_some() || [it, empty, full].iter().any(|a| a.guard.is_some()) {
        return None;
    }
    Some(Parts {
        head,
        header: it.body,
        item: field.pat,
        body: full.body,
        exit: empty.body,
    })
}

pub(super) fn syntax<'t>(
    tcx: TyCtxt<'t>,
    file: &File,
    owner: LocalDefId,
    outer: &hir::Block<'t>,
    e: &hir::Expr<'t>,
    statement: Span,
) -> Result<(Syntax, SyntaxContext)> {
    let p = parts(e).context("for desugaring")?;
    let E::Break(target, None) = p.exit.kind else {
        bail!("missing exhaustion")
    };
    let E::Block(inner, None) = p.body.kind else {
        bail!("missing body")
    };
    let hir::PatKind::Binding(hir::BindingMode(hir::ByRef::No, _), _, ident, None) = p.item.kind
    else {
        bail!("item pattern")
    };
    let types = tcx.typeck(owner);
    let context = p.header.span.ctxt();
    let source = p.header.span.source_callsite();
    ensure!(
        source == e.span.source_callsite()
            && !source.from_expansion()
            && p.header.span.is_desugaring(DesugaringKind::ForLoop)
            && p.exit.span.ctxt() == context
            && target.target_id == Ok(p.header.hir_id)
            && target.label.is_none()
            && types.expr_ty(e).is_unit()
            && types.expr_ty(p.exit).is_never()
            && types.expr_ty(p.header).is_unit()
            && types.pat_ty(p.item) == tcx.types.i32
            && !p.item.span.from_expansion()
            && !inner.span.from_expansion()
            && !inner.targeted_by_break
            && !outer.targeted_by_break,
        "for target, binding or type"
    );
    let at = |span| file.original_site(span).context("missing source");
    let expression = at(source)?;
    let body = at(inner.span)?;
    let binding = at(ident.span)?;
    let head = at(p.head.span)?;
    let keyword = file
        .keyword(expression.start, binding.start, "for")
        .context("for keyword")?;
    ensure!(
        binding.end <= head.start && head.end <= body.start && body.end == expression.end,
        "for source order"
    );
    let (breaks, continues) = outline::departures(tcx, file, owner, p.header, inner)?;
    let ty::Adt(adt, args) = *types.expr_ty(p.head).kind() else {
        bail!("iterator source")
    };
    let inclusive = tcx.is_lang_item(adt.did(), L::RangeInclusiveStruct);
    ensure!(
        p.head.span.is_desugaring(DesugaringKind::RangeExpr)
            && (inclusive || tcx.is_lang_item(adt.did(), L::Range))
            && args.len() == 1
            && args.type_at(0) == tcx.types.i32,
        "range type"
    );
    Ok((
        Syntax {
            outer: at(outer.span)?,
            statement: at(statement.source_callsite())?,
            expression,
            keyword,
            body,
            breaks,
            continues,
            test: Some(head),
            items: Some(Items {
                binding,
                head,
                source: Iterable::Range { inclusive },
            }),
        },
        context,
    ))
}

#[derive(PartialEq, Eq)]
pub(in crate::steps) struct Protocol {
    pub build: Location,
    pub into: Location,
    pub iterator: Local,
    pub direct: (Location, Local),
    pub reservation: (Location, Local),
    pub next: Location,
    pub dispatch: Location,
    pub empty: BasicBlock,
    pub impossible: BasicBlock,
    pub exhausted: Location,
    pub copy: Location,
    pub binding: Local,
    pub private: BTreeSet<Local>,
    pub controls: BTreeSet<Location>,
}

impl Protocol {
    pub(in crate::steps) fn receiver(&self, l: Local) -> bool {
        l == self.direct.1 || l == self.reservation.1
    }
}

fn callee(tcx: TyCtxt<'_>, term: &T<'_>, lang: L) -> bool {
    matches!(term, T::Call { func: Operand::Constant(f), .. }
        if matches!(*f.const_.ty().kind(), ty::FnDef(d, _) if tcx.is_lang_item(d, lang)))
}

fn moved(op: &Operand<'_>) -> Option<Local> {
    if let Operand::Move(p) = op {
        p.as_local()
    } else {
        None
    }
}

fn scalar<'t>(tcx: TyCtxt<'t>, b: &Body<'t>, op: &Operand<'t>) -> bool {
    match op {
        Operand::Constant(c) => c.const_.ty() == tcx.types.i32,
        Operand::Move(p) => p.as_local().is_some_and(|l| {
            !b.local_decls[l].is_user_variable()
                && l.index() > b.arg_count
                && b.local_decls[l].ty == tcx.types.i32
        }),
        _ => false,
    }
}

fn unit(b: &Body<'_>, p: Place<'_>, value: &Rvalue<'_>) -> bool {
    p.as_local().is_some_and(|l| {
        b.local_decls[l].ty.is_unit()
            && (l == mir::RETURN_PLACE
                || l.index() > b.arg_count && !b.local_decls[l].is_user_variable())
    }) && matches!(value, Rvalue::Use(Operand::Constant(c)) if c.const_.ty().is_unit())
}

fn at(block: BasicBlock, statement_index: usize) -> Location {
    Location {
        block,
        statement_index,
    }
}

fn store<'b, 't>(b: &'b Body<'t>, loc: Location) -> Result<(Local, &'b Rvalue<'t>)> {
    let s = b[loc.block]
        .statements
        .get(loc.statement_index)
        .context("missing instruction")?;
    let S::Assign(a) = &s.kind else {
        bail!("missing assignment at {loc:?}")
    };
    Ok((a.0.as_local().context("projected storage")?, &a.1))
}

fn live(b: &Body<'_>, block: BasicBlock, index: usize) -> Result<Local> {
    let stmt = b[block].statements.get(index).context("missing storage")?;
    let S::StorageLive(l) = stmt.kind else {
        bail!("missing storage at {block:?}[{index}]")
    };
    Ok(l)
}

fn parameter<'t>(tcx: TyCtxt<'t>, ty: Ty<'t>, lang: L) -> bool {
    matches!(*ty.kind(), ty::Adt(adt, args) if tcx.is_lang_item(adt.did(), lang)
        && args.len() == 1 && args.type_at(0) == tcx.types.i32)
}

pub(super) fn read<'t>(
    tcx: TyCtxt<'t>,
    file: &File,
    b: &Body<'t>,
    header: BasicBlock,
    context: SyntaxContext,
    syntax: &Syntax,
    items: Items,
) -> Result<Protocol> {
    let real = |span| file.original_site(span);
    let generated = |span: Span| span.ctxt() == context && span.from_expansion();
    let local = |l: Local| &b.local_decls[l];
    let Iterable::Range { inclusive } = items.source;
    let lang = if inclusive {
        L::RangeInclusiveStruct
    } else {
        L::Range
    };
    let mut calls = b.basic_blocks.iter_enumerated().filter(|(_, row)| {
        generated(row.terminator().source_info.span)
            && callee(tcx, &row.terminator().kind, L::IntoIterIntoIter)
    });
    let (build_end, first) = calls.next().context("missing into_iter")?;
    let T::Call {
        destination,
        args,
        target: Some(transfer),
        ..
    } = &first.terminator().kind
    else {
        bail!("no into_iter return")
    };
    ensure!(
        calls.next().is_none()
            && args.len() == 1
            && real(first.terminator().source_info.span) == Some(items.head),
        "into_iter invocation"
    );
    let range = moved(&args[0].node).context("no input range")?;
    let temporary = destination.as_local().context("into_iter result")?;
    let into = b.terminator_loc(build_end);
    let transfer = *transfer;
    let (iterator, value) = store(b, at(transfer, 3))?;
    ensure!(
        parameter(tcx, local(range).ty, lang)
            && local(range).ty == local(temporary).ty
            && local(range).ty == local(iterator).ty
            && b[transfer].statements.len() == 4
            && matches!(b[transfer].statements[0].kind,S::StorageDead(l) if l == range)
            && matches!(&b[transfer].statements[1].kind,S::PlaceMention(p) if p.as_local() == Some(temporary))
            && live(b, transfer, 2)? == iterator
            && matches!(value, Rvalue::Use(op) if moved(op) == Some(temporary))
            && (transfer == header
                || matches!(b[transfer].terminator().kind,T::Goto {target} if target == header)),
        "iterator delivery"
    );
    let build = private::build(tcx, file, b, items.head, range, into, inclusive)?;

    // Each round has precisely one receiver. Retain both loans,
    // including the private reservation on the immediate address.
    let T::FalseUnwind {
        real_target: ask, ..
    } = b[header].terminator().kind
    else {
        bail!("no head edge")
    };
    let next = b.terminator_loc(ask);
    let invoke = b[ask].terminator();
    let T::Call {
        args,
        destination,
        target: Some(tag),
        ..
    } = &invoke.kind
    else {
        bail!("no selection")
    };
    let tag = *tag;
    let result = destination.as_local().context("option destination")?;
    let (base, first) = store(b, at(ask, 4))?;
    let (arg, second) = store(b, at(ask, 5))?;
    let unit_slot = live(b, ask, 0)?;
    ensure!(next.statement_index == 6 && local(unit_slot).ty.is_unit()
        && live(b, ask, 1)? == result && live(b, ask, 2)? == arg && live(b, ask, 3)? == base
        && [base,arg].iter().all(|l| matches!(*local(*l).ty.kind(),ty::Ref(_, t, hir::Mutability::Mut) if t == local(iterator).ty))
        && matches!(first, Rvalue::Ref(_,mir::BorrowKind::Mut{kind:mir::MutBorrowKind::Default}, p)
            if p.as_local() == Some(iterator))
        && matches!(second,Rvalue::Ref(_,mir::BorrowKind::Mut{kind:mir::MutBorrowKind::TwoPhaseBorrow}, p)
            if p.local == base && matches!(p.projection.as_ref(), [P::Deref]))
        && callee(tcx, &invoke.kind, L::IteratorNext) && args.len() == 1
        && moved(&args[0].node) == Some(arg) && parameter(tcx, local(result).ty, L::Option)
        && generated(invoke.source_info.span) && real(invoke.source_info.span) == Some(items.head),
        "receiver of next");

    let dispatch = b.terminator_loc(tag);
    let (discriminant, read) = store(b, at(tag, 2))?;
    let T::SwitchInt { discr, targets } = &b[tag].terminator().kind else {
        bail!("no option switch")
    };
    ensure!(
        dispatch.statement_index == 3
            && matches!(b[tag].statements[0].kind, S::StorageDead(l) if l == arg)
            && matches!(&b[tag].statements[1].kind, S::PlaceMention(p) if p.as_local() == Some(result))
            && matches!(read, Rvalue::Discriminant(p) if p.as_local() == Some(result))
            && moved(discr) == Some(discriminant)
            && targets.all_values() == [0, 1]
            && real(b[tag].terminator().source_info.span) == Some(items.head),
        "iterator dispatch"
    );
    let &[empty, full, impossible] = targets.all_targets() else {
        bail!("option alternatives")
    };
    let T::FalseEdge {
        real_target,
        imaginary_target,
    } = b[empty].terminator().kind
    else {
        bail!("no None edge")
    };
    let exhausted = at(real_target, 0);
    let (dest, end) = store(b, exhausted)?;
    ensure!(
        b[empty].statements.is_empty()
            && imaginary_target == full
            && matches!(b[impossible].terminator().kind, T::Unreachable)
            && b[impossible].statements.len() == 1
            && matches!(&b[impossible].statements[0].kind, S::FakeRead(boxed)
            if matches!(boxed.0,mir::FakeReadCause::ForMatchedPlace(None)) && boxed.1.as_local() == Some(result))
            && unit(b, dest.into(), end)
            && generated(b[real_target].statements[0].source_info.span)
            && real(b[real_target].statements[0].source_info.span) == Some(syntax.expression),
        "exhaustion"
    );

    let copy = at(full, 1);
    let (binding, content) = store(b, copy)?;
    ensure!(
        live(b, full, 0)? == binding
            && local(binding).is_user_variable()
            && local(binding).ty == tcx.types.i32
            && matches!(content, Rvalue::Use(Operand::Copy(p)) if p.local == result &&
            matches!(p.projection.as_ref(), [P::Downcast(_,v),P::Field(f,t)]
                if v.index()==1 && f.index()==0 && *t==tcx.types.i32))
            && file
                .token(b[full].statements[1].source_info.span, false)
                .ok()
                == Some(items.binding),
        "item copy"
    );

    let private = BTreeSet::from([
        range,
        temporary,
        iterator,
        base,
        arg,
        result,
        discriminant,
        unit_slot,
    ]);
    ensure!(
        private.len() == 8
            && private.iter().all(
                |&l| l.index() > b.arg_count && (l == iterator || !local(l).is_user_variable())
            ),
        "iterator locals"
    );
    let mut protocol = Protocol {
        build,
        into,
        iterator,
        direct: (at(ask, 4), base),
        reservation: (at(ask, 5), arg),
        next,
        dispatch,
        empty,
        impossible,
        exhausted,
        copy,
        binding,
        private,
        controls: BTreeSet::from([build, into, copy, exhausted]),
    };
    let closed = if inclusive {
        0
    } else {
        build.statement_index + 1
    };
    protocol
        .controls
        .extend((closed..into.statement_index).map(|i| at(into.block, i)));
    for block in [transfer, ask, tag, empty, impossible] {
        protocol
            .controls
            .extend((0..=b[block].statements.len()).map(|i| at(block, i)));
    }
    private::check(file, b, &mut protocol, syntax, context, dest)?;
    Ok(protocol)
}
