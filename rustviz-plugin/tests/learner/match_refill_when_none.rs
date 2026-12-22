fn main() {
    let mut slot = Some(String::from("a"));
    match slot {
        Some(_) => println!("full"),
        None => slot = Some(String::from("b")),
    }
    println!("{slot:?}");
}
