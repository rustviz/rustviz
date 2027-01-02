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

    pub(in super::super) fn mutable_inputs(
        &mut self,
        group: Node<'a, '_>,
        source: &Source<'_>,
        types: &BTreeMap<&str, String>,
        exclusive: &BTreeSet<Token>,
    ) {
        if self.mutable.is_empty() {
            return;
        }
        let names = group
            .children()
            .filter_map(|h| {
                (h.attribute("data-rv-kind") == Some("header")).then(|| {
                    (
                        h.attribute("data-rv-var").unwrap(),
                        h.attribute("data-rv-label").unwrap(),
                    )
                })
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
            if !self.mutable.contains_key(&via) {
                continue;
            }
            let d = caption(arrow, source);
            let start = 1 + usize::from(arrow.attribute("data-rv-to") != Some("caller"));
            assert!(d.pieces.len() > start, "missing required arguments");
            for visit in visits(arrow) {
                assert_eq!(
                    self.required
                        .iter()
                        .filter(|(to, v, _, _)| *to == function && *v == visit)
                        .count(),
                    d.pieces.len() - start,
                    "not every mutable argument has a supplying arrow"
                );
                let mut actual = self
                    .borrowed_inputs(via, visit)
                    .into_iter()
                    .collect::<Vec<_>>();
                actual.sort_by_key(|(_, _, at)| *at);
                let mut owners = Vec::new();
                let mut inputs = BTreeMap::new();
                for (base, site, _) in actual {
                    let label = names[base];
                    assert!(
                        exclusive.contains(&site),
                        "expected exclusive loan at {site:?}"
                    );
                    assert!(inputs.insert(base, site).is_none());
                    owners.push(if types[base].starts_with('&') {
                        assert!(types[base].starts_with("&mut "));
                        format!("what {label} points to")
                    } else {
                        label.to_owned()
                    });
                }
                let expected = match owners.as_slice() {
                    [] => panic!("missing mutable loan at {via:?}"),
                    [x] => x.clone(),
                    [x, y] => format!("{x} and {y}"),
                    [xs @ .., z] => format!("{}, and {z}", xs.join(", ")),
                };
                assert_eq!(self.calls[&via].1.as_deref(), Some(expected.as_str()));
                let old = self.mutable.insert(via, inputs).unwrap();
                if !old.is_empty() {
                    assert_eq!(&old, &self.mutable[&via]);
                }
            }
        }
        assert!(self.mutable.values().all(|m| !m.is_empty()));
    }
}
