//! What can disappear from the source? Re-read the directives, the
//! HIR items, names and their outer attributes. Nothing here accepts
//! the proposed set of invisible lines or functions as evidence.
use super::*;
use rustc_hir::{def::Res, Node, UseKind};
use rustc_lexer::{tokenize, DocStyle, FrontmatterAllowed, TokenKind as K};

#[derive(Default)]
struct Input {
    ends: BTreeMap<usize, usize>,
    skips: BTreeSet<usize>,
    hides: BTreeSet<usize>,
    tokens: Vec<(K, Site)>,
    attributes: BTreeMap<usize, usize>,
    single: BTreeSet<String>,
    unicode: bool,
}

impl Input {
    fn parse(file: &File) -> Result<Self> {
        let mut index = Self::default();
        let mut pos = rustc_lexer::strip_shebang(&file.text).unwrap_or_default();
        let mut seen = BTreeSet::new();
        let mut syntax = vec![];
        for t in tokenize(&file.text[pos..], FrontmatterAllowed::Yes) {
            let at = pos;
            pos += t.len as usize;
            if t.kind == K::Whitespace {
                continue;
            }
            let s = file.range(at, pos).context("invalid token")?;
            index.tokens.push((t.kind, s));
            let text = &file.text[at..pos];
            match t.kind {
                K::LineComment { doc_style: None } => {
                    if let Some((left, command)) = text[2..].split_once(':') {
                        if left.trim() == "rustviz" {
                            index.ends.insert(s.first, at);
                            match command.trim().split(char::is_whitespace).next() {
                                Some("skip") => {
                                    index.skips.insert(s.first);
                                }
                                Some("hide") => {
                                    index.hides.insert(s.first);
                                }
                                _ => {}
                            }
                        }
                    }
                    continue;
                }
                K::BlockComment {
                    doc_style: None, ..
                } => continue,
                K::Ident | K::RawIdent => {
                    let name = text.trim_start_matches("r#");
                    index.unicode |= !name.is_ascii();
                    if seen.insert(name) {
                        index.single.insert(name.to_owned());
                    } else {
                        index.single.remove(name);
                    }
                }
                _ => {}
            }
            syntax.push((t.kind, at));
        }

        // Prefix grammar in reading order. An outer attribute starts
        // with '#' '['. Skip its entire token tree. An inner attribute
        // has '!' in between and attaches to the surrounding item.
        let mut pending = None;
        let mut source = syntax.into_iter().peekable();
        while let Some((kind, at)) = source.next() {
            match kind {
                K::Pound if matches!(source.peek(), Some((K::OpenBracket, _))) => {
                    pending.get_or_insert(at);
                    source.next();
                    let mut open = 1;
                    for (next, _) in source.by_ref() {
                        match next {
                            K::OpenBracket => open += 1,
                            K::CloseBracket => open -= 1,
                            _ => (),
                        }
                        if open == 0 {
                            break;
                        }
                    }
                }
                K::BlockComment {
                    doc_style: Some(DocStyle::Outer),
                    ..
                }
                | K::LineComment {
                    doc_style: Some(DocStyle::Outer),
                } => {
                    pending.get_or_insert(at);
                }
                _ => {
                    if let Some(start) = pending.take() {
                        index.attributes.insert(at, start);
                    }
                }
            }
        }
        Ok(index)
    }
}

