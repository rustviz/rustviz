//! Verify the delivered page, not the artist's plan. The inputs are
//! the same compiler records, the normalized file and the serialized
//! SVGs. No layout object, renderer proof flag or list of marks can
//! tell this reader what to require.
use super::{
    drawing,
    file::{File, Listing, Site},
    history::{self, Id},
    page::{Entry, Page},
    words::{Claim, Kind, Notice},
    written::{Function, Slot},
    Decision, Record,
};
use anyhow::{bail, ensure, Context, Result};
use roxmltree::Document;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod application;
mod barriers;
mod capacity;
pub(super) use capacity::{deliver, DoesNotFit};
mod captions;
mod choices;
mod code;
mod contract;
mod listing;
pub(super) use listing::DropHint;
mod marks;
mod occurrences;
mod ranges;
mod roles;
use occurrences::Occurrences;
mod speech;
#[cfg(test)]
mod tests;
mod tracks;
mod witnesses;
mod xml;

use code::Grid;
use contract::*;
use xml::{children, leaf, number, text, Element, Tag};

type Px = i64;

// A shared view through a mutable name keeps the referent
// borrowed. The pointer variable and the referent are distinct.
fn part(owner: &str, field: &str) -> String {
    let separator = if field.as_bytes().first() == Some(&b'(') {
        " "
    } else {
        "."
    };
    [owner, separator, field].concat()
}

fn departing(b: &crate::steps::written::Binding) -> &str {
    if b.subject.is_some() {
        "The temporary"
    } else {
        &b.label
    }
}

fn selected_name(label: &str, field: Option<&history::Selection>) -> String {
    match field {
        Some(s) => part(label, &s.spelling),
        None => label.into(),
    }
}

fn borrowed_name(label: &str, through: bool) -> String {
    if through {
        format!("what {label} points to")
    } else {
        label.to_owned()
    }
}

// Always read from the exact normalized bytes that must appear
// on the page, independently of either producer's token helper.
fn fragment(file: &Listing, site: Site) -> Option<&str> {
    file.text.get(site.start..site.end)
}

// Find a leading operator or keyword inside any written grouping.
fn leading(file: &Listing, site: Site) -> Result<(usize, &str)> {
    use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
    let text = fragment(file, site).context("missing expression")?;
    let mut at = 0;
    for t in tokenize(text, FrontmatterAllowed::No) {
        let start = at;
        at += t.len as usize;
        if !matches!(
            t.kind,
            K::Whitespace | K::LineComment { .. } | K::BlockComment { .. } | K::OpenParen
        ) {
            return Ok((site.start + start, &text[start..at]));
        }
    }
    bail!("empty expression")
}

// From a constructor, call name, '*' or return keyword, a ')' without
// a corresponding open can only close grouping that started before
// this head. Keep every matched ')' including the tuple's own close.
// The last remaining token determines the completion row.
fn end_row(file: &Listing, site: Site, head: usize) -> Result<usize> {
    use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
    let text = fragment(file, site).context("missing expression")?;
    let mut at = head.checked_sub(site.start).context("early head")?;
    let suffix = text.get(at..).context("missing head")?;
    let mut depth = 0usize;
    let mut last = None;
    for t in tokenize(suffix, FrontmatterAllowed::No) {
        at += t.len as usize;
        match t.kind {
            K::Whitespace | K::LineComment { .. } | K::BlockComment { .. } => continue,
            K::OpenParen => depth += 1,
            K::CloseParen if depth == 0 => continue,
            K::CloseParen => depth -= 1,
            _ => (),
        }
        last = Some(at);
    }
    ensure!(depth == 0, "unclosed expression");
    let end = last.context("empty expression")?;
    Ok(site.first + text[..end].matches('\n').count())
}

#[derive(Serialize)]
struct Verified<'a> {
    code_panel: String,
    timeline_panel: String,
    height: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    notes: Vec<String>,
    inventory: Vec<Entry<'a>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    author_warnings: Vec<(usize, String)>,
}

struct Member<'a> {
    places: crate::steps::groups::Groups,
    owner: u32,
    top: usize,
    f: &'a Function,
    visits: Vec<Facts<'a>>,
    // Last source line of a use of the name on each complete visit.
    reads_through: Vec<Vec<usize>>,
    // Exact written operand and binding required by at least
    // one independently reconstructed first conflict.
    required_reads: BTreeMap<(usize, usize), Slot>,
    contracts: Vec<Contract>,
    occurrences: Occurrences,
    forks: BTreeMap<usize, marks::Fork>,
}

