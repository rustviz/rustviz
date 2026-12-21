// shape: cxrt1: btree split append.
// Found by cxrt1 (p25_btree_split_append); rustc witnesses reproduced by cxfix1.
use std::collections::BTreeMap;
pub fn demo() -> BTreeMap<i32, String> {
    let mut left = BTreeMap::new();
    left.insert(1, String::from("a"));
    left.insert(2, String::from("b"));
    let mut right = left.split_off(&2);
    let first = right.get_mut(&2).unwrap();
    first.push('!');
    left.append(&mut right);
    assert!(right.is_empty());
    left
}
