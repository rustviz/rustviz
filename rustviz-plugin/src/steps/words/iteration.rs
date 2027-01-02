//! State each possible date for one reference together. Keep
//! uncertainty about the operand separate from uncertainty
//! about the owner on the incoming paths.
use super::{conjunction, disjunction, FutureUse};

#[derive(Default)]
struct Dates {
    certain: Vec<String>,
    possible: Vec<String>,
}

pub(super) fn borrow(owner: &str, through: bool, possible: bool, uses: &[FutureUse]) -> String {
    let mut holders: Vec<(&str, Dates)> = vec![];
    let mut clauses = Vec::new();
    for u in uses {
        match u {
            FutureUse::Input(name) => {
                clauses.push(format!("The borrow must last as long as the input {name}"));
            }
            FutureUse::Read {
                holder,
                line,
                when,
                certain,
            } => {
                let i = holders
                    .iter()
                    .position(|(name, _)| *name == holder)
                    .unwrap_or_else(|| {
                        holders.push((holder, Dates::default()));
                        holders.len() - 1
                    });
                let dates = &mut holders[i].1;
                let list = if *certain {
                    &mut dates.certain
                } else {
                    &mut dates.possible
                };
                let at = format!("on L{line}{}", when.phrase());
                if !list.contains(&at) {
                    list.push(at);
                }
            }
        }
    }
    let alternatives = clauses.is_empty() && holders.iter().all(|(_, d)| d.certain.is_empty());
    for (name, dates) in holders {
        let mut verbs = vec![];
        if !dates.certain.is_empty() {
            verbs.push(format!("is used {}", conjunction(&dates.certain)));
        }
        if !dates.possible.is_empty() {
            verbs.push(format!("may be used {}", disjunction(&dates.possible)));
        }
        clauses.push(format!("{name} {}", conjunction(&verbs)));
    }
    let uses = if alternatives {
        disjunction(&clauses)
    } else {
        conjunction(&clauses)
    };
    let place = if through {
        format!("what {owner} points to")
    } else {
        owner.to_owned()
    };
    let verb = if possible { "may stay" } else { "stays" };
    format!("{uses}, so {place} {verb} borrowed here.")
}
