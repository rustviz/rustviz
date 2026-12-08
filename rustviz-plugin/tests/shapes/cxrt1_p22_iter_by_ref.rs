// shape: cxrt1: iter by ref.
// Found by cxrt1 (p22_iter_by_ref); rustc witnesses reproduced by cxfix1.
pub fn demo(values: Vec<String>) -> String {
    let mut iter = values.into_iter();
    let prefix: Vec<String> = iter.by_ref().take(1).collect();
    let mut joined = String::new();
    for word in iter {
        joined.push_str(&word);
    }
    let first = prefix.into_iter().next().unwrap_or_default();
    joined.push_str(&first);
    joined
}
