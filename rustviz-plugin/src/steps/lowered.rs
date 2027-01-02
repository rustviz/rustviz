//! A second recognizer on the MIR that borrow checking used. The
//! normal chain is ordered by successors, never by block number.
mod aggregate;
mod borrowing;
pub(super) use borrowing::access;
pub(super) mod invocation;
pub(super) mod types;

use super::formatting::instructions::Program as Formats;
use super::vectors::instructions::Program as Vectors;
use super::words::Ground;
use super::{Check, DefKind, File, Kind, LocalDefId, Paths, Reason::*, Site, Span, TyCtxt};
use rustc_hir::def_id::DefId;
use rustc_middle::mir::{
    self, Body, Operand, Place, Rvalue, StatementKind as S, TerminatorKind as T,
};
use rustc_middle::ty::{self, Ty};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Serialize)]
pub(super) struct Chain {
    #[serde(skip)]
    pub arithmetic: super::arithmetic::Program,
    #[serde(skip)]
    pub formats: Formats,
    #[serde(skip)]
    pub vectors: Vectors,
    pub normal: Paths<Vec<usize>>,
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
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<super::history::Member>,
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

#[derive(Serialize, Default, PartialEq, Eq)]
pub(super) struct Size {
    pub(super) locals: usize,
    #[serde(skip)]
    pub(super) fields: usize,
    pub(super) locations: usize,
    pub(super) rows: usize,
    pub(super) occurrences: usize,
    pub(super) path_cells: usize,
    #[serde(skip)]
    pub(super) loan_cells: usize,
    #[serde(skip)]
    pub(super) ancestry_cells: usize,
}

impl Size {
    pub fn excess(&self) -> Option<(&'static str, usize, usize)> {
        // Charge scratch and cleanup even if they have no visible
        // column. Saturation cannot wrap a large input into the lesson.
        let grid = self
            .locals
            .saturating_add(self.fields)
            .max(1)
            .saturating_mul(self.locations.max(self.rows));
        let uses = self
            .occurrences
            .saturating_mul(self.occurrences.max(self.locations));
        [
            ("grid", grid, 1_200_000),
            ("uses", uses, 1_200_000),
            ("paths", self.path_cells, 400_000_000),
            ("loans", self.loan_cells, 1_200_000),
            ("ancestry", self.ancestry_cells, 1_200_000),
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

fn size(
    facts: &rustc_borrowck::consumers::BodyWithBorrowckFacts<'_>,
    rows: usize,
    fields: usize,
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
    // A local mutable pointer has one installation. At each row
    // or instruction a carrier can visit each such base at most
    // once. Charge even private pointers for the carrier count.
    // A demand can also be copied to every field of each
    // visited base. No path visits a named installation twice.
    let mut bases = 0usize;
    let mut carriers = 0usize;
    // A final return leaves a destination of type ! in the table.
    // No instruction, even a storage marker, may mention it.
    for (l, d) in b.local_decls.iter_enumerated() {
        if let ty::Ref(_, _, m) = d.ty.kind() {
            carriers += 1;
            if m.is_mut() && l.index() > b.arg_count && d.is_user_variable() {
                bases += 1;
            }
        }
        if d.ty.is_never() && counts[l.index()] != 0 {
            return Err((Type, d.source_info.span));
        }
    }
    // Nested mutable blocks can add arbitrarily many private
    // reborrows to one operand. Count every immediate mutable
    // link from one temporary into another. A link into a named
    // pointer is already charged there. A reservation or a shared
    // borrow can only terminate the mutable part of a chain.
    let private = |l: mir::Local| l.index() > b.arg_count && !b.local_decls[l].is_user_variable();
    let middle = facts
        .borrow_set
        .location_map()
        .values()
        .filter(|loan| {
            let p = loan.borrowed_place();
            matches!(
                loan.kind(),
                mir::BorrowKind::Mut {
                    kind: mir::MutBorrowKind::Default
                }
            ) && matches!(p.projection.as_ref(), [mir::ProjectionElem::Deref])
                && private(p.local)
                && private(loan.assigned_place().local)
        })
        .count();
    Ok((
        Size {
            locals: b.local_decls.len() - 1,
            fields,
            locations,
            rows,
            occurrences: counts.iter().copied().max().unwrap_or(0),
            path_cells,
            ancestry_cells: bases
                .saturating_add(middle)
                .saturating_add(fields)
                .saturating_mul(carriers)
                .saturating_mul(locations.max(rows)),
            loan_cells: facts
                .borrow_set
                .location_map()
                .len()
                .saturating_mul(facts.region_inference_context.constraint_sccs().num_sccs()),
        },
        counts,
    ))
}

// Identify primitive types in the actual MIR by equality with rustc's
// interned types. This also limits constants to the same closed set.
pub(super) fn scalar<'tcx>(tcx: TyCtxt<'tcx>, t: Ty<'tcx>) -> Option<Kind> {
    let types = &tcx.types;
    [
        (types.unit, Kind::Value(Ground::Unit)),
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

pub(super) fn classify<'tcx>(tcx: TyCtxt<'tcx>, file: &File, t: Ty<'tcx>, at: Span) -> Check<Kind> {
    if let Some(kind) = scalar(tcx, t) {
        return Ok(kind);
    }
    if matches!(t.kind(),ty::Adt(d,args) if args.is_empty() && Some(d.did())==tcx.lang_items().string())
    {
        return Ok(Kind::Value(Ground::String));
    }
    if matches!(t.kind(), ty::Tuple(_) | ty::Adt(..)) {
        // No early-bound parameters or predicates. Compare the
        // post-analysis answers to the source reader's builder answers.
        return types::whole(tcx, file, t, at);
    }
    if let ty::Ref(_, inner, mutability) = *t.kind() {
        if !mutability.is_mut() && inner.is_str() {
            return Ok(Kind::Shared(Ground::Str));
        }
        if !inner.is_ref() {
            if let Kind::Value(ground) = classify(tcx, file, inner, at)? {
                return Ok(if mutability.is_mut() {
                    Kind::Mutable(ground)
                } else {
                    Kind::Shared(ground)
                });
            }
        }
    }
    Err((Type, at))
}

fn signature(tcx: TyCtxt<'_>, file: &File, id: DefId, at: Span, body: bool) -> Check<()> {
    if !id.is_local() {
        return Err((FunctionItem, at));
    }
    if tcx.generics_of(id).count() != 0 {
        return Err((Generic, at));
    }
    if body && tcx.def_kind(id) == DefKind::AssocFn {
        let imp = tcx.inherent_impl_of_assoc(id).ok_or((FunctionItem, at))?;
        let self_ty = tcx.type_of(imp).instantiate_identity().skip_norm_wip();
        let ty::Adt(d, args) = *self_ty.kind() else {
            return Err((FunctionItem, at));
        };
        if !d.is_struct()
            || !d.did().is_local()
            || !args.is_empty()
            || !tcx.associated_item(id).is_method()
        {
            return Err((FunctionItem, at));
        }
        let bound = tcx.fn_sig(id).instantiate_identity().skip_norm_wip();
        let Some(&first) = bound.skip_binder().inputs().first() else {
            return Err((Header, at));
        };
        if first != self_ty && !matches!(*first.kind(), ty::Ref(_, base, _) if base == self_ty) {
            return Err((Header, at));
        }
    } else if tcx.def_kind(id) != DefKind::Fn {
        return Err((FunctionItem, at));
    }
    if tcx.is_const_fn(id) {
        return Err((Header, at));
    }
    interface(
        tcx,
        file,
        tcx.fn_sig(id).instantiate_identity().skip_norm_wip(),
        at,
    )
}

// Free functions and methods have the same restriction on what the
// caller must keep alive. A reference can occur only at an input's
// root, bound independently of every other position.
fn interface<'tcx>(
    tcx: TyCtxt<'tcx>,
    file: &File,
    bound: ty::PolyFnSig<'tcx>,
    at: Span,
) -> Check<()> {
    let sig = bound.skip_binder();
    if !sig.is_fn_trait_compatible() {
        return Err((Header, at));
    }
    let mut lifetimes = BTreeSet::new();
    for &t in sig.inputs() {
        if matches!(
            classify(tcx, file, t, at)?,
            Kind::Shared(_) | Kind::Mutable(_)
        ) {
            let ty::Ref(r, _, _) = *t.kind() else {
                return Err((Type, at));
            };
            let ty::ReBound(ty::BoundVarIndexKind::Bound(ty::INNERMOST), arg) = r.kind() else {
                return Err((Generic, at));
            };
            if !lifetimes.insert(arg.var) {
                return Err((Call, at));
            }
        }
    }
    if lifetimes.len() != bound.bound_vars().len() {
        return Err((Generic, at));
    }
    if matches!(
        classify(tcx, file, sig.output(), at)?,
        Kind::Shared(_) | Kind::Mutable(_)
    ) {
        return Err((Type, at));
    }
    Ok(())
}

fn place(p: Place<'_>, at: Span) -> Check<()> {
    if p.projection.is_empty() {
        Ok(())
    } else {
        Err((Projection, at))
    }
}

/// Require a nonempty chain of ordinary fields, optionally after a
/// single built-in dereference. Generated fields are private to the
/// readers for tuples in arithmetic and formatting.
pub(super) fn member<'tcx>(
    tcx: TyCtxt<'tcx>,
    b: &Body<'tcx>,
    p: Place<'tcx>,
) -> Option<(Vec<usize>, Option<DefId>, Ty<'tcx>)> {
    let d = b.local_decls.get(p.local)?;
    if !d.is_user_variable() && !(1..=b.arg_count).contains(&p.local.index()) {
        return None;
    }
    use mir::ProjectionElem::{Deref, Field};
    let (mut t, fields) = match p.projection.as_ref() {
        [Deref, fields @ ..] => {
            let ty::Ref(_, inner, _) = *d.ty.kind() else {
                return None;
            };
            (inner, fields)
        }
        fields => (d.ty, fields),
    };
    if fields.is_empty() {
        return None;
    }
    let mut path = vec![];
    let mut leaf = None;
    for projection in fields {
        let Field(i, projected) = projection else {
            return None;
        };
        (t, leaf) = match *t.kind() {
            ty::Adt(def, args)
                if def.is_struct()
                    && def.did().is_local()
                    && (!def.repr().packed() || (!d.ty.is_ref() && fields.len() == 1)) =>
            {
                let field = def.non_enum_variant().fields.get(*i)?;
                (field.ty(tcx, args), Some(field.did))
            }
            ty::Tuple(parts) => (*parts.get(i.index())?, None),
            _ => return None,
        };
        if t != *projected || t.is_ref() {
            return None;
        }
        path.push(i.index());
    }
    Some((path, leaf, t))
}

pub(super) fn selection<'tcx>(
    tcx: TyCtxt<'tcx>,
    b: &Body<'tcx>,
    file: &File,
    p: Place<'tcx>,
    tokens: (Site, Site),
    family: &[super::history::Member],
    at: Span,
) -> Option<super::history::Selection> {
    use super::history::Family;
    let (path, definition, t) = member(tcx, b, p)?;
    let index = if family.is_empty() && path.len() == 1 {
        path[0]
    } else {
        family.index_of(&path)?
    };
    let (root, token) = tokens;
    let mut prefix = file.links(root, token)?;
    if prefix.len() != path.len() || prefix.pop() != Some(token) {
        return None;
    }
    let spelling = prefix
        .iter()
        .chain([&token])
        .map(|&s| file.original_text(s))
        .collect::<Option<Vec<_>>>()?
        .join(".");
    Some(super::history::Selection {
        path,
        prefix,
        definition: definition.map(|id| id.index.as_u32()),
        index,
        token,
        spelling,
        ty: classify(tcx, file, t, at).ok()?,
    })
}

// Exactly the place used by one value access. Reborrows through
// anonymous pointers have a separate discipline in borrowing.
pub(super) fn place_type<'tcx>(
    tcx: TyCtxt<'tcx>,
    b: &Body<'tcx>,
    p: Place<'tcx>,
    write: bool,
) -> Option<Ty<'tcx>> {
    let d = &b.local_decls[p.local];
    if let Some((_, _, ty)) = member(tcx, b, p) {
        let mutable = match *d.ty.kind() {
            ty::Ref(_, _, m) => m.is_mut(),
            _ => d.mutability.is_mut(),
        };
        return (!write || mutable).then_some(ty);
    }
    if p.projection.is_empty() {
        return Some(d.ty);
    }
    let ty::Ref(_, inner, m) = *d.ty.kind() else {
        return None;
    };
    (matches!(p.projection.as_ref(), [mir::PlaceElem::Deref])
        && (d.is_user_variable() || (1..=b.arg_count).contains(&p.local.index()))
        && (!write || m.is_mut())
        && !inner.is_ref()
        && !inner.is_str())
    .then_some(inner)
}

