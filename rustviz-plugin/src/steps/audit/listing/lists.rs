//! Recover every invocation directly from rustc, even if a proposed
//! history has lost all its inputs (or the entire construction).
use super::*;
use crate::steps::{
    history::{Action, Constant, Constructor, Element, Initialization, Literal},
    lowered,
    words::Ground,
    Kind,
};
use rustc_hir::{
    self as hir,
    intravisit::{self, Visitor},
    ExprKind as E,
};
use rustc_middle::ty;
use rustc_span::Symbol;

struct Invocations<'tcx> {
    tcx: TyCtxt<'tcx>,
    types: &'tcx ty::TypeckResults<'tcx>,
    sites: Vec<(&'tcx hir::Expr<'tcx>, &'static str)>,
}

impl<'tcx> Visitor<'tcx> for Invocations<'tcx> {
    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
        // Walk even the generated calls. Only one outer conversion
        // per resolved macro arm can license a public receipt.
        if let E::Call(f, _) = e.kind {
            if e.span.from_expansion() {
                let macro_id = e.span.ctxt().outer_expn_data().macro_def_id;
                if macro_id.is_some()
                    && macro_id == self.tcx.get_diagnostic_item(Symbol::intern("vec_macro"))
                {
                    if let ty::FnDef(id, _) = *self.types.expr_ty(f).kind() {
                        for name in [
                            "vec_new",
                            "vec_from_elem",
                            "box_assume_init_into_vec_unsafe",
                        ] {
                            if Some(id) == self.tcx.get_diagnostic_item(Symbol::intern(name)) {
                                self.sites.push((e, name));
                            }
                        }
                    }
                }
            }
        }
        intravisit::walk_expr(self, e);
    }
}

fn count(mut e: &hir::Expr<'_>) -> Option<u128> {
    while let E::Block(b, _) = e.kind {
        e = b.expr?;
    }
    let E::Lit(literal) = e.kind else { return None };
    let rustc_ast::LitKind::Int(n, _) = literal.node else {
        return None;
    };
    Some(n.get())
}