// Compute a set of allowed starts from local definitions. A second
// binding, even an implicit one, or a change to method lookup rules
// out the erasure. Also check each descendant of a proposed item.
fn candidates(
    tcx: TyCtxt<'_>,
    file: &File,
    input: &Input,
    at: impl Fn(Span) -> Option<Site>,
) -> Result<Vec<(Site, usize)>> {
    if input.hides.is_empty() {
        return Ok(vec![]);
    }
    if let Some(id) = &file.identity {
        if file.inputs.iter().filter(|x| *x == id).count() != 1 {
            return Ok(vec![]);
        }
    }
    let mut known = BTreeSet::new();
    let mut alternatives = BTreeSet::new();
    let mut define = |name: &str| {
        if !known.insert(name.to_owned()) {
            alternatives.insert(name.to_owned());
        }
    };
    let mut names = vec![];
    let mut effects = BTreeSet::new();
    let mut possible = Vec::new();
    for id in tcx.hir_crate_items(()).definitions() {
        let (span, risk) = match tcx.hir_node_by_def_id(id) {
            Node::Item(it) => {
                if let Some(name) = it.kind.ident() {
                    define(name.as_str());
                    if let Some(loc) = at(it.span.source_callsite()) {
                        names.push((loc.start, name.name));
                    }
                }
                let risk = match it.kind {
                    ItemKind::Use(_, UseKind::Glob) => {
                        // The compiler adds one versioned prelude.
                        // A glob in the source can introduce a fallback
                        // even when that name is currently shadowed.
                        if !rustc_hir::find_attr!(tcx.hir_attrs(it.hir_id()), PreludeImport)
                            || !matches!(
                                it.span.ctxt().outer_expn_data().kind,
                                ExpnKind::AstPass(rustc_span::hygiene::AstPass::StdImports)
                            )
                        {
                            return Ok(vec![]);
                        }
                        let library = if rustc_hir::find_attr!(tcx, crate, NoStd(..)) {
                            "core"
                        } else {
                            "std"
                        };
                        let version = format!("rust_{}", tcx.sess.edition());
                        let Some(&lib) = tcx
                            .crates(())
                            .iter()
                            .find(|&&c| tcx.crate_name(c).as_str() == library)
                        else {
                            return Ok(vec![]);
                        };
                        let mut count = 0;
                        for section in tcx.module_children(lib.as_def_id()) {
                            if section.ident.as_str() != "prelude" {
                                continue;
                            }
                            let Res::Def(DefKind::Mod, prelude) = section.res else {
                                continue;
                            };
                            for m in tcx.module_children(prelude) {
                                let Res::Def(DefKind::Mod, id) = m.res else {
                                    continue;
                                };
                                if m.ident.as_str() == version {
                                    for child in tcx.module_children(id) {
                                        define(child.ident.as_str());
                                        count += 1;
                                    }
                                }
                            }
                        }
                        if count == 0 {
                            return Ok(vec![]);
                        }
                        continue;
                    }
                    ItemKind::Use(path, UseKind::Single(_)) => {
                        let terminated = at(it.span.source_callsite()).is_none_or(|s| {
                            file.text.as_bytes().get(s.end.wrapping_sub(1)) == Some(&b';')
                        });
                        !terminated
                            || path.res.type_ns.is_some_and(|r| {
                                matches!(r, Res::Def(DefKind::Trait | DefKind::TraitAlias, _))
                            })
                    }
                    ItemKind::Mod(_, m) => !it.span.contains(m.spans.inner_span),
                    _ => match tcx.def_kind(id) {
                        DefKind::Fn
                        | DefKind::TyAlias
                        | DefKind::Struct
                        | DefKind::Enum
                        | DefKind::Union
                        | DefKind::Const { .. }
                        | DefKind::Static { .. }
                        | DefKind::Impl { of_trait: false } => false,
                        DefKind::Impl { of_trait: true } => {
                            let data = tcx.def_span(id).ctxt().outer_expn_data();
                            !matches!(data.kind, ExpnKind::Macro(MacroKind::Derive, _))
                                || !tcx.is_automatically_derived(id.to_def_id())
                                || !data.macro_def_id.is_some_and(|d| {
                                    rustc_hir::find_attr!(tcx, d, RustcBuiltinMacro { .. })
                                })
                        }
                        _ => true,
                    },
                };
                (it.span, risk)
            }
            Node::ImplItem(it) => {
                let risk = !it.span.from_expansion()
                    && (input.unicode || !input.single.contains(it.ident.as_str()));
                (it.span, risk)
            }
            _ => continue,
        };
        if risk {
            if let Some(s) = at(span.source_callsite()) {
                effects.insert(s.start);
            }
            continue;
        }
        let Some(s) = at(span).filter(|s| input.hides.contains(&s.first)) else {
            continue;
        };
        let origin = tcx.expn_that_defined(id.to_def_id());
        if span.from_expansion()
            || !std::iter::successors(Some(origin), |e| {
                (!matches!(e.expn_data().kind, ExpnKind::Root)).then(|| e.expn_data().parent)
            })
            .all(|e| {
                let data = e.expn_data();
                match data.kind {
                    ExpnKind::Root => true,
                    ExpnKind::Macro(MacroKind::Attr, name) if name.as_str() == "derive" => data
                        .macro_def_id
                        .is_some_and(|m| rustc_hir::find_attr!(tcx, m, RustcBuiltinMacro { .. })),
                    _ => false,
                }
            })
        {
            continue;
        }
        let mut parents =
            std::iter::successors(tcx.opt_local_parent(id), |&p| tcx.opt_local_parent(p));
        if matches!(tcx.hir_node_by_def_id(id), Node::ImplItem(_))
            && parents
                .next()
                .is_none_or(|p| tcx.def_kind(p) != (DefKind::Impl { of_trait: false }))
        {
            continue;
        }
        if parents.all(|d| tcx.def_kind(d) == DefKind::Mod) {
            possible.push(s);
        }
    }
    for (byte, sym) in names {
        let name = sym.as_str();
        if matches!(name, "core" | "alloc" | "std")
            || rustc_hir::PrimTy::from_name(sym).is_some()
            || alternatives.contains(name)
            || tcx.sess.opts.externs.get(name).is_some()
        {
            effects.insert(byte);
        }
    }
    Ok(possible
        .into_iter()
        .map(|s| {
            let prefix = input.attributes.get(&s.start).copied().unwrap_or(s.start);
            (file.range(prefix, s.end).unwrap(), s.first)
        })
        .filter(|(s, _)| effects.range(s.start..s.end).next().is_none())
        .collect())
}

