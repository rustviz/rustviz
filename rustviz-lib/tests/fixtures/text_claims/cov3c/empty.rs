fn main() {
    let x: Option<String> = None;
    let r = &x;
    assert!(r.is_none());
}
