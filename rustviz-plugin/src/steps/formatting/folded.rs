//! A single literal left out of the tuple by inline_literals.
//! Restrict the source language independently of the value rustc
//! formatted. No name can be an input here.
use super::*;

pub(in crate::steps) fn literal(file: &File, words: &[(K, Site)]) -> Option<Site> {
    let start = words.first()?.1.start;
    let end = words.last()?.1.end;
    let mut rest = words;
    let mut open = 0;
    loop {
        match rest {
            [(K::OpenParen, _), tail @ ..] => {
                open += 1;
                rest = tail
            }
            [(K::And, _), (K::Ident, m), tail @ ..] if file.snippet(*m) == "mut" => rest = tail,
            [(K::And, _), tail @ ..] => rest = tail,
            [(
                K::Literal {
                    kind:
                        LiteralKind::Int { .. } | LiteralKind::Str { .. } | LiteralKind::RawStr { .. },
                    ..
                },
                _,
            ), tail @ ..]
                if open == tail.len() && tail.iter().all(|(k, _)| *k == K::CloseParen) =>
            {
                return file.range(start, end)
            }
            _ => return None,
        }
    }
}
