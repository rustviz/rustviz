pub fn f(a: i32, b: i32, s: String) {
    assert_ne!(a, b, "{}", { drop(s); 1 });
    drop(s);
}
