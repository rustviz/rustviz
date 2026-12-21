fn main() {
    let item = Some(String::from("x"));
    let answer = match item {
        Some(text) if text.len() > 4 => text.len(),
        Some(short) => short.len() + 1,
        None => 0,
    };
    assert_eq!(answer, 2);
}
