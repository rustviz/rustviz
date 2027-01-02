//! An exclusion on grounds of size needs a witness too. Count the
//! source units in the finished expression tree, and build the MIR
//! bounds from the body and input relations at publication.
use super::*;
use crate::steps::{
    history::BorrowKind,
    lowered::{self, Program},
    written::{Action, Expr, Form, Scope},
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
                Action::Let { value: None, .. } => {}
            }
        }
        if let Some(e) = &b.tail {
            self.term(e, arithmetic);
        }
    }

    fn term(&mut self, e: &Expr, arithmetic: bool) {
        match &e.form {
            Form::Mention { source, body, .. } => {
                self.add(source.token.first, 1);
                self.term(body, false);
            }
            Form::Choose {
                test,
                negated,
                arms,
                ..
            } => {
                self.add(negated.unwrap_or(test.site).first, 1);
                self.term(test, false);
                for a in arms {
                    if let Some(b) = &a.body {
                        self.term(b, false)
                    }
                }
                self.add(e.ungrouped.last, 1);
            }
            Form::Read(p) if !arithmetic || self.exposed.contains(&p.slot) => {
                self.add(p.token.first, 1)
            }
            Form::FieldAddress { source: p, .. } | Form::Load(p) | Form::Share(p) => {
                self.add(p.token.first, 1)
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
            } => {
                self.add(source.token.first, 1);
                if !access.through
                    && access.kind == BorrowKind::Mutable
                    && !forward.is_some_and(|f| f.kind == BorrowKind::Reserved)
                {
                    self.exposed.insert(source.slot);
                }
            }
            Form::Read(_) | Form::Literal(_) => {}
            Form::Block(b) => self.block(b, arithmetic),
            Form::Assign { target, value, .. } | Form::Update { target, value, .. } => {
                if target.through {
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
                self.add(e.site.last, args.len());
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

struct Uses(Vec<usize>);

impl<'tcx> Visitor<'tcx> for Uses {
    fn visit_local(&mut self, local: mir::Local, _: PlaceContext, _: mir::Location) {
        let n = &mut self.0[local.index()];
        *n = n.saturating_add(1);
    }
}

fn machine(
    tcx: TyCtxt<'_>,
    record: &Record,
    names: usize,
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
    let mut counts = Uses(vec![0; body.local_decls.len()]);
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
    // Start at the receiving local of each actual issuing assignment.
    let n = body.local_decls.len();
    let mut starts = vec![0usize; n];
    let mut links = vec![0usize; n];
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
        let dst = pair.0.local.index();
        starts[dst] = starts[dst].saturating_add(1);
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
                links[dst] = links[dst].saturating_add(1);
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
    // Count the incoming definitions of each reference, including
    // parameters. Then search backwards from each possible holder,
    // regardless of which walk supplies its value.
    let mut predecessors = vec![Vec::new(); n];
    let mut writes = vec![0usize; n];
    let local_ref = |p: mir::Place<'_>| {
        (p.projection.is_empty() && body.local_decls[p.local].ty.is_ref())
            .then_some(p.local.index())
    };
    for step in body.basic_blocks.iter().flat_map(|b| &b.statements) {
        let mir::StatementKind::Assign(pair) = &step.kind else {
            continue;
        };
        let Some(k) = local_ref(pair.0) else { continue };
        writes[k] = writes[k].saturating_add(1);
        match &pair.1 {
            mir::Rvalue::Ref(_, _, p)
                if matches!(p.projection.first(), Some(mir::PlaceElem::Deref))
                    && body.local_decls[p.local].ty.is_ref() =>
            {
                predecessors[k].push(p.local.index())
            }
            mir::Rvalue::Use(mir::Operand::Copy(p) | mir::Operand::Move(p)) => {
                predecessors[k].extend(local_ref(*p))
            }
            _ => {}
        }
    }
    for block in body.basic_blocks.iter() {
        if let mir::TerminatorKind::Call {
            destination, args, ..
        } = &block.terminator().kind
        {
            if let Some(k) = local_ref(*destination) {
                writes[k] = writes[k].saturating_add(1);
                for arg in args {
                    if let mir::Operand::Copy(p) | mir::Operand::Move(p) = arg.node {
                        predecessors[k].extend(local_ref(p));
                    }
                }
            }
        }
    }
    for (local, decl) in body.local_decls.iter_enumerated() {
        let k = local.index();
        if k > body.arg_count
            && decl.is_user_variable()
            && matches!(decl.ty.kind(),ty::Ref(_,_,m) if m.is_mut())
        {
            links[k] = links[k].saturating_add(1);
        }
        let paid = usize::from(k == 0 || k > body.arg_count);
        links[k] = links[k].saturating_add(writes[k].saturating_sub(paid));
    }
    let mut ancestry_width = 0usize;
    let mut pair_width = 0usize;
    if locations.max(rows).saturating_mul(locals) <= 24_000_000 {
        let mut seen = vec![n; n];
        let mut pending = Vec::new();
        for end in 0..n {
            pending.push(end);
            while let Some(origin) = pending.pop() {
                if seen[origin] == end {
                    continue;
                }
                seen[origin] = end;
                pair_width = pair_width.saturating_add(starts[origin]);
                ancestry_width = ancestry_width.saturating_add(links[origin]);
                pending.extend(&predecessors[origin]);
            }
        }
    }
    let subsets = input.subset_base.len();
    let height = rows.saturating_add(inline).max(locations);
    if let Some(chain) = program {
        ensure!(
            chain.size
                == lowered::Size {
                    ways,
                    locals,
                    names,
                    subsets,
                    pair_width,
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
    let a = height.saturating_mul(names.max(1)).saturating_mul(ways);
    let scratch = height.saturating_mul(locals).saturating_mul(ways);
    let b = usize::max(uses, locations).saturating_mul(uses);
    let path_cells = path_cells.saturating_mul(ways);
    let ancestry_cells = rows.saturating_add(inline).saturating_mul(ancestry_width);
    let pairs = height
        .saturating_mul(ways)
        .saturating_mul(usize::max(ancestry_width, pair_width));
    let replay = [loan_cells, ancestry_cells, b]
        .map(|n| n.saturating_mul(ways))
        .into_iter()
        .max()
        .unwrap();
    let over = |dimension, measured, limit| Decision::TooLarge {
        dimension,
        measured,
        limit,
    };
    Ok(if a > 1_200_000 {
        over("grid", a, 1_200_000)
    } else if scratch > 24_000_000 {
        over("scratch", scratch, 24_000_000)
    } else if b > 1_200_000 {
        over("uses", b, 1_200_000)
    } else if path_cells > 400_000_000 {
        over("paths", path_cells, 400_000_000)
    } else if subsets > 4_800_000 {
        over("constraints", subsets, 4_800_000)
    } else if loan_cells > 1_200_000 {
        over("loans", loan_cells, 1_200_000)
    } else if ancestry_cells > 1_200_000 {
        over("ancestry", ancestry_cells, 1_200_000)
    } else if replay > 4_800_000 {
        over("replay", replay, 4_800_000)
    } else if pairs > 96_000_000 {
        over("pairs", pairs, 96_000_000)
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
    let expected = match (&r.written, &r.lowered) {
        (Err(e), _) => match e.reason {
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
            Reason::TypeLimit(measured, limit) => {
                types(tcx, file, r, measured, limit, locate)?;
                Decision::TooLarge {
                    dimension: "type",
                    measured,
                    limit,
                }
            }
            _ => Decision::Outside,
        },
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
            let exact = machine(tcx, r, f.bindings.len(), None, ways, 0)?;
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
                machine(
                    tcx,
                    r,
                    f.bindings.len(),
                    Some(chain),
                    extent.ways,
                    cost.inline,
                )?
            }
        }
    };
    ensure!(
        r.decision == expected,
        "classification disagrees with operands or limits"
    );
    Ok(())
}
