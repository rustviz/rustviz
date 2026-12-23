fn make() -> String {
    String::from("Rust")
}
fn main() {
    let n = make().as_str().len();
    println!("{n}");
}
