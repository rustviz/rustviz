//! Equality of two lists alone does not require a single question.
//! Recover the domain before inspecting either list of answers.
use super::*;
use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};

fn newlines(file: &File, s: &Syntax, h: &History) -> Result<()> {
    // Independent byte census. A break between the expression and
    // the optional loop semicolon is already beyond the loop.
    let text = file.snippet(s.outer);
    let mut offset = s.outer.start;
    let mut comments = tokenize(text, FrontmatterAllowed::No)
        .filter_map(|token| {
            let start = offset;
            offset += token.len as usize;
            matches!(token.kind, K::BlockComment { .. }).then_some(start..offset)
        })
        .peekable();
    let expected = text.match_indices('\n').enumerate().map(|(i, (pos, _))| {
        let byte = s.outer.start + pos;
        while comments.next_if(|span| span.end <= byte).is_some() {}
        let at = if comments.peek().is_some_and(|span| span.contains(&byte)) {
            Boundary::Comment
        } else if byte < s.expression.start {
            Boundary::Gap(Point::Before)
        } else if byte >= s.expression.end {
            Boundary::Gap(Point::After)
        } else if byte < s.body.start {
            Boundary::Unfinished
        } else {
            let n = s.actions.partition_point(|a| a.statement.end <= byte);
            if s.actions.get(n).is_some_and(|a| a.statement.start <= byte) {
                Boundary::Unfinished
            } else {
                Boundary::Gap(Point::Body(n))
            }
        };
        Newline {
            byte,
            row: s.outer.first + i + 1,
            at,
        }
    });
    ensure!(
        h.newlines.iter().copied().eq(expected),
        "wrong newline partition"
    );
    Ok(())
}

pub(super) fn check(file: &File, s: &Syntax, h: &History) -> Result<()> {
    use Arrival::*;
    use Point::*;
    newlines(file, s, h)?;
    let points = [Before, Test]
        .into_iter()
        .chain((0..=s.actions.len()).map(Body))
        .chain([After]);
    let mut records = h.ports.iter();
    let mut answers = h.questions.iter();
    for at in points {
        let mut visits = vec![];
        for arrival in [Entry, Again] {
            if at == Before && arrival == Again {
                continue;
            }
            let port = records.next().context("missing arrival")?;
            ensure!(
                (port.here.at, port.here.arrival) == (at, arrival),
                "wrong arrival"
            );
            visits.push(&port.here);
            let targets = port
                .outgoing
                .iter()
                .map(|edge| edge.next.as_ref().map(|v| (v.at, v.arrival)));
            let complete = match at {
                Before => targets.eq([Some((Test, Entry))]),
                Test => targets.eq([Some((Body(0), arrival)), Some((After, arrival))]),
                Body(i) if i < s.actions.len() => targets.eq([Some((Body(i + 1), arrival))]),
                Body(_) => targets.eq([Some((Test, Again))]),
                After => targets.eq([None]),
            };
            ensure!(complete, "missing or extra alternative");
        }
        if at == Test {
            continue;
        }
        let question = answers.next().context("missing question")?;
        ensure!(
            question.at == at && question.cases.iter().map(|c| &c.visit).eq(visits),
            "question without its full domain"
        );
        ensure!(
            question
                .cases
                .iter()
                .all(|case| case.slots[1].take == Some(question.failures.is_empty())),
            "move verdict without its justification"
        );
    }
    ensure!(
        records.next().is_none() && answers.next().is_none(),
        "extra arrival or question"
    );
    Ok(())
}
