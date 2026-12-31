//! A second recognizer on the MIR that borrow checking used. The
//! normal chain is ordered by successors, never by block number.
mod aggregate;
mod interface;
use super::{Interfaces, Lifetime, Signature};
use interface::signature;

use super::formatting::instructions::Program as Formats;
use super::words::Ground;
use super::{Check, DefKind, File, Kind, LocalDefId, Reason::*, Site, Span, TyCtxt};
use rustc_hir::def_id::DefId;
use rustc_middle::mir::{
    self, Body, Operand, Place, Rvalue, StatementKind as S, TerminatorKind as T,
};
use rustc_middle::ty::{self, Ty};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Serialize)]
pub(super) struct Chain {
    pub interfaces: Interfaces,
    #[serde(skip)]
    pub arithmetic: super::arithmetic::Program,
    #[serde(skip)]
    pub formats: Formats,
    pub normal: Vec<usize>,
    pub cleanup: BTreeSet<usize>,
    #[serde(serialize_with = "root_map")]
    pub roots: Vec<Root>,
    pub parameters: usize,
    pub result: Kind,
    pub size: Size,
}

#[derive(Serialize)]
pub(super) struct Root {
    #[serde(skip)]
    pub name: String,
    #[serde(skip)]
    pub token: Site,
    pub local: usize,
    pub ty: Kind,
    pub mutable: bool,
}

// Preserve the step 1 trace for unique names. Disambiguate every
// repeated spelling with the byte offset of the declaration token.
fn root_map<S: serde::Serializer>(roots: &[Root], s: S) -> Result<S::Ok, S::Error> {
    let mut counts = BTreeMap::new();
    for r in roots {
        *counts.entry(&r.name).or_insert(0) += 1;
    }
    roots
        .iter()
        .map(|r| {
            let key = if counts[&r.name] > 1 {
                format!("{}@{}", r.name, r.token.start)
            } else {
                r.name.clone()
            };
            (key, r)
        })
        .collect::<BTreeMap<_, _>>()
        .serialize(s)
}

#[derive(Serialize, Default)]
pub(super) struct Size {
    locals: usize,
    locations: usize,
    rows: usize,
    occurrences: usize,
    path_cells: usize,
    #[serde(skip_serializing_if = "is_zero")]
    witnesses: usize,
}

fn is_zero(count: &usize) -> bool {
    *count == 0
}

impl Size {
    pub fn excess(&self) -> Option<(&'static str, usize, usize)> {
        // Charge scratch and cleanup even if they have no visible
        // column. Saturation cannot wrap a large input into the lesson.
        let grid = self
            .locals
            .max(1)
            .saturating_mul(self.locations.max(self.rows));
        let uses = self
            .occurrences
            .saturating_mul(self.occurrences.max(self.locations));
        [
            ("grid", grid, 1_200_000),
            ("uses", uses, 1_200_000),
            ("paths", self.path_cells, 400_000_000),
            ("witnesses", self.witnesses, 1_200_000),
        ]
        .into_iter()
        .find(|&(_, measured, limit)| measured > limit)
    }
}

fn counts(b: &Body<'_>) -> (usize, Vec<usize>) {
    use mir::{
        visit::{PlaceContext, Visitor},
        Local, Location,
    };
    struct Count(Vec<usize>);
    impl<'tcx> Visitor<'tcx> for Count {
        fn visit_local(&mut self, l: Local, _: PlaceContext, _: Location) {
            self.0[l.index()] = self.0[l.index()].saturating_add(1);
        }
    }
    let mut count = Count(vec![0; b.local_decls.len()]);
    let mut locations = 0usize;
    for (block, bb) in b.basic_blocks.iter_enumerated() {
        locations = locations
            .saturating_add(bb.statements.len())
            .saturating_add(1);
        for (statement_index, s) in bb.statements.iter().enumerate() {
            count.visit_statement(
                s,
                Location {
                    block,
                    statement_index,
                },
            );
        }
        count.visit_terminator(
            bb.terminator(),
            Location {
                block,
                statement_index: bb.statements.len(),
            },
        );
    }
    (locations, count.0)
}

