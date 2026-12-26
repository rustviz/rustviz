//! One file as loaded by the compiler. Lex its normalized text once.
//! Source offsets remain in that file even when a marker removes the
//! end of a line or panel layout hides a whole item.
use rustc_hir::def_id::CRATE_DEF_ID;
use rustc_lexer::{tokenize, FrontmatterAllowed, LiteralKind, TokenKind};
use rustc_middle::ty::TyCtxt;
use rustc_span::{BytePos, FileName, Span};
use rustviz_page::{
    code::{CodeLines, Word},
    syntax::{Class, Syntax},
};
use std::{
    collections::BTreeMap,
    ops::Range,
    path::PathBuf,
    rc::Rc,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SkipKind {
    Skip,
    Hide,
}

type Markers = BTreeMap<usize, (usize, SkipKind)>;

fn marker(text: &str) -> Option<SkipKind> {
    let body = text
        .strip_prefix("//")?
        .trim_start()
        .strip_prefix("rustviz")?
        .trim_start()
        .strip_prefix(':')?;
    match body.split_whitespace().next()? {
        "skip" => Some(SkipKind::Skip),
        "hide" => Some(SkipKind::Hide),
        _ => None,
    }
}

struct Token {
    bytes: Range<usize>,
    identifier: bool,
}

/// Identifiers and literals, in source order. The panel and every
/// body in a file share the same boundaries in normalized input.
#[derive(Clone, Default)]
pub(super) struct Lexemes(Rc<[Token]>);

impl Lexemes {
    fn ending_at(&self, hi: usize) -> Option<&Token> {
        let i = self.0.binary_search_by_key(&hi, |t| t.bytes.end).ok()?;
        Some(&self.0[i])
    }

    /// MIR sometimes marks the last character, even for a nonempty
    /// span. Preserve the end, any longer selection and interior
    /// captures (such as a name inside a format string).
    pub(super) fn start(&self, lo: usize, hi: usize) -> usize {
        self.ending_at(hi).map_or(lo, |t| lo.min(t.bytes.start))
    }
}

#[derive(Default)]
pub(crate) struct Tokens {
    pub syntax: Syntax,
    markers: Markers,
    pub(super) lexemes: Lexemes,
    strings: Vec<Range<usize>>,
}

impl Tokens {
    pub fn read(text: &str) -> Self {
        let mut tokens = Self::default();
        let starts = &mut tokens.syntax.starts;
        starts.push(0);
        starts.extend(text.match_indices('\n').map(|(at, _)| at + 1));
        let mut at = 0;
        let mut words = Vec::new();
        for token in tokenize(text, FrontmatterAllowed::No) {
            let a = at;
            at += token.len as usize;
            let part = &text[a..at];
            match token.kind {
                TokenKind::Ident | TokenKind::RawIdent => {
                    words.push(Token { bytes: a..at, identifier: true });
                }
                TokenKind::LineComment { .. } | TokenKind::BlockComment { .. } => {
                    if let TokenKind::LineComment { doc_style: None } = token.kind {
                        if let Some(kind) = marker(part) {
                            let row = starts.partition_point(|&p| p <= a);
                            tokens.markers.insert(row, (a - starts[row - 1], kind));
                        }
                    }
                    tokens.syntax.spans.push((a..at, Class::Comment));
                }
                TokenKind::Literal { kind, suffix_start } => {
                    use LiteralKind::*;
                    words.push(Token { bytes: a..at, identifier: false });
                    let body = a..a + suffix_start as usize;
                    if matches!(
                        kind,
                        Str { terminated: true } | RawStr { n_hashes: Some(_) }
                    ) {
                        tokens.strings.push(body.clone());
                    }
                    if matches!(
                        kind,
                        Str { .. }
                            | ByteStr { .. }
                            | CStr { .. }
                            | RawStr { .. }
                            | RawByteStr { .. }
                            | RawCStr { .. }
                    ) {
                        tokens.syntax.spans.push((body, Class::Str));
                    }
                }
                _ => {}
            }
        }
        tokens.lexemes = Lexemes(words.into());
        tokens
    }
}

impl super::Sources<'_> {
    pub fn for_file(file: &Source) -> Self {
        let mut sources = Self::default();
        sources.names.skip_rows.extend(file.skip_rows());
        sources.lexemes.get_mut().insert(file.start, file.tokens.lexemes.clone());
        sources
    }

    // Table-only callers can read a body without selecting a panel.
    pub(super) fn lexemes(&self, file: &rustc_span::SourceFile) -> Lexemes {
        self.lexemes.borrow_mut().entry(file.start_pos).or_insert_with(|| {
            file.src.as_ref().map(|text| Tokens::read(text).lexemes).unwrap_or_default()
        }).clone()
    }
}

