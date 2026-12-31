//! A comment requests a projection of a complete reading. Source
//! intervals and column requests stay in file coordinates throughout.
//! No marker is an input to either history or to membership.
use super::{Decision, DefKind, File, LocalDefId, Site, TyCtxt};
use rustc_hir::{def::Res, ItemKind as I, UseKind};
use rustc_lexer::{tokenize, DocStyle::Outer, FrontmatterAllowed, TokenKind as K};
use rustc_span::{hygiene::AstPass, sym, ExpnId, ExpnKind, MacroKind};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct Plan {
    // A directive is a complete non-documentation line comment.
    // Keep every byte before the slash, even on a blank line.
    pub ends: BTreeMap<usize, usize>,
    pub hidden: BTreeSet<usize>,
    pub owners: BTreeMap<u32, Decision>,
    pub skip: BTreeSet<usize>,
    problems: BTreeMap<usize, &'static str>,
}

impl Plan {
    pub fn warnings(
        &self,
        requests: impl Iterator<Item = (usize, bool)>,
    ) -> Vec<(usize, &'static str)> {
        let mut warnings = self.problems.clone();
        for (row, removed) in requests {
            if removed {
                warnings.remove(&row);
            } else if let Some(reason) = warnings.get_mut(&row) {
                *reason = "skip would also remove a mark or explanation needed elsewhere";
            }
        }
        warnings.into_iter().collect()
    }
}

const SKIP: &str = "skip needs a function or a separate group of drawn let bindings on this line";
const HIDE: &str = "hide needs a whole item on this line, outside a visible body";
const SHARED: &str = "hide would also remove part of another item or comment";
const MEANING: &str = "hide could change the meaning of the code that stays";

struct Lex {
    words: Vec<(K, Site)>,
    uses: BTreeMap<String, usize>,
    ascii: bool,
    hide: BTreeSet<usize>,
}

impl Lex {
    fn read(file: &File, plan: &mut Plan) -> Self {
        let mut lex = Self {
            words: vec![],
            uses: BTreeMap::new(),
            ascii: true,
            hide: BTreeSet::new(),
        };
        let mut at = rustc_lexer::strip_shebang(&file.text).unwrap_or_default();
        for token in tokenize(&file.text[at..], FrontmatterAllowed::Yes) {
            let start = at;
            at += token.len as usize;
            if token.kind == K::Whitespace {
                continue;
            }
            let site = file.range(start, at).unwrap();
            let text = file.snippet(site);
            lex.words.push((token.kind, site));
            match token.kind {
                K::Ident | K::RawIdent => {
                    lex.ascii &= text.is_ascii();
                    *lex.uses
                        .entry(text.strip_prefix("r#").unwrap_or(text).into())
                        .or_default() += 1;
                }
                K::LineComment { doc_style: None } => {
                    if let Some(note) = text[2..]
                        .trim_start()
                        .strip_prefix("rustviz")
                        .and_then(|s| s.trim_start().strip_prefix(':'))
                    {
                        let line = site.first;
                        plan.ends.insert(line, start);
                        let issue = match note.split_whitespace().next() {
                            Some("skip") => {
                                plan.skip.insert(line);
                                SKIP
                            }
                            Some("hide") => {
                                lex.hide.insert(line);
                                HIDE
                            }
                            _ => "expected skip or hide after rustviz:",
                        };
                        plan.problems.insert(line, issue);
                    }
                }
                _ => {}
            }
        }
        lex
    }

    // HIR doesn't retain every original attribute. Work backwards
    // over balanced brackets and consecutive outer doc comments.
    // Neither an inner attribute nor a previous item belongs here.
    fn envelope(&self, mut s: Site) -> Site {
        let mut i = self.words.partition_point(|(_, w)| w.end <= s.start);
        let preceding = |i: &mut usize| {
            while *i > 0 {
                *i -= 1;
                let (kind, w) = self.words[*i];
                if !ordinary(kind) {
                    return Some((kind, w));
                }
            }
            None
        };
        while let Some((kind, w)) = preceding(&mut i) {
            let begin = match kind {
                K::LineComment {
                    doc_style: Some(Outer),
                }
                | K::BlockComment {
                    doc_style: Some(Outer),
                    ..
                } => w,
                K::CloseBracket => {
                    let mut depth = 1;
                    while depth > 0 {
                        let Some((b, _)) = preceding(&mut i) else {
                            return s;
                        };
                        match b {
                            K::OpenBracket => depth -= 1,
                            K::CloseBracket => depth += 1,
                            _ => (),
                        }
                    }
                    let Some((K::Pound, hash)) = preceding(&mut i) else {
                        break;
                    };
                    hash
                }
                _ => break,
            };
            s.start = begin.start;
            s.first = begin.first;
        }
        s
    }
}

fn ordinary(k: K) -> bool {
    matches!(
        k,
        K::LineComment { doc_style: None }
            | K::BlockComment {
                doc_style: None,
                ..
            }
    )
}

