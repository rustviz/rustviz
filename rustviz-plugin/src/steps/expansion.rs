//! A direct invocation has a resolved definition and a written
//! envelope. Both readers account for the bang of each envelope.
use super::{formatting, vectors, Check, File, Reason::Expansion, Site, Span, TyCtxt};
use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
use rustc_span::BytePos;

pub(super) enum Invocation {
    Format(formatting::Invocation),
    Vector(vectors::Invocation),
}

impl Invocation {
    pub fn read(tcx: TyCtxt<'_>, span: Span) -> Check<Self> {
        if let Some(v) = vectors::Invocation::read(tcx, span)? {
            Ok(Self::Vector(v))
        } else {
            formatting::Invocation::read(tcx, span).map(Self::Format)
        }
    }

    pub fn span(&self) -> Span {
        match self {
            Self::Format(f) => f.span,
            Self::Vector(v) => v.span,
        }
    }
}

pub(super) struct Tokens {
    pub path: Site,
    pub name: Site,
    pub bang: BytePos,
    pub body: Vec<(K, Span)>,
}

impl Tokens {
    pub fn read(file: &File, span: Span) -> Check<Self> {
        let range = file.written(span)?;
        let mut at = span.lo();
        let mut words = Vec::new();
        for t in tokenize(file.snippet(range), FrontmatterAllowed::No) {
            let start = at;
            at = at + BytePos(t.len);
            if !matches!(
                t.kind,
                K::Whitespace
                    | K::LineComment { doc_style: None }
                    | K::BlockComment {
                        doc_style: None,
                        ..
                    }
            ) {
                words.push((t.kind, span.with_lo(start).with_hi(at)));
            }
        }
        let error = (Expansion, span);
        let i = words.iter().position(|(k, _)| *k == K::Bang).ok_or(error)?;
        let (path, tail) = words.split_at(i);
        if !matches!(path.last(), Some((K::Ident | K::RawIdent, _)))
            || path
                .iter()
                .any(|(k, _)| !matches!(k, K::Ident | K::RawIdent | K::Colon))
        {
            return Err(error);
        }
        let [(_, bang), (open, _), .., (close, _)] = tail else {
            return Err(error);
        };
        if !matches!(
            (open, close),
            (K::OpenParen, K::CloseParen)
                | (K::OpenBrace, K::CloseBrace)
                | (K::OpenBracket, K::CloseBracket)
        ) {
            return Err(error);
        }
        let name = file.written(path.last().ok_or(error)?.1)?;
        let path = file.written(path[0].1.to(*bang))?;
        let bang = bang.lo();
        words.pop();
        words.drain(..i + 2);
        Ok(Self {
            path,
            name,
            bang,
            body: words,
        })
    }
}
