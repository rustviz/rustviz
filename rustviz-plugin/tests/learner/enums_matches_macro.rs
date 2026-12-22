enum Pet {
    Dog(String),
    Fish,
}
fn name_of(pet: Pet) -> Option<String> {
    if matches!(pet, Pet::Fish) {
        return None;
    }
    let Pet::Dog(name) = pet else {
        unreachable!();
    };
    Some(name)
}
fn main() {
    let rex = Pet::Dog(String::from("Rex"));
    println!("{:?} {:?}", name_of(rex), name_of(Pet::Fish));
}
