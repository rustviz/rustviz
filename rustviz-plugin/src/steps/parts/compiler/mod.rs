//! Read the checking body without the source proposal. In this
//! class the three instructions of a let are consecutive. A mention
//! belongs to the pattern's scrutinee, never to a whole-value read.
mod loans;
mod places;
mod runtime;

use super::*;
use crate::steps::lowered;
use anyhow::{bail, ensure, Context, Result};
use rustc_borrowck::consumers::BodyWithBorrowckFacts as Facts;
use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
use rustc_middle::{
    mir::{
        self, Body, Local, Location, Operand, ProjectionElem, Rvalue, StatementKind as S,
        TerminatorKind as T,
    },
    ty::{self, Ty},
};
use rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts;
use std::collections::{BTreeSet, VecDeque};

#[derive(Serialize)]
pub(in crate::steps) struct Program {
    pub input: Function,
    pub roots: Vec<usize>,
    pub locations: usize,
    pub size: lowered::Size,
    #[serde(skip)]
    path: Vec<Location>,
    // Path indices. Statement cuts start immediately before the
    // next let's first instruction, or the implicit unit assignment.
    assignments: Vec<usize>,
    cuts: Vec<usize>,
}

impl Program {
    pub(super) fn agrees(&self, f: &Function) -> bool {
        &self.input == f
    }

    fn slot(&self, local: Local) -> Result<Slot> {
        self.roots
            .iter()
            .position(|&l| l == local.index())
            .context("unknown debug root")
    }
}

#[derive(Serialize)]
pub(in crate::steps) struct Proof {
    pub observed: History,
    pub drops: Vec<runtime::Physical>,
    pub issues: Vec<loans::Issue>,
}

fn symbol(file: &File, token: Site, name: rustc_span::Symbol) -> Name {
    Name {
        token,
        symbol: name.to_string(),
        spelling: file.snippet(token).into(),
    }
}

fn product<'tcx>(tcx: TyCtxt<'tcx>, file: &File, ty: Ty<'tcx>) -> Result<Product> {
    let ty::Adt(adt, args) = *ty.kind() else {
        bail!("parameter type")
    };
    let def = adt.did();
    ensure!(
        def.is_local() && adt.is_struct() && args.is_empty() && !adt.has_dtor(tcx),
        "product"
    );
    let declared = |id| -> Result<Name> {
        let span = tcx.def_ident_span(id).context("missing field span")?;
        Ok(symbol(
            file,
            file.site(span).context("field outside file")?,
            tcx.item_name(id),
        ))
    };
    let fields = &adt.non_enum_variant().fields;
    ensure!(fields.len() == 2, "arity");
    let mut names = vec![];
    for field in fields {
        ensure!(
            leaf(tcx, field.ty(tcx, args))? == Type::String,
            "field type"
        );
        names.push(declared(field.did)?);
    }
    Ok(Product {
        definition: def.index.as_u32(),
        title: title(tcx, def),
        name: declared(def)?,
        fields: names,
    })
}

fn leaf<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>) -> Result<Type> {
    let (inner, kind) = match *ty.kind() {
        ty::Ref(_, t, mir::Mutability::Not) => (t, Type::Shared),
        _ => (ty, Type::String),
    };
    ensure!(
        inner
            .ty_adt_def()
            .is_some_and(|a| tcx.is_lang_item(a.did(), rustc_hir::LangItem::String)),
        "expected String"
    );
    Ok(kind)
}

