fn main() {
    let mut note = Some(String::from("buy milk"));

    if let Some(text) = &mut note {
        text.push_str(" and bread");
    }

    match &note {
        Some(text) if text.len() > 20 => println!("Long note: {}", text),
        Some(text) => println!("Note: {}", text),
        None => println!("No note"),
    }

    let taken = note.take();
    println!("Taken: {:?}, left: {:?}", taken, note);
}
