fn main() {
    let t = (String::from("a"), String::from("b"), 3);
    match std::env::args().count() {
        0 => drop(t.0),
        1 => drop(t.1),
        _ => println!("{}", t.2),
    }
}