// Only calls can join lifetime requirements. Count possible joins
// before any loan replay. A whole-place Ref can introduce at most
// one loan, each shared local can hold at most one set of loans.
fn witness_cells<'tcx>(tcx: TyCtxt<'tcx>, b: &Body<'tcx>, span: usize) -> usize {
    let join = b.basic_blocks.iter().any(|bb| {
        matches!(&bb.terminator().kind,
            T::Call { destination, args, .. }
                if b.local_decls[destination.local].ty.is_ref()
                    && args.iter().filter(|a| a.node.ty(&b.local_decls,tcx).is_ref()).nth(1).is_some())
    });
    if !join {
        return 0;
    }
    let addresses = b.basic_blocks.iter().flat_map(|bb| &bb.statements).filter(|s|
        matches!(&s.kind, S::Assign(a) if matches!(&a.1, Rvalue::Ref(_,_,p) if p.projection.is_empty()))
    ).count();
    let references = b.local_decls.iter().filter(|d| d.ty.is_ref()).count();
    references.saturating_mul(addresses).saturating_mul(span)
}

fn size<'tcx>(
    tcx: TyCtxt<'tcx>,
    facts: &rustc_borrowck::consumers::BodyWithBorrowckFacts<'tcx>,
    rows: usize,
) -> Check<(Size, Vec<usize>)> {
    let b = &facts.body;
    let input = facts.input_facts.as_deref().ok_or((MissingFacts, b.span))?;
    let paths = input
        .path_is_var
        .len()
        .saturating_add(input.child_path.len());
    let path_cells = input
        .cfg_edge
        .len()
        .saturating_mul(paths)
        .saturating_add(input.subset_base.len());
    let (locations, counts) = counts(b);
    // A final return leaves a destination of type ! in the table.
    // No instruction, even a storage marker, may mention it.
    for (l, d) in b.local_decls.iter_enumerated() {
        if d.ty.is_never() && counts[l.index()] != 0 {
            return Err((Type, d.source_info.span));
        }
    }
    Ok((
        Size {
            locals: b.local_decls.len() - 1,
            locations,
            rows,
            occurrences: counts.iter().copied().max().unwrap_or(0),
            path_cells,
            witnesses: witness_cells(tcx, b, locations.max(rows)),
        },
        counts,
    ))
}

// Identify primitive types in the actual MIR by equality with rustc's
// interned types. This also limits constants to the same closed set.
fn scalar<'tcx>(tcx: TyCtxt<'tcx>, t: Ty<'tcx>) -> Option<Kind> {
    let types = &tcx.types;
    [
        (types.unit, Kind::UNIT),
        (types.bool, Kind::Value(Ground::Bool)),
        (types.i8, Kind::Value(Ground::I8)),
        (types.i16, Kind::Value(Ground::I16)),
        (types.i32, Kind::Value(Ground::I32)),
        (types.i64, Kind::Value(Ground::I64)),
        (types.i128, Kind::Value(Ground::I128)),
        (types.isize, Kind::Value(Ground::Isize)),
        (types.u8, Kind::Value(Ground::U8)),
        (types.u16, Kind::Value(Ground::U16)),
        (types.u32, Kind::Value(Ground::U32)),
        (types.u64, Kind::Value(Ground::U64)),
        (types.u128, Kind::Value(Ground::U128)),
        (types.usize, Kind::Value(Ground::Usize)),
        (types.f32, Kind::Value(Ground::F32)),
        (types.f64, Kind::Value(Ground::F64)),
        (types.char, Kind::Value(Ground::Char)),
    ]
    .into_iter()
    .find_map(|(ty, kind)| (ty == t).then_some(kind))
}

pub(super) fn classify<'tcx>(tcx: TyCtxt<'tcx>, t: Ty<'tcx>, at: Span) -> Check<Kind> {
    if let Some(kind) = scalar(tcx, t) {
        return Ok(kind);
    }
    if matches!(t.kind(),ty::Adt(d,args) if args.is_empty() && Some(d.did())==tcx.lang_items().string())
    {
        return Ok(Kind::STRING);
    }
    if matches!(t.kind(), ty::Tuple(_) | ty::Adt(..)) {
        // The ground value has no free parameters. Compare the
        // post-analysis answers to the source reader's builder answers.
        return super::whole::classify(tcx, ty::TypingEnv::fully_monomorphized(), t, at);
    }
    if let ty::Ref(_, inner, rustc_hir::Mutability::Not) = *t.kind() {
        if inner.is_str() {
            return Ok(Kind::STR);
        }
        if !inner.is_ref() {
            if let Kind::Value(ground) = classify(tcx, inner, at)? {
                return Ok(Kind::Shared(ground));
            }
        }
    }
    Err((Type, at))
}

