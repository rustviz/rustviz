fn main() {
    let mut slot = Some(String::from("a"));
    slot = match slot {
        Some(text) => Some(text + "b"),
        None => None,
    };
    println!("{slot:?}");
}
