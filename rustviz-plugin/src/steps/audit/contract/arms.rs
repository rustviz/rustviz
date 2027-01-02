//! The label of a leg and any release on entry must point to
//! the same *whole* pattern or control token.
use super::*;
use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};

fn tokens(
    file: &File,
    mut at: usize,
    stop: usize,
) -> Result<impl Iterator<Item = (K, usize, usize)> + '_> {
    let text = file.text.get(at..stop).context("arm margin")?;
    Ok(tokenize(text, FrontmatterAllowed::No).filter_map(move |t| {
        let start = at;
        at += t.len as usize;
        match t.kind {
            K::Whitespace | K::LineComment { .. } | K::BlockComment { .. } => None,
            kind => Some((kind, start, at)),
        }
    }))
}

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
    ensure!(
        left <= p.start
            && p.start < p.end
            && p.end <= right
            && file.range(p.start, p.end) == Some(p),
        "pattern extent"
    );
    let mut prior = None;
    let mut linked = Vec::new();
    let mut after = Vec::new();
    for (kind, start, end) in tokens(file, left, right)? {
        if end <= p.start {
            prior = Some(kind)
        } else if start >= p.end {
            after.push(kind)
        } else {
            linked.push((kind, start, end))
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
    let conditional = if grid.control(file, span.start, key, "while").is_ok() {
        "while"
    } else {
        "if"
    };
    if i == 0 {
        // Follow the complete subject to its separator, including
        // any grouping after the last operand. Then find the end of
        // the choice independently, starting from its keyword.
        let (head, limit, want) = match a.label {
            Label::Case { pattern, .. } => ("match", pattern.start, Some(K::OpenBrace)),
            _ => (
                conditional,
                a.body.context("missing then block")?.start,
                None,
            ),
        };
        let word = grid.control(file, span.start, key, head)?;
        let separator = tokens(file, fork.test.end, limit)?.next().map(|t| t.0);
        ensure!(
            file.range(fork.test.start, fork.test.end) == Some(fork.test)
                && file.range(span.start, span.end) == Some(span)
                && separator == want
                && end_row(file, span, word.start)? == fork.join,
            "wrong split or join date"
        );
    }
    let success = if conditional == "while" {
        Claim::LoopBody
    } else {
        Claim::Then
    };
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
            (success, pattern)
        }
        (Label::Then, Some(s)) => {
            ensure!(
                fragment(file, s).is_some_and(|z| z.starts_with('{')),
                "no then block"
            );
            (
                success,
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
        (Label::Skip, None) => (
            if conditional == "while" {
                Claim::LoopExit
            } else {
                Claim::Skip
            },
            grid.control(file, span.start, key, conditional)?,
        ),
        _ => bail!("wrong arm anchor"),
    };

    // The release date can differ from the underlined label. Locate
    // the relevant token without using the proposed line numbers.
    let byte = if a.label == Label::Skip {
        // A test can end in grouping and be followed by comments.
        let brace = fork.arms[0].body.context("missing then block")?.start;
        let (_, _, end) = tokens(file, span.start, brace)?
            .last()
            .context("missing condition")?;
        ensure!(end == fork.test.end, "incomplete condition");
        end - 1
    } else {
        let from = match a.label {
            Label::Then | Label::Let { .. } => fork.test.end,
            _ => site.end,
        };
        let mut next = tokens(file, from, span.end)?;
        if matches!(a.label, Label::Case { .. }) {
            // pattern_link checked that only grouping can intervene
            // between this label and the two tokens of the arrow.
            next.find(|t| t.0 == K::Gt).context("missing arm arrow")?;
        }
        let (_, start, _) = next.next().context("missing arm body")?;
        ensure!(
            a.body.is_some_and(|s| s.start == start),
            "wrong first token of arm"
        );
        start
    };
    let row = file.lines.partition_point(|&start| start <= byte);
    ensure!(row == fork.entrance_row(i), "wrong row on entry to arm");
    Ok((claim, site))
}
