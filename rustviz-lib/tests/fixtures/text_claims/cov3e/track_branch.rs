fn check(flag: bool) {
    let mut s = String::from("a");
    let r = &mut s;
    r.push('b');
    let len = || r.len();
    if flag {
        assert_eq!(len(), 2);
    } else {
        assert_eq!(len(), 2);
    }
    assert_eq!(s, "ab");
}
fn main() {
    check(true);
    check(false);
}
