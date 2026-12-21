// Capture operands, result fields and coercions have individual origins.
use std::ops::Deref;

struct Pair<'a> { left: &'a String, right: &'a String }

fn swapped<'a>(x: &'a String, y: &'a String) -> Pair<'a> {
    Pair { left: y, right: x }
}

fn identity(s: &String) -> &String { s }

fn captures() {
    let flag = true;
    let held = String::from("owned");
    let f = move || { if flag { drop(held); } };
    f();
    let other = String::from("also owned");
    let count = 2;
    let g = move || { drop(other); count };
    println!("{}", g());
}

fn fields() {
    let a = String::from("a");
    let b = String::from("b");
    let pair = swapped(&a, &b);
    assert!(std::ptr::eq(pair.left, &b));
    assert!(std::ptr::eq(pair.right, &a));
}

fn coercion() {
    let boxed = Box::new(String::from("payload"));
    let view = identity(&boxed);
    assert!(std::ptr::eq(view, &*boxed));
}

fn explicit_calls() {
    let s = String::from("text");
    let compact = Deref::deref(&s);
    let spaced = Deref::deref (&s);
    let method = s.deref ();
    println!("{compact} {spaced} {method}");
}

fn main() {
    captures();
    fields();
    coercion();
    explicit_calls();
}
