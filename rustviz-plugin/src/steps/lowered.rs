//! A second recognizer on the MIR that borrow checking used. The
//! ordinary walks are ordered by successors, never by block number.
mod aggregate;
pub(super) mod indexing;
mod interface;
pub(super) use borrowing::access;
mod borrowing;
mod flow;
use super::{Interfaces, Lifetime, Signature};
use flow::blocks;
use interface::signature;
mod subjects;
mod transfers;
pub(super) use subjects::Subjects;
pub(super) use transfers::{Definition, Source};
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

/// The checked topological sequence contains every ordinary walk
/// as a subsequence. Every part of a macro expansion, even a private
/// storage marker, must be reached exactly with its defining call.
/// The public destination can also receive a value on another leg.
pub(super) fn same_visits(
    b: &Body<'_>,
    paths: &Paths<Vec<usize>>,
    parts: impl Iterator<Item = (mir::Location, mir::Location)>,
) -> Check<()> {
    let mut parts = parts.peekable();
    if parts.peek().is_none() {
        return Ok(());
    }
    let mut ways = vec![0u64; b.basic_blocks.len()];
    for (i, path) in paths.iter().enumerate() {
        for &n in &path.value {
            ways[n] |= 1 << i;
        }
    }
    let mut paid = BTreeSet::new();
    for (at, call) in parts {
        let mask = ways[at.block.index()];
        if !paid.insert(at) || mask == 0 || mask != ways[call.block.index()] {
            return Err((Call, b.source_info(at).span));
        }
    }
    Ok(())
}

#[derive(Serialize)]
pub(super) struct Program {
    pub interfaces: Interfaces,
    #[serde(skip)]
    pub arithmetic: super::arithmetic::Program,
    #[serde(skip)]
    pub formats: Formats,
    #[serde(skip)]
    pub vectors: Vectors,
    pub normal: Paths<Vec<usize>>,
    #[serde(skip)]
    pub definitions: Paths<Vec<Definition>>,
    #[serde(skip)]
    pub switches: BTreeMap<mir::BasicBlock, flow::Switch>,
    #[serde(skip)]
    pub controls: BTreeSet<mir::Location>,
    pub cleanup: BTreeSet<usize>,
    #[serde(serialize_with = "root_map")]
    pub roots: Vec<Root>,
    #[serde(skip)]
    pub subjects: Subjects,
    pub parameters: usize,
    pub result: Kind,
    pub size: Size,
}

impl Program {
    // Source of a generated action or call. The two instruction
    // readers own disjoint locations, checked by same_visits.
    // Storage markers never serve as actions.
    pub(super) fn invocation(&self, loc: mir::Location) -> Option<Site> {
        if let Some(&(id, _)) = self.formats.steps.get(&loc) {
            Some(self.formats.calls[id].site)
        } else {
            self.vectors.calls.get(&loc).map(|v| v.site)
        }
    }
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
    #[serde(skip)]
    pub(super) ways: usize,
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
    pub(super) ancestry_width: usize,
    #[serde(skip_serializing_if = "is_zero")]
    pub(super) witnesses: usize,
}

fn is_zero(count: &usize) -> bool {
    *count == 0
}

