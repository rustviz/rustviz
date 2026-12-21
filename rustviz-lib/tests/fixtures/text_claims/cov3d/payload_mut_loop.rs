fn main() {
    let mut next = None;
    let fill = |slot: &mut Option<String>| *slot = Some(String::from("a"));
    fill(&mut next);
    let mut out = None;
    while let Some(text) = next {
        out = Some(text);
        next = None;
    }
    assert_eq!(out.as_deref(), Some("a"));
}
