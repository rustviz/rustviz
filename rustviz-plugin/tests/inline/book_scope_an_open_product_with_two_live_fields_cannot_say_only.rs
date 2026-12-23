struct Packet { first: String, second: String, third: String }
fn main() {
    let parts = Packet { first: String::new(), second: String::new(), third: String::new() };
    let item = parts.first;
    let exact = (String::from("x"), String::from("y"));
    let (a, b) = exact;
    println!("{item} {} {} {a} {b}", parts.second, parts.third);
}
