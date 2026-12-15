fn check(_flag: bool) {
    let mut s = String::from("a");
    let alias = &mut s;
    let r = alias;
    r.push('b');
    let len = || r.len();
    assert_eq!(len(), 2);
    assert_eq!(s, "ab");
}
fn main() {
    check(true);
    check(false);
}
