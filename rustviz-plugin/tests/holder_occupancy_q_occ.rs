// Occupancy comes from the reaching MIR value, never a lifetime's loan union.
fn choose<'a>(a: &'a String, b: &'a String, c: bool) -> &'a String {
    if c { a } else { b }
}
fn main() {
    let a = String::from("a");
    let b = String::from("b");
    let c = std::hint::black_box(false);
    let mut refs: Vec<&String> = Vec::new();
    assert!(refs.is_empty());
    refs.push(choose(&a, &b, c));
    assert_eq!(refs[0], &b);
    let maybe = if c { Some(&a) } else { None };
    assert!(maybe.is_none());
    let selected = if c { Some(&a) } else { Some(&b) };
    assert_eq!(selected, Some(&b));
    let none: Option<&String> = None;
    assert!(none.is_none());
}
