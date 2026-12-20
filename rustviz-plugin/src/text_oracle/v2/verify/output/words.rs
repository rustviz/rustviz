//! Add the receipt to the supplying operation before its existing path
//! prefix is applied. A local tracking cut never grants the caller access.
use super::{
    reference::{Receipt, ReferenceOutput},
    LoanKind, Written,
};

impl ReferenceOutput {
    pub(in super::super::super) fn append(
        &self,
        written: Option<&Written>,
        heading: usize,
        explain: &mut String,
        brief: &mut String,
    ) {
        let (kind, article) = match self.kind {
            LoanKind::Mutable => ("mutable", "a mutable"),
            LoanKind::Shared => (immutable!(""), immutable!("an ", "")),
            LoanKind::Unique => unreachable!(),
        };
        let delivery = match self.receipt {
            Receipt::Stated | Receipt::IndexExit => String::new(),
            Receipt::Field => format!(" The caller receives {article} reborrow."),
            Receipt::Direct => format!(" The closure returns this {kind} reference."),
            Receipt::Reborrow => format!(" The closure returns this {kind} reborrow."),
            Receipt::Invocation { .. } => {
                " Rust reborrows it. This function returns a second reborrow.".to_string()
            }
            Receipt::ThroughTemporary => {
                let source = match written {
                    Some(Written::Index(s)) => format!(" of {s}"),
                    _ => String::new(),
                };
                format!(" The closure returns {article} reborrow{source}.")
            }
        };
        // Keep the supplying operation intact in both styles. Include
        // the path cue when choosing a pair that fits.
        const CUT: &str = " Tracking through the temporary ends before return.";
        const LIVE: &str =
            " Tracking through the temporary ends before return. The reference stays valid.";
        const EXPLAIN: &str = " Before return, Rust stops tracking this reborrow through the temporary. The returned reference stays valid.";
        let exit;
        let choices: &[(&str, &str)] = if !self.tracking {
            &[("", "")]
        } else if matches!(self.receipt, Receipt::Invocation { .. }) {
            const BOTH: &str = " Tracking through both temporaries ends before return.";
            &[(BOTH, BOTH)]
        } else if matches!(self.receipt, Receipt::IndexExit) {
            // The parameter and index result can both be mutable even
            // when the final Ref into _0 is shared.
            exit = format!("{CUT} The returned {kind} reference stays valid.");
            &[(exit.as_str(), exit.as_str())]
        } else {
            &[(EXPLAIN, LIVE), (LIVE, LIVE), (CUT, CUT)]
        };
        let base = heading + delivery.split_whitespace().count();
        let fits = |original: &str, addition: &str| {
            base + original.split_whitespace().count() + addition.split_whitespace().count() <= 25
        };
        if let Some(&(full, short)) = choices
            .iter()
            .find(|(a, b)| fits(explain, a) && fits(brief, b))
        {
            explain.push_str(&delivery);
            explain.push_str(full);
            brief.push_str(&delivery);
            brief.push_str(short);
        }
    }
}
