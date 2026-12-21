struct Tagged {
    text: String,
}
fn main() {
    let mut obj = Tagged {
        text: String::from("ok"),
    };
    let r = &mut obj;
    let label = || r.text.len();
    assert_eq!(label(), 2);
    r.text.clear();
    assert!(obj.text.is_empty());
    let mut mark = 0;
    let p = &mut mark;
    *p = 0;
    assert_eq!(mark, 0);
}
