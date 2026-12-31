//! Recognize a closed interface even when the body uses operations
//! outside this lesson. The source graph has one vertex per HIR
//! lifetime declaration, regardless of whether rustc binds it early.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Name {
    Static,
    Parameter(u32),
}

#[derive(Default)]
struct Lifetimes {
    declared: BTreeSet<Name>,
    used: BTreeSet<Name>,
    outlives: BTreeMap<Name, Vec<Name>>,
}

impl Lifetimes {
    fn name(&mut self, lt: &hir::Lifetime) -> Check<Name> {
        match lt.kind {
            hir::LifetimeKind::Static => Ok(Name::Static),
            hir::LifetimeKind::Param(id) => {
                let name = Name::Parameter(id.local_def_index.as_u32());
                self.used.insert(name);
                Ok(name)
            }
            _ => Err((Generic, lt.ident.span)),
        }
    }

    fn generics(&mut self, g: &hir::Generics<'_>) -> Check<()> {
        use hir::{GenericParamKind::Lifetime, LifetimeParamKind::*, MissingLifetimeKind::*};
        for p in g.params {
            if !matches!(
                p.kind,
                Lifetime {
                    kind: Explicit | Elided(Ampersand | Underscore)
                }
            ) {
                return Err((Generic, p.span));
            }
            self.declared
                .insert(Name::Parameter(p.def_id.local_def_index.as_u32()));
        }
        for predicate in g.predicates {
            let hir::WherePredicateKind::RegionPredicate(r) = predicate.kind else {
                return Err((Generic, predicate.span));
            };
            let from = self.name(r.lifetime)?;
            for bound in r.bounds {
                let hir::GenericBound::Outlives(lt) = bound else {
                    return Err((Generic, bound.span()));
                };
                let to = self.name(lt)?;
                self.outlives.entry(from).or_default().push(to);
            }
        }
        Ok(())
    }

    // Still visit everything under the outer &, including a lifetime
    // binder or const argument that disappears through a type alias.
    fn outer(&mut self, syntax: &hir::Ty<'_>, ty: &Kind) -> Check<Option<Name>> {
        let (inside, name) = if ty.is_reference() {
            let hir::TyKind::Ref(lt, t) = syntax.kind else {
                return Err((Type, syntax.span));
            };
            (t.ty, Some(self.name(lt)?))
        } else {
            (syntax, None)
        };
        if let ControlFlow::Break(at) = WrittenTypes.visit_ty_unambig(inside) {
            return Err((Type, at));
        }
        Ok(name)
    }

    // Walk forward in the direction of the written colon. An input
    // already required to outlive 'static cannot be kept borrowed by
    // a later use of this result. It owes that much even on discard.
    fn contributes(&self, from: Name, result: Name) -> bool {
        let mut seen = BTreeSet::new();
        let mut stack = vec![from];
        while let Some(name) = stack.pop() {
            if name == Name::Static {
                return false;
            }
            if seen.insert(name) {
                if let Some(shorter) = self.outlives.get(&name) {
                    stack.extend(shorter);
                }
            }
        }
        seen.contains(&result)
    }
}

pub(super) fn signature(
    tcx: TyCtxt<'_>,
    d: LocalDefId,
    root: Option<&mut BTreeSet<BytePos>>,
) -> Check<(Kind, Vec<usize>)> {
    let span = tcx.def_span(d);
    let hir::Node::Item(item) = tcx.hir_node_by_def_id(d) else {
        return Err((FunctionItem, span));
    };
    let hir::ItemKind::Fn {
        sig,
        generics,
        has_body: true,
        ..
    } = item.kind
    else {
        return Err((FunctionItem, span));
    };
    source(tcx, item.hir_id(), span)?;
    if let Some(bangs) = root {
        syntax(tcx, item.span, bangs)?;
    }
    if sig.decl.opt_delegation_sig_id().is_some()
        || !sig.header.is_safe()
        || sig.header.is_const()
        || sig.header.is_async()
        || sig.header.abi != rustc_abi::ExternAbi::Rust
        || sig.decl.c_variadic()
    {
        return Err((Header, sig.span));
    }
    let mut lifetimes = Lifetimes::default();
    lifetimes.generics(generics)?;
    let signature = tcx
        .fn_sig(d)
        .instantiate_identity()
        .skip_norm_wip()
        .skip_binder();
    if signature.inputs().len() != sig.decl.inputs.len() {
        return Err((Header, sig.span));
    }
    let mut inputs = vec![];
    for (&t, syntax) in signature.inputs().iter().zip(sig.decl.inputs) {
        inputs.push(lifetimes.outer(syntax, &kind(tcx, d, t, syntax.span)?)?);
    }
    let result = kind(tcx, d, signature.output(), sig.decl.output.span())?;
    let mut selected = vec![];
    if let hir::FnRetTy::Return(syntax) = sig.decl.output {
        if let Some(output) = lifetimes.outer(syntax, &result)? {
            for (i, input) in inputs.into_iter().enumerate() {
                if input.is_some_and(|v| lifetimes.contributes(v, output)) {
                    selected.push(i);
                }
            }
        }
    }
    if lifetimes.used != lifetimes.declared {
        return Err((Generic, sig.span));
    }
    Ok((result, selected))
}
