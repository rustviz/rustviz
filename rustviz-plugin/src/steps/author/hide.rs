//! The compiler premise of a hide. The writer and the page reader
//! separately locate the declarations and account for their rows.
//! See steps/19-hide.md.
use super::*;
use crate::steps::written;
use rustc_hir::{
    def::{DefKind, Res},
    def_id::CRATE_DEF_ID,
    ItemKind, UseKind,
};
use rustc_lexer::{DocStyle, TokenKind as K};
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

// Even an attribute discarded by expansion must not attach to
// the next declaration. Require a fresh start after a crate attribute,
// a complete item or the start of the file. Only ordinary trivia can
// intervene. An outer doc comment is an attribute.
fn starts(file: &File) -> BTreeSet<usize> {
    // A parsed crate attribute such as #![no_std] need not have
    // an accessible HIR span. Match the original #![...] brackets.
    let mut brackets = Vec::new();
    let mut previous = [K::Eof; 2];
    let mut at = rustc_lexer::strip_shebang(&file.text).unwrap_or_default();
    let mut clear = true;
    let mut starts = BTreeSet::new();
    for token in tokenize(&file.text[at..], FrontmatterAllowed::Yes) {
        let start = at;
        at += token.len as usize;
        if matches!(
            token.kind,
            K::Whitespace
                | K::LineComment { doc_style: None }
                | K::BlockComment {
                    doc_style: None,
                    ..
                }
        ) {
            continue;
        }
        if clear && token.kind == K::Ident {
            starts.insert(start);
        }
        clear = match token.kind {
            K::OpenBracket => {
                brackets.push(previous == [K::Pound, K::Bang]);
                false
            }
            K::CloseBracket => brackets.pop().unwrap_or(false),
            K::Semi
            | K::CloseBrace
            | K::LineComment {
                doc_style: Some(DocStyle::Inner),
            }
            | K::BlockComment {
                doc_style: Some(DocStyle::Inner),
                ..
            } => true,
            _ => false,
        };
        previous = [previous[1], token.kind];
    }
    starts
}

pub(in crate::steps) fn helpers(
    tcx: TyCtxt<'_>,
    file: &File,
    hides: &BTreeSet<usize>,
) -> HashSet<LocalDefId> {
    if hides.is_empty() || file.reused() {
        return HashSet::new();
    }
    // Use parentage, not overlap with an item's printed span. An impl
    // in a macro can point back into the macro's definition.
    let mut keep = HashSet::new();
    for id in tcx.iter_local_def_id() {
        if id != CRATE_DEF_ID && tcx.def_kind(id) != DefKind::LifetimeParam {
            keep.insert(tcx.local_parent(id));
        }
    }
    let mut names = None;
    let mut functions = vec![];
    for key in tcx.hir_free_items() {
        let id = key.owner_id.def_id;
        let item = tcx.hir_item(key);
        match item.kind {
            ItemKind::Use(path, UseKind::Glob) => {
                if names.is_some()
                    || !matches!(
                        item.span.ctxt().outer_expn_data().kind,
                        ExpnKind::AstPass(AstPass::StdImports)
                    )
                {
                    return HashSet::new();
                }
                names = prelude(tcx, path);
            }
            ItemKind::Use(path, _) => {
                if let Some(Res::Def(_, def)) = path.res.value_ns {
                    if let Some(local) = def.as_local() {
                        keep.insert(local);
                    }
                }
            }
            ItemKind::Fn {
                ident,
                sig,
                has_body: true,
                ..
            } if tcx.local_parent(id) == CRATE_DEF_ID
                && tcx.expn_that_defined(id.to_def_id()) == ExpnId::root()
                && ident.name != sym::main
                && tcx.hir_attrs(item.hir_id()).is_empty()
                && written::ordinary_header(&sig) =>
            {
                if let Ok(s) = file.written(item.span) {
                    if hides.contains(&s.first) {
                        functions.push((id, ident.name, s.start));
                    }
                }
            }
            _ => {}
        }
    }
    let Some(names) = names else {
        return HashSet::new();
    };
    let starts = starts(file);
    functions
        .into_iter()
        .filter_map(|(id, name, start)| {
            (!keep.contains(&id) && !names.contains(&name) && starts.contains(&start)).then_some(id)
        })
        .collect()
}
