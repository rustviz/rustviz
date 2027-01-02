//! An exclusion on grounds of size needs a witness too. Count the
//! source units in the finished expression tree, and build the MIR
//! bounds from the body and input relations at publication.
use super::*;
use crate::steps::{
    history::BorrowKind,
    lowered::{self, Program},
    written::{Action, Expr, Form, FormatInput, Scope},
};
use rustc_hir::{intravisit, intravisit::Visitor as HirVisitor};
use rustc_middle::{
    mir::{
        self,
        visit::{PlaceContext, Visitor},
    },
    ty::{self, Ty},
};

#[derive(Default)]
struct Rows {
    by_row: BTreeMap<usize, usize>,
    exposed: BTreeSet<usize>,
    inline: usize,
}

impl Rows {
    fn add(&mut self, row: usize, price: usize) {
        let cost = self.by_row.entry(row).or_default();
        *cost = cost.saturating_add(price);
    }

    fn unpack(&mut self, plan: &crate::steps::written::Unpack) {
        if plan.bindings.is_empty() {
            self.add(plan.subject.token.first, 1)
        }
        for b in &plan.bindings {
            self.term(&b.input, false)
        }
    }

    fn block(&mut self, b: &Scope, arithmetic: bool) {
        let mut next = b.tail_extent().map(|at| at.first);
        for stmt in b.statements.iter().rev() {
            if next == Some(stmt.site.last) {
                self.inline = self.inline.saturating_add(1);
            }
            next = Some(stmt.site.first);
        }
        for stmt in &b.statements {
            match &stmt.action {
                Action::Let { value: Some(e), .. } | Action::Evaluate(e) => self.term(e, false),
                Action::Unpack(plan) => self.unpack(plan),
                Action::Let { value: None, .. } => {}
            }
        }
        if let Some(e) = &b.tail {
            self.term(e, arithmetic);
        }
    }

    fn term(&mut self, e: &Expr, arithmetic: bool) {
        match &e.form {
            Form::Arm { plan, body, .. } => {
                self.unpack(plan);
                self.term(body, false);
            }
            Form::Choose {
                setup,
                test,
                negated,
                arms,
                ..
            } => {
                self.add(negated.unwrap_or(test.site).first, 1);
                if let Some(s) = setup {
                    self.term(&s.input, false);
                }
                self.term(test, false);
                for a in arms {
                    if let Some(b) = &a.body {
                        self.term(b, false)
                    }
                }
                self.add(e.ungrouped.last, 1);
            }
            Form::Read { source: p, field }
                if field.is_some() || !arithmetic || self.exposed.contains(&p.slot) =>
            {
                self.add(p.date().first, 1)
            }
            Form::Load { source: p, .. } | Form::Share { source: p, .. } => {
                self.add(p.date().first, 1)
            }
            Form::Slice(inner) | Form::Element(inner) => self.term(inner, arithmetic),
            Form::BorrowTemporary(inner) => {
                self.add(e.site.first, 1);
                self.term(inner, false);
            }
            Form::Borrow {
                source,
                access,
                forward,
                ..
            } => {
                self.add(source.date().first, 1);
                if !access.through
                    && access.kind == BorrowKind::Mutable
                    && !forward.is_some_and(|f| f.kind == BorrowKind::Reserved)
                {
                    self.exposed.insert(source.slot);
                }
            }
            Form::Read { .. } | Form::Literal(_) => {}
            Form::Block(b) => self.block(b, arithmetic),
            Form::Assign { target, value, .. } | Form::Update { target, value, .. } => {
                if !matches!(target.path, crate::steps::written::TargetPath::Binding) {
                    self.add(target.place.token.first, 1);
                }
                self.term(value, matches!(e.form, Form::Update { .. }));
            }
            Form::Calculate { args, .. } => {
                for arg in args {
                    self.term(arg, true);
                }
            }
            Form::Build { fields, .. } => {
                for f in fields {
                    self.add(f.field.expression.first, 1);
                    self.term(&f.value, false);
                }
                self.add(e.site.last, 1);
            }
            Form::Format { path, args, .. } => {
                self.add(path.first, 1);
                for (arg, at) in format_sites(args, e.ungrouped) {
                    if let FormatInput::Scalar(x) = arg {
                        self.term(x, false);
                    }
                    self.add(at.last, 1);
                }
            }
            Form::Call { path, args, .. } => {
                for arg in args {
                    self.term(arg, false);
                }
                self.add(path.first, 1);
            }
        }
    }