impl<'a> Member<'a> {
    fn derive(
        tcx: rustc_middle::ty::TyCtxt<'_>,
        file: &File,
        grid: &Grid,
        r: &'a Record,
    ) -> Result<Self> {
        let f = r.written.as_ref().ok().context("missing function")?;
        // The artist reads the source proposal. Derive this
        // contract from the independently reconstructed walk.
        let histories = r
            .proof
            .as_ref()
            .and_then(|v| v.as_ref().ok())
            .context("missing replay")?;
        ensure!(histories.len() == f.ways, "wrong number of visits");
        // Compare the witnesses with the recorded walk first, so
        // that a missing edge or conversion gets its own diagnosis.
        let future = witnesses::Continuations::collect(histories.iter().map(|p| &p.value))?;
        for p in histories.iter() {
            witnesses::verify(file, f, &p.value, &future)
                .with_context(|| format!("reference evidence of {}", r.name))?;
        }
        witnesses::compiler_edges(tcx, r.def, histories)
            .with_context(|| format!("compiler edges of {}", r.name))?;
        // Only the owned declarations and immutable listing cross
        // the boundary of a recoverable page check. Compiler queries
        // and their caches stay outside it.
        let program = Program::read(tcx, file, r.def, f)?;
        let listing: &Listing = file;
        drawing::one(r.owner, || {
            Self::from_visits(listing, grid, r, f, histories, &program)
        })
    }

    fn from_visits(
        file: &Listing,
        grid: &Grid,
        r: &'a Record,
        f: &'a Function,
        histories: &'a crate::steps::paths::Paths<crate::steps::replay::Proof>,
        program: &Program,
    ) -> Result<Self> {
        let visits = Facts::reconstruct(file, f, histories, program)?;
        let mut reads_through = Vec::with_capacity(visits.len());
        let mut required_reads = BTreeMap::new();
        for h in &visits {
            for r in h.shared.references.values() {
                let Some(history::Loss::Read(k)) = r.lost else {
                    continue;
                };
                if let history::Action::Read {
                    source,
                    mode: history::Mode::Copy,
                    ..
                } = h.events[k].action
                {
                    let token = (source.token.start, source.token.end);
                    ensure!(
                        required_reads
                            .insert(token, source.slot)
                            .is_none_or(|old| old == source.slot),
                        "different bindings for one calculated read"
                    );
                }
            }
            let mut lines = vec![0; f.bindings.len()];
            for event in h.events {
                if let history::Action::Read { source, .. }
                | history::Action::Borrow { source, .. }
                | history::Action::Mention { source, .. }
                | history::Action::Load { source, .. }
                | history::Action::Store { target: source, .. }
                | history::Action::DropThrough { target: source, .. } = event.action
                {
                    // A borrowed statement temporary has no named column.
                    let Some(through) = lines.get_mut(source.slot) else {
                        ensure!(
                            matches!(event.action, history::Action::Borrow { .. }),
                            "unnamed pointer read"
                        );
                        continue;
                    };
                    *through = (*through).max(source.token.first);
                }
            }
            reads_through.push(lines);
        }
        let groups = crate::steps::groups::Groups::across(
            f,
            visits
                .iter()
                .map(|h| (h.events, h.gaps.as_slice(), &h.parts)),
        );
        let named = groups.named();
        let mut member = Member {
            places: groups,
            owner: r.owner,
            top: r.heading.first,
            f,
            occurrences: Occurrences::collect(file, &visits)?,
            visits,
            reads_through,
            required_reads,
            contracts: vec![],
            forks: BTreeMap::new(),
        };
        let places = results(file, grid, f, &member.visits, named)?;
        let first = named + places.iter().filter(|r| r.slot >= named).count();
        let tests = subjects(file, grid, &member, first)?;
        let mut products = Contract::products(file, &member)?;
        Contract::order_releases(&member.visits, &mut products)?;
        for (h, c) in member.visits.iter().zip(products) {
            let contract = c
                .derive(file, &member, h, grid, &places, &tests)
                .with_context(|| format!("history {}", r.owner))?;
            member.contracts.push(contract);
        }
        member.forks = marks::forks(&member, &places, &tests, first)?;
        contract::excerpt(file, &mut member);
        Ok(member)
    }
}

