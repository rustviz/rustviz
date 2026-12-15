fn main() {
    let mut next = Some(String::from("xx"));
    let mut seen = Vec::new();
    while let Some(mut text) = next {
        seen.push(text.len());
        text.pop();
        next = if text.is_empty() { None } else { Some(text) };
    }
    assert_eq!(seen, [2, 1]);
}