    fn measure(f: &Function) -> Self {
        let mut sum = Self::default();
        for b in f.bindings.iter().take(f.parameters) {
            sum.add(b.token.first, 1);
        }
        sum.block(&f.body, false);
        sum
    }

    fn busiest(&self) -> Option<(usize, usize)> {
        let high = *self.by_row.values().max()?;
        self.by_row
            .iter()
            .find(|&(_, &n)| n == high)
            .map(|(&row, &n)| (row, n))
    }
}

struct Uses(Vec<usize>, BTreeSet<mir::Local>);

impl<'tcx> Visitor<'tcx> for Uses {
    fn visit_place(
        &mut self,
        place: &mir::Place<'tcx>,
        context: PlaceContext,
        location: mir::Location,
    ) {
        if place
            .projection
            .iter()
            .any(|p| matches!(p, mir::PlaceElem::Downcast(..)))
        {
            self.1.insert(place.local);
        }
        self.super_place(place, context, location)
    }
    fn visit_local(&mut self, local: mir::Local, _: PlaceContext, _: mir::Location) {
        let n = &mut self.0[local.index()];
        *n = n.saturating_add(1);
    }
}

fn machine(
    tcx: TyCtxt<'_>,
    record: &Record,
    locate: &dyn Fn(Span) -> Option<Site>,
    program: Option<&Program>,
    ways: usize,
    inline: usize,
) -> Result<Decision> {
    let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, record.def);
    let body = &facts.body;
    ensure!(
        ways == routes::arrivals(body)?,
        "different number of returning walks"
    );
    let mut counts = Uses(vec![0; body.local_decls.len()], BTreeSet::new());
    let mut locations = body.basic_blocks.len();
    for (id, block) in body.basic_blocks.iter_enumerated() {
        counts.visit_basic_block_data(id, block);
        locations = locations.saturating_add(block.statements.len());
    }
    let input = facts
        .input_facts
        .as_ref()
        .context("missing cost relations")?;
    let edges = input.cfg_edge.len();
    let paths = input
        .child_path
        .len()
        .saturating_add(input.path_is_var.len());
    let path_cells = paths
        .saturating_mul(edges)
        .saturating_add(input.subset_base.len());
    let loan_cells = facts
        .region_inference_context
        .constraint_sccs()
        .num_sccs()
        .saturating_mul(facts.borrow_set.location_map().len());
    let uses = counts.0.into_iter().max().unwrap_or(0);
    let text = tcx
        .sess
        .source_map()
        .span_to_snippet(body.span)
        .map_err(|_| anyhow::anyhow!("body rows"))?;
    let rows = text.split_terminator('\n').count();
    let locals = body.local_decls.len() - 1;
    let carriers = body.local_decls.iter().filter(|d| d.ty.is_ref()).count();
    let mut bases = body
        .local_decls
        .iter()
        .skip(body.arg_count + 1)
        .filter(|d| d.is_user_variable() && matches!(d.ty.kind(),ty::Ref(_,_,m) if m.is_mut()))
        .count();
    // Count extra mutable links by reading the assignments at
    // the actual issue sites. Named bases are counted above.
    let mut middle = 0usize;
    let mut issues = 0usize;
    let temporary =
        |l: mir::Local| l.index() > body.arg_count && !body.local_decls[l].is_user_variable();
    for (at, _) in facts.borrow_set.location_map().iter() {
        let step = body[at.block]
            .statements
            .get(at.statement_index)
            .context("no issuing statement")?;
        let mir::StatementKind::Assign(pair) = &step.kind else {
            bail!("loan without assignment")
        };
        ensure!(
            matches!(pair.1, mir::Rvalue::Ref(..)),
            "loan without a borrow"
        );
        issues = issues.saturating_add(1);
        if let mir::Rvalue::Ref(
            _,
            mir::BorrowKind::Mut {
                kind: mir::MutBorrowKind::Default,
            },
            p,
        ) = pair.1
        {
            if matches!(&p.projection[..], [mir::PlaceElem::Deref])
                && temporary(p.local)
                && temporary(pair.0.local)
            {
                middle = middle.saturating_add(1);
            }
        }
    }
    // Count every issuing assignment above, including generated
    // borrows. A shared pointer transfer without an issue adds
    // a carrier, but contributes no new loan to a result set.
    let mut joins = false;
    for block in body.basic_blocks.iter() {
        if let mir::TerminatorKind::Call {
            args, destination, ..
        } = &block.terminator().kind
        {
            if body.local_decls[destination.local].ty.is_ref() {
                let inputs = args
                    .iter()
                    .filter(|a| a.node.ty(&body.local_decls, tcx).is_ref());
                joins |= inputs.count() >= 2;
            }
        }
    }
    let witnesses = if joins {
        locations
            .max(rows)
            .saturating_mul(carriers)
            .saturating_mul(issues)
    } else {
        0
    };
    // Count the definitions of each carrier, including entry.
    // The grid already pays for the first of these. This charge
    // is independent of which definitions any one path visits.
    let mut writes = vec![0usize; body.local_decls.len()];
    for step in body.basic_blocks.iter().flat_map(|b| &b.statements) {
        let mir::StatementKind::Assign(pair) = &step.kind else {
            continue;
        };
        if pair.0.projection.is_empty() {
            let count = &mut writes[pair.0.local.index()];
            *count = count.saturating_add(1);
        }
    }
    for block in body.basic_blocks.iter() {
        if let mir::TerminatorKind::Call { destination, .. } = &block.terminator().kind {
            if destination.projection.is_empty() {
                let count = &mut writes[destination.local.index()];
                *count = count.saturating_add(1);
            }
        }
    }
    // Even an early bound is accountable. On that path the MIR
    // reader returns no Program. Recover the public declarations
    // from the surviving debug places and the checked source list.
    let source = record
        .written
        .as_ref()
        .ok()
        .context("missing source inventory")?;
    let mut public = body
        .var_debug_info
        .iter()
        .filter_map(|info| {
            if info.source_info.span.from_expansion() {
                return None;
            }
            let mir::VarDebugInfoContents::Place(p) = info.value else {
                return None;
            };
            Some((info.source_info.span.lo(), p.local, info.name))
        })
        .collect::<Vec<_>>();
    public.sort_by_key(|p| p.0);
    // Count the private declaration from the PlaceMention at
    // this extent. A mutable reference is also a base. There
    // need be no debug entry for it, even if several arms use it.
    let charges = source
        .bindings
        .iter()
        .filter_map(|b| b.subject.map(|s| (s.start, s)))
        .collect::<BTreeMap<_, _>>();
    let mut subjects = BTreeMap::new();
    for step in body.basic_blocks.iter().flat_map(|b| &b.statements) {
        let mir::StatementKind::PlaceMention(p) = &step.kind else {
            continue;
        };
        let Some(l) = p.as_local() else { continue };
        if !temporary(l) {
            continue;
        }
        let Some(at) = locate(step.source_info.span) else {
            continue;
        };
        if charges.get(&at.start) == Some(&at) {
            ensure!(
                subjects.insert(at.start, (at, l)).is_none(),
                "repeated subject"
            );
            if matches!(body.local_decls[l].ty.kind(),ty::Ref(_,_,m) if m.is_mut()) {
                bases = bases.saturating_add(1);
            }
        }
    }
    let mut public = public.into_iter();
    let mut fields = 0usize;
    for root in &source.bindings {
        let local = if let Some(site) = root.subject {
            let (at, local) = subjects
                .remove(&site.start)
                .context("missing charged subject")?;
            ensure!(at == site, "wrong subject extent");
            local
        } else {
            let (_, local, name) = public.next().context("missing charged name")?;
            ensure!(root.name == name.as_str(), "charged different name");
            local
        };
        let ty = body
            .local_decls
            .get(local)
            .context("missing root")?
            .ty
            .peel_refs();
        let mut levels = vec![];
        let mut count = 0;
        if counts.1.contains(&local) {
            let def = ty
                .ty_adt_def()
                .filter(|d| d.is_enum())
                .context("charged non-enum")?;
            count = def.variants().len();
            ensure!(count <= root.members.len(), "missing cases");
            levels.extend((0..count).map(|i| (ty, Some(i))));
        } else {
            levels.push((ty, None));
        }
        while let Some((parent, case)) = levels.pop() {
            let next = super::fields::layer(tcx, parent, false, case);
            count += next.len();
            ensure!(count <= root.members.len(), "family cost understated");
            levels.extend(next.map(|c| (c.ty, None)));
        }
        ensure!(count == root.members.len(), "family cost overstated");
        fields = fields.saturating_add(count);
    }

    ensure!(
        public.next().is_none() && subjects.is_empty(),
        "extra charged name"
    );
    let mut width = bases.saturating_add(middle).saturating_add(fields);
    for (local, decl) in body.local_decls.iter_enumerated() {
        if decl.ty.is_ref() {
            let paid = usize::from(local.index() == 0 || local.index() > body.arg_count);
            width = width.saturating_add(writes[local.index()].saturating_sub(paid));
        }
    }
    let ancestry_width = carriers.saturating_mul(width);
    let height = rows.saturating_add(inline).max(locations);
    if let Some(chain) = program {
        ensure!(
            chain.size
                == lowered::Size {
                    ways,
                    locals,
                    fields,
                    locations,
                    rows,
                    occurrences: uses,
                    path_cells,
                    loan_cells,
                    ancestry_width,
                    witnesses,
                },
            "MIR cost differs"
        );
    }
    let a = height
        .saturating_mul(locals.saturating_add(fields).max(1))
        .saturating_mul(ways);
    let b = usize::max(uses, locations)
        .saturating_mul(uses)
        .saturating_mul(ways);
    let path_cells = path_cells.saturating_mul(ways);
    let loan_cells = loan_cells.saturating_mul(ways);
    let ancestry_cells = ancestry_width.saturating_mul(height).saturating_mul(ways);
    let witnesses = witnesses.saturating_mul(ways);
    Ok(if a > 1_200_000 {
        Decision::TooLarge {
            dimension: "grid",
            measured: a,
            limit: 1_200_000,
        }
    } else if b > 1_200_000 {
        Decision::TooLarge {
            dimension: "uses",
            measured: b,
            limit: 1_200_000,
        }
    } else if path_cells > 400_000_000 {
        Decision::TooLarge {
            dimension: "paths",
            measured: path_cells,
            limit: 400_000_000,
        }
    } else if loan_cells > 1_200_000 {
        Decision::TooLarge {
            dimension: "loans",
            measured: loan_cells,
            limit: 1_200_000,
        }
    } else if witnesses > 1_200_000 {
        Decision::TooLarge {
            dimension: "witnesses",
            measured: witnesses,
            limit: 1_200_000,
        }
    } else if ancestry_cells > 1_200_000 {
        Decision::TooLarge {
            dimension: "ancestry",
            measured: ancestry_cells,
            limit: 1_200_000,
        }
    } else {
        Decision::Inside
    })
}