fn place(p: Place<'_>, at: Span) -> Check<()> {
    if p.projection.is_empty() {
        Ok(())
    } else {
        Err((Projection, at))
    }
}

fn operand<'tcx>(tcx: TyCtxt<'tcx>, o: &Operand<'tcx>, at: Span) -> Check<()> {
    match o {
        Operand::Copy(p) | Operand::Move(p) => place(*p, at),
        Operand::Constant(c) if scalar(tcx, c.const_.ty()).is_some() => Ok(()),
        Operand::Constant(c)
            if matches!(c.const_, mir::Const::Val(mir::ConstValue::Slice { .. }, t)
            if classify(tcx,t,at) == Ok(Kind::STR)) =>
        {
            Ok(())
        }
        _ => Err((UnsupportedOperand, at)),
    }
}

fn statement<'tcx>(
    tcx: TyCtxt<'tcx>,
    b: &Body<'tcx>,
    s: &mir::Statement<'tcx>,
    cleanup: bool,
) -> Check<()> {
    let at = s.source_info.span;
    if at.from_expansion() {
        return Err((Expansion, at));
    }
    match &s.kind {
        S::StorageLive(_) | S::StorageDead(_) | S::Nop => Ok(()),
        S::AscribeUserType(pair, _) => place(pair.0, at),
        S::FakeRead(pair) if matches!(pair.0, mir::FakeReadCause::ForLet(None)) => {
            place(pair.1, at)
        }
        S::Assign(pair) => {
            place(pair.0, at)?;
            match &pair.1 {
                // The separate arithmetic pass must consume every
                // operation and every field projection on this path.
                Rvalue::BinaryOp(..) | Rvalue::UnaryOp(..) if !cleanup => Ok(()),
                Rvalue::Use(Operand::Move(p)) if !cleanup && !p.projection.is_empty() => Ok(()),
                Rvalue::Use(Operand::Constant(c)) if c.const_.ty().is_adt() => {
                    let ty = c.const_.ty();
                    let owner = b.source.def_id();
                    if tcx.def_kind(owner) == DefKind::AssocFn
                        && tcx.inherent_impl_of_assoc(owner).is_some_and(|d| {
                            tcx.type_of(d).instantiate_identity().skip_norm_wip() == ty
                        })
                        && ty == b.local_decls[pair.0.local].ty
                        && c.user_ty.is_none()
                        && matches!(c.const_, mir::Const::Val(mir::ConstValue::ZeroSized, _))
                        && matches!(ty.kind(),ty::Adt(d,args) if args.is_empty() && d.is_struct()
                            && matches!(d.non_enum_variant().ctor,Some((rustc_hir::def::CtorKind::Const,_))))
                    {
                        Ok(())
                    } else {
                        Err((UnsupportedOperand, at))
                    }
                }
                Rvalue::Use(o) => operand(tcx, o, at),
                Rvalue::Ref(_, mir::BorrowKind::Shared, p) if !cleanup => {
                    // The path pass below checks both declared types.
                    if matches!(p.projection.as_ref(), [mir::ProjectionElem::Deref]) {
                        Ok(())
                    } else {
                        place(*p, at)
                    }
                }
                Rvalue::Aggregate(k, fields) => {
                    aggregate::check(tcx, b, pair.0.local, k, &fields.raw, at)
                }
                _ => Err((UnsupportedValue, at)),
            }
        }
        _ => Err((UnsupportedStatement, at)),
    }
}

/// A compiler constant containing the literal is the sole exception
/// to the plain by-value call signature. Do not accept a scratch
/// reference, a named constant or a projected place as its input.
fn construction<'tcx>(
    tcx: TyCtxt<'tcx>,
    id: rustc_hir::def_id::DefId,
    generics: ty::GenericArgsRef<'tcx>,
    input: &Operand<'tcx>,
    dest: Ty<'tcx>,
) -> bool {
    if generics.len() != 2
        || tcx.get_diagnostic_item(rustc_span::Symbol::intern("from_fn")) != Some(id)
        || !matches!(dest.kind(),ty::Adt(a,params) if params.is_empty() && Some(a.did())==tcx.lang_items().string())
        || generics[0].as_type() != Some(dest)
    {
        return false;
    }
    let Operand::Constant(c) = input else {
        return false;
    };
    let mir::Const::Val(mir::ConstValue::Slice { .. }, kind) = c.const_ else {
        return false;
    };
    let shared = |t: Ty<'tcx>| matches!(t.kind(),ty::Ref(_,r,m) if !m.is_mut() && matches!(r.kind(),ty::Str));
    shared(kind) && generics[1].as_type().is_some_and(shared)
}

