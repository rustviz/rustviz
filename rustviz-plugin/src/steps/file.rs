//! Addresses always refer to the same normalized file rustc compiled.
//! Row numbers start at one. Byte ranges are half-open UTF-8 offsets.
use super::*;
use rustc_hir::{
    def_id::CRATE_DEF_ID,
    intravisit::{self, Visitor},
};
use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
use rustc_span::{BytePos, FileName};
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct File {
    start: BytePos,
    pub path: Option<std::path::PathBuf>,
    pub text: String,
    pub lines: Vec<usize>,
    pub hidden: BTreeSet<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(super) struct Site {
    pub first: usize,
    pub last: usize,
    pub start: usize,
    pub end: usize,
}

impl File {
    pub fn select(tcx: TyCtxt<'_>, wanted: Option<&str>) -> Option<Self> {
        let map = tcx.sess.source_map();
        let file = match wanted {
            None => map.lookup_source_file(tcx.def_span(CRATE_DEF_ID).lo()),
            Some(path) => {
                let path = std::fs::canonicalize(path).ok()?;
                map.files()
                    .iter()
                    .find(|f| {
                        let FileName::Real(real) = &f.name else {
                            return false;
                        };
                        real.local_path()
                            .and_then(|p| std::fs::canonicalize(p).ok())
                            .as_ref()
                            == Some(&path)
                    })?
                    .clone()
            }
        };
        let text = file.src.as_deref()?.clone();
        let mut lines = vec![0];
        lines.extend(text.match_indices('\n').map(|(i, _)| i + 1));
        Some(Self {
            start: file.start_pos,
            path: match &file.name {
                FileName::Real(real) => real.local_path().map(|p| p.to_owned()),
                _ => None,
            },
            text,
            lines,
            hidden: BTreeSet::new(),
        })
    }

    fn line(&self, byte: usize) -> usize {
        self.lines.partition_point(|&start| start <= byte)
    }

    pub fn site(&self, span: Span) -> Option<Site> {
        if span.is_dummy() {
            return None;
        }
        let start = span.lo().0.checked_sub(self.start.0)? as usize;
        let end = span.hi().0.checked_sub(self.start.0)? as usize;
        self.text.get(start..end)?;
        Some(Site {
            first: self.line(start),
            last: self.line(end.saturating_sub(1).max(start)),
            start,
            end,
        })
    }

    pub fn written(&self, span: Span) -> Check<Site> {
        if span.from_expansion() {
            return Err((Reason::Expansion, span));
        }
        self.site(span).ok_or((Reason::MissingSource, span))
    }

    // An expanded statement can have just the macro's call site,
    // without its semicolon. In particular the destruction of an
    // unkept format! result needs the real statement terminator.
    pub fn statement(&self, span: Span, semi: bool) -> Check<Site> {
        if !span.from_expansion() {
            return self.written(span);
        }
        let call = span.source_callsite();
        let site = self.written(call)?;
        if semi {
            let mut hi = call.hi();
            for t in tokenize(&self.text[site.end..], FrontmatterAllowed::No) {
                hi = hi + BytePos(t.len);
                match t.kind {
                    K::Whitespace
                    | K::BlockComment { .. }
                    | K::LineComment { .. }
                    | K::CloseParen => continue,
                    K::Semi => return self.written(call.with_hi(hi)),
                    _ => break,
                }
            }
        }
        Ok(site)
    }

    // A macro call site can lose all surrounding parentheses.
    // The last expression has no statement span to put them back.
    // Account for the entire suffix up to the block's closing brace.
    pub fn tail(&self, block: Site, start: usize, span: Span) -> Check<Site> {
        if !span.from_expansion() {
            return self.written(span);
        }
        let mut site = self.written(span.source_callsite())?;
        let error = (Reason::MissingSource, span);
        let prefix = self.text.get(start..site.start).ok_or(error)?;
        let suffix = self.text.get(site.end..block.end - 1).ok_or(error)?;
        let mut depth = 0;
        let mut at = start;
        for t in tokenize(prefix, FrontmatterAllowed::No) {
            match t.kind {
                K::Whitespace | K::LineComment { .. } | K::BlockComment { .. } => (),
                K::Semi if depth == 0 => (),
                K::OpenParen => {
                    if depth == 0 {
                        site.start = at;
                        site.first = self.line(at);
                    }
                    depth += 1;
                }
                _ => return Err(error),
            }
            at += t.len as usize;
        }
        at = site.end;
        for t in tokenize(suffix, FrontmatterAllowed::No) {
            at += t.len as usize;
            match t.kind {
                K::Whitespace | K::LineComment { .. } | K::BlockComment { .. } => (),
                K::CloseParen if depth > 0 => {
                    depth -= 1;
                    site.end = at;
                    site.last = self.line(at - 1);
                }
                _ => return Err(error),
            }
        }
        (depth == 0).then_some(site).ok_or(error)
    }

    // Read the actual MIR operand. Its enclosing parentheses have been
    // kept in the span. For an identifier or a literal we need just the
    // first meaningful token. For a callee retain the whole path.
    pub fn token(&self, span: Span, path: bool) -> Check<Site> {
        let text = self.snippet(self.written(span)?);
        let mut at = span.lo();
        let mut range: Option<Span> = None;
        for t in tokenize(text, FrontmatterAllowed::No) {
            let here = span.with_lo(at).with_hi(at + BytePos(t.len));
            at = here.hi();
            if matches!(
                t.kind,
                K::Whitespace
                    | K::LineComment { .. }
                    | K::BlockComment { .. }
                    | K::OpenParen
                    | K::CloseParen
            ) {
                continue;
            }
            if t.kind == K::Ident && self.snippet(self.written(here)?) == "mut" {
                continue;
            }
            if !path {
                return self.written(here);
            }
            range = Some(range.map_or(here, |s| s.to(here)));
        }
        self.written(range.ok_or((Reason::MissingSource, span))?)
    }

    pub fn snippet(&self, s: Site) -> &str {
        &self.text[s.start..s.end]
    }
}

#[derive(Clone, Copy)]
pub(super) struct Omission {
    pub line: usize,
    pub hidden: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Marker {
    Skip,
    Hide,
}

fn marker(text: &str) -> Option<Marker> {
    let body = text
        .strip_prefix("//")?
        .trim_start()
        .strip_prefix("rustviz")?
        .trim_start()
        .strip_prefix(':')?;
    match body.split_whitespace().next()? {
        "skip" => Some(Marker::Skip),
        "hide" => Some(Marker::Hide),
        _ => None,
    }
}

// A row with two declarations belongs to its last eligible one.
// The body visitor deliberately stops at a nested body. That body
// gets its own visit, with its actual enclosing type-check root.
struct Declarations<'a> {
    file: &'a File,
    markers: BTreeMap<usize, Marker>,
    last: BTreeMap<usize, (Site, u32)>,
    owner: u32,
}

impl Declarations<'_> {
    fn add(&mut self, span: Span, heading: bool) {
        let Ok(site) = self.file.written(span) else {
            return;
        };
        let line = site.first;
        let Some(&kind) = self.markers.get(&line) else {
            return;
        };
        if (heading || kind == Marker::Skip)
            && self
                .last
                .get(&line)
                .is_none_or(|(old, _)| old.start < site.start)
        {
            self.last.insert(line, (site, self.owner));
        }
    }
}

