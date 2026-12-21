fn main() {
    let mut number = 7;
    let saved = Some(number);
    number = 11;
    let mapped = saved.map(|x| x * 2);
    assert_eq!(mapped, Some(14));
    assert_eq!(number, 11);
}
