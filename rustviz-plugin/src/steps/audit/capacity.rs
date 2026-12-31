//! Bound the work before drawing. On a bounded transport, measure the
//! serialized answer too. Neither limit authorizes cutting a panel.
use super::*;
use crate::steps::page;
use rustc_middle::ty::TyCtxt;

#[derive(Debug)]
pub(in crate::steps) struct DoesNotFit;

impl std::fmt::Display for DoesNotFit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RustViz can’t fit this example on one page. Please try a smaller file.")
    }
}
impl std::error::Error for DoesNotFit {}

type Limits = BTreeMap<u32, Decision>;

// Work units are occurrences, gap answers and the demands in them.
// This is a separate resource from both MIR size and wire length.
// Reserve the page for the lighter drawings first, independent of
// the order in which the functions were discovered.
fn reserve(file: &File, records: &[Record], bounded: bool) -> Limits {
    let limit = if bounded { 16_384 } else { 65_536 };
    let mut work = Vec::new();
    for r in records {
        if file.author.owners.contains_key(&r.owner) {
            continue;
        }
        if let (Decision::Inside, Some(Ok(proof))) = (r.decision, &r.proof) {
            let Some(walk) = proof.single() else {
                // members() requires the one straight-line witness.
                continue;
            };
            let h = &walk.observed;
            let cost = h
                .gaps
                .iter()
                .flat_map(|g| &g.slots)
                .fold(h.events.len(), |n, answer| {
                    n.saturating_add(1).saturating_add(answer.demands.len())
                });
            work.push((cost, r.owner));
        }
    }
    work.sort_unstable();
    let mut measured = 0usize;
    let mut limits = Limits::new();
    for (cost, owner) in work {
        let next = measured.saturating_add(cost);
        if next > limit {
            limits.insert(
                owner,
                Decision::TooLarge {
                    dimension: "marks",
                    measured: next,
                    limit,
                },
            );
        } else {
            measured = next;
        }
    }
    limits
}

impl Checked {
    fn bytes(&self) -> usize {
        // selection::deliver terminates the JSON record with LF.
        self.text.len().saturating_add(1)
    }
}

pub(in crate::steps) fn deliver(
    tcx: TyCtxt<'_>,
    file: &File,
    records: &[Record],
    byte_limit: Option<usize>,
) -> Result<String> {
    listing::inspect(tcx, file, records)?;
    let limits = reserve(file, records, byte_limit.is_some());
    let attempt = |limits: &Limits| {
        let page = page::offer(file, records, limits);
        inspect(file, records, page, limits)
    };
    let full = attempt(&limits)?;
    let Some(limit) = byte_limit.filter(|&v| full.bytes() > v) else {
        return Ok(full.text);
    };

    // We have an actual checked reply that is too large. Rank by
    // measured SVG group size, breaking ties by definition index.
    // A group's length is only a priority. Layout, notices and the
    // JSON quoting can change. Recheck and remeasure each new page.
    let excess = Decision::TooLarge {
        dimension: "page",
        measured: full.bytes(),
        limit,
    };
    let mut sizes = full.sizes;
    drop(full.text);
    sizes.sort_unstable_by(|a, b| b.cmp(a));
    let retry = |n| -> Result<Option<String>> {
        let mut cut = limits.clone();
        cut.extend(sizes.iter().take(n).map(|&(_, owner)| (owner, excess)));
        let next = attempt(&cut)?;
        Ok((next.bytes() <= limit).then_some(next.text))
    };

    // Try just one first. Then keep a failing and a fitting prefix
    // until they are adjacent. No assumption of monotone byte size
    // and no claim of optimal packing.
    let mut hi = sizes.len();
    if hi == 0 {
        return Err(DoesNotFit.into());
    }
    if let Some(page) = retry(1)? {
        return Ok(page);
    }
    if hi == 1 {
        return Err(DoesNotFit.into());
    }
    let mut answer = retry(hi)?.ok_or(DoesNotFit)?;
    let mut lo = 1;
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if let Some(page) = retry(mid)? {
            answer = page;
            hi = mid;
        } else {
            lo = mid;
        }
    }
    Ok(answer)
}
