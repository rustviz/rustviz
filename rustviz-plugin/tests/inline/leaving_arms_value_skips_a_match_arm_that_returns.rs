fn pick(kind: u8) {
    let engine: String;
    match kind {
        1 => engine = String::from("diesel"),
        _ => {
            println!("unknown");
            return;
        }
    }
    println!("{engine}");
}
fn main() { pick(1); }
