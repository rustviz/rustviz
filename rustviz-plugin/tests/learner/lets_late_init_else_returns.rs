fn main() {
    let kind = "boat";
    let engine: String;
    if kind == "car" {
        engine = String::from("diesel");
    } else if kind == "bike" {
        engine = String::from("legs");
    } else {
        println!("unknown");
        return;
    }
    println!("{engine}");
}
