//! Verify the delivered page, not the artist's plan. The inputs are
//! the same compiler records, the normalized file and the serialized
//! SVGs. No layout object, renderer proof flag or list of marks can
//! tell this reader what to require.
use super::{
    file::{File, Site},
    history::{self, History, Id},
    page::{Entry, Page},
    words::{Claim, Kind, Notice},
    written::{Function, Slot},
    Decision, Record,
};
use anyhow::{bail, ensure, Context, Result};
use roxmltree::Document;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod captions;
mod code;
mod contract;
mod marks;
#[cfg(test)]
mod tests;
mod tracks;
mod xml;

use code::Grid;
use contract::*;
use xml::{children, leaf, number, text, Element, Tag};

type Px = i64;

#[derive(Serialize)]
struct Verified<'a> {
    code_panel: String,
    timeline_panel: String,
    height: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    notes: Vec<String>,
    inventory: Vec<Entry<'a>>,
}

struct Member<'a> {
    owner: u32,
    top: usize,
    instance: Option<&'a str>,
    f: &'a Function,
    visits: Vec<&'a History>,
    iteration: Option<(
        &'a super::loops::compiler::Program,
        &'a super::loops::compiler::Proof,
    )>,
}

impl Member<'_> {
    fn has_columns(&self) -> bool {
        self.instance.is_some()
            || !self.f.bindings.is_empty()
            || self.visits.iter().any(|h| {
                h.events.iter().any(|e| {
                    matches!(
                        e.action,
                        history::Action::Drop {
                            cause: history::Cause::Discard,
                            ..
                        }
                    )
                })
            })
    }
}

fn members<'a>(records: &'a [Record], page: &Page<'_>) -> Result<Vec<Member<'a>>> {
    let mut bodies = vec![];
    ensure!(
        records.len() == page.inventory.len(),
        "incomplete inventory"
    );
    let mut groups = BTreeMap::<Notice, Vec<String>>::new();
    for (i, (r, entry)) in records.iter().zip(&page.inventory).enumerate() {
        ensure!(
            r.owner == entry.owner
                && r.heading == entry.heading
                && r.name == entry.name
                && r.decision == *entry.decision,
            "wrong inventory entry for {}",
            r.name
        );
        let (drawn, why) = match r.decision {
            Decision::Inside if matches!(&r.lowered, Ok(super::Code::Loop(_))) => {
                let f = r.written.as_ref().ok().context("missing cyclic function")?;
                let Ok(super::Code::Loop(program)) = &r.lowered else {
                    bail!("missing loop program")
                };
                let evidence = r.iteration.as_ref().context("missing loop evidence")?;
                let proof = evidence
                    .proof
                    .as_ref()
                    .and_then(|p| p.as_ref().ok())
                    .context("unverified loop")?;
                let syntax = f.iteration.as_ref().context("missing written loop")?;
                ensure!(
                    program.agrees(f, syntax)
                        && proof.loans == 0
                        && proof.observed.newlines == program.newlines
                        && evidence.values.as_ref().ok() == Some(&proof.observed),
                    "changed loop evidence"
                );
                let shared = records
                    .iter()
                    .filter(|r| r.heading.start == entry.heading.start)
                    .take(2)
                    .count()
                    == 2;
                bodies.push(Member {
                    owner: r.owner,
                    top: r.heading.first,
                    instance: shared.then_some(&r.name),
                    f,
                    visits: vec![],
                    iteration: Some((program, proof)),
                });
                (true, None)
            }
            Decision::Inside if matches!(&r.proof, Some(Ok(_))) => {
                let f = r.written.as_ref().ok().context("missing function")?;
                // The artist reads the source proposal. Derive this
                // contract from the independently reconstructed walk.
                let histories = r
                    .proof
                    .as_ref()
                    .and_then(|v| v.as_ref().ok())
                    .context("missing replay")?;
                ensure!(histories.len() == f.ways, "wrong number of visits");
                let visits = histories.iter().map(|p| &p.value.observed).collect();
                let shared = [i.wrapping_sub(1), i + 1].into_iter().any(|j| {
                    records
                        .get(j)
                        .is_some_and(|other| other.heading.start == r.heading.start)
                });
                bodies.push(Member {
                    owner: r.owner,
                    top: r.heading.first,
                    instance: shared.then_some(&r.name),
                    f,
                    visits,
                    iteration: None,
                });
                (true, None)
            }
            Decision::Author { .. } => (false, None),
            Decision::Outside => (false, Some(r.outside_notice())),
            Decision::TooLarge { .. } => (false, Some(Notice::TooLong)),
            Decision::Crowded { .. } => (false, Some(Notice::Crowded)),
            Decision::Inside | Decision::Unchecked => (false, Some(Notice::Unchecked)),
        };
        ensure!(
            (entry.drawn, entry.notice) == (drawn, why),
            "wrong disposition for {}",
            r.name
        );
        if let Some(reason) = why {
            groups.entry(reason).or_default().push(r.name.clone());
        }
    }
    ensure!(
        page.notes
            .iter()
            .cloned()
            .eq(groups.into_iter().map(|(n, names)| n.say(&names))),
        "omission notices"
    );
    Ok(bodies)
}

// The only path from the two SVG strings to output. Validate the
// very bytes about to be serialized, with no later string patches.
pub(super) fn publish(file: &File, records: &[Record], page: Page<'_>) -> Result<String> {
    let bodies = members(records, &page)?;
    let height = Px::try_from(page.height)?;
    ensure!((50..=Px::MAX / 8).contains(&height), "height");
    for raw in [&page.code_panel, &page.timeline_panel] {
        ensure!(
            raw.starts_with("<svg ") && raw.ends_with("</svg>"),
            "unexpected wrapper"
        );
    }
    let mut grid = code::inspect(file, &Document::parse(&page.code_panel)?, &bodies, height)
        .context("source panel")?;
    marks::inspect(
        file,
        &Document::parse(&page.timeline_panel)?,
        &bodies,
        &mut grid,
        height,
    )
    .context("timeline panel")?;
    let Page {
        code_panel,
        timeline_panel,
        height,
        notes,
        inventory,
    } = page;
    Ok(serde_json::to_string(&Verified {
        code_panel,
        timeline_panel,
        height,
        notes,
        inventory,
    })?)
}
