//! Addresses always refer to the same normalized file rustc compiled.
//! Row numbers start at one. Byte ranges are half-open UTF-8 offsets.
use super::{inputs::Identity, *};
use rustc_hir::def_id::CRATE_DEF_ID;
use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
use rustc_span::{BytePos, FileName, RelativeBytePos, SourceFile};
use std::collections::BTreeMap;
use std::sync::Arc;

/// A decimal field is an identifier to the parser. In `t.0.1` the
/// lexer can hand it both names as one literal, or just `0.` if a
/// space follows. Refine only after one field dot. A floating point
/// literal, including one after a range operator, keeps its own token.
/// The three pieces partition the original UTF-8 byte range.
pub(super) fn selector_tokens(
    text: &str,
    front: FrontmatterAllowed,
) -> impl Iterator<Item = rustc_lexer::Token> + '_ {
    use rustc_lexer::Token;
    let mut pos = 0;
    let mut dots = 0usize;
    tokenize(text, front).flat_map(move |token| {
        let start = pos;
        pos += token.len as usize;
        let kind = token.kind;
        let mut pieces = [Some(token), None, None];
        match kind {
            K::Dot => dots += 1,
            K::Whitespace | K::LineComment { .. } | K::BlockComment { .. } => (),
            K::Literal { .. } if dots == 1 => {
                dots = 0;
                let raw = &text[start..pos];
                let (first, rest) = raw.split_once('.').unwrap_or((raw, ""));
                if !first.is_empty()
                    && first
                        .bytes()
                        .chain(rest.bytes())
                        .all(|c| c.is_ascii_digit())
                {
                    pieces[0] = Some(Token {
                        kind: K::Ident,
                        len: first.len() as u32,
                    });
                    if first.len() != raw.len() {
                        pieces[1] = Some(Token {
                            kind: K::Dot,
                            len: 1,
                        });
                        if rest.is_empty() {
                            dots = 1;
                        } else {
                            pieces[2] = Some(Token {
                                kind: K::Ident,
                                len: rest.len() as u32,
                            });
                        }
                    }
                }
            }
            _ => dots = 0,
        }
        pieces.into_iter().flatten()
    })
}

pub(super) struct File {
    starts: Vec<BytePos>,
    // The instruction reader uses rustc's own byte and row index.
    original: Arc<SourceFile>,
    pub inputs: Vec<Identity>,
    pub identity: Option<Identity>,
    pub path: Option<std::path::PathBuf>,
    pub text: String,
    pub lines: Vec<usize>,
    pub author: author::Plan,
    pub names: BTreeMap<u32, Option<whole::Title>>,
    // Last non-trivia token end before each written closing brace.
    before_close: BTreeMap<usize, usize>,
    // Opening parenthesis to (end of pair, end of contents).
    parentheses: BTreeMap<usize, (usize, usize)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(super) struct Site {
    pub first: usize,
    pub last: usize,
    pub start: usize,
    pub end: usize,
}

// XML 1.0 forbids some code points. The listing puts one
// visible character in their place. Such a listing cannot be
// the source of an ownership explanation.
pub(super) fn xml_char(c: char) -> char {
    match c {
        '\t' | '\n' | '\r' => c,
        '\0'..='\u{1f}' => char::from_u32(0x2400 + u32::from(c)).unwrap(),
        '\u{fffe}' | '\u{ffff}' => '\u{fffd}',
        _ => c,
    }
}

impl File {
    pub fn select(tcx: TyCtxt<'_>, wanted: Option<&str>, inputs: Vec<Identity>) -> Option<Self> {
        let map = tcx.sess.source_map();
        let file = match wanted {
            None => map.lookup_source_file(tcx.def_span(CRATE_DEF_ID).lo()),
            Some(path) => {
                let path = Identity::of(path.as_ref()).ok()?;
                map.files()
                    .iter()
                    .find(|f| {
                        if f.is_imported() || f.src.is_none() {
                            return false;
                        }
                        let FileName::Real(real) = &f.name else {
                            return false;
                        };
                        real.local_path()
                            .and_then(|p| Identity::of(p).ok())
                            .as_ref()
                            == Some(&path)
                    })?
                    .clone()
            }
        };
        let text = file.src.as_deref()?.clone();
        let mut lines = vec![0];
        lines.extend(text.match_indices('\n').map(|(i, _)| i + 1));
        let path = match &file.name {
            FileName::Real(real) => real.local_path().map(|p| p.to_owned()),
            _ => None,
        };
        // Two module paths can allocate different SourceFiles for
        // the same bytes. Normalize every matching range. Refuse a
        // selection whose contents changed between those readings.
        let mut starts = vec![file.start_pos];
        let identity = path.as_deref().map(Identity::of).transpose().ok()?;
        if let Some(selected) = &identity {
            if !inputs.contains(selected) {
                return None;
            }
            for other in map.files().iter() {
                if other.start_pos == file.start_pos || other.is_imported() {
                    continue;
                }
                if let FileName::Real(real) = &other.name {
                    if real
                        .local_path()
                        .and_then(|p| Identity::of(p).ok())
                        .as_ref()
                        == Some(selected)
                    {
                        if other.src.as_deref() != Some(&text) {
                            return None;
                        }
                        starts.push(other.start_pos);
                    }
                }
            }
        }
        starts.sort_unstable();
        let mut selected = Self {
            starts,
            original: file,
            path,
            inputs,
            identity,
            text,
            lines,
            author: Default::default(),
            names: BTreeMap::new(),
            before_close: BTreeMap::new(),
            parentheses: BTreeMap::new(),
        };
        selected.index();
        Some(selected)
    }