// Merge proposals by row. A surviving token on any of these rows
// vetoes the entire interval, as does either end of a cut comment.
fn omissions(
    input: &Input,
    mut items: Vec<(Site, usize)>,
) -> (BTreeSet<usize>, Vec<(Site, usize)>) {
    items.sort_by_key(|(s, _)| (s.start, std::cmp::Reverse(s.end)));
    let mut groups: Vec<(usize, usize, Vec<(Site, usize)>)> = vec![];
    for (s, row) in items {
        if groups.last().is_none_or(|&(_, end, _)| end < s.first) {
            groups.push((s.first, s.last, vec![]));
        }
        let (_, last, items) = groups.last_mut().unwrap();
        *last = (*last).max(s.last);
        if items.last().is_none_or(|&(i, _)| i.end < s.end) {
            items.push((s, row));
        }
    }
    let mut lines = BTreeSet::new();
    let mut covers = vec![];
    'group: for (start, end, items) in groups {
        let i = input.tokens.partition_point(|(_, s)| s.last < start);
        for &(kind, s) in input.tokens[i..].iter().take_while(|(_, s)| s.first <= end) {
            if s.first < start || s.last > end {
                continue 'group;
            }
            if matches!(
                kind,
                K::LineComment { doc_style: None }
                    | K::BlockComment {
                        doc_style: None,
                        ..
                    }
            ) {
                continue;
            }
            let j = items.partition_point(|(c, _)| c.end < s.end);
            if items.get(j).is_none_or(|(c, _)| c.start > s.start) {
                continue 'group;
            }
        }
        lines.extend(start..=end);
        covers.extend(items);
    }
    (lines, covers)
}

pub(super) fn inspect(
    tcx: TyCtxt<'_>,
    file: &File,
    locate: impl Fn(Span) -> Option<Site> + Copy,
    records: &[Record],
) -> Result<()> {
    let input = if file.text.contains("rustviz") {
        Input::parse(file)?
    } else {
        Input::default()
    };
    let plan = &file.author;
    ensure!(
        input.ends == plan.ends && input.skips == plan.skip,
        "wrong directive or source prefix"
    );
    let (lines, hidden) = omissions(&input, candidates(tcx, file, &input, locate)?);
    ensure!(lines == plan.hidden, "wrong hidden rows");
    let mut skip = vec![];
    if !input.skips.is_empty() {
        for r in records {
            if !matches!(
                tcx.expn_that_defined(r.def.to_def_id()).expn_data().kind,
                ExpnKind::Root
            ) {
                continue;
            }
            let span = match tcx.hir_node_by_def_id(r.def) {
                Node::Item(item) => item.span,
                Node::ImplItem(item) => item.span,
                Node::TraitItem(item) => item.span,
                _ => bail!("missing item for skip"),
            };
            if let Some(s) =
                locate(span).filter(|s| !span.from_expansion() && input.skips.contains(&s.first))
            {
                if skip
                    .last()
                    .is_none_or(|&(outer, _): &(Site, usize)| outer.end < s.end)
                {
                    skip.push((s, s.first));
                }
            }
        }
    }
    let mut choices = BTreeMap::new();
    for r in records {
        for (erased, cover) in [(true, &hidden), (false, &skip)] {
            let first = cover.partition_point(|(s, _)| s.end <= r.heading.start);
            if let Some(&(s, line)) = cover.get(first) {
                if s.start <= r.heading.start && r.heading.end <= s.end {
                    choices.insert(
                        r.owner,
                        Decision::Author {
                            line,
                            hidden: erased,
                        },
                    );
                    break;
                }
            }
        }
    }
    ensure!(plan.owners == choices, "wrong author inventory");
    Ok(())
}
