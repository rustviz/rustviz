// shape: cxrt1: moved binding across assert_eq.
// Found by cxfix1 (F3 sibling); the name remains in scope after the operation.
pub fn demo(n: usize) {
    let moved = String::from("gone");
    drop(moved);
    assert_eq!(n, 1);
    std::hint::black_box(1);
}