fn operand<'tcx>(
    tcx: TyCtxt<'tcx>,
    file: &File,
    b: &Body<'tcx>,
    o: &Operand<'tcx>,
    at: Span,
) -> Check<()> {
    match o {
        Operand::Copy(p) | Operand::Move(p) if member(tcx, b, *p).is_some() => {
            let (_, _, t) = member(tcx, b, *p).ok_or((Projection, at))?;
            if classify(tcx, file, t, at)?.moves() != matches!(o, Operand::Move(_))
                || (matches!(o, Operand::Move(_)) && p.is_indirect())
            {
                return Err((UnsupportedOperand, at));
            }
            Ok(())
        }
        Operand::Copy(p) if !p.projection.is_empty() => {
            let t = place_type(tcx, b, *p, false).ok_or((Projection, at))?;
            if classify(tcx, file, t, at)?.moves() {
                return Err((UnsupportedOperand, at));
            }
            Ok(())
        }
        Operand::Copy(p) | Operand::Move(p) => place(*p, at),
        Operand::Constant(c) if scalar(tcx, c.const_.ty()).is_some() => Ok(()),
        Operand::Constant(c)
            if matches!(c.const_, mir::Const::Val(mir::ConstValue::Slice { .. }, t)
            if matches!(t.kind(),ty::Ref(_,s,mir::Mutability::Not) if s.is_str())) =>
        {
            Ok(())
        }
        _ => Err((UnsupportedOperand, at)),
    }
}

