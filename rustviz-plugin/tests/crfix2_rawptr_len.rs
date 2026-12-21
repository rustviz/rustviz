// CR13 (crfix2): `(&*p).len()` borrows `*p`, what the raw pointer points
// to; p itself isn't borrowed. rustc: with `let r: &String = unsafe { &*p };`
// live, `p = &t;` still compiles, so p is neither read-only nor unusable.
// (`(*p).len()` is rejected on this nightly: `dangerous_implicit_autorefs`.)
fn main() {
    let s = String::from("s");
    let p: *const String = &s;
    unsafe { let _ = (&*p).len(); }
}
