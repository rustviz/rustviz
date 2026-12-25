//! Only the operation written by the reader can supply the name of a call.
//! A called value has no second name as a function.
use crate::Name;
use serde::{Serialize, Serializer};
use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Callee(Operation);

#[derive(Clone, Debug, PartialEq, Eq)]
enum Operation {
    Written(String),
    Operator(&'static str),
    TheCall,
}

const OPERATORS: &[&str] = &[
    "*", "!", "-", "+", "/", "%", "^", "&", "|", "<<", ">>", "==", "!=", "<", "<=", ">=", ">",
    "+=", "-=", "*=", "/=", "%=", "^=", "&=", "|=", "<<=", ">>=", "[]", "?", ".await", "..", "..=",
];

fn identifier(word: &str) -> bool {
    let mut chars = word.strip_prefix("r#").unwrap_or(word).chars();
    chars
        .next()
        .is_some_and(|c| c == '_' || unicode_ident::is_xid_start(c))
        && chars.all(unicode_ident::is_xid_continue)
}

impl Callee {
    /// The span must contain exactly one path, macro name or method.
    pub fn written(source: &str, span: Range<usize>) -> Option<Self> {
        let text = source.get(span)?;
        let path = text.strip_prefix("::").unwrap_or(text);
        let path = path.strip_suffix('!').unwrap_or(path);
        (path.split("::").all(identifier)
            || (path.contains('<')
                && !path.contains(['\n', '\r'])
                && syn::parse_str::<syn::ExprPath>(text).is_ok()))
        .then(|| Self(Operation::Written(text.to_owned())))
    }
    pub fn operator(source: &str, span: Range<usize>) -> Option<Self> {
        let token = source.get(span)?;
        let token = if token.starts_with('[') && token.ends_with(']') {
            "[]"
        } else if token == "await" {
            ".await"
        } else {
            token
        };
        let sign = OPERATORS.iter().find(|&&s| s == token)?;
        Some(Self(Operation::Operator(sign)))
    }
    pub fn indirect() -> Self {
        Self(Operation::TheCall)
    }
    pub fn is_macro(&self) -> bool {
        matches!(&self.0, Operation::Written(s) if s.ends_with('!'))
    }
    pub fn is_index(&self) -> bool {
        matches!(self.0, Operation::Operator("[]"))
    }
    pub fn spelling(&self) -> &str {
        match &self.0 {
            Operation::Written(w) => w,
            _ => self.label(),
        }
    }
    pub fn label(&self) -> &str {
        match &self.0 {
            Operation::Written(w) if w == "for" => "the loop",
            Operation::Written(w) => w,
            Operation::Operator(sign) => sign,
            Operation::TheCall => "the call",
        }
    }
}
impl Serialize for Callee {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.label())
    }
}
impl From<Callee> for Name {
    fn from(c: Callee) -> Self {
        Self::from(c.label())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_call_is_a_path_an_operator_or_an_invocation_of_a_value() {
        let s = "::some::r#fn(v[2])?";
        assert_eq!(Callee::written(s, 0..12).unwrap().label(), "::some::r#fn");
        assert_eq!(Callee::operator(s, 14..17).unwrap().label(), "[]");
        assert_eq!(Callee::operator(s, 18..19).unwrap().label(), "?");
        assert!(Callee::written(s, 0..18).is_none());
        assert_eq!(Callee::operator("f.await", 2..7).unwrap().label(), ".await");
        assert!(Callee::operator("index", 0..5).is_none());
        assert!(Callee::written("x", 0..2).is_none());
        assert_eq!(Callee::indirect().label(), "the call");
    }
}
