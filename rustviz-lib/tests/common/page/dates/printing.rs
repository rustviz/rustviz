//! Recover the borrowed place at the root of each printed argument.
//! An index used in a calculation or inside another call has a
//! different parent and cannot pay for the direct handoff here.
use super::*;

pub(super) struct Place {
    receiver: usize,
    target: usize,
}

impl Ends {
    pub(super) fn printed_input(&mut self, m: &syn::Macro, value: &Expr) {
        let value = match ungroup(value) {
            Expr::Reference(r) => ungroup(&r.expr),
            v => v,
        };
        if let Expr::Index(i) = value {
            let at = i.bracket_token.span.open().byte_range().start;
            let place = Place {
                receiver: ungroup(&i.expr).span().byte_range().start,
                target: m.path.span().byte_range().start,
            };
            assert!(self.printed.insert(at, place).is_none());
        }
    }
}

pub(in crate::common::page) fn borrowed(source: &Source<'_>, key: [usize; 3]) -> bool {
    let (prefix, ends) = index(source);
    ends.printed
        .contains_key(&(source.bytes(key).start - prefix))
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
    for (&key, place) in ends.printed.range(start..end) {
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
            let byte = |n: usize| source.bytes(d.pieces[n][0]).start - prefix;
            if byte(0) == place.receiver && d.pieces.len() >= 2 && byte(1) == key {
                assert_eq!(received & ways, 0);
                received |= ways;
            }
            if byte(0) != key {
                continue;
            }
            let label = m.attribute("data-rv-label").unwrap();
            let name = m.attribute("data-rv-to-label").unwrap();
            let owner = loans::indexed(source, label, &d.pieces[0]);
            assert_eq!(byte(1), place.target);
            assert_eq!(byte(2), place.receiver);
            assert_eq!(source.token(d.pieces[2][0]), owner);
            let sentence = format!("An immutable reference to {label} is passed to {name}.");
            assert!(
                d.items[0].text.starts_with(&sentence),
                "{}",
                d.items[0].text
            );
            assert_eq!(delivered & ways, 0);
            delivered |= ways;
        }
        let required = arms.reaching(key + prefix, all);
        assert_ne!(required, 0);
        assert_eq!(received, required, "absent list in {}", f.name);
        assert_eq!(delivered, required, "absent element in {}", f.name);
    }
}
