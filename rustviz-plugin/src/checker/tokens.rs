//! Links from actual HIR occurrences to their columns or calls. A token
//! can stand for two things (the field and its value in a shorthand).
//! A definition, a binding and a member never share a lookup by spelling.
use super::{calls, file::Source, *};
use rustc_hir::{
    self as hir,
    def::{DefKind, Res},
    Expr, ExprKind as E, HirId, ItemKind, Node, PatKind, QPath,
};
use rustc_span::{BytePos, Ident};
use rustviz_page::{code::CodeLines, data::Function};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Root {
    Local(HirId),
    Static(DefId),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Access {
    root: Root,
    fields: Vec<usize>,
}

impl Access {
    fn local(id: HirId) -> Self {
        Self {
            root: Root::Local(id),
            fields: vec![],
        }
    }
    fn field(mut self, index: usize) -> Self {
        self.fields.push(index);
        self
    }
    pub(super) fn expression(tc: &ty::TypeckResults<'_>, expr: &Expr<'_>) -> Option<Self> {
        match expr.kind {
            E::Path(QPath::Resolved(_, p)) => match p.res {
                Res::Local(id) => Some(Self::local(id)),
                Res::Def(DefKind::Static { .. }, d) => Some(Self {
                    root: Root::Static(d),
                    fields: vec![],
                }),
                _ => None,
            },
            E::Field(base, _) => {
                let index = tc.opt_field_index(expr.hir_id)?;
                Some(Self::expression(tc, base)?.field(index.index()))
            }
            E::DropTemps(e) => Self::expression(tc, e),
            _ => None,
        }
    }
    fn receiver(tcx: TyCtxt<'_>, tc: &ty::TypeckResults<'_>, expr: &Expr<'_>) -> Option<Self> {
        match tcx.parent_hir_node(expr.hir_id) {
            Node::LetStmt(l) => match l.pat.kind {
                PatKind::Binding(_, id, ..) => Some(Self::local(id)),
                _ => None,
            },
            Node::Expr(Expr {
                kind: E::Assign(left, right, _),
                ..
            }) if right.hir_id == expr.hir_id => Self::expression(tc, left),
            _ => None,
        }
    }
}

enum Token {
    Place(Span, Access),
    Field(Span, Option<Access>, DefId),
    Function(Span, DefId),
}

#[derive(Default)]
pub(super) struct Tokens {
    uses: Vec<Token>,
    projections: HashMap<(BytePos,BytePos,usize), Span>,
    captures: BTreeMap<Slot, Access>,
}
impl Tokens {
    /// Extend the column's own anchor through actual HIR field
    /// selections at that occurrence. A separate binding or use
    /// elsewhere cannot contribute a range.
    pub(super) fn selected(&self, mut anchor:Span, path:&[Part]) -> Span {
        for part in path {
            match part {
                Part::Deref => continue,
                Part::Field(i) => {
                    let Some(&field)=self.projections.get(&(anchor.lo(),anchor.hi(),*i)) else {break};
                    anchor=field;
                }
                _ => break,
            }
        }
        anchor
    }

    /// Resolve a binding, capture or static and its fields once by
    /// identity. The code panel and written destinations use the same
    /// keys even if a second binding has the same spelling.
    fn access(&self, vars: &[Variable], bindings: &BTreeMap<Slot, Binding>, s: Slot) -> Option<Access> {
        let v = &vars[s];
        let root = v.captured.unwrap_or_else(|| v.root());
        let mut access = if let Some(c) = self.captures.get(&root) {
            c.clone()
        } else if let Some(b) = bindings.get(&root) {
            Access::local(b.id)
        } else {
            Access { root: Root::Static(vars[root].static_def?), fields: vec![] }
        };
        for p in v.key.projection.get(vars[root].key.projection.len()..)? {
            if let Part::Field(i) = p {
                access.fields.push(*i)
            }
        }
        Some(access)
    }

    pub(super) fn destinations(&self, vars: &[Variable], bindings: &BTreeMap<Slot, Binding>)
        -> HashMap<Access, Slot>
    {
        let mut slots = HashMap::new();
        for (s, v) in vars.iter().enumerate() {
            if v.written.is_some() || v.static_address() || v.temporary() { continue; }
            if v.parent.is_some() && !v.field && !v.static_item() && v.captured != Some(s) { continue; }
            if let Some(place) = self.access(vars, bindings, s) {
                slots.entry(place).or_insert(s);
            }
        }
        slots
    }

    pub(super) fn captured_bindings(&self) -> impl Iterator<Item = (Slot, HirId)> + '_ {
        self.captures.iter().filter_map(|(&slot, access)| match access.root {
            Root::Local(id) => Some((slot, id)),
            Root::Static(_) => None,
        })
    }

    pub(super) fn capture(&mut self, s: Slot, root: HirId, fields: Vec<usize>) {
        self.captures.insert(
            s,
            Access {
                root: Root::Local(root),
                fields,
            },
        );
    }
    pub(super) fn binding(&mut self, id: HirId, ident: Ident) {
        self.uses.push(Token::Place(ident.span, Access::local(id)));
    }
    pub(super) fn expression<'tcx>(
        &mut self,
        tcx: TyCtxt<'tcx>,
        tc: &ty::TypeckResults<'tcx>,
        e: &'tcx Expr<'tcx>,
    ) {
        match e.kind {
            E::Path(ref q) => match tc.qpath_res(q, e.hir_id) {
                Res::Local(id) => {
                    if let QPath::Resolved(_, p) = q {
                        if let Some(last) = p.segments.last() {
                            self.binding(id, last.ident);
                        }
                    }
                }
                Res::Def(DefKind::Static { .. }, d) if !e.span.from_expansion() => {
                    self.uses.push(Token::Place(
                        e.span,
                        Access {
                            root: Root::Static(d),
                            fields: vec![],
                        },
                    ));
                }
                Res::Def(DefKind::Fn | DefKind::AssocFn | DefKind::Ctor(..), d) => {
                    if matches!(tcx.parent_hir_node(e.hir_id),Node::Expr(Expr {kind:E::Call(f,_),..}) if f.hir_id==e.hir_id && !matches!(tcx.def_kind(d),DefKind::Ctor(..)))
                    {
                        return;
                    }
                    if let Some((_, span)) = calls::path_token(tcx, e, q) {
                        self.uses.push(Token::Function(span, d));
                    }
                }
                _ => {}
            },
            E::Field(base, name) if !name.span.from_expansion() => {
                let Some(index) = tc.opt_field_index(e.hir_id) else {
                    return;
                };
                self.projections.insert((base.span.lo(),base.span.hi(),index.index()),e.span);
                let target = Access::expression(tc, e);
                let def = tc
                    .expr_ty_adjusted(base)
                    .ty_adt_def()
                    .filter(|d| !d.is_enum());
                if let Some(d) = def {
                    self.uses.push(Token::Field(
                        name.span,
                        target,
                        d.non_enum_variant().fields[index].did,
                    ));
                } else if let Some(access) = target {
                    self.uses.push(Token::Place(name.span, access));
                }
            }
            E::Struct(_, fields, _) if !e.span.from_expansion() => {
                let Some(d) = tc.expr_ty(e).ty_adt_def().filter(|d| !d.is_enum()) else {
                    return;
                };
                let owner = Access::receiver(tcx, tc, e);
                for field in fields {
                    let Some(index) = tc.opt_field_index(field.hir_id) else {
                        continue;
                    };
                    self.uses.push(Token::Field(
                        field.ident.span,
                        owner.clone().map(|a| a.field(index.index())),
                        d.non_enum_variant().fields[index].did,
                    ));
                }
            }
            _ => {}
        }
    }
}

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
enum FunctionId {
    Item(DefId),
    Site(Span),
    Indirect(DefId, Point),
}

