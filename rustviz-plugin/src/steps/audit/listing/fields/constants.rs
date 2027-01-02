//! A written Boolean calculation under & can be absent from the
//! outer function only if a constant body does that calculation.
use super::*;
use crate::steps::{
    arithmetic::promoted::{Calculation, Ingredient, Product},
    lowered,
};
use std::collections::HashSet;

pub(super) fn account<'tcx>(
    tcx: TyCtxt<'tcx>,
    file: &File,
    types: &ty::TypeckResults<'tcx>,
    syntax: &Expressions<'tcx>,
    proof: &crate::steps::replay::Proof,
    locate: &dyn Fn(Span) -> Option<Site>,
) -> Result<HashSet<hir::HirId>> {
    let mut checked = HashSet::new();
    if proof.addresses.is_empty() {
        return Ok(checked);
    }
    let mut written = BTreeMap::new();
    for &e in &syntax.0 {
        if !e.span.from_expansion() {
            if let Some(token) = locate(e.span) {
                written.entry(token).or_insert_with(Vec::new).push(e);
            }
        }
    }
    for (site, steps) in &proof.addresses {
        let last = steps.len().checked_sub(1).context("empty promotion")?;
        let item = steps[last].site;
        let [root] = written
            .get(site)
            .context("missing written input")?
            .as_slice()
        else {
            bail!("ambiguous constant")
        };
        let target = match root.kind {
            E::AddrOf(hir::BorrowKind::Ref, hir::Mutability::Not, t) => t,
            E::Block(_, None) => {
                let mut leaf = *root;
                while let E::Block(b, None) = leaf.kind {
                    ensure!(
                        checked.insert(leaf.hir_id) && types.expr_adjustments(leaf).is_empty(),
                        "adjusted constant input"
                    );
                    leaf = b.expr.context("block without terminal value")?;
                }
                ensure!(Some(item) == locate(leaf.span), "wrong promoted tail");
                leaf
            }
            _ if item == *site && steps[last].product.is_some() => *root,
            _ => bail!("no borrow of a constant"),
        };
        let mut stack = vec![(target, Ingredient::Step(last))];
        let mut used = HashSet::new();
        while let Some((e, number)) = stack.pop() {
            let t = types.expr_ty(e);
            let ty = lowered::classify(tcx, file, t, e.span)
                .ok()
                .context("unreadable constant")?;
            ensure!(
                !e.span.from_expansion()
                    && types.expr_adjustments(e).is_empty()
                    && types.type_dependent_def_id(e.hir_id).is_none()
                    && checked.insert(e.hir_id),
                "non-constant ingredient"
            );
            let atom = matches!(e.kind, E::Lit(_))
                || matches!(e.kind,E::Unary(hir::UnOp::Neg,x) if matches!(x.kind,E::Lit(_)));
            let n = match number {
                Ingredient::Token(at) => {
                    ensure!(
                        atom && locate(e.span) == Some(at),
                        "different literal in constant"
                    );
                    continue;
                }
                Ingredient::Step(n) => n,
            };
            let Calculation {
                site,
                product,
                operator,
                kind,
                result,
                args,
            } = steps.get(n).context("missing operation on constants")?;
            ensure!(
                used.insert(n) && locate(e.span) == Some(*site) && *result == ty,
                "wrong constant or result type"
            );
            if let Some(shape) = product {
                ensure!(
                    *operator == Operator::Literal && kind == result,
                    "operator on product"
                );
                let fields = product_fields(types, e, *shape)?;
                ensure!(fields.len() == args.len(), "wrong constant field count");
                stack.extend(fields.into_iter().zip(args.iter().copied()));
                continue;
            }
            let child = |part: &hir::Expr<'tcx>| {
                lowered::scalar(tcx, types.expr_ty(part)).as_ref() == Some(kind)
            };
            use hir::BinOpKind as B;
            use Operator as O;
            let op = match (e.kind, args.as_slice()) {
                (_, [Ingredient::Token(at)])
                    if atom
                        && locate(e.span) == Some(*at)
                        && *kind == ty
                        && *operator == O::Literal =>
                {
                    O::Literal
                }
                (E::Unary(op, arg), [source]) if child(arg) => {
                    stack.push((arg, *source));
                    match op {
                        hir::UnOp::Neg => O::Neg,
                        hir::UnOp::Not => O::Not,
                        _ => bail!("non-scalar operation"),
                    }
                }
                (E::Binary(op, l, r), [a, b]) if child(l) && child(r) => {
                    stack.extend([(r, *b), (l, *a)]);
                    match op.node {
                        B::Add => O::Add,
                        B::Sub => O::Sub,
                        B::Mul => O::Mul,
                        B::Div => O::Div,
                        B::Rem => O::Rem,
                        B::Eq => O::Eq,
                        B::Ne => O::Ne,
                        B::Lt => O::Lt,
                        B::Le => O::Le,
                        B::Gt => O::Gt,
                        B::Ge => O::Ge,
                        _ => bail!("non-scalar operation"),
                    }
                }
                _ => bail!("different operands in constant"),
            };
            ensure!(op == *operator, "different operator in constant");
        }
        ensure!(used.len() == steps.len(), "unclaimed constant operation");
    }
    Ok(checked)
}

