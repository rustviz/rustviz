// shape: cxrt1: moved binding across index.
// Found by cxfix1 (F3 sibling); the name remains in scope after the operation.
pub fn demo(values: &[usize], index: usize) {
    let moved = String::from("gone");
    drop(moved);
    let _n = values[index];
    std::hint::black_box(1);
}
