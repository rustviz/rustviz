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
    // Last non-trivia token end before each written closing brace.
    before_close: BTreeMap<usize, usize>,
    markers: BTreeMap<usize, Marker>,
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
        let mut selected = Self {
            start: file.start_pos,
            path: match &file.name {
                FileName::Real(real) => real.local_path().map(|p| p.to_owned()),
                _ => None,
            },
            text,
            lines,
            hidden: BTreeSet::new(),
            before_close: BTreeMap::new(),
            markers: BTreeMap::new(),
        };
        selected.index();
        Some(selected)
    }

    // Lex once, even when the last expression of a block contains
    // many more blocks. Comments cannot supply a brace or a value.
    fn index(&mut self) {
        let mut offset = rustc_lexer::strip_shebang(&self.text).unwrap_or(0);
        let mut last = offset;
        for token in tokenize(&self.text[offset..], FrontmatterAllowed::Yes) {
            let end = offset + token.len as usize;
            if token.kind == K::CloseBrace {
                self.before_close.insert(offset, last);
            }
            match token.kind {
                K::LineComment { doc_style: None } => {
                    if let Some(kind) = marker(&self.text[offset..end]) {
                        self.markers.insert(self.line(offset), kind);
                    }
                }
                K::Whitespace | K::BlockComment { .. } | K::LineComment { .. } => (),
                _ => last = end,
            }
            offset = end;
        }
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
        self.range(start, end)
    }

    pub fn range(&self, start: usize, end: usize) -> Option<Site> {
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

    // Compare a proposed link to the raw operand coordinates in
    // the selected source file. Do not pass either through written.
    pub(super) fn exact(&self, link: Site, operand: Span) -> bool {
        !operand.is_dummy()
            && link.start < link.end
            && self.text.get(link.start..link.end).is_some()
            && (self.start.0 as usize).checked_add(link.start) == Some(operand.lo().0 as usize)
            && (self.start.0 as usize).checked_add(link.end) == Some(operand.hi().0 as usize)
            && self.line(link.start) == link.first
            && self.line(link.end - 1) == link.last
    }

    pub fn statements(&self, span: Span) -> Check<Statements<'_>> {
        let block = self.written(span)?;
        Ok(Statements {
            file: self,
            span,
            block,
            start: block.start + 1,
        })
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

    // For an implicit receiver the debug span includes the ampersand
    // and any written lifetime. A comment can also contain "self".
    pub fn binding(&self, span: Span, name: rustc_span::Symbol) -> Check<Site> {
        if name != rustc_span::kw::SelfLower {
            return self.token(span, false);
        }
        let range = self.written(span)?;
        self.keyword(range.start, range.end, "self")
            .ok_or((Reason::MissingSource, span))
    }

    // Parentheses belong to an expression span. Locate the keyword
    // itself in the small interval left by its two neighbours.
    pub fn keyword(&self, mut start: usize, end: usize, name: &str) -> Option<Site> {
        for t in tokenize(self.text.get(start..end)?, FrontmatterAllowed::No) {
            let next = start + t.len as usize;
            if t.kind == K::Ident && &self.text[start..next] == name {
                let line = self.line(start);
                return Some(Site {
                    start,
                    end: next,
                    first: line,
                    last: line,
                });
            }
            start = next;
        }
        None
    }

    pub fn snippet(&self, s: Site) -> &str {
        &self.text[s.start..s.end]
    }
}

/// Statement boundaries in one block. The cursor advances over
/// statements, never over the producers of their values.
pub(super) struct Statements<'a> {
    file: &'a File,
    span: Span,
    pub block: Site,
    start: usize,
}

impl Statements<'_> {
    pub fn next(&mut self, s: &rustc_hir::Stmt<'_>) -> Check<Site> {
        let mut span = s.span.source_callsite();
        // An expanded statement can retain just the invocation.
        // The drop of an unkept String needs the actual semicolon.
        if s.span.from_expansion() && matches!(s.kind, rustc_hir::StmtKind::Semi(_)) {
            let from = self.file.written(span)?.end;
            let mut hi = span.hi();
            for t in tokenize(&self.file.text[from..], FrontmatterAllowed::No) {
                hi = hi + BytePos(t.len);
                match t.kind {
                    K::Whitespace
                    | K::BlockComment { .. }
                    | K::LineComment { .. }
                    | K::CloseParen => continue,
                    K::Semi => span = span.with_hi(hi),
                    _ => (),
                }
                break;
            }
        }
        let site = self.file.written(span)?;
        self.start = site.end;
        Ok(site)
    }

    // HIR tells us whether there is a tail. Take its full extent
    // from the suffix of the block, independently of its expression
    // form and of any grouping lost during expansion.
    pub fn tail(self) -> Check<Site> {
        let error = (Reason::MissingSource, self.span);
        let &end = self
            .file
            .before_close
            .get(&(self.block.end - 1))
            .ok_or(error)?;
        let suffix = self.file.text.get(self.start..end).ok_or(error)?;
        let mut start = self.start;
        for token in tokenize(suffix, FrontmatterAllowed::No) {
            if !matches!(
                token.kind,
                K::Whitespace | K::LineComment { .. } | K::BlockComment { .. } | K::Semi
            ) {
                break;
            }
            start += token.len as usize;
        }
        if start >= end {
            return Err(error);
        }
        self.file.range(start, end).ok_or(error)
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
        let markers = self.markers.clone();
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

#[test]
fn replay_refuses_a_tail_that_absorbed_trailing_trivia() {
    compiler_test::with_compiler("12/formatting", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        // The cursor now includes the newline and indentation up to
        // each brace. For the unit tail this loses a valid insertion.
        // For the String result no line changes. Both extents are wrong.
        for (&brace, end) in &mut file.before_close {
            *end = brace;
        }
        for name in ["label", "together"] {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == name)
                .unwrap();
            let written = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let history = values::evaluate(&written).unwrap();
            assert!(matches!(
                replay::check(tcx, &file, def, &written, &history, &chain),
                Err(replay::Error::Different {
                    section: "closes",
                    ..
                })
            ));
        }
    });
}

#[test]
fn each_statement_must_end_at_its_own_last_token() {
    use written::{Action, Form};
    for (source, name) in [("21/braces", "ready"), ("21/positions", "after")] {
        compiler_test::with_compiler(source, move |tcx| {
            let file = File::select(tcx, None).unwrap();
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == name)
                .unwrap();
            let mut f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let program = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let Action::Evaluate(e) = &mut f.body.statements[0].action else {
                panic!()
            };
            let Form::Choose { arms, .. } = &mut e.form else {
                panic!()
            };
            let Form::Block(inner) = &mut arms[0].body.as_mut().unwrap().form else {
                panic!()
            };
            // Count the space all the way to the right brace as part
            // of the statement. Only the first version loses a break.
            let s = &mut inner.statements[0];
            assert!(s.site.end < inner.block.end - 1);
            assert_eq!(s.complete < inner.block.last, name == "ready");
            s.site.end = inner.block.end - 1;
            s.site.last = inner.block.last;
            s.complete = s.site.last;
            let history = values::evaluate(&f).unwrap();
            assert!(matches!(
                replay::check(tcx, &file, def, &f, &history, &program),
                Err(replay::Error::Different {
                    section: "closes",
                    ..
                })
            ));
        });
    }
}