// Follow actual terminator successors. Unwind subgraphs cannot
// supply operands, enter the ordinary walk or contain a cycle.
fn walk(b: &Body<'_>) -> Result<Vec<Location>> {
    let order = b.basic_blocks.reverse_postorder();
    ensure!(order.len() == b.basic_blocks.len(), "detached block");
    let mut path = vec![];
    let mut seen = BTreeSet::new();
    let mut expecting = Some(mir::START_BLOCK);
    for &bb in order {
        let block = &b[bb];
        let end = block.terminator();
        ensure!(
            seen.insert(bb) && end.successors().all(|x| !seen.contains(&x)),
            "cycle"
        );
        let cold = block.is_cleanup;
        if cold {
            ensure!(block.statements.is_empty(), "unexpected cleanup statement");
        } else {
            ensure!(expecting.take() == Some(bb), "ordinary successor");
            path.extend(
                (0..=block.statements.len()).map(|statement_index| Location {
                    block: bb,
                    statement_index,
                }),
            );
        }
        let next = match end.kind {
            T::Goto { target } => target,
            T::Drop {
                place,
                target,
                replace: false,
                drop: None,
                async_fut: None,
                ..
            } if place.projection.is_empty() => target,
            T::Return if !cold => continue,
            T::UnwindResume | T::UnwindTerminate(_) if cold => continue,
            _ => bail!("unexpected terminator"),
        };
        ensure!(b[next].is_cleanup == cold, "cleanup successor");
        if let Some(mir::UnwindAction::Cleanup(to)) = end.unwind() {
            ensure!(!cold && b[*to].is_cleanup, "wrong unwind");
        }
        if !cold {
            expecting = Some(next);
        }
    }
    ensure!(expecting.is_none(), "no return");
    Ok(path)
}

fn tokens(file: &File, s: Site) -> Result<Vec<Site>> {
    let mut at = s.start;
    let mut list = vec![];
    for t in tokenize(file.snippet(s), FrontmatterAllowed::No) {
        let end = at + t.len as usize;
        if !matches!(
            t.kind,
            K::Whitespace
                | K::LineComment { .. }
                | K::BlockComment { .. }
                | K::OpenParen
                | K::CloseParen
        ) {
            list.push(file.range(at, end).context("token")?);
        }
        at = end;
    }
    Ok(list)
}

fn statements(file: &File, block: Site) -> Result<(VecDeque<Site>, Vec<Break>)> {
    let mut starts = vec![];
    let mut breaks: Vec<Break> = vec![];
    let mut at = block.start + 1;
    let body = &file.text[at..block.end - 1];
    let mut pending = None;
    for t in tokenize(body, FrontmatterAllowed::No) {
        let end = at + t.len as usize;
        match (pending, t.kind) {
            (None, K::Whitespace) => {
                for (j, _) in file.text[at..end].match_indices('\n') {
                    let row = file.range(at + j, at + j + 1).context("newline")?.first + 1;
                    let after = starts.len();
                    if let Some(b) = breaks
                        .last_mut()
                        .filter(|b| b.after == after && b.last + 1 == row)
                    {
                        b.last = row;
                    } else {
                        breaks.push(Break {
                            first: row,
                            last: row,
                            before_brace: None,
                            after,
                        });
                    }
                }
            }
            (None, K::LineComment { .. } | K::BlockComment { .. } | K::Semi) => {}
            (None, K::Ident) if &file.text[at..end] == "let" => pending = Some(at),
            (Some(first), K::Semi) => {
                starts.push(file.range(first, end).context("let extent")?);
                pending = None;
            }
            (Some(_), _) => {}
            _ => bail!("between assignments"),
        }
        at = end;
    }
    ensure!(pending.is_none(), "missing semicolon");
    if starts.is_empty() && breaks.is_empty() {
        let close = file.range(at, at + 1).context("closing token")?;
        ensure!(file.snippet(close) == "}", "missing brace");
        breaks.push(Break {
            first: close.first,
            last: close.last,
            after: 0,
            before_brace: Some(close.start),
        });
    }
    Ok((starts.into(), breaks))
}

fn projection<'tcx>(tcx: TyCtxt<'tcx>, b: &Body<'tcx>, p: mir::Place<'tcx>) -> Result<usize> {
    let [ProjectionElem::Field(i, field)] = p.projection.as_ref() else {
        bail!("field place")
    };
    let ty::Adt(d, args) = *b.local_decls[p.local].ty.kind() else {
        bail!("field base")
    };
    ensure!(
        p.local.index() == 1
            && d.is_struct()
            && d.non_enum_variant().fields[*i].ty(tcx, args) == *field,
        "field type"
    );
    Ok(i.index())
}

