enum Choice { Text(String, u8), Other(String) }
impl Choice {
    fn consume(self) -> String {
        match self { Choice::Text(s, _) | Choice::Other(s) => s }
    }
}
fn take(q: Choice) -> String {
    match q {
        Choice::Text(first, _) => first,
        Choice::Other(_) => q.consume(),
    }
}
