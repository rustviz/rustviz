//! A type slot accepts a closed noun or the syntax of one Rust type.
//! Module paths are shortened on the type tree, before it is used in
//! a name or a sentence. In particular this keeps the arguments of
//! each segment, including associated types and higher-ranked bounds.
use super::{How, Name, Place};
use serde::Serialize;
use std::str::FromStr;
use syn::visit::{self, Visit};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct TypeName(Box<str>);

pub enum TypeForm {
    Apply(RustType, Vec<Parameter>),
    Associated(TypeName, Option<TypeName>, TypeName),
    Through(How, TypeName),
    Pointer(How, TypeName),
    Elements(Vec<TypeName>),
    ArrayOf(TypeName, ConstExpr),
    SliceOf(TypeName),
    Pattern(TypeName, Refinement),
    Trait(Bounds),
    UnsafeBinder(Binder),
    Rust(RustType),
    Value,
    UnitValue,
    Tuple,
    Array,
    Slice,
    Reference(How),
    RawPointer,
    Function,
    FunctionPointer,
    Closure,
    Coroutine,
    ClosureType,
    CoroutineType,
    FunctionItem,
}

impl TypeName {
    pub fn of(form: TypeForm) -> Self {
        use TypeForm::*;
        let pointer = matches!(form, Pointer(..));
        Self(match form {
            Associated(owner, via, item) => match via {
                Some(via) => {
                    format!("<{} as {}>::{}", owner.label(), via.label(), item.label()).into()
                }
                None => format!("<{}>::{}", owner.label(), item.label()).into(),
            },
            Apply(name, args) => {
                let args = args
                    .into_iter()
                    .map(|arg| match arg {
                        Parameter::Type(t) => t.0.into_string(),
                        Parameter::Erased => "'_".into(),
                        Parameter::Const(n) => {
                            let value = &n.0;
                            let standalone = matches!(
                                syn::parse_str::<syn::Expr>(value),
                                Ok(syn::Expr::Path(_) | syn::Expr::Lit(_) | syn::Expr::Block(_))
                            );
                            if standalone {
                                value.to_string()
                            } else {
                                format!("{{ {value} }}")
                            }
                        }
                    })
                    .collect::<Vec<_>>();
                if args.is_empty() {
                    name.0
                } else {
                    format!("{}<{}>", name.0, args.join(", ")).into()
                }
            }
            Through(h, t) | Pointer(h, t) => {
                let prefix = match (pointer, h) {
                    (false, How::Shared) => "&",
                    (false, How::Mutable) => "&mut ",
                    (true, How::Shared) => "*const ",
                    (true, How::Mutable) => "*mut ",
                };
                let ty = t.label();
                if ty.starts_with("impl ") || ty.starts_with("dyn ") {
                    format!("{prefix}({ty})").into()
                } else {
                    format!("{prefix}{ty}").into()
                }
            }
            Elements(xs) if xs.len() == 1 => format!("({},)", xs[0].label()).into(),
            Elements(xs) => format!("({})", list(xs)).into(),
            ArrayOf(t, n) => format!("[{}; {}]", t.label(), n.0).into(),
            SliceOf(t) => format!("[{}]", t.label()).into(),
            Pattern(t, n) => format!("({}) is {}", t.label(), n.0).into(),
            Trait(t) => t.0,
            UnsafeBinder(t) => t.0,

            Rust(t) => t.0,
            Value => "value".into(),
            UnitValue => "unit value".into(),
            Tuple => "tuple".into(),
            Array => "array".into(),
            Slice => "slice".into(),
            Reference(How::Shared) => "immutable reference".into(),
            Reference(How::Mutable) => "mutable reference".into(),
            RawPointer => "raw pointer".into(),
            Function => "function".into(),
            FunctionPointer => "function pointer".into(),
            Closure => "closure".into(),
            Coroutine => "coroutine".into(),
            ClosureType => "The closure type".into(),
            CoroutineType => "The coroutine type".into(),
            FunctionItem => "The function item".into(),
        })
    }

    pub(crate) fn label(&self) -> &str {
        &self.0
    }
}

impl Name {
    pub fn temporary(ty: &TypeName, place: Place) -> Self {
        Self {
            text: format!("the temporary {}", ty.label()),
            var: None,
            place: Some(place),
        }
    }
}

/// Pieces used only where Rust accepts a const argument or a bound.
/// Nightly rustc's language for these also includes e.g. associated
/// const equality, patterns and unsafe binders, outside syn's grammar.
pub struct ConstExpr(Box<str>);
pub struct Bounds(Box<str>);
pub struct Refinement(Box<str>);
pub struct Binder(Box<str>);

fn tokens(s: &str) -> Result<Box<str>, ()> {
    // Require a nonempty tree of balanced Rust tokens. A diagnostic
    // assigning a source location to an anonymous type is not a token.
    let stream = s.parse::<proc_macro2::TokenStream>().map_err(|_| ())?;
    if stream.is_empty()
        || s.contains("closure@")
        || s.contains("coroutine@")
        || s.contains("::{opaque#")
        || s.contains("::{closure#")
    {
        return Err(());
    }
    if s.contains(['\n', '\r']) {
        return Ok(stream.to_string().into_boxed_str());
    }
    Ok(s.into())
}

