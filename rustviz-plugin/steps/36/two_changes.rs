#![allow(unused)]

fn either<'a>(x: &'a String, y: &'a String) -> &'a String { x }

fn change(s: &mut String) {
    s.push_str("!");
}

fn keep_both(mut a: String, mut b: String) {
    let r = either(&a, &b);
    let q = r;
    println!("{q}");
    b.push_str("?");
    change(&mut a);
}

fn same(mut s: String) {
    let r = either(&s, &s);
    let copy = r;
    change(&mut s);
}