// An oversized type can stop the source walk before it reaches a
// local in MIR. Find the charged type again at its signature, pattern,
// expression or the signature of a callee. Use the MIR type reader.
struct Witness<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    file: &'a File,
    locate: &'a dyn Fn(Span) -> Option<Site>,
    types: &'tcx ty::TypeckResults<'tcx>,
    at: Option<Site>,
    why: Reason,
    found: bool,
}

impl<'tcx> Witness<'_, 'tcx> {
    fn examine(&mut self, t: Ty<'tcx>, span: Span) {
        if self.found || (self.locate)(span.source_callsite()) != self.at {
            return;
        }
        if let Err((reason, _)) = lowered::classify(self.tcx, self.file, t, span) {
            self.found = reason == self.why;
        }
    }

    fn signature(&mut self, id: rustc_hir::def_id::DefId, call: Option<Span>) {
        use rustc_hir::{ImplItemKind, Node};
        if !id.is_local() || !matches!(self.tcx.def_kind(id), DefKind::Fn | DefKind::AssocFn) {
            return;
        }
        let local = id.expect_local();
        let sig = match self.tcx.hir_node_by_def_id(local) {
            Node::Item(item) => {
                let ItemKind::Fn { sig, .. } = item.kind else {
                    return;
                };
                sig
            }
            Node::ImplItem(item) => {
                let ImplItemKind::Fn(sig, _) = item.kind else {
                    return;
                };
                let parent = self.tcx.local_parent(local);
                let Node::Item(owner) = self.tcx.hir_node_by_def_id(parent) else {
                    return;
                };
                let ItemKind::Impl(imp) = owner.kind else {
                    return;
                };
                if imp.of_trait.is_some() {
                    return;
                }
                let ty = self
                    .tcx
                    .type_of(parent)
                    .instantiate_identity()
                    .skip_norm_wip();
                self.examine(ty, call.unwrap_or(imp.self_ty.span));
                sig
            }
            _ => return,
        };
        let g = self.tcx.generics_of(id);
        if (0..g.count()).any(|i| {
            !matches!(
                g.param_at(i, self.tcx).kind,
                ty::GenericParamDefKind::Lifetime
            )
        }) {
            return;
        }
        let bound = self
            .tcx
            .fn_sig(id)
            .instantiate_identity()
            .skip_norm_wip()
            .skip_binder();
        for (&t, syntax) in bound.inputs().iter().zip(sig.decl.inputs) {
            self.examine(t, call.unwrap_or(syntax.span));
        }
        self.examine(bound.output(), call.unwrap_or(sig.decl.output.span()));
    }
}

