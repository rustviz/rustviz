//! The standard vector macro. Keep the expansion identity, even
//! though all empty invocations share one library source location.
pub(super) mod instructions;
use super::{Check, Reason::Expansion, Span, TyCtxt};
use rustc_hir::def_id::DefId;
use rustc_span::{ExpnId, Symbol};

#[derive(Clone, Copy)]
pub(super) struct Invocation {
    pub id: ExpnId,
    pub span: Span,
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
            || info.parent != ExpnId::root()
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
