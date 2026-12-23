pub fn f(s: String, ok: bool) {
    assert!(ok, "{}", {
        let x = s;
        let n = x.len();
        n
    });
    drop(s);
}
