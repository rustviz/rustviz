struct Writer<'a>(&'a mut Option<String>);
fn change(w: Writer<'_>) {
    *w.0 = None;
}
fn main() {
    let mut v = Some(String::from("before"));
    let w = Writer(&mut v);
    change(w);
    assert_eq!(v, None);
}
