//! What did rustc get from the source token itself? A constant in
//! MIR can also be the result of a block or a store. In those cases
//! the question about delivery of the result survives.
use super::*;
use history::{Constant, Literal};

#[derive(PartialEq, Eq)]
enum Atom {
    Unit,
    Scalar(Site),
    Address(Site),
}

type Token = (K, usize, usize);

fn ungroup(mut tokens: &[Token]) -> &[Token] {
    while let [(K::OpenParen, ..), inside @ .., (K::CloseParen, ..)] = tokens {
        tokens = inside;
    }
    tokens
}

// This is a recognizer on an already type-checked expression of the
// admitted grammar. Read every significant token. Parentheses may
// enclose the expression or just the operand of a unary minus.
fn atom(file: &File, s: Site, constants: &BTreeSet<Site>) -> Option<Atom> {
    // A name after & can be a local or a unit constructor. Only the
    // body of a checked promotion can establish the latter.
    if constants.contains(&s) {
        let (start, token) = leading(file, s).ok()?;
        return (token == "&").then_some(Atom::Address(file.range(start, s.end)?));
    }
    let mut tokens = Vec::new();
    let mut end = s.start;
    for token in tokenize(fragment(file, s)?, FrontmatterAllowed::No) {
        let start = end;
        end += token.len as usize;
        match token.kind {
            K::Whitespace | K::LineComment { .. } | K::BlockComment { .. } => {}
            K::OpenParen
            | K::CloseParen
            | K::Minus
            | K::Literal { .. }
            | K::Ident
            | K::And
            | K::Or
            | K::Plus
            | K::Star
            | K::Slash
            | K::Percent
            | K::Lt
            | K::Gt
            | K::Eq
            | K::Bang
            | K::Caret => tokens.push((token.kind, start, end)),
            _ => return None,
        }
    }
    let core = ungroup(&tokens);
    if core.is_empty() {
        return (!tokens.is_empty()).then_some(Atom::Unit);
    }
    if let [(K::And, a, _), rest @ ..] = core {
        if rest.is_empty()
            || rest.iter().any(|(kind, b, c)| {
                *kind == K::Ident && !matches!(&file.text[*b..*c], "true" | "false")
            })
        {
            return None;
        }
        return Some(Atom::Address(file.range(*a, core.last()?.2)?));
    }
    let scalar = match core {
        [(K::Minus, ..), rest @ ..] => ungroup(rest),
        t => t,
    };
    match scalar {
        [(K::Literal { .. }, ..)] => {}
        [(K::Ident, start, end)] if matches!(&file.text[*start..*end], "true" | "false") => {}
        _ => return None,
    }
    Some(Atom::Scalar(file.range(core.first()?.1, core.last()?.2)?))
}

pub(super) fn result(file: &File, operand: Site, constants: &BTreeSet<Site>) -> Result<Site> {
    let Some(Atom::Scalar(link) | Atom::Address(link)) = atom(file, operand, constants) else {
        bail!("return operand is not a literal")
    };
    Ok(link)
}

pub(super) fn direct(
    file: &File,
    field: Site,
    constant: &Constant,
    constants: &BTreeSet<Site>,
) -> Result<bool> {
    let written = atom(file, field, constants);
    let immediate = atom(file, constant.site, constants);
    match constant.value {
        Literal::ImplicitUnit => {
            ensure!(
                written.is_none() && immediate.is_none(),
                "unit after an effect"
            );
            return Ok(false);
        }
        Literal::Address(ref ty) => ensure!(
            ty.literal_address() && *ty != Kind::STR && matches!(immediate, Some(Atom::Address(_))),
            "no written address"
        ),
        Literal::Unit => ensure!(immediate == Some(Atom::Unit), "no written unit"),
        Literal::Scalar { .. } | Literal::Text(_) => ensure!(
            matches!(immediate, Some(Atom::Scalar(_))),
            "no written scalar"
        ),
    }
    if written.is_none() {
        ensure!(
            field.start < constant.site.start && constant.site.end < field.end,
            "missing enclosing block"
        );
        return Ok(false);
    }
    ensure!(
        written == immediate && field == constant.site,
        "incomplete field literal"
    );
    Ok(true)
}
