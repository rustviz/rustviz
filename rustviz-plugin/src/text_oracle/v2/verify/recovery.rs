//! Keep a failed element out of the words, the proof log and the census.
//! Proof ids are indices, including those in the viewer's call ordering.
//! Relabel existing links only. Never search for a substitute witness.
use super::*;
use captions::Label;

// "a" means after a clause. -loan, @body and +site are checks on
// the drawing, not proof numbers. An orphaned call retains its own
// checked words but can no longer instruct the viewer to splice them
// around a particular clause on the dot.
fn call_order(plan: &str, ids: &[Option<usize>]) -> Option<String> {
    let mut result = Vec::new();
    for token in plan.split_whitespace() {
        if token.starts_with(['-', '@', '+']) {
            result.push(token.to_owned());
            continue;
        }
        let (prefix, id) = token.strip_prefix('a').map_or(("", token), |i| ("a", i));
        let new = ids.get(id.parse::<usize>().ok()?)?.as_ref()?;
        result.push(format!("{prefix}{new}"));
    }
    Some(result.join(" "))
}

pub(in super::super) fn discard(
    proofs: &mut Vec<Proven>,
    first: usize,
    failed: &mut BTreeMap<usize, &'static str>,
) -> Result<(), &'static str> {
    // Close over explicit backlinks before renumbering. A linked
    // caption may share its target with other proofs. Replay will
    // check implicit dependencies (e.g. a formatting loan) again.
    loop {
        let n = failed.len();
        for p in &proofs[first..] {
            let Fact::Caption {
                label: Label::Related { original: id, .. }
                    | Label::GuardContinuation { release: id, .. },
            } = &p.fact else { continue };
            if *id < first || proofs.get(*id).is_none_or(|q| failed.contains_key(&q.node)) {
                failed.entry(p.node).or_insert("missing supporting proof");
            }
        }
        if failed.len() == n {
            break;
        }
    }
    let mut next = 0;
    let ids: Vec<_> = proofs.iter().enumerate().map(|(i, p)| {
        if i >= first && failed.contains_key(&p.node) {
            return None;
        }
        let id = next;
        next += 1;
        Some(id)
    }).collect();
    if next == proofs.len() {
        return Err("failure outside the printed marks");
    }
    let mut keep = ids.iter();
    proofs.retain(|_| keep.next().is_some_and(Option::is_some));
    for p in &mut proofs[first..] {
        if let Some(plan) = &p.execution.before_dot {
            p.execution.before_dot = call_order(plan, &ids);
        }
        let (key, old) = match &mut p.fact {
            Fact::Caption { label: Label::Related { original, .. } } => ("proof", original),
            Fact::Caption { label: Label::GuardContinuation { release, .. } } => ("release", release),
            _ => continue,
        };
        let new = ids.get(*old).copied().flatten().ok_or("lost proof link")?;
        if new != *old {
            p.evidence = p.evidence.replacen(&format!(", {key} {old}"), &format!(", {key} {new}"), 1);
            *old = new;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::call_order;

    #[test]
    fn remap_only_proof_numbers_in_the_call_order() {
        let ids = [Some(0), None, Some(1), Some(2)];
        assert_eq!(call_order("2 a3 -2 @3 +2:3", &ids).as_deref(), Some("1 a2 -2 @3 +2:3"));
        for bad in ["1", "0 a1", "0 4", "0 a", "bad"] {
            assert_eq!(call_order(bad, &ids), None);
        }
    }
}
