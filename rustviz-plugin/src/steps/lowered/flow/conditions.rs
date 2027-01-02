//! In an if or while condition rustc lowers each leading Boolean ! by
//! interchanging the successors. The switch still has the span
//! of its actual operand. Recover the omitted prefix from that
//! span and the tokens, independently of the written tree.
use super::*;
use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
use rustc_span::BytePos;

pub(in crate::steps::lowered) struct Prefix {
    first: BytePos,
    pairs: usize,
    reversed: bool,
}

fn tokens(s: &str, mut position: BytePos) -> impl Iterator<Item = (K, BytePos, BytePos)> + '_ {
    tokenize(s, FrontmatterAllowed::No).filter_map(move |t| {
        let start = position;
        position = start + BytePos(t.len);
        (!matches!(
            t.kind,
            K::Whitespace | K::LineComment { .. } | K::BlockComment { .. }
        ))
        .then_some((t.kind, start, position))
    })
}

pub(in crate::steps::lowered) fn prefixes(
    span: Span,
    text: &str,
    bangs: &mut BTreeSet<BytePos>,
) -> Check<BTreeMap<BytePos, Prefix>> {
    let mut prefixes = BTreeMap::new();
    if bangs.is_empty() {
        return Ok(prefixes);
    }
    let mut iter = tokens(text, span.lo()).peekable();
    while let Some((kind, at, end)) = iter.next() {
        let word = &text[(at - span.lo()).0 as usize..(end - span.lo()).0 as usize];
        if kind != K::Ident || !matches!(word, "if" | "while") {
            continue;
        }
        let Some(&(_, first, _)) = iter.peek() else {
            break;
        };
        let mut pairs = 0;
        let mut reversed = false;
        let mut found = None;
        while let Some(&(kind, pos, _)) = iter.peek() {
            match kind {
                K::OpenParen => {
                    pairs += 1;
                    iter.next();
                }
                K::Bang if bangs.remove(&pos) => {
                    reversed = !reversed;
                    iter.next();
                    let &(_, operand, _) = iter.peek().ok_or((Branch, span))?;
                    found = Some((
                        operand,
                        Prefix {
                            first,
                            pairs,
                            reversed,
                        },
                    ));
                }
                _ => break,
            }
        }
        if let Some((operand, prefix)) = found {
            if prefixes.insert(operand, prefix).is_some() {
                return Err((Branch, span));
            }
        }
    }
    Ok(prefixes)
}

impl Prefix {
    pub(super) fn apply(&self, file: &File, at: Span, switch: &mut Switch) -> Check<()> {
        if switch.matching.is_some() || switch.then_value() != Some(true) {
            return Err((Branch, at));
        }
        let mut rest = tokens(&file.text[switch.test.end..], at.hi());
        let mut end = at.hi();
        // Parentheses beginning before the last bang belong to
        // the condition. Any later pair belongs to the operand.
        for _ in 0..self.pairs {
            let Some((K::CloseParen, _, close)) = rest.next() else {
                return Err((Branch, at));
            };
            end = close;
        }
        if !matches!(rest.next(), Some((K::OpenBrace, ..))) {
            return Err((Branch, at));
        }
        switch.test = file.written(at.with_lo(self.first).with_hi(end))?;
        if self.reversed {
            switch.cases.reverse();
        }
        Ok(())
    }
}

#[test]
fn an_empty_arm_still_needs_the_correct_edge() {
    use crate::steps::{compiler_test, lowered, replay, values, written};
    compiler_test::with_compiler("44/which_test", |tcx, file| {
        for (name, expected) in [("empty", &[false][..]), ("either", &[true, false][..])] {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == name)
                .unwrap();
            let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let h = values::evaluate(&f).unwrap();
            let mut p = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let mut decisions: Vec<_> = p.switches.values_mut().collect();
            decisions.sort_by_key(|s| s.test.start);
            assert_eq!(
                decisions
                    .iter()
                    .map(|s| s.then_value().unwrap())
                    .collect::<Vec<_>>(),
                expected
            );
            decisions[0].cases.reverse();
            assert!(matches!(
                replay::check(tcx, &file, def, &f, &h, &p),
                Err(replay::Error::Choices)
            ));
        }
    });
}
