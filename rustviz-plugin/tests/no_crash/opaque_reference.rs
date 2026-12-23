//! `r` is a reference, `x` is it behind an `impl Trait`: what `r` points to
//! is found through `x`.
#![feature(type_alias_impl_trait)]

type Hidden<'a> = impl Sized;

#[define_opaque(Hidden)]
fn make<'a>(s: &'a mut String) -> Hidden<'a> {
    s
}

#[define_opaque(Hidden)]
fn open<'a>(x: Hidden<'a>) -> usize {
    let r: &'a mut String = x;
    r.push('a');
    let q = &*r;
    q.len()
}

fn main() {
    let mut s = String::from("a");
    println!("{}", open(make(&mut s)));
}