impl Size {
    pub fn excess(&self, inline: usize) -> Option<(&'static str, usize, usize)> {
        // Charge scratch and cleanup even if they have no visible
        // column. Saturation cannot wrap a large input into the lesson.
        let height = self.locations.max(self.rows.saturating_add(inline));
        let ways = self.ways.max(1);
        let grid = self
            .locals
            .saturating_add(self.fields)
            .max(1)
            .saturating_mul(height)
            .saturating_mul(ways);
        let uses = self
            .occurrences
            .saturating_mul(self.occurrences.max(self.locations))
            .saturating_mul(ways);
        [
            ("grid", grid, 1_200_000),
            ("uses", uses, 1_200_000),
            ("paths", self.path_cells.saturating_mul(ways), 400_000_000),
            ("loans", self.loan_cells.saturating_mul(ways), 1_200_000),
            ("witnesses", self.witnesses.saturating_mul(ways), 1_200_000),
            (
                "ancestry",
                self.ancestry_width
                    .saturating_mul(height)
                    .saturating_mul(ways),
                1_200_000,
            ),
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

// One application can collect the requirements of several inputs.
// Count every call with that shape, even when some of its actual
// reference arguments are literals.
fn joins_inputs<'tcx>(tcx: TyCtxt<'tcx>, b: &Body<'tcx>) -> bool {
    b.basic_blocks.iter().any(|bb| {
        matches!(&bb.terminator().kind,
            T::Call { destination, args, .. }
                if b.local_decls[destination.local].ty.is_ref()
                    && args.iter().filter(|a| a.node.ty(&b.local_decls,tcx).is_ref()).nth(1).is_some())
    })
}

fn size<'tcx>(
    tcx: TyCtxt<'tcx>,
    facts: &rustc_borrowck::consumers::BodyWithBorrowckFacts<'tcx>,
    rows: usize,
    fields: usize,
    subjects: &Subjects,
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
    // A single supplier gives at most one chain. Across a choice
    // each additional definition can add another incoming path
    // even when the entire graph consists of shared references.
    // Count these branches before following any chain.
    let mut received = b.args_iter().collect::<BTreeSet<_>>();
    let mut additional = 0usize;
    let mut define = |place: Place<'tcx>| {
        if let Some(target) = place.as_local() {
            if b.local_decls[target].ty.is_ref() && !received.insert(target) {
                additional = additional.saturating_add(1);
            }
        }
    };
    for block in b.basic_blocks.iter() {
        for stmt in &block.statements {
            if let S::Assign(a) = &stmt.kind {
                define(a.0);
            }
        }
        if let T::Call { destination, .. } = block.terminator().kind {
            define(destination);
        }
    }
    // Include the mutable part of all chains, as in 19.
    let mut bases = 0usize;
    let mut carriers = 0usize;
    // A final return leaves a destination of type ! in the table.
    // No instruction, even a storage marker, may mention it.
    for (l, d) in b.local_decls.iter_enumerated() {
        if let ty::Ref(_, _, m) = d.ty.kind() {
            carriers += 1;
            if m.is_mut()
                && l.index() > b.arg_count
                && (d.is_user_variable() || subjects.contains_key(&l))
            {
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
            ways: 1,
            locals: b.local_decls.len() - 1,
            fields,
            locations,
            rows,
            occurrences: counts.iter().copied().max().unwrap_or(0),
            path_cells,
            // Every local loan in a witness has a compiler index.
            // Include private issues. A shared reborrow can reuse
            // an existing loan without adding an index.
            witnesses: if joins_inputs(tcx, b) {
                carriers
                    .saturating_mul(facts.borrow_set.location_map().len())
                    .saturating_mul(locations.max(rows))
            } else {
                0
            },
            ancestry_width: bases
                .saturating_add(middle)
                .saturating_add(additional)
                .saturating_add(fields)
                .saturating_mul(carriers),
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
        // The ground value has no free parameters. Compare the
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

// An external or trait method must bind each reference input
// independently. Only the checked library conversions may return
// a reference outside the local interface discipline.
fn independent<'tcx>(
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

/// Require a nonempty chain of fields, optionally after a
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
    component(tcx, b, p)
}

// A private subject can also supply an arm. The caller has to
// establish the root independently before checking its projection.
pub(super) fn component<'tcx>(
    tcx: TyCtxt<'tcx>,
    b: &Body<'tcx>,
    p: Place<'tcx>,
) -> Option<(Vec<usize>, Option<DefId>, Ty<'tcx>)> {
    let d = &b.local_decls[p.local];
    use mir::ProjectionElem::{Deref, Downcast, Field};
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
    let mut case = None;
    for projection in fields {
        if let Downcast(name, i) = *projection {
            let ty::Adt(def, _) = *t.kind() else {
                return None;
            };
            let v = def.variants().get(i)?;
            if !path.is_empty() || !def.is_enum() || name.is_some_and(|n| n != v.name) {
                return None;
            }
            case = Some(i);
            leaf = Some(v.def_id);
            path.push(i.index());
            continue;
        }
        let Field(i, projected) = projection else {
            return None;
        };
        (t, leaf) = match *t.kind() {
            ty::Adt(def, args) if def.is_enum() => {
                let field = def.variant(case.take()?).fields.get(*i)?;
                (field.ty(tcx, args), Some(field.did))
            }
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

// A switch may inspect a single dereference of a private
// subject. Every such place must be paired with its operator,
// mention and storage in subjects::verify.
fn inspection<'tcx>(tcx: TyCtxt<'tcx>, b: &Body<'tcx>, p: Place<'tcx>) -> Option<Ty<'tcx>> {
    if matches!(p.projection.as_ref(), [mir::PlaceElem::Deref]) {
        let ty::Ref(_, t, _) = *b.local_decls[p.local].ty.kind() else {
            return None;
        };
        return (!t.is_ref() && !t.is_str()).then_some(t);
    }
    place_type(tcx, b, p, false)
}

// Only a registered subject may stand for its own private root.
pub(super) fn subject_field<'tcx>(
    tcx: TyCtxt<'tcx>,
    b: &Body<'tcx>,
    p: Place<'tcx>,
    subjects: &Subjects,
) -> Option<Ty<'tcx>> {
    subjects.get(&p.local)?;
    let d = &b.local_decls[p.local];
    if p.projection.is_empty() {
        return Some(d.ty);
    }
    if p.is_indirect() != d.ty.is_ref() {
        return None;
    }
    if p.is_indirect() && p.projection.len() == 1 {
        inspection(tcx, b, p)
    } else {
        component(tcx, b, p).map(|(_, _, ty)| ty)
    }
}
// A move from a private tuple needs the overflow recipe,
// except when a pattern is extracting a field of its subject.
// Both the instruction classifier and the arithmetic reader
// must agree on which moves require that extra evidence.
pub(super) fn arithmetic_move<'tcx>(
    tcx: TyCtxt<'tcx>,
    b: &Body<'tcx>,
    p: Place<'tcx>,
    subjects: &Subjects,
) -> bool {
    !p.projection.is_empty()
        && member(tcx, b, p).is_none()
        && subject_field(tcx, b, p, subjects).is_none()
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
    subjects: &Subjects,
) -> Check<()> {
    let at = s.source_info.span;
    if at.from_expansion() {
        let local = match &s.kind {
            // rustc ends a saved bound just after building the range.
            S::StorageDead(l)
                if !cleanup
                    && indexing::generated(at)
                    && l.index() > b.arg_count
                    && !b.local_decls[*l].is_user_variable()
                    && b.local_decls[*l].ty == tcx.types.usize =>
            {
                return Ok(())
            }
            S::StorageLive(l) | S::StorageDead(l) => Some(*l),
            S::Assign(a) if matches!(a.1, Rvalue::Aggregate(..)) => a.0.as_local(),
            _ => None,
        };
        if cleanup
            || !indexing::generated(at)
            || !local.is_some_and(|l| indexing::bounds(tcx, b.local_decls[l].ty).is_some())
        {
            return Err((Expansion, at));
        }
    }
    match &s.kind {
        S::StorageLive(_) | S::StorageDead(_) | S::Nop => Ok(()),
        S::AscribeUserType(pair, _) => place(pair.0, at),
        // The switch reader has already consumed its own mentions.
        // A remaining one must name a root. Replay must pair it with
        // a single unguarded wildcard at this very subject.
        S::PlaceMention(p)
            if !cleanup
                && p.as_local().is_some_and(|l| {
                    b.local_decls[l].is_user_variable() || (1..=b.arg_count).contains(&l.index())
                }) =>
        {
            Ok(())
        }
        S::FakeRead(pair) if matches!(pair.0, mir::FakeReadCause::ForLet(None)) => {
            place(pair.1, at)
        }
        S::Assign(pair) => {
            let result = place_type(tcx, b, pair.0, true).ok_or((Projection, at))?;
            match &pair.1 {
                // The separate arithmetic pass must consume every
                // operation and every field projection on this path.
                Rvalue::BinaryOp(..) | Rvalue::UnaryOp(..) if !cleanup => Ok(()),
                Rvalue::Use(operand @ (Operand::Move(p) | Operand::Copy(p)))
                    if !cleanup && subjects.contains_key(&p.local) =>
                {
                    let moved = matches!(operand, Operand::Move(_));
                    if pair
                        .0
                        .as_local()
                        .is_some_and(|l| b.local_decls[l].is_user_variable())
                        // A copy of the whole reference gives its receiver
                        // its own region. The reference reader checks the
                        // actual transmission and the two regions.
                        && subject_field(tcx,b,*p,subjects).is_some_and(|src|match (src.kind(),result.kind()){
                            (ty::Ref(_,a,m),ty::Ref(_,b,n))=>a==b && m==n,
                            _=>src==result,
                        })
                        && classify(tcx, file, result, at)?.moves() == moved
                        && !(p.is_indirect() && moved)
                    {
                        Ok(())
                    } else {
                        Err((Projection, at))
                    }
                }
                Rvalue::Use(Operand::Move(p))
                    if !cleanup && arithmetic_move(tcx, b, *p, subjects) =>
                {
                    Ok(())
                }
                Rvalue::Use(Operand::Copy(p))
                    if !cleanup
                        && matches!(p.projection.as_ref(), [mir::PlaceElem::Deref])
                        && p.local.index() > b.arg_count
                        && !b.local_decls[p.local].is_user_variable()
                        && matches!(*b.local_decls[p.local].ty.kind(),
                            ty::Ref(_, t, mir::Mutability::Not) if t == result)
                        && scalar(tcx, result).is_some()
                        && !result.is_unit()
                        && pair.0.projection.is_empty()
                        && b.local_decls[pair.0.local].is_user_variable() =>
                {
                    // Replay must identify this pointer as the result
                    // of the immediately preceding Index call.
                    Ok(())
                }
                Rvalue::Use(Operand::Constant(c)) if c.const_.ty().is_adt() => {
                    let ty = c.const_.ty();
                    let owner = b.source.def_id();
                    if tcx.def_kind(owner) == DefKind::AssocFn
                        && tcx.inherent_impl_of_assoc(owner).is_some_and(|d| {
                            tcx.type_of(d).instantiate_identity().skip_norm_wip() == ty
                        })
                        && pair.0.projection.is_empty()
                        && ty == result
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

// Rust uses a call terminator for an overloaded dereference. Admit
// only the Deref language trait instantiated on the standard String.
// The result of the method is a reference to Self::Target. Check the
// actual destination after normalization as well as the receiver.
fn string_deref<'tcx>(
    tcx: TyCtxt<'tcx>,
    id: DefId,
    params: ty::GenericArgsRef<'tcx>,
    file: &File,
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
        && classify(tcx, file, owner, at) == Ok(Kind::STRING)
        && matches!(input.kind(),ty::Ref(_,inner,mir::Mutability::Not) if *inner==owner)
        && classify(tcx, file, dest, at) == Ok(Kind::STR)
}

/// Read each instruction once, including shared suffixes and cleanup.
fn instructions<'tcx>(
    tcx: TyCtxt<'tcx>,
    file: &File,
    b: &Body<'tcx>,
    normal: &[usize],
    cleanup: &BTreeSet<usize>,
    forms: &Formats,
    vectors: &Vectors,
    controls: &BTreeSet<mir::Location>,
    subjects: &Subjects,
) -> Check<Interfaces> {
    let mut interfaces = Interfaces::new();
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
            let support = forms.steps.contains_key(&loc)
                || forms.support.contains(&loc)
                || vectors.storage.contains_key(&loc);
            if controls.contains(&loc) && support {
                return Err((Branch, s.source_info.span));
            }
            if controls.contains(&loc) || support {
                continue;
            }
            statement(tcx, file, b, s, cleanup, subjects)?;
            if let S::Assign(pair) = &s.kind {
                let dst = pair.0.local;
                if let Rvalue::Ref(_, kind, p) = pair.1 {
                    borrowing::check(tcx, b, dst, kind, p, loc, &mut receivers, subjects)?;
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
            let result = place_type(tcx, b, *destination, true).ok_or((Projection, at))?;
            let local = id.is_local()
                && (tcx.def_kind(id) == DefKind::Fn || tcx.inherent_impl_of_assoc(id).is_some());
            if matches!(call_source, mir::CallSource::OverloadedOperator) {
                if let [receiver, key] = &args[..] {
                    indexing::check(tcx, b, id, params, &receiver.node, &key.node, result, at)?;
                    operand(tcx, file, b, &key.node, key.span)?;
                    continue;
                }
                let [arg] = &args[..] else {
                    return Err((Call, at));
                };
                if !matches!(arg.node,Operand::Move(p) if p.projection.is_empty())
                    || !string_deref(
                        tcx,
                        id,
                        params,
                        file,
                        arg.node.ty(&b.local_decls, tcx),
                        result,
                        at,
                    )
                {
                    return Err((Call, at));
                }
            } else if local
                || container(tcx, b, id, params, args, result)
                || borrowing::str_call(tcx, b, id, params, args, result)
                || borrowing::method(tcx, file, b, id, params, args, result, &mut receivers)
            {
                if local {
                    if params.iter().any(|arg| arg.as_region().is_none()) {
                        return Err((Call, at));
                    }
                    // The caller would need the loan of a mutable
                    // argument to continue through a shared result.
                    if matches!(result.kind(), ty::Ref(_, _, mir::Mutability::Not))
                        && args.iter().any(|a| {
                            matches!(
                                a.node.ty(&b.local_decls, tcx).kind(),
                                ty::Ref(_, _, mir::Mutability::Mut)
                            )
                        })
                    {
                        return Err((Call, at));
                    }
                    let declared = signature(tcx, file, id, at).map_err(|_| (Call, at))?;
                    interfaces.insert(id.index.as_u32(), declared);
                }
                for arg in args.iter() {
                    operand(tcx, file, b, &arg.node, arg.span)?;
                }
            } else if !string(tcx, id, params, args, result) {
                return Err((Call, at));
            }
        }
    }
    Ok(interfaces)
}

pub(super) fn read(tcx: TyCtxt<'_>, file: &File, id: LocalDefId) -> Check<Program> {
    let own = signature(tcx, file, id.to_def_id(), tcx.def_span(id))?;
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
    let prefixes = flow::conditions::prefixes(b.span, &snippet, &mut bangs)?;
    if !bangs.is_empty() {
        return Err((Expansion, b.span));
    }
    // Open an enum only when some actual operand selects a field of
    // a variant. Include unselected arms when deciding its inventory.
    let mut opened = BTreeSet::new();
    for block in b.basic_blocks.iter() {
        for statement in &block.statements {
            if let S::Assign(pair) = &statement.kind {
                let place = match &pair.1 {
                    Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) | Rvalue::Ref(_, _, p) => p,
                    _ => continue,
                };
                if place
                    .projection
                    .iter()
                    .any(|e| matches!(e, mir::PlaceElem::Downcast(..)))
                {
                    opened.insert(place.local);
                }
            }
        }
    }
    let subjects = subjects::read(file, b)?;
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
            token: file.binding(at, info.name)?,
            local: p.local.index(),
            ty: classify(tcx, file, d.ty, at)?,
            members: types::members(tcx, id, d.ty, info.name, at, opened.contains(&p.local))?,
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
    for (&local, subject) in &subjects {
        let d = &b.local_decls[local];
        let at = d.source_info.span;
        if slots.contains(&local) || formats.private.contains_key(&local) {
            return Err((Name, at));
        }
        let ty = classify(tcx, file, d.ty, at)?;
        let name = if ty.is_reference() { "&" } else { "()" };
        roots.push(Root {
            name: name.into(),
            token: subject.operator,
            local: local.index(),
            ty,
            members: types::members(
                tcx,
                id,
                d.ty,
                rustc_span::Symbol::intern(name),
                at,
                opened.contains(&local),
            )?,
            mutable: d.mutability.is_mut() && !d.ty.is_ref(),
        });
    }
    for (l, d) in b.local_decls.iter_enumerated() {
        if formats.private.contains_key(&l) {
            continue;
        }
        let at = d.source_info.span;
        if l.index() > b.arg_count
            && !d.is_user_variable()
            && !slots.contains(&l)
            && indexing::generated(at)
            && indexing::bounds(tcx, d.ty).is_some()
        {
            continue;
        }
        if at.from_expansion() && !formats.results.contains(&l) && !vectors.scratch.contains(&l) {
            return Err((Expansion, at));
        }
        let named = d.is_user_variable() || (1..=b.arg_count).contains(&l.index());
        if slots.contains(&l) != named {
            return Err((Pattern, at));
        }
        let receiver = l.index() == 1
            && l.index() <= b.arg_count
            && tcx.def_kind(id) == DefKind::AssocFn
            && tcx.associated_item(id).is_method();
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
            mir::LocalInfo::User(form) if named => match form {
                mir::BindingForm::Var(mir::VarBindingForm {
                    binding_mode:
                        rustc_hir::BindingMode(
                            rustc_hir::ByRef::No
                            | rustc_hir::ByRef::Yes(rustc_hir::Pinnedness::Not, _),
                            _,
                        ),
                    ..
                }) => {}
                _ => return Err((Pattern, at)),
            },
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
            let props = crate::steps::query::properties(tcx, env, d.ty);
            let aggregate = d.ty.is_adt() || matches!(d.ty.kind(),ty::Tuple(ts) if !ts.is_empty());
            if props.needs_drop() != kind.needs_drop()
                || props.is_copy() == kind.moves()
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
    let (mut size, counts) = size(tcx, facts, snippet.lines().count(), fields, &subjects)?;
    let routes = flow::walks(tcx, file, b, &normal, &mut size, &counts, prefixes)?;
    subjects::verify(b, &subjects, &routes)?;
    // The subject precedes the first binding. In an if let use
    // the whole pattern, whose leading name can precede even
    // the first comparison. In a match use the input itself.
    roots.sort_by_key(|r| {
        let Some(s) = subjects.get(&mir::Local::from_usize(r.local)) else {
            return (r.token.start, 1);
        };
        let entry = routes.switches[&s.decision]
            .matching
            .as_ref()
            .and_then(|m| m.predicate);
        (entry.unwrap_or(s.at).start, 0)
    });
    same_visits(b, &routes.paths, formats.parts().chain(vectors.parts()))?;
    let mut interfaces = instructions(
        tcx,
        file,
        b,
        &normal,
        &cleanup,
        &formats,
        &vectors,
        &routes.controls,
        &subjects,
    )?;
    interfaces.insert(id.local_def_index.as_u32(), own);
    let definitions = transfers::read(b, &routes.paths, &formats)?;
    let arithmetic =
        super::arithmetic::read(tcx, b, &normal, &counts, &subjects, &routes.controls)?;
    Ok(Program {
        interfaces,
        formats,
        vectors,
        arithmetic,
        normal: routes.paths,
        definitions,
        subjects,
        switches: routes.switches,
        controls: routes.controls,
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
    fn two_returns_on_a_single_path_are_not_two_alternatives() {
        use crate::steps::compiler_test::with_compiler;
        with_compiler("53/larger_number", |tcx, file| {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d).ends_with("larger"))
                .unwrap();
            let program = read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
            let b = &facts.body;
            for path in program.definitions.iter().map(|p| &p.value) {
                assert_eq!(path.len(), 1);
                assert_eq!(path[0].target, mir::RETURN_PLACE);
            }
            let twice = program
                .normal
                .try_map::<_, ()>(|p| Ok(p.value.repeat(2)))
                .unwrap();
            assert!(matches!(
                transfers::read(b, &twice, &program.formats),
                Err((Cycle, _))
            ));
            let mut missing = program
                .normal
                .try_map::<_, ()>(|p| Ok(p.value.clone()))
                .unwrap();
            missing.values_mut().next().unwrap().clear();
            assert!(matches!(
                transfers::read(b, &missing, &program.formats),
                Err((MissingSource, _))
            ));
        });
    }

    #[test]
    fn the_selected_arm_supplies_the_last_reborrow_once() {
        use crate::steps::compiler_test::with_compiler;
        with_compiler("62/choose_title", |tcx, file| {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d).ends_with("title"))
                .unwrap();
            let program = read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
            let b = &facts.body;
            assert_eq!(program.normal.len(), 3);
            let mut common = BTreeSet::new();
            for word in program.definitions.iter().map(|p| &p.value) {
                let [source, result] = &word[..] else {
                    panic!("expected a source and a return")
                };
                assert_eq!(result.target, mir::RETURN_PLACE);
                assert_eq!(result.value, Source::Through(source.target));
                common.insert(source.target);
            }
            assert_eq!(common.len(), 1);
            let helper = common.pop_first().unwrap();
            let mut paths = program
                .normal
                .try_map::<_, ()>(|p| Ok(p.value.clone()))
                .unwrap();
            let path = paths.values_mut().next().unwrap();
            let i = path
                .iter()
                .position(|&k| {
                    b[mir::BasicBlock::from_usize(k)]
                        .statements
                        .iter()
                        .any(|s| matches!(&s.kind,S::Assign(a) if a.0.local==helper))
                })
                .unwrap();
            let block = path[i];
            path.insert(i, block);
            assert!(transfers::read(b, &paths, &program.formats).is_err());
            let path = paths.values_mut().next().unwrap();
            path.drain(i..i + 2);
            assert!(transfers::read(b, &paths, &program.formats).is_err());
            paths.values_mut().next().unwrap().push(block);
            assert!(transfers::read(b, &paths, &program.formats).is_err());
        });
    }

    #[test]
    fn inclusive_bounds_and_saturation() {
        let exact = Size {
            ways: 1,
            locals: 400,
            fields: 0,
            locations: 3000,
            rows: 800,
            occurrences: 400,
            path_cells: 400_000_000,
            witnesses: 1_200_000,
            loan_cells: 1_200_000,
            ancestry_width: 400,
        };
        assert_eq!(exact.excess(2200), None);
        assert_eq!(exact.excess(2201), Some(("grid", 1_200_400, 1_200_000)));
        assert_eq!(
            exact.excess(usize::MAX),
            Some(("grid", usize::MAX, 1_200_000))
        );
        let narrow = Size { locals: 1, ..exact };
        assert_eq!(
            narrow.excess(2201),
            Some(("ancestry", 1_200_400, 1_200_000))
        );
        for (s, excess) in [
            (Size { fields: 1, ..exact }, ("grid", 1_203_000, 1_200_000)),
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
                    loan_cells: 1_200_001,
                    ..exact
                },
                ("loans", 1_200_001, 1_200_000),
            ),
            (
                Size {
                    ancestry_width: 401,
                    ..exact
                },
                ("ancestry", 1_203_000, 1_200_000),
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
            assert_eq!(s.excess(0), Some(excess));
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
                    &BTreeSet::new(),
                    &Subjects::new(),
                )
                .is_ok()
                    && arithmetic::read(
                        tcx,
                        body,
                        &normal,
                        &counts(body).1,
                        &Subjects::new(),
                        &BTreeSet::new(),
                    )
                    .is_ok()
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
