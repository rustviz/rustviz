//! No time elapses on the page between a returning Index and the
//! copy. The function sign identifies the actual brackets.
use super::*;
use crate::steps::words::{CopiedElement, Receipt};

impl Book<'_> {
    pub(super) fn copies_element(&self, index: Id) -> bool {
        matches!(self.to[index], Destination::Calculation)
            || matches!(self.to[index], Destination::Store(_, target)
                if !self.f.bindings[target.slot].ty.is_reference())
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
        let target = match self.to[index] {
            Destination::Store(_, p) => Some(p),
            Destination::Calculation => None,
            _ => unreachable!("wrong destination for an element"),
        };
        let copy = CopiedElement {
            expression: expression(self.file, source.token, path),
            owner: self.body.columns[source.slot].label.clone(),
            name: target.map(|p| self.body.columns[p.slot].label.clone()),
        };
        (Receipt::Element(copy), target.map(|p| p.token))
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
