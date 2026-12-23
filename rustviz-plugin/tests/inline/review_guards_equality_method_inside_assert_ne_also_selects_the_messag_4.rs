pub fn f(a: String, b: String, s: String) {
    assert_ne!(a, b, "{}", { drop(s); 1 });
    drop(s);
}
