//! The page reader's premises about calls. Get the definition from
//! the compiler at the occurrence. A spelling is never a lookup key.
//! Read only the declaration of a local function, even within its
//! own body. An input is a position, not a loan or a local variable.
use super::*;
use crate::steps::audit::application::{Application, Head};
use crate::steps::{history::SliceRange, Lifetime, Signature};
use rustc_hir::{
    def::DefKind,
    def_id::{DefId, LocalDefId},
    ExprKind as E,
};
use rustc_middle::ty::{self, TyCtxt};
use rustc_span::Symbol;

pub(super) enum Callee {
    Local(DefId),
    StringView,
    Returned {
        direct: Vec<usize>,
        stored: Vec<usize>,
    },
    Index(Option<SliceRange>),
    Value,
}

pub(super) struct Occurrence {
    pub path: Site,
    pub name: String,
    pub target: Callee,
    pub method: bool,
    pub operands: Vec<Site>,
    pub literal: Option<Site>,
    // An explicit address of a temporary pays for the value
    // inside the prefix. Keep both exact source occurrences.
    pub owners: Vec<Site>,
    pub addresses: Vec<Site>,
}

pub(in crate::steps::audit) struct Program {
    pub(super) calls: BTreeMap<(usize, usize), Occurrence>,
    pub(super) selected: BTreeMap<u32, Vec<usize>>,
    pub(super) fields: BTreeMap<(usize, usize), (Slot, Site, history::ProjectedField)>,
}

// The arguments that an additional use of this return value needs.
// Close the two sets in parallel. The second set contains obligations
// already present for a call with no use of its result.
fn positions(sig: &Signature) -> Vec<usize> {
    let Some(output) = sig.output else {
        return Vec::new();
    };
    let mut use_result = BTreeSet::from([output]);
    let mut always = BTreeSet::from([Lifetime::Static]);
    loop {
        let count = use_result.len() + always.len();
        for &[from, to] in &sig.bounds {
            if use_result.contains(&to) {
                use_result.insert(from);
            }
            if always.contains(&to) {
                always.insert(from);
            }
        }
        if count == use_result.len() + always.len() {
            break;
        }
    }
    sig.inputs
        .iter()
        .enumerate()
        .filter_map(|(i, v)| {
            v.filter(|p| use_result.contains(p) && !always.contains(p))
                .map(|_| i)
        })
        .collect()
}

fn declaration<'tcx>(tcx: TyCtxt<'tcx>, id: DefId) -> Result<Signature> {
    let early = tcx.generics_of(id);
    let bound = tcx.fn_sig(id).instantiate_identity().skip_norm_wip();
    let late = bound.bound_vars();
    let label = |key: DefId| -> Result<Lifetime> {
        ensure!(key.is_local(), "non-local lifetime in declaration");
        Ok(Lifetime::Parameter(key.index.as_u32()))
    };
    let mut parameters = BTreeSet::new();
    let mut names = Vec::new();
    for i in 0..early.count() {
        let param = early.param_at(i, tcx);
        ensure!(
            matches!(param.kind, ty::GenericParamDefKind::Lifetime),
            "expected lifetime parameter"
        );
        names.push(label(param.def_id)?);
    }
    for var in late.iter() {
        let ty::BoundVariableKind::Region(ty::BoundRegionKind::Named(d)) = var else {
            bail!("missing late lifetime declaration");
        };
        names.push(label(d)?);
    }
    parameters.extend(names.iter().copied());
    ensure!(
        parameters.len() == names.len(),
        "repeated lifetime declaration"
    );
    let name = |region: ty::Region<'tcx>| -> Result<Lifetime> {
        let index = match region.kind() {
            ty::ReStatic => return Ok(Lifetime::Static),
            ty::ReEarlyParam(p) if (p.index as usize) < early.count() => p.index as usize,
            ty::ReBound(ty::BoundVarIndexKind::Bound(ty::INNERMOST), p) => {
                early.count() + p.var.as_u32() as usize
            }
            _ => bail!("unresolved declared lifetime"),
        };
        names
            .get(index)
            .copied()
            .context("unknown declared lifetime")
    };
    let vertex = |t: ty::Ty<'tcx>| -> Result<Option<Lifetime>> {
        match *t.kind() {
            ty::Ref(r, _, _) => Ok(Some(name(r)?)),
            _ => Ok(None),
        }
    };
    let mut bounds = BTreeSet::new();
    for p in tcx.predicates_of(id).instantiate_identity(tcx).predicates {
        let Some(ty::ClauseKind::RegionOutlives(ty::OutlivesPredicate(a, b))) =
            p.skip_norm_wip().kind().no_bound_vars()
        else {
            bail!("unexpected condition on a local function")
        };
        bounds.insert([name(a)?, name(b)?]);
    }
    let sig = bound.skip_binder();
    let inputs = sig
        .inputs()
        .iter()
        .map(|&ty| vertex(ty))
        .collect::<Result<Vec<_>>>()?;
    let output = vertex(sig.output())?;
    let mut result = Signature {
        parameters,
        inputs,
        output,
        bounds,
        selected: Vec::new(),
    };
    result.selected = positions(&result);
    Ok(result)
}

