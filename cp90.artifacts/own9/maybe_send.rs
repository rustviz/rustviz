fn send(message: String) {
    println!("sending {message}");
}

fn main() {
    let draft = String::from("hello");
    let urgent = draft.len() < 10;
    if urgent {
        send(draft);
    } else {
        println!("kept: {draft}");
    }

    let mut name = String::from("Ann");
    let label;
    if urgent {
        label = name;
        name = String::from("nobody");
    } else {
        label = String::from("guest");
    }
    println!("{label} {name}");

    let parts = (String::from("left"), String::from("right"));
    let (first, _) = parts;
    println!("{first} {}", parts.1);
    let spare = Some(first);
    if let Some(ref text) = spare {
        println!("{text}");
    }
    let taken = spare.unwrap_or_default();
    println!("{taken}");
}