// Constructor calls carry a path for the constructor. Record fields
// arrive in source order, the compiler operands in declaration order.
fn product_fields<'tcx>(
    types: &ty::TypeckResults<'tcx>,
    e: &'tcx hir::Expr<'tcx>,
    shape: Product,
) -> Result<Vec<&'tcx hir::Expr<'tcx>>> {
    match (shape, *types.expr_ty(e).kind()) {
        (Product::Tuple, ty::Tuple(elements)) => {
            let E::Tup(fields) = e.kind else {
                bail!("constant without tuple syntax")
            };
            ensure!(fields.len() == elements.len(), "wrong tuple");
            Ok(fields.iter().collect())
        }
        (Product::Variant(id), ty::Adt(d, _)) => {
            let (variant, fields) = match e.kind {
                E::Struct(q, fields, hir::StructTailExpr::None) => {
                    let mut by_number = BTreeMap::new();
                    for f in fields {
                        let i = types.field_index(f.hir_id).index();
                        ensure!(by_number.insert(i, f.expr).is_none(), "duplicate field");
                    }
                    (
                        d.variant_of_res(types.qpath_res(q, e.hir_id)),
                        by_number.into_values().collect::<Vec<_>>(),
                    )
                }
                _ => {
                    let (head, args) = match e.kind {
                        E::Call(f, args) => (f, args),
                        E::Path(_) => (e, &[][..]),
                        _ => bail!("missing constructor"),
                    };
                    let E::Path(ref q) = head.kind else {
                        bail!("computed constructor")
                    };
                    let hir::def::Res::Def(hir::def::DefKind::Ctor(..), ctor) =
                        types.qpath_res(q, head.hir_id)
                    else {
                        bail!("call in a constant")
                    };
                    (
                        d.variant(d.variant_index_with_ctor_id(ctor)),
                        args.iter().collect(),
                    )
                }
            };
            ensure!(
                variant.def_id == id && variant.fields.len() == fields.len(),
                "different constant constructor"
            );
            Ok(fields)
        }
        _ => bail!("wrong constant shape"),
    }
}

pub(super) fn last_row(
    file: &File,
    at: Site,
    e: &hir::Expr<'_>,
    locate: &dyn Fn(Span) -> Option<Site>,
) -> Result<usize> {
    // A tuple owns the parentheses immediately outside its fields.
    // The first field can itself start with any number of parentheses.
    let E::Tup(args) = e.kind else {
        return end_row(file, at, leading(file, at)?.0);
    };
    use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
    let boundary = if let Some(first) = args.first() {
        locate(first.span).context("first tuple field")?.start
    } else {
        at.end
    };
    let mut start = at.start;
    let mut opening = None;
    for token in tokenize(
        fragment(file, at).context("missing tuple")?,
        FrontmatterAllowed::No,
    ) {
        if start >= boundary {
            break;
        }
        match token.kind {
            K::OpenParen => opening = Some(start),
            K::Whitespace | K::LineComment { .. } | K::BlockComment { .. } => (),
            K::CloseParen if args.is_empty() => break,
            _ => bail!("unexpected tuple head"),
        }
        start += token.len as usize;
    }
    end_row(file, at, opening.context("no parenthesis for tuple")?)
}