fn allocate(next: &mut usize) -> u64 {
    let n = *next;
    *next += 1;
    n as u64
}

#[derive(Default)]
pub(crate) struct Links {
    functions: HashMap<FunctionId, u64>,
    fields: HashMap<DefId, u64>,
    declarations: Vec<(Span, DefId)>,
    statics: Vec<(Span, DefId)>,
    roots: HashMap<Access, u64>,
    pending: Vec<(Span, Access, Option<DefId>)>,
}

impl Links {
    fn function(&mut self, id: FunctionId, next: &mut usize) -> u64 {
        *self.functions.entry(id).or_insert_with(|| allocate(next))
    }

    pub(crate) fn declarations(&mut self, tcx: TyCtxt<'_>, item: &hir::Item<'_>) {
        let mut add = |id: LocalDefId, ident: Ident| {
            if !ident.span.from_expansion() {
                self.declarations.push((ident.span, id.to_def_id()));
            }
        };
        match item.kind {
            ItemKind::Static(_, ident, ..) => self
                .statics
                .push((ident.span, item.owner_id.def_id.to_def_id())),
            ItemKind::Fn { ident, .. } if ident.as_str() != "main" => {
                add(item.owner_id.def_id, ident)
            }
            ItemKind::Impl(imp) => {
                for id in imp.items {
                    let m = tcx.hir_impl_item(*id);
                    if matches!(m.kind, hir::ImplItemKind::Fn(..)) {
                        add(m.owner_id.def_id, m.ident)
                    }
                }
            }
            ItemKind::Trait { items, .. } => {
                for id in items {
                    let m = tcx.hir_trait_item(*id);
                    if matches!(m.kind, hir::TraitItemKind::Fn(_, hir::TraitFn::Provided(_))) {
                        add(m.owner_id.def_id, m.ident)
                    }
                }
            }
            ItemKind::Enum(_, _, def) => {
                for variant in def.variants {
                    if let Some(id) = variant.data.ctor_def_id() {
                        add(id, variant.ident)
                    }
                }
            }
            _ => {}
        }
    }

