//! The text on a variable's name: what its type and the program as a whole
//! decide, said once. Whether assigning it moves or copies it, from rustc's
//! trait selection in the function's own `where` clauses; and why it is
//! `mut`: only if the borrow checker counts the `mut` as used
//! (`portable::uses_its_mut`), with the first line that needs it, found
//! by the borrow checker's own rule (`Needs`).
use super::claim::{Claim, Keeps, Needed};
use super::*;
use crate::facts::marks::Column;
use crate::facts::EndProjection as P;
use rustc_middle::mir::{traversal, AggregateKind, BorrowKind, Local, MutBorrowKind, Operand, Place, PlaceRef, ProjectionElem, Rvalue, StatementKind, TerminatorKind, START_BLOCK};
use rustc_middle::ty::{self, Ty, TyKind};
use std::collections::BTreeSet;

/// A longer type is told by its name alone.
const LONGEST: usize = 24;
/// Words one text may have.
const MOST: usize = 30;
fn words(claims: &[Claim]) -> usize { claims.iter().map(|c| c.long().split_whitespace().count()).sum() }

/// Whose `mut` a write or a mutable borrow needs.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Root { Local(Local), Caught(usize) }

/// One place that needs it.
pub(super) struct Need { root: Root, at: Location, by: Needed }

