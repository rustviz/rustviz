// shape: patterns: a match guard that borrows, then an arm that moves the payload.
// Found by ver13 (probes/shapes/s09_guard_move.rs); class CR18, CR25.
fn consume(s: String) -> usize {
    s.len()
}

fn main() {
    let opt = Some(String::from("hello"));
    let n = match opt {
        Some(s) if s.len() > 3 => consume(s),
        Some(s) => s.len(),
        None => 0,
    };
    println!("{n}");
}
