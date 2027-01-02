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
    options: &[Selector],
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
            && !matches!(prior, Some(K::Minus | K::Colon | K::At | K::And)),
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
    // A leading bar is permitted on a pattern, including a
    // parenthesized one with just a single alternative. The
    // previous token decides whether this bar is a separator.
    let mut leading = true;
    linked.retain(|&(k, ..)| {
        let keep = !(k == K::Or && leading);
        leading = k == K::OpenParen;
        keep
    });
    if choice == Selector::Or {
        let pieces = linked.split(|t| t.0 == K::Or).collect::<Vec<_>>();
        ensure!(
            (2..=8).contains(&pieces.len()) && pieces.len() == options.len(),
            "incomplete options"
        );
        // Check the shapes as a multiset. A closed singleton and
        // a proper range have the same token shape.
        let mut taken = BTreeSet::from([0usize]);
        for p in pieces {
            let mut pending = BTreeSet::new();
            for (i, &k) in options.iter().enumerate() {
                if terminal(file, p.to_vec(), k).is_ok() {
                    let bit = 1usize << i;
                    pending.extend(
                        taken
                            .iter()
                            .copied()
                            .filter(|&j| j & bit == 0)
                            .map(|j| j | bit),
                    );
                }
            }
            taken = pending;
        }
        ensure!(
            taken.contains(&((1 << options.len()) - 1)),
            "wrong disjunct forms"
        );
        return Ok(());
    }
    ensure!(options.is_empty(), "extra options");
    terminal(file, linked, choice)
}

fn terminal(
    file: &File,
    mut linked: Vec<(rustc_lexer::TokenKind, usize, usize)>,
    choice: Selector,
) -> Result<()> {
    use rustc_lexer::TokenKind as K;
    // Binding prefixes inside the constructor belong to its
    // fields. The typed pattern walk resolves those separately.
    if matches!(choice, Selector::Variant(_)) {
        if let Some(i) = linked.windows(2).position(|pair| {
            matches!(pair[1].0, K::OpenParen | K::OpenBrace)
                && matches!(pair[0].0, K::Ident | K::RawIdent | K::Gt)
                && &file.text[pair[0].1..pair[0].2] != "mut"
        }) {
            linked.truncate(i + 1)
        }
    }
    linked.retain(|&(k, _, _)| !matches!(k, K::OpenParen | K::CloseParen));
    // For a scalar, strip only complete binding prefixes. In
    // particular the last token of n @ -1 is not the tested pattern.
    // The HIR inventory checks the identity and mode of each name.
    let binding = |ts: &[(K, usize, usize)]| {
        let Some((&(k, a, b), prefix)) = ts.split_last() else {
            return false;
        };
        matches!(k, K::Ident | K::RawIdent)
            && !matches!(&file.text[a..b], "true" | "false" | "_" | "ref" | "mut")
            && match prefix {
                [] => true,
                [(K::Ident, l, r)] => matches!(&file.text[*l..*r], "mut" | "ref"),
                [(K::Ident, l, r), (K::Ident, m, n)] => {
                    &file.text[*l..*r] == "ref" && &file.text[*m..*n] == "mut"
                }
                _ => false,
            }
    };
    let mut tests = linked.split(|&(k, _, _)| k == K::At);
    let last = tests.next_back().context("missing terminal pattern")?;
    // At most one explicit reference pattern can enclose a
    // selector. It may also enclose an @ binding.
    let mut reference = false;
    let mut peel = |ts: &[(K, usize, usize)]| {
        if reference || !matches!(ts.first(), Some((K::And, _, _))) {
            return 0;
        }
        reference = true;
        if matches!(ts.get(1),Some((K::Ident,l,r)) if &file.text[*l..*r]=="mut") {
            2
        } else {
            1
        }
    };
    ensure!(
        tests.all(|p| binding(&p[peel(p)..])),
        "wrong binding prefix"
    );
    let last = &last[peel(last)..];
    // Only complete written endpoints count. The typed readers
    // check the scalar type, bits, sign and effective interval.
    let range = || {
        let Some(left) = last.iter().position(|t| matches!(t.0, K::Dot)) else {
            return false;
        };
        let Some(((K::Dot, _, _), rest)) = last[left + 1..].split_first() else {
            return false;
        };
        let closed = matches!(rest.first(), Some((K::Eq, ..)));
        let a = &last[..left];
        let b = &rest[usize::from(closed)..];
        let literal = |ts: &[(K, usize, usize)]| {
            matches!(
                ts,
                [(K::Literal { .. }, ..)] | [(K::Minus, ..), (K::Literal { .. }, ..)]
            )
        };
        match choice {
            Selector::Range {
                low,
                high,
                inclusive,
            } => {
                (if low.is_some() {
                    literal(a)
                } else {
                    a.is_empty()
                }) && (if high.is_some() {
                    literal(b) && inclusive == closed
                } else {
                    b.is_empty() && !closed
                })
            }
            // A closed, finite equality becomes a single key.
            Selector::Bits(_) => closed && literal(a) && literal(b),
            _ => false,
        }
    };
    let ok = match (choice, last) {
        (Selector::Rest, ts) if binding(ts) => true,
        (Selector::Variant(_), ts) => ts.iter().any(|t| matches!(t.0, K::Ident | K::RawIdent)),
        (Selector::Rest, [(K::Ident, a, b)]) => &file.text[*a..*b] == "_",
        (Selector::Bits(_), [(K::Ident, a, b)]) => matches!(&file.text[*a..*b], "true" | "false"),
        (
            Selector::Bits(_),
            [(K::Literal { .. }, ..)] | [(K::Minus, ..), (K::Literal { .. }, ..)],
        ) => true,
        _ => range(),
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
            pattern_link(file, left, s.start, pattern, selector, &a.options, true)?;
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
            pattern_link(
                file,
                span.start,
                fork.test.start,
                pattern,
                selector,
                &a.options,
                false,
            )?;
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