pub(super) fn inspect(
    tcx: TyCtxt<'_>,
    file: &File,
    record: &Record,
    locate: impl Fn(Span) -> Option<Site>,
) -> Result<()> {
    let Some(Ok(proof)) = &record.proof else {
        return Ok(());
    };
    for path in proof.iter() {
        let h = &path.value.observed;
        let mut wanted = BTreeMap::new();
        for event in &h.events {
            if let Action::Build { site, shape, .. } = &event.action {
                if matches!(
                    shape.constructor,
                    Constructor::List | Constructor::EmptyVector | Constructor::Repeat { .. }
                ) {
                    ensure!(wanted.insert(site.start, event).is_none(), "duplicate list");
                }
            }
        }
        let types = tcx.typeck(record.def);
        let mut syntax = Invocations {
            tcx,
            types,
            sites: Vec::new(),
        };
        syntax.visit_body(tcx.hir_body_owned_by(record.def));
        for (e, arm) in syntax.sites {
            let written =
                locate(e.span.ctxt().outer_expn_data().call_site).context("unwritten vector")?;
            if !super::entered(h, written) {
                continue;
            }
            let event = wanted.remove(&written.start).context("missing vector")?;
            let Action::Build {
                site,
                shape,
                fields,
                result,
            } = &event.action
            else {
                unreachable!()
            };
            ensure!(
                *site == written && event.row == written.last,
                "wrong list date"
            );
            let text = fragment(file, written).context("missing invocation")?;
            let mut end = written.start;
            let bang =
                rustc_lexer::tokenize(text, rustc_lexer::FrontmatterAllowed::No).find(|token| {
                    end += token.len as usize;
                    token.kind == rustc_lexer::TokenKind::Bang
                });
            ensure!(
                bang.is_some() && file.range(written.start, end) == Some(shape.head),
                "wrong macro head"
            );
            let classify = |arg: &hir::Expr<'_>| {
                lowered::classify(tcx, file, types.expr_ty(arg), arg.span).ok()
            };
            ensure!(classify(e).as_ref() == Some(result), "wrong vector type");
            let E::Call(_, args) = e.kind else {
                unreachable!()
            };
            let inputs = match (arm, args, &shape.constructor) {
                ("vec_new", [], Constructor::EmptyVector) => args,
                ("box_assume_init_into_vec_unsafe", [inner], Constructor::List) => {
                    let E::Call(_, [_, array]) = inner.kind else {
                        bail!("missing box write")
                    };
                    let E::Array(items) = array.kind else {
                        bail!("missing vector inputs")
                    };
                    ensure!(!items.is_empty(), "empty packed list");
                    items
                }
                (
                    "vec_from_elem",
                    [value, length],
                    Constructor::Repeat {
                        element,
                        initialization,
                    },
                ) => {
                    ensure!(
                        classify(value).as_ref() == Some(element)
                            && types.expr_ty(length) == tcx.types.usize,
                        "wrong repeat types"
                    );
                    let body = crate::steps::vectors::repeat::selected(tcx, types.expr_ty(value))
                        .context("missing repetition method")?;
                    check_loop(tcx, body, *initialization)?;
                    let observed = match &fields.get(1).context("missing length")?.element {
                        Element::Produced(_) => None,
                        Element::Constant {
                            value:
                                Constant {
                                    value:
                                        Literal::Scalar {
                                            ty: Kind::Value(Ground::Usize),
                                            bits,
                                        },
                                    ..
                                },
                            ..
                        } => Some(u128::from_str_radix(bits, 16).context("invalid usize length")?),
                        _ => bail!("unexpected length"),
                    };
                    ensure!(count(length) == observed, "wrong repeat length");
                    args
                }
                _ => bail!("wrong vector arm"),
            };
            ensure!(inputs.len() == fields.len(), "wrong list arity");
            for (i, (arg, c)) in inputs.iter().zip(fields).enumerate() {
                let field = &c.field;
                ensure!(
                    field.index == i
                        && field.name.is_none()
                        && field.label.is_none()
                        && locate(arg.span.source_callsite()) == Some(field.expression),
                    "wrong vector input"
                );
            }
        }
        ensure!(wanted.is_empty(), "extra vector");
    }
    Ok(())
}

// The class in the history comes from the impl's bounds. Look for
// the loop and any test which can bypass it in the actual method.
fn check_loop(
    tcx: TyCtxt<'_>,
    method: rustc_hir::def_id::DefId,
    claimed: Initialization,
) -> Result<()> {
    use rustc_middle::mir::{Operand, TerminatorKind::Call};
    ensure!(tcx.is_mir_available(method), "missing library body");
    let mut loops = 0;
    let mut tests = 0;
    for block in tcx.optimized_mir(method).basic_blocks.iter() {
        let Call {
            func: Operand::Constant(f),
            ..
        } = &block.terminator().kind
        else {
            continue;
        };
        let ty::FnDef(id, _) = *f.const_.ty().kind() else {
            continue;
        };
        if method.krate != id.krate {
            continue;
        }
        if let Some(t) = tcx.trait_of_assoc(id) {
            if tcx.item_name(t).as_str() == "IsZero" && tcx.item_name(id).as_str() == "is_zero" {
                tests += 1;
            }
        } else if let Some(imp) = tcx.inherent_impl_of_assoc(id) {
            let target = tcx.type_of(imp).instantiate_identity().skip_norm_wip();
            if target
                .ty_adt_def()
                .is_some_and(|adt| tcx.is_diagnostic_item(rustc_span::sym::Vec, adt.did()))
                && tcx.item_name(id).as_str() == "extend_with"
            {
                loops += 1;
            }
        }
    }
    ensure!(
        matches!(
            (tests, loops, claimed),
            (0, 1, Initialization::Clone)
                | (1, 1, Initialization::TestZero)
                | (0, 0, Initialization::Fill)
        ),
        "wrong clone policy for selected method"
    );
    Ok(())
}
