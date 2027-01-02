//! Ordering at a common close. The compiler listing also identifies
//! each particular scope, even for a loan nested in a right operand.
use super::*;
use crate::steps::file::Listing as File;
use history::{Action::*, Event};
use std::cmp::Reverse;

pub(super) fn scheduled(site: Site, glue: bool) -> (usize, bool, Reverse<usize>) {
    if glue {
        (site.end, true, Reverse(site.start))
    } else {
        (site.start, false, Reverse(site.end))
    }
}

pub(super) fn check(file: &File, events: &[Event], positions: &[usize]) -> Result<()> {
    let mut borrowed = BTreeMap::new();
    let mut last = None;
    for (id, event) in events.iter().enumerate() {
        match event.action {
            Lend { value, site, .. } => {
                let Some(Call { result, .. } | Build { result, .. } | Compute { result, .. }) =
                    events.get(value).map(|e| &e.action)
                else {
                    bail!("missing temporary owner")
                };
                let glue = contract::drops(result);
                ensure!(
                    value < id && borrowed.insert(value, (site, glue)).is_none(),
                    "repeated temporary loan"
                );
            }
            EndTemporary {
                value,
                dropped,
                end,
            } => {
                let (site, glue) = borrowed.remove(&value).context("unknown temporary end")?;
                let key = (end, Reverse(scheduled(site, glue)));
                ensure!(
                    dropped == glue
                        && positions[id] == end
                        && last.is_none_or(|prior| prior < key)
                        && file
                            .range(site.start, end)
                            .is_some_and(|s| s.last == event.row),
                    "wrong temporary end"
                );
                last = Some(key);
                continue;
            }
            _ => {}
        }
        last = None;
    }
    ensure!(borrowed.is_empty(), "missing temporary end");
    Ok(())
}
