struct Iter<'a> {
    at: Option<&'a String>,
}
fn main() {
    let name = String::from("engine");
    let cars = Iter { at: Some(&name) };
    println!("{:?}", cars.at);
}
