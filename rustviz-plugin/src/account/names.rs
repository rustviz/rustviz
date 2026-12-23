//! What the name at the head of a variable's line says.
//!
//! Only whether a declared variable or parameter is `mut`. A field, an element,
//! a temporary and what is behind a reference have no `mut` of their own: they
//! show their name. ("p.x, immutable" was false behind a `&mut` that changes it.)
use super::claim::{Claim, Name};
use super::Account;
use crate::facts::marks::Column;
use crate::facts::PlaceId;
use rustc_middle::ty;

impl<'tcx> Account<'_, 'tcx> {
    /// (`n` of two loops can share a column: only what holds for both.)
    pub(super) fn head(&self, column: &Column) -> Vec<Claim> {
        let mut each = column.places.iter().map(|p| self.head_of(p, self.facts.column(p).map_or(column.label.as_str(), |c| c.name.as_str())));
        let first = each.next().flatten();
        first.filter(|f| each.all(|o| o.as_ref() == Some(f))).into_iter().collect()
    }

    fn head_of(&self, p: &PlaceId, label: &str) -> Option<Claim> {
        if matches!(self.tcx.def_kind(self.body.source.def_id()), rustc_hir::def::DefKind::Static { .. }) { return None; }
        // (What a closure caught belongs to the function around it.)
        if self.tcx.is_closure_like(self.body.source.def_id()) && p.local == ty::CAPTURE_STRUCT_LOCAL { return None; }
        let decl = &self.body.local_decls[p.local];
        // (A `for` loop's iterator is rustc's own variable.)
        if !p.projection.is_empty() || !decl.is_user_variable() || decl.source_info.span.desugaring_kind().is_some() { return None; }
        let Name { text, place } = self.column_as(p, label);
        let what = Name { text: text.split(" from L").next().unwrap_or(&text).to_owned(), place };
        Some(if decl.mutability.is_mut() { Claim::IsMut { what } }
            else if self.ty(p)?.ref_mutability().is_some_and(|m| m.is_mut()) { Claim::OnlyHoldsMut { what } }
            else { Claim::IsntMut { what } })
    }
}
