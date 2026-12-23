#[derive(Debug)]
enum Choice { Both(String, String), Other(String) }
impl Choice {
    fn consume(self) -> String {
        match self { Choice::Both(x, _) | Choice::Other(x) => x }
    }
}
