struct Address {
    street: String,
    city: String,
}
struct Person {
    name: String,
    home: Address,
}
fn relocate(p: &mut Person, city: String) -> String {
    let home = &mut p.home;
    home.street.clear();
    std::mem::replace(&mut home.city, city)
}
fn main() {
    let home = Address { street: String::from("Elm 1"), city: String::from("Rome") };
    let mut kim = Person { name: String::from("Kim"), home };
    let old = relocate(&mut kim, String::from("Oslo"));
    let Address { city, .. } = kim.home;
    println!("{} left {old} for {city}", kim.name);
}