// The actual instantiated signature must consume exactly the element
// (Box) or nothing (Vec), and return this particular global container.
fn container<'tcx>(
    tcx: TyCtxt<'tcx>,
    b: &Body<'tcx>,
    id: DefId,
    params: ty::GenericArgsRef<'tcx>,
    args: &[rustc_span::Spanned<Operand<'tcx>>],
    dest: Ty<'tcx>,
) -> bool {
    if id.is_local() || params.len() != 1 || tcx.def_kind(id) != DefKind::AssocFn {
        return false;
    }
    let Some(element) = params[0].as_type() else {
        return false;
    };
    let ty::Adt(adt, actual) = *dest.kind() else {
        return false;
    };
    if actual.len() != 2
        || actual[0].as_type() != Some(element)
        || !matches!(actual[1].as_type().map(|a| a.kind()),
            Some(ty::Adt(a,p)) if Some(a.did()) == tcx.lang_items().global_alloc_ty() && p.is_empty())
    {
        return false;
    }
    let sig = tcx
        .fn_sig(id)
        .instantiate(tcx, params)
        .skip_norm_wip()
        .skip_binder();
    sig.output() == dest
        && match args {
            [arg] => {
                Some(id) == tcx.get_diagnostic_item(rustc_span::sym::box_new)
                    && Some(adt.did()) == tcx.lang_items().owned_box()
                    && sig.inputs() == [element]
                    && arg.node.ty(&b.local_decls, tcx) == element
            }
            [] => {
                Some(id) == tcx.get_diagnostic_item(rustc_span::Symbol::intern("vec_new"))
                    && tcx.is_diagnostic_item(rustc_span::sym::Vec, adt.did())
                    && sig.inputs().is_empty()
            }
            _ => false,
        }
}

// Rust uses a call terminator for an overloaded dereference. Admit
// only the Deref language trait instantiated on the standard String.
// The result of the method is a reference to Self::Target. Check the
// actual destination after normalization as well as the receiver.
fn string_deref<'tcx>(
    tcx: TyCtxt<'tcx>,
    id: DefId,
    params: ty::GenericArgsRef<'tcx>,
    input: Ty<'tcx>,
    dest: Ty<'tcx>,
    at: Span,
) -> bool {
    let Some(trait_id) = tcx.lang_items().deref_trait() else {
        return false;
    };
    let [param] = params[..] else { return false };
    let Some(owner) = param.as_type() else {
        return false;
    };
    !id.is_local()
        && tcx.def_kind(id) == DefKind::AssocFn
        && tcx.trait_of_assoc(id) == Some(trait_id)
        && tcx.item_name(id) == rustc_span::sym::deref
        && classify(tcx, owner, at) == Ok(Kind::STRING)
        && matches!(input.kind(),ty::Ref(_,inner,mir::Mutability::Not) if *inner==owner)
        && classify(tcx, dest, at) == Ok(Kind::STR)
}

// The resolved MIR callee and its substitution determine which
// method this is. The receiver must be a fresh direct shared borrow.
fn string_method<'tcx>(
    tcx: TyCtxt<'tcx>,
    id: DefId,
    params: ty::GenericArgsRef<'tcx>,
    dest: Ty<'tcx>,
    at: Span,
) -> bool {
    let owned = |t: Ty<'tcx>| matches!(t.kind(),ty::Adt(a,p) if p.is_empty() && Some(a.did())==tcx.lang_items().string());
    let slice =
        !id.is_local() && tcx.is_diagnostic_item(rustc_span::Symbol::intern("string_as_str"), id);
    let recognized = if Some(id) == tcx.lang_items().clone_fn() {
        params.len() == 1 && params[0].as_type() == Some(dest) && owned(dest)
    } else {
        tcx.def_kind(id) == DefKind::AssocFn
            && params.is_empty()
            && (slice || (tcx.item_name(id) == rustc_span::sym::len && dest == tcx.types.usize))
            && tcx
                .inherent_impl_of_assoc(id)
                .is_some_and(|imp| owned(tcx.type_of(imp).instantiate_identity().skip_norm_wip()))
    };
    if !recognized {
        return false;
    }
    let sig = tcx
        .fn_sig(id)
        .instantiate(tcx, params)
        .skip_norm_wip()
        .skip_binder();
    let [receiver] = sig.inputs() else {
        return false;
    };
    if classify(tcx, *receiver, at) != Ok(Kind::Shared(Ground::String)) {
        return false;
    }
    if !slice {
        return sig.output() == dest;
    }
    // The destination has its own region. Compare the binder of
    // the result with that of the receiver, then check the shape of
    // the actual destination independently of its inference variable.
    matches!((receiver.kind(),sig.output().kind()),
       (ty::Ref(a,_,_),ty::Ref(b,t,mir::Mutability::Not)) if a==b && t.is_str())
        && classify(tcx, dest, at) == Ok(Kind::STR)
}

