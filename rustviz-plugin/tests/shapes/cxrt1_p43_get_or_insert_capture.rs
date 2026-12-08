// shape: cxrt1: get or insert capture.
// Found by cxrt1 (p43_get_or_insert_capture); rustc witnesses reproduced by cxfix1.
pub fn demo(mut slot: Option<String>) -> String {
    let fallback = String::from("default");
    let builder = move || fallback;
    let text = slot.get_or_insert_with(builder);
    text.push('!');
    let size = text.len();
    assert!(size > 0);
    let answer = slot.unwrap();
    let result = answer;
    result
}
