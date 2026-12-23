fn main() {
    let kind = "boat";
    let engine: String;
    if kind == "car" {
        engine = String::from("diesel");
    } else {
        println!("unknown");
        return;
    }
    println!("{engine}");
}