/// A normal drop, assertion or call can have an unwind edge without introducing
/// a second ordinary path. Every such edge must lead into cleanup.
/// There is no forgotten suffix after return and no unwritten loop.
fn blocks(b: &Body<'_>) -> Check<(Vec<usize>, BTreeSet<usize>)> {
    let mut twins = BTreeSet::new();
    let mut normal = Vec::new();
    let mut unwind_blocks = BTreeSet::new();
    let mut visited = BTreeSet::new();
    let mut pending = vec![(mir::START_BLOCK, false)];
    while let Some((mut bb, cleanup)) = pending.pop() {
        let mut chain = BTreeSet::new();
        loop {
            let block = &b.basic_blocks[bb];
            let term = block.terminator();
            let at = term.source_info.span;
            if block.is_cleanup != cleanup {
                return Err((Cleanup, at));
            }
            if !chain.insert(bb) {
                return Err((Cycle, at));
            }
            if !visited.insert(bb) {
                break;
            }
            if cleanup {
                unwind_blocks.insert(bb.index());
            } else {
                normal.push(bb.index());
            }
            if cleanup {
                for (index, s) in block.statements.iter().enumerate() {
                    if matches!(s.kind, S::Assign(_)) && (index != 0 || !twins.remove(&bb)) {
                        return Err((Cleanup, s.source_info.span));
                    }
                }
            }
            let (target, unwind) = match &term.kind {
                T::Assert {
                    expected: false,
                    target,
                    unwind,
                    ..
                } if !cleanup => (*target, *unwind),
                T::Goto { target } => {
                    bb = *target;
                    continue;
                }
                T::Return if !cleanup => break,
                T::UnwindResume | T::UnwindTerminate(_) if cleanup => break,
                T::Drop {
                    place: p,
                    target,
                    unwind,
                    drop: None,
                    async_fut: None,
                    replace,
                    ..
                } => {
                    place(*p, at)?;
                    if *replace {
                        let mir::UnwindAction::Cleanup(other) = unwind else {
                            return Err((Cleanup, at));
                        };
                        if cleanup
                            || !twins.insert(*other)
                            || !aggregate::twin(b, *target, *other, *p, at)
                        {
                            return Err((Cleanup, at));
                        }
                    }
                    (*target, *unwind)
                }
                T::Call {
                    target: Some(target),
                    unwind,
                    call_source: mir::CallSource::Normal | mir::CallSource::OverloadedOperator,
                    ..
                } if !cleanup => (*target, *unwind),
                T::Call { .. } => return Err((Call, at)),
                _ => return Err((Branch, at)),
            };
            if let mir::UnwindAction::Cleanup(edge) = unwind {
                if cleanup {
                    return Err((Cleanup, at));
                }
                pending.push((edge, true));
            }
            bb = target;
        }
    }
    if let Some((_, block)) = b
        .basic_blocks
        .iter_enumerated()
        .find(|(bb, _)| !visited.contains(bb))
    {
        return Err((Detached, block.terminator().source_info.span));
    }
    if !twins.is_empty() {
        return Err((Cleanup, b.span));
    }
    Ok((normal, unwind_blocks))
}

