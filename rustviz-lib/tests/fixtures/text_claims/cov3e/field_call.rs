struct Pair {
    x: String,
}
fn field(p: &mut Pair) -> &mut String {
    &mut p.x
}
fn second<'a>(_: &'a String, b: &'a String) -> &'a String {
    b
}
fn main() {
    let mut p = Pair {
        x: String::from("old"),
    };
    let r = field(&mut p);
    r.push('!');
    let s = String::from("a");
    let b = second(&s, &p.x);
    assert!(std::ptr::eq(b, &p.x));
    let mut count = 4;
    let c = &mut count;
    *c = 5;
    assert_eq!(count, 5);
}