impl<'tcx> HirVisitor<'tcx> for Witness<'_, 'tcx> {
    fn visit_expr(&mut self, e: &'tcx rustc_hir::Expr<'tcx>) {
        if let Some(t) = self.types.expr_ty_opt(e) {
            self.examine(t, e.span);
            if let ty::FnDef(id, _) = *t.kind() {
                self.signature(id, Some(e.span));
            } else if matches!(e.kind, rustc_hir::ExprKind::MethodCall(..)) {
                if let Some(id) = self.types.type_dependent_def_id(e.hir_id) {
                    self.signature(id, Some(e.span));
                }
            }
        }
        if !self.found {
            intravisit::walk_expr(self, e);
        }
    }
    fn visit_pat(&mut self, p: &'tcx rustc_hir::Pat<'tcx>) {
        if let Some(t) = self.types.node_type_opt(p.hir_id) {
            self.examine(t, p.span);
        }
        if !self.found {
            intravisit::walk_pat(self, p);
        }
    }
}

fn types(
    tcx: TyCtxt<'_>,
    file: &File,
    r: &Record,
    measured: usize,
    limit: usize,
    locate: &dyn Fn(Span) -> Option<Site>,
) -> Result<()> {
    ensure!(
        measured > limit && matches!(limit, 512 | 4096),
        "type bound"
    );
    let mut w = Witness {
        tcx,
        file,
        locate,
        types: tcx.typeck(r.def),
        at: r.written.as_ref().err().and_then(|e| e.site),
        why: Reason::TypeLimit(measured, limit),
        found: false,
    };
    w.signature(r.def.to_def_id(), None);
    if !w.found {
        w.visit_body(tcx.hir_body_owned_by(r.def));
    }
    ensure!(w.found, "missing witness for type size");
    Ok(())
}

