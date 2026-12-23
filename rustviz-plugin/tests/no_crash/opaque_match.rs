//! A `match` opens the `impl Trait` it looks at: its parts are those of the
//! type behind it.
#![feature(type_alias_impl_trait)]

type Hidden = impl Sized;

#[define_opaque(Hidden)]
fn make() -> Hidden {
    Some((String::from("a"), 1))
}

#[define_opaque(Hidden)]
fn open(x: Hidden) {
    match x {
        Some((s, n)) => {
            let text: String = s;
            let number: i32 = n;
            println!("{text}{number}");
        }
        None => {}
    }
}

fn main() {
    open(make());
}
