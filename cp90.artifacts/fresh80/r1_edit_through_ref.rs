fn add_greeting(text: &mut String, name: &str) {
    text.push_str("Dear ");
    text.push_str(name);
    text.push('\n');
}

fn main() {
    let name = String::from("Amira");
    let mut letter = String::new();

    let draft = &mut letter;
    add_greeting(draft, &name);
    draft.push_str("Thank you for the flowers.");
    println!("Draft has {} bytes", draft.len());

    letter.push_str("\nBest wishes");
    println!("{}", letter);
    println!("Sent to {}", name);
}
