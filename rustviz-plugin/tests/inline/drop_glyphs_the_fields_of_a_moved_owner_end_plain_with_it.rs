struct Card { name: String, bio: String }
fn main() {
    let card = Some(Card { name: String::from("n"), bio: String::from("b") });
    if let Some(p) = card
        && p.name.len() > 1
    {
        drop(p);
    }
}
