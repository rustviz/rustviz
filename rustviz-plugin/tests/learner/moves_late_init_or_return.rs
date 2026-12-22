fn setup(kind: &str) {
    let engine: String;
    if kind == "car" {
        engine = String::from("diesel");
    } else if kind == "bike" {
        engine = String::from("legs");
    } else {
        println!("unknown {kind}");
        return;
    }
    println!("{kind} runs on {engine}");
}
fn main() {
    setup("car");
    setup("boat");
}
