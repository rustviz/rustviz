struct Counter;
impl Counter {
    fn next(&mut self) -> Option<char> { None }
}
fn counter() -> Counter { Counter }
fn lead(s: &str) -> Option<char> {
    s.chars().next()
}
fn lookalike() -> Option<char> {
    counter().next()
}
