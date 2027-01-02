//! No time elapses on the page between a returning Index and the
//! copy. The function sign identifies the actual brackets.
use super::*;
use crate::steps::words::{CopiedElement, ElementUse, Receipt};

impl Book<'_> {
    /// Use the demands at this break. A loan from an element
    /// inserted later cannot be mentioned before that insertion.
    pub(super) fn element_loans(
        &self,
        gap: &history::Gap,
        slot: Slot,
        demands: &[history::Demand],
        links: &mut Vec<Site>,
    ) -> Vec<crate::steps::words::ElementLoans> {
        let mut seen = std::collections::BTreeSet::new();
        let mut groups = std::collections::BTreeMap::<Vec<_>, Vec<_>>::new();
        for d in demands {
            let Holder::Named {
                slot: name,
                receipt,
            } = d.by
            else {
                continue;
            };
            if !self
                .h
                .shared
                .references
                .get(&receipt)
                .is_some_and(|r| matches!(r.origin, Origin::Element(_)))
                || !seen.insert(name)
            {
                continue;
            }
            let owners: Vec<_> = gap.active.iter().copied().zip(&gap.slots).filter_map(|(s, a)| {
                a.demands.iter().any(|other| other.by == d.by
                    && matches!(self.h.events[other.issue].action, Borrow { access, .. } if access.direct_shared())
                ).then_some(s)
            }).collect();
            if owners.len() >= 2 && owners.contains(&slot) {
                groups
                    .entry(owners)
                    .or_default()
                    .push(self.f.bindings[name].label.clone());
            }
        }
        groups
            .into_iter()
            .map(|(slots, names)| {
                links.extend(slots.iter().map(|&s| self.f.bindings[s].token));
                let owners = slots
                    .into_iter()
                    .map(|s| self.f.bindings[s].label.clone())
                    .collect();
                crate::steps::words::ElementLoans { names, owners }
            })
            .collect()
    }

    pub(super) fn reads_reference(&self, index: Id) -> bool {
        self.h
            .events
            .get(index + 1)
            .and_then(|e| e.action.reference_element())
            == Some(index)
    }

    pub(super) fn copies_element(&self, index: Id) -> bool {
        self.reads_reference(index)
            || matches!(self.to[index], Destination::Calculation)
            || matches!(self.to[index], Destination::Store(receipt, _)
                if self.h.shared.references.get(&receipt).is_none_or(|r| r.origin == Origin::Element(index)))
    }

    pub(super) fn element_receipt(&self, index: Id) -> (Receipt, Option<Site>) {
        let Call { path, ref args, .. } = self.h.events[index].action else {
            unreachable!()
        };
        let Input::From(head) = args[0] else {
            unreachable!()
        };
        let (Read { source, .. } | Borrow { source, .. }) = self.h.events[head].action else {
            unreachable!()
        };
        let (use_as, target) = if self.reads_reference(index) {
            let (to, site) = self.destination_receipt(index);
            let direction = match to {
                Receipt::Binding(name) => ElementUse::Binding(name),
                Receipt::Argument(name) => ElementUse::Argument(name),
                Receipt::Caller => ElementUse::Caller,
                Receipt::Part => ElementUse::Part,
                Receipt::Unused => ElementUse::Unused,
                Receipt::Element(_) => unreachable!(),
            };
            (direction, site)
        } else {
            match self.to[index] {
                Destination::Store(_, p) => {
                    let b = &self.f.bindings[p.slot];
                    let use_as = if b.ty.is_reference() {
                        ElementUse::Copy(b.label.clone())
                    } else {
                        ElementUse::Scalar(Some(b.label.clone()))
                    };
                    (use_as, Some(p.token))
                }
                Destination::Calculation => (ElementUse::Scalar(None), None),
                _ => unreachable!("wrong destination for an element"),
            }
        };
        let copy = CopiedElement {
            use_as,
            as_slice: self.reads_reference(index) && self.h.shared.slices.contains(&(index + 1)),
            expression: expression(self.file, source.token, path),
            owner: self.body.columns[source.slot].label.clone(),
        };
        (Receipt::Element(copy), target)
    }
}

fn expression(file: &File, name: Site, path: Site) -> Option<String> {
    use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
    let rest = file.snippet(path);
    let mut label = file.snippet(name).to_owned();
    let mut at = 0;
    for token in tokenize(rest, FrontmatterAllowed::No) {
        let end = at + token.len as usize;
        match token.kind {
            K::Whitespace | K::LineComment { .. } | K::BlockComment { .. } => (),
            K::Ident
            | K::RawIdent
            | K::Literal { .. }
            | K::OpenBracket
            | K::CloseBracket
            | K::Plus
            | K::Minus
            | K::Star
            | K::Slash
            | K::Percent
            | K::Dot
            | K::OpenParen
            | K::CloseParen => label.push_str(&rest[at..end]),
            _ => return None,
        }
        at = end;
    }
    Some(label)
}
