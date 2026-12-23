fn pick(kinds: Vec<u8>, s: String) {
    let mut n = 0;
    for kind in kinds {
        match kind {
            1 => n += 1,
            2 => break,
            _ => break,
        }
        println!("{s} {n} {kind}");
    }
    println!("{s}");
}
fn main() { pick(vec![1], String::new()); }
