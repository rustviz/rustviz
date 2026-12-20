//! A storage kill stops tracking through one slot. The region continues.
use super::super::{
    verify::{IntermediateCut, Proven},
    Fact,
};

pub(super) fn append(
    proof: &Proven,
    kind: IntermediateCut,
    heading: usize,
    full: &mut String,
    short: &mut String,
) {
    const RECEIPT: &str =
        " Rust stops tracking this reborrow through the temporary reference. The reborrow’s lifetime continues.";
    const SHORT: &str =
        " Tracking through the temporary reference ends. The reborrow’s lifetime continues.";
    const COMPACT: &str =
        " Tracking through the temporary ends. The reborrow’s lifetime continues.";
    const ADJUSTMENT: &str =
        " Tracking the input reborrow through the temporary reference ends. The reborrow’s lifetime continues.";
    const INPUT: &str =
        " Tracking through the temporary ends. The input reborrow’s lifetime continues.";
    const MOVED: &str = " The reborrow outlasts tracking through the temporary.";
    let choices: &[(&str, &str)] = match kind {
        IntermediateCut::IndexedField => {
            if let (Some(item), Some(_)) = (
                &proof.execution.operator_place,
                &proof.execution.reference_output,
            ) {
                let end="Tracking through the indexing result and the final temporary ends before return.";
                let a=format!("Rust borrows {item} mutably through the indexing result and returns a reborrow. {end}");
                let b=format!("Mutable reference to {item} through the indexing result, then a returned reborrow. {end}");
                if heading
                    + a.split_whitespace()
                        .count()
                        .max(b.split_whitespace().count())
                    <= 25
                {
                    *full = a;
                    *short = b;
                }
            }
            return;
        }
        IntermediateCut::Supply => &[(SHORT, SHORT), (MOVED, MOVED)],
        IntermediateCut::Parent => {
            if heading + full.split_whitespace().count() + COMPACT.split_whitespace().count() > 25 {
                let Fact::Borrow { loan, .. } = proof.fact() else {
                    return;
                };
                let name = &loan.source.name;
                if *full
                    != format!("The mutable borrow of {name} starts here (requires mut on {name}).")
                {
                    return;
                }
                let a = format!("Rust borrows {name} mutably here (requires mut on {name}). The reborrow outlasts tracking through the temporary reference.");
                let b = format!("{short}{COMPACT}");
                if heading
                    + a.split_whitespace()
                        .count()
                        .max(b.split_whitespace().count())
                    <= 25
                {
                    *full = a;
                    *short = b;
                }
                return;
            }
            &[(SHORT, SHORT), (COMPACT, COMPACT)]
        }
        IntermediateCut::Receipt => &[(RECEIPT, SHORT), (SHORT, SHORT)],
        IntermediateCut::Input => &[(ADJUSTMENT, INPUT), (INPUT, INPUT)],
        IntermediateCut::Handoff => &[(RECEIPT, SHORT), (SHORT, SHORT), (COMPACT, COMPACT)],
    };
    let fits = |s: &str, add: &str| {
        heading + s.split_whitespace().count() + add.split_whitespace().count() <= 25
    };
    if let Some(&(a, b)) = choices
        .iter()
        .find(|(a, b)| fits(full, a) && fits(short, b))
    {
        full.push_str(a);
        short.push_str(b);
    }
}
