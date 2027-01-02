//! Recognize a closed interface even when the body uses operations
//! outside this lesson. The source graph has one vertex per HIR
//! lifetime declaration, regardless of whether rustc binds it early.
use super::*;

use super::super::Lifetime as Name;

#[derive(Default)]
struct Lifetimes {
    declared: BTreeSet<Name>,
    used: BTreeSet<Name>,
    contained: usize,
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
    fn outer(&mut self, tcx: TyCtxt<'_>, syntax: &hir::Ty<'_>, ty: &Kind) -> Check<Option<Name>> {
        let (inside, name) = if ty.is_reference() {
            let hir::TyKind::Ref(lt, t) = syntax.kind else {
                return Err((Type, syntax.span));
            };
            (t.ty, Some(self.name(lt)?))
        } else {
            (syntax, None)
        };
        let mut types = WrittenTypes::new(tcx);
        if let ControlFlow::Break(at) = types.visit_ty_unambig(inside) {
            return Err((Type, at));
        }
        self.contained += types.elided.len();
        self.used.extend(
            types
                .elided
                .into_iter()
                .map(|id| Name::Parameter(id.local_def_index.as_u32())),
        );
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
    file: &File,
    d: LocalDefId,
    root: Option<&mut BTreeSet<BytePos>>,
) -> Check<(Kind, Signature)> {
    let span = tcx.def_span(d);
    let mut lifetimes = Lifetimes::default();
    let mut receiver_type = None;
    let (sig, generics, site, id) = match tcx.hir_node_by_def_id(d) {
        hir::Node::Item(item) => {
            let hir::ItemKind::Fn {
                sig,
                generics,
                has_body: true,
                ..
            } = item.kind
            else {
                return Err((FunctionItem, span));
            };
            (sig, generics, item.span, item.hir_id())
        }
        hir::Node::ImplItem(item) => {
            let hir::ImplItemKind::Fn(sig, body) = item.kind else {
                return Err((FunctionItem, span));
            };
            let parent = tcx.local_parent(d);
            let hir::Node::Item(owner) = tcx.hir_node_by_def_id(parent) else {
                return Err((FunctionItem, span));
            };
            let hir::ItemKind::Impl(imp) = owner.kind else {
                return Err((FunctionItem, span));
            };
            // An explicitly typed self: &Self is a receiver too.
            let first = tcx.hir_body(body).params.first();
            let receiver = first.is_some_and(|p| {
                matches!(p.pat.kind, P::Binding(_, _, name, _) if name.name == rustc_span::kw::SelfLower)
            });
            if imp.of_trait.is_some() {
                return Err((
                    if root.is_some() {
                        ImplItem
                    } else {
                        FunctionItem
                    },
                    span,
                ));
            }
            source(tcx, owner.hir_id(), owner.span)?;
            // A parent lifetime can supply an input directly or
            // connect two other names through the parent's bounds.
            lifetimes.generics(imp.generics)?;
            if let ControlFlow::Break(at) = WrittenTypes::new(tcx).visit_ty_unambig(imp.self_ty) {
                return Err((Type, at));
            }
            let ty = tcx.type_of(parent).instantiate_identity().skip_norm_wip();
            if !matches!(ty.kind(),ty::Adt(def,args) if def.did().is_local() && args.is_empty()) {
                return Err((Type, imp.self_ty.span));
            }
            kind(tcx, file, d, ty, imp.self_ty.span)?;
            if receiver || sig.decl.implicit_self().has_implicit_self() {
                let token = first.map_or(sig.span, |p| p.pat.span);
                receiver_type = Some((ty, root.is_some(), token));
            }
            (sig, item.generics, item.span, item.hir_id())
        }
        _ => return Err((FunctionItem, span)),
    };
    source(tcx, id, span)?;
    let definition = root.is_some();
    if let Some(bangs) = root {
        syntax(tcx, site, bangs)?;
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
    lifetimes.generics(generics)?;
    let signature = tcx.instantiate_bound_regions_with_erased(
        tcx.fn_sig(d).instantiate_identity().skip_norm_wip(),
    );
    if signature.inputs().len() != sig.decl.inputs.len() {
        return Err((Header, sig.span));
    }
    // Check the self type separately. Elision has already selected
    // a declaration at each outer reference, including the output.
    if let Some((owner, own_heading, token)) = receiver_type {
        match signature.inputs().first().map(|t| *t.kind()) {
            Some(ty::Ref(_, base, hir::Mutability::Not)) if base == owner => {}
            // A caller cannot inherit a notice about its callee's receiver.
            _ if !own_heading => return Err((FunctionItem, sig.span)),
            Some(ty::Ref(_, base, hir::Mutability::Mut)) if base == owner => {
                return Err((MutableReceiver, token))
            }
            _ => return Err((Receiver, token)),
        }
    }
    let mut inputs = vec![];
    for (&t, syntax) in signature.inputs().iter().zip(sig.decl.inputs) {
        inputs.push(lifetimes.outer(tcx, syntax, &kind(tcx, file, d, t, syntax.span)?)?);
    }
    let result = kind(tcx, file, d, signature.output(), sig.decl.output.span())?;
    if !result.inner_lifetimes().is_empty() {
        return Err((Type, sig.decl.output.span()));
    }
    let output = match sig.decl.output {
        hir::FnRetTy::Return(syntax) => lifetimes.outer(tcx, syntax, &result)?,
        _ => None,
    };
    // All mutable suppliers name the result lifetime. The
    // shared view from a mutable receiver still needs just one.
    let mutable = signature
        .inputs()
        .iter()
        .any(|t| matches!(t.kind(), ty::Ref(_, _, hir::Mutability::Mut)));
    if !definition && mutable && matches!(result, Kind::Shared(_)) {
        return Err((Call, sig.span));
    }
    if result.is_mutable_reference() || (mutable && result.is_reference()) {
        if !matches!(output, Some(Name::Parameter(_)))
            || !lifetimes.outlives.is_empty()
            || !mutable
            || (!result.is_mutable_reference() && inputs.iter().flatten().count() != 1)
            || signature.inputs().iter().zip(&inputs).any(|(t, name)| {
                name.is_some()
                    && (*name != output || !matches!(t.kind(), ty::Ref(_, _, hir::Mutability::Mut)))
            })
        {
            return Err((Type, sig.decl.output.span()));
        }
    } else if mutable {
        if !lifetimes.outlives.is_empty()
            || lifetimes.declared.len() != generics.params.len()
            || !generics.predicates.is_empty()
            || generics.params.iter().any(|p| {
                !matches!(
                    p.kind,
                    hir::GenericParamKind::Lifetime {
                        kind: hir::LifetimeParamKind::Elided(hir::MissingLifetimeKind::Ampersand)
                    }
                )
            })
            || inputs.iter().flatten().any(|&n| n == Name::Static)
            || inputs.iter().flatten().count() + lifetimes.contained != generics.params.len()
        {
            return Err((Generic, sig.span));
        }
    }
    if lifetimes.used != lifetimes.declared {
        return Err((Generic, sig.span));
    }
    let mut selected = vec![];
    if let Some(output) = output {
        for (i, input) in inputs.iter().enumerate() {
            if input.is_some_and(|v| lifetimes.contributes(v, output)) {
                selected.push(i);
            }
        }
    }
    let mut bounds = BTreeSet::new();
    for (from, shorter) in lifetimes.outlives {
        bounds.extend(shorter.into_iter().map(|to| [from, to]));
    }
    Ok((
        result,
        Signature {
            parameters: lifetimes.declared,
            inputs,
            output,
            bounds,
            selected,
        },
    ))
}
