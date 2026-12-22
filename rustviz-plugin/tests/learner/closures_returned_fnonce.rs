fn invite(name: String) -> impl FnOnce(&str) -> String {
    move |place| {
        let mut text = name;
        text.push_str(" -> ");
        text.push_str(place);
        text
    }
}

fn main() {
    let guest = String::from("Ida");
    let finish = invite(guest);
    let place = String::from("garden");
    let card = finish(&place);
    println!("{card} ({place})");
}
