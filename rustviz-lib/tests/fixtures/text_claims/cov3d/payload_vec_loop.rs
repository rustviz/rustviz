fn main() {
    let mut words = vec!["ab".to_string(), "c".to_string()];
    let mut next = words.pop();
    let mut out = String::new();
    while let Some(text) = next {
        out.push_str(&text);
        next = words.pop();
    }
    assert_eq!(out, "cab");
}
