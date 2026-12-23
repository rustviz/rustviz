struct Pair {
    a: String,
    b: String,
}

fn parse_and_refill(mut p: Pair, next: Option<String>) -> Option<(usize, Pair)> {
    let old = p.a;
    let n = old.len();
    p.a = next?;
    Some((n, p))
}
fn main() {}
