//! Keep subject names tied to the checked switches. For two tests
//! of the same place, describe the sequence instead of saying two
//! contradictory things about the place at once.
use super::*;

type Term = (String, String, Cue);

pub(super) fn single(input: &TestedInput, variant: &str) -> Option<String> {
    match &input.subject {
        PatternSubject::Place { place } => Some(format!("{} matches {variant}", place.name)),
        PatternSubject::Result { written, .. } => Some(format!("{written} returns {variant}")),
        PatternSubject::Unnamed { .. } => None,
    }
}

fn variant(term: &Term) -> Option<(&TestedInput, &str)> {
    if let Cue::Enum {
        choice: Choice::Variant(name),
        tested: Some(input),
        ..
    } = &term.2
    {
        return Some((input, name));
    }
    None
}

pub(super) fn has_unnamed(terms: &[Term]) -> bool {
    terms
        .iter()
        .filter_map(variant)
        .any(|(input, _)| matches!(input.subject, PatternSubject::Unnamed { .. }))
}

// Return a heading only when each remaining decision has words too.
// The sequence is the sequence of the rechecked switch edges. The
// binding identity includes its projections, not just the printed name.
pub(super) fn repeated(proof: &verify::Proven, terms: &[Term]) -> Option<String> {
    let (inside, terms) = match terms {
        [(
            _,
            _,
            Cue::Enum {
                choice: Choice::Next(v),
                ..
            },
        ), rest @ ..]
            if v == "Some" =>
        {
            (true, rest)
        }
        _ => (false, terms),
    };
    let (i, j, first, a, second, b) = terms.iter().enumerate().find_map(|(i, t)| {
        let (x, a) = variant(t)?;
        let p = x.place()?;
        (i + 1..terms.len()).find_map(|j| {
            let (y, b) = variant(&terms[j])?;
            (x.split != y.split && y.place()? == p).then_some((i, j, x, a, y, b))
        })
    })?;
    let name = &first.place()?.name;
    let predicate = if terms.len() == 2 {
        if b == a && !second.mismatch {
            format!("both tests of {name} match {a}")
        } else if second.mismatch {
            format!("the second test of {name} doesn't match")
        } else {
            format!("the second test of {name} matches {b}")
        }
    } else {
        if terms.len() != 3 {
            return None;
        }
        let k = 3 - i - j;
        let third = match &terms[k].2 {
            Cue::Boolean { tested, value } => format!("{} is {value}", tested.name),
            Cue::LiteralTest { value, .. } => format!("the constant is {value}"),
            _ => {
                let (z, c) = variant(&terms[k])?;
                if z.place() == first.place() {
                    return None;
                }
                single(z, c)?
            }
        };
        if second.mismatch {
            format!("{third} but {name}’s second test fails")
        } else if a == b {
            if k < i {
                format!("{third} and {name} matches {a} twice")
            } else {
                format!("{name} matches {a} twice and {third}")
            }
        } else {
            format!("{third} and {name}’s second test matches {b}")
        }
    };
    let limit = if inside { 8 } else { 9 };
    if predicate.split_whitespace().count() > limit {
        return None;
    }
    Some(if inside {
        pass_condition(proof, &predicate)
    } else {
        format!("When {predicate}, ")
    })
}

pub(super) fn repeated_place(terms: &[Term]) -> bool {
    let mut names = std::collections::BTreeSet::new();
    terms
        .iter()
        .filter_map(variant)
        .filter_map(|(p, _)| p.place())
        .any(|n| !names.insert(&n.id))
}
