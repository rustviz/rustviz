pub fn f(mut s: String, ok: bool) {
    assert!(ok, "bad {}", {
        let r = &mut s;
        r.clear();
        r.len()
    });
    drop(s);
}