impl FromStr for ConstExpr {
    type Err = ();
    fn from_str(s: &str) -> Result<Self, ()> {
        tokens(s).map(Self)
    }
}
impl FromStr for Bounds {
    type Err = ();
    fn from_str(s: &str) -> Result<Self, ()> {
        if !s.starts_with("impl ") && !s.starts_with("dyn ") {
            return Err(());
        }
        let ts = tokens(s)?;
        // A trait may have a higher-ranked function signature. Visit its
        // paths in the syntax tree without erasing any of those binders.
        let mut paths = Paths::default();
        if let Ok(t) = syn::parse_str::<syn::Type>(&ts) {
            paths.visit_type(&t)
        }
        paths.apply(&ts).map(|t| Self(t.0))
    }
}
impl FromStr for Refinement {
    type Err = ();
    fn from_str(s: &str) -> Result<Self, ()> {
        tokens(s).map(Self)
    }
}
impl FromStr for Binder {
    type Err = ();
    fn from_str(s: &str) -> Result<Self, ()> {
        if !s.starts_with("unsafe<") {
            return Err(());
        }
        tokens(s).map(Self)
    }
}

pub enum Parameter {
    Type(TypeName),
    Erased,
    Const(ConstExpr),
}

fn list(args: Vec<TypeName>) -> String {
    args.iter()
        .map(|a| a.label())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Only a parsed type fits here. No function body, diagnostic text,
/// source-location literal, or unexpanded macro is a type name.
pub struct RustType(Box<str>);

#[derive(Default)]
struct Paths {
    prefixes: Vec<std::ops::Range<usize>>,
    invalid: bool,
}

impl Paths {
    fn path(&mut self, path: &syn::Path, len: usize) {
        if len < 2 {
            return;
        }
        let first = &path.segments[0].ident;
        // Leave T::Item and the associated part of a qualified path intact.
        if first == "std" || first == "core" || first == "alloc" {
            let start = path.leading_colon.map_or(first.span(), |p| p.spans[0]);
            let last = &path.segments[len - 1].ident;
            self.prefixes
                .push(start.byte_range().start..last.span().byte_range().start);
        }
    }
}

impl<'a> Visit<'a> for Paths {
    fn visit_type_path(&mut self, p: &'a syn::TypePath) {
        self.path(
            &p.path,
            p.qself
                .as_ref()
                .map_or(p.path.segments.len(), |q| q.position),
        );
        visit::visit_type_path(self, p);
    }
    fn visit_trait_bound(&mut self, b: &'a syn::TraitBound) {
        self.path(&b.path, b.path.segments.len());
        visit::visit_trait_bound(self, b);
    }
    fn visit_type(&mut self, t: &'a syn::Type) {
        self.invalid |= matches!(t, syn::Type::Verbatim(_) | syn::Type::Macro(_));
        visit::visit_type(self, t);
    }
}

impl FromStr for RustType {
    type Err = ();
    fn from_str(source: &str) -> Result<Self, ()> {
        let mut chars = source.strip_prefix("r#").unwrap_or(source).chars();
        let first = chars.next().ok_or(())?;
        if (first == '_' || unicode_ident::is_xid_start(first))
            && chars.all(unicode_ident::is_xid_continue)
        {
            return Ok(Self(source.into()));
        }
        // Neither comments nor locations belong to the type, even as
        // tokens nested inside a const argument.
        if source.contains(['@', '\n', '\r']) || source.contains("/*") || source.contains("//") {
            return Err(());
        }
        let ty = syn::parse_str::<syn::Type>(source).map_err(|_| ())?;
        let mut tree = Paths::default();
        tree.visit_type(&ty);
        tree.apply(source)
    }
}
impl Paths {
    fn apply(mut self, source: &str) -> Result<RustType, ()> {
        if self.invalid {
            return Err(());
        }
        self.prefixes.sort_unstable_by_key(|r| r.start);
        let mut s = String::new();
        let mut at = 0;
        for range in self.prefixes {
            if range.start < at {
                continue;
            }
            s.push_str(&source[at..range.start]);
            at = range.end;
        }
        s.push_str(&source[at..]);
        Ok(RustType(s.into_boxed_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spelling_keeps_parameters_and_lifetimes() {
        let show = |s: &str| TypeName::of(TypeForm::Rust(s.parse().unwrap()));
        assert_eq!(
            show("&std::cell::RefCell<std::string::String>").label(),
            "&RefCell<String>"
        );
        assert_eq!(
            show("for<'a> fn(&'a u8, &str) -> &'a u8").label(),
            "for<'a> fn(&'a u8, &str) -> &'a u8"
        );
        assert_eq!(
            show("<T as std::iter::Iterator>::Item").label(),
            "<T as Iterator>::Item"
        );
        assert_eq!(
            show("(编号, [std::vec::Vec<T::Item>; N])").label(),
            "(编号, [Vec<T::Item>; N])"
        );
        assert_eq!(
            show("impl std::future::Future<Output = std::string::String>").label(),
            "impl Future<Output = String>"
        );
        assert_eq!(
            show("&dyn for<'a> std::ops::Fn(&'a str) -> bool").label(),
            "&dyn for<'a> Fn(&'a str) -> bool"
        );
    }

    #[test]
    fn compiler_diagnostics_are_not_rust_types() {
        for bad in [
            "{closure@/home/user/demo.rs:4:6}",
            "Option<{closure@1:2}>",
            "injected words",
            "fn() {f}",
            "T /* note */",
            "",
        ] {
            assert!(bad.parse::<RustType>().is_err(), "{bad}");
        }
    }
}
