// shape: cxrt1: scan state.
// Found by cxrt1 (p21_scan_state); rustc witnesses reproduced by cxfix1.
pub fn demo(parts: &[String]) -> Vec<usize> {
    let prefix = String::from("start:");
    let counts = parts.iter().scan(prefix, |state, part| {
        state.push_str(part);
        Some(state.len())
    });
    let result: Vec<usize> = counts.collect();
    let n = parts.len();
    assert_eq!(result.len(), n);
    result
}
