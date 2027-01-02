//! Read mutable result transfers from the published arrows. Trace
//! their marked argument positions after all producers are known.
use super::*;

impl<'a> Results<'a> {
    pub(in super::super) fn mutable_result(
        &mut self,
        arrow: Node<'a, '_>,
        d: &Details,
        types: &BTreeMap<&str, String>,
    ) -> bool {
        let function = arrow.attribute("data-rv-var").unwrap();
        if !function.starts_with('f') {
            return false;
        }
        let call = arrow.attribute("data-rv-label").unwrap();
        let to = arrow.attribute("data-rv-to-label").unwrap();
        let slot = arrow.attribute("data-rv-to").unwrap();
        let caller = slot == "caller";
        let argument = slot.starts_with('f');
        let text = &d.items[0].text;
        let shared = text.starts_with(&format!("{call} returns a mutable reference. "));
        let prefix = match (shared, caller, argument) {
            (false, true, _) => {
                format!("The mutable reference that {call} returns goes to the caller.")
            }
            (false, false, true) => {
                format!("The mutable reference that {call} returns is passed to {to}.")
            }
            (false, false, false) => {
                format!("{to} is assigned the mutable reference that {call} returns.")
            }
            (true, true, _) => format!(
                "{call} returns a mutable reference. The caller receives an immutable reborrow."
            ),
            (true, false, true) => format!(
                "{call} returns a mutable reference. An immutable reborrow is passed to {to}."
            ),
            (true, false, false) => {
                format!("{call} returns a mutable reference. {to} receives an immutable reborrow.")
            }
        };
        let Some(dependency) = text.strip_prefix(&prefix) else {
            assert!(
                !shared && !text.starts_with("The mutable reference that "),
                "{text}"
            );
            return false;
        };
        let site = d.pieces[0][0];
        assert_eq!(
            arrow.attribute("data-rv-event").unwrap(),
            if shared { "copy" } else { "move" }
        );
        let start = if caller || argument {
            " Using it keeps ".to_owned()
        } else {
            assert!(types[slot].starts_with('&'));
            assert_eq!(types[slot].starts_with("&mut "), !shared);
            format!(" By {call}’s signature, using {to} keeps ")
        };
        let owners = dependency
            .strip_prefix(&start)
            .and_then(|s| s.strip_suffix(" borrowed."))
            .expect("required inputs of mutable result");
        self.link(function, site, call, Some(owners.to_owned()));
        assert!(self.mutable.insert(site, BTreeMap::new()).is_none());
        if shared {
            assert!(self.reborrowed.insert(site));
        }
        true
    }

