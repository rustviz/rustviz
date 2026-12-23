fn main() {
    let owner = String::from("Mia");
    let temperature = 31;
    match temperature {
        t if t > 30 => println!("{owner}: hot"),
        t if t < 5 => println!("{owner}: cold"),
        _ => println!("{owner}: fine"),
    }
    drop(owner);
}
