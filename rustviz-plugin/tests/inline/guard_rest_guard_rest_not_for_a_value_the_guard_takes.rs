fn long(text: String) -> bool {
    text.len() > 9
}

fn main() {
    let mut text = String::from("draft");
    let kind = Some(5);
    match kind {
        Some(_) if long(text) => println!("long"),
        _ => {
            text = String::from("new");
            println!("{text}");
        }
    }
}