/// The independent inventory can run without constructing a page.
pub(crate) fn source_markers(text: &str) -> Markers {
    if text.contains("rustviz") {
        Tokens::read(text).markers
    } else {
        Markers::new()
    }
}

pub(crate) struct Source {
    pub path: PathBuf,
    start: BytePos,
    end: BytePos,
    pub lines: BTreeMap<usize, String>,
    pub tokens: Tokens,
}

impl Source {
    pub fn select(tcx: TyCtxt<'_>, wanted: Option<&str>) -> Option<Self> {
        let map = tcx.sess.source_map();
        let local = |name: &FileName| match name {
            FileName::Real(file) => file.local_path().map(|p| p.to_path_buf()),
            _ => None,
        };
        let file = if let Some(wanted) = wanted {
            let requested = std::fs::canonicalize(wanted).ok()?;
            map.files()
                .iter()
                .find(|file| {
                    file.src.is_some()
                        && local(&file.name)
                            .and_then(|path| std::fs::canonicalize(path).ok())
                            .is_some_and(|p| p == requested)
                })
                .cloned()?
        } else {
            map.lookup_source_file(tcx.def_span(CRATE_DEF_ID).lo())
        };
        let path = local(&file.name).unwrap_or_else(|| PathBuf::from("src/lib.rs"));
        let text = file.src.as_deref()?;
        let tokens = Tokens::read(text);
        let lines = text
            .lines()
            .enumerate()
            .map(|(i, line)| {
                let row = i + 1;
                let shown = match tokens.markers.get(&row) {
                    Some(&(cut, _)) => line[..cut].trim_end(),
                    None => line,
                };
                // The private subscript delimiters used in column labels
                // cannot also appear as literal delimiters in marked text.
                (row, shown.replace(['\u{e000}', '\u{e001}'], "\u{fffd}"))
            })
            .collect();
        Some(Self {
            path,
            start: file.start_pos,
            end: file.end_position(),
            lines,
            tokens,
        })
    }

    pub fn has(&self, span: Span) -> bool {
        (self.start..=self.end).contains(&span.lo())
    }
    pub(super) fn skip_rows(&self) -> impl Iterator<Item = usize> + '_ {
        self.tokens.markers.iter().filter_map(|(&row, &(_, kind))|
            (kind == SkipKind::Skip).then_some(row))
    }
    pub fn marked(&self, row: usize) -> bool {
        self.tokens.markers.contains_key(&row)
    }
    pub fn hides(&self, row: usize) -> bool {
        matches!(self.tokens.markers.get(&row), Some((_, SkipKind::Hide)))
    }

    /// Byte offsets into exactly one line of this file. No round trip
    /// through display columns, UTF-8 character counts or the filesystem.
    pub fn range(&self, span: Span) -> Option<(usize, usize, usize)> {
        if !self.has(span) || span.hi() > self.end {
            return None;
        }
        let lo = (span.lo() - self.start).0 as usize;
        let hi = (span.hi() - self.start).0 as usize;
        let starts = &self.tokens.syntax.starts;
        let row = starts.partition_point(|&p| p <= lo);
        let begin = starts[row - 1];
        self.lines.get(&row)?.get(lo - begin..hi - begin)?;
        Some((row, lo - begin, hi - begin))
    }

    /// Only a HIR-resolved identifier or its precise capture in a
    /// format placeholder can be added to the highlighting pass.
    pub fn identifier(&self, (row, from, to): (usize, usize, usize)) -> bool {
        let base = self.tokens.syntax.starts[row - 1];
        let (a, z) = (base + from, base + to);
        if self.tokens.lexemes.ending_at(z).is_some_and(|t| t.identifier && t.bytes.start == a) {
            return true;
        }
        let line = self.lines[&row].as_bytes();
        if from == 0
            || line.get(from - 1) != Some(&b'{')
            || !matches!(line.get(to), Some(b'}' | b':'))
        {
            return false;
        }
        let strings = &self.tokens.strings;
        strings
            .get(strings.partition_point(|s| s.end <= a))
            .is_some_and(|s| s.start <= a && z < s.end)
    }

    pub fn mark(
        &self,
        code: &mut CodeLines,
        span: Span,
        function: bool,
        hash: impl FnOnce() -> u64,
    ) {
        if let Some((row, from, to)) = self.range(span) {
            code.add(
                row,
                Word {
                    from,
                    to,
                    hash: hash(),
                    function,
                },
            );
        }
    }

}
