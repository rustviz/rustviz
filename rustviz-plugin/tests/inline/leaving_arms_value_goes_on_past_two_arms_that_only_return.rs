fn pick(kind: u8) {
    let engine: String;
    match kind {
        1 => engine = String::from("diesel"),
        2 => return,
        _ => return,
    }
    println!("{engine}");
}
fn main() { pick(1); }