// A hidden helper can be absent from the excerpt. A different
// helper, type or method must never take its place. Prove this by a
// sufficient condition on the whole crate. Include imports, prelude
// and primitives. Treat an explicit glob as an unknown competitor.
// Keep trait effects, even in a block or nested inside another item.
struct Guard {
    protected: BTreeSet<usize>,
    open: bool,
}

// The injected glob is special. Its HIR resolution is Err even
// after successful compilation. Follow its actual module path
// through crate metadata. Never assume the prelude is empty.
fn prelude(
    tcx: TyCtxt<'_>,
    path: &rustc_hir::UsePath<'_>,
    names: &mut BTreeMap<String, usize>,
) -> Option<()> {
    let mut segments = path.segments.iter().rev();
    let edition = segments.next()?.ident.name;
    let prelude = segments.next()?.ident.name;
    let lib = segments.next()?.ident.name;
    let mut module = tcx
        .crates(())
        .iter()
        .copied()
        .find(|&c| tcx.crate_name(c) == lib)?
        .as_def_id();
    for name in [prelude, edition] {
        module = tcx
            .module_children(module)
            .iter()
            .find_map(|child| match child.res {
                Res::Def(DefKind::Mod, id) if child.ident.name == name => Some(id),
                _ => None,
            })?;
    }
    let bindings = tcx.module_children(module);
    if bindings.is_empty() {
        return None;
    }
    for child in bindings {
        *names.entry(child.ident.name.to_string()).or_default() += 1;
    }
    Some(())
}

// The built-in derive attribute forwards the complete original
// declaration. It also introduces other items with their own
// expansion ids. Only the original can start a request.
fn original(tcx: TyCtxt<'_>, id: LocalDefId) -> bool {
    let mut expansion = tcx.expn_that_defined(id.to_def_id());
    while expansion != ExpnId::root() {
        let frame = expansion.expn_data();
        if !matches!(frame.kind, ExpnKind::Macro(MacroKind::Attr, sym::derive))
            || !frame
                .macro_def_id
                .is_some_and(|m| rustc_hir::find_attr!(tcx, m, RustcBuiltinMacro { .. }))
        {
            return false;
        }
        expansion = frame.parent;
    }
    true
}

impl Guard {
    fn new(tcx: TyCtxt<'_>, file: &File, lex: &Lex) -> Self {
        let mut counts = BTreeMap::<String, usize>::new();
        let mut sites = vec![];
        let mut protected = BTreeSet::new();
        let mut open = file.reused();
        for key in tcx.hir_free_items() {
            let item = tcx.hir_item(key);
            let id = key.owner_id.def_id;
            let at = file.site(item.span.source_callsite());
            if let Some(ident) = item.kind.ident() {
                *counts.entry(ident.name.to_string()).or_default() += 1;
                if let Some(s) = at {
                    sites.push((ident.name, s.start));
                }
            }
            let effect = match item.kind {
                I::Use(path, UseKind::Glob) => {
                    if matches!(
                        item.span.ctxt().outer_expn_data().kind,
                        ExpnKind::AstPass(AstPass::StdImports)
                    ) && prelude(tcx, path, &mut counts).is_some()
                    {
                        continue;
                    }
                    open = true;
                    true
                }
                I::Use(path, UseKind::Single(_)) => {
                    matches!(
                        path.res.type_ns,
                        Some(Res::Def(DefKind::Trait | DefKind::TraitAlias, _))
                    ) || at.is_some_and(|s| !file.snippet(s).ends_with(';'))
                }
                I::Impl(imp) if imp.of_trait.is_some() => !tcx.is_builtin_derived(id.to_def_id()),
                I::Mod(_, m) => !item.span.contains(m.spans.inner_span),
                I::Fn { .. }
                | I::Struct(..)
                | I::Enum(..)
                | I::Union(..)
                | I::Static(..)
                | I::Const(..)
                | I::TyAlias(..)
                | I::Impl(..) => false,
                _ => true,
            };
            if let Some(site) = at.filter(|_| effect) {
                protected.insert(site.start);
            }
        }
        for (name, byte) in sites {
            let s = name.as_str();
            if counts[s] > 1
                || rustc_hir::PrimTy::from_name(name).is_some()
                || tcx.sess.opts.externs.get(s).is_some()
                || matches!(s, "std" | "core" | "alloc")
            {
                protected.insert(byte);
            }
        }
        // Inherent items may shadow a method from a trait. A sole
        // mention in the excerpt is the declaration itself. With
        // non-ASCII identifiers we avoid guessing at equivalent forms.
        for id in tcx.hir_crate_items(()).impl_items() {
            let item = tcx.hir_impl_item(id);
            if let Ok(s) = file.written(item.span) {
                if !lex.ascii || lex.uses.get(item.ident.name.as_str()) != Some(&1) {
                    protected.insert(s.start);
                }
            }
        }
        Self { protected, open }
    }

