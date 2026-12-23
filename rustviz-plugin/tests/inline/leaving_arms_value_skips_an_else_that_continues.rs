fn all(kinds: Vec<u8>) {
    for kind in kinds {
        let engine: String;
        if kind == 1 {
            engine = String::from("diesel");
        } else {
            println!("unknown");
            continue;
        }
        println!("{engine}");
    }
}
fn main() { all(vec![1]); }
