fn run(o: Option<String>, a: bool, b: bool) -> Option<usize> {
    if a && let Some(x) = &o && x.len() > 1 {
        let s = o?;
        let n = if b { s.len() } else { 0 };
    }
    Some(1)
}
fn main() {}
