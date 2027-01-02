//! Recover the borrowed place at the root of each printed argument.
//! An index used in a calculation or inside another call has a
//! different parent and cannot pay for the direct handoff here.
use super::*;

pub(super) struct Place {
    receiver: Extent,
    target: Extent,
}

impl Ends {
    pub(super) fn printed_input(&mut self, m: &syn::Macro, value: &Expr) {
        let value = match ungroup(value) {
            Expr::Reference(r) => ungroup(&r.expr),
            v => v,
        };
        if let Expr::Index(i) = value {
            let at = brackets(i);
            let name = ungroup(&i.expr).span().byte_range();
            let place = Place {
                receiver: (name.start, name.end),
                target: head(m),
            };
            assert!(self.printed.insert(at, place).is_none());
        }
    }
}

pub(in crate::common::page) fn borrowed(source: &Source<'_>, key: &[[usize; 3]]) -> bool {
    let (prefix, ends) = index(source);
    ends.printed.contains_key(&extent(source, *prefix, key))
}

pub(in crate::common::page) fn check(
    group: Node<'_, '_>,
    source: &Source<'_>,
    f: &Function,
    arms: &loans::Arms,
) {
    let (prefix, ends) = index(source);
    if ends.printed.is_empty() {
        return;
    }
    let (&start, &end) = ends.blocks.range(f.heading.end - prefix..).next().unwrap();
    for (&key, place) in ends.printed.range((start, 0)..(end, 0)) {
        // The same spelling can occur in a sibling block, or in
        // the initializer of a later binding with this name.
        let spelling = &source.text[prefix + place.receiver.0..prefix + place.receiver.1];
        let header = group
            .children()
            .filter(|m| m.attribute("data-rv-kind") == Some("header"))
            .filter_map(|m| {
                let token = caption(m, source).pieces[0][0];
                let name = source.token(token);
                let pos = source.bytes(token).start - prefix;
                if pos >= place.receiver.0
                    || name.trim_start_matches("r#") != spelling.trim_start_matches("r#")
                {
                    return None;
                }
                if let Some(init) = ends.initializers.get(&pos) {
                    let (_, &close) = ends
                        .blocks
                        .range(..pos)
                        .rev()
                        .find(|(_, end)| **end > pos)?;
                    if init.end > place.receiver.0 || close <= place.receiver.0 {
                        return None;
                    }
                }
                Some((pos, m))
            })
            .max_by_key(|(pos, _)| *pos)
            .expect("no visible receiver")
            .1;
        let mut delivered = 0;
        let mut received = 0;
        let mut all = 0;
        for m in group.children().filter(|m| m.has_attribute("data-rv-kind")) {
            let ways = visits(m).fold(0u64, |set, i| set | (1u64 << i));
            all |= ways;
            if m.attribute("data-rv-kind") != Some("arrow") {
                continue;
            }
            let d = caption(m, source);
            let at = |n: usize| extent(source, *prefix, &d.pieces[n]);
            if at(0) == place.receiver && d.pieces.len() >= 2 && at(1) == key {
                assert_eq!(m.attribute("data-rv-var"), header.attribute("data-rv-var"));
                assert_eq!(
                    m.attribute("data-rv-label"),
                    header.attribute("data-rv-label")
                );
                assert_eq!(received & ways, 0);
                received |= ways;
            }
            if at(0) != key {
                continue;
            }
            let label = m.attribute("data-rv-label").unwrap();
            let name = m.attribute("data-rv-to-label").unwrap();
            let owner = loans::indexed(source, label, &d.pieces[0]);
            assert_eq!(at(1), place.target);
            assert_eq!(at(2), place.receiver);
            assert_eq!(header.attribute("data-rv-label"), Some(owner));
            let sentence = format!("An immutable reference to {label} is passed to {name}.");
            assert!(
                d.items[0].text.starts_with(&sentence),
                "{}",
                d.items[0].text
            );
            assert_eq!(delivered & ways, 0);
            delivered |= ways;
        }
        let required = arms.reaching(key.0 + prefix, all);
        assert_ne!(required, 0);
        assert_eq!(received, required, "absent list in {}", f.name);
        assert_eq!(delivered, required, "absent element in {}", f.name);
    }
}
