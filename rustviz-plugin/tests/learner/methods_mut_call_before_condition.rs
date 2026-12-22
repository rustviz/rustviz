struct Cage {
    pet: String,
    visits: u32,
}
fn visit(cage: &mut Cage) {
    cage.visits += 1;
}
fn main() {
    let mut cage = Cage { pet: String::from("Mio"), visits: 1 };
    visit(&mut cage);
    let cat = if cage.visits > 0 { cage.pet } else { return };
    println!("{cat}");
}