impl Program {
    pub(in crate::steps::audit) fn read(
        tcx: TyCtxt<'_>,
        file: &crate::steps::file::File,
        def: LocalDefId,
        f: &Function,
    ) -> Result<Self> {
        let types = tcx.typeck(def);
        let mut calls = BTreeMap::new();
        let mut declarations = BTreeMap::from([(def.local_def_index.as_u32(), def.to_def_id())]);
        let mut fields = BTreeMap::new();
        let site = |s: rustc_span::Span| {
            file.site(s.source_callsite())
                .context("missing call operand")
        };
        for e in listing::expressions(tcx, def) {
            if e.span.from_expansion() {
                continue;
            }
            if let E::Field(base, ident) = e.kind {
                if let ty::Ref(_, receiver, rustc_hir::Mutability::Not) =
                    *types.expr_ty(base).kind()
                {
                    if let ty::Adt(owner, _) = *receiver.kind() {
                        if owner.is_struct() && owner.did().is_local() {
                            let token = site(ident.span)?;
                            let index = types.field_index(e.hir_id);
                            let member = owner
                                .non_enum_variant()
                                .fields
                                .get(index)
                                .context("missing field")?;
                            ensure!(member.name == ident.name, "wrong resolved field");
                            let field = history::ProjectedField {
                                index: index.index(),
                                token,
                                name: file.snippet(token).to_owned(),
                            };
                            // Resolve the use to its original parameter. Two
                            // identical structs can supply different addresses.
                            let E::Path(q) = &base.kind else { continue };
                            let rustc_hir::def::Res::Local(binding) =
                                types.qpath_res(q, base.hir_id)
                            else {
                                continue;
                            };
                            let params = tcx.hir_body_owned_by(def).params;
                            let selected = |p: &rustc_hir::Param<'_>| {
                                matches!(p.pat.kind, rustc_hir::PatKind::Binding(_, id, _, None)
                                        if id == binding)
                            };
                            let Some(slot) = params.iter().position(selected) else {
                                continue;
                            };
                            let base = file
                                .ungrouped(base)
                                .ok()
                                .context("unknown field parameter")?;
                            ensure!(
                                fields.insert(token.bounds(), (slot, base, field)).is_none(),
                                "duplicate field occurrence"
                            );
                        }
                    }
                }
                continue;
            }
            let Some(call) = Application::find(types, e) else {
                continue;
            };
            let operands = call
                .operands()
                .map(|a| site(a.span))
                .collect::<Result<_>>()?;
            let addresses = call
                .operands()
                .map(|a| match a.kind {
                    E::AddrOf(rustc_hir::BorrowKind::Ref, _, value)
                        if matches!(e.kind, E::MethodCall(..) | E::Call(..)) =>
                    {
                        site(value.span)
                    }
                    _ => site(a.span),
                })
                .collect::<Result<_>>()?;
            let owners = call
                .operands()
                .map(|mut a| {
                    while let E::AddrOf(rustc_hir::BorrowKind::Ref, _, value) = a.kind {
                        a = value
                    }
                    site(a.span)
                })
                .collect::<Result<_>>()?;
            let (path, id) = match call.head {
                Head::Function => {
                    let ty::FnDef(id, _) = *types.expr_ty(call.prefix).kind() else {
                        continue;
                    };
                    if !matches!(tcx.def_kind(id), DefKind::Fn | DefKind::AssocFn) {
                        continue;
                    }
                    (
                        file.ungrouped(call.prefix)
                            .ok()
                            .context("unknown function path")?,
                        id,
                    )
                }
                Head::Method(name) | Head::Operator(name) => (
                    site(name)?,
                    types
                        .type_dependent_def_id(e.hir_id)
                        .context("unresolved method")?,
                ),
                Head::Index(brackets, _) => {
                    // A built-in projection has no call declaration.
                    // Its evidence is the indexed access itself.
                    let Some(id) = types.type_dependent_def_id(e.hir_id) else {
                        continue;
                    };
                    ensure!(
                        !id.is_local()
                            && tcx.trait_of_assoc(id) == tcx.lang_items().index_trait()
                            && tcx.item_name(id).as_str() == "index",
                        "wrong subscript method"
                    );
                    (site(brackets)?, id)
                }
            };
            // Ordinary methods without a returned address need a
            // closed call type. Declarations track shared receivers,
            // associated functions, and the lifetimes of free functions.
            let literal = match e.kind {
                E::Call(_, [a])
                    if !id.is_local()
                        && types.expr_adjustments(a).is_empty()
                        && !types.expr_ty(e).walk().any(|x| x.as_region().is_some()) =>
                {
                    let generic = tcx
                        .fn_sig(id)
                        .instantiate_identity()
                        .skip_norm_wip()
                        .skip_binder();
                    match (generic.inputs(), a.kind) {
                        ([t], E::Lit(value))
                            if matches!(t.kind(), ty::Param(_))
                                && matches!(value.node, rustc_ast::LitKind::Str(..)) =>
                        {
                            Some(site(value.span)?)
                        }
                        _ => None,
                    }
                }
                _ => None,
            };
            let needs_declaration = tcx.def_kind(id) != DefKind::AssocFn
                || !tcx.associated_item(id).is_method()
                || matches!(
                    tcx.fn_sig(id)
                        .instantiate_identity()
                        .skip_norm_wip()
                        .skip_binder()
                        .inputs()
                        .first()
                        .map(|t| t.kind()),
                    Some(ty::Ref(_, _, rustc_hir::Mutability::Not))
                );
            let target = if id.is_local()
                && needs_declaration
                && (tcx.def_kind(id) == DefKind::Fn || tcx.inherent_impl_of_assoc(id).is_some())
            {
                declarations.insert(id.index.as_u32(), id);
                Callee::Local(id)
            } else if let Head::Index(_, key) = call.head {
                // Keep the named side of a one-ended range. The
                // number and types of the operands cannot identify it.
                let ty = types.expr_ty(key);
                let range = if ty == tcx.types.usize {
                    None
                } else {
                    use rustc_hir::LangItem;
                    let ty::Adt(adt, _) = *ty.kind() else {
                        bail!("unknown index key")
                    };
                    let id = adt.did();
                    Some(if tcx.is_lang_item(id, LangItem::RangeTo) {
                        SliceRange::To
                    } else if tcx.is_lang_item(id, LangItem::RangeFrom) {
                        SliceRange::From
                    } else if tcx.is_lang_item(id, LangItem::Range) {
                        SliceRange::Between
                    } else if tcx.is_lang_item(id, LangItem::RangeFull) {
                        SliceRange::Full
                    } else {
                        bail!("unknown index range")
                    })
                };
                Callee::Index(range)
            } else if tcx.is_diagnostic_item(Symbol::intern("string_as_str"), id) {
                Callee::StringView
            } else if types.expr_ty(e).is_ref() && !id.is_local() {
                // Recover the declared positions before substitution.
                // Two unrelated type parameters can both be &String.
                let declared = tcx
                    .fn_sig(id)
                    .instantiate_identity()
                    .skip_norm_wip()
                    .skip_binder();
                let mut direct = Vec::new();
                let mut stored = Vec::new();
                for (n, input) in declared.inputs().iter().enumerate() {
                    match *declared.output().kind() {
                        ty::Ref(r, _, rustc_hir::Mutability::Not)
                            if matches!(r.kind(), ty::ReBound(..)) =>
                        {
                            if matches!(*input.kind(), ty::Ref(v, _,rustc_hir::Mutability::Not) if r == v)
                            {
                                direct.push(n);
                            }
                        }
                        ty::Param(output) => {
                            let same = |t: ty::Ty<'_>| matches!(*t.kind(),ty::Param(p) if p.index == output.index);
                            if same(*input) {
                                direct.push(n);
                            } else if input.walk().filter_map(|a| a.as_type()).any(same) {
                                stored.push(n);
                            }
                        }
                        _ => bail!("no declared source of a shared result"),
                    }
                }
                ensure!(
                    !direct.is_empty() || !stored.is_empty(),
                    "reference without a source"
                );
                Callee::Returned { direct, stored }
            } else {
                Callee::Value
            };
            ensure!(
                calls
                    .insert(
                        path.bounds(),
                        Occurrence {
                            path,
                            target,
                            name: tcx.def_path_str(id),
                            method: matches!(call.head, Head::Method(_)),
                            operands,
                            literal,
                            owners,
                            addresses
                        }
                    )
                    .is_none(),
                "two calls at one occurrence"
            );
        }
        ensure!(
            f.interfaces.len() == declarations.len(),
            "wrong family of declarations"
        );
        let mut selected = BTreeMap::new();
        for (index, id) in declarations {
            let actual = declaration(tcx, id)?;
            ensure!(
                f.interfaces.get(&id.index.as_u32()) == Some(&actual),
                "wrong declared lifetime relation or input selection"
            );
            selected.insert(index, actual.selected);
        }
        Ok(Self {
            calls,
            selected,
            fields,
        })
    }
}
