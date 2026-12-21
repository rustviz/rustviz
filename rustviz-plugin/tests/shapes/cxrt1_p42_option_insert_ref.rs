// shape: cxrt1: option insert ref.
// Found by cxrt1 (p42_option_insert_ref); rustc witnesses reproduced by cxfix1.
pub fn demo() -> String {
    let mut slot = Some(String::from("old"));
    let fresh = String::from("new");
    let inserted = slot.insert(fresh);
    inserted.push('!');
    let n = inserted.len();
    assert_eq!(n, 4);
    let result = slot.take().unwrap();
    drop(slot);
    result
}
