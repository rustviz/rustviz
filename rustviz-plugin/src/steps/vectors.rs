//! The standard vector macro. Keep the expansion identity, even
//! though invocations of the same arm share library locations.
pub(super) mod instructions;
pub(super) mod repeat;
use super::{Check, Reason::Expansion, Span, TyCtxt};
use rustc_hir::def_id::DefId;
use rustc_span::{ExpnId, Symbol};

#[derive(Clone, Copy)]
pub(super) struct Invocation {
    pub id: ExpnId,
    pub span: Span,
}

// Argument tokens keep their own written spans but an expansion
// inside a vector has that vector as its parent, even inside a block.
pub(super) fn written_parent(tcx: TyCtxt<'_>, mut id: ExpnId) -> bool {
    while id != ExpnId::root() {
        if let Some(parent) = super::formatting::argument_parent(tcx, id) {
            let invocation = parent.expn_data();
            if invocation.call_site.from_expansion() {
                return false;
            }
            id = invocation.parent;
            continue;
        }
        let m = id.expn_data();
        if m.call_site.from_expansion()
            || !m.macro_def_id.is_some_and(|d| {
                !d.is_local()
                    && match tcx.crate_name(d.krate).as_str() {
                        "alloc" => tcx.is_diagnostic_item(Symbol::intern("vec_macro"), d),
                        "core" => tcx.get_diagnostic_name(d).is_some_and(|s| {
                            matches!(
                                s.as_str(),
                                "assert_macro" | "assert_eq_macro" | "assert_ne_macro"
                            )
                        }),
                        _ => false,
                    }
            })
        {
            return false;
        }
        id = m.parent;
    }
    true
}

impl Invocation {
    pub fn read(tcx: TyCtxt<'_>, at: Span) -> Check<Option<Self>> {
        let id = at.ctxt().outer_expn();
        let info = id.expn_data();
        let Some(def) = info.macro_def_id else {
            return Ok(None);
        };
        if !tcx.is_diagnostic_item(Symbol::intern("vec_macro"), def) {
            return Ok(None);
        }
        if def.is_local()
            || tcx.crate_name(def.krate).as_str() != "alloc"
            || !written_parent(tcx, info.parent)
            || info.call_site.from_expansion()
        {
            return Err((Expansion, at));
        }
        Ok(Some(Self {
            id,
            span: info.call_site,
        }))
    }
}

pub(super) fn is_new(tcx: TyCtxt<'_>, id: DefId) -> bool {
    !id.is_local() && tcx.is_diagnostic_item(Symbol::intern("vec_new"), id)
}
