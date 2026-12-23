fn both(kind: u8) {
    let engine: String;
    if kind == 1 {
        engine = String::from("diesel");
    } else {
        engine = String::from("legs");
    }
    println!("{engine}");
}
fn main() { both(1); }
