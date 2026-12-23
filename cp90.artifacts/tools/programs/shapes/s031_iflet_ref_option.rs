fn main() {
    let email = Some(String::from("ana@mail.org"));
    if let Some(address) = &email {
        println!("write to {address}");
    }
    println!("{email:?}");
}
