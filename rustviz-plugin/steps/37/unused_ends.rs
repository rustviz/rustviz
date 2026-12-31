#![allow(unused)]

fn both<'a>(x: &'a String, y: &'a String) -> &'a String { x }
fn id(s: &String) -> &String { s }

fn short(mut a: String, mut b: String) {
    both(&a, &b);
    both(
        &b,
        &a,
    );
    id(id(&a));
    let first = &a;
    both(first, first);
    a.push_str("!");
    b.push_str("?");
}
