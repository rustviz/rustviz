fn run(mut next: Option<String>) -> usize {
    let mut n = 0;
    while let Some(text) = next {
        n += text.len();
        next = None;
    }
    n
}
fn main() {
    assert_eq!(run(Some("hi".to_owned())), 2);
    assert_eq!(run(None), 0);
}