fn statement<'tcx>(
    tcx: TyCtxt<'tcx>,
    file: &File,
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
            let result = place_type(tcx, b, pair.0, true).ok_or((Projection, at))?;
            match &pair.1 {
                // The separate arithmetic pass must consume every
                // operation and every projected result on this path.
                Rvalue::BinaryOp(..) | Rvalue::UnaryOp(..) if !cleanup => Ok(()),
                Rvalue::Use(Operand::Move(p))
                    if !cleanup && !p.projection.is_empty() && member(tcx, b, *p).is_none() =>
                {
                    Ok(())
                }
                Rvalue::Use(o) => {
                    operand(tcx, file, b, o, at)?;
                    if o.ty(&b.local_decls, tcx) != result && !result.is_ref() {
                        return Err((Type, at));
                    }
                    Ok(())
                }
                Rvalue::Ref(..) if !cleanup => place(pair.0, at), // checked with the installation below
                Rvalue::Aggregate(k, fields) => {
                    aggregate::check(tcx, b, result, k, &fields.raw, at)
                }
                _ => Err((UnsupportedValue, at)),
            }
        }
        _ => Err((UnsupportedStatement, at)),
    }
}

/// The two String constructors. The nonempty argument list must
/// contain a literal, without forwarding through a reference local.
fn string<'tcx>(
    tcx: TyCtxt<'tcx>,
    id: rustc_hir::def_id::DefId,
    generics: ty::GenericArgsRef<'tcx>,
    args: &[rustc_span::Spanned<Operand<'tcx>>],
    dest: Ty<'tcx>,
) -> bool {
    if id.is_local()
        || tcx.def_kind(id) != DefKind::AssocFn
        || !matches!(dest.kind(),ty::Adt(a,params) if params.is_empty() && Some(a.did())==tcx.lang_items().string())
    {
        return false;
    }
    if generics.is_empty() && args.is_empty() {
        if tcx.get_diagnostic_item(rustc_span::Symbol::intern("string_new")) != Some(id) {
            return false;
        }
        let sig = tcx
            .fn_sig(id)
            .instantiate_identity()
            .skip_norm_wip()
            .skip_binder();
        return sig.inputs().is_empty() && sig.output() == dest;
    }
    let [input] = args else {
        return false;
    };
    if generics.len() != 2
        || tcx.get_diagnostic_item(rustc_span::Symbol::intern("from_fn")) != Some(id)
        || generics[0].as_type() != Some(dest)
    {
        return false;
    }
    let Operand::Constant(c) = &input.node else {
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
pub(super) fn container<'tcx>(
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

/// A normal drop, assertion or call can have an unwind edge without introducing
/// a second ordinary path. Every such edge must lead into cleanup.
/// There is no forgotten suffix after return and no unwritten loop.
fn blocks<'tcx>(tcx: TyCtxt<'tcx>, b: &Body<'tcx>) -> Check<(Vec<usize>, BTreeSet<usize>)> {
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
                    place_type(tcx, b, *p, true).ok_or((Projection, at))?;
                    if !p.projection.is_empty() && !*replace {
                        return Err((Projection, at));
                    }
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
                    call_source: mir::CallSource::Normal,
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
    file: &File,
    b: &Body<'tcx>,
    normal: &[usize],
    cleanup: &BTreeSet<usize>,
    forms: &Formats,
    vectors: &Vectors,
) -> Check<()> {
    let mut installed: BTreeSet<_> = b.args_iter().collect();
    let mut receivers = BTreeMap::new();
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
            if forms.steps.contains_key(&loc)
                || forms.support.contains(&loc)
                || vectors.storage.contains(&loc)
            {
                continue;
            }
            statement(tcx, file, b, s, cleanup)?;
            if let S::Assign(pair) = &s.kind {
                let dst = pair.0.local;
                if pair.0.projection.is_empty()
                    && b.local_decls[dst].ty.is_ref()
                    && !installed.insert(dst)
                {
                    return Err((SecondReference, s.source_info.span));
                }
                if let Rvalue::Ref(_, kind, p) = pair.1 {
                    borrowing::check(tcx, b, dst, kind, p, s.source_info.span, &mut receivers)?;
                }
            }
        }
        let last = b.terminator_loc(bb);
        if forms.steps.contains_key(&last)
            || forms.support.contains(&last)
            || vectors.calls.contains_key(&last)
        {
            continue;
        }
        if at.from_expansion() {
            return Err((Expansion, at));
        }

        if let T::Call {
            func,
            args,
            destination,
            ..
        } = &term.kind
        {
            let Operand::Constant(f) = func else {
                return Err((Call, at));
            };
            let ty::FnDef(id, params) = *f.const_.ty().kind() else {
                return Err((Call, at));
            };
            let result = place_type(tcx, b, *destination, true).ok_or((Projection, at))?;
            if (params.is_empty() && signature(tcx, file, id, at, false).is_ok())
                || container(tcx, b, id, params, args, result)
                || borrowing::method(tcx, file, b, id, params, args, result, &mut receivers)
            {
                for arg in args.iter() {
                    operand(tcx, file, b, &arg.node, arg.span)?;
                }
            } else if !string(tcx, id, params, args, result) {
                return Err((Call, at));
            }
        }
    }
    Ok(())
}

