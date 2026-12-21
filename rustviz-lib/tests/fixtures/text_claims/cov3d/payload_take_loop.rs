fn main() {
    let mut input = Some("word".to_owned());
    let mut next = input.take();
    let mut length = 0;
    while let Some(text) = next {
        length = text.len();
        next = None;
    }
    assert_eq!(length, 4);
    assert!(input.is_none());
}
