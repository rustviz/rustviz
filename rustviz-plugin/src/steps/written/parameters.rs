//! Where an actual type argument occurs in the written call signature.
//! Keep one number per lifetime of a type parameter, reused on each
//! appearance of that parameter. A bound input lifetime is independent.
use super::*;

impl<'tcx> Reader<'_, 'tcx> {
    pub(super) fn parameters(
        &self,
        id: DefId,
        args: ty::GenericArgsRef<'tcx>,
        at: Span,
    ) -> Check<Vec<Vec<usize>>> {
        if !args
            .iter()
            .filter_map(|a| a.as_type())
            .any(|t| t.walk().any(|p| p.as_region().is_some()))
        {
            return Ok(vec![]);
        }
        let template = self
            .cx
            .fn_sig(id)
            .instantiate_identity()
            .skip_norm_wip()
            .skip_binder();
        let mut next = 1;
        let mut ranges = HashMap::new();
        let mut shared = false;
        let mut rows = vec![];
        for root in template.inputs_and_output.iter() {
            let mut cells = vec![];
            let mut todo = vec![root];
            while let Some(t) = todo.pop() {
                match *t.kind() {
                    ty::Ref(_, inner, _) => {
                        cells.push(0);
                        todo.push(inner);
                    }
                    ty::Adt(_, p) => todo.extend(p.iter().rev().filter_map(|a| a.as_type())),
                    ty::Slice(item) => todo.push(item),
                    ty::Tuple(fields) => todo.extend(fields.iter().rev()),
                    ty::Param(p) => {
                        let actual = args[p.index as usize].expect_ty();
                        if !actual.walk().any(|part| part.as_region().is_some()) {
                            continue;
                        }
                        // The temporary address of a pointer has an
                        // additional outer position, even though only
                        // the pointer itself can appear in a heading.
                        let (base, extra) = match *actual.kind() {
                            ty::Ref(_, inner, hir::Mutability::Not) if inner.is_ref() => (inner, 1),
                            _ => (actual, 0),
                        };
                        let k = kind(self.cx, self.file, self.types.hir_owner.def_id, base, at)?;
                        let count =
                            extra + k.inner_lifetimes().len() + usize::from(k.is_reference());
                        let range = match ranges.entry(p.index) {
                            std::collections::hash_map::Entry::Occupied(e) => {
                                shared = true;
                                e.into_mut()
                            }
                            std::collections::hash_map::Entry::Vacant(e) => {
                                let range = next..next + count;
                                next += count;
                                e.insert(range)
                            }
                        };
                        cells.extend(range.clone());
                    }
                    _ => {}
                }
            }
            rows.push(cells);
        }
        Ok(if shared { rows } else { vec![] })
    }
}