pub(super) fn read(tcx: TyCtxt<'_>, file: &File, id: LocalDefId) -> Check<Chain> {
    signature(tcx, file, id.to_def_id(), tcx.def_span(id), true)?;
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

    let (normal, cleanup) = blocks(tcx, b)?;
    let vectors = Vectors::read(tcx, file, b, &normal, &mut bangs)?;
    let formats = Formats::read(tcx, file, b, &normal, &mut bangs)?;
    if !bangs.is_empty() {
        return Err((Expansion, b.span));
    }
    instructions(tcx, file, b, &normal, &cleanup, &formats, &vectors)?;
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
            token: file.binding_token(at, info.name)?,
            local: p.local.index(),
            ty: classify(tcx, file, d.ty, at)?,
            members: types::members(tcx, id, d.ty, info.name, at)?,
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
        if at.from_expansion() && !formats.results.contains(&l) && !vectors.scratch.contains(&l) {
            return Err((Expansion, at));
        }
        let named = d.is_user_variable() || (1..=b.arg_count).contains(&l.index());
        if slots.contains(&l) != named {
            return Err((Pattern, at));
        }
        let receiver = l.index() == 1 && tcx.def_kind(id) == DefKind::AssocFn;
        match d.local_info() {
            mir::LocalInfo::User(mir::BindingForm::ImplicitSelf(kind)) if receiver => {
                use rustc_hir::ImplicitSelfKind::*;
                let expected = match *d.ty.kind() {
                    ty::Ref(_, _, m) if m.is_mut() => RefMut,
                    ty::Ref(..) => RefImm,
                    _ if d.mutability.is_mut() => Mut,
                    _ => Imm,
                };
                if *kind != expected || d.mutability.is_mut() != (expected == Mut) {
                    return Err((Pattern, at));
                }
            }
            _ if receiver => return Err((Pattern, at)),
            mir::LocalInfo::User(form) if named => {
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
            _ => (),
        }
        // An (integer, bool) temporary is also a perfectly good public
        // value. Only the complete checked arithmetic sequence may
        // use a projection of an overflow pair.
        if named || !d.ty.is_never() {
            let kind = classify(tcx, file, d.ty, at)?;
            // A classification cannot excuse itself from these checks.
            // Ask for every public declaration, including scalar, tuple,
            // reference, return and scratch types.
            let env = ty::TypingEnv::post_analysis(tcx, id);
            // MIR regions are local indices and must not enter incremental query keys.
            let erased = tcx.erase_and_anonymize_regions(d.ty);
            let aggregate = d.ty.is_adt() || matches!(d.ty.kind(),ty::Tuple(ts) if !ts.is_empty());
            if erased.needs_drop(tcx, env) != kind.needs_drop()
                || tcx.type_is_copy_modulo_regions(env, erased) == kind.moves()
                || d.ty.is_ref() != kind.is_reference()
                || matches!(d.ty.kind(),ty::Ref(_,_,m) if m.is_mut()) != kind.is_mutable_reference()
                || aggregate != matches!(kind, Kind::Value(Ground::String | Ground::Whole(_)))
            {
                return Err((Type, at));
            }
        }
    }
    let fields = roots
        .iter()
        .fold(0usize, |n, r| n.saturating_add(r.members.len()));
    let (size, counts) = size(facts, snippet.lines().count(), fields)?;
    let arithmetic = super::arithmetic::read(tcx, b, &normal, &counts)?;
    Ok(Chain {
        formats,
        vectors,
        arithmetic,
        normal: Paths::straight(normal),
        cleanup,
        roots,
        parameters: b.arg_count,
        result: classify(tcx, file, b.local_decls[mir::RETURN_PLACE].ty, b.span)?,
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
            fields: 0,
            locations: 3000,
            rows: 800,
            occurrences: 400,
            path_cells: 400_000_000,
            loan_cells: 1_200_000,
            ancestry_cells: 1_200_000,
        };
        assert_eq!(exact.excess(), None);
        for (s, excess) in [
            (Size { fields: 1, ..exact }, ("grid", 1_203_000, 1_200_000)),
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
                    loan_cells: 1_200_001,
                    ..exact
                },
                ("loans", 1_200_001, 1_200_000),
            ),
            (
                Size {
                    ancestry_cells: 1_200_001,
                    ..exact
                },
                ("ancestry", 1_200_001, 1_200_000),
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
        with_compiler("9/arithmetic", |tcx, file| {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == "signed")
                .unwrap();
            let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
            fn accepts<'tcx>(tcx: TyCtxt<'tcx>, file: &File, body: &Body<'tcx>) -> bool {
                let Ok((normal, cleanup)) = blocks(tcx, body) else {
                    return false;
                };
                instructions(
                    tcx,
                    file,
                    body,
                    &normal,
                    &cleanup,
                    &Formats::default(),
                    &Vectors::default(),
                )
                .is_ok()
                    && arithmetic::read(tcx, body, &normal, &counts(body).1).is_ok()
            }
            assert!(accepts(tcx, &file, &facts.body));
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
                assert!(!accepts(tcx, &file, &body), "accepted {change}");
            }
        });
    }
}
