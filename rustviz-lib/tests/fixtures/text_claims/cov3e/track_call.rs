fn check(_flag: bool) {
    let mut s = String::from("a");
    let r = &mut s;
    r.push('b');
    let len = || r.len();
    fn get(f: impl Fn() -> usize) -> usize {
        f()
    }
    assert_eq!(get(len), 2);
    assert_eq!(s, "ab");
}
fn main() {
    check(true);
    check(false);
}
