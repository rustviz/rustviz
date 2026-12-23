fn take(a: &[u8]) { let _ = a; }
fn with(a: &[u8], n: usize) { let _ = (a, n); }
fn later() -> usize { 1 }
fn demo() {
    let a = [1u8, 2];
    take(&a);
    let call: fn(&[u8]) = take;
    call(&a);
    let indirect = |_: &[u8]| {};
    indirect(&a);
    with(&a, later());
    let a = [3, 4];
    take(&a);
}