pub(super) fn read(tcx: TyCtxt<'_>, file: &File, def: LocalDefId) -> Result<Program> {
    let facts = get_body_with_borrowck_facts(tcx, def);
    let b = &facts.body;
    ensure!(
        b.arg_count == 1 && b.return_ty().is_unit() && b.coroutine.is_none(),
        "signature"
    );
    let product = product(tcx, file, b.local_decls[Local::from_usize(1)].ty)?;
    let env = ty::TypingEnv::post_analysis(tcx, def);
    let mut vars = vec![];
    for info in &b.var_debug_info {
        let mir::VarDebugInfoContents::Place(p) = info.value else {
            bail!("no root")
        };
        ensure!(
            info.composite.is_none() && p.projection.is_empty(),
            "projected debug binding"
        );
        let decl = &b.local_decls[p.local];
        let mir::LocalInfo::User(mir::BindingForm::Var(form)) = decl.local_info() else {
            bail!("unnamed local")
        };
        let mutable = decl.mutability.is_mut();
        ensure!(
            matches!(form.binding_mode,rustc_hir::BindingMode(rustc_hir::ByRef::No,m) if m.is_mut()==mutable),
            "binding mode"
        );
        let ty = if p.local.index() == 1 {
            Type::Product(product.definition)
        } else {
            leaf(tcx, decl.ty)?
        };
        let erased = tcx.erase_and_anonymize_regions(decl.ty);
        ensure!(
            tcx.type_is_copy_modulo_regions(env, erased) == (ty == Type::Shared)
                && erased.needs_drop(tcx, env) == (ty != Type::Shared),
            "Copy or drop"
        );
        let token = file
            .binding(info.source_info.span, info.name)
            .map_err(|_| anyhow::anyhow!("debug token"))?;
        vars.push((
            p.local.index(),
            Binding {
                name: symbol(file, token, info.name),
                ty,
                mutable,
            },
        ));
    }
    vars.sort_by_key(|(_, v)| v.name.token.start);
    let (roots, bindings): (Vec<_>, Vec<_>) = vars.into_iter().unzip();
    ensure!(
        roots.first() == Some(&1)
            && roots
                .iter()
                .copied()
                .collect::<BTreeSet<_>>()
                .into_iter()
                .eq(1..b.local_decls.len())
            && roots.len() + 1 == b.local_decls.len(),
        "debug root bijection"
    );
    let path = walk(b)?;
    let locs: Vec<_> = path
        .iter()
        .enumerate()
        .filter_map(|(i, &loc)| {
            b[loc.block]
                .statements
                .get(loc.statement_index)
                .map(|s| (i, s))
        })
        .collect();
    let mut iter = locs.iter().copied();
    let mut assignments = vec![];
    let mut cuts = vec![];
    let mut statements_seen = vec![];
    for slot in 1..roots.len() {
        let (first, start) = iter.next().context("start of let")?;
        cuts.push(first);
        let (base_span, live) = if let S::PlaceMention(p) = &start.kind {
            ensure!(p.local.index() == 1 && p.projection.is_empty(), "mention");
            (
                Some(start.source_info.span),
                iter.next().context("storage")?.1,
            )
        } else {
            (None, start)
        };
        let S::StorageLive(local) = live.kind else {
            bail!("StorageLive")
        };
        ensure!(local.index() == roots[slot], "storage order");
        let (index, store) = iter.next().context("missing assignment")?;
        assignments.push(index);
        let S::Assign(a) = &store.kind else {
            bail!("missing value")
        };
        ensure!(a.0.as_local() == Some(local), "destination");
        let (mode, from) = match a.1 {
            Rvalue::Use(Operand::Move(p)) => (Mode::Move, Place::Field(projection(tcx, b, p)?)),
            Rvalue::Ref(_, mir::BorrowKind::Shared, p) => {
                (Mode::Borrow, Place::Field(projection(tcx, b, p)?))
            }
            Rvalue::Use(Operand::Copy(p)) if p.projection.is_empty() => {
                let src = roots[..slot]
                    .iter()
                    .position(|&l| l == p.local.index())
                    .context("copy from a future binding")?;
                ensure!(bindings[src].ty == Type::Shared, "copy type");
                (Mode::Copy, Place::Root(src))
            }
            _ => bail!("assignment source"),
        };
        let extent = file
            .site(base_span.unwrap_or(store.source_info.span))
            .context("operand span")?;
        let ids = tokens(file, extent)?;
        let (base, selector) = match (base_span, mode, ids.as_slice()) {
            (Some(_), Mode::Move, [base]) => {
                let binding = bindings[slot].name.token;
                ensure!(
                    file.site(store.source_info.span) == Some(binding),
                    "pattern binding"
                );
                (*base, Some(binding))
            }
            (None, Mode::Move, [base, dot, f]) if file.snippet(*dot) == "." => (*base, Some(*f)),
            (None, Mode::Borrow, [amp, base, dot, f])
                if file.snippet(*amp) == "&" && file.snippet(*dot) == "." =>
            {
                (*base, Some(*f))
            }
            (None, Mode::Copy, [base]) => (*base, None),
            _ => bail!("operand tokens"),
        };
        let pattern = base_span.is_some();
        if !pattern {
            let (_, s) = iter.next().context("inspection")?;
            ensure!(
                matches!(&s.kind,S::FakeRead(a) if matches!(a.0,mir::FakeReadCause::ForLet(None)) && a.1.as_local()==Some(local)),
                "let inspection"
            );
        }
        let row = if pattern {
            base.last
        } else {
            selector.unwrap_or(base).last
        };
        statements_seen.push((mode, from, base, selector, pattern, row, extent));
    }
    let (last, unit) = iter.next().context("unit")?;
    cuts.push(last);
    ensure!(
        matches!(&unit.kind,S::Assign(a) if a.0.as_local()==Some(mir::RETURN_PLACE)
        && matches!(&a.1,Rvalue::Use(Operand::Constant(c)) if c.const_.ty().is_unit())),
        "unit return"
    );
    let block = file.site(unit.source_info.span).context("block span")?;
    ensure!(
        file.snippet(block).starts_with('{') && file.snippet(block).ends_with('}'),
        "body braces"
    );
    let (mut limits, breaks) = statements(file, block)?;
    ensure!(limits.len() == statements_seen.len(), "let count");
    let mut lets = vec![];
    for (mode, from, base, selector, pattern, row, extent) in statements_seen {
        let statement = limits.pop_front().context("let extent")?;
        ensure!(
            statement.start <= extent.start && extent.end < statement.end,
            "operand outside let"
        );
        lets.push(Let {
            statement,
            mode,
            from,
            base,
            selector,
            pattern,
            row,
            inspection: extent.last,
        });
    }
    for &l in roots[1..].iter().rev() {
        ensure!(
            matches!(iter.next().map(|(_,s)|&s.kind),Some(S::StorageDead(x)) if x.index()==l),
            "storage order at exit"
        );
    }
    ensure!(iter.next().is_none(), "extra instructions");
    let input = Function {
        product,
        block,
        bindings,
        statements: lets,
        breaks,
    };
    let rows = file.site(b.span).context("MIR span")?;
    let (size, _) = lowered::size(tcx, facts, rows.last - rows.first + 1)
        .map_err(|_| anyhow::anyhow!("size"))?;
    let locations = b
        .basic_blocks
        .iter()
        .map(|bb| bb.statements.len() + 1)
        .sum();
    Ok(Program {
        input,
        roots,
        locations,
        size,
        path,
        assignments,
        cuts,
    })
}

pub(super) fn check(
    tcx: TyCtxt<'_>,
    def: LocalDefId,
    p: &Program,
    proposed: &History,
) -> Result<Proof> {
    let facts = get_body_with_borrowck_facts(tcx, def);
    let evidence = loans::read(tcx, facts, p)?;
    let (owners, gaps) = places::check(tcx, &facts.body, p, &evidence)?;
    let (closes, drops) = runtime::closes(tcx, &facts.body, p, &owners)?;
    let observed = History {
        receipts: evidence.receipts,
        owners,
        loans: evidence.loans,
        gaps,
        closes,
    };
    ensure!(observed.receipts == proposed.receipts, "receipts");
    ensure!(observed.owners == proposed.owners, "partition of Strings");
    ensure!(observed.loans == proposed.loans, "borrow trees");
    ensure!(observed.gaps == proposed.gaps, "edits and reasons");
    ensure!(observed.closes == proposed.closes, "ordered closes");
    Ok(Proof {
        observed,
        drops,
        issues: evidence.issues,
    })
}