impl<'v> Visitor<'v> for Declarations<'_> {
    fn visit_local(&mut self, local: &'v rustc_hir::LetStmt<'v>) {
        self.add(local.span, false);
        intravisit::walk_local(self, local);
    }
}

impl File {
    pub fn omissions(
        &mut self,
        tcx: TyCtxt<'_>,
        owners: &[(LocalDefId, Site)],
    ) -> BTreeMap<u32, Omission> {
        let mut markers = BTreeMap::new();
        let mut offset = rustc_lexer::strip_shebang(&self.text).unwrap_or(0);
        for token in tokenize(&self.text[offset..], FrontmatterAllowed::Yes) {
            let end = offset + token.len as usize;
            if matches!(token.kind, K::LineComment { doc_style: None }) {
                if let Some(kind) = marker(&self.text[offset..end]) {
                    markers.insert(self.line(offset), kind);
                }
            }
            offset = end;
        }
        let mut out = BTreeMap::new();
        if markers.is_empty() {
            return out;
        }
        let mut decl = Declarations {
            file: self,
            markers,
            last: BTreeMap::new(),
            owner: 0,
        };
        let mut items = BTreeMap::new();
        for d in tcx.hir_body_owners() {
            let owner = tcx.typeck_root_def_id_local(d);
            // A local in a constant cannot silence a function.
            if !matches!(tcx.def_kind(owner), DefKind::Fn | DefKind::AssocFn) {
                continue;
            }
            decl.owner = owner.local_def_index.as_u32();
            let body = tcx.hir_body_owned_by(d);
            if let Some(sig) = tcx.hir_node_by_def_id(d).fn_sig() {
                decl.add(sig.span, true);
                let span = tcx
                    .hir_span(tcx.local_def_id_to_hir_id(d))
                    .to(body.value.span);
                if let Ok(site) = self.written(span) {
                    items.insert(decl.owner, site);
                }
            }
            decl.visit_body(body);
        }
        // A skip anywhere else in a body still silences the owner.
        // For a shared row prefer a declaration as above, otherwise
        // the innermost (rightmost) function covering the comment row.
        let mut covered = BTreeMap::new();
        for (&owner, &site) in &items {
            for (&row, &marker) in decl.markers.range(site.first..=site.last) {
                if marker == Marker::Skip && !decl.last.contains_key(&row) {
                    let winner = covered.entry(row).or_insert((site.start, owner));
                    *winner = (*winner).max((site.start, owner));
                }
            }
        }
        for (row, (_, owner)) in covered {
            decl.last.insert(row, (items[&owner], owner));
        }
        let mut hidden = Vec::new();
        for (&line, &(_, owner)) in &decl.last {
            out.entry(owner).or_insert(Omission {
                line,
                hidden: false,
            });
            if decl.markers[&line] == Marker::Hide {
                if let Some(&site) = items.get(&owner) {
                    hidden.push((line, site));
                }
            }
        }
        // Hiding an entire impl also hides the functions it contains.
        // A directive on a module is local to the module heading.
        for id in tcx.hir_free_items() {
            let item = tcx.hir_item(id);
            if matches!(
                item.kind,
                rustc_hir::ItemKind::Fn { .. } | rustc_hir::ItemKind::Mod(..)
            ) {
                continue;
            }
            let Ok(site) = self.written(item.span) else {
                continue;
            };
            if decl.markers.get(&site.first) == Some(&Marker::Hide)
                && !decl.last.contains_key(&site.first)
            {
                hidden.push((site.first, site));
            }
        }
        let mut omitted = BTreeSet::new();
        for (line, site) in hidden {
            let before = &self.text[self.lines[site.first - 1]..site.start];
            let after =
                &self.text[site.end..*self.lines.get(site.last).unwrap_or(&self.text.len())];
            let trivia = |s: &str| {
                tokenize(s, FrontmatterAllowed::No).all(|t| {
                    matches!(
                        t.kind,
                        K::Whitespace | K::LineComment { .. } | K::BlockComment { .. }
                    )
                })
            };
            // Preserve shared rows. Suppress the owner, but leave
            // the neighboring code in the eventual source panel.
            let hidden = trivia(before) && trivia(after);
            if hidden {
                omitted.extend(site.first..=site.last);
            }
            for &(id, span) in owners {
                if site.start <= span.start && span.end <= site.end {
                    out.insert(id.local_def_index.as_u32(), Omission { line, hidden });
                }
            }
        }
        // #[path] can load the same item several times. A directive
        // refers to the written declaration, hence to all its instances.
        let selected: BTreeMap<_, _> = out
            .iter()
            .filter_map(|(id, why)| {
                let s = items.get(id)?;
                Some(((s.start, s.end), *why))
            })
            .collect();
        for (owner, s) in items {
            if let Some(&why) = selected.get(&(s.start, s.end)) {
                out.insert(owner, why);
            }
        }
        self.hidden = omitted;
        out
    }
}
