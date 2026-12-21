// shape: cxrt1: moved binding across debug_assert.
// Found by cxfix1 (F3 sibling); the name remains in scope after the operation.
pub fn demo(flag: bool) {
    let moved = String::from("gone");
    drop(moved);
    debug_assert!(flag);
    std::hint::black_box(1);
}