    // Lex once, even when the last expression of a block contains
    // many more blocks. Comments cannot supply a brace or a value.
    fn index(&mut self) {
        let mut offset = rustc_lexer::strip_shebang(&self.text).unwrap_or(0);
        let mut last = offset;
        let mut opens = Vec::new();
        for token in tokenize(&self.text[offset..], FrontmatterAllowed::Yes) {
            let end = offset + token.len as usize;
            match token.kind {
                K::CloseBrace => {
                    self.before_close.insert(offset, last);
                }
                K::OpenParen => opens.push(offset),
                K::CloseParen => {
                    if let Some(open) = opens.pop() {
                        self.parentheses.insert(open, (end, last));
                    }
                }
                _ => (),
            }
            match token.kind {
                K::Whitespace | K::BlockComment { .. } | K::LineComment { .. } => (),
                _ => last = end,
            }
            offset = end;
        }
    }

    // An expression owns its arguments, field list or tuple delimiters.
    // Peel only pairs enclosing the entire expression. A tuple, including
    // (), keeps its innermost enclosing pair. The lexical extent elsewhere
    // still includes all the grouping, e.g. for a statement or field.
    pub fn ungrouped(&self, e: &rustc_hir::Expr<'_>) -> Check<Site> {
        let site = self.written(e.span)?;
        let tuple = matches!(e.kind, rustc_hir::ExprKind::Tup(_));
        let missing = (Reason::MissingSource, e.span);
        let mut pair = None;
        let mut at = site.start;
        let mut end = site.end;
        for t in tokenize(self.snippet(site), FrontmatterAllowed::No) {
            if at >= end {
                break;
            }
            let start = at;
            at += t.len as usize;
            if matches!(
                t.kind,
                K::Whitespace | K::BlockComment { .. } | K::LineComment { .. }
            ) {
                continue;
            }
            let here = self.range(start, end).ok_or(missing)?;
            if let Some(&(close, last)) = self.parentheses.get(&start) {
                if close == end {
                    pair = Some(here);
                    end = last;
                    continue;
                }
            }
            if !tuple {
                return Ok(here);
            }
            break;
        }
        pair.filter(|_| tuple).ok_or(missing)
    }

    fn line(&self, byte: usize) -> usize {
        self.lines.partition_point(|&start| start <= byte)
    }

    pub fn site(&self, span: Span) -> Option<Site> {
        if span.is_dummy() {
            return None;
        }
        let n = self.starts.partition_point(|&b| b <= span.lo());
        let base = self.starts.get(n.checked_sub(1)?)?.0;
        let start = span.lo().0.checked_sub(base)? as usize;
        let end = span.hi().0.checked_sub(base)? as usize;
        self.range(start, end)
    }

    pub fn reused(&self) -> bool {
        self.starts.len() > 1
            || self.identity.as_ref().is_some_and(|selected| {
                self.inputs
                    .iter()
                    .filter(|id| *id == selected)
                    .nth(1)
                    .is_some()
            })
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

    pub fn statements(&self, span: Span) -> Check<Statements<'_>> {
        let block = self.written(span)?;
        Ok(Statements {
            file: self,
            span,
            block,
            start: block.start + 1,
        })
    }

    // The replay only runs on a single occurrence. Use the
    // compiler's original source and line table, independently of
    // the editable ranges and slices of the source proposal.
    pub fn original_site(&self, span: Span) -> Option<Site> {
        let source = &self.original;
        if span.is_dummy() || !source.contains(span.lo()) || !source.contains(span.hi()) {
            return None;
        }
        let first = source.relative_position(span.lo());
        let end = source.relative_position(span.hi());
        let last = RelativeBytePos(end.0.saturating_sub(1).max(first.0));
        let site = Site {
            start: first.0 as usize,
            end: end.0 as usize,
            first: source.lookup_line(first)? + 1,
            last: source.lookup_line(last)? + 1,
        };
        self.original_text(site)?;
        Some(site)
    }

    pub fn original_text(&self, site: Site) -> Option<&str> {
        self.original.src.as_ref()?.get(site.start..site.end)
    }