    pub(super) fn chosen(&self, via: Token, visits: &[u32]) -> Option<BTreeMap<Token, &'a str>> {
        let ways = self.mutable.get(&via)?;
        Some(
            visits
                .iter()
                .filter_map(|v| ways.get(v))
                .flatten()
                .copied()
                .collect(),
        )
    }

    // Stop at the loan of the immediate argument. When that
    // argument was a copy, look through the receipt in force at
    // the copy. An incoming shared parameter has no local issuer.
    fn borrowed_inputs(
        &self,
        function: &'a str,
        visit: u32,
        suppliers: &Suppliers<'a>,
    ) -> BTreeSet<(usize, Token, &'a str)> {
        let mut pending = vec![(function, usize::MAX)];
        let mut seen = BTreeSet::new();
        let mut loans = BTreeSet::new();
        while let Some((value, until)) = pending.pop() {
            if !seen.insert((value, until)) {
                continue;
            }
            // A result passed straight to the next call has an
            // input list even without a named receiving column.
            if value.starts_with('f') {
                for &(to, v, from, input) in &self.required {
                    if to != value || v != visit {
                        continue;
                    }
                    match input {
                        Argument::Loan(issue, at) => {
                            loans.insert((at, issue, from));
                        }
                        Argument::Nested => pending.push((from, until)),
                        Argument::Name(at) => pending.push((from, at)),
                    }
                }
            } else if let Some((_, s)) = suppliers
                .get(&(value, visit))
                .and_then(|all| all.range(..=until).next_back())
            {
                if let Some(site) = s.issue {
                    loans.insert((s.at, site, s.from));
                } else {
                    pending.push((s.from, s.at - usize::from(s.from == value)));
                }
            }
        }
        loans
    }

    pub(in super::super) fn result_inputs(
        &mut self,
        group: Node<'a, '_>,
        source: &Source<'_>,
        types: &BTreeMap<&str, String>,
        exclusive: &BTreeSet<Token>,
        suppliers: &Suppliers<'a>,
    ) {
        if self.mutable.is_empty() && self.stored.is_empty() {
            return;
        }
        let names = group
            .children()
            .filter(|h| matches!(h.attribute("data-rv-kind"), Some("header" | "temporary")))
            .map(|h| {
                (
                    h.attribute("data-rv-var").unwrap(),
                    (
                        h.attribute("data-rv-label").unwrap(),
                        h.attribute("data-rv-kind") == Some("temporary"),
                    ),
                )
            })
            .collect::<BTreeMap<_, _>>();
        for arrow in group
            .children()
            .filter(|m| m.attribute("data-rv-kind") == Some("arrow"))
        {
            let function = arrow.attribute("data-rv-var").unwrap();
            let Some(&via) = self.origins.get(function) else {
                continue;
            };
            let mutable = self.mutable.contains_key(&via);
            if !mutable && !self.stored.contains(&via) {
                continue;
            }
            let d = caption(arrow, source);
            let start = 1 + usize::from(arrow.attribute("data-rv-to") != Some("caller"));
            assert!(d.pieces.len() > start, "missing required arguments");
            let mut ways = Vec::new();
            for visit in visits(arrow) {
                let actual = self.borrowed_inputs(function, visit, suppliers);
                assert!(
                    !mutable || actual.iter().any(|(_, site, _)| exclusive.contains(site)),
                    "missing mutable argument at {via:?}"
                );
                let mut owners = Vec::new();
                let mut loans = BTreeSet::new();
                for (_, site, base) in actual {
                    loans.insert((site, base));
                    let (label, anonymous) = names[base];
                    let owner = if anonymous {
                        assert!(!types.contains_key(base));
                        assert!(label.starts_with("the temporary "));
                        label.to_owned()
                    } else if types[base].starts_with('&') {
                        assert!(types[base].starts_with("&mut "));
                        format!("what {label} points to")
                    } else {
                        label.to_owned()
                    };
                    if !owners.contains(&owner) {
                        owners.push(owner);
                    }
                }
                if let Some(by_visit) = self.mutable.get_mut(&via) {
                    assert!(by_visit.insert(visit, loans).is_none());
                }
                ways.push(owners);
            }
            let required = requirements(&ways);
            assert_eq!(
                self.calls[&via].1.as_ref(),
                (!required.is_empty()).then_some(&required),
                "inputs at {via:?}"
            );
        }
        assert!(self.mutable.values().all(|ways| !ways.is_empty()));
    }
}

// Common names keep their first issue order. The remaining sets
// describe alternatives. Two visits may have the same names but
// different input sites.
fn requirements(ways: &[Vec<String>]) -> String {
    fn list(names: &[String], word: &str) -> String {
        match names {
            [] => String::new(),
            [a] => a.clone(),
            [a, b] => format!("{a} {word} {b}"),
            [xs @ .., z] => format!("{}, {word} {z}", xs.join(", ")),
        }
    }
    let common = ways[0]
        .iter()
        .filter(|n| ways.iter().all(|w| w.contains(n)))
        .cloned()
        .collect::<Vec<_>>();
    let mut text = list(&common, "and");
    let mut alternatives = BTreeSet::new();
    for w in ways {
        alternatives.insert(
            w.iter()
                .filter(|n| !common.contains(n))
                .cloned()
                .collect::<BTreeSet<_>>(),
        );
    }
    let optional = alternatives.remove(&BTreeSet::new());
    if !alternatives.is_empty() {
        if !text.is_empty() {
            text.push_str(if optional {
                " borrowed and may also keep "
            } else {
                " borrowed and also keeps "
            });
        }
        let either = alternatives.len() > 1 && alternatives.iter().any(|v| v.len() > 1);
        let options = alternatives
            .into_iter()
            .map(|v| list(&v.into_iter().collect::<Vec<_>>(), "and"))
            .collect::<Vec<_>>();
        if either {
            text.push_str("either ");
            text.push_str(&options.join(", or "));
        } else {
            text.push_str(&list(&options, "or"));
        }
    }
    text
}
