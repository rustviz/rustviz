//! The prep rails can have their colour on the children of the
//! group and no separate MIR event. An unfinished let still has an
//! exact HIR binding. Do not infer construction of a field from this.
use super::*;
use rustc_hir as hir;

impl Compiler<'_, '_> {
    pub(super) fn pending_column(
        &self,
        n: Node<'_, '_>,
        extra: &marks::Extra<'_>,
    ) -> Option<Label> {
        if n.attribute("data-rv-prep")? != "true"
            || n.attribute("data-rv-kind")? != "line"
            || n.attribute("data-rv-state")? != "full_privilege_uninit"
            || n.has_attribute("data-rv-part")
        {
            return None;
        }
        let mut handles = n.descendants().filter_map(|v| v.attribute("data-hash"));
        let printed = handles.next()?;
        if handles.any(|other| other != printed) {
            return None;
        }
        let hash = printed.parse::<u64>().ok()?;
        let (body, ids) = extra.columns.get(&hash)?;
        let [id] = ids.as_slice() else { return None };
        if *body != self.mir.source.def_id().index.as_u32()
            || self.mir.args_iter().any(|l| l == id.local)
            || !self.definitions.contains_key(&id.local)
            || self.shadowed.contains(&id.local)
        {
            return None;
        }
        let place = match self.column_label(n, hash, id, false) {
            Some(Label::Column { place, .. }) => place,
            None if self.mir.local_decls[id.local].ty.is_ref() => {
                let q =
                    state::State::typed_fields(self, Place::from(id.local), &id.projection, true)?;
                let place = self.named(q)?;
                let printed = n.attribute("data-rv-var")?;
                let (root, field) = printed.rsplit_once('.')?;
                let (var, index) = root.rsplit_once(&format!("@b{body}_p"))?;
                if index.parse::<usize>().is_err()
                    || place.id != *id
                    || place.name != format!("{var}.{field}")
                {
                    return None;
                }
                place
            }
            _ => return None,
        };
        let decl = self.declaration(id.local)?;
        let root = self.named(Place::from(id.local))?;
        let mut pat = decl.id;
        let stmt = loop {
            let (key, node) = self.tcx.hir_parent_iter(pat).next()?;
            match node {
                hir::Node::Pat(p)
                    if matches!(p.kind, PatKind::Tuple(..)) && !p.span.from_expansion() =>
                {
                    pat = key
                }
                hir::Node::LetStmt(s) if s.pat.hir_id == pat => break s,
                _ => return None,
            }
        };
        let init = stmt.init?;
        if stmt.span.from_expansion()
            || stmt.els.is_some()
            || init.span.from_expansion()
            || !stmt.pat.span.contains(decl.ident.span)
            || !stmt.span.contains(init.span)
            || !matches!(
                init.kind,
                ExprKind::If(..) | ExprKind::Match(..) | ExprKind::Loop(..)
            )
        {
            return None;
        }
        let first = extra.rows.get(&self.tcx.row_of(stmt.span).0)?.0;
        let last = extra.rows.get(&self.tcx.end_row_of(init.span).0)?.0;
        let from = n.attribute("data-rv-line")?.parse::<usize>().ok()?;
        let to = n.attribute("data-rv-line-end")?.parse::<usize>().ok()?;
        if first > from || from >= to || to > last {
            return None;
        }
        Some(Label::PendingColumn {
            hash,
            place,
            root,
            first,
            last,
        })
    }
}
