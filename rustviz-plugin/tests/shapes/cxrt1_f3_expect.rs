// shape: cxrt1: moved binding across expect.
// Found by cxfix1 (F3 sibling); the name remains in scope after the operation.
pub fn demo(value: Option<usize>) {
    let moved = String::from("gone");
    drop(moved);
    let _n = value.expect("value");
    std::hint::black_box(1);
}