pub(super) fn inspect(
    tcx: TyCtxt<'_>,
    file: &File,
    r: &Record,
    locate: &dyn Fn(Span) -> Option<Site>,
) -> Result<()> {
    let expected =
        match (&r.written, &r.lowered) {
            (Err(e), _) => {
                match e.reason {
                    Reason::MissingSource => Decision::Unchecked,
                    Reason::Budget {
                        dimension,
                        measured,
                        limit,
                        ..
                    } => {
                        let extent = routes::Extent::of(tcx, r);
                        ensure!(
                            extent.excess() == Some(e.reason)
                                && e.site == locate(tcx.hir_body_owned_by(r.def).value.span),
                            "unwitnessed source bound"
                        );
                        Decision::TooLarge {
                            dimension,
                            measured,
                            limit,
                        }
                    }
                    Reason::PatternLimit(measured) => {
                        use rustc_hir::{ExprKind as E, Node, PatKind as P};
                        let owner = rustc_hir::OwnerId { def_id: r.def };
                        ensure!(
                            measured > 8
                                && e.site.is_some()
                                && tcx.hir_owner_nodes(owner).nodes.iter().any(|n| {
                                    let Node::Expr(expr) = n.node else {
                                        return false;
                                    };
                                    if expr.span.from_expansion()
                                        || tcx.hir_enclosing_body_owner(expr.hir_id) != r.def
                                        || locate(expr.span) != e.site
                                    {
                                        return false;
                                    }
                                    // The leaf count of a disjunction tree
                                    // is one plus the sum of its excess degrees.
                                    let size = |p: &rustc_hir::Pat<'_>| {
                                        let mut leaves = 1;
                                        p.walk_always(|q| {
                                            if let P::Or(xs) = q.kind {
                                                leaves += xs.len() - 1;
                                            }
                                        });
                                        leaves
                                    };
                                    match expr.kind {
                                        E::Match(_, arms, rustc_hir::MatchSource::Normal) => {
                                            arms.iter().map(|a| size(a.pat)).sum::<usize>()
                                                == measured
                                        }
                                        E::If(cond, ..) => {
                                            matches!(cond.kind,E::Let(l) if size(l.pat)+1==measured)
                                        }
                                        _ => false,
                                    }
                                }),
                            "unwitnessed pattern limit"
                        );
                        Decision::TooLarge {
                            dimension: "patterns",
                            measured,
                            limit: 8,
                        }
                    }
                    Reason::ArmLimit(measured) => {
                        use rustc_hir::{ExprKind as E, Node};
                        let owner = rustc_hir::OwnerId { def_id: r.def };
                        ensure!(measured>8 && e.site.is_some() &&
                    tcx.hir_owner_nodes(owner).nodes.iter().any(|n| {
                        let Node::Expr(expr) = n.node else { return false };
                        matches!(expr.kind, E::Match(_,arms,rustc_hir::MatchSource::Normal)
                            if arms.len()==measured && !expr.span.from_expansion()
                            && tcx.hir_enclosing_body_owner(expr.hir_id)==r.def
                            && locate(expr.span)==e.site)
                    }),"unwitnessed arm bound");
                        Decision::TooLarge {
                            dimension: "lanes",
                            measured,
                            limit: 8,
                        }
                    }
                    // The source visitor checks both tokens at this site.
                    Reason::MembersLimit(measured) => {
                        let limit = history::Member::BYTES;
                        ensure!(measured > limit, "member list within limit");
                        Decision::TooLarge {
                            dimension: "members",
                            measured,
                            limit,
                        }
                    }
                    Reason::SelectionLimit(measured) => {
                        let limit = history::Selection::MAX_BYTES;
                        ensure!(measured > limit, "field name within limit");
                        Decision::TooLarge {
                            dimension: "field",
                            measured,
                            limit,
                        }
                    }
                    Reason::TypeLimit(measured, limit) => {
                        types(tcx, file, r, measured, limit, locate)?;
                        Decision::TooLarge {
                            dimension: "type",
                            measured,
                            limit,
                        }
                    }
                    _ => Decision::Outside,
                }
            }
            (Ok(f), Err(e)) if matches!(e.reason, Reason::Budget{ways,..}if ways==f.ways) => {
                let Reason::Budget {
                    ways,
                    dimension,
                    measured,
                    limit,
                } = e.reason
                else {
                    unreachable!()
                };
                let extent = routes::Extent::of(tcx, r);
                ensure!(
                    extent.excess().is_none() && extent.ways == ways && ways > 1,
                    "unexpected early MIR bound"
                );
                let exact = machine(tcx, r, locate, None, ways, 0)?;
                ensure!(
                    exact
                        == Decision::TooLarge {
                            dimension,
                            measured,
                            limit
                        },
                    "wrong early MIR bound"
                );
                exact
            }
            (Ok(_), Err(_)) => Decision::Unchecked,
            (Ok(f), Ok(chain)) => {
                let cost = Rows::measure(f);
                ensure!(cost.inline == f.inline, "different number of inline edits");
                let row = cost.busiest();
                ensure!(row == f.busiest, "different number of transfers");
                let extent = routes::Extent::of(tcx, r);
                ensure!(
                    extent.excess().is_none() && extent.ways == f.ways,
                    "missing source bound"
                );
                let same = extent.ways == chain.normal.len()
                    && f.parameters == chain.parameters
                    && f.interfaces == chain.interfaces
                    && f.result == chain.result
                    && f.bindings.len() == chain.roots.len()
                    && chain
                        .roots
                        .iter()
                        .zip(&f.bindings)
                        .enumerate()
                        .all(|(i, (d, b))| {
                            d.token == b.token
                                && d.name == b.name
                                && d.ty == b.ty
                                && d.members == b.members
                                && d.mutable == b.mutable
                                && if i >= f.parameters {
                                    d.local > f.parameters
                                } else {
                                    d.local == 1 + i
                                }
                        });
                if !same {
                    Decision::Unchecked
                } else if let Some((line, transfers)) = row.filter(|(_, n)| *n > 16) {
                    Decision::Crowded {
                        line,
                        transfers,
                        limit: 16,
                    }
                } else {
                    machine(tcx, r, locate, Some(chain), extent.ways, cost.inline)?
                }
            }
        };
    ensure!(
        r.decision == expected,
        "classification disagrees with operands or limits"
    );
    Ok(())
}