fn members<'a>(
    tcx: rustc_middle::ty::TyCtxt<'_>,
    file: &File,
    grid: &Grid,
    records: &'a [Record],
    page: &Page<'_>,
    limits: &BTreeMap<u32, Decision>,
) -> Result<Vec<Member<'a>>> {
    let mut bodies = vec![];
    ensure!(
        records.len() == page.inventory.len(),
        "incomplete inventory"
    );
    let mut groups = BTreeMap::<Notice, Vec<String>>::new();
    let names = listing::notices(file, records);
    for (r, entry) in records.iter().zip(&page.inventory) {
        // Only this reader may grant a page limit. Source membership
        // and successful reconstruction remain necessary.
        let decision = if let Some(&choice) = file.author.owners.get(&r.owner) {
            ensure!(
                !limits.contains_key(&r.owner),
                "page charge for omitted function"
            );
            choice
        } else if let Some(&d) = limits.get(&r.owner) {
            ensure!(
                r.decision == Decision::Inside
                    && matches!(r.proof, Some(Ok(_)))
                    && matches!(d, Decision::TooLarge { dimension: "page" | "marks", measured, limit } if measured > limit),
                "unjustified page limit"
            );
            d
        } else {
            r.decision
        };
        ensure!(
            r.owner == entry.owner
                && r.heading == entry.heading
                && r.name == entry.name
                && decision == entry.decision,
            "wrong inventory entry for {}",
            r.name
        );
        let (drawn, why) = match decision {
            Decision::Inside if matches!(&r.proof, Some(Ok(_))) => {
                bodies.push(Member::derive(tcx, file, grid, r)?);
                (true, None)
            }
            Decision::Author { .. } => (false, None),
            Decision::InternalError => (false, Some(Notice::InternalError)),
            Decision::Outside => (false, Some(listing::notice(r)?)),
            Decision::TooLarge {
                dimension: "marks" | "page",
                ..
            } => (false, Some(Notice::PageLimit)),
            Decision::TooLarge {
                dimension: "ways", ..
            } => (false, Some(Notice::TooManyBranches)),
            Decision::TooLarge { .. } => (false, Some(Notice::TooLong)),
            Decision::Crowded { .. } => (false, Some(Notice::Crowded)),
            Decision::Inside | Decision::Unchecked => (false, Some(Notice::Unchecked)),
        };
        let site = match (decision, why) {
            (
                Decision::Outside,
                Some(Notice::ReassignedReference | Notice::PatternBinding | Notice::PatternFields),
            ) => {
                let refusal = r.written.as_ref().err().context("no specific refusal")?;
                Some(refusal.site.context("missing obstruction site")?)
            }
            (Decision::Outside, _) => r.obstacle.map(|o| o.site),
            _ => None,
        };
        ensure!(
            (entry.drawn, entry.notice, entry.notice_site) == (drawn, why, site),
            "wrong disposition for {}",
            r.name
        );
        if let Some(reason) = why {
            groups
                .entry(reason)
                .or_default()
                .push(names.get(&r.owner).unwrap_or(&r.name).clone());
        }
    }
    ensure!(groups.len() == page.notes.len(), "omission notices");
    for ((reason, names), text) in groups.into_iter().zip(&page.notes) {
        speech::notice(reason, &names, text).context("omission notice")?;
    }
    Ok(bodies)
}

#[cfg(test)]
pub(super) fn publish(
    tcx: rustc_middle::ty::TyCtxt<'_>,
    file: &File,
    records: &[Record],
    page: Page<'_>,
) -> Result<String> {
    listing::inspect(tcx, file, records)?;
    Ok(inspect(tcx, file, records, page, &BTreeMap::new())?.text)
}

struct Checked {
    text: String,
    written: Vec<(usize, u32)>,
    measured: Vec<(usize, u32)>,
}

// The only path from the two SVG strings to output. Validate the
// very bytes about to be serialized, with no later string patches.
fn inspect(
    tcx: rustc_middle::ty::TyCtxt<'_>,
    file: &File,
    records: &[Record],
    page: Page<'_>,
    limits: &BTreeMap<u32, Decision>,
) -> Result<Checked> {
    let mut grid = Grid::new(file);
    let bodies = members(tcx, file, &grid, records, &page, limits)?;
    let height = Px::try_from(page.height)?;
    ensure!((50..=Px::MAX / 8).contains(&height), "height");
    for raw in [&page.code_panel, &page.timeline_panel] {
        ensure!(
            raw.starts_with("<svg ") && raw.ends_with("</svg>"),
            "unexpected wrapper"
        );
    }
    code::inspect(
        file,
        &Document::parse(&page.code_panel)?,
        &bodies,
        &mut grid,
        height,
    )
    .context("source panel")?;
    let requests = bodies
        .iter()
        .flat_map(|m| m.contracts[0].requests.iter().copied());
    // A binding of a failed drawing has no column left to skip.
    // Use the original declarations, never the abandoned contract.
    let absent = records
        .iter()
        .filter(|r| r.decision == Decision::InternalError)
        .filter_map(|r| r.written.as_ref().ok())
        .flat_map(|f| f.bindings.iter().skip(f.parameters))
        .map(|b| b.declared.first)
        .filter(|row| file.author.skip.contains(row))
        .map(|row| (row, true));
    let author_warnings = file.author.warnings(requests.chain(absent));
    let measured = marks::inspect(
        file,
        &Document::parse(&page.timeline_panel)?,
        bodies,
        &mut grid,
        height,
    )
    .context("timeline panel")?;
    let Page {
        code_panel,
        timeline_panel,
        group_bytes: written,
        height,
        notes,
        inventory,
    } = page;
    ensure!(written == measured, "timeline group sizes");
    let text = serde_json::to_string(&Verified {
        code_panel,
        timeline_panel,
        height,
        notes,
        inventory,
        author_warnings,
    })?;
    Ok(Checked {
        text,
        written,
        measured,
    })
}
