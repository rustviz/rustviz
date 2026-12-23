fn main() {
    let kinds = ["car", "bike", "boat"];
    for kind in kinds {
        let engine: String;
        if kind == "car" {
            engine = String::from("diesel");
        } else if kind == "bike" {
            engine = String::from("legs");
        } else {
            println!("unknown");
            continue;
        }
        println!("{engine}");
    }
}