    fn permits(&self, tcx: TyCtxt<'_>, id: LocalDefId, s: Site) -> bool {
        if self.open || self.protected.range(s.start..s.end).next().is_some() {
            return false;
        }
        let mut d = id;
        if tcx.def_kind(d).is_assoc() {
            d = tcx.local_parent(d);
            if tcx.def_kind(d) != (DefKind::Impl { of_trait: false }) {
                return false;
            }
        }
        while let Some(parent) = tcx.opt_local_parent(d) {
            if tcx.def_kind(parent) != DefKind::Mod {
                return false;
            }
            d = parent;
        }
        true
    }
}

#[derive(Clone, Copy)]
struct Item {
    body: Site,
    line: usize,
    hidden: bool,
}

// On a shared row all the code has to go together. Form connected
// groups by overlapping rows. A crossing block comment also keeps
// the group, since it would leave an unmatched delimiter.
fn remove(lex: &Lex, plan: &mut Plan, items: &mut Vec<Item>) {
    items.sort_by_key(|i| (i.body.start, std::cmp::Reverse(i.body.end)));
    let mut left = 0;
    let mut keep = Vec::new();
    while left < items.len() {
        let first = items[left].body.first;
        let mut last = items[left].body.last;
        let mut right = left + 1;
        while right < items.len() && items[right].body.first <= last {
            last = last.max(items[right].body.last);
            right += 1;
        }
        let group = &items[left..right];
        let mut i = 0;
        let mut end = 0;
        let from = lex.words.partition_point(|(_, s)| s.last < first);
        let complete = lex.words[from..]
            .iter()
            .take_while(|(_, s)| s.first <= last)
            .all(|&(kind, s)| {
                while i < group.len() && group[i].body.start <= s.start {
                    end = end.max(group[i].body.end);
                    i += 1;
                }
                s.first >= first && s.last <= last && (s.end <= end || ordinary(kind))
            });
        if complete {
            plan.hidden.extend(first..=last);
            keep.extend_from_slice(group);
        } else {
            for item in group {
                plan.problems.insert(item.line, SHARED);
            }
        }
        left = right;
    }
    *items = keep;
}

pub(super) fn plan(tcx: TyCtxt<'_>, file: &File, owners: &[(LocalDefId, Site)]) -> Plan {
    let mut plan = Plan::default();
    if !file.text.contains("rustviz") {
        return plan;
    }
    let lex = Lex::read(file, &mut plan);
    let mut items = Vec::new();
    if !lex.hide.is_empty() {
        let guard = Guard::new(tcx, file, &lex);
        for id in tcx.hir_free_items().map(|id| id.owner_id.def_id).chain(
            tcx.hir_crate_items(())
                .impl_items()
                .map(|id| id.owner_id.def_id),
        ) {
            if !original(tcx, id) {
                continue;
            }
            let Ok(s) = file.written(tcx.hir_span_with_body(tcx.local_def_id_to_hir_id(id))) else {
                continue;
            };
            if lex.hide.contains(&s.first) {
                let body = lex.envelope(s);
                if guard.permits(tcx, id, body) {
                    items.push(Item {
                        line: s.first,
                        body,
                        hidden: true,
                    });
                } else {
                    plan.problems.insert(s.first, MEANING);
                }
            }
        }
        remove(&lex, &mut plan, &mut items);
    }
    for &(id, _) in owners {
        if tcx.expn_that_defined(id.to_def_id()) != ExpnId::root() {
            continue;
        }
        if let Ok(s) = file.written(tcx.hir_span_with_body(tcx.local_def_id_to_hir_id(id))) {
            if plan.skip.contains(&s.first) {
                items.push(Item {
                    body: s,
                    line: s.first,
                    hidden: false,
                });
            }
        }
    }
    items.sort_by_key(|i| (!i.hidden, i.body.start, std::cmp::Reverse(i.body.end)));
    for Item { line, body, hidden } in items {
        plan.problems.remove(&line);
        let from = owners.partition_point(|(_, s)| s.start < body.start);
        for &(id, heading) in &owners[from..] {
            if heading.start >= body.end {
                break;
            }
            if heading.end <= body.end {
                plan.owners
                    .entry(id.local_def_index.as_u32())
                    .or_insert(Decision::Author { line, hidden });
            }
        }
    }
    plan
}

#[test]
fn an_excerpt_can_hide_a_helper_and_a_complete_derived_declaration() {
    super::compiler_test::with_compiler("15/excerpts", |tcx, file| {
        let lex = Lex::read(&file, &mut Plan::default());
        let guard = Guard::new(tcx, &file, &lex);
        assert!(!guard.open);
        let visible = plan(tcx, &file, &[]);
        assert_eq!(visible.hidden, (3..=10).chain(12..=13).collect());
    });
}
