fn maybe(x: String) -> Option<String> { Some(x) }
fn run(c: bool, d: bool) -> Option<usize> {
    if c && d { return None; }
    let name = maybe(String::from("hi"))?;
    Some(name.len())
}
fn main() {}
