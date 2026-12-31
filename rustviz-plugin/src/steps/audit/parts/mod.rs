//! Independent publication evidence. Begin at the selected rustc
//! SourceFile and enumerate function owners again. Share the data
//! types for comparison, never a list of products from the drawing.
mod listing;
mod machine;
mod questions;

use super::{ensure, Context, Decision, File, Lesson, Record, Result, Site, TyCtxt};
use crate::steps::parts::{
    Answer, Binding, Break, Close, Destruction, Function, Gap, History, Keeper, Let, Loan, Mode,
    Name, Place, Product, Receipt, Slot, Type,
};
use rustc_hir::{self as hir, def::DefKind, def_id::LocalDefId};
use rustc_middle::{mir, ty};
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Case {
    pub owner: u32,
    pub instance: Option<String>,
    pub top: usize,
    pub input: Function,
    pub history: History,
    pub links: Vec<(usize, Slot)>,
}

pub(super) fn study(
    tcx: TyCtxt<'_>,
    file: &File,
    records: &[Record],
) -> Result<BTreeMap<u32, Case>> {
    let mut products = BTreeMap::new();
    let source = listing::Listing::load(tcx, file)?;
    if !file.hidden.is_empty() {
        ensure!(
            source.directives.values().any(|&hide| hide),
            "hidden lines without a directive"
        );
    }
    let mut owners: Vec<_> = tcx
        .hir_body_owners()
        .filter(|&d| matches!(tcx.def_kind(d), DefKind::Fn | DefKind::AssocFn))
        .filter_map(|d| Some((source.at(tcx.def_span(d).source_callsite())?, d)))
        .collect();
    owners.sort_by_key(|(at, d)| (at.start, d.local_def_index.as_u32()));
    ensure!(owners.len() == records.len(), "selected function inventory");
    for (i, (&(heading, d), r)) in owners.iter().zip(records).enumerate() {
        ensure!(
            d == r.def
                && r.owner == d.local_def_index.as_u32()
                && heading == r.heading
                && tcx.def_path_str(d) == r.name,
            "owner, spelling or heading"
        );
        if let Decision::Author { line, hidden } = r.decision {
            ensure!(
                source
                    .directives
                    .get(&line)
                    .is_some_and(|&hide| !hidden || hide)
                    && matches!(r.lesson, Lesson::Whole(_)),
                "unsupported omission"
            );
            continue;
        }
        if !file.hidden.is_empty() {
            ensure!(matches!(r.lesson, Lesson::Whole(_)), "abridged product");
            continue;
        }
        let Some(input) = source.function(tcx, d) else {
            ensure!(
                matches!(r.lesson, Lesson::Whole(_)),
                "outside product grammar"
            );
            continue;
        };
        let Lesson::Parts(claim) = &r.lesson else {
            anyhow::bail!("missed product {}", r.name)
        };
        ensure!(
            input == claim.written,
            "wrong product, labels, operations or gaps"
        );
        let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, d);
        let decision = machine::capacity(tcx, &source, facts, &input)?;
        ensure!(r.decision == decision, "parts capacity or disposition");
        if decision != Decision::Inside {
            continue;
        }
        let program = claim.lowered.as_ref().map_err(|s| anyhow::anyhow!("{s}"))?;
        ensure!(input == program.input, "wrong lowered product");
        let checked = claim
            .proof
            .as_ref()
            .and_then(|v| v.as_ref().ok())
            .context("missing compiler check")?;
        let history = machine::verify(tcx, &source, facts, &input, &program.roots, checked)
            .with_context(|| format!("independent reading of {}", r.name))?;
        let proposed = claim
            .values
            .as_ref()
            .and_then(|v| v.as_ref().ok())
            .context("missing proposal")?;
        ensure!(
            &history == proposed && history == checked.observed,
            "wrong parts history in {}",
            r.name
        );
        let mut links: Vec<_> = input
            .bindings
            .iter()
            .enumerate()
            .map(|(s, b)| (b.name.token.start, s))
            .collect();
        for s in &input.statements {
            links.push((
                s.base.start,
                match s.from {
                    Place::Field(_) => 0,
                    Place::Root(i) => i,
                },
            ));
            if let Some(t) = s.selector {
                links.push((t.start, 0));
            }
        }
        let shared = [i.wrapping_sub(1), i + 1]
            .into_iter()
            .any(|j| owners.get(j).is_some_and(|(s, _)| s.start == heading.start));
        let case = Case {
            owner: r.owner,
            instance: shared.then(|| r.name.clone()),
            top: heading.first,
            input,
            history,
            links,
        };
        ensure!(
            products.insert(r.owner, case).is_none(),
            "duplicate product"
        );
    }
    Ok(products)
}

#[cfg(test)]
mod tests;
