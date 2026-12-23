struct Card { name: String, bio: String }
fn pick(c: bool) -> Card {
    let p = Card { name: String::from("n"), bio: String::from("b") };
    if c {
        return p;
    }
    println!("{}", p.name);
    Card { name: String::from("x"), bio: String::from("y") }
}
fn main() {
    println!("{}", pick(true).bio);
}
