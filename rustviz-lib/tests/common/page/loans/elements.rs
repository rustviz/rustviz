//! A copy arrow from a subscript into a reference name uses the
//! inner reference. Do not follow the borrow of the list as a loan
//! against that reference.
use super::*;

impl<'a> Results<'a> {
    pub(super) fn element_copies(
        &mut self,
        group: Node<'a, '_>,
        source: &Source<'_>,
        pointers: &BTreeSet<&str>,
    ) {
        for output in group.children().filter(|m| {
            m.attribute("data-rv-kind") == Some("arrow")
                && m.attribute("data-rv-event") == Some("copy")
        }) {
            let call = output.attribute("data-rv-var").unwrap();
            let to = output.attribute("data-rv-to").unwrap();
            if !call.starts_with('f') || !pointers.contains(to) || self.origins.contains_key(call) {
                continue;
            }
            let details = caption(output, source);
            if !source.token(details.pieces[0][0]).starts_with('[') {
                continue;
            }
            let [key, target, receiver] = details.pieces.as_slice() else {
                panic!("missing element links")
            };
            assert!(source.token(*key.last().unwrap()).ends_with(']'));
            let text = &details.items[0].text;
            let name = output.attribute("data-rv-to-label").unwrap();
            let incoming = group
                .children()
                .find(|m| {
                    m.attribute("data-rv-kind") == Some("arrow")
                        && m.attribute("data-rv-to") == Some(call)
                        && matches!(m.attribute("data-rv-event"), Some("borrow" | "copy"))
                        && caption(*m, source).pieces.first() == Some(receiver)
                })
                .expect("missing list operand");
            let owner = incoming.attribute("data-rv-label").unwrap();
            assert_eq!(caption(incoming, source).pieces.get(1), Some(key));
            assert!(visits(incoming).eq(visits(output)));
            assert!(text.ends_with(&format!(" copies a reference out of {owner} into {name}.")));
            assert!(group.children().any(|m| {
                m.attribute("data-rv-kind") == Some("fn")
                    && m.attribute("data-rv-var") == Some(call)
                    && m.attribute("data-tooltip-text") == Some(text.as_str())
                    && caption(m, source).pieces == details.pieces
            }));
            assert!(group.children().any(|m| {
                m.attribute("data-rv-kind") == Some("header")
                    && m.attribute("data-rv-var") == Some(to)
                    && caption(m, source).pieces.first() == Some(target)
            }));
            assert!(self.elements.insert(call, (key[0], owner)).is_none());
        }
    }
}
