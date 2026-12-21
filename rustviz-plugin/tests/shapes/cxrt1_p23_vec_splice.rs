// shape: cxrt1: vec splice.
// Found by cxrt1 (p23_vec_splice); rustc witnesses reproduced by cxfix1.
pub fn demo() -> Vec<String> {
    let mut words = vec![String::from("old"), String::from("tail")];
    let replacement = vec![String::from("new")];
    let mut removed = words.splice(0..1, replacement);
    let old = removed.next().unwrap();
    drop(removed);
    words.push(old);
    let size = words.len();
    assert_eq!(size, 3);
    words
}
