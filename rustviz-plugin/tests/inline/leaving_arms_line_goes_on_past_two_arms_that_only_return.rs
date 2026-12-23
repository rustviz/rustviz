fn pick(kind: u8) {
    match kind {
        1 => println!("one"),
        2 => return,
        _ => return,
    }
    println!("{kind}");
}
fn main() { pick(1); }
