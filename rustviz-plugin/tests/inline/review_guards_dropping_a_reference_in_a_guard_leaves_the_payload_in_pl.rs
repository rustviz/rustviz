pub fn f(s: String, ok: bool) {
    assert!(ok, "{}", {
        let n = s.clone().len();
        n
    });
    drop(s);
}
