//! `b` is a `Box`, `x` is it behind an `impl Trait`: there is a `*b`, but no
//! `*x`.
#![feature(type_alias_impl_trait)]

type Hidden = impl Sized;

#[define_opaque(Hidden)]
fn make() -> Hidden {
    Box::new(Some(String::from("a")))
}

#[define_opaque(Hidden)]
fn open(x: Hidden) {
    let b: Box<Option<String>> = x;
    match *b {
        Some(s) => println!("{s}"),
        None => {}
    }
}

fn main() {
    open(make());
}
