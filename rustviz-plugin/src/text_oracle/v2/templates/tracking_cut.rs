//! Put the borrow before cleanup. At an input receipt, keep the
//! construction first. Preserve both original drop and transfer clauses.
use super::*;
use verify::tracking_cut::{Bound, Subject, View};

// A mutable call may replace the vector contents. Keep the full
// pre-call element receipt and its argument number. The borrow ends
// on return. The drop applies to the vector, not the original element.
pub(super) fn initial_vector(p: &verify::Proven, full: &mut String, short: &mut String) -> bool {
    use verify::constructed_members::{Detail, Home, Members};
    let Some(Detail::Members(Members {
        home: Home::InitialVector { number, callee },
        ..
    })) = p.execution.construction.as_deref()
    else {
        return false;
    };
    let Some(bound) = &p.execution.tracking_cut else {
        return false;
    };
    if !bound.mutable()
        || !matches!(&bound.view, View::Call {
            subject: Subject::Temporary,
            position: Some(n),
            callee: name,
        } if number == n && callee == name)
    {
        return false;
    }
    *full = format!("The mutable borrow ends when {callee} returns. Vector dropped.");
    *short = format!("Vector borrowed mutably until {callee} returns. This temporary dropped.");
    true
}

pub(super) fn compose(bound: &Bound, full: &mut String, short: &mut String) {
    if short == "this temporary dropped." {
        short[..1].make_ascii_uppercase();
    }
    let text = match &bound.view {
        View::Call {
            callee,
            subject,
            position,
        } => {
            let what = match subject {
                Subject::Temporary => "this temporary".to_owned(),
                Subject::Result(name) => format!("{name}’s result"),
                Subject::Question => "the ? result".to_owned(),
                Subject::Tuples => "both temporary tuples".to_owned(),
            };
            let how = if bound.mutable() {
                "mutably"
            } else {
                IMMUTABLY
            };
            let slot = position
                .map(|n| format!(" as argument {n}"))
                .unwrap_or_default();
            let duration = if matches!(subject, Subject::Question) {
                "for the call"
            } else {
                "until the call returns"
            };
            let loan = format!("{callee} borrows {what} {how}{slot}");
            *full = format!("{loan} {duration}. {full}");
            *short = format!("{loan} for the call. {short}");
            return;
        }
        View::Nested(name) => format!(
            "The {IMMUTABLE} borrows of this temporary and its reference end when {name} returns."
        ),
        View::Through(name) => {
            format!("The {IMMUTABLE} borrow of this temporary ends when {name} returns.")
        }
        View::Early { method: name, .. } => {
            *full = format!("{name} borrows this temporary {IMMUTABLY} until the call returns.");
            *short = format!("{name} borrows this temporary {IMMUTABLY} for the call.");
            return;
        }
        View::Wild => {
            *full = format!(
                "Rust borrows this temporary {IMMUTABLY} until let _ discards the reference."
            );
            *short = format!("The {IMMUTABLE} borrow of this temporary ends at let _.");
            return;
        }
        View::Assertion(mac) => {
            let ends = format!(" Rust borrows this temporary {IMMUTABLY} until {mac}! succeeds.");
            full.push_str(&ends);
            short.push_str(&ends);
            return;
        }
        View::OptionCopy => {
            let ends = format!(
                " The {IMMUTABLE} borrow of this guard ends at None or after copying through Some’s reference."
            );
            full.push_str(&ends);
            short.push_str(&ends);
            return;
        }
        View::Discard => {
            let ends = format!(" The {IMMUTABLE} borrow of this temporary ends at let _.");
            full.push_str(&ends);
            short.push_str(&ends);
            return;
        }
        View::Guard(name) => {
            *full = format!(
                "Rust borrows the value matched by {name} {IMMUTABLY} until the guard ends. You can’t move or reassign {name} during the guard."
            );
            *short = format!(
                "The {IMMUTABLE} borrow of {name}’s matched value ends with the guard. No move or reassignment during the guard."
            );
            return;
        }
    };
    *full = format!("{text} {full}");
    *short = format!("{text} {short}");
}

pub(super) fn position(p: &verify::Proven, n: usize) -> String {
    if p.execution.show_temporary_position {
        format!(" as argument {n}")
    } else {
        String::new()
    }
}

// A reserved dot can coalesce with both conditional drops of the
// same temporary. Introduce the receiver before either outcome,
// preserving both qualifiers and their order on this physical mark.
pub(super) fn before_drops(lines: &mut [verify::Proven], ids: &[usize]) {
    let Some((&last, earlier)) = ids.split_last() else {
        return;
    };
    if earlier.is_empty() {
        return;
    }
    let issue = &lines[last];
    let Fact::Borrow { loan, .. } = issue.fact() else {
        return;
    };
    let Some(View::Early { later, .. }) = issue.execution.tracking_cut.as_ref().map(|b| &b.view)
    else {
        return;
    };
    if earlier.iter().all(|&i| {
        let p = &lines[i];
        p.domain().body == issue.domain().body
            && matches!(p.fact(), Fact::Drop { place, temporary: true, .. } if place.id == loan.source.id)
            && matches!(p.domain().witness, MarkWitness::Point(Cut::At(at)) if later.contains(&at))
    }) {
        for pair in ids.windows(2).rev() {
            lines.swap(pair[0], pair[1]);
        }
    }
}
