fn check(_flag: bool) {
    let mut s = String::from("a");
    let r = &mut s;
    r.push('b');
    let len = || r.len();
    for _ in 0..2 {
        assert_eq!(len(), 2);
    }
    assert_eq!(s, "ab");
}
fn main() {
    check(true);
    check(false);
}