fn instructions<'tcx>(
    tcx: TyCtxt<'tcx>,
    b: &Body<'tcx>,
    normal: &[usize],
    cleanup: &BTreeSet<usize>,
    forms: &Formats,
) -> Check<Interfaces> {
    let mut interfaces = Interfaces::new();
    let mut installed: BTreeSet<_> = b.args_iter().collect();
    let mut string_borrows = BTreeSet::new();
    for &n in normal.iter().chain(cleanup) {
        let bb = mir::BasicBlock::from_usize(n);
        let block = &b[bb];
        let term = block.terminator();
        let at = term.source_info.span;
        let cleanup = block.is_cleanup;
        for (statement_index, s) in block.statements.iter().enumerate() {
            let loc = mir::Location {
                block: bb,
                statement_index,
            };
            if forms.steps.contains_key(&loc) || forms.support.contains(&loc) {
                continue;
            }
            statement(tcx, b, s, cleanup)?;
            if let S::Assign(pair) = &s.kind {
                let dst = pair.0.local;
                if b.local_decls[dst].ty.is_ref() && !installed.insert(dst) {
                    return Err((SecondReference, s.source_info.span));
                }
                if let Rvalue::Ref(_, _, p) = pair.1 {
                    let decl = &b.local_decls[p.local];
                    if !p.projection.is_empty() {
                        let dest = b.local_decls[dst].ty;
                        if !matches!((decl.ty.kind(),dest.kind()),
                              (ty::Ref(_,a,mir::Mutability::Not),ty::Ref(_,b,mir::Mutability::Not)) if a==b)
                        {
                            return Err((Projection, s.source_info.span));
                        }
                    } else if decl.ty.is_ref()
                        || !(decl.is_user_variable()
                            || (1..=b.arg_count).contains(&p.local.index()))
                    {
                        return Err((UnsupportedValue, s.source_info.span));
                    } else if classify(tcx, decl.ty, s.source_info.span) == Ok(Kind::STRING)
                        && !b.local_decls[dst].is_user_variable()
                    {
                        string_borrows.insert(dst);
                    }
                }
            }
        }
        let last = b.terminator_loc(bb);
        if forms.steps.contains_key(&last) || forms.support.contains(&last) {
            continue;
        }
        if at.from_expansion() {
            return Err((Expansion, at));
        }

        if let T::Call {
            func,
            args,
            destination,
            call_source,
            ..
        } = &term.kind
        {
            let Operand::Constant(f) = func else {
                return Err((Call, at));
            };
            let ty::FnDef(id, params) = *f.const_.ty().kind() else {
                return Err((Call, at));
            };
            place(*destination, at)?;
            if b.local_decls[destination.local].ty.is_ref() && !installed.insert(destination.local)
            {
                return Err((SecondReference, at));
            }
            if matches!(call_source, mir::CallSource::OverloadedOperator) {
                let [arg] = &args[..] else {
                    return Err((Call, at));
                };
                if !matches!(arg.node,Operand::Move(p) if p.projection.is_empty())
                    || !string_deref(
                        tcx,
                        id,
                        params,
                        arg.node.ty(&b.local_decls, tcx),
                        b.local_decls[destination.local].ty,
                        at,
                    )
                {
                    return Err((Call, at));
                }
            } else if id.is_local()
                || container(
                    tcx,
                    b,
                    id,
                    params,
                    args,
                    b.local_decls[destination.local].ty,
                )
            {
                if id.is_local() {
                    if params.iter().any(|arg| arg.as_region().is_none()) {
                        return Err((Call, at));
                    }
                    let declared = signature(tcx, id, at).map_err(|_| (Call, at))?;
                    interfaces.insert(id.index.as_u32(), declared);
                }
                for arg in args.iter() {
                    operand(tcx, &arg.node, arg.span)?;
                }
            } else if string_method(tcx, id, params, b.local_decls[destination.local].ty, at) {
                if !matches!(&args[..],[arg] if matches!(arg.node,Operand::Move(p) if p.projection.is_empty() && string_borrows.remove(&p.local)))
                {
                    return Err((Call, at));
                }
            } else if args.len() != 1
                || !construction(
                    tcx,
                    id,
                    params,
                    &args[0].node,
                    b.local_decls[destination.local].ty,
                )
            {
                return Err((Call, at));
            }
        }
    }
    Ok(interfaces)
}

