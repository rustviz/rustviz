//! The compiler premise of a hide. The writer and the page reader
//! separately locate the declarations and account for their rows.
//! See steps/19-hide.md.
use super::printed::Names;
use super::*;
use crate::steps::written;
use rustc_hir::{
    def::{DefKind, Res},
    def_id::CRATE_DEF_ID,
    ItemKind, UseKind,
};
use rustc_span::{hygiene::AstPass, sym, ExpnKind, Symbol};
use std::collections::HashSet;

// The injected glob itself has no resolved item in HIR. Follow the
// actual library, prelude and edition in the compiler's module table.
fn prelude(tcx: TyCtxt<'_>, path: &rustc_hir::UsePath<'_>) -> Option<HashSet<Symbol>> {
    let mut segments = path.segments.iter().rev();
    let edition = segments.next()?.ident.name;
    let prelude = segments.next()?.ident.name;
    let library = segments.next()?.ident.name;
    let mut libs = tcx
        .crates(())
        .iter()
        .copied()
        .filter(|&c| tcx.crate_name(c) == library);
    let mut module = libs.next()?.as_def_id();
    if libs.next().is_some() {
        return None;
    }
    for name in [prelude, edition] {
        module = tcx
            .module_children(module)
            .iter()
            .find_map(|child| match child.res {
                Res::Def(DefKind::Mod, id) if child.ident.name == name => Some(id),
                _ => None,
            })?;
    }
    let children = tcx.module_children(module);
    (!children.is_empty()).then(|| children.iter().map(|c| c.ident.name).collect())
}

// A refusal belongs to the written request, even when there is
// no active definition on that line. An otherwise eligible item
// still has to pass the separate test for whole rows.
#[derive(PartialEq, Eq)]
pub(in crate::steps) enum Hide {
    CheckRows(LocalDefId, Site),
    SplitComment,
    Elsewhere(usize),
    Keep(&'static str),
}

impl Hide {
    // A successful whole-row check consumes the request.
    pub fn warning(&self) -> String {
        match self {
            Self::Keep(reason) => (*reason).to_owned(),
            Self::CheckRows(..) => "hide found other text on the same lines as this function".to_owned(),
            Self::SplitComment => "hide could cut off part of a comment that starts beside code".to_owned(),
            Self::Elsewhere(line) => format!("hide found this name elsewhere on line {line} without a clear reference to this function"),
        }
    }
}

pub(in crate::steps) fn helpers(
    tcx: TyCtxt<'_>,
    file: &File,
    hides: &BTreeSet<usize>,
) -> BTreeMap<usize, Hide> {
    use Hide::*;
    let mut requests = BTreeMap::new();
    if hides.is_empty() {
        return requests;
    }
    let reused = file.reused();
    for &row in hides {
        let issue = if reused {
            "hide found more than one use of this source file"
        } else {
            "hide found no active free function starting on this line at the crate root"
        };
        requests.insert(row, Keep(issue));
    }
    if reused {
        return requests;
    }
    // Use parentage, not overlap with an item's printed span. An impl
    // in a macro can point back into the macro's definition.
    let mut children = HashSet::new();
    for id in tcx.iter_local_def_id() {
        if id != CRATE_DEF_ID && tcx.def_kind(id) != DefKind::LifetimeParam {
            children.insert(tcx.local_parent(id));
        }
    }
    let mut imports = HashSet::new();
    let mut names = None;
    let mut printed = Names::read(tcx, file);
    let mut functions = vec![];
    for key in tcx.hir_free_items() {
        let id = key.owner_id.def_id;
        let item = tcx.hir_item(key);
        match item.kind {
            ItemKind::Use(path, UseKind::Glob) => {
                if names.is_none()
                    && matches!(
                        item.span.ctxt().outer_expn_data().kind,
                        ExpnKind::AstPass(AstPass::StdImports)
                    )
                {
                    names = prelude(tcx, path);
                } else {
                    printed.glob = true;
                }
            }
            ItemKind::Use(path, _) => {
                if let Some(Res::Def(_, def)) = path.res.value_ns {
                    if let Some(local) = def.as_local() {
                        imports.insert(local);
                    }
                }
            }
            ItemKind::Fn {
                ident,
                sig,
                has_body: true,
                ..
            } => {
                if let Ok(s) = file.written(item.span) {
                    if hides.contains(&s.first) {
                        functions.push((id, item, ident, sig, s));
                    }
                }
            }
            _ => {}
        }
    }
    // There can only be one request on a line. Only the first
    // declaration could take that whole line. In particular, a nested
    // declaration cannot supply its parent's refusal.
    functions.sort_by_key(|(.., site)| site.start);
    functions.dedup_by_key(|(.., site)| site.first);
    for (id, item, ident, sig, s) in functions {
        let issue = if tcx.local_parent(id) != CRATE_DEF_ID {
            Keep("hide found a function outside the crate root")
        } else if tcx.expn_that_defined(id.to_def_id()) != ExpnId::root() {
            Keep("hide found a function produced by expansion")
        } else if ident.name == sym::main {
            Keep("hide cannot omit main")
        } else if !tcx.hir_attrs(item.hir_id()).is_empty() || !printed.starts.contains(&s.start) {
            Keep("hide would leave an attribute, documentation or other text attached to the next item")
        } else if !written::ordinary_header(&sig) {
            Keep("hide needs an ordinary safe Rust function without const, async or a special calling convention")
        } else if children.contains(&id) {
            Keep("hide found another definition in the signature or body, such as a generic parameter, impl Trait, item or closure")
        } else if printed.glob {
            Keep("hide found a glob import that could supply another meaning for this name")
        } else if imports.contains(&id) {
            Keep("hide found an import of this function")
        } else if names.is_none() {
            Keep("hide could not check the names in the prelude")
        } else if names.as_ref().is_some_and(|set| set.contains(&ident.name)) {
            Keep("hide found this name in the prelude")
        } else {
            printed.check(file, id, ident)
        };
        requests.insert(s.first, issue);
    }
    requests
}
