fn main() {
    let mut slot = Some(String::from("cat"));
    let pet = slot.take().unwrap();
    println!("{pet} {slot:?}");
}