    /// Read a field operand at an instruction. Rustc retains
    /// parentheses. An explicit address has an ampersand while
    /// an adjusted receiver spans the place alone.
    pub fn projected(
        &self,
        span: Span,
        address: Option<history::BorrowKind>,
        through: bool,
    ) -> Option<(Site, Site)> {
        use history::BorrowKind::*;
        // The instruction of an expanded format carries the macro
        // context. Its caller separately checks the original tokens
        // against exactly one argument of the invocation.
        let text = self.original_text(self.original_site(span)?)?;
        let mut at = span.lo();
        let mut tokens = vec![];
        for t in selector_tokens(text, FrontmatterAllowed::No) {
            let here = span.with_lo(at).with_hi(at + BytePos(t.len));
            at = here.hi();
            match t.kind {
                K::Whitespace
                | K::LineComment { .. }
                | K::BlockComment { .. }
                | K::OpenParen
                | K::CloseParen => continue,
                K::And if address.is_some() && tokens.is_empty() => {
                    tokens.push((K::And, self.original_site(here)?))
                }
                K::Star if through => tokens.push((t.kind, self.original_site(here)?)),
                K::Ident | K::RawIdent | K::Dot => tokens.push((t.kind, self.original_site(here)?)),
                _ => return None,
            }
            if tokens.len() > history::Selection::MAX_BYTES + 3 {
                return None;
            }
        }
        let tail = match (address, &tokens[..]) {
            (Some(Mutable), [(K::And, _), (K::Ident, word), tail @ ..])
                if self.original_text(*word)? == "mut" =>
            {
                tail
            }
            (Some(Shared), [(K::And, _), tail @ ..]) => tail,
            (None | Some(Shared | Reserved), tail) => tail,
            _ => return None,
        };
        let tail = match tail {
            [(K::Star, _), more @ ..] => more,
            _ => tail,
        };
        match tail {
            [(K::Ident | K::RawIdent, base), (K::Dot, _), .., (K::Ident | K::RawIdent, member)] => {
                Some((*base, *member))
            }
            _ => None,
        }
    }

    /// Recover the entire trail even for a store where the destination
    /// may be supplied separately from the instruction's source span.
    pub fn links(&self, root: Site, last: Site) -> Option<Vec<Site>> {
        let mut pos = root.end;
        let text = self.original_text(self.range(pos, last.end)?)?;
        let mut dot = true;
        let mut fields = vec![];
        for t in selector_tokens(text, FrontmatterAllowed::No) {
            let start = pos;
            pos += t.len as usize;
            match t.kind {
                K::Whitespace | K::LineComment { .. } | K::BlockComment { .. } | K::CloseParen => {
                    continue
                }
                K::Dot if dot => dot = false,
                K::Ident | K::RawIdent if !dot => {
                    fields.push(self.range(start, pos)?);
                    dot = true;
                }
                _ => return None,
            }
        }
        (dot && fields.last() == Some(&last)).then_some(fields)
    }

    // A debug location for an implicit receiver covers the entire
    // parameter, including its reference type. The declaration and
    // the local both have to identify this one token.
    pub fn binding_token(&self, span: Span, name: rustc_span::Symbol) -> Check<Site> {
        if name.as_str() != "self" {
            return self.token(span, false);
        }
        let word = self.operand_token(span, false, true)?;
        if self.original_text(word) != Some("self") {
            return Err((Reason::Pattern, span));
        }
        Ok(word)
    }

    // Read the actual MIR operand. Its enclosing parentheses have been
    // kept in the span. For an identifier or a literal we need just the
    // first meaningful token. For a callee retain the whole path.
    pub fn token(&self, span: Span, path: bool) -> Check<Site> {
        self.operand_token(span, path, false)
    }

    fn operand_token(&self, span: Span, path: bool, receiver: bool) -> Check<Site> {
        if span.from_expansion() {
            return Err((Reason::Expansion, span));
        }
        let missing = (Reason::MissingSource, span);
        let exact = |s| self.original_site(s).ok_or(missing);
        let text = self.original_text(exact(span)?).ok_or(missing)?;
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
            if (receiver && t.kind == K::And)
                || (t.kind == K::Ident && self.original_text(exact(here)?) == Some("mut"))
            {
                continue;
            }
            if !path {
                return exact(here);
            }
            range = Some(range.map_or(here, |s| s.to(here)));
        }
        exact(range.ok_or(missing)?)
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

#[test]
fn replay_refuses_a_tail_that_absorbed_trailing_trivia() {
    compiler_test::with_compiler("12/formatting", |tcx, mut file| {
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
fn split_decimal_selectors_but_leave_other_literals_intact() {
    let input = "é.0.10.2 + v.0. /* here */ 1 + f(0.1, 1e-2, 1..2.3, \"v.0.1\")";
    let mut at = 0;
    let mut names = vec![];
    let mut numbers = vec![];
    for t in selector_tokens(input, FrontmatterAllowed::No) {
        let start = at;
        at += t.len as usize;
        match t.kind {
            K::Ident => names.push(&input[start..at]),
            K::Literal { .. } => numbers.push(&input[start..at]),
            _ => (),
        }
    }
    assert_eq!(at, input.len());
    assert_eq!(names, ["é", "0", "10", "2", "v", "0", "1", "f"]);
    assert_eq!(numbers, ["0.1", "1e-2", "1", "2.3", "\"v.0.1\""]);
}