impl<'tcx> Account<'_, 'tcx> {
    /// What the name at the head of a column says.
    pub(super) fn head(&self, column: &Column) -> Vec<Claim> {
        if std::env::var_os("RV3_ACCOUNT_WHY").is_some() { for p in &column.places { self.where_declared(column.hash, p); } }
        // The name with its line and the type with what is in it, if there is room.
        let mut said = [(true, true), (false, true), (false, false)].into_iter().map(|(line, inside)| self.heads(column, line, inside))
            .reduce(|best, next| if words(&best) > MOST { next } else { best }).unwrap_or_default();
        if words(&said) > MOST { for c in &mut said { if let Claim::Assigning { short, .. } = c { *short = true; } } }
        said
    }

    /// (`n` of two loops can share a column: only what holds for both.)
    fn heads(&self, column: &Column, line: bool, inside: bool) -> Vec<Claim> {
        let line = line && column.places.len() == 1;
        let mut each = column.places.iter().map(|p| self.head_of(p, self.facts.column(p).map_or(column.label.as_str(), |c| c.name.as_str()), line, inside));
        let mut all = each.next().unwrap_or_default();
        for other in each {
            all.retain_mut(|c| other.iter().any(|o| match (&mut *c, o) {
                // (Each needs it: the first line that does.)
                (Claim::MustBeMut { by, line, .. }, Claim::MustBeMut { by: b, line: l, .. }) => { if l < line { (*by, *line) = (b.clone(), *l); } true }
                (c, o) => c == o,
            }));
        }
        all
    }

    fn head_of(&self, p: &PlaceId, label: &str, line: bool, inside: bool) -> Vec<Claim> {
        // (A static's initial value has its own sentence.)
        if matches!(self.tcx.def_kind(self.body.source.def_id()), rustc_hir::def::DefKind::Static { .. }) { return vec![]; }
        // (What a closure caught belongs to the function around it.)
        if self.tcx.is_closure_like(self.body.source.def_id()) && p.local == ty::CAPTURE_STRUCT_LOCAL { return vec![]; }
        let Some(ty) = self.ty(p) else { return vec![] };
        let mut what = self.column_as(p, label);
        let bare = super::claim::Name { text: what.bare().to_owned(), place: what.place.clone() };
        if !line { what = bare.clone(); }
        let noun = || self.type_name(ty).filter(|_| inside).or_else(|| self.noun(p).filter(|n| n != "value"));
        // (Nor can one write the name of a temporary, or of a `for` loop's iterator.)
        let decl = &self.body.local_decls[p.local];
        if !decl.is_user_variable() || decl.source_info.span.desugaring_kind().is_some() { return noun().map(|noun| Claim::Is { what, noun }).into_iter().collect(); }
        let variable = p.projection.is_empty();
        let to_change = ty.ref_mutability().is_some_and(|m| m.is_mut());
        let not_mut = variable && self.body.local_decls[p.local].mutability.is_not();
        let mut out = vec![];
        if not_mut && to_change { out.push(Claim::OnlyHoldsMut { what: what.clone() }); }
        match self.stays_in(p) {
            Some(None) if to_change => out.push(Claim::LetMoves { what: what.clone(), told: not_mut }),
            Some(None) => out.push(Claim::Assigning { what: what.clone(), noun: noun(), copies: self.is_copy(p), short: false }),
            Some(Some(because)) => out.push(Claim::StaysIn { what: what.clone(), noun: noun(), because }),
            None => {}
        }
        if !variable { return out; }
        if not_mut && !to_change { out.push(Claim::IsntMut { what: bare }); }
        else if crate::portable::uses_its_mut(self.body, p.local) == Some(true) {
            let first = self.memo.needs.get_or_init(|| self.needs(self.body)).iter().filter(|n| n.root == Root::Local(p.local)).filter_map(|n| Some((self.line(self.row_in(self.body, n.at))?, n)))
                .min_by_key(|(line, _)| *line).map(|(line, n)| (line, n.by.clone()));
            match first {
                Some((line, by)) => out.push(Claim::MustBeMut { what: bare, by, line }),
                None if std::env::var_os("RV3_ACCOUNT_WHY").is_some() => eprintln!("ACCOUNT no line needs the mut of {bare}"),
                None => {}
            }
        }
        out
    }

    /// Where the variable is declared, for whoever asks rustc about the texts.
    fn where_declared(&self, column: u64, p: &PlaceId) {
        let span = self.body.local_decls[p.local].source_info.span;
        let start = self.tcx.sess.source_map().lookup_byte_offset(span.lo()).pos.0;
        eprintln!("ACCOUNT name\t{column}\t{start}\t{}\t{}\t{:?}", start + (span.hi() - span.lo()).0, self.ty(p).map_or("?".into(), |t| t.to_string()), crate::portable::uses_its_mut(self.body, p.local));
    }

    /// What `let other = p;` does is a matter of `Copy` alone (`Some(None)`),
    /// or rustc refuses it: the value isn't `Copy` and can't move out of where
    /// it is. (`None`: not an expression one can write, or neither is sure.)
    fn stays_in(&self, p: &PlaceId) -> Option<Option<Keeps>> {
        let ty = self.ty(p)?;
        if ty.is_never() || !ty.is_sized(self.tcx, self.body.typing_env(self.tcx)) { return None; }
        let copy = self.is_copy(p);
        let mut keeps = None;
        for i in 0..p.projection.len() {
            let front = PlaceId { local: p.local, projection: p.projection[..i].to_vec() };
            let of = self.ty(&front)?;
            match (&p.projection[i], of.kind()) {
                (P::Field(_), TyKind::Adt(d, _)) if !d.is_union() && !d.is_enum() =>
                    if !copy && self.tcx.adt_destructor(d.did()).is_some() { keeps.get_or_insert(Keeps::Drop { noun: self.adt_name(*d) }); },
                (P::Field(_), TyKind::Tuple(_)) => {}
                (P::Deref, _) if of.is_box() => {}
                // (Of a reference in a field the name would be a guess.)
                (P::Deref, TyKind::Ref(..)) => if !copy { if i > 0 { return None; } keeps = Some(Keeps::Reference(self.root(p))); },
                _ => return None,
            }
        }
        Some(keeps)
    }

    /// The type as the source writes it, if that is short.
    fn type_name(&self, ty: Ty<'tcx>) -> Option<String> {
        fn write<'tcx>(a: &Account<'_, 'tcx>, ty: Ty<'tcx>, depth: usize) -> Option<String> {
            if depth > 4 { return None; }
            let all = |t: &[Ty<'tcx>]| t.iter().map(|t| write(a, *t, depth + 1)).collect::<Option<Vec<_>>>().map(|t| t.join(", "));
            Some(match ty.kind() {
                TyKind::Bool | TyKind::Char | TyKind::Int(_) | TyKind::Uint(_) | TyKind::Float(_) | TyKind::Str => ty.to_string(),
                // (`impl Trait` has a name of its own; it is told without one.)
                TyKind::Param(p) if !p.name.as_str().contains(' ') => p.name.to_string(),
                TyKind::Ref(_, to, m) => format!("&{}{}", m.prefix_str(), write(a, *to, depth + 1)?),
                TyKind::Slice(t) => format!("[{}]", write(a, *t, depth + 1)?),
                TyKind::Tuple(f) if f.len() > 1 => format!("({})", all(f)?),
                TyKind::Adt(d, args) => {
                    let name = a.adt_name(*d);
                    let args: Vec<Ty<'tcx>> = a.tcx.generics_of(d.did()).own_args_no_defaults(a.tcx, args).iter().filter_map(|g| g.as_type()).collect();
                    if args.is_empty() { name } else { format!("{name}<{}>", all(&args)?) }
                }
                _ => return None,
            })
        }
        match ty.kind() {
            TyKind::Ref(_, to, m) if !(to.is_str() && m.is_not()) => None,
            TyKind::Array(..) | TyKind::Tuple(..) => None,
            _ => write(self, ty, 0).filter(|t| t.chars().count() <= LONGEST),
        }
    }

    fn row_in(&self, body: &Body<'tcx>, at: Location) -> usize {
        use crate::row_space::RowOf;
        self.tcx.row_of(body.source_info(at).span.source_callsite()).0
    }

    /// Every place in a body that needs a `mut`, by the rule of rustc's
    /// `check_access_permissions`: a write to a variable that can have a
    /// value already or to a part of it, a mutable borrow, and a closure
    /// that does either with what it took along by value.
    fn needs(&self, body: &Body<'tcx>) -> Vec<Need> {
        let mut out = vec![];
        let values = Values::new(body);
        let wrote = |place: &Place<'tcx>, at, out: &mut Vec<Need>| {
            let whole = place.as_local();
            if whole.is_some_and(|l| !values.before(l, at)) { return; }
            if let Some(root) = self.whose(body, place.as_ref()) {
                // (Of a reference one also says "changes" of what it points to.)
                let points = whole.is_some_and(|l| body.local_decls[l].ty.is_ref());
                out.push(Need { root, at, by: if points { Needed::Assigns } else { Needed::Changes } });
            }
        };
        for (block, data) in traversal::reverse_postorder(body) {
            for (i, st) in data.statements.iter().enumerate() {
                let at = Location { block, statement_index: i };
                let StatementKind::Assign(a) = &st.kind else { continue };
                wrote(&a.0, at, &mut out);
                match &a.1 {
                    Rvalue::Ref(_, BorrowKind::Mut { kind: MutBorrowKind::Default | MutBorrowKind::TwoPhaseBorrow }, q) =>
                        if let Some(root) = self.whose(body, q.as_ref()) { out.push(Need { root, at, by: a.0.as_local().map_or(Needed::Borrows, |t| self.for_whom(body, t, at)) }); },
                    Rvalue::RawPtr(k, q) if k.to_mutbl_lossy().is_mut() =>
                        if let Some(root) = self.whose(body, q.as_ref()) { out.push(Need { root, at, by: Needed::RawPointer }); },
                    Rvalue::Aggregate(kind, operands) => {
                        let AggregateKind::Closure(id, _) = **kind else { continue };
                        let Some(id) = id.as_local() else { continue };
                        let inner = &crate::portable::get_body_with_borrowck_facts(self.tcx, id).body;
                        for n in self.needs(inner) {
                            let Root::Caught(field) = n.root else { continue };
                            let Some(op) = operands.iter().nth(field).and_then(Operand::place) else { continue };
                            // (What it catches by reference is borrowed on its own.)
                            if op.ty(body, self.tcx).ty.is_mutable_ptr() && self.tcx.closure_captures(id)[field].is_by_ref() { continue; }
                            let from = op.as_local().filter(|l| !body.local_decls[*l].is_user_variable()).and_then(|l| source_of(body, l)).unwrap_or(op);
                            let Some(root) = self.whose(body, from.as_ref()) else { continue };
                            let copied = matches!(operands.iter().nth(field), Some(Operand::Copy(_))) || op.ty(body, self.tcx).ty.is_ref() || self.tcx.type_is_copy_modulo_regions(body.typing_env(self.tcx), self.tcx.erase_and_anonymize_regions(op.ty(body, self.tcx).ty));
                            let changes = matches!(n.by, Needed::Changes | Needed::Assigns | Needed::Closure { changes: true, .. });
                            out.push(Need { root, at, by: Needed::Closure { changes, copied } });
                        }
                    }
                    _ => {}
                }
            }
            if let TerminatorKind::Call { destination, .. } = &data.terminator().kind { wrote(destination, body.terminator_loc(block), &mut out); }
        }
        out
    }

    /// rustc's `is_mutable`: the variable that has to be `mut` for a change
    /// of this place. None behind a reference or a raw pointer.
    fn whose(&self, body: &Body<'tcx>, place: PlaceRef<'tcx>) -> Option<Root> {
        let caught = |q: PlaceRef<'tcx>| {
            let id = body.source.def_id().as_local().filter(|d| self.tcx.is_closure_like(d.to_def_id()))?;
            if q.local != ty::CAPTURE_STRUCT_LOCAL { return None; }
            match q.projection { [ProjectionElem::Field(f, _)] | [ProjectionElem::Deref, ProjectionElem::Field(f, _)] => Some((f.as_usize(), self.tcx.closure_captures(id).get(f.as_usize())?.is_by_ref())), _ => None }
        };
        let mut q = place;
        loop {
            if let Some((f, _)) = caught(q) { return Some(Root::Caught(f)); }
            let Some((base, step)) = q.last_projection() else { return Some(Root::Local(q.local)) };
            if step == ProjectionElem::Deref {
                let ty = base.ty(body, self.tcx).ty;
                if !ty.is_box() && !(ty.is_ref() && caught(base).is_some_and(|c| c.1)) { return None; }
            }
            q = base;
        }
    }

    /// Who gets a mutable borrow that starts in the temporary `t`.
    fn for_whom(&self, body: &Body<'tcx>, mut t: Local, mut at: Location) -> Needed {
        for _ in 0..8 {
            if body.local_decls[t].is_user_variable() { return Needed::Borrows; }
            let mut next = None;
            'found: for (block, data) in traversal::preorder(body) {
                for (i, st) in data.statements.iter().enumerate() {
                    let here = Location { block, statement_index: i };
                    let StatementKind::Assign(a) = &st.kind else { continue };
                    if here == at { continue; }
                    // (`v[0] = 1` writes through what indexing gave.)
                    if a.0.local == t && a.0.projection.first() == Some(&ProjectionElem::Deref) { return Needed::Changes; }
                    let from = match &a.1 {
                        Rvalue::Ref(_, BorrowKind::Mut { .. }, q) if q.projection.first() == Some(&ProjectionElem::Deref) => q.local,
                        Rvalue::Use(Operand::Move(q)) | Rvalue::Cast(_, Operand::Move(q), _) if q.projection.is_empty() => q.local,
                        Rvalue::Aggregate(k, ops) if matches!(**k, AggregateKind::Closure(..)) && ops.iter().any(|o| o.place().and_then(|p| p.as_local()) == Some(t)) => return Needed::ClosureBorrows,
                        _ => continue,
                    };
                    if from == t { next = a.0.as_local().map(|l| (l, here)); break 'found; }
                }
                let TerminatorKind::Call { args, destination, func, .. } = &data.terminator().kind else { continue };
                let Some(n) = args.iter().position(|a| a.node.place().and_then(|p| p.as_local()) == Some(t)) else { continue };
                let here = body.terminator_loc(block);
                if n > 0 { return Needed::Borrows; }
                let name = func.const_fn_def().map(|(d, _)| self.tcx.item_name(d));
                // (Steps the source doesn't write: go on with what they give.)
                if name.is_some_and(|n| matches!(n.as_str(), "deref_mut" | "index_mut")) && !self.is_method(body, here) { next = destination.as_local().map(|l| (l, here)); break 'found; }
                return match self.method(body, here) { Some(m) => Needed::Method(m), None if name.is_some_and(|n| n.as_str() == "call_mut") => Needed::Call, None => Needed::Borrows };
            }
            let Some((l, here)) = next else { return Needed::Borrows };
            (t, at) = (l, here);
        }
        Needed::Borrows
    }

    /// The method call the source writes here.
    fn method(&self, body: &Body<'tcx>, at: Location) -> Option<String> {
        if body.source_info(at).span.from_expansion() { return None; }
        let rustc_hir::Node::Expr(x) = self.tcx.hir_node(rustc_utils::BodyExt::location_to_hir_id(body, at)) else { return None };
        match &x.kind { rustc_hir::ExprKind::MethodCall(seg, ..) => Some(seg.ident.to_string()), _ => None }
    }
    fn is_method(&self, body: &Body<'tcx>, at: Location) -> bool { self.method(body, at).is_some_and(|m| matches!(m.as_str(), "deref_mut" | "index_mut")) }
}

/// Where each variable gets a value as a whole, and where its storage ends.
struct Values<'a, 'tcx> {
    body: &'a Body<'tcx>,
    /// In the order of the code. (`true`: a value.)
    of: BTreeMap<Local, BTreeMap<Location, bool>>,
    /// The blocks at whose beginning it can have one.
    from: std::cell::RefCell<BTreeMap<Local, DenseBitSet<BasicBlock>>>,
}
impl<'a, 'tcx> Values<'a, 'tcx> {
    fn new(body: &'a Body<'tcx>) -> Self {
        let mut of: BTreeMap<Local, BTreeMap<Location, bool>> = BTreeMap::new();
        for (block, data) in body.basic_blocks.iter_enumerated() {
            for (statement_index, s) in data.statements.iter().enumerate() {
                let (l, gives) = match &s.kind { StatementKind::Assign(a) => (a.0.as_local(), true), StatementKind::StorageDead(l) => (Some(*l), false), _ => continue };
                if let Some(l) = l { of.entry(l).or_default().insert(Location { block, statement_index }, gives); }
            }
            if let TerminatorKind::Call { destination, .. } = &data.terminator().kind { if let Some(l) = destination.as_local() { of.entry(l).or_default().insert(body.terminator_loc(block), true); } }
        }
        Self { body, of, from: Default::default() }
    }

    /// The variable can have had a value before this place, on some way.
    fn before(&self, l: Local, at: Location) -> bool {
        if (1..=self.body.arg_count).contains(&l.as_usize()) { return true; }
        let Some(of) = self.of.get(&l) else { return false };
        if let Some((_, gives)) = of.range(at.block.start_location()..at).next_back() { return *gives; }
        self.from.borrow_mut().entry(l).or_insert_with(|| {
            // (From the end of each block that leaves it one, on to where one of the two happens.)
            let mut from = DenseBitSet::new_empty(self.body.basic_blocks.len());
            let last = |b: BasicBlock| of.range(b.start_location()..=self.body.terminator_loc(b)).next_back().map(|x| *x.1);
            let mut work: Vec<BasicBlock> = of.keys().map(|p| p.block).filter(|b| last(*b) == Some(true)).collect();
            while let Some(b) = work.pop() {
                // (Nothing is asked before the start of the function.)
                for to in self.body.basic_blocks[b].terminator().successors() { if to != START_BLOCK && from.insert(to) && last(to).is_none() { work.push(to); } }
            }
            from
        }).contains(at.block)
    }
}

/// What the one assignment of a closure's temporary took its value from.
fn source_of<'tcx>(body: &Body<'tcx>, t: Local) -> Option<Place<'tcx>> {
    body.basic_blocks.iter().flat_map(|b| &b.statements).find_map(|s| match &s.kind {
        StatementKind::Assign(a) if a.0.as_local() == Some(t) => match &a.1 { Rvalue::Ref(_, _, q) | Rvalue::Use(Operand::Move(q) | Operand::Copy(q)) => Some(*q), _ => None },
        _ => None,
    })
}