    pub(crate) fn field(
        &mut self,
        file: &Source,
        code: &mut CodeLines,
        f: &hir::FieldDef<'_>,
        next: &mut usize,
    ) {
        let hash = *self
            .fields
            .entry(f.def_id.to_def_id())
            .or_insert_with(|| allocate(next));
        file.mark(code, f.ident.span, false, || hash);
    }

    pub(super) fn body(
        &mut self,
        t: &Table,
        plan: &crate::drawing::Plan,
        file: &Source,
        code: &mut CodeLines,
        next: &mut usize,
    ) -> BTreeMap<Point, Function> {
        let mut here = HashMap::new();
        let tokens = &t.source.tokens;
        for (&s, col) in plan.slots.iter().zip(&plan.graph.columns) {
            let v = &t.vars[s];
            let root = v.captured.unwrap_or_else(|| v.root());
            let binding = t.source.bindings.get(&root);
            let Some(access) = tokens.access(&t.vars, &t.source.bindings, s) else {
                continue;
            };
            if matches!(access.root,Root::Static(d) if d==t.def) {
                self.roots.insert(access.clone(), col.hash);
            } else if binding.is_some() || matches!(access.root, Root::Static(_)) {
                self.roots.entry(access.clone()).or_insert(col.hash);
            }
            here.entry(access).or_insert(col.hash);
        }
        let mut calls = BTreeMap::new();
        for (n, step) in t.steps.iter().enumerate() {
            let Some(call) = step.invocation() else {
                continue;
            };
            let def = step.call.as_ref().and_then(|c| c.callee);
            let id = match (def, call.token) {
                (_, None) => FunctionId::Indirect(t.def, n),
                (_, Some(at)) if call.name.is_macro() => FunctionId::Site(at),
                (Some(d), _) => FunctionId::Item(d),
                (_, Some(at)) => FunctionId::Site(at),
            };
            let hash = self.function(id, next);
            if let Some(span) = call.token {
                if call.name.is_index() {
                    file.mark(code, span.with_hi(span.lo() + BytePos(1)), true, || hash);
                    file.mark(code, span.with_lo(span.hi() - BytePos(1)), true, || hash);
                } else {
                    file.mark(code, span, true, || hash);
                }
            }
            calls.insert(
                n,
                Function {
                    name: call.name.label().to_owned(),
                    hash,
                },
            );
        }
        for token in &tokens.uses {
            let (span, access, field) = match token {
                Token::Function(span, d) => {
                    file.mark(code, *span, true, || {
                        self.function(FunctionId::Item(*d), next)
                    });
                    continue;
                }
                Token::Place(span, access) => (*span, Some(access), None),
                Token::Field(span, access, def) => (*span, access.as_ref(), Some(*def)),
            };
            if span.from_expansion() {
                continue;
            }
            if let Some(a) = access {
                if field.is_none()
                    && a.fields.is_empty()
                    && matches!(a.root, Root::Local(_))
                    && !file.range(span).is_some_and(|p| file.identifier(p))
                {
                    continue;
                }
                if let Some(&hash) = here.get(a) {
                    file.mark(code, span, false, || hash);
                } else {
                    self.pending.push((span, a.clone(), field));
                }
            } else if let Some(h) = field.and_then(|d| self.fields.get(&d)) {
                file.mark(code, span, false, || *h);
            }
        }
        calls
    }

    pub(crate) fn finish(&mut self, file: &Source, code: &mut CodeLines, next: &mut usize) {
        for (span, def) in std::mem::take(&mut self.declarations) {
            let hash = self.function(FunctionId::Item(def), next);
            file.mark(code, span, true, || hash);
        }
        for &(span, d) in &self.statics {
            if let Some(&hash) = self.roots.get(&Access {
                root: Root::Static(d),
                fields: vec![],
            }) {
                file.mark(code, span, false, || hash);
            }
        }
        for (span, key, field) in &self.pending {
            if let Some(hash) = self
                .roots
                .get(key)
                .or_else(|| field.and_then(|d| self.fields.get(&d)))
            {
                file.mark(code, *span, false, || *hash);
            }
        }
    }
}