pub(super) fn read(tcx: TyCtxt<'_>, file: &File, id: LocalDefId) -> Check<Chain> {
    let own = signature(tcx, id.to_def_id(), tcx.def_span(id))?;
    let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, id);
    let b = &facts.body;
    if b.span.from_expansion() {
        return Err((Expansion, b.span));
    }
    // In particular, cfg can erase an attributed statement before
    // there is any MIR to inspect. Use the span of this actual body.
    let snippet = tcx
        .sess
        .source_map()
        .span_to_snippet(b.span)
        .map_err(|_| (MissingSource, b.span))?;
    use rustc_lexer::TokenKind as K;
    let mut at = b.span.lo();
    let mut function = false;
    let mut bangs = BTreeSet::new();
    for token in rustc_lexer::tokenize(&snippet, rustc_lexer::FrontmatterAllowed::No) {
        let end = at + rustc_span::BytePos(token.len);
        let here = b.span.with_lo(at).with_hi(end);
        match token.kind {
            K::Pound
            | K::LineComment { doc_style: Some(_) }
            | K::BlockComment {
                doc_style: Some(_), ..
            } => return Err((Attribute, here)),
            K::Bang if !snippet[(end - b.span.lo()).0 as usize..].starts_with('=') => {
                bangs.insert(at);
            }
            K::Ident if token.len == 2 => {
                let start = (at - b.span.lo()).0 as usize;
                function |= &snippet[start..start + 2] == "fn";
            }
            K::OpenBrace if !function => return Err((FunctionItem, here)),
            _ => (),
        }
        at = end;
    }
    // A delegation can lower to the same call as a forwarding
    // function. Only the latter has a written fn before its body.
    if !function || !snippet.ends_with('}') {
        return Err((FunctionItem, b.span));
    }
    if b.coroutine.is_some() || b.is_polymorphic {
        return Err((Header, b.span));
    }

    let (normal, cleanup) = blocks(b)?;
    let formats = Formats::read(tcx, file, b, &normal, bangs)?;
    let mut interfaces = instructions(tcx, b, &normal, &cleanup, &formats)?;
    interfaces.insert(id.local_def_index.as_u32(), own);
    let mut roots = vec![];
    let mut slots = BTreeSet::new();
    for info in &b.var_debug_info {
        if matches!(info.value,mir::VarDebugInfoContents::Place(p) if formats.bindings.contains(&p.local))
        {
            continue;
        }
        let at = info.source_info.span;
        if at.from_expansion() {
            return Err((Expansion, at));
        }
        let mir::VarDebugInfoContents::Place(p) = info.value else {
            return Err((Pattern, at));
        };
        if info.composite.is_some() {
            return Err((Pattern, at));
        }
        place(p, at)?;
        let d = &b.local_decls[p.local];
        let root = Root {
            name: info.name.to_string(),
            token: file.token(at, false)?,
            local: p.local.index(),
            ty: classify(tcx, d.ty, at)?,
            mutable: d.mutability.is_mut(),
        };
        roots.push(root);
        if !slots.insert(p.local) {
            return Err((Name, at));
        }
    }
    roots.sort_by_key(|r| r.token.start);
    if roots.windows(2).any(|p| p[0].token.end > p[1].token.start) {
        return Err((Name, b.span));
    }
    for (l, d) in b.local_decls.iter_enumerated() {
        if formats.private.contains_key(&l) {
            continue;
        }
        let at = d.source_info.span;
        if at.from_expansion() && !formats.results.contains(&l) {
            return Err((Expansion, at));
        }
        let named = d.is_user_variable() || (1..=b.arg_count).contains(&l.index());
        if slots.contains(&l) != named {
            return Err((Pattern, at));
        }
        if named {
            if let mir::LocalInfo::User(form) = d.local_info() {
                if !matches!(
                    form,
                    mir::BindingForm::Var(mir::VarBindingForm {
                        binding_mode: rustc_hir::BindingMode(rustc_hir::ByRef::No, _),
                        ..
                    })
                ) {
                    return Err((Pattern, at));
                }
            }
        }
        // An (integer, bool) temporary is also a perfectly good public
        // value. Only the complete checked arithmetic sequence may
        // use a projection of an overflow pair.
        if named || !d.ty.is_never() {
            let kind = classify(tcx, d.ty, at)?;
            if kind.marked_result() {
                let env = ty::TypingEnv::post_analysis(tcx, id);
                if d.ty.needs_drop(tcx, env) != kind.needs_drop()
                    || tcx.type_is_copy_modulo_regions(env, d.ty) == kind.moves()
                {
                    return Err((Type, at));
                }
            }
        }
    }
    let (size, counts) = size(tcx, facts, snippet.lines().count())?;
    let arithmetic = super::arithmetic::read(tcx, b, &normal, &counts)?;
    Ok(Chain {
        interfaces,
        formats,
        arithmetic,
        normal,
        cleanup,
        roots,
        parameters: b.arg_count,
        result: classify(tcx, b.local_decls[mir::RETURN_PLACE].ty, b.span)?,
        size,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inclusive_bounds_and_saturation() {
        let exact = Size {
            locals: 400,
            locations: 3000,
            rows: 800,
            occurrences: 400,
            path_cells: 400_000_000,
            witnesses: 1_200_000,
        };
        assert_eq!(exact.excess(), None);
        for (s, excess) in [
            (
                Size {
                    witnesses: 1_200_001,
                    ..exact
                },
                ("witnesses", 1_200_001, 1_200_000),
            ),
            (
                Size {
                    locals: 401,
                    ..exact
                },
                ("grid", 1_203_000, 1_200_000),
            ),
            (
                Size {
                    rows: 3001,
                    ..exact
                },
                ("grid", 1_200_400, 1_200_000),
            ),
            (
                Size {
                    occurrences: 401,
                    ..exact
                },
                ("uses", 1_203_000, 1_200_000),
            ),
            (
                Size {
                    path_cells: 400_000_001,
                    ..exact
                },
                ("paths", 400_000_001, 400_000_000),
            ),
            (
                Size {
                    rows: usize::MAX,
                    ..exact
                },
                ("grid", usize::MAX, 1_200_000),
            ),
            (
                Size {
                    occurrences: usize::MAX,
                    ..exact
                },
                ("uses", usize::MAX, 1_200_000),
            ),
        ] {
            assert_eq!(s.excess(), Some(excess));
        }
    }

    #[test]
    fn each_guard_must_use_the_right_scratch_and_the_right_values() {
        use crate::steps::{arithmetic, compiler_test::with_compiler};
        use mir::{AssertKind as A, BinOp as B, Operand as O, Rvalue as R};
        with_compiler("9/arithmetic", |tcx| {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == "signed")
                .unwrap();
            let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
            fn accepts<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>) -> bool {
                let Ok((normal, cleanup)) = blocks(body) else {
                    return false;
                };
                instructions(tcx, body, &normal, &cleanup, &Formats::default()).is_ok()
                    && arithmetic::read(tcx, body, &normal, &counts(body).1).is_ok()
            }
            assert!(accepts(tcx, &facts.body));
            for change in [
                "diagnostic",
                "operands",
                "combine",
                "test",
                "field",
                "intervene",
                "extra use",
            ] {
                let mut body = facts.body.clone();
                let mut changed = false;
                for block in body.basic_blocks.as_mut_preserves_cfg() {
                    let T::Assert {
                        cond,
                        expected,
                        msg,
                        ..
                    } = &mut block.terminator_mut().kind
                    else {
                        continue;
                    };
                    match (change, &mut **msg) {
                        ("diagnostic", A::Overflow(B::Add, left, _)) => *left = left.to_copy(),
                        ("operands", A::Overflow(B::Div, a, b)) => std::mem::swap(a, b),
                        ("combine", A::Overflow(B::Rem, _, _)) => {
                            let S::Assign(s) = &mut block.statements.last_mut().unwrap().kind
                            else {
                                panic!()
                            };
                            let R::BinaryOp(op, _) = &mut s.1 else {
                                panic!()
                            };
                            assert_eq!(*op, B::BitAnd);
                            *op = B::BitOr;
                        }
                        ("test", A::OverflowNeg(_)) => *expected = true,
                        ("field", A::Overflow(B::Mul, _, _)) => {
                            let O::Move(p) = cond else { panic!() };
                            *cond = O::Move(mir::Place::from(p.local));
                        }
                        ("intervene", A::DivisionByZero(_)) => {
                            let mut gap = block.statements.last().unwrap().clone();
                            gap.kind = S::Nop;
                            block.statements.push(gap);
                        }
                        ("extra use", A::OverflowNeg(_)) => {
                            let extra = block.statements.last().unwrap().clone();
                            let pos = block.statements.len() - 1;
                            block.statements.insert(pos, extra);
                        }
                        _ => continue,
                    }
                    changed = true;
                    break;
                }
                assert!(changed, "missing {change}");
                assert!(!accepts(tcx, &body), "accepted {change}");
            }
        });
    }
}
