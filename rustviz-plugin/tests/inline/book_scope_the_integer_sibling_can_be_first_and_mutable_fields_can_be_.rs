struct Packet {
    code: u32,
    content: String,
}
fn main() {
    let item = Packet { code: 5, content: String::new() };
    let body = item.content;
    let tuple = (String::new(), String::new());
    let (left, right) = tuple;
    let mut other = (String::new(), String::new());
    let (x, y) = other;
    other.0 = String::from("new");
    println!("{} {body} {left} {right} {x} {y} {}", item.code, other.0);
}
