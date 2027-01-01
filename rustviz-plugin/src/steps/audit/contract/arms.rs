//! The label of a leg and any release on entry must point to
//! the same *whole* pattern or control token.
use super::*;

// Read the link as a range of complete tokens, together with its
// unlinked margin. A literal alone inside `-1` has valid token
// boundaries too. The minus in its margin rules that reading out.
fn pattern_link(
    file: &File,
    left: usize,
    right: usize,
    p: Site,
    choice: Selector,
    case: bool,
) -> Result<()> {
    use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
    ensure!(
        left <= p.start
            && p.start < p.end
            && p.end <= right
            && file.range(p.start, p.end) == Some(p),
        "pattern extent"
    );
    let mut pos = left;
    let mut prior = None;
    let mut linked = Vec::new();
    let mut after = Vec::new();
    for t in tokenize(
        file.text.get(left..right).context("arm margin")?,
        FrontmatterAllowed::No,
    ) {
        let start = pos;
        pos += t.len as usize;
        if matches!(
            t.kind,
            K::Whitespace | K::LineComment { .. } | K::BlockComment { .. }
        ) {
            continue;
        }
        if pos <= p.start {
            prior = Some(t.kind)
        } else if start >= p.end {
            after.push(t.kind)
        } else {
            linked.push((t.kind, start, pos))
        }
    }
    ensure!(
        linked.first().is_some_and(|t| t.1 == p.start)
            && linked.last().is_some_and(|t| t.2 == p.end)
            && !matches!(prior, Some(K::Minus | K::Colon)),
        "partial pattern link"
    );
    let rest = after.as_slice();
    let rest = &rest[rest.iter().take_while(|&&k| k == K::CloseParen).count()..];
    ensure!(
        if case {
            rest.starts_with(&[K::Eq, K::Gt])
        } else {
            rest.first() == Some(&K::Eq)
        },
        "pattern not followed by the separator"
    );
    linked.retain(|&(k, _, _)| !matches!(k, K::OpenParen | K::CloseParen));
    let ok = match (choice, linked.as_slice()) {
        (Selector::Variant(_), [_, ..]) => true,
        (Selector::Rest, [(K::Ident, a, b)]) => &file.text[*a..*b] == "_",
        (Selector::Bits(_), [(K::Ident, a, b)]) => matches!(&file.text[*a..*b], "true" | "false"),
        (
            Selector::Bits(_),
            [(K::Literal { .. }, ..)] | [(K::Minus, ..), (K::Literal { .. }, ..)],
        ) => true,
        _ => false,
    };
    ensure!(ok, "wrong pattern form");
    Ok(())
}

pub fn arm_label(
    file: &File,
    grid: &Grid,
    fork: &history::Fork,
    i: usize,
) -> Result<(Claim, Site)> {
    let a = fork.arms.get(i).context("no such arm")?;
    let span = fork.extent;
    let key = fork.test.start;
    if let Label::Right(op) = fork.arms[0].label {
        let right = fork.arms[0].body.context("missing right side")?;
        let symbol = match op {
            history::Logical::And => "&&",
            history::Logical::Or => "||",
        };
        ensure!(
            fork.arms.len() == 2
                && fork.arms[1].label == Label::Skip
                && fork.arms[1].body.is_none()
                && span.start < key
                && fork.test.end <= right.start
                && right.end <= span.end
                && fork.join == right.last
                && file.range(span.start, span.end) == Some(span)
                && file.range(right.start, right.end) == Some(right)
                && fragment(file, fork.test) == Some(symbol),
            "wrong short-circuit leg"
        );
        return Ok(if i == 0 {
            (Claim::RightSide(op), right)
        } else {
            (Claim::SkipSide(op), fork.test)
        });
    }
    if i == 0 {
        // Follow the complete subject to its separator, including
        // any grouping after the last operand. Then find the end of
        // the choice independently, starting from its keyword.
        use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
        let (head, limit, want) = match a.label {
            Label::Case { pattern, .. } => ("match", pattern.start, Some(K::OpenBrace)),
            _ => ("if", a.body.context("missing then block")?.start, None),
        };
        let word = grid.control(file, span.start, key, head)?;
        let after = file
            .text
            .get(fork.test.end..limit)
            .context("overlapping arm")?;
        let separator = tokenize(after, FrontmatterAllowed::No)
            .map(|t| t.kind)
            .find(|k| {
                !matches!(
                    k,
                    K::Whitespace | K::LineComment { .. } | K::BlockComment { .. }
                )
            });
        ensure!(
            file.range(fork.test.start, fork.test.end) == Some(fork.test)
                && file.range(span.start, span.end) == Some(span)
                && separator == want
                && end_row(file, span, word.start)? == fork.join,
            "wrong split or join date"
        );
    }
    let (claim, site) = match (a.label, a.body) {
        (Label::Case { pattern, selector }, Some(s)) => {
            let left = if i == 0 {
                fork.test.end
            } else {
                fork.arms[i - 1].body.context("missing preceding body")?.end
            };
            pattern_link(file, left, s.start, pattern, selector, true)?;
            (Claim::Arm(i + 1), pattern)
        }
        (Label::Let { pattern, selector }, Some(s)) => {
            ensure!(
                i == 0
                    && selector != Selector::Rest
                    && span.start < pattern.start
                    && pattern.end < fork.test.start
                    && fork.test.end <= s.start
                    && fragment(file, s).is_some_and(|z| z.starts_with('{')),
                "bad if let pattern"
            );
            pattern_link(file, span.start, fork.test.start, pattern, selector, false)?;
            (Claim::Then, pattern)
        }
        (Label::Then, Some(s)) => {
            ensure!(
                fragment(file, s).is_some_and(|z| z.starts_with('{')),
                "no then block"
            );
            (
                Claim::Then,
                Site {
                    first: s.first,
                    last: s.first,
                    start: s.start,
                    end: s.start + 1,
                },
            )
        }
        (Label::Else, Some(s)) => {
            let first = fork.arms[0].body.context("no preceding arm")?;
            (Claim::Else, grid.control(file, first.end, s.start, "else")?)
        }
        (Label::Skip, None) => (Claim::Skip, grid.control(file, span.start, key, "if")?),
        _ => bail!("wrong arm anchor"),
    };

    Ok((claim, site))
}
